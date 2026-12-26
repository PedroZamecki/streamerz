// Only for the nested test compositor. Aquamarine 0.16 requests xdg_wm_base 6
// even when the host Sway offers only 5. The nested output needs no v6 events.
// Forward the other variadic Wayland calls unchanged (GCC).
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdarg.h>
#include <string.h>
#include <wayland-client.h>

struct wl_proxy *wl_proxy_marshal_flags(struct wl_proxy *proxy, uint32_t op, const struct wl_interface *iface,
                                        uint32_t version, uint32_t flags, ...) {
    void *args = __builtin_apply_args();
    static typeof(wl_proxy_marshal_flags) *send;
    if (!send)
        send = dlsym(RTLD_NEXT, "wl_proxy_marshal_flags");
    if (iface && version == 6 && !strcmp(iface->name, "xdg_wm_base") && !strcmp(wl_proxy_get_class(proxy), "wl_registry")) {
        va_list ap;
        va_start(ap, flags);
        uint32_t name = va_arg(ap, uint32_t);
        va_end(ap);
        return send(proxy, op, iface, 5, flags, name, iface->name, 5u, NULL);
    }
    __builtin_return(__builtin_apply((void (*)())send, args, 128));
}
