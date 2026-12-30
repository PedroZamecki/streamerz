// The desktop bridge contract, described in protocol/v2.schema.json.

export const PROTOCOL = 2;
export const FEATURES = ["relay", "moderation_handoff", "telemetry", "once", "resume", "diagnostics"];
export const DEFAULT_PORT = 8080;
export const BRIDGE_PATH = "/streamerz/tiktok";
export const ENDPOINT_RE = /^ws:\/\/(127\.0\.0\.1|localhost|\[::1\]):(\d{1,5})\/streamerz\/tiktok$/;
export const TOKEN_RE = /^[0-9a-f]{64}$/;
export const POPUP_PORT = "popup.v1";
export const RELAY_PORT = "relay.v1";

// Asked for only when the moderation bridge is turned on, in builds that include it.
export const MODERATION_ACCESS = {
  permissions: ["scripting"],
  origins: ["https://www.twitch.tv/*", "https://dashboard.twitch.tv/*", "https://www.youtube.com/*"],
};
