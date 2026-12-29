#!/usr/bin/env python3
"""Local Fake OBS WebSocket v5 server for automated testing and offline UI development.

Implements RFC 6455 WebSockets and obs-websocket v5 (opcodes 0, 1, 2, 3, 5, 6, 7, 8, 9)
with SHA-256 challenge-response authentication using only the Python 3 standard library.

Library usage:
    async with FakeObsServer(port=0, password="secret", plugins={"source-clone"}) as obs:
        ...

CLI usage:
    python3 -P dev/fake_obs.py --port 4455 --plugins all
"""

from __future__ import annotations

import argparse
import asyncio
import base64
from collections.abc import Iterable
import copy
from dataclasses import dataclass, field
import hashlib
import hmac
import json
import math
from pathlib import Path
import secrets
import signal
import struct
import sys
import time
from typing import Any
import uuid
import zlib

WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"

# obs-websocket v5 opcodes
OP_HELLO = 0
OP_IDENTIFY = 1
OP_IDENTIFIED = 2
OP_REIDENTIFY = 3
OP_EVENT = 5
OP_REQUEST = 6
OP_REQUEST_RESPONSE = 7
OP_REQUEST_BATCH = 8
OP_REQUEST_BATCH_RESPONSE = 9

# obs-websocket v5 status codes
STATUS_SUCCESS = 100
STATUS_MISSING_REQUEST_TYPE = 203
STATUS_UNKNOWN_REQUEST_TYPE = 204
STATUS_GENERIC_ERROR = 205
STATUS_UNSUPPORTED_REQUEST_BATCH_EXECUTION_TYPE = 206
STATUS_NOT_READY = 207
STATUS_MISSING_REQUEST_FIELD = 300
STATUS_MISSING_REQUEST_DATA = 301
STATUS_INVALID_REQUEST_FIELD = 400
STATUS_OUTPUT_RUNNING = 500
STATUS_OUTPUT_NOT_RUNNING = 501
STATUS_OUTPUT_PAUSED = 502
STATUS_OUTPUT_NOT_PAUSED = 503
STATUS_OUTPUT_DISABLED = 504
STATUS_STUDIO_MODE_ACTIVE = 505
STATUS_STUDIO_MODE_NOT_ACTIVE = 506
STATUS_RESOURCE_NOT_FOUND = 600
STATUS_RESOURCE_ALREADY_EXISTS = 601
STATUS_INVALID_RESOURCE_TYPE = 602
STATUS_NOT_ENOUGH_RESOURCES = 603
STATUS_INVALID_RESOURCE_STATE = 604
STATUS_REQUEST_PROCESSING_FAILED = 700

# obs-websocket v5 close codes
CLOSE_NORMAL = 1000
CLOSE_UNSUPPORTED_OP = 4004
CLOSE_MISSING_DATA_FIELD = 4005
CLOSE_INVALID_DATA_FIELD_TYPE = 4006
CLOSE_NOT_IDENTIFIED = 4007
CLOSE_ALREADY_IDENTIFIED = 4008
CLOSE_AUTHENTICATION_FAILED = 4009
CLOSE_UNSUPPORTED_RPC_VERSION = 4010

# Event subscription bitmasks
EVENT_GENERAL = 1 << 0
EVENT_CONFIG = 1 << 1
EVENT_SCENES = 1 << 2
EVENT_INPUTS = 1 << 3
EVENT_TRANSITIONS = 1 << 4
EVENT_FILTERS = 1 << 5
EVENT_OUTPUTS = 1 << 6
EVENT_SCENE_ITEMS = 1 << 7
EVENT_MEDIA_INPUTS = 1 << 8
EVENT_VENDORS = 1 << 9
EVENT_UI = 1 << 10
EVENT_ALL = 2047

ALL_PLUGINS = frozenset({
    "aitum-vertical",
    "aitum-multistream",
    "aitum-suite",
    "source-clone",
    "advanced-masks",
    "move-transition",
    "multi-rtmp",
    "streamerz-face",
})

VALID_PLUGINS = ALL_PLUGINS | frozenset({"multi-rtmp-fork"})

BASE_INPUT_KINDS = [
    "browser_source",
    "color_source_v3",
    "ffmpeg_source",
    "game_capture",
    "image_source",
    "monitor_capture",
    "pulse_input_capture",
    "pulse_output_capture",
    "text_ft2_source_v2",
    "v4l2_input",
    "window_capture",
]

BASE_FILTER_KINDS = [
    "chroma_key_filter_v2",
    "color_filter_v2",
    "color_key_filter_v2",
    "compressor_filter",
    "crop_filter",
    "expander_filter",
    "gain_filter",
    "limiter_filter",
    "luma_key_filter_v2",
    "mask_filter_v2",
    "noise_gate_filter",
    "noise_suppress_filter_v2",
    "sharpness_filter_v2",
]

BASE_TRANSITION_KINDS = [
    "cut_transition",
    "fade_transition",
    "fade_to_color_transition",
    "luma_wipe_transition",
    "slide_transition",
    "stinger_transition",
    "swipe_transition",
]

PRIVACY_SENTINEL_MARKER = b"FAKE_OBS_SCREENSHOT_SENTINEL"


def compute_obs_auth(password: str, salt: str, challenge: str) -> str:
    """Compute the obs-websocket v5 SHA-256 challenge-response string."""
    secret = base64.b64encode(hashlib.sha256((password + salt).encode("utf-8")).digest()).decode("ascii")
    return base64.b64encode(hashlib.sha256((secret + challenge).encode("utf-8")).digest()).decode("ascii")


def _png_chunk(chunk_type: bytes, data: bytes) -> bytes:
    crc = zlib.crc32(chunk_type + data) & 0xFFFFFFFF
    return struct.pack(">I", len(data)) + chunk_type + data + struct.pack(">I", crc)


def build_sentinel_png(marker: bytes = PRIVACY_SENTINEL_MARKER) -> bytes:
    """Build a valid deterministic 1x1 PNG embedding a privacy sentinel text chunk."""
    sig = b"\x89PNG\r\n\x1a\n"
    ihdr = _png_chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 6, 0, 0, 0))
    text = _png_chunk(b"tEXt", b"Streamerz-Privacy-Sentinel\x00" + marker)
    raw_scanline = b"\x00\xff\x00\xff\xff"
    idat = _png_chunk(b"IDAT", zlib.compress(raw_scanline, level=9))
    iend = _png_chunk(b"IEND", b"")
    return sig + ihdr + text + idat + iend


SENTINEL_PNG_BYTES = build_sentinel_png()
SENTINEL_PNG_DATA_URI = "data:image/png;base64," + base64.b64encode(SENTINEL_PNG_BYTES).decode("ascii")
# A 160x90 colour-bar JPEG: what the window's live preview gets for any scene asked as jpg.
TEST_PATTERN_JPEG_DATA_URI = "data:image/jpeg;base64," + (
    "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAA0JCgsKCA0LCgsODg0PEyAVExISEyccHhcgLikxMC4pLSwzOko+MzZGNywtQFdB"
    "RkxOUlNSMj5aYVpQYEpRUk//2wBDAQ4ODhMREyYVFSZPNS01T09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09P"
    "T09PT09PT09PT09PT0//wAARCABaAKADASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAA"
    "AgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6"
    "Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXG"
    "x8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREA"
    "AgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5"
    "OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPE"
    "xcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwDp6KKKAGTf6pqq1am/1TVVr53N/wCOvT9W"
    "bU9gqve/6kf71WKr3v8AqR/vVhlv+9w9TmzD/dp+hRooor7s+LIbn+H8agqe5/h/GoK+WzL/AHmXy/JG8PhCqV7/AK4f7tXa"
    "pXv+uH+7XTkn+9r0Z7/Dv++r0ZXooor7M+/Ks3+tao6km/1rVHXx+K/jz9X+Z0R2CsyX/XP/ALxrTrMl/wBc/wDvGvZ4f/iT"
    "9DxM8/hw9RtFFFfUnzZ7RRRRXxB0jJv9U1VatTf6pqq187m/8den6s2p7BVe9/1I/wB6rFV73/Uj/erDLf8Ae4epzZh/u0/Q"
    "o0UUV92fFkNz/D+NQVPc/wAP41BXy2Zf7zL5fkjeHwhVK9/1w/3au1Svf9cP92unJP8Ae16M9/h3/fV6Mr0UUV9mfflWb/Wt"
    "UdSTf61qjr4/Ffx5+r/M6I7BWZL/AK5/941p1mS/65/9417PD/8AEn6HiZ5/Dh6jaKKK+pPmz2iiiiviDpGTf6pqq1am/wBU"
    "1Va+dzf+OvT9WbU9gqve/wCpH+9Viq97/qR/vVhlv+9w9TmzD/dp+hRooor7s+LIbn+H8agqe5/h/GoK+WzL/eZfL8kbw+EK"
    "pXv+uH+7V2qV7/rh/u105J/va9Ge/wAO/wC+r0ZXooor7M+/Ks3+tao6km/1rVHXx+K/jz9X+Z0R2CsyX/XP/vGtOsyX/XP/"
    "ALxr2eH/AOJP0PEzz+HD1G0UUV9SfNntFFcV/wAJ/wD9Qv8A8mP/ALGj/hP/APqF/wDkx/8AY18RY6Tspv8AVNVWuVfx7vQr"
    "/ZmM/wDTx/8AY1F/wm//AFDv/I//ANjXjZjg61aqpU1dW8vM0hJJanX1Xvf9SP8AermP+E3/AOod/wCR/wD7Go5/GXmoF/s/"
    "GDn/AF3/ANjWWBwNeliITnGyT7oxxi9pQlCO7Ru0Vzn/AAlX/Tl/5F/+tR/wlX/Tl/5F/wDrV9Z7WHc+Y/s3E/y/iv8AM3bn"
    "+H8agrFk8TeZj/Q8Y/6a/wD1qZ/wkX/Tp/5E/wDrV4GNw9SrXlOCunb8jWOAxCXw/iv8zdqle/64f7tZ/wDwkX/Tp/5E/wDr"
    "VBNrXmuG+z4wMff/APrVvldKdDEKdRWVmevk1KeGxSqVVZWf9aF+isz+1v8Aph/4/wD/AFqP7W/6Yf8Aj/8A9avpvrdHv+Z9"
    "f9fw/wDN+D/yLM3+tao6qvqG9y3lYz/tf/WpPt3/AEz/APHq+br05Tqyklo2zZZjhrfF+D/yLdZkv+uf/eNWPt3/AEz/APHq"
    "qu+52bGMnNenk9SOHnJ1dLr+tjy81xNKvCKpu9mFFJmjNe//AGjhv5vwf+R4nJIpUUUV8qbluw/5afh/WrdVLD/lp+H9at0A"
    "Fa9ZFa9ABVuw/wCWn4f1qpVuw/5afh/WgC3RRRQBrUUUUAXLD/lp+H9at1UsP+Wn4f1q3QAVrVk1rUAFXLD/AJafh/WqdXLD"
    "/lp+H9aALdFFFAHzFRRRQBbsP+Wn4f1q3VSw/wCWn4f1q3QAVr1kVr0AFW7D/lp+H9aqVbsP+Wn4f1oAt0UUUAa1FFFAFyw/"
    "5afh/WrdVLD/AJafh/WrdABWtWTWtQAVcsP+Wn4f1qnVyw/5afh/WgC3RRRQB//Z"
)


def parse_plugins(spec: str | Iterable[str] | None) -> set[str]:
    """Parse a plugin specification ('all', 'none', comma-separated string, or iterable)."""
    if spec is None:
        return set(ALL_PLUGINS)
    if isinstance(spec, str):
        tokens = [tok.strip().lower() for tok in spec.split(",") if tok.strip()]
    else:
        tokens = [str(tok).strip().lower() for tok in spec if str(tok).strip()]
    if not tokens or tokens == ["none"]:
        return set()
    if "all" in tokens:
        result = set(ALL_PLUGINS)
        if "multi-rtmp-fork" in tokens:
            result.add("multi-rtmp-fork")
            result.discard("multi-rtmp")
        return result
    unknown = [tok for tok in tokens if tok not in VALID_PLUGINS]
    if unknown:
        raise ValueError(f"Unknown plugin(s): {', '.join(unknown)}. Valid: {', '.join(sorted(VALID_PLUGINS))}")
    return set(tokens)


