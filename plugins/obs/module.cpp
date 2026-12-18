// SPDX-License-Identifier: GPL-2.0-or-later
#include "streamerz.h"
#include <obs-websocket-api.h>

OBS_DECLARE_MODULE()

namespace {
void version(obs_data_t *, obs_data_t *out, void *)
{
    obs_data_set_int(out, "version", streamerz::VERSION);
    obs_data_set_string(out, "build", STREAMERZ_BUILD);
    obs_data_set_bool(out, "profiling", true);
#if LIBOBS_API_MAJOR_VER >= 31
    obs_data_set_bool(out, "links", true);
    obs_data_set_bool(out, "adopt", true);
#else
    obs_data_set_bool(out, "links", false);
#endif
}
} // namespace

const char *obs_module_name()
{
    return "Streamerz";
}

bool obs_module_load()
{
    return true;
}

void obs_module_post_load()
{
    auto vendor = obs_websocket_register_vendor("streamerz");
    const bool ok = vendor && obs_websocket_vendor_register_request(vendor, "version", version, nullptr) &&
                    obs_websocket_vendor_register_request(vendor, "profile_begin", streamerz::profile_begin, nullptr) &&
                    obs_websocket_vendor_register_request(vendor, "profile_read", streamerz::profile_read, nullptr) &&
                    obs_websocket_vendor_register_request(vendor, "scene_links", streamerz::scene_links, nullptr) &&
                    obs_websocket_vendor_register_request(vendor, "scene_adopt", streamerz::scene_link, vendor) &&
                    obs_websocket_vendor_register_request(vendor, "scene_link", streamerz::scene_link, nullptr);
    if (!ok)
        blog(LOG_WARNING, "Streamerz could not register with obs-websocket");
}

void obs_module_unload()
{
    streamerz::profile_stop();
}
