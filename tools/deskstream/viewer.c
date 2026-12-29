// SPDX-License-Identifier: MPL-2.0
// tools/deskstream/viewer.c -- plays a recorded H.264 stream through ds_view_* and measures it. Needs a real desktop.
//
//   viewer.exe <clip> <fps> <w> <h> <report.txt>      fps 0 = as fast as the card can
//
// The clip is a row of access units, each behind its length (u32, little endian); clip.py writes one.
#include <stdio.h>
#include <stdlib.h>
#include <windows.h>
#include "deskstream.h"

#define LOAD(name) name##_t *name = (name##_t *)(void *)GetProcAddress(dll, #name); \
    if (!name) { fprintf(out, "FAIL export %s\n", #name); return 1; }

typedef uint32_t ds_error_t(uint8_t *, uint32_t);
typedef uint64_t ds_view_open_t(uint64_t);
typedef int32_t ds_view_push_t(uint64_t, const uint8_t *, uint64_t);
typedef int32_t ds_view_redraw_t(uint64_t);
typedef void ds_view_area_t(uint64_t, DsArea *);
typedef int32_t ds_view_finish_t(uint64_t);
typedef void ds_view_close_t(uint64_t);
typedef uint64_t ds_dec_open_t(uint32_t, uint32_t);
typedef int32_t ds_dec_push_t(uint64_t, const uint8_t *, uint64_t, DsPicture *);
typedef int32_t ds_dec_rgba_t(uint64_t, uint8_t *, uint64_t);
typedef void ds_dec_close_t(uint64_t);

static FILE *out;

static double now_ms(void) {
    LARGE_INTEGER t, f;
    QueryPerformanceCounter(&t);
    QueryPerformanceFrequency(&f);
    return 1000.0 * (double)t.QuadPart / (double)f.QuadPart;
}

static double processor_ms(void) {
    FILETIME created, ended, kernel, user;
    GetProcessTimes(GetCurrentProcess(), &created, &ended, &kernel, &user);
    return (kernel.dwLowDateTime / 1e4 + user.dwLowDateTime / 1e4) + (kernel.dwHighDateTime + user.dwHighDateTime) * 4294967296.0 / 1e4;
}

static int by_value(const void *a, const void *b) {
    double d = *(const double *)a - *(const double *)b;
    return d < 0 ? -1 : d > 0;
}

static void report(const char *what, double *v, int n) {
    if (n == 0) return;
    qsort(v, n, sizeof *v, by_value);
    fprintf(out, "%s ms: median %.2f, p95 %.2f, max %.2f (n=%d)\n", what, v[n / 2], v[n * 95 / 100], v[n - 1], n);
}

static void pump(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&m);
}

static uint8_t *read_all(const char *path, size_t *n) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    fseek(f, 0, SEEK_END);
    *n = ftell(f);
    rewind(f);
    uint8_t *p = malloc(*n);
    if (fread(p, 1, *n, f) != *n) *n = 0;
    fclose(f);
    return p;
}

// What the window shows against the last picture of the memory decoder, scaled down by GDI.
static double compare(HWND window, const DsArea *a, const uint8_t *rgba, int w, int h) {
    HDC screen = GetDC(NULL), mem = CreateCompatibleDC(screen), big = CreateCompatibleDC(screen);
    BITMAPINFO bi = {{40, a->w, -(int)a->h, 1, 32, BI_RGB, 0, 0, 0, 0, 0}}, bb = {{40, w, -h, 1, 32, BI_RGB, 0, 0, 0, 0, 0}};
    uint8_t *shown, *wanted, *full;
    HBITMAP s = CreateDIBSection(screen, &bi, 0, (void **)&shown, NULL, 0);
    HBITMAP t = CreateDIBSection(screen, &bi, 0, (void **)&wanted, NULL, 0);
    HBITMAP f = CreateDIBSection(screen, &bb, 0, (void **)&full, NULL, 0);
    for (size_t i = 0; i < (size_t)w * h; i++) {
        full[i * 4] = rgba[i * 4 + 2]; full[i * 4 + 1] = rgba[i * 4 + 1]; full[i * 4 + 2] = rgba[i * 4];
    }
    POINT at = {a->x, a->y};
    ClientToScreen(window, &at);
    SelectObject(mem, s);
    BitBlt(mem, 0, 0, a->w, a->h, screen, at.x, at.y, SRCCOPY);
    SelectObject(mem, t);
    SelectObject(big, f);
    SetStretchBltMode(mem, HALFTONE);
    StretchBlt(mem, 0, 0, a->w, a->h, big, 0, 0, w, h, SRCCOPY);
    GdiFlush();
    double sum = 0;
    for (size_t i = 0; i < (size_t)a->w * a->h; i++)
        for (int c = 0; c < 3; c++) sum += abs((int)shown[i * 4 + c] - (int)wanted[i * 4 + c]);
    return sum / ((double)a->w * a->h * 3);
}