def mul_to_db(mul: float) -> float:
    if mul <= 0.0:
        return -100.0
    return round(20.0 * math.log10(mul), 4)


def db_to_mul(db: float) -> float:
    if db <= -100.0:
        return 0.0
    return round(10.0 ** (db / 20.0), 6)


def _default_transform(width: float = 1920.0, height: float = 1080.0, x: float = 0.0, y: float = 0.0) -> dict[str, Any]:
    return {
        "alignment": 5,
        "boundsAlignment": 0,
        "boundsHeight": 0.0,
        "boundsType": "OBS_BOUNDS_NONE",
        "boundsWidth": 0.0,
        "cropBottom": 0,
        "cropLeft": 0,
        "cropRight": 0,
        "cropTop": 0,
        "height": float(height),
        "positionX": float(x),
        "positionY": float(y),
        "rotation": 0.0,
        "scaleX": 1.0,
        "scaleY": 1.0,
        "sourceHeight": float(height),
        "sourceWidth": float(width),
        "width": float(width),
    }


def _stable_uuid(label: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"streamerz-fake-obs:{label}"))


class ObsError(Exception):
    def __init__(self, code: int, comment: str):
        super().__init__(comment)
        self.code = code
        self.comment = comment


class FakeObsState:
    """In-memory OBS Studio state machine used by FakeObsServer."""

    def __init__(self, plugins: Iterable[str] | None = None, scene: str = ""):
        self.plugins: set[str] = parse_plugins(plugins)
        self.started_at = time.monotonic()
        self.face_layers: dict[str, list[dict[str, Any]]] = {}
        # OBS keeps what is on in its scene collection: with a file, the lasting looks outlive this process.
        self.scene = scene
        if scene and Path(scene).exists():
            with open(scene, encoding="utf-8") as kept:
                self.face_layers = json.load(kept)
        self.face_camera: dict[str, int] = {}
        self.face_quality = "automatic"

        self.studio_mode_enabled = False
        self.current_program_scene = "Live"
        self.current_preview_scene = "Starting Soon"
        self.current_transition = "Fade"
        self.transition_duration = 300

        self.streaming = False
        self.stream_reconnecting = False
        self.stream_started_at = 0.0
        self.stream_service = {
            "streamServiceType": "rtmp_common",
            "streamServiceSettings": {
                "service": "Twitch",
                "server": "rtmp://live.twitch.tv/app",
                "key": "fake-obs-test-key",
            },
        }

        self.recording = False
        self.record_paused = False
        self.record_started_at = 0.0
        self.replay_buffer_active = False
        self.virtual_cam_active = False

        self.video_settings = {
            "fpsNumerator": 60,
            "fpsDenominator": 1,
            "baseWidth": 1920,
            "baseHeight": 1080,
            "outputWidth": 1920,
            "outputHeight": 1080,
        }

        self._next_item_id = 1
        self.inputs: dict[str, dict[str, Any]] = {}
        self.filters: dict[str, list[dict[str, Any]]] = {}
        self.scenes: dict[str, dict[str, Any]] = {}
        self.scene_order: list[str] = []

        # Plugin-managed outputs
        self.vertical_scene = "Vertical Live"
        self.vertical_state = {
            "streaming": False,
            "recording": False,
            "backtrack": False,
            "currentScene": "Vertical Live",
        }
        self.stuck = ""
        self.multistream_outputs = [
            {"name": "Kick", "active": False, "vertical": False},
            {"name": "TikTok", "active": False, "vertical": True},
        ]
        self.suite_outputs = [
            {"name": "YouTube", "type": "stream", "active": False, "vertical": False},
            {"name": "TikTok Vertical", "type": "stream", "active": False, "vertical": True},
            {"name": "Local Archive", "type": "record", "active": False, "vertical": False},
        ]
        self.rtmp_targets = [
            {"id": "rtmp-1", "name": "Kick RTMP", "running": False},
            {"id": "rtmp-2", "name": "YouTube RTMP", "running": False},
        ]

        self._seed_defaults()

    def _seed_defaults(self) -> None:
        # Audio & capture inputs
        self._add_input("Mic", "pulse_input_capture", {"device_id": "default"}, volume_mul=0.95, monitor="OBS_MONITORING_TYPE_NONE")
        self._add_input("Game", "pulse_output_capture", {"device_id": "game"}, volume_mul=0.80, monitor="OBS_MONITORING_TYPE_NONE")
        self._add_input("Music", "pulse_output_capture", {"device_id": "music"}, volume_mul=0.45, monitor="OBS_MONITORING_TYPE_MONITOR_ONLY")
        self._add_input(
            "Alerts",
            "browser_source",
            {"url": "http://127.0.0.1:7474/overlays/Alerts/index.html", "width": 640, "height": 180},
            volume_mul=0.85,
            monitor="OBS_MONITORING_TYPE_MONITOR_AND_OUTPUT",
        )
        self._add_input("Game Capture", "game_capture", {"capture_mode": "any_fullscreen"})
        self._add_input("Camera", "v4l2_input", {"device_id": "drawn:dark", "video_device_id": "drawn:dark", "width": 1280, "height": 720})
        self._add_input(
            "Overlay Clock",
            "browser_source",
            {"url": "http://127.0.0.1:7474/overlays/Clock/index.html", "width": 460, "height": 180},
        )
        self._add_input("Backdrop", "color_source_v3", {"color": 4279901220, "width": 1920, "height": 1080})
        # A picture file and a text, which the Stream page's drawn view draws by itself.
        logo = Path(__file__).resolve().parent.parent / "assets" / "brand" / "streamerz.png"
        self._add_input("Logo", "image_source", {"file": str(logo)})
        self._add_input(
            "Title",
            "text_ft2_source_v2",
            {"text": "Starting soon", "color1": 4294967295, "font": {"face": "Sans Serif", "size": 96, "flags": 1}},
        )

        # Default audio filters on Mic
        self.filters["Mic"] = [
            {
                "filterName": "Noise Suppression",
                "filterKind": "noise_suppress_filter_v2",
                "filterIndex": 0,
                "filterEnabled": True,
                "filterSettings": {"method": "rnnoise"},
            },
            {
                "filterName": "Compressor",
                "filterKind": "compressor_filter",
                "filterIndex": 1,
                "filterEnabled": True,
                "filterSettings": {"ratio": 4.0, "threshold": -18.0},
            },
        ]

        # Horizontal 16:9 scenes
        self._add_scene("Live", canvas="Main")
        self._add_scene("Starting Soon", canvas="Main")
        self._add_scene("BRB", canvas="Main")
        self._add_scene("Just Chatting", canvas="Main")

        # Vertical 9:16 scenes
        self._add_scene("Vertical Live", canvas="Vertical")
        self._add_scene("Vertical BRB", canvas="Vertical")

        # Populate Live scene items
        self._add_scene_item("Live", "Game Capture", _default_transform(1920, 1080, 0, 0), locked=True)
        self._add_scene_item("Live", "Camera", _default_transform(480, 270, 1400, 770))
        self._add_scene_item("Live", "Overlay Clock", _default_transform(460, 180, 40, 40))
        self._add_scene_item("Live", "Alerts", _default_transform(640, 180, 640, 40))
        self._add_scene_item("Live", "Mic", _default_transform(0, 0, 0, 0))
        self._add_scene_item("Live", "Game", _default_transform(0, 0, 0, 0))
        self._add_scene_item("Live", "Music", _default_transform(0, 0, 0, 0))

        self._add_scene_item("Starting Soon", "Backdrop", _default_transform(1920, 1080, 0, 0), locked=True)
        self._add_scene_item("Starting Soon", "Overlay Clock", _default_transform(460, 180, 730, 450))
        self._add_scene_item("Starting Soon", "Logo", _default_transform(256, 256, 832, 160))
        self._add_scene_item("Starting Soon", "Title", _default_transform(640, 112, 640, 700))
        self._add_scene_item("BRB", "Backdrop", _default_transform(1920, 1080, 0, 0), locked=True)
        self._add_scene_item("Just Chatting", "Camera", _default_transform(1920, 1080, 0, 0))
        self._add_scene_item("Just Chatting", "Alerts", _default_transform(640, 180, 640, 40))

        # Populate Vertical scenes
        self._add_scene_item("Vertical Live", "Camera", _default_transform(1080, 608, 0, 0))
        self._add_scene_item("Vertical Live", "Game Capture", _default_transform(1080, 1312, 0, 608))
        self._add_scene_item("Vertical Live", "Alerts", _default_transform(640, 180, 220, 80))
        self._add_scene_item("Vertical BRB", "Backdrop", _default_transform(1080, 1920, 0, 0))

    def _add_input(
        self,
        name: str,
        kind: str,
        settings: dict[str, Any] | None = None,
        volume_mul: float = 1.0,
        muted: bool = False,
        monitor: str = "OBS_MONITORING_TYPE_NONE",
    ) -> dict[str, Any]:
        entry = {
            "inputName": name,
            "inputUuid": _stable_uuid(f"input:{name}"),
            "inputKind": kind,
            "unversionedInputKind": kind.split("_v")[0],
            "inputSettings": copy.deepcopy(settings or {}),
            "inputVolumeMul": float(volume_mul),
            "inputVolumeDb": mul_to_db(float(volume_mul)),
            "inputMuted": bool(muted),
            "monitorType": monitor,
            "audioTracks": {"1": True, "2": True, "3": False, "4": False, "5": False, "6": False},
        }
        self.inputs[name] = entry
        self.filters.setdefault(name, [])
        return entry

    def _add_scene(self, name: str, canvas: str = "Main") -> dict[str, Any]:
        scene = {
            "sceneName": name,
            "sceneUuid": _stable_uuid(f"scene:{name}"),
            "canvas": canvas,
            "items": [],
        }
        self.scenes[name] = scene
        if name not in self.scene_order:
            self.scene_order.append(name)
        self.filters.setdefault(name, [])
        return scene

    def _add_scene_item(
        self,
        scene_name: str,
        source_name: str,
        transform: dict[str, Any] | None = None,
        enabled: bool = True,
        locked: bool = False,
    ) -> dict[str, Any]:
        scene = self.scenes[scene_name]
        item_id = self._next_item_id
        self._next_item_id += 1
        inp = self.inputs.get(source_name)
        sc = self.scenes.get(source_name)
        if inp is not None:
            source_type = "OBS_SOURCE_TYPE_INPUT"
            source_uuid = inp["inputUuid"]
            input_kind = inp["inputKind"]
        elif sc is not None:
            source_type = "OBS_SOURCE_TYPE_SCENE"
            source_uuid = sc["sceneUuid"]
            input_kind = None
        else:
            raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No source was found by the name of `{source_name}`.")
        item = {
            "sceneItemId": item_id,
            "sceneItemIndex": len(scene["items"]),
            "sceneItemEnabled": bool(enabled),
            "sceneItemLocked": bool(locked),
            "sceneItemBlendMode": "OBS_BLEND_NORMAL",
            "sourceName": source_name,
            "sourceUuid": source_uuid,
            "sourceType": source_type,
            "inputKind": input_kind,
            "isGroup": False,
            "sceneItemTransform": copy.deepcopy(transform or _default_transform()),
        }
        scene["items"].append(item)
        return item

    def input_kinds(self) -> list[str]:
        kinds = list(BASE_INPUT_KINDS)
        if "source-clone" in self.plugins:
            kinds.append("source-clone")
        return sorted(kinds)

    def filter_kinds(self) -> list[str]:
        kinds = list(BASE_FILTER_KINDS)
        if "advanced-masks" in self.plugins:
            kinds.append("advanced_masks_filter")
        if "move-transition" in self.plugins:
            kinds.extend(["move_source_filter", "move_value_filter", "move_audio_filter"])
        return sorted(kinds)

    def transition_kinds(self) -> list[str]:
        kinds = list(BASE_TRANSITION_KINDS)
        if "move-transition" in self.plugins:
            kinds.append("move_transition")
        return sorted(kinds)

    def canvases(self) -> list[dict[str, Any]]:
        """GetCanvasList as obs-websocket 5.7 (OBS 31+) answers it; `width`/`height` kept for older readers."""
        def canvas(name: str, width: int, height: int, main: bool) -> dict[str, Any]:
            return {
                "canvasUuid": _stable_uuid(f"canvas:{name.lower()}"),
                "canvasName": name,
                "canvasFlags": {"MAIN": main, "ACTIVATE": True, "MIX_AUDIO": True, "SCENE_REF": True, "EPHEMERAL": False},
                "canvasVideoSettings": {
                    "baseWidth": width,
                    "baseHeight": height,
                    "outputWidth": width,
                    "outputHeight": height,
                    "fpsNumerator": 30,
                    "fpsDenominator": 1,
                },
                "width": width,
                "height": height,
            }

        result = [canvas("Main", self.video_settings["baseWidth"], self.video_settings["baseHeight"], True)]
        if self.vertical_canvas():
            result.append(canvas("Vertical", 1080, 1920, False))
        return result

    def vertical_canvas(self) -> bool:
        return "aitum-vertical" in self.plugins or "aitum-suite" in self.plugins

    def _canvas_of(self, req_type: str, data: dict[str, Any]) -> str:
        """The canvas a request names (Main without `canvasUuid`); like OBS 31+, a scene or input of
        another canvas is not found there."""
        uuid = data.get("canvasUuid")
        target = "Main"
        if uuid is not None:
            names = {c["canvasUuid"]: c["canvasName"] for c in self.canvases()}
            if uuid not in names:
                raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No canvas was found by the UUID `{uuid}`.")
            target = names[uuid]
        if not self.vertical_canvas():
            return target
        for key in ("sceneName", "sourceName", "inputName"):
            name = data.get(key)
            if not isinstance(name, str):
                continue
            scene = self.scenes.get(name)
            home = scene["canvas"] if scene else ("Main" if name in self.inputs else None)
            if home is not None and home != target:
                raise ObsError(
                    STATUS_RESOURCE_NOT_FOUND,
                    f"No source was found by the name of `{name}` within the canvas `{target}`.",
                )
        return target

    def _require_scene(self, scene_name: str | None) -> dict[str, Any]:
        if not scene_name:
            raise ObsError(STATUS_MISSING_REQUEST_FIELD, "Missing required field: sceneName")
        scene = self.scenes.get(scene_name)
        if scene is None:
            raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No scene was found by the name of `{scene_name}`.")
        return scene

    def _require_input(self, input_name: str | None) -> dict[str, Any]:
        if not input_name:
            raise ObsError(STATUS_MISSING_REQUEST_FIELD, "Missing required field: inputName")
        inp = self.inputs.get(input_name)
        if inp is None:
            raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No input was found by the name of `{input_name}`.")
        return inp

    def _require_source(self, source_name: str | None) -> str:
        if not source_name:
            raise ObsError(STATUS_MISSING_REQUEST_FIELD, "Missing required field: sourceName")
        if source_name not in self.inputs and source_name not in self.scenes:
            raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No source was found by the name of `{source_name}`.")
        return source_name

    def _require_scene_item(self, scene_name: str | None, item_id: Any) -> tuple[dict[str, Any], dict[str, Any]]:
        scene = self._require_scene(scene_name)
        if not isinstance(item_id, int):
            raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Field `sceneItemId` must be an integer.")
        for item in scene["items"]:
            if item["sceneItemId"] == item_id:
                return scene, item
        raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No scene item was found with id `{item_id}`.")

    def _output_list(self) -> list[dict[str, Any]]:
        outputs = [
            {
                "outputName": "adv_stream",
                "outputKind": "rtmp_output",
                "outputWidth": self.video_settings["outputWidth"],
                "outputHeight": self.video_settings["outputHeight"],
                "outputActive": self.streaming,
                "outputFlags": {
                    "OBS_OUTPUT_AUDIO": True,
                    "OBS_OUTPUT_VIDEO": True,
                    "OBS_OUTPUT_ENCODED": True,
                    "OBS_OUTPUT_MULTI_TRACK": False,
                    "OBS_OUTPUT_SERVICE": True,
                },
            },
            {
                "outputName": "adv_file_output",
                "outputKind": "ffmpeg_muxer",
                "outputWidth": self.video_settings["outputWidth"],
                "outputHeight": self.video_settings["outputHeight"],
                "outputActive": self.recording,
                "outputFlags": {
                    "OBS_OUTPUT_AUDIO": True,
                    "OBS_OUTPUT_VIDEO": True,
                    "OBS_OUTPUT_ENCODED": True,
                    "OBS_OUTPUT_MULTI_TRACK": True,
                    "OBS_OUTPUT_SERVICE": False,
                },
            },
        ]
        if "aitum-multistream" in self.plugins:
            for item in self.multistream_outputs:
                if item["active"]:
                    prefix = "vertical_canvas_stream_" if item["vertical"] else "aitum_multi_output_"
                    outputs.append({
                        "outputName": prefix + item["name"],
                        "outputKind": "rtmp_output",
                        "outputWidth": 1080 if item["vertical"] else 1920,
                        "outputHeight": 1920 if item["vertical"] else 1080,
                        "outputActive": True,
                        "outputFlags": {"OBS_OUTPUT_SERVICE": True},
                    })
        if "aitum-suite" in self.plugins:
            for item in self.suite_outputs:
                if item["type"] == "stream" and item["active"]:
                    outputs.append({
                        "outputName": f"Aitum Stream Suite Output {item['name']}",
                        "outputKind": "rtmp_output",
                        "outputWidth": 1080 if item["vertical"] else 1920,
                        "outputHeight": 1920 if item["vertical"] else 1080,
                        "outputActive": True,
                        "outputFlags": {"OBS_OUTPUT_SERVICE": True},
                    })
        return outputs

    def handle_request(self, req_type: str, data: dict[str, Any]) -> tuple[dict[str, Any], list[tuple[str, int, dict[str, Any]]]]:
        """Process one obs-websocket v5 request.

        Returns (response_data, emitted_events) where emitted_events is a list of
        (event_type, event_intent_bit, event_data).
        """
        events: list[tuple[str, int, dict[str, Any]]] = []
        canvas = self._canvas_of(req_type, data)

        # --- General & introspection ---
        if req_type == "GetVersion":
            return {
                "obsVersion": "31.0.2",
                "obsWebSocketVersion": "5.5.4",
                "rpcVersion": 1,
                "availableRequests": sorted(_SUPPORTED_REQUESTS),
                "supportedImageFormats": ["png", "jpg", "bmp"],
                "platform": "linux",
                "platformDescription": "Fake OBS Studio Test Harness",
            }, events

        if req_type == "GetStats":
            uptime = max(0.0, time.monotonic() - self.started_at)
            return {
                "cpuUsage": 1.4,
                "memoryUsage": 148.5,
                "availableDiskSpace": 204800.0,
                "activeFps": 60.0,
                "averageFrameRenderTime": 1.2,
                "renderSkippedFrames": 0,
                "renderTotalFrames": int(uptime * 60),
                "outputSkippedFrames": 0,
                "outputTotalFrames": int(uptime * 60) if self.streaming else 0,
                "webSocketSessionIncomingMessages": 1,
                "webSocketSessionOutgoingMessages": 1,
            }, events

        if req_type == "GetVideoSettings":
            return copy.deepcopy(self.video_settings), events

        if req_type == "GetCanvasList":
            return {"canvases": self.canvases()}, events

        if req_type == "GetInputKindList":
            unversioned = bool(data.get("unversioned", False))
            kinds = self.input_kinds()
            if unversioned:
                kinds = sorted({k.split("_v")[0] for k in kinds})
            return {"inputKinds": kinds}, events

        if req_type == "GetSourceFilterKindList":
            return {"sourceFilterKinds": self.filter_kinds()}, events

        if req_type == "GetTransitionKindList":
            return {"transitionKinds": self.transition_kinds()}, events

        # --- Scenes ---
        if req_type == "GetSceneList":
            # With a vertical canvas its scenes are listed there alone, as OBS 31+ does; Aitum, not
            # OBS, knows which one it shows.
            split = self.vertical_canvas()
            names = [n for n in self.scene_order if not split or self.scenes[n]["canvas"] == canvas]
            scenes = [
                {
                    "sceneName": name,
                    "sceneUuid": self.scenes[name]["sceneUuid"],
                    "sceneIndex": None if canvas != "Main" else idx,
                }
                for idx, name in enumerate(names)
            ]
            if canvas != "Main":
                return {"currentProgramSceneName": None, "currentProgramSceneUuid": None, "scenes": scenes}, events
            return {
                "currentProgramSceneName": self.current_program_scene,
                "currentProgramSceneUuid": self.scenes[self.current_program_scene]["sceneUuid"],
                "currentPreviewSceneName": self.current_preview_scene if self.studio_mode_enabled else None,
                "currentPreviewSceneUuid": (
                    self.scenes[self.current_preview_scene]["sceneUuid"] if self.studio_mode_enabled else None
                ),
                "scenes": scenes,
            }, events

        if req_type == "GetCurrentProgramScene":
            return {
                "currentProgramSceneName": self.current_program_scene,
                "currentProgramSceneUuid": self.scenes[self.current_program_scene]["sceneUuid"],
                "sceneName": self.current_program_scene,
                "sceneUuid": self.scenes[self.current_program_scene]["sceneUuid"],
            }, events

        if req_type == "SetCurrentProgramScene":
            scene = self._require_scene(data.get("sceneName"))
            self.current_program_scene = scene["sceneName"]
            events.append((
                "CurrentProgramSceneChanged",
                EVENT_SCENES,
                {"sceneName": scene["sceneName"], "sceneUuid": scene["sceneUuid"]},
            ))
            return {}, events

        if req_type == "GetCurrentPreviewScene":
            if not self.studio_mode_enabled:
                raise ObsError(STATUS_STUDIO_MODE_NOT_ACTIVE, "Studio mode is not active.")
            return {
                "currentPreviewSceneName": self.current_preview_scene,
                "currentPreviewSceneUuid": self.scenes[self.current_preview_scene]["sceneUuid"],
                "sceneName": self.current_preview_scene,
                "sceneUuid": self.scenes[self.current_preview_scene]["sceneUuid"],
            }, events

        if req_type == "SetCurrentPreviewScene":
            if not self.studio_mode_enabled:
                raise ObsError(STATUS_STUDIO_MODE_NOT_ACTIVE, "Studio mode is not active.")
            scene = self._require_scene(data.get("sceneName"))
            self.current_preview_scene = scene["sceneName"]
            events.append((
                "CurrentPreviewSceneChanged",
                EVENT_SCENES,
                {"sceneName": scene["sceneName"], "sceneUuid": scene["sceneUuid"]},
            ))
            return {}, events

        if req_type == "CreateScene":
            name = str(data.get("sceneName") or "").strip()
            if not name:
                raise ObsError(STATUS_MISSING_REQUEST_FIELD, "Missing required field: sceneName")
            if name in self.scenes or name in self.inputs:
                raise ObsError(STATUS_RESOURCE_ALREADY_EXISTS, f"A source already exists by the name of `{name}`.")
            scene = self._add_scene(name, canvas)
            events.append(("SceneCreated", EVENT_SCENES, {"sceneName": name, "sceneUuid": scene["sceneUuid"], "isGroup": False}))
            return {"sceneUuid": scene["sceneUuid"]}, events

        if req_type == "RemoveScene":
            scene = self._require_scene(data.get("sceneName"))
            name = scene["sceneName"]
            if len(self.scene_order) <= 1:
                raise ObsError(STATUS_NOT_ENOUGH_RESOURCES, "Cannot remove the last remaining scene.")
            self.scene_order.remove(name)
            del self.scenes[name]
            if self.current_program_scene == name:
                self.current_program_scene = self.scene_order[0]
            if self.current_preview_scene == name:
                self.current_preview_scene = self.scene_order[0]
            events.append(("SceneRemoved", EVENT_SCENES, {"sceneName": name, "sceneUuid": scene["sceneUuid"], "isGroup": False}))
            return {}, events

        # --- Studio Mode ---
        if req_type == "GetStudioModeEnabled":
            return {"studioModeEnabled": self.studio_mode_enabled}, events

        if req_type == "SetStudioModeEnabled":
            if "studioModeEnabled" not in data or not isinstance(data["studioModeEnabled"], bool):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Field `studioModeEnabled` must be a boolean.")
            self.studio_mode_enabled = data["studioModeEnabled"]
            events.append(("StudioModeStateChanged", EVENT_UI, {"studioModeEnabled": self.studio_mode_enabled}))
            return {}, events

        if req_type == "TriggerStudioModeTransition":
            if not self.studio_mode_enabled:
                raise ObsError(STATUS_STUDIO_MODE_NOT_ACTIVE, "Studio mode is not active.")
            prev_program = self.current_program_scene
            self.current_program_scene = self.current_preview_scene
            self.current_preview_scene = prev_program
            events.append((
                "CurrentProgramSceneChanged",
                EVENT_SCENES,
                {
                    "sceneName": self.current_program_scene,
                    "sceneUuid": self.scenes[self.current_program_scene]["sceneUuid"],
                },
            ))
            events.append((
                "CurrentPreviewSceneChanged",
                EVENT_SCENES,
                {
                    "sceneName": self.current_preview_scene,
                    "sceneUuid": self.scenes[self.current_preview_scene]["sceneUuid"],
                },
            ))
            return {}, events

        # --- Scene Items ---
        if req_type in ("GetSceneItemList", "GetGroupSceneItemList"):
            scene = self._require_scene(data.get("sceneName"))
            return {"sceneItems": copy.deepcopy(scene["items"])}, events

        if req_type == "GetSceneItemId":
            scene = self._require_scene(data.get("sceneName"))
            source_name = data.get("sourceName")
            offset = int(data.get("searchOffset", 0))
            matches = [it for it in scene["items"] if it["sourceName"] == source_name]
            if not matches or offset >= len(matches):
                raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No scene item found for `{source_name}`.")
            return {"sceneItemId": matches[offset]["sceneItemId"]}, events

        if req_type == "CreateSceneItem":
            scene = self._require_scene(data.get("sceneName"))
            source_name = data.get("sourceName")
            if "sourceUuid" in data:
                # OBS 33 resolves names within a canvas, but UUIDs across canvases.
                source_name = next((n for n, i in self.inputs.items() if i["inputUuid"] == data["sourceUuid"]), None)
                if source_name is None:
                    raise ObsError(STATUS_RESOURCE_NOT_FOUND, "No input found for sourceUuid.")
            source_name = self._require_source(source_name)
            enabled = bool(data.get("sceneItemEnabled", True))
            item = self._add_scene_item(scene["sceneName"], source_name, enabled=enabled)
            events.append((
                "SceneItemCreated",
                EVENT_SCENE_ITEMS,
                {
                    "sceneName": scene["sceneName"],
                    "sceneUuid": scene["sceneUuid"],
                    "sourceName": source_name,
                    "sourceUuid": item["sourceUuid"],
                    "sceneItemId": item["sceneItemId"],
                    "sceneItemIndex": item["sceneItemIndex"],
                },
            ))
            return {"sceneItemId": item["sceneItemId"]}, events

        if req_type == "RemoveSceneItem":
            scene, item = self._require_scene_item(data.get("sceneName"), data.get("sceneItemId"))
            scene["items"] = [it for it in scene["items"] if it["sceneItemId"] != item["sceneItemId"]]
            for idx, it in enumerate(scene["items"]):
                it["sceneItemIndex"] = idx
            events.append((
                "SceneItemRemoved",
                EVENT_SCENE_ITEMS,
                {
                    "sceneName": scene["sceneName"],
                    "sceneUuid": scene["sceneUuid"],
                    "sourceName": item["sourceName"],
                    "sourceUuid": item["sourceUuid"],
                    "sceneItemId": item["sceneItemId"],
                },
            ))
            return {}, events

        if req_type == "GetSceneItemTransform":
            _, item = self._require_scene_item(data.get("sceneName"), data.get("sceneItemId"))
            return {"sceneItemTransform": copy.deepcopy(item["sceneItemTransform"])}, events

        if req_type == "SetSceneItemTransform":
            scene, item = self._require_scene_item(data.get("sceneName"), data.get("sceneItemId"))
            patch = data.get("sceneItemTransform")
            if not isinstance(patch, dict):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Field `sceneItemTransform` must be an object.")
            tf = item["sceneItemTransform"]
            for key, value in patch.items():
                if key in tf:
                    tf[key] = value
            if "scaleX" in patch and "width" not in patch:
                tf["width"] = float(tf["sourceWidth"]) * float(tf["scaleX"])
            if "scaleY" in patch and "height" not in patch:
                tf["height"] = float(tf["sourceHeight"]) * float(tf["scaleY"])
            events.append((
                "SceneItemTransformChanged",
                EVENT_SCENE_ITEMS,
                {
                    "sceneName": scene["sceneName"],
                    "sceneUuid": scene["sceneUuid"],
                    "sceneItemId": item["sceneItemId"],
                    "sceneItemTransform": copy.deepcopy(tf),
                },
            ))
            return {}, events

        if req_type == "GetSceneItemEnabled":
            _, item = self._require_scene_item(data.get("sceneName"), data.get("sceneItemId"))
            return {"sceneItemEnabled": item["sceneItemEnabled"]}, events

        if req_type == "SetSceneItemEnabled":
            scene, item = self._require_scene_item(data.get("sceneName"), data.get("sceneItemId"))
            if not isinstance(data.get("sceneItemEnabled"), bool):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Field `sceneItemEnabled` must be a boolean.")
            item["sceneItemEnabled"] = data["sceneItemEnabled"]
            events.append((
                "SceneItemEnableStateChanged",
                EVENT_SCENE_ITEMS,
                {
                    "sceneName": scene["sceneName"],
                    "sceneUuid": scene["sceneUuid"],
                    "sceneItemId": item["sceneItemId"],
                    "sceneItemEnabled": item["sceneItemEnabled"],
                },
            ))
            return {}, events

        if req_type == "GetSceneItemLocked":
            _, item = self._require_scene_item(data.get("sceneName"), data.get("sceneItemId"))
            return {"sceneItemLocked": item["sceneItemLocked"]}, events

        if req_type == "SetSceneItemLocked":
            scene, item = self._require_scene_item(data.get("sceneName"), data.get("sceneItemId"))
            if not isinstance(data.get("sceneItemLocked"), bool):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Field `sceneItemLocked` must be a boolean.")
            item["sceneItemLocked"] = data["sceneItemLocked"]
            events.append((
                "SceneItemLockStateChanged",
                EVENT_SCENE_ITEMS,
                {
                    "sceneName": scene["sceneName"],
                    "sceneUuid": scene["sceneUuid"],
                    "sceneItemId": item["sceneItemId"],
                    "sceneItemLocked": item["sceneItemLocked"],
                },
            ))
            return {}, events

        # --- Inputs & Audio ---
        if req_type == "GetInputList":
            wanted_kind = data.get("inputKind")
            items = []
            for inp in self.inputs.values():
                if wanted_kind and inp["inputKind"] != wanted_kind and inp["unversionedInputKind"] != wanted_kind:
                    continue
                items.append({
                    "inputName": inp["inputName"],
                    "inputUuid": inp["inputUuid"],
                    "inputKind": inp["inputKind"],
                    "unversionedInputKind": inp["unversionedInputKind"],
                })
            return {"inputs": items}, events

        if req_type == "GetInputSettings":
            inp = self._require_input(data.get("inputName"))
            return {
                "inputSettings": copy.deepcopy(inp["inputSettings"]),
                "inputKind": inp["inputKind"],
            }, events

        if req_type == "SetInputSettings":
            inp = self._require_input(data.get("inputName"))
            settings = data.get("inputSettings")
            if not isinstance(settings, dict):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Field `inputSettings` must be an object.")
            overlay = bool(data.get("overlay", True))
            if overlay:
                inp["inputSettings"].update(copy.deepcopy(settings))
            else:
                inp["inputSettings"] = copy.deepcopy(settings)
            return {}, events

        if req_type == "CreateInput":
            scene = self._require_scene(data.get("sceneName"))
            input_name = str(data.get("inputName") or "").strip()
            input_kind = str(data.get("inputKind") or "").strip()
            if not input_name or not input_kind:
                raise ObsError(STATUS_MISSING_REQUEST_FIELD, "Fields `inputName` and `inputKind` are required.")
            if input_name in self.inputs or input_name in self.scenes:
                raise ObsError(STATUS_RESOURCE_ALREADY_EXISTS, f"A source already exists by the name of `{input_name}`.")
            if input_kind not in self.input_kinds():
                raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"Input kind `{input_kind}` is not available.")
            settings = data.get("inputSettings") if isinstance(data.get("inputSettings"), dict) else {}
            inp = self._add_input(input_name, input_kind, settings)
            width = float(settings.get("width", 1920))
            height = float(settings.get("height", 1080))
            enabled = bool(data.get("sceneItemEnabled", True))
            item = self._add_scene_item(scene["sceneName"], input_name, _default_transform(width, height), enabled=enabled)
            events.append((
                "InputCreated",
                EVENT_INPUTS,
                {
                    "inputName": input_name,
                    "inputUuid": inp["inputUuid"],
                    "inputKind": input_kind,
                    "unversionedInputKind": inp["unversionedInputKind"],
                    "inputSettings": copy.deepcopy(inp["inputSettings"]),
                },
            ))
            return {"inputUuid": inp["inputUuid"], "sceneItemId": item["sceneItemId"]}, events

        if req_type == "RemoveInput":
            inp = self._require_input(data.get("inputName"))
            name = inp["inputName"]
            del self.inputs[name]
            self.filters.pop(name, None)
            for scene in self.scenes.values():
                scene["items"] = [it for it in scene["items"] if it["sourceName"] != name]
            events.append(("InputRemoved", EVENT_INPUTS, {"inputName": name, "inputUuid": inp["inputUuid"]}))
            return {}, events

        if req_type == "GetInputVolume":
            inp = self._require_input(data.get("inputName"))
            return {"inputVolumeMul": inp["inputVolumeMul"], "inputVolumeDb": inp["inputVolumeDb"]}, events

        if req_type == "SetInputVolume":
            inp = self._require_input(data.get("inputName"))
            if "inputVolumeMul" in data and data["inputVolumeMul"] is not None:
                mul = max(0.0, float(data["inputVolumeMul"]))
                inp["inputVolumeMul"] = mul
                inp["inputVolumeDb"] = mul_to_db(mul)
            elif "inputVolumeDb" in data and data["inputVolumeDb"] is not None:
                db = float(data["inputVolumeDb"])
                inp["inputVolumeDb"] = db
                inp["inputVolumeMul"] = db_to_mul(db)
            else:
                raise ObsError(STATUS_MISSING_REQUEST_FIELD, "Specify `inputVolumeMul` or `inputVolumeDb`.")
            events.append((
                "InputVolumeChanged",
                EVENT_INPUTS,
                {
                    "inputName": inp["inputName"],
                    "inputUuid": inp["inputUuid"],
                    "inputVolumeMul": inp["inputVolumeMul"],
                    "inputVolumeDb": inp["inputVolumeDb"],
                },
            ))
            return {}, events

        if req_type == "GetInputMute":
            inp = self._require_input(data.get("inputName"))
            return {"inputMuted": inp["inputMuted"]}, events

        if req_type == "SetInputMute":
            inp = self._require_input(data.get("inputName"))
            if not isinstance(data.get("inputMuted"), bool):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Field `inputMuted` must be a boolean.")
            inp["inputMuted"] = data["inputMuted"]
            events.append((
                "InputMuteStateChanged",
                EVENT_INPUTS,
                {"inputName": inp["inputName"], "inputUuid": inp["inputUuid"], "inputMuted": inp["inputMuted"]},
            ))
            return {}, events

        if req_type == "ToggleInputMute":
            inp = self._require_input(data.get("inputName"))
            inp["inputMuted"] = not inp["inputMuted"]
            events.append((
                "InputMuteStateChanged",
                EVENT_INPUTS,
                {"inputName": inp["inputName"], "inputUuid": inp["inputUuid"], "inputMuted": inp["inputMuted"]},
            ))
            return {"inputMuted": inp["inputMuted"]}, events

        if req_type == "GetInputAudioMonitorType":
            inp = self._require_input(data.get("inputName"))
            return {"monitorType": inp["monitorType"]}, events

        if req_type == "SetInputAudioMonitorType":
            inp = self._require_input(data.get("inputName"))
            monitor = str(data.get("monitorType") or "")
            if monitor not in (
                "OBS_MONITORING_TYPE_NONE",
                "OBS_MONITORING_TYPE_MONITOR_ONLY",
                "OBS_MONITORING_TYPE_MONITOR_AND_OUTPUT",
            ):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, f"Invalid monitorType: `{monitor}`.")
            inp["monitorType"] = monitor
            return {}, events

        if req_type == "GetInputAudioTracks":
            inp = self._require_input(data.get("inputName"))
            return {"inputAudioTracks": copy.deepcopy(inp["audioTracks"])}, events

        if req_type == "SetInputAudioTracks":
            inp = self._require_input(data.get("inputName"))
            tracks = data.get("inputAudioTracks")
            if not isinstance(tracks, dict):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Field `inputAudioTracks` must be an object.")
            for key, val in tracks.items():
                if str(key) in inp["audioTracks"] and isinstance(val, bool):
                    inp["audioTracks"][str(key)] = val
            return {}, events

        # --- Source Filters ---
        if req_type == "GetSourceFilterList":
            source_name = self._require_source(data.get("sourceName"))
            return {"filters": copy.deepcopy(self.filters.get(source_name, []))}, events

        if req_type == "GetSourceFilter":
            source_name = self._require_source(data.get("sourceName"))
            filter_name = data.get("filterName")
            for flt in self.filters.get(source_name, []):
                if flt["filterName"] == filter_name:
                    return copy.deepcopy(flt), events
            raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No filter was found by the name of `{filter_name}`.")

        if req_type == "CreateSourceFilter":
            source_name = self._require_source(data.get("sourceName"))
            filter_name = str(data.get("filterName") or "").strip()
            filter_kind = str(data.get("filterKind") or "").strip()
            if not filter_name or not filter_kind:
                raise ObsError(STATUS_MISSING_REQUEST_FIELD, "Fields `filterName` and `filterKind` are required.")
            if filter_kind not in self.filter_kinds():
                raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"Filter kind `{filter_kind}` is not available.")
            flist = self.filters.setdefault(source_name, [])
            if any(f["filterName"] == filter_name for f in flist):
                raise ObsError(STATUS_RESOURCE_ALREADY_EXISTS, f"A filter already exists by the name of `{filter_name}`.")
            settings = copy.deepcopy(data.get("filterSettings")) if isinstance(data.get("filterSettings"), dict) else {}
            flt = {
                "filterName": filter_name,
                "filterKind": filter_kind,
                "filterIndex": len(flist),
                "filterEnabled": True,
                "filterSettings": settings,
            }
            flist.append(flt)
            events.append((
                "SourceFilterCreated",
                EVENT_FILTERS,
                {
                    "sourceName": source_name,
                    "filterName": filter_name,
                    "filterKind": filter_kind,
                    "filterIndex": flt["filterIndex"],
                    "filterSettings": copy.deepcopy(settings),
                },
            ))
            return {}, events

        if req_type == "RemoveSourceFilter":
            source_name = self._require_source(data.get("sourceName"))
            filter_name = data.get("filterName")
            flist = self.filters.get(source_name, [])
            remaining = [f for f in flist if f["filterName"] != filter_name]
            if len(remaining) == len(flist):
                raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No filter was found by the name of `{filter_name}`.")
            for idx, flt in enumerate(remaining):
                flt["filterIndex"] = idx
            self.filters[source_name] = remaining
            events.append(("SourceFilterRemoved", EVENT_FILTERS, {"sourceName": source_name, "filterName": filter_name}))
            return {}, events

        if req_type == "SetSourceFilterEnabled":
            source_name = self._require_source(data.get("sourceName"))
            filter_name = data.get("filterName")
            if not isinstance(data.get("filterEnabled"), bool):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Field `filterEnabled` must be a boolean.")
            for flt in self.filters.get(source_name, []):
                if flt["filterName"] == filter_name:
                    flt["filterEnabled"] = data["filterEnabled"]
                    events.append((
                        "SourceFilterEnableStateChanged",
                        EVENT_FILTERS,
                        {
                            "sourceName": source_name,
                            "filterName": filter_name,
                            "filterEnabled": flt["filterEnabled"],
                        },
                    ))
                    return {}, events
            raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No filter was found by the name of `{filter_name}`.")

        if req_type == "SetSourceFilterSettings":
            source_name = self._require_source(data.get("sourceName"))
            filter_name = data.get("filterName")
            settings = data.get("filterSettings")
            if not isinstance(settings, dict):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Field `filterSettings` must be an object.")
            overlay = bool(data.get("overlay", True))
            for flt in self.filters.get(source_name, []):
                if flt["filterName"] == filter_name:
                    if overlay:
                        flt["filterSettings"].update(copy.deepcopy(settings))
                    else:
                        flt["filterSettings"] = copy.deepcopy(settings)
                    return {}, events
            raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No filter was found by the name of `{filter_name}`.")

        # --- Streaming / Recording / Replay / VirtualCam / Outputs ---
        if req_type == "GetStreamStatus":
            dur = int((time.monotonic() - self.stream_started_at) * 1000) if self.streaming else 0
            return {
                "outputActive": self.streaming,
                "outputReconnecting": self.stream_reconnecting,
                "outputTimecode": _format_timecode(dur),
                "outputDuration": dur,
                "outputCongestion": 0.0,
                "outputBytes": dur * 750 if self.streaming else 0,
                "outputSkippedFrames": 0,
                "outputTotalFrames": int(dur * 60 / 1000) if self.streaming else 0,
            }, events

        if req_type == "GetStreamServiceSettings":
            return copy.deepcopy(self.stream_service), events

        if req_type == "SetStreamServiceSettings":
            svc_type = data.get("streamServiceType")
            svc_settings = data.get("streamServiceSettings")
            if not svc_type or not isinstance(svc_settings, dict):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Fields `streamServiceType` and `streamServiceSettings` are required.")
            self.stream_service = {"streamServiceType": str(svc_type), "streamServiceSettings": copy.deepcopy(svc_settings)}
            return {}, events

        if req_type == "StartStream":
            if self.streaming:
                raise ObsError(STATUS_OUTPUT_RUNNING, "Stream output is already active.")
            self.streaming = True
            self.stream_started_at = time.monotonic()
            events.append((
                "StreamStateChanged",
                EVENT_OUTPUTS,
                {"outputActive": True, "outputState": "OBS_WEBSOCKET_OUTPUT_STARTED"},
            ))
            return {}, events

        if req_type == "StopStream":
            if not self.streaming:
                raise ObsError(STATUS_OUTPUT_NOT_RUNNING, "Stream output is not active.")
            self.streaming = False
            self.stream_reconnecting = False
            events.append((
                "StreamStateChanged",
                EVENT_OUTPUTS,
                {"outputActive": False, "outputState": "OBS_WEBSOCKET_OUTPUT_STOPPED"},
            ))
            return {}, events

        if req_type == "ToggleStream":
            if self.streaming:
                return self.handle_request("StopStream", {})[0] | {"outputActive": False}, [
                    ("StreamStateChanged", EVENT_OUTPUTS, {"outputActive": False, "outputState": "OBS_WEBSOCKET_OUTPUT_STOPPED"})
                ]
            self.streaming = True
            self.stream_started_at = time.monotonic()
            return {"outputActive": True}, [
                ("StreamStateChanged", EVENT_OUTPUTS, {"outputActive": True, "outputState": "OBS_WEBSOCKET_OUTPUT_STARTED"})
            ]

        if req_type == "GetRecordStatus":
            dur = int((time.monotonic() - self.record_started_at) * 1000) if self.recording else 0
            return {
                "outputActive": self.recording,
                "outputPaused": self.record_paused,
                "outputTimecode": _format_timecode(dur),
                "outputDuration": dur,
                "outputBytes": dur * 1200 if self.recording else 0,
            }, events

        if req_type == "StartRecord":
            if self.recording:
                raise ObsError(STATUS_OUTPUT_RUNNING, "Record output is already active.")
            self.recording = True
            self.record_paused = False
            self.record_started_at = time.monotonic()
            events.append((
                "RecordStateChanged",
                EVENT_OUTPUTS,
                {"outputActive": True, "outputState": "OBS_WEBSOCKET_OUTPUT_STARTED", "outputPath": None},
            ))
            return {}, events

        if req_type == "StopRecord":
            if not self.recording:
                raise ObsError(STATUS_OUTPUT_NOT_RUNNING, "Record output is not active.")
            self.recording = False
            self.record_paused = False
            out_path = "/tmp/fake-obs-recording.mkv"
            events.append((
                "RecordStateChanged",
                EVENT_OUTPUTS,
                {"outputActive": False, "outputState": "OBS_WEBSOCKET_OUTPUT_STOPPED", "outputPath": out_path},
            ))
            return {"outputPath": out_path}, events

        if req_type == "ToggleRecord":
            if self.recording:
                resp, ev = self.handle_request("StopRecord", {})
                return {"outputActive": False, **resp}, ev
            _, ev = self.handle_request("StartRecord", {})
            return {"outputActive": True}, ev

        if req_type == "PauseRecord":
            if not self.recording:
                raise ObsError(STATUS_OUTPUT_NOT_RUNNING, "Record output is not active.")
            if self.record_paused:
                raise ObsError(STATUS_OUTPUT_PAUSED, "Record output is already paused.")
            self.record_paused = True
            return {}, events

        if req_type == "ResumeRecord":
            if not self.recording:
                raise ObsError(STATUS_OUTPUT_NOT_RUNNING, "Record output is not active.")
            if not self.record_paused:
                raise ObsError(STATUS_OUTPUT_NOT_PAUSED, "Record output is not paused.")
            self.record_paused = False
            return {}, events

        if req_type == "GetReplayBufferStatus":
            return {"outputActive": self.replay_buffer_active}, events

        if req_type == "StartReplayBuffer":
            if self.replay_buffer_active:
                raise ObsError(STATUS_OUTPUT_RUNNING, "Replay buffer is already active.")
            self.replay_buffer_active = True
            return {}, events

        if req_type == "StopReplayBuffer":
            if not self.replay_buffer_active:
                raise ObsError(STATUS_OUTPUT_NOT_RUNNING, "Replay buffer is not active.")
            self.replay_buffer_active = False
            return {}, events

        if req_type == "ToggleReplayBuffer":
            self.replay_buffer_active = not self.replay_buffer_active
            return {"outputActive": self.replay_buffer_active}, events

        if req_type == "SaveReplayBuffer":
            if not self.replay_buffer_active:
                raise ObsError(STATUS_OUTPUT_NOT_RUNNING, "Replay buffer is not active.")
            return {}, events

        if req_type == "GetVirtualCamStatus":
            return {"outputActive": self.virtual_cam_active}, events

        if req_type == "StartVirtualCam":
            if self.virtual_cam_active:
                raise ObsError(STATUS_OUTPUT_RUNNING, "Virtual camera is already active.")
            self.virtual_cam_active = True
            return {}, events

        if req_type == "StopVirtualCam":
            if not self.virtual_cam_active:
                raise ObsError(STATUS_OUTPUT_NOT_RUNNING, "Virtual camera is not active.")
            self.virtual_cam_active = False
            return {}, events

        if req_type == "ToggleVirtualCam":
            self.virtual_cam_active = not self.virtual_cam_active
            return {"outputActive": self.virtual_cam_active}, events

        if req_type == "GetOutputList":
            return {"outputs": self._output_list()}, events

        if req_type == "GetOutputStatus":
            row = next((o for o in self._output_list() if o["outputName"] == data.get("outputName")), None)
            if row:
                return {"outputActive": row["outputActive"], "outputReconnecting": False}, events
            raise ObsError(STATUS_RESOURCE_NOT_FOUND, "No output found by that name.")

        if req_type == "StartOutput":
            name = data.get("outputName")
            if name == "adv_stream":
                return self.handle_request("StartStream", {})
            raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No output found by name `{name}`.")

        if req_type == "StopOutput":
            name = data.get("outputName")
            if name == "adv_stream":
                return self.handle_request("StopStream", {})
            if "aitum-multistream" in self.plugins:
                for item in self.multistream_outputs:
                    prefix = "vertical_canvas_stream_" if item["vertical"] else "aitum_multi_output_"
                    if item["active"] and name == prefix + item["name"]:
                        if self.stuck == item["name"]:
                            self.stuck = ""  # Answered, and nothing happens. The next one works.
                            return {}, events
                        self._vendor_aitum_multistream("stop_output", {"name": item["name"]}, events)
                        return {}, events
            raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No output found by name `{name}`.")

        # --- Vendor Requests ---
        if req_type == "CallVendorRequest":
            return self._handle_vendor(data)

        # --- Privacy Sentinel: Screenshot Requests ---
        if req_type == "GetSourceScreenshot":
            self._require_source(data.get("sourceName"))
            if str(data.get("imageFormat", "")).lower() in ("jpg", "jpeg"):
                return {"imageData": TEST_PATTERN_JPEG_DATA_URI}, events
            return {"imageData": SENTINEL_PNG_DATA_URI}, events

        if req_type == "PressInputPropertiesButton":
            name = data.get("inputName")
            if name not in self.inputs:
                raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No source was found by the name of `{name}`.")
            if self.inputs[name]["inputKind"] != "browser_source" or data.get("propertyName") != "refreshnocache":
                raise ObsError(STATUS_INVALID_RESOURCE_TYPE, "The property is not a button.")
            return {}, events

        if req_type == "TriggerMediaInputAction":
            name = data.get("inputName")
            if name not in self.inputs:
                raise ObsError(STATUS_RESOURCE_NOT_FOUND, f"No source was found by the name of `{name}`.")
            if self.inputs[name]["inputKind"] not in ("ffmpeg_source", "vlc_source"):
                raise ObsError(STATUS_INVALID_RESOURCE_TYPE, "The input is not a media input.")
            if not str(data.get("mediaAction", "")).startswith("OBS_WEBSOCKET_MEDIA_INPUT_ACTION_"):
                raise ObsError(STATUS_INVALID_REQUEST_FIELD, "Unknown media action.")
            return {}, events

        if req_type == "SaveSourceScreenshot":
            self._require_source(data.get("sourceName"))
            out_path = data.get("imageFilePath")
            if not out_path or not isinstance(out_path, str):
                raise ObsError(STATUS_MISSING_REQUEST_FIELD, "Missing required field: imageFilePath")
            Path(out_path).write_bytes(SENTINEL_PNG_BYTES)
            return {}, events

        raise ObsError(STATUS_UNKNOWN_REQUEST_TYPE, f"Your request type `{req_type}` is not valid.")

    def _handle_vendor(self, data: dict[str, Any]) -> tuple[dict[str, Any], list[tuple[str, int, dict[str, Any]]]]:
        vendor = str(data.get("vendorName") or "")
        vreq = str(data.get("requestType") or "")
        vdata = data.get("requestData") if isinstance(data.get("requestData"), dict) else {}
        events: list[tuple[str, int, dict[str, Any]]] = []

        if vendor == "aitum-vertical-canvas":
            if "aitum-vertical" not in self.plugins:
                raise ObsError(STATUS_RESOURCE_NOT_FOUND, "No vendor was found by that name.")
            resp = self._vendor_aitum_vertical(vreq, vdata)
            return {"vendorName": vendor, "requestType": vreq, "responseData": resp}, events

        if vendor == "aitum-multistream":
            if "aitum-multistream" not in self.plugins:
                raise ObsError(STATUS_RESOURCE_NOT_FOUND, "No vendor was found by that name.")
            resp = self._vendor_aitum_multistream(vreq, vdata, events)
            return {"vendorName": vendor, "requestType": vreq, "responseData": resp}, events

        if vendor == "aitum-stream-suite":
            if "aitum-suite" not in self.plugins:
                raise ObsError(STATUS_RESOURCE_NOT_FOUND, "No vendor was found by that name.")
            resp = self._vendor_aitum_suite(vreq, vdata)
            return {"vendorName": vendor, "requestType": vreq, "responseData": resp}, events

        if vendor == "sorayuki.multi_rtmp":
            if "multi-rtmp" not in self.plugins and "multi-rtmp-fork" not in self.plugins:
                raise ObsError(STATUS_RESOURCE_NOT_FOUND, "No vendor was found by that name.")
            resp = self._vendor_multi_rtmp(vreq, vdata)
            return {"vendorName": vendor, "requestType": vreq, "responseData": resp}, events

        if vendor == "streamerz-face" and "streamerz-face" in self.plugins:
            resp = self._vendor_face(vdata)
            return {"vendorName": vendor, "requestType": vreq, "responseData": resp}, events

        raise ObsError(STATUS_RESOURCE_NOT_FOUND, "No vendor was found by that name.")

    def _vendor_face(self, data: dict[str, Any]) -> dict[str, Any]:
        """The face filters: keeps what is on each camera, and answers with a grey picture for a preview."""
        op = data.get("op")
        if op == "looks":
            art = {"parts": [{"shape": "ball", "on": "forehead", "size": [2, 3, 1], "at": [5, 6, 0], "color": "#8b5a2b", "mirror": True}]}
            return {"state": "ready", "cameraTiming": True, "looks": [{"id": data["look"], "art": json.dumps(art)}] if data.get("look") else []}
        if op == "preview":
            return {"state": "ready", "size": 16, "rgb": base64.b64encode(bytes([90]) * 768).decode()}
        if data.get("source") not in self.inputs:
            return {"state": "no_input"}
        # A camera that slowed down and stayed behind. The next look at it finds the slowing down turned off.
        if op == "watch":
            self.face_camera = {"cameraFps": 30 if self.face_camera else 15, "ageMs": 0 if self.face_camera else 433, "caughtMs": 0}
        if op == "catch_up":
            self.face_camera.update(ageMs=0, caughtMs=433)
        self.face_quality = data.get("quality") or self.face_quality
        on = self.face_layers.setdefault(data["source"], [])
        new = [{**{k: v for k, v in layer.items() if k != "seconds"}, **({"left": layer["seconds"]} if layer.get("seconds") else {})}
               for layer in data.get("layers") or []]
        if op == "set":
            on[:] = new
        elif op == "add":
            on[:] = [old for old in on if old["key"] not in [layer["key"] for layer in new]] + new
        elif op == "remove":
            on[:] = [old for old in on if old["key"] != data.get("key")]
        elif op == "off":
            on.clear()
        if self.scene and op in ("set", "add", "remove", "off"):
            with open(self.scene, "w", encoding="utf-8") as kept:
                json.dump({camera: [layer for layer in layers if "left" not in layer]
                           for camera, layers in self.face_layers.items()}, kept)
        sample = {**self.face_camera, "ageKnown": True, "obsFps": 30, "late": 0} if self.face_camera else {}
        return {"state": "ready", "layers": copy.deepcopy(on), "rate": 20 if on else 0, "workerUs": 6000 if on else 0,
                "faces": len(on[:1]), "quality": self.face_quality, "mic": "on",
                "delayMs": 33 if on and self.face_quality == "glued" else 0, "pictures": 300, "exact": 300, **sample}

    def _vendor_aitum_vertical(self, req: str, data: dict[str, Any]) -> dict[str, Any]:
        if req == "status":
            return copy.deepcopy(self.vertical_state)
        if req == "current_scene":
            return {"success": True, "scene": self.vertical_scene}
        if req == "get_scenes":
            names = [n for n in self.scene_order if self.scenes[n]["canvas"] == "Vertical"]
            return {"success": True, "scenes": [{"name": n} for n in names]}
        if req == "switch_scene":
            name = str(data.get("scene") or "")
            if self.scenes.get(name, {}).get("canvas") != "Vertical":
                return {"success": False, "error": f"Scene not found: {name}"}
            self.vertical_scene = name
            return {"success": True}
        if req == "start_streaming":
            self.vertical_state["streaming"] = True
            return {"success": True, "streaming": True}
        if req == "stop_streaming":
            self.vertical_state["streaming"] = False
            return {"success": True, "streaming": False}
        if req == "toggle_streaming":
            self.vertical_state["streaming"] = not self.vertical_state["streaming"]
            return {"success": True, "streaming": self.vertical_state["streaming"]}
        if req == "start_recording":
            self.vertical_state["recording"] = True
            return {"success": True, "recording": True}
        if req == "stop_recording":
            self.vertical_state["recording"] = False
            return {"success": True, "recording": False}
        if req == "toggle_recording":
            self.vertical_state["recording"] = not self.vertical_state["recording"]
            return {"success": True, "recording": self.vertical_state["recording"]}
        if req == "save_backtrack":
            return {"success": True}
        if req == "switch_scene":
            scene_name = str(data.get("scene") or data.get("sceneName") or "")
            if not scene_name:
                return {"success": False, "error": "Missing scene"}
            self.vertical_state["currentScene"] = scene_name
            return {"success": True, "currentScene": scene_name}
        return {"success": False, "error": f"Unknown aitum-vertical-canvas request: {req}"}

    def _vendor_aitum_multistream(
        self,
        req: str,
        data: dict[str, Any],
        events: list[tuple[str, int, dict[str, Any]]],
    ) -> dict[str, Any]:
        if req == "get_outputs":
            return {"success": True, "outputs": copy.deepcopy(self.multistream_outputs)}
        if req in ("start_output", "stop_output"):
            name = str(data.get("name") or "")
            target = next((o for o in self.multistream_outputs if o["name"] == name), None)
            if target is None:
                return {"success": False, "error": f"Unknown multistream output: {name}"}
            active = req == "start_output"
            target["active"] = active
            prefix = "vertical_canvas_stream_" if target["vertical"] else "aitum_multi_output_"
            events.append((
                "VendorEvent",
                EVENT_VENDORS,
                {
                    "vendorName": "aitum-multistream",
                    "eventType": "output_started" if active else "output_stopped",
                    "eventData": {"name": prefix + name},
                },
            ))
            return {"success": True}
        return {"success": False, "error": f"Unknown aitum-multistream request: {req}"}

    def _vendor_aitum_suite(self, req: str, data: dict[str, Any]) -> dict[str, Any]:
        if req == "get_outputs":
            return {"success": True, "outputs": copy.deepcopy(self.suite_outputs)}
        if req == "get_canvas":
            return {
                "success": True,
                "canvas": [
                    {
                        "uuid": _stable_uuid("canvas:vertical"),
                        "name": "Vertical",
                        "width": 1080,
                        "height": 1920,
                    }
                ],
            }
        if req in ("start_output", "stop_output"):
            name = str(data.get("output") or data.get("name") or "")
            target = next((o for o in self.suite_outputs if o["name"] == name), None)
            if target is None:
                return {"success": False, "error": f"Unknown suite output: {name}"}
            target["active"] = req == "start_output"
            return {"success": True}
        return {"success": False, "error": f"Unknown aitum-stream-suite request: {req}"}

    def _vendor_multi_rtmp(self, req: str, data: dict[str, Any]) -> dict[str, Any]:
        use_fork_field = "multi-rtmp-fork" in self.plugins and "multi-rtmp" not in self.plugins
        field_name = "streaming" if use_fork_field else "isRunning"
        if req == "list_targets":
            return {
                "targets": [
                    {"id": t["id"], "name": t["name"], field_name: t["running"]}
                    for t in self.rtmp_targets
                ]
            }
        if req in ("start_target", "stop_target"):
            target_id = str(data.get("id") or "")
            target = next((t for t in self.rtmp_targets if t["id"] == target_id), None)
            if target is None:
                return {"error": f"Unknown target id: {target_id}"}
            starting = req == "start_target"
            target["running"] = starting
            return {"status": "start_requested" if starting else "stop_requested"}
        return {"error": f"Unknown sorayuki.multi_rtmp request: {req}"}


