// SPDX-License-Identifier: GPL-2.0-or-later
// Streamerz source profiling through OBS's existing WebSocket server.
#include <obs-module.h>
#include <obs-websocket-api.h>
#include <util/platform.h>
#include <mutex>

OBS_DECLARE_MODULE()

#if __has_include(<util/source-profiler.h>)
#include <util/source-profiler.h>
#else
// Some OBS packages export the profiler without installing the header.
// Read the stable timing prefix of the result allocated by libobs. Never
// provide a caller-sized buffer to a different version of the library.
#if LIBOBS_API_MAJOR_VER < 31 || LIBOBS_API_MAJOR_VER > 33
#error Build against an OBS SDK with util/source-profiler.h
#endif
struct profiler_result {
    uint64_t tick_avg, tick_max, render_avg, render_max, render_gpu_avg, render_gpu_max;
    uint64_t render_sum, render_gpu_sum;
};
extern "C" {
void source_profiler_enable(bool);
void source_profiler_gpu_enable(bool);
profiler_result *source_profiler_get_result(obs_source_t *);
}
#endif

namespace {
std::mutex session;
uint64_t started = 0;

struct Snapshot {
    obs_data_array_t *rows;
    bool truncated;
    bool has_sources;
};

void add(Snapshot &snap, obs_source_t *source, obs_source_t *filter)
{
    if (obs_data_array_count(snap.rows) >= 512) {
        snap.truncated = true;
        return;
    }
    auto *t = source_profiler_get_result(filter ? filter : source);
    if (!t)
        return;
    // Synchronous filters render their target inside their own render call.
    // Report just the additional work for this filter, with no underflow.
    if (filter && !(obs_source_get_output_flags(filter) & OBS_SOURCE_ASYNC)) {
        auto *target = obs_filter_get_target(filter);
        while (target && !obs_source_enabled(target))
            target = obs_filter_get_target(target);
        if (target) {
            if (auto *inner = source_profiler_get_result(target)) {
                t->render_sum = t->render_sum > inner->render_sum ? t->render_sum - inner->render_sum : 0;
                t->render_gpu_sum = t->render_gpu_sum > inner->render_gpu_sum ? t->render_gpu_sum - inner->render_gpu_sum : 0;
                bfree(inner);
            }
        }
    }
    auto *row = obs_data_create();
    obs_data_set_string(row, "source", obs_source_get_name(source));
    obs_data_set_string(row, "filter", filter ? obs_source_get_name(filter) : "");
    obs_data_set_int(row, "tickNs", t->tick_avg);
    obs_data_set_int(row, "cpuNs", t->render_sum);
    obs_data_set_int(row, "gpuNs", t->render_gpu_sum);
    obs_data_array_push_back(snap.rows, row);
    obs_data_release(row);
    bfree(t);
}

bool visit(void *param, obs_source_t *source)
{
    auto &snap = *static_cast<Snapshot *>(param);
    snap.has_sources = true;
    add(snap, source, nullptr);
    obs_source_enum_filters(source, [](obs_source_t *parent, obs_source_t *filter, void *ctx) {
        if (obs_source_enabled(filter))
            add(*static_cast<Snapshot *>(ctx), parent, filter);
    }, param);
    return !snap.truncated;
}

bool snapshot(obs_data_t *out)
{
    obs_video_info info{};
    if (!obs_get_video_info(&info) || !info.fps_num)
        return false;
    Snapshot snap{obs_data_array_create(), false, false};
    obs_enum_sources(visit, &snap);
    const bool available = !snap.has_sources || obs_data_array_count(snap.rows) > 0;
    if (available) {
        obs_data_set_double(out, "budgetMs", 1000.0 * info.fps_den / info.fps_num);
        obs_data_set_bool(out, "truncated", snap.truncated);
        obs_data_set_array(out, "rows", snap.rows);
        obs_data_set_string(out, "state", "ready");
    }
    obs_data_array_release(snap.rows);
    return available;
}

void expire(void *, float);

void stop()
{
    if (started) {
        source_profiler_gpu_enable(false);
        source_profiler_enable(false);
        started = 0;
        obs_remove_tick_callback(expire, nullptr);
    }
}

// The client may disappear. This callback exists only during a sample.
// Never wait on a WebSocket handler from the OBS graphics thread.
void expire(void *, float)
{
    std::unique_lock lock(session, std::try_to_lock);
    if (lock && started && os_gettime_ns() - started >= 4'000'000'000ULL)
        stop();
}

void begin(obs_data_t *, obs_data_t *out, void *)
{
    std::lock_guard lock(session);
    if (started) {
        obs_data_set_string(out, "state", "busy");
        return;
    }
    // Leave an existing Source Profiler session running with its own settings.
    if (snapshot(out))
        return;
    started = os_gettime_ns();
    obs_add_tick_callback(expire, nullptr);
    source_profiler_enable(true);
    // OBS OpenGL does not provide timer ranges. Only start GPU timers
    // on Direct3D, where per-source GPU counters are available.
#ifdef _WIN32
    obs_enter_graphics();
    const bool gpu = gs_get_device_type() == GS_DEVICE_DIRECT3D_11;
    obs_leave_graphics();
    source_profiler_gpu_enable(gpu);
#endif
    obs_data_set_int(out, "token", started);
}

void read_sample(obs_data_t *in, obs_data_t *out, void *)
{
    std::lock_guard lock(session);
    if (!started || started != static_cast<uint64_t>(obs_data_get_int(in, "token"))) {
        obs_data_set_string(out, "state", "expired");
        return;
    }
    obs_data_set_int(out, "token", started);
    if (!snapshot(out))
        obs_data_set_string(out, "state", "empty");
    stop();
}
}

const char *obs_module_name()
{
    return "Streamerz Profiler";
}

bool obs_module_load()
{
    return true;
}

void obs_module_post_load()
{
    auto vendor = obs_websocket_register_vendor("streamerz-profiler");
    if (!vendor || !obs_websocket_vendor_register_request(vendor, "begin", begin, nullptr) ||
        !obs_websocket_vendor_register_request(vendor, "read", read_sample, nullptr))
        blog(LOG_WARNING, "Streamerz Profiler could not register with obs-websocket");
}

void obs_module_unload()
{
    std::lock_guard lock(session);
    stop();
}
