// Headless Sway has no mouse. This gives its private seat one, driven from stdin the way a real one is:
//   to X Y | by DX DY | down | up
// Never connects to the desktop in use.
#include "pointer.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static struct zwlr_virtual_pointer_v1 *pointer;
static void global(void *data, struct wl_registry *registry, uint32_t id, const char *name, uint32_t version) {
    if (!strcmp(name, zwlr_virtual_pointer_manager_v1_interface.name)) {
        struct zwlr_virtual_pointer_manager_v1 *manager =
            wl_registry_bind(registry, id, &zwlr_virtual_pointer_manager_v1_interface, 1);
        pointer = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(manager, NULL);
    }
}
static void removed(void *data, struct wl_registry *registry, uint32_t id) {}

int main(int argc, char **argv) {
    if (!getenv("STREAMERZ_PRIVATE_SWAY") || argc != 3)
        return 1;
    int width = atoi(argv[1]), height = atoi(argv[2]);
    struct wl_display *display = wl_display_connect(NULL);
    if (!display)
        return 1;
    struct wl_registry *registry = wl_display_get_registry(display);
    const struct wl_registry_listener listener = {global, removed};
    wl_registry_add_listener(registry, &listener, NULL);
    if (wl_display_roundtrip(display) < 0 || !pointer || wl_display_roundtrip(display) < 0)
        return 1;
    puts("ready");
    fflush(stdout);
    char line[128], what[16];
    uint32_t now = 0;
    while (fgets(line, sizeof line, stdin)) {
        double x = 0, y = 0;
        if (sscanf(line, "%15s %lf %lf", what, &x, &y) < 1)
            continue;
        now += 8;
        if (!strcmp(what, "to"))
            zwlr_virtual_pointer_v1_motion_absolute(pointer, now, (uint32_t)x, (uint32_t)y, width, height);
        else if (!strcmp(what, "by"))
            zwlr_virtual_pointer_v1_motion(pointer, now, wl_fixed_from_double(x), wl_fixed_from_double(y));
        else if (!strcmp(what, "wheel")) {
            // Steps of a wheel, each in a frame of its own as a real one sends them.
            for (int step = 1; step < (int)x; step++) {
                zwlr_virtual_pointer_v1_axis(pointer, now, 0, wl_fixed_from_double(15));
                zwlr_virtual_pointer_v1_frame(pointer);
                now += 8;
            }
            zwlr_virtual_pointer_v1_axis(pointer, now, 0, wl_fixed_from_double(15));
        } else
            zwlr_virtual_pointer_v1_button(pointer, now, 0x110, !strcmp(what, "down"));
        zwlr_virtual_pointer_v1_frame(pointer);
        if (wl_display_roundtrip(display) < 0)
            return 1;
        puts("done");
        fflush(stdout);
    }
    return 0;
}