static int run(HMODULE dll, char **a) {
    LOAD(ds_error) LOAD(ds_view_open) LOAD(ds_view_push) LOAD(ds_view_redraw) LOAD(ds_view_area) LOAD(ds_view_finish)
    LOAD(ds_view_close) LOAD(ds_dec_open) LOAD(ds_dec_push) LOAD(ds_dec_rgba) LOAD(ds_dec_close)
    static double push[20000], done[20000];
    uint8_t text[200];
    size_t n = 0;
    uint8_t *clip = read_all(a[0], &n);
    int fps = atoi(a[1]), w = atoi(a[2]), h = atoi(a[3]);
    HWND window = CreateWindowExA(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, "STATIC", "", WS_POPUP, 60, 60, w, h,
                                  NULL, NULL, NULL, NULL);
    ShowWindow(window, SW_SHOWNOACTIVATE);
    double t0 = now_ms();
    uint64_t v = ds_view_open((uint64_t)(uintptr_t)window);
    if (!v || !n) {
        ds_error(text, sizeof text);
        fprintf(out, "FAIL ds_view_open: %s\n", text);
        return 1;
    }
    fprintf(out, "opened in %.0f ms\n", now_ms() - t0);
    int units = 0, finished = 0, shown = 0, late = 0, bad = 0;
    double start = now_ms(), last = 0;
    double cpu = processor_ms();
    for (size_t at = 0; at + 4 <= n && units < 20000; units++) {
        uint32_t len = *(uint32_t *)(clip + at);
        double due = fps ? start + units * 1000.0 / fps : 0;
        while (now_ms() < due) Sleep(1);
        double t = now_ms();
        int r = ds_view_push(v, clip + at + 4, len);
        push[units] = now_ms() - t;
        late += fps && push[units] > 1000.0 / fps;
        if (units % 8 == 0) { // waiting for the card spins, so not with every picture
            ds_view_finish(v);
            done[finished++] = now_ms() - t;
        }
        shown += r == 1;
        bad |= r < 0;
        last = now_ms();
        at += 4 + len;
        pump();
    }
    cpu = processor_ms() - cpu;
    DsArea area;
    ds_view_area(v, &area);
    fprintf(out, "%d units, %d shown, %.1f fps, %d late, stream %ux%u in %ux%u, decoded %s, processor %.0f%% of one core\n",
            units, shown, units * 1000.0 / (last - start), late, area.stream_w, area.stream_h, area.w, area.h,
            area.on_card ? "on the card" : "IN MEMORY", cpu / (last - start) * 100);
    report("push", push, units);
    report("push to finished picture", done, finished);
    uint64_t d = ds_dec_open(area.stream_w, area.stream_h);
    DsPicture p = {0};
    for (size_t at = 0; at + 4 <= n; at += 4 + *(uint32_t *)(clip + at))
        ds_dec_push(d, clip + at + 4, *(uint32_t *)(clip + at), &p);
    uint8_t *rgba = malloc((size_t)p.w * p.h * 4);
    ds_dec_rgba(d, rgba, (uint64_t)p.w * p.h * 4);
    Sleep(100);
    double diff = compare(window, &area, rgba, p.w, p.h);
    SetWindowPos(window, NULL, 60, 60, w * 3 / 4, h, SWP_NOACTIVATE | SWP_NOZORDER);
    pump();
    bad |= !ds_view_redraw(v);
    Sleep(100);
    ds_view_area(v, &area);
    double small = compare(window, &area, rgba, p.w, p.h);
    fprintf(out, "mean difference to the memory decoder: %.2f, after a resize to %ux%u: %.2f of 255\n", diff, area.w, area.h,
            small);
    bad |= shown < units - 2 || diff > 6 || small > 6 || !area.on_card;
    ds_dec_close(d);
    ds_view_close(v);
    v = ds_view_open((uint64_t)(uintptr_t)window); // open again: nothing of the first round may be in the way
    bad |= !v;
    ds_view_close(v);
    fprintf(out, bad ? "FAIL viewer\n" : "viewer ok\n");
    return bad;
}

int main(int argc, char **argv) {
    if (argc < 6) return 2;
    out = fopen(argv[5], "w");
    BOOL (WINAPI *aware)(HANDLE) = (void *)GetProcAddress(GetModuleHandleA("user32.dll"), "SetProcessDpiAwarenessContext");
    if (aware) aware((HANDLE)-4);
    timeBeginPeriod(1);
    HMODULE dll = LoadLibraryA("deskstream.dll");
    if (!dll || !out) return 2;
    int bad = run(dll, argv + 1);
    fclose(out);
    return bad;
}
