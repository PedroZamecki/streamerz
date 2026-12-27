// floating-motion.py: grabs at X,Y (points) and moves as a hand does, films every frame, prints both paths.
#define _GNU_SOURCE
#include "wlr-screencopy.h"
#include "wlr-virtual-pointer.h"
#include <math.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
static struct wl_shm *shm;
static struct wl_output *out;
static struct zwlr_screencopy_manager_v1 *sc;
static struct zwlr_virtual_pointer_manager_v1 *vm;
static struct wl_buffer *buf;
static unsigned char *px;
static int w, h, st, ready_, failed;
static double at;
static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}
static void g(void *d, struct wl_registry *r, uint32_t id, const char *i, uint32_t v) {
    if (!strcmp(i, "wl_shm"))
        shm = wl_registry_bind(r, id, &wl_shm_interface, 1);
    if (!strcmp(i, "wl_output") && !out)
        out = wl_registry_bind(r, id, &wl_output_interface, 1);
    if (!strcmp(i, "zwlr_screencopy_manager_v1"))
        sc = wl_registry_bind(r, id, &zwlr_screencopy_manager_v1_interface, 1);
    if (!strcmp(i, "zwlr_virtual_pointer_manager_v1"))
        vm = wl_registry_bind(r, id, &zwlr_virtual_pointer_manager_v1_interface, 1);
}
static void gr(void *d, struct wl_registry *r, uint32_t id) {}
static void fb(void *d, struct zwlr_screencopy_frame_v1 *f, uint32_t fm, uint32_t W, uint32_t H, uint32_t S) {
    if (!buf) {
        w = W;
        h = H;
        st = S;
        if (fm != WL_SHM_FORMAT_ARGB8888 && fm != WL_SHM_FORMAT_XRGB8888)
            exit(3);
        int fd = memfd_create("f", 0);
        if (fd < 0 || ftruncate(fd, S * H) < 0)
            exit(3);
        px = mmap(0, S * H, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
        if (px == MAP_FAILED)
            exit(3);
        struct wl_shm_pool *p = wl_shm_create_pool(shm, fd, S * H);
        buf = wl_shm_pool_create_buffer(p, 0, W, H, S, fm);
        wl_shm_pool_destroy(p);
        close(fd);
    }
    zwlr_screencopy_frame_v1_copy(f, buf);
}
static void ff(void *d, struct zwlr_screencopy_frame_v1 *f, uint32_t x) {}
static void fr(void *d, struct zwlr_screencopy_frame_v1 *f, uint32_t hi, uint32_t lo, uint32_t ns) {
    at = (((uint64_t)hi << 32) | lo) * 1e3 + ns / 1e6;
    ready_ = 1;
    zwlr_screencopy_frame_v1_destroy(f);
}
static void fx(void *d, struct zwlr_screencopy_frame_v1 *f) {
    failed++;
    ready_ = 1;
    at = 0;
    zwlr_screencopy_frame_v1_destroy(f);
}
static const struct zwlr_screencopy_frame_v1_listener fl = {fb, ff, fr, fx};
static int lit(int x, int y) {
    unsigned char *p = px + y * st + x * 4;
    return p[0] + p[1] + p[2] > 60;
}
static void box(int *L, int *T, int resize) {
    memset(px, 0, st * 60);
    *L = *T = -1;
    if (resize) {
        for (int x = w - 1; x >= 0 && *L < 0; x--)
            for (int y = 0; y < h; y += 3)
                if (lit(x, y)) {
                    *L = x;
                    break;
                }
        for (int y = h - 1; y >= 0 && *T < 0; y--)
            for (int x = 0; x < w; x += 3)
                if (lit(x, y)) {
                    *T = y;
                    break;
                }
        return;
    }
    for (int x = 0; x < w && *L < 0; x++)
        for (int y = 0; y < h; y += 3)
            if (lit(x, y)) {
                *L = x;
                break;
            }
    for (int y = 0; y < h && *T < 0; y++)
        for (int x = 0; x < w; x += 3)
            if (lit(x, y)) {
                *T = y;
                break;
            }
}
static double tri(double t, double period) {
    double p = fmod(t, period) / period;
    return p < .5 ? p * 2 : 2 - p * 2;
}
int main(int c, char **v) {
    if (c != 9 || !getenv("STREAMERZ_PRIVATE_SWAY"))
        return 1;
    int W = atoi(v[1]), H = atoi(v[2]);
    double x0 = atof(v[3]), y0 = atof(v[4]);
    int button = strtol(v[5], 0, 0);
    double speed = atof(v[6]), scale = atof(v[7]);
    int resize = atoi(v[8]);
    struct wl_display *d = wl_display_connect(NULL);
    if (!d)
        return 1;
    struct wl_registry *r = wl_display_get_registry(d);
    static const struct wl_registry_listener rl = {g, gr};
    wl_registry_add_listener(r, &rl, 0);
    wl_display_roundtrip(d);
    wl_display_roundtrip(d);
    if (!sc || !vm || !out) {
        fprintf(stderr, "missing %p %p %p\n", sc, vm, out);
        return 1;
    }
    struct zwlr_virtual_pointer_v1 *p = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(vm, NULL);
#define T ((uint32_t)now())
    zwlr_virtual_pointer_v1_motion_absolute(p, T, x0 + 3, y0, W, H);
    zwlr_virtual_pointer_v1_frame(p);
    wl_display_roundtrip(d);
    usleep(300000);
    zwlr_virtual_pointer_v1_motion_absolute(p, T, x0, y0, W, H);
    zwlr_virtual_pointer_v1_frame(p);
    wl_display_roundtrip(d);
    usleep(100000);
    zwlr_virtual_pointer_v1_button(p, T, button, 1);
    zwlr_virtual_pointer_v1_frame(p);
    wl_display_roundtrip(d);
    usleep(60000);
    double start = now() + 100, next = start, X = 0, Y = 0, span = resize ? 320 : 500, period = 2 * span / speed * 1000;
    int up = 0, waiting = 0;
    while (now() < start + 3600) {
        if (!waiting) {
            ready_ = 0;
            waiting = 1;
            zwlr_screencopy_frame_v1_add_listener(zwlr_screencopy_manager_v1_capture_output(sc, 0, out), &fl, 0);
        }
        double t = now();
        if (t >= next) {
            next += 8;
            double run = t - start < 3000 ? t - start : 3000, nx = span * tri(run, period),
                   ny = 200 * tri(run, period * 1.7);
            if (t - start < 3000) {
                zwlr_virtual_pointer_v1_motion(p, T, wl_fixed_from_double(nx - X), wl_fixed_from_double(ny - Y));
                zwlr_virtual_pointer_v1_frame(p);
                X += wl_fixed_to_double(wl_fixed_from_double(nx - X));
                Y += wl_fixed_to_double(wl_fixed_from_double(ny - Y));
                printf("P %.2f %.2f %.2f\n", t, X, Y);
            } else if (!up) {
                up = 1;
                zwlr_virtual_pointer_v1_button(p, T, button, 0);
                zwlr_virtual_pointer_v1_frame(p);
                printf("U %.2f\n", t);
            }
        }
        wl_display_flush(d);
        struct pollfd pf = {wl_display_get_fd(d), POLLIN, 0};
        int ms = (int)ceil(next - now());
        poll(&pf, 1, ms > 0 ? ms : 0);
        if (pf.revents) {
            if (wl_display_dispatch(d) < 0)
                return 2;
        }
        if (ready_ && waiting) {
            waiting = 0;
            if (!at)
                continue;
            int L, Tt;
            box(&L, &Tt, resize);
            printf("F %.2f %.2f %.2f %.2f\n", at, L / scale, Tt / scale, now());
        }
    }
    return failed ? 2 : 0;
}
