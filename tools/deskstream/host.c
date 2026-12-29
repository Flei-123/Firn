// SPDX-License-Identifier: MPL-2.0
// tools/deskstream/host.c -- a C program that loads deskstream.dll the way another program does.
//
//   host.exe abi                       names, versions, errors; needs no screen (runs under Wine)
//   host.exe run <screen> <seconds> <fps> <max_w> <max_h> <report.txt> [picture.bmp]
//                                      a moving window, stream -> decode -> compare; needs a real desktop
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>
#include "deskstream.h"

#define LOAD(name) name##_t *name = (name##_t *)(void *)GetProcAddress(dll, #name)
#define NEED(name) LOAD(name); if (!name) { fprintf(out, "FAIL export %s\n", #name); return 1; }

typedef uint32_t ds_version_t(void);
typedef uint32_t ds_error_t(uint8_t *, uint32_t);
typedef int32_t ds_screens_t(DsScreen *, uint32_t);
typedef uint64_t ds_open_t(uint32_t, uint32_t, uint32_t, uint32_t, uint32_t);
typedef int32_t ds_next_t(uint64_t, uint32_t, DsUnit *);
typedef void ds_key_t(uint64_t);
typedef int32_t ds_bitrate_t(uint64_t, uint32_t);
typedef void ds_cursor_t(uint64_t, DsCursor *);
typedef int32_t ds_encoder_t(uint64_t, uint8_t *);
typedef void ds_close_t(uint64_t);
typedef uint64_t ds_dec_open_t(uint32_t, uint32_t);
typedef int32_t ds_dec_push_t(uint64_t, const uint8_t *, uint64_t, DsPicture *);
typedef int32_t ds_dec_rgba_t(uint64_t, uint8_t *, uint64_t);
typedef void ds_dec_close_t(uint64_t);
typedef int32_t ds_mouse_to_t(int32_t, int32_t);
typedef uint64_t ds_view_open_t(uint64_t);
typedef void ds_view_close_t(uint64_t);

static FILE *out;
static volatile LONG painting = 1;

static double now_ms(void) {
    LARGE_INTEGER t, f;
    QueryPerformanceCounter(&t);
    QueryPerformanceFrequency(&f);
    return 1000.0 * (double)t.QuadPart / (double)f.QuadPart;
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

// Something that moves: a borderless window whose stripes and colour change with every tick.
static DWORD WINAPI paint_loop(LPVOID at) {
    RECT *r = at;
    HWND w = CreateWindowExA(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, "STATIC", "", WS_POPUP, r->left + 100,
                             r->top + 100, 640, 360, NULL, NULL, NULL, NULL);
    ShowWindow(w, SW_SHOWNOACTIVATE);
    for (int i = 0; painting; i++) {
        MSG m;
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&m);
        HDC dc = GetDC(w);
        for (int k = 0; k < 16; k++) {
            RECT s = {k * 40, 0, k * 40 + 40, 360};
            HBRUSH b = CreateSolidBrush(RGB((k * 16 + i * 3) & 255, (i * 5) & 255, (k & 1) ? 220 : 30));
            FillRect(dc, &s, b);
            DeleteObject(b);
        }
        ReleaseDC(w, dc);
        Sleep(1);
    }
    DestroyWindow(w);
    return 0;
}

static void save_bmp(const char *path, const uint8_t *rgba, int w, int h) {
    FILE *f = fopen(path, "wb");
    if (!f) return;
    int row = (w * 3 + 3) & ~3;
    BITMAPFILEHEADER fh = {0x4d42, 54 + row * h, 0, 0, 54};
    BITMAPINFOHEADER ih = {40, w, -h, 1, 24, 0, row * h, 0, 0, 0, 0};
    fwrite(&fh, sizeof fh, 1, f);
    fwrite(&ih, sizeof ih, 1, f);
    uint8_t *line = calloc(1, row);
    for (int y = 0; y < h; y++) {
        for (int x = 0; x < w; x++) {
            const uint8_t *p = rgba + ((size_t)y * w + x) * 4;
            line[x * 3] = p[2]; line[x * 3 + 1] = p[1]; line[x * 3 + 2] = p[0];
        }
        fwrite(line, row, 1, f);
    }
    free(line);
    fclose(f);
}

