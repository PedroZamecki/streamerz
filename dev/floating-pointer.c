// Headless Sway has no mouse. Give its private seat a pointer so clients
// receive the clicks from swaymsg. Never connect to the desktop in use.
#include "pointer.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static struct zwlr_virtual_pointer_v1 *pointer;
static void global(void *data, struct wl_registry *registry, uint32_t id,
                   const char *name, uint32_t version) {
    if (!strcmp(name, zwlr_virtual_pointer_manager_v1_interface.name)) {
        struct zwlr_virtual_pointer_manager_v1 *manager =
            wl_registry_bind(registry, id, &zwlr_virtual_pointer_manager_v1_interface, 1);
        pointer = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(manager, NULL);
    }
}
static void removed(void *data, struct wl_registry *registry, uint32_t id) {}
int main(void) {
    if (!getenv("STREAMERZ_PRIVATE_SWAY"))
        return 1;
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
    while (wl_display_dispatch(display) != -1) {}
    return 0;
}