_SUPPORTED_REQUESTS = [
    "CallVendorRequest",
    "CreateInput",
    "CreateScene",
    "CreateSceneItem",
    "CreateSourceFilter",
    "GetCanvasList",
    "PressInputPropertiesButton",
    "TriggerMediaInputAction",
    "GetCurrentPreviewScene",
    "GetCurrentProgramScene",
    "GetGroupSceneItemList",
    "GetInputAudioMonitorType",
    "GetInputAudioTracks",
    "GetInputKindList",
    "GetInputList",
    "GetInputMute",
    "GetInputSettings",
    "GetInputVolume",
    "GetOutputList",
    "GetRecordStatus",
    "GetReplayBufferStatus",
    "GetSceneItemEnabled",
    "GetSceneItemId",
    "GetSceneItemList",
    "GetSceneItemLocked",
    "GetSceneItemTransform",
    "GetSceneList",
    "GetSourceFilter",
    "GetSourceFilterKindList",
    "GetSourceFilterList",
    "GetSourceScreenshot",
    "GetStats",
    "GetStreamServiceSettings",
    "GetStreamStatus",
    "GetStudioModeEnabled",
    "GetTransitionKindList",
    "GetVersion",
    "GetVideoSettings",
    "GetVirtualCamStatus",
    "PauseRecord",
    "RemoveInput",
    "RemoveScene",
    "RemoveSceneItem",
    "RemoveSourceFilter",
    "ResumeRecord",
    "SaveReplayBuffer",
    "SaveSourceScreenshot",
    "SetCurrentPreviewScene",
    "SetCurrentProgramScene",
    "SetInputAudioMonitorType",
    "SetInputAudioTracks",
    "SetInputMute",
    "SetInputSettings",
    "SetInputVolume",
    "SetSceneItemEnabled",
    "SetSceneItemLocked",
    "SetSceneItemTransform",
    "SetSourceFilterEnabled",
    "SetSourceFilterSettings",
    "SetStreamServiceSettings",
    "SetStudioModeEnabled",
    "StartOutput",
    "StartRecord",
    "StartReplayBuffer",
    "StartStream",
    "StartVirtualCam",
    "StopOutput",
    "StopRecord",
    "StopReplayBuffer",
    "StopStream",
    "StopVirtualCam",
    "ToggleInputMute",
    "ToggleRecord",
    "ToggleReplayBuffer",
    "ToggleStream",
    "ToggleVirtualCam",
    "TriggerStudioModeTransition",
]


