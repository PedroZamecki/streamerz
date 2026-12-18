// SPDX-License-Identifier: GPL-2.0-or-later
// Aitum Vertical's own scene links, read and written for Streamerz. Aitum keeps a link on the main
// scene, in its settings as "canvas": [{"width", "height", "scene"}] (the vertical canvas's size and
// its scene's name), and switches that canvas itself the moment the main scene changes. Written here
// exactly as Aitum's Link box writes it, on OBS's UI thread where Aitum reads and writes it too.
#include "streamerz.h"
#include <string>
#include <vector>

#if LIBOBS_API_MAJOR_VER >= 31
namespace {
constexpr size_t MAX_NAME = 1024;

bool on_main(obs_source_t *source)
{
    if (!source || !obs_source_is_scene(source))
        return false;
    obs_canvas_t *canvas = obs_source_get_canvas(source);
    obs_canvas_t *main = obs_get_main_canvas();
    const bool ok = canvas && canvas == main;
    obs_canvas_release(canvas);
    obs_canvas_release(main);
    return ok;
}

// The entry for this canvas size in a scene's links, or -1.
long long find(obs_data_array_t *links, long long width, long long height)
{
    const size_t count = links ? obs_data_array_count(links) : 0;
    for (size_t i = 0; i < count; i++) {
        obs_data_t *item = obs_data_array_item(links, i);
        if (!item)
            continue;
        const bool hit = obs_data_get_int(item, "width") == width && obs_data_get_int(item, "height") == height;
        obs_data_release(item);
        if (hit)
            return static_cast<long long>(i);
    }
    return -1;
}

std::string linked(obs_source_t *scene, long long width, long long height)
{
    obs_data_t *settings = obs_source_get_settings(scene);
    obs_data_array_t *links = obs_data_get_array(settings, "canvas");
    std::string name;
    if (const long long at = find(links, width, height); at >= 0) {
        obs_data_t *item = obs_data_array_item(links, static_cast<size_t>(at));
        name = obs_data_get_string(item, "scene");
        obs_data_release(item);
    }
    obs_data_array_release(links);
    obs_data_release(settings);
    return name;
}

// A canvas other than Main with this size holds a scene with this name.
struct Target {
    long long width, height;
    const std::string &name;
    bool found;
};

bool has_scene(void *param, obs_canvas_t *canvas)
{
    auto &t = *static_cast<Target *>(param);
    obs_canvas_t *main = obs_get_main_canvas();
    const bool is_main = canvas == main;
    obs_canvas_release(main);
    obs_video_info info{};
    if (is_main || !obs_canvas_get_video_info(canvas, &info) || info.base_width != t.width ||
        info.base_height != t.height)
        return true;
    obs_canvas_enum_scenes(
        canvas,
        [](void *param, obs_source_t *scene) {
            auto &t = *static_cast<Target *>(param);
            t.found = t.name == obs_source_get_name(scene);
            return !t.found;
        },
        &t);
    return !t.found;
}

struct Job {
    std::string uuid;
    long long width, height;
    std::string scene;
    std::vector<std::string> rows; // read: uuid, name and linked scene, three per scene
    const char *state = "failed";
    bool adopt = false;
};

void read_links(void *param)
{
    auto &job = *static_cast<Job *>(param);
    obs_enum_scenes(
        [](void *param, obs_source_t *scene) {
            auto &job = *static_cast<Job *>(param);
            if (on_main(scene)) {
                if (auto name = linked(scene, job.width, job.height); !name.empty()) {
                    job.rows.push_back(obs_source_get_uuid(scene));
                    job.rows.push_back(obs_source_get_name(scene));
                    job.rows.push_back(std::move(name));
                }
            }
            return true;
        },
        &job);
    job.state = "ready";
}

void write_link(void *param)
{
    auto &job = *static_cast<Job *>(param);
    obs_source_t *source = obs_get_source_by_uuid(job.uuid.c_str());
    if (!on_main(source)) {
        job.state = "no_scene";
        obs_source_release(source);
        return;
    }
    if (!job.scene.empty()) {
        Target target{job.width, job.height, job.scene, false};
        obs_enum_canvases(has_scene, &target);
        if (!target.found) {
            job.state = "no_vertical";
            obs_source_release(source);
            return;
        }
    }
    obs_data_t *settings = obs_source_get_settings(source);
    obs_data_array_t *links = obs_data_get_array(settings, "canvas");
    const long long at = find(links, job.width, job.height);
    // Adoption may race an edit in OBS. Check on the UI thread, directly
    // beside the write, so importing an old local link never overwrites it.
    if (job.adopt && (at >= 0 || job.scene.empty())) {
        obs_data_array_release(links);
        obs_data_release(settings);
        obs_source_release(source);
        job.state = "conflict";
        return;
    }
    if (job.scene.empty()) {
        if (at >= 0)
            obs_data_array_erase(links, static_cast<size_t>(at));
    } else {
        if (!links) {
            links = obs_data_array_create();
            obs_data_set_array(settings, "canvas", links);
        }
        obs_data_t *item = at >= 0 ? obs_data_array_item(links, static_cast<size_t>(at)) : obs_data_create();
        if (at < 0) {
            obs_data_set_int(item, "width", job.width);
            obs_data_set_int(item, "height", job.height);
            obs_data_array_push_back(links, item);
        }
        obs_data_set_string(item, "scene", job.scene.c_str());
        obs_data_release(item);
    }
    obs_data_array_release(links);
    obs_data_release(settings);
    // Said back as it now reads, so Streamerz trusts what OBS holds, not what it sent.
    job.scene = linked(source, job.width, job.height);
    obs_source_release(source);
    job.state = "ready";
}

bool size_of(obs_data_t *in, Job &job)
{
    job.width = obs_data_get_int(in, "width");
    job.height = obs_data_get_int(in, "height");
    return job.width > 0 && job.height > 0 && job.width <= 16384 && job.height <= 16384;
}
} // namespace

