// SPDX-License-Identifier: GPL-2.0-or-later
// Isolated Linux test of the scene link requests: libobs alone, a main scene and a vertical canvas,
// no OBS profile, network or output. Run inside xvfb-run.
#include "links.cpp"
#include <obs-nix-platform.h>
#include <X11/Xlib.h>
#include <cstdio>
#include <cstdlib>
#include <cstring>

static void check(bool ok, const char *what)
{
    if (!ok) {
        fprintf(stderr, "Failed: %s\n", what);
        std::exit(1);
    }
}

// OBS runs UI tasks on its window's thread; here there is only this one.
static void direct(obs_task_t task, void *param, bool)
{
    task(param);
}

static obs_data_t *ask(void (*request)(obs_data_t *, obs_data_t *, void *), const char *json)
{
    obs_data_t *in = obs_data_create_from_json(json);
    obs_data_t *out = obs_data_create();
    request(in, out, nullptr);
    obs_data_release(in);
    return out;
}

static bool state(obs_data_t *out, const char *expected)
{
    const bool ok = !strcmp(obs_data_get_string(out, "state"), expected);
    obs_data_release(out);
    return ok;
}

static std::string links_of(obs_source_t *scene)
{
    obs_data_t *settings = obs_source_get_settings(scene);
    obs_data_array_t *links = obs_data_get_array(settings, "canvas");
    std::string json = "[";
    for (size_t i = 0; links && i < obs_data_array_count(links); i++) {
        obs_data_t *item = obs_data_array_item(links, i);
        char row[256];
        snprintf(row, sizeof row, "%s%lld,%lld,%s", i ? ";" : "", obs_data_get_int(item, "width"),
                 obs_data_get_int(item, "height"), obs_data_get_string(item, "scene"));
        json += row;
        obs_data_release(item);
    }
    obs_data_array_release(links);
    obs_data_release(settings);
    return json + "]";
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
    obs_set_ui_task_handler(direct);

    obs_video_info tall = info;
    tall.base_width = tall.output_width = 180;
    tall.base_height = tall.output_height = 320;
    obs_canvas_t *vertical = obs_canvas_create("Vertical", &tall, PROGRAM);
    check(vertical, "vertical canvas");
    obs_scene_t *v_game = obs_canvas_scene_create(vertical, "Vertical Game");
    obs_scene_t *v_brb = obs_canvas_scene_create(vertical, "Vertical BRB");
    obs_scene_t *game = obs_scene_create("Game");
    check(v_game && v_brb && game, "scenes");
    obs_source_t *main = obs_scene_get_source(game);
    const std::string uuid = obs_source_get_uuid(main);
    char json[512];

    // A link to another canvas size stays as it was.
    obs_data_t *settings = obs_source_get_settings(main);
    obs_data_t *other = obs_data_create_from_json("{\"canvas\":[{\"width\":720,\"height\":1280,\"scene\":\"Old\"}]}");
    obs_data_apply(settings, other);
    obs_data_release(other);
    obs_data_release(settings);

    snprintf(json, sizeof json, "{\"sceneUuid\":\"%s\",\"width\":180,\"height\":320,\"scene\":\"Vertical Game\"}",
             uuid.c_str());
    obs_data_t *out = ask(streamerz::scene_link, json);
    check(!strcmp(obs_data_get_string(out, "scene"), "Vertical Game"), "said back as written");
    check(state(out, "ready"), "link written");
    check(links_of(main) == "[720,1280,Old;180,320,Vertical Game]", "Aitum's own format");

    snprintf(json, sizeof json, "{\"sceneUuid\":\"%s\",\"width\":180,\"height\":320,\"scene\":\"Vertical BRB\"}",
             uuid.c_str());
    auto *adopt = obs_data_create_from_json(json);
    out = obs_data_create();
    streamerz::scene_link(adopt, out, adopt);
    obs_data_release(adopt);
    check(state(out, "conflict"), "adoption refused an existing link");
    check(links_of(main) == "[720,1280,Old;180,320,Vertical Game]", "adoption preserved the OBS edit");
    check(state(ask(streamerz::scene_link, json), "ready"), "link changed");
    check(links_of(main) == "[720,1280,Old;180,320,Vertical BRB]", "one entry per canvas size");

    out = ask(streamerz::scene_links, "{\"width\":180,\"height\":320}");
    obs_data_array_t *rows = obs_data_get_array(out, "links");
    check(rows && obs_data_array_count(rows) == 1, "one main scene linked");
    obs_data_t *row = obs_data_array_item(rows, 0);
    check(uuid == obs_data_get_string(row, "sceneUuid"), "by its id");
    check(!strcmp(obs_data_get_string(row, "sceneName"), "Game"), "with its name");
    check(!strcmp(obs_data_get_string(row, "scene"), "Vertical BRB"), "to the vertical scene");
    obs_data_release(row);
    obs_data_array_release(rows);
    check(state(out, "ready"), "links read");

    snprintf(json, sizeof json, "{\"sceneUuid\":\"%s\",\"width\":180,\"height\":320,\"scene\":\"Nowhere\"}",
             uuid.c_str());
    check(state(ask(streamerz::scene_link, json), "no_vertical"), "a missing vertical scene");
    snprintf(json, sizeof json, "{\"sceneUuid\":\"%s\",\"width\":180,\"height\":320,\"scene\":\"Vertical Game\"}",
             obs_source_get_uuid(obs_scene_get_source(v_game)));
    check(state(ask(streamerz::scene_link, json), "no_scene"), "a vertical scene is never the main one");
    check(state(ask(streamerz::scene_link, "{\"sceneUuid\":\"x\",\"width\":0,\"height\":320,\"scene\":\"\"}"),
                "invalid"),
          "a canvas with no size");
    check(links_of(main) == "[720,1280,Old;180,320,Vertical BRB]", "refused changes write nothing");

    snprintf(json, sizeof json, "{\"sceneUuid\":\"%s\",\"width\":180,\"height\":320,\"scene\":\"\"}", uuid.c_str());
    check(state(ask(streamerz::scene_link, json), "ready"), "unlinked");
    check(links_of(main) == "[720,1280,Old]", "only this canvas's link goes");

    obs_scene_release(game);
    obs_scene_release(v_brb);
    obs_scene_release(v_game);
    obs_canvas_remove(vertical);
    obs_canvas_release(vertical);
    obs_shutdown();
    XCloseDisplay(display);
    puts("links: ok");
}
