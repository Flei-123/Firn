// SPDX-License-Identifier: MPL-2.0
// tools/fui/sysprefs_live/poke.c -- what the Windows settings app does after a change, for the Wine run:
//   poke                 broadcast WM_SETTINGCHANGE (after a registry write)
//   poke animation 0|1   SPI_SETCLIENTAREAANIMATION (persisted), then the broadcast
//   poke animation       print what SPI_GET answers in THIS process, so the script can tell what Wine keeps
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define PERSIST (SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)

static void set(BOOL on) {
    SystemParametersInfoW(SPI_SETCLIENTAREAANIMATION, 0, (void *)(INT_PTR)on, PERSIST);
}

static int get(void) {
    BOOL on = TRUE;
    SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &on, 0);
    return on != 0;
}

int main(int argc, char **argv) {
    if (argc == 2) {
        printf("%d\n", get());
        return 0;
    }
    if (argc == 3) {
        set(argv[2][0] == '1');
    }
    SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, (LPARAM)L"Policy", SMTO_ABORTIFHUNG, 5000, NULL);
    return 0;
}