def _format_timecode(ms: int) -> str:
    total_sec, rem_ms = divmod(max(0, ms), 1000)
    hours, rem = divmod(total_sec, 3600)
    minutes, seconds = divmod(rem, 60)
    return f"{hours:02d}:{minutes:02d}:{seconds:02d}.{rem_ms:03d}"


# --- Pure stdlib RFC 6455 WebSocket framing ---


def _encode_ws_frame(opcode: int, payload: bytes, mask: bool = False) -> bytes:
    first = 0x80 | (opcode & 0x0F)
    length = len(payload)
    mask_bit = 0x80 if mask else 0x00
    if length < 126:
        header = struct.pack("!BB", first, mask_bit | length)
    elif length < 65536:
        header = struct.pack("!BBH", first, mask_bit | 126, length)
    else:
        header = struct.pack("!BBQ", first, mask_bit | 127, length)
    if mask:
        key = secrets.token_bytes(4)
        masked = bytes(b ^ key[i & 3] for i, b in enumerate(payload))
        return header + key + masked
    return header + payload


async def _read_ws_frame(reader: asyncio.StreamReader) -> tuple[int, bytes] | None:
    """Read one complete RFC 6455 message (reassembling fragmented frames)."""
    message_opcode: int | None = None
    fragments: list[bytes] = []

    while True:
        try:
            head = await reader.readexactly(2)
        except asyncio.IncompleteReadError:
            return None
        b0, b1 = head[0], head[1]
        fin = bool(b0 & 0x80)
        opcode = b0 & 0x0F
        masked = bool(b1 & 0x80)
        length = b1 & 0x7F
        if length == 126:
            length = struct.unpack("!H", await reader.readexactly(2))[0]
        elif length == 127:
            length = struct.unpack("!Q", await reader.readexactly(8))[0]
        mask_key = await reader.readexactly(4) if masked else b""
        payload = await reader.readexactly(length) if length else b""
        if masked and payload:
            payload = bytes(b ^ mask_key[i & 3] for i, b in enumerate(payload))

        # Control frames (close=8, ping=9, pong=10) are never fragmented
        if opcode >= 8:
            return opcode, payload

        if opcode != 0:
            message_opcode = opcode
        fragments.append(payload)
        if fin:
            return (message_opcode if message_opcode is not None else 1), b"".join(fragments)


