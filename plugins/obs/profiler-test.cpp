// SPDX-License-Identifier: GPL-2.0-or-later
// Isolated Linux integration test. Uses libobs directly with no OBS profile,
// network, recording or stream output. Run inside xvfb-run.
#include "profiler.cpp"
#include <obs-nix-platform.h>
#include <X11/Xlib.h>
#include <cstdlib>
#include <cstdio>

static void check(bool ok, const char *what)
{
    if (!ok) {
        fprintf(stderr, "Failed: %s\n", what);
        std::exit(1);
    }
}

int main()
{
    XInitThreads();
    Display *display = XOpenDisplay(nullptr);
    check(display, "X display");
    obs_set_nix_platform(OBS_NIX_PLATFORM_X11_EGL);
    obs_set_nix_platform_display(display);
    check(obs_startup("en-US", nullptr, nullptr), "libobs");
    obs_video_info info{};
    info.graphics_module = "libobs-opengl.so";
    info.fps_num = 30;
    info.fps_den = 1;
    info.base_width = info.output_width = 320;
    info.base_height = info.output_height = 180;
    info.output_format = VIDEO_FORMAT_RGBA;
    check(obs_reset_video(&info) == OBS_VIDEO_SUCCESS, "libobs graphics");

    obs_source_info type{};
    type.type = OBS_SOURCE_TYPE_INPUT;
    type.id = "fixture";
    type.output_flags = OBS_SOURCE_VIDEO | OBS_SOURCE_CUSTOM_DRAW;
    type.get_name = [](void *) { return "Fixture"; };
    type.create = [](obs_data_t *, obs_source_t *s) -> void * { return s; };
    type.destroy = [](void *) {};
    type.get_width = [](void *) { return 320u; };
    type.get_height = [](void *) { return 180u; };
    type.video_render = [](void *, gs_effect_t *) { os_sleep_ms(2); };
    obs_register_source(&type);
    type.type = OBS_SOURCE_TYPE_FILTER;
    type.id = "fixture_filter";
    type.video_render = [](void *p, gs_effect_t *) {
        obs_source_skip_video_filter(static_cast<obs_source_t *>(p));
        os_sleep_ms(1);
    };
    obs_register_source(&type);
    auto *source = obs_source_create("fixture", "Test source", nullptr, nullptr);
    auto *filter = obs_source_create("fixture_filter", "Test filter", nullptr, nullptr);
    check(source && filter, "source and filter");
    obs_source_filter_add(source, filter);
    obs_set_output_source(0, source);

    auto *ticket = obs_data_create();
    auto *out = obs_data_create();
    streamerz::profile_begin(nullptr, ticket, nullptr);
    check(obs_data_get_int(ticket, "token") > 0, "sample started");
    streamerz::profile_begin(nullptr, out, nullptr);
    check(!strcmp(obs_data_get_string(out, "state"), "busy"), "reject concurrent start");
    streamerz::profile_read(out, out, nullptr);
    check(!strcmp(obs_data_get_string(out, "state"), "expired"), "reject wrong token");
    os_sleep_ms(1000);
    streamerz::profile_read(ticket, out, nullptr);
    printf("%s\n", obs_data_get_json(out));
    auto *rows = obs_data_get_array(out, "rows");
    check(rows && obs_data_array_count(rows) == 2, "one source and one enabled filter");
    auto *base = obs_data_array_item(rows, 0);
    auto *effect = obs_data_array_item(rows, 1);
    check(!strcmp(obs_data_get_string(base, "source"), "Test source"), "source name");
    check(!strcmp(obs_data_get_string(effect, "filter"), "Test filter"), "filter name");
    check(obs_data_get_int(base, "cpuNs") >= 1000000, "CPU render time");
    check(obs_data_get_int(effect, "cpuNs") >= 500000, "additional filter time");
    obs_data_release(base);
    obs_data_release(effect);
    obs_data_array_release(rows);
    os_sleep_ms(200);
    check(!source_profiler_get_result(source), "profiling stopped after reading");

    source_profiler_enable(true);
    os_sleep_ms(600);
    obs_data_clear(out);
    streamerz::profile_begin(nullptr, out, nullptr);
    check(!strcmp(obs_data_get_string(out, "state"), "ready"), "reuse existing profiler");
    os_sleep_ms(100);
    auto *timings = source_profiler_get_result(source);
    check(timings, "existing profiler still running");
    bfree(timings);
    source_profiler_enable(false);
    os_sleep_ms(200);
    streamerz::profile_begin(nullptr, ticket, nullptr);
    os_sleep_ms(4350);
    check(!source_profiler_get_result(source), "stop after abandoned sample");
    obs_data_release(ticket);
    obs_data_release(out);
    obs_set_output_source(0, nullptr);
    obs_source_filter_remove(source, filter);
    obs_source_release(filter);
    obs_source_release(source);
    obs_shutdown();
    XCloseDisplay(display);
}