// Mean difference between the decoded picture and GDI's view of the same screen (which the encoder never saw).
static double compare_with_screen(const uint8_t *rgba, int w, int h, const DsScreen *s) {
    HDC screen = GetDC(NULL), mem = CreateCompatibleDC(screen);
    BITMAPINFO bi = {{40, w, -h, 1, 32, BI_RGB, 0, 0, 0, 0, 0}};
    uint8_t *bits = NULL;
    HBITMAP bmp = CreateDIBSection(screen, &bi, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
    SelectObject(mem, bmp);
    SetStretchBltMode(mem, HALFTONE);
    StretchBlt(mem, 0, 0, w, h, screen, s->x, s->y, s->w, s->h, SRCCOPY);
    GdiFlush();
    double sum = 0;
    for (size_t i = 0; i < (size_t)w * h; i++)
        for (int c = 0; c < 3; c++) sum += abs((int)rgba[i * 4 + c] - (int)bits[i * 4 + 2 - c]);
    DeleteDC(mem);
    DeleteObject(bmp);
    ReleaseDC(NULL, screen);
    return sum / ((double)w * h * 3);
}

static int check_abi(HMODULE dll) {
    NEED(ds_version) NEED(ds_error) NEED(ds_screens) NEED(ds_open) NEED(ds_next) NEED(ds_key) NEED(ds_bitrate)
    NEED(ds_cursor) NEED(ds_encoder) NEED(ds_close) NEED(ds_dec_open) NEED(ds_dec_push) NEED(ds_dec_rgba)
    NEED(ds_dec_close) NEED(ds_mouse_to) NEED(ds_view_open) NEED(ds_view_close)
    uint8_t text[200] = "";
    int bad = ds_version() != 1;
    bad |= ds_open(0, 1920, 1080, 0, 1000) != 0; // frame rate 0
    uint32_t n = ds_error(text, sizeof text);
    fprintf(out, "error text: %s\n", text);
    bad |= n == 0 || n != strlen((char *)text);
    bad |= ds_open(4000, 1920, 1080, 30, 1000) != 0; // no such screen
    ds_error(text, sizeof text);
    fprintf(out, "error text: %s\n", text);
    DsScreen list[16];
    fprintf(out, "screens: %d\n", ds_screens(list, 16));
    bad |= ds_view_open(0) != 0; // no window
    ds_error(text, sizeof text);
    fprintf(out, "error text: %s\n", text);
    ds_close(0);
    ds_dec_close(0);
    ds_view_close(0);
    fprintf(out, bad ? "FAIL abi\n" : "abi ok\n");
    return bad;
}

static int run(HMODULE dll, char **a, const char *picture) {
    NEED(ds_error) NEED(ds_screens) NEED(ds_open) NEED(ds_next) NEED(ds_key) NEED(ds_encoder) NEED(ds_close)
    NEED(ds_dec_open) NEED(ds_dec_push) NEED(ds_dec_rgba) NEED(ds_dec_close) NEED(ds_cursor) NEED(ds_mouse_to)
    static double latency[20000], decode[20000], colour[2000];
    DsScreen list[16];
    uint8_t text[200] = "";
    int screen = atoi(a[0]), seconds = atoi(a[1]), fps = atoi(a[2]);
    int n = ds_screens(list, 16);
    for (int i = 0; i < n; i++)
        fprintf(out, "screen %d: %s %ux%u at %d,%d\n", i, list[i].name, list[i].w, list[i].h, list[i].x, list[i].y);
    double t0 = now_ms();
    uint64_t s = ds_open(screen, atoi(a[3]), atoi(a[4]), fps, 12000);
    if (!s || screen >= n) {
        ds_error(text, sizeof text);
        fprintf(out, "FAIL ds_open: %s\n", text);
        return 1;
    }
    int direct = ds_encoder(s, text);
    fprintf(out, "encoder: %s, %s, opened in %.0f ms\n", text, direct ? "textures" : "memory", now_ms() - t0);
    RECT at = {list[screen].x, list[screen].y, 0, 0};
    HANDLE painter = CreateThread(NULL, 0, paint_loop, &at, 0, NULL);
    uint64_t d = ds_dec_open(1920, 1080);
    DsUnit u;
    DsPicture p = {0};
    uint8_t *rgba = NULL;
    int units = 0, keys = 0, empty = 0, lost = 0, pictures = 0, colours = 0;
    double bytes = 0, start = now_ms();
    while (now_ms() - start < seconds * 1000.0) {
        int r = ds_next(s, 100, &u);
        if (r < 0) { lost++; continue; }
        if (r == 0) { empty++; continue; }
        latency[units++] = u.latency_us / 1000.0;
        keys += u.key;
        bytes += (double)u.len;
        double t = now_ms();
        if (ds_dec_push(d, (const uint8_t *)(uintptr_t)u.data, u.len, &p) == 1) decode[pictures++] = now_ms() - t;
        if (units == 60) ds_key(s);
    }
    double span = (now_ms() - start) / 1000.0;
    painting = 0;
    WaitForSingleObject(painter, 1000);
    fprintf(out, "%d units in %.1f s = %.1f fps, %d keys, %d empty, %d lost, %.2f Mbit/s, %ux%u\n", units, span,
            units / span, keys, empty, lost, bytes * 8 / span / 1e6, u.w, u.h);
    report("capture to unit", latency, units);
    report("decode", decode, pictures);
    // the resting screen: a key frame on demand must come without any change
    for (int i = 0; i < 40; i++)
        if (ds_next(s, 25, &u) == 1) ds_dec_push(d, (const uint8_t *)(uintptr_t)u.data, u.len, &p);
    ds_key(s);
    double t = now_ms();
    int r = 0;
    for (int i = 0; i < 20 && r != 1; i++) r = ds_next(s, 25, &u);
    fprintf(out, "key frame at rest: %s after %.1f ms\n", r == 1 && u.key ? "yes" : "NO", now_ms() - t);
    for (int i = 0; i < 6; i++) { // the decoder may hold a picture back
        if (r == 1) ds_dec_push(d, (const uint8_t *)(uintptr_t)u.data, u.len, &p);
        ds_key(s);
        r = ds_next(s, 25, &u);
    }
    int bad = units < seconds * fps / 3 || p.w == 0 || p.w != u.w || p.h != u.h;
    if (p.w) {
        rgba = malloc((size_t)p.w * p.h * 4);
        for (int i = 0; i < 5; i++) {
            t = now_ms();
            ds_dec_rgba(d, rgba, (uint64_t)p.w * p.h * 4);
            colour[colours++] = now_ms() - t;
        }
        report("NV12 to RGBA", colour, colours);
        double diff = compare_with_screen(rgba, p.w, p.h, &list[screen]);
        fprintf(out, "mean difference to the screen: %.2f of 255, picture %ux%u stride %u\n", diff, p.w, p.h, p.stride);
        bad |= diff > 12;
        if (picture) save_bmp(picture, rgba, p.w, p.h);
    }
    DsCursor before, moved;
    POINT was;
    GetCursorPos(&was);
    ds_mouse_to(list[screen].x + 321, list[screen].y + 123);
    ds_next(s, 60, &u);
    ds_cursor(s, &moved);
    POINT is;
    GetCursorPos(&is);
    ds_mouse_to(was.x, was.y);
    ds_next(s, 60, &u);
    ds_cursor(s, &before);
    GetCursorPos(&was);
    fprintf(out, "pointer: asked %d,%d got %ld,%ld, stream says %d,%d\n", list[screen].x + 321, list[screen].y + 123, is.x,
            is.y, moved.x, moved.y);
    bad |= is.x != list[screen].x + 321 || is.y != list[screen].y + 123;
    ds_dec_close(d);
    ds_close(s);
    // open and close again: nothing of the first round may be in the way
    s = ds_open(screen, 1280, 720, fps, 4000);
    fprintf(out, "second open: %s\n", s ? "ok" : "FAILED");
    bad |= !s;
    ds_close(s);
    fprintf(out, bad ? "FAIL run\n" : "run ok\n");
    return bad;
}

int main(int argc, char **argv) {
    out = stdout;
    BOOL (WINAPI *aware)(HANDLE) = (void *)GetProcAddress(GetModuleHandleA("user32.dll"), "SetProcessDpiAwarenessContext");
    if (aware) aware((HANDLE)-4); // per monitor v2: real pixels everywhere
    if (argc > 7) out = fopen(argv[7], "w");
    HMODULE dll = LoadLibraryA("deskstream.dll");
    if (!dll || !out) {
        printf("FAIL cannot load deskstream.dll (%lu)\n", GetLastError());
        return 1;
    }
    int bad = argc > 7 ? run(dll, argv + 2, argc > 8 ? argv[8] : NULL) : check_abi(dll);
    fclose(out);
    return bad;
}
