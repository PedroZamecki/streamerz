// SPDX-License-Identifier: GPL-2.0-or-later
// The Streamerz module for OBS: requests on OBS's own WebSocket server (vendor "streamerz"). It opens
// no port and runs nothing until Streamerz asks.
#pragma once
#include <obs-module.h>

namespace streamerz {
// What this build answers, so Streamerz can ask before it relies on a request.
constexpr int VERSION = 2;

// One source profiling sample (profiler.cpp).
void profile_begin(obs_data_t *in, obs_data_t *out, void *);
void profile_read(obs_data_t *in, obs_data_t *out, void *);
void profile_stop();

// Aitum Vertical's own scene links (links.cpp).
void scene_links(obs_data_t *in, obs_data_t *out, void *);
void scene_link(obs_data_t *in, obs_data_t *out, void *);
} // namespace streamerz