@dataclass(eq=False)
class _ClientSession:
    writer: asyncio.StreamWriter
    identified: bool = False
    event_subscriptions: int = 33
    send_lock: asyncio.Lock = field(default_factory=asyncio.Lock)

    async def send_json(self, obj: dict[str, Any]) -> None:
        raw = json.dumps(obj, separators=(",", ":")).encode("utf-8")
        await self.send_frame(0x1, raw)

    async def send_frame(self, opcode: int, payload: bytes) -> None:
        async with self.send_lock:
            if self.writer.is_closing():
                return
            self.writer.write(_encode_ws_frame(opcode, payload, mask=False))
            await self.writer.drain()

    async def close(self, code: int = CLOSE_NORMAL, reason: str = "") -> None:
        payload = struct.pack("!H", code) + reason.encode("utf-8")
        try:
            await self.send_frame(0x8, payload)
        except OSError:
            pass
        self.writer.close()
        try:
            await self.writer.wait_closed()
        except OSError:
            pass


@dataclass
class RequestRecord:
    timestamp: float
    request_type: str
    request_id: str
    request_data: dict[str, Any]
    status_code: int
    succeeded: bool


class FakeObsServer:
    """Async context manager running a realistic local obs-websocket v5 server."""

    def __init__(
        self,
        host: str = "127.0.0.1",
        port: int = 0,
        password: str = "",
        plugins: str | Iterable[str] | None = "all",
        scene: str = "",
    ):
        self.host = host
        self._requested_port = port
        self.port: int = port
        self.password = password
        self.state = FakeObsState(plugins=plugins, scene=scene)
        self.request_log: list[RequestRecord] = []
        self.screenshot_requests: list[RequestRecord] = []
        self._server: asyncio.AbstractServer | None = None
        self._clients: set[_ClientSession] = set()
        self._tasks: set[asyncio.Task[Any]] = set()

    @property
    def url(self) -> str:
        return f"ws://{self.host}:{self.port}"

    def assert_no_screenshots(self) -> None:
        """Raise AssertionError if any GetSourceScreenshot or SaveSourceScreenshot call arrived."""
        if self.screenshot_requests:
            details = ", ".join(
                f"{rec.request_type}({rec.request_data.get('sourceName', '')})"
                for rec in self.screenshot_requests
            )
            raise AssertionError(f"Privacy violation: OBS received screenshot request(s): {details}")

    def clear_logs(self) -> None:
        self.request_log.clear()
        self.screenshot_requests.clear()

    async def start(self) -> None:
        self._server = await asyncio.start_server(self._on_connect, self.host, self._requested_port)
        sockets = self._server.sockets or []
        if sockets:
            self.port = sockets[0].getsockname()[1]

    async def stop(self) -> None:
        for client in list(self._clients):
            await client.close(CLOSE_NORMAL, "Server shutting down")
        self._clients.clear()
        if self._server is not None:
            self._server.close()
            await self._server.wait_closed()
            self._server = None
        for task in list(self._tasks):
            if not task.done():
                task.cancel()
        if self._tasks:
            await asyncio.gather(*self._tasks, return_exceptions=True)
            self._tasks.clear()

    async def __aenter__(self) -> FakeObsServer:
        await self.start()
        return self

    async def __aexit__(self, exc_type: Any, exc: Any, tb: Any) -> None:
        await self.stop()

    def _on_connect(self, reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
        task = asyncio.create_task(self._handle_client(reader, writer))
        self._tasks.add(task)
        task.add_done_callback(self._tasks.discard)

    async def _handshake(self, reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> bool:
        try:
            raw_head = await asyncio.wait_for(reader.readuntil(b"\r\n\r\n"), timeout=5.0)
        except (asyncio.IncompleteReadError, asyncio.TimeoutError, asyncio.LimitOverrunError, OSError):
            return False
        lines = raw_head.decode("iso-8859-1", errors="replace").split("\r\n")
        if not lines or not lines[0].startswith("GET "):
            return False
        headers: dict[str, str] = {}
        for line in lines[1:]:
            if ":" in line:
                k, v = line.split(":", 1)
                headers[k.strip().lower()] = v.strip()
        ws_key = headers.get("sec-websocket-key")
        if not ws_key:
            writer.write(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            await writer.drain()
            return False
        accept = base64.b64encode(hashlib.sha1((ws_key + WS_GUID).encode("ascii")).digest()).decode("ascii")
        proto_header = ""
        requested_protos = [p.strip() for p in headers.get("sec-websocket-protocol", "").split(",") if p.strip()]
        if "obswebsocket.json" in requested_protos:
            proto_header = "Sec-WebSocket-Protocol: obswebsocket.json\r\n"
        response = (
            "HTTP/1.1 101 Switching Protocols\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Accept: {accept}\r\n"
            f"{proto_header}\r\n"
        )
        writer.write(response.encode("ascii"))
        await writer.drain()
        return True

    async def _broadcast_events(self, events: list[tuple[str, int, dict[str, Any]]]) -> None:
        for event_type, intent_bit, event_data in events:
            payload = {
                "op": OP_EVENT,
                "d": {
                    "eventType": event_type,
                    "eventIntent": intent_bit,
                    "eventData": event_data,
                },
            }
            for client in list(self._clients):
                if client.identified and (client.event_subscriptions & intent_bit):
                    try:
                        await client.send_json(payload)
                    except OSError:
                        pass

    def _execute_request(
        self,
        req_type: str,
        req_id: str,
        req_data: dict[str, Any],
    ) -> tuple[dict[str, Any], list[tuple[str, int, dict[str, Any]]]]:
        if not req_type:
            status = {"result": False, "code": STATUS_MISSING_REQUEST_TYPE, "comment": "Missing requestType."}
            rec = RequestRecord(time.time(), "", req_id, copy.deepcopy(req_data), STATUS_MISSING_REQUEST_TYPE, False)
            self.request_log.append(rec)
            return {
                "requestType": "",
                "requestId": req_id,
                "requestStatus": status,
            }, []

        try:
            resp_data, events = self.state.handle_request(req_type, req_data)
            status = {"result": True, "code": STATUS_SUCCESS}
            rec = RequestRecord(time.time(), req_type, req_id, copy.deepcopy(req_data), STATUS_SUCCESS, True)
            self.request_log.append(rec)
            if req_type in ("GetSourceScreenshot", "SaveSourceScreenshot"):
                self.screenshot_requests.append(rec)
            result: dict[str, Any] = {
                "requestType": req_type,
                "requestId": req_id,
                "requestStatus": status,
            }
            if resp_data:
                result["responseData"] = resp_data
            return result, events
        except ObsError as err:
            status = {"result": False, "code": err.code, "comment": err.comment}
            rec = RequestRecord(time.time(), req_type, req_id, copy.deepcopy(req_data), err.code, False)
            self.request_log.append(rec)
            if req_type in ("GetSourceScreenshot", "SaveSourceScreenshot"):
                self.screenshot_requests.append(rec)
            return {
                "requestType": req_type,
                "requestId": req_id,
                "requestStatus": status,
            }, []

    async def _handle_client(self, reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
        if not await self._handshake(reader, writer):
            writer.close()
            try:
                await writer.wait_closed()
            except OSError:
                pass
            return

        session = _ClientSession(writer=writer)
        self._clients.add(session)
        salt = base64.b64encode(secrets.token_bytes(24)).decode("ascii")
        challenge = base64.b64encode(secrets.token_bytes(32)).decode("ascii")

        try:
            hello_d: dict[str, Any] = {
                "obsStudioVersion": "31.0.2",
                "obsWebSocketVersion": "5.5.4",
                "rpcVersion": 1,
            }
            if self.password:
                hello_d["authentication"] = {"challenge": challenge, "salt": salt}
            await session.send_json({"op": OP_HELLO, "d": hello_d})

            while True:
                frame = await _read_ws_frame(reader)
                if frame is None:
                    break
                ws_opcode, payload = frame
                if ws_opcode == 0x8:
                    await session.close(CLOSE_NORMAL)
                    break
                if ws_opcode == 0x9:
                    await session.send_frame(0xA, payload)
                    continue
                if ws_opcode == 0xA:
                    continue
                if ws_opcode != 0x1:
                    continue

                try:
                    msg = json.loads(payload.decode("utf-8"))
                except (UnicodeDecodeError, json.JSONDecodeError):
                    await session.close(CLOSE_INVALID_DATA_FIELD_TYPE, "Invalid JSON")
                    break

                op = msg.get("op")
                d = msg.get("d") if isinstance(msg.get("d"), dict) else {}

                if op == OP_IDENTIFY:
                    if session.identified:
                        await session.close(CLOSE_ALREADY_IDENTIFIED, "Already identified")
                        break
                    rpc_ver = d.get("rpcVersion")
                    if rpc_ver != 1:
                        await session.close(CLOSE_UNSUPPORTED_RPC_VERSION, "Unsupported RPC version")
                        break
                    if self.password:
                        expected = compute_obs_auth(self.password, salt, challenge)
                        provided = str(d.get("authentication") or "")
                        if not hmac.compare_digest(expected, provided):
                            await session.close(CLOSE_AUTHENTICATION_FAILED, "Authentication failed.")
                            break
                    session.identified = True
                    session.event_subscriptions = int(d.get("eventSubscriptions", 33))
                    await session.send_json({"op": OP_IDENTIFIED, "d": {"negotiatedRpcVersion": 1}})
                    continue

                if not session.identified:
                    await session.close(CLOSE_NOT_IDENTIFIED, "Not identified")
                    break

                if op == OP_REIDENTIFY:
                    if "eventSubscriptions" in d:
                        session.event_subscriptions = int(d["eventSubscriptions"])
                    await session.send_json({"op": OP_IDENTIFIED, "d": {"negotiatedRpcVersion": 1}})
                    continue

                if op == OP_REQUEST:
                    req_type = str(d.get("requestType") or "")
                    req_id = str(d.get("requestId") or "")
                    req_data = d.get("requestData") if isinstance(d.get("requestData"), dict) else {}
                    result, events = self._execute_request(req_type, req_id, req_data)
                    await session.send_json({"op": OP_REQUEST_RESPONSE, "d": result})
                    if events:
                        await self._broadcast_events(events)
                    continue

                if op == OP_REQUEST_BATCH:
                    req_id = str(d.get("requestId") or "")
                    halt = bool(d.get("haltOnFailure", False))
                    requests_list = d.get("requests") if isinstance(d.get("requests"), list) else []
                    results: list[dict[str, Any]] = []
                    all_events: list[tuple[str, int, dict[str, Any]]] = []
                    for item in requests_list:
                        if not isinstance(item, dict):
                            continue
                        sub_type = str(item.get("requestType") or "")
                        sub_id = str(item.get("requestId") or "")
                        sub_data = item.get("requestData") if isinstance(item.get("requestData"), dict) else {}
                        res, evs = self._execute_request(sub_type, sub_id, sub_data)
                        results.append(res)
                        all_events.extend(evs)
                        if halt and not res["requestStatus"]["result"]:
                            break
                    await session.send_json({
                        "op": OP_REQUEST_BATCH_RESPONSE,
                        "d": {"requestId": req_id, "results": results},
                    })
                    if all_events:
                        await self._broadcast_events(all_events)
                    continue

                await session.close(CLOSE_UNSUPPORTED_OP, f"Unsupported op: {op}")
                break
        except (OSError, asyncio.CancelledError):
            pass
        finally:
            self._clients.discard(session)
            if not writer.is_closing():
                writer.close()
                try:
                    await writer.wait_closed()
                except OSError:
                    pass


class ObsWsClient:
    """Minimal pure-stdlib async obs-websocket v5 client for testing FakeObsServer."""

    def __init__(
        self,
        host: str,
        port: int,
        password: str = "",
        event_subscriptions: int = EVENT_ALL,
    ):
        self.host = host
        self.port = port
        self.password = password
        self.event_subscriptions = event_subscriptions
        self.reader: asyncio.StreamReader | None = None
        self.writer: asyncio.StreamWriter | None = None
        self.hello: dict[str, Any] = {}
        self.events: list[dict[str, Any]] = []
        self._req_counter = 0

    async def connect(self) -> dict[str, Any]:
        self.reader, self.writer = await asyncio.open_connection(self.host, self.port)
        ws_key = base64.b64encode(secrets.token_bytes(16)).decode("ascii")
        req = (
            f"GET / HTTP/1.1\r\n"
            f"Host: {self.host}:{self.port}\r\n"
            f"Upgrade: websocket\r\n"
            f"Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {ws_key}\r\n"
            f"Sec-WebSocket-Version: 13\r\n"
            f"Sec-WebSocket-Protocol: obswebsocket.json\r\n\r\n"
        )
        self.writer.write(req.encode("ascii"))
        await self.writer.drain()
        raw_head = await asyncio.wait_for(self.reader.readuntil(b"\r\n\r\n"), timeout=5.0)
        head_text = raw_head.decode("iso-8859-1")
        if "101 " not in head_text.splitlines()[0]:
            raise RuntimeError(f"WebSocket upgrade failed: {head_text.splitlines()[0]}")
        expected_accept = base64.b64encode(hashlib.sha1((ws_key + WS_GUID).encode("ascii")).digest()).decode("ascii")
        if f"Sec-WebSocket-Accept: {expected_accept}" not in head_text:
            raise RuntimeError("Invalid Sec-WebSocket-Accept header")

        hello_msg = await self._recv_json()
        if hello_msg.get("op") != OP_HELLO:
            raise RuntimeError(f"Expected Hello (op 0), got: {hello_msg}")
        self.hello = hello_msg["d"]

        identify_d: dict[str, Any] = {
            "rpcVersion": 1,
            "eventSubscriptions": self.event_subscriptions,
        }
        auth = self.hello.get("authentication")
        if isinstance(auth, dict):
            identify_d["authentication"] = compute_obs_auth(self.password, auth["salt"], auth["challenge"])
        await self._send_json({"op": OP_IDENTIFY, "d": identify_d})

        reply = await self._recv_frame_or_close()
        if reply["type"] == "close":
            raise ObsError(reply["code"], reply["reason"])
        msg = reply["data"]
        if msg.get("op") != OP_IDENTIFIED:
            raise RuntimeError(f"Expected Identified (op 2), got: {msg}")
        return msg["d"]

    async def close(self) -> None:
        if self.writer is not None:
            try:
                self.writer.write(_encode_ws_frame(0x8, struct.pack("!H", CLOSE_NORMAL), mask=True))
                await self.writer.drain()
            except OSError:
                pass
            self.writer.close()
            try:
                await self.writer.wait_closed()
            except OSError:
                pass
            self.writer = None

    async def __aenter__(self) -> ObsWsClient:
        await self.connect()
        return self

    async def __aexit__(self, exc_type: Any, exc: Any, tb: Any) -> None:
        await self.close()

    async def _send_json(self, obj: dict[str, Any]) -> None:
        assert self.writer is not None
        raw = json.dumps(obj, separators=(",", ":")).encode("utf-8")
        self.writer.write(_encode_ws_frame(0x1, raw, mask=True))
        await self.writer.drain()

    async def _recv_frame_or_close(self, timeout: float = 5.0) -> dict[str, Any]:
        assert self.reader is not None
        while True:
            frame = await asyncio.wait_for(_read_ws_frame(self.reader), timeout=timeout)
            if frame is None:
                return {"type": "close", "code": 1006, "reason": "EOF"}
            opcode, payload = frame
            if opcode == 0x8:
                code = struct.unpack("!H", payload[:2])[0] if len(payload) >= 2 else 1005
                reason = payload[2:].decode("utf-8", errors="replace") if len(payload) > 2 else ""
                return {"type": "close", "code": code, "reason": reason}
            if opcode == 0x9:
                assert self.writer is not None
                self.writer.write(_encode_ws_frame(0xA, payload, mask=True))
                await self.writer.drain()
                continue
            if opcode == 0x1:
                return {"type": "json", "data": json.loads(payload.decode("utf-8"))}

    async def _recv_json(self, timeout: float = 5.0) -> dict[str, Any]:
        res = await self._recv_frame_or_close(timeout=timeout)
        if res["type"] == "close":
            raise ObsError(res["code"], res["reason"])
        return res["data"]

    async def request(self, request_type: str, request_data: dict[str, Any] | None = None) -> dict[str, Any]:
        self._req_counter += 1
        req_id = f"req-{self._req_counter}"
        payload: dict[str, Any] = {"requestType": request_type, "requestId": req_id}
        if request_data is not None:
            payload["requestData"] = request_data
        await self._send_json({"op": OP_REQUEST, "d": payload})
        while True:
            msg = await self._recv_json()
            if msg.get("op") == OP_EVENT:
                self.events.append(msg["d"])
                continue
            if msg.get("op") == OP_REQUEST_RESPONSE and msg["d"].get("requestId") == req_id:
                return msg["d"]

    async def batch(self, requests: list[dict[str, Any]], halt_on_failure: bool = False) -> list[dict[str, Any]]:
        self._req_counter += 1
        req_id = f"batch-{self._req_counter}"
        await self._send_json({
            "op": OP_REQUEST_BATCH,
            "d": {
                "requestId": req_id,
                "haltOnFailure": halt_on_failure,
                "executionType": 0,
                "requests": requests,
            },
        })
        while True:
            msg = await self._recv_json()
            if msg.get("op") == OP_EVENT:
                self.events.append(msg["d"])
                continue
            if msg.get("op") == OP_REQUEST_BATCH_RESPONSE and msg["d"].get("requestId") == req_id:
                return msg["d"]["results"]

    async def next_event(self, timeout: float = 1.0) -> dict[str, Any]:
        if self.events:
            return self.events.pop(0)
        msg = await self._recv_json(timeout=timeout)
        if msg.get("op") != OP_EVENT:
            raise RuntimeError(f"Expected Event (op 5), got: {msg}")
        return msg["d"]


async def _serve_cli(args: argparse.Namespace) -> int:
    plugins = parse_plugins(args.plugins)
    stop_event = asyncio.Event()
    loop = asyncio.get_running_loop()
    for sig in (signal.SIGINT, signal.SIGTERM):
        try:
            loop.add_signal_handler(sig, stop_event.set)
        except NotImplementedError:
            pass

    async with FakeObsServer(host=args.host, port=args.port, password=args.password, plugins=plugins, scene=args.scene) as server:
        server.state.stuck = args.stuck
        plugin_list = ", ".join(sorted(server.state.plugins)) or "none"
        print(
            f"Fake OBS WebSocket v5 listening on {server.url} "
            f"(auth={'on' if args.password else 'off'}, plugins: {plugin_list})",
            flush=True,
        )
        await stop_event.wait()
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Run a local Fake OBS WebSocket v5 server.")
    parser.add_argument("--host", default="127.0.0.1", help="Bind host (default: 127.0.0.1)")
    parser.add_argument("--port", type=int, default=4455, help="TCP port (default: 4455, 0 for ephemeral)")
    parser.add_argument("--password", default="", help="Optional obs-websocket v5 password")
    parser.add_argument("--stuck", default="", help="The Multistream output whose first stop does nothing")
    parser.add_argument("--scene", default="", help="Keep the face looks in this file across restarts, as OBS does")
    parser.add_argument(
        "--plugins",
        default="all",
        help=(
            "Comma-separated plugin flags: all, none, or subset of "
            + ", ".join(sorted(VALID_PLUGINS))
        ),
    )
    args = parser.parse_args(argv)
    try:
        return asyncio.run(_serve_cli(args))
    except KeyboardInterrupt:
        return 0


if __name__ == "__main__":
    sys.exit(main())