namespace streamerz {
void scene_links(obs_data_t *in, obs_data_t *out, void *)
{
    Job job{};
    if (!size_of(in, job)) {
        obs_data_set_string(out, "state", "invalid");
        return;
    }
    obs_queue_task(OBS_TASK_UI, read_links, &job, true);
    obs_data_set_string(out, "state", job.state);
    obs_data_array_t *rows = obs_data_array_create();
    for (size_t i = 0; i + 2 < job.rows.size(); i += 3) {
        obs_data_t *row = obs_data_create();
        obs_data_set_string(row, "sceneUuid", job.rows[i].c_str());
        obs_data_set_string(row, "sceneName", job.rows[i + 1].c_str());
        obs_data_set_string(row, "scene", job.rows[i + 2].c_str());
        obs_data_array_push_back(rows, row);
        obs_data_release(row);
    }
    obs_data_set_array(out, "links", rows);
    obs_data_array_release(rows);
}

void scene_link(obs_data_t *in, obs_data_t *out, void *adopt)
{
    Job job{};
    job.adopt = adopt != nullptr;
    job.uuid = obs_data_get_string(in, "sceneUuid");
    job.scene = obs_data_get_string(in, "scene");
    if (!size_of(in, job) || job.uuid.empty() || job.uuid.size() > 64 || job.scene.size() > MAX_NAME) {
        obs_data_set_string(out, "state", "invalid");
        return;
    }
    obs_queue_task(OBS_TASK_UI, write_link, &job, true);
    obs_data_set_string(out, "state", job.state);
    obs_data_set_string(out, "scene", job.scene.c_str());
}
} // namespace streamerz
#else
namespace streamerz {
// OBS before 31 has no canvases, and Aitum Vertical needs them.
void scene_links(obs_data_t *, obs_data_t *out, void *)
{
    obs_data_set_string(out, "state", "unsupported");
}
void scene_link(obs_data_t *, obs_data_t *out, void *)
{
    obs_data_set_string(out, "state", "unsupported");
}
} // namespace streamerz
#endif
