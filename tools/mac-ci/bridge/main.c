// The program of the update for Sora 1.0.0 (../bridge.sh): starts swap.sh with the path of the app it is in. A real
// program, because macOS wants to install Rosetta for an app whose program is a script.
#include <libgen.h>
#include <limits.h>
#include <mach-o/dyld.h>
#include <stdlib.h>
#include <unistd.h>
#include "swap.h"
int main(void) {
    char at[PATH_MAX], app[PATH_MAX];
    uint32_t size = sizeof at;
    if (_NSGetExecutablePath(at, &size) || !realpath(at, app)) return 1;
    // Sora.app/Contents/MacOS/update
    char *end = app;
    for (int up = 0; up < 3; up++) end = dirname(end);
    execl("/bin/sh", "sh", "-c", (char *)swap, "sora-update", end, (char *)0);
    return 1;
}
