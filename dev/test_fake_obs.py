import asyncio
import base64
import functools
import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest

_SPEC = importlib.util.spec_from_file_location("streamerz_fake_obs", Path(__file__).with_name("fake_obs.py"))
fake_obs = importlib.util.module_from_spec(_SPEC)
sys.modules[_SPEC.name] = fake_obs
_SPEC.loader.exec_module(fake_obs)


def _async_test(fn):
    @functools.wraps(fn)
    def wrapper(self, *args, **kwargs):
        return asyncio.run(fn(self, *args, **kwargs))

    return wrapper


class FakeObsServerTests(unittest.TestCase):
    @_async_test
    async def test_sha256_auth_handshake_success_and_failure(self):
        async with fake_obs.FakeObsServer(port=0, password="test-obs-password", plugins="all") as server:
            # Valid password succeeds
            async with fake_obs.ObsWsClient("127.0.0.1", server.port, password="test-obs-password") as client:
                self.assertIn("authentication", client.hello)
                resp = await client.request("GetVersion")
                self.assertTrue(resp["requestStatus"]["result"])
                self.assertEqual(resp["responseData"]["rpcVersion"], 1)

            # Wrong password closes with obs-websocket code 4009 (AuthenticationFailed)
            bad_client = fake_obs.ObsWsClient("127.0.0.1", server.port, password="wrong-password")
            with self.assertRaises(fake_obs.ObsError) as ctx:
                await bad_client.connect()
            self.assertEqual(ctx.exception.code, fake_obs.CLOSE_AUTHENTICATION_FAILED)
            await bad_client.close()

            server.assert_no_screenshots()

    @_async_test
    async def test_introspection_and_canvases_with_all_plugins(self):
        async with fake_obs.FakeObsServer(port=0, plugins="all") as server:
            async with fake_obs.ObsWsClient("127.0.0.1", server.port) as client:
                version = await client.request("GetVersion")
                self.assertEqual(version["responseData"]["obsWebSocketVersion"], "5.5.4")

                stats = await client.request("GetStats")
                self.assertGreater(stats["responseData"]["activeFps"], 0.0)

                video = await client.request("GetVideoSettings")
                self.assertEqual(video["responseData"]["baseWidth"], 1920)
                self.assertEqual(video["responseData"]["baseHeight"], 1080)

                canvases = (await client.request("GetCanvasList"))["responseData"]["canvases"]
                canvas_names = {c["canvasName"] for c in canvases}
                self.assertEqual(canvas_names, {"Main", "Vertical"})

                input_kinds = (await client.request("GetInputKindList"))["responseData"]["inputKinds"]
                self.assertIn("source-clone", input_kinds)
                self.assertIn("browser_source", input_kinds)

                filter_kinds = (await client.request("GetSourceFilterKindList"))["responseData"]["sourceFilterKinds"]
                self.assertIn("advanced_masks_filter", filter_kinds)
                self.assertIn("mask_filter_v2", filter_kinds)
                self.assertIn("move_source_filter", filter_kinds)

                transitions = (await client.request("GetTransitionKindList"))["responseData"]["transitionKinds"]
                self.assertIn("move_transition", transitions)
                self.assertIn("fade_transition", transitions)

    @_async_test
    async def test_vertical_scene_reuses_main_input_by_uuid(self):
        async with fake_obs.FakeObsServer(port=0, plugins="all") as server:
            async with fake_obs.ObsWsClient("127.0.0.1", server.port) as client:
                canvases = (await client.request("GetCanvasList"))["responseData"]["canvases"]
                vertical = next(c["canvasUuid"] for c in canvases if c["canvasName"] == "Vertical")
                target = {"canvasUuid": vertical, "sceneName": "Portrait test"}
                self.assertTrue((await client.request("CreateScene", target))["requestStatus"]["result"])
                inputs = (await client.request("GetInputList"))["responseData"]["inputs"]
                camera = next(i for i in inputs if i["inputName"] == "Camera")
                by_name = await client.request("CreateSceneItem", {**target, "sourceName": "Camera"})
                self.assertFalse(by_name["requestStatus"]["result"])
                by_uuid = await client.request("CreateSceneItem", {**target, "sourceUuid": camera["inputUuid"]})
                self.assertTrue(by_uuid["requestStatus"]["result"])
                items = (await client.request("GetSceneItemList", target))["responseData"]["sceneItems"]
                self.assertEqual([i["sourceName"] for i in items], ["Camera"])

    @_async_test
    async def test_all_four_vendor_queries_and_events(self):
        async with fake_obs.FakeObsServer(port=0, plugins="all") as server:
            async with fake_obs.ObsWsClient("127.0.0.1", server.port) as client:
                # 1. aitum-vertical-canvas
                vert = await client.request(
                    "CallVendorRequest",
                    {"vendorName": "aitum-vertical-canvas", "requestType": "status", "requestData": {}},
                )
                self.assertTrue(vert["requestStatus"]["result"])
                self.assertFalse(vert["responseData"]["responseData"]["streaming"])

                start_vert = await client.request(
                    "CallVendorRequest",
                    {"vendorName": "aitum-vertical-canvas", "requestType": "start_streaming", "requestData": {}},
                )
                self.assertTrue(start_vert["responseData"]["responseData"]["streaming"])

                # 2. aitum-multistream (also emits VendorEvent)
                multi = await client.request(
                    "CallVendorRequest",
                    {"vendorName": "aitum-multistream", "requestType": "get_outputs", "requestData": {}},
                )
                outputs = multi["responseData"]["responseData"]["outputs"]
                self.assertTrue(any(o["name"] == "Kick" for o in outputs))

                await client.request(
                    "CallVendorRequest",
                    {"vendorName": "aitum-multistream", "requestType": "start_output", "requestData": {"name": "Kick"}},
                )
                ev = await client.next_event()
                self.assertEqual(ev["eventType"], "VendorEvent")
                self.assertEqual(ev["eventData"]["vendorName"], "aitum-multistream")
                self.assertEqual(ev["eventData"]["eventType"], "output_started")
                self.assertEqual(ev["eventData"]["eventData"]["name"], "aitum_multi_output_Kick")

                # 3. aitum-stream-suite
                suite_out = await client.request(
                    "CallVendorRequest",
                    {"vendorName": "aitum-stream-suite", "requestType": "get_outputs", "requestData": {}},
                )
                self.assertTrue(suite_out["responseData"]["responseData"]["success"])
                self.assertTrue(any(o["name"] == "YouTube" for o in suite_out["responseData"]["responseData"]["outputs"]))

                suite_canvas = await client.request(
                    "CallVendorRequest",
                    {"vendorName": "aitum-stream-suite", "requestType": "get_canvas", "requestData": {}},
                )
                self.assertEqual(suite_canvas["responseData"]["responseData"]["canvas"][0]["name"], "Vertical")

                # 4. sorayuki.multi_rtmp (upstream isRunning schema)
                rtmp = await client.request(
                    "CallVendorRequest",
                    {"vendorName": "sorayuki.multi_rtmp", "requestType": "list_targets", "requestData": {}},
                )
                targets = rtmp["responseData"]["responseData"]["targets"]
                self.assertIn("isRunning", targets[0])
                self.assertFalse(targets[0]["isRunning"])

                started = await client.request(
                    "CallVendorRequest",
                    {"vendorName": "sorayuki.multi_rtmp", "requestType": "start_target", "requestData": {"id": "rtmp-1"}},
                )
                self.assertEqual(started["responseData"]["responseData"]["status"], "start_requested")

                rtmp_after = await client.request(
                    "CallVendorRequest",
                    {"vendorName": "sorayuki.multi_rtmp", "requestType": "list_targets", "requestData": {}},
                )
                self.assertTrue(rtmp_after["responseData"]["responseData"]["targets"][0]["isRunning"])

    @_async_test
    async def test_multi_rtmp_fork_schema_mode(self):
        async with fake_obs.FakeObsServer(port=0, plugins="multi-rtmp-fork") as server:
            async with fake_obs.ObsWsClient("127.0.0.1", server.port) as client:
                rtmp = await client.request(
                    "CallVendorRequest",
                    {"vendorName": "sorayuki.multi_rtmp", "requestType": "list_targets", "requestData": {}},
                )
                targets = rtmp["responseData"]["responseData"]["targets"]
                self.assertIn("streaming", targets[0])
                self.assertNotIn("isRunning", targets[0])

    @_async_test
    async def test_plugin_missing_failure_paths(self):
        async with fake_obs.FakeObsServer(port=0, plugins="none") as server:
            async with fake_obs.ObsWsClient("127.0.0.1", server.port) as client:
                canvases = (await client.request("GetCanvasList"))["responseData"]["canvases"]
                self.assertEqual([c["canvasName"] for c in canvases], ["Main"])

                for vendor, req_type in (
                    ("aitum-vertical-canvas", "status"),
                    ("aitum-multistream", "get_outputs"),
                    ("aitum-stream-suite", "get_outputs"),
                    ("sorayuki.multi_rtmp", "list_targets"),
                ):
                    resp = await client.request(
                        "CallVendorRequest",
                        {"vendorName": vendor, "requestType": req_type, "requestData": {}},
                    )
                    self.assertFalse(resp["requestStatus"]["result"])
                    self.assertEqual(resp["requestStatus"]["code"], fake_obs.STATUS_RESOURCE_NOT_FOUND)
                    self.assertEqual(resp["requestStatus"]["comment"], "No vendor was found by that name.")

                # source-clone input rejected when plugin is absent
                clone_resp = await client.request(
                    "CreateInput",
                    {
                        "sceneName": "Live",
                        "inputName": "Camera Clone",
                        "inputKind": "source-clone",
                        "inputSettings": {"clone": "Camera"},
                    },
                )
                self.assertFalse(clone_resp["requestStatus"]["result"])
                self.assertEqual(clone_resp["requestStatus"]["code"], fake_obs.STATUS_RESOURCE_NOT_FOUND)

                # advanced_masks_filter rejected when plugin is absent
                adv_resp = await client.request(
                    "CreateSourceFilter",
                    {
                        "sourceName": "Camera",
                        "filterName": "Rounded Mask",
                        "filterKind": "advanced_masks_filter",
                        "filterSettings": {},
                    },
                )
                self.assertFalse(adv_resp["requestStatus"]["result"])
                self.assertEqual(adv_resp["requestStatus"]["code"], fake_obs.STATUS_RESOURCE_NOT_FOUND)

                # Stock mask_filter_v2 still succeeds with zero plugins
                stock_resp = await client.request(
                    "CreateSourceFilter",
                    {
                        "sourceName": "Camera",
                        "filterName": "Stock Mask",
                        "filterKind": "mask_filter_v2",
                        "filterSettings": {"type": "mask_alpha_filter.effect"},
                    },
                )
                self.assertTrue(stock_resp["requestStatus"]["result"])

    @_async_test
    async def test_mutations_inputs_filters_transforms_audio_studio_and_batch(self):
        async with fake_obs.FakeObsServer(port=0, plugins="source-clone,advanced-masks") as server:
            async with fake_obs.ObsWsClient("127.0.0.1", server.port) as client:
                # CreateInput (source-clone)
                created = await client.request(
                    "CreateInput",
                    {
                        "sceneName": "Live",
                        "inputName": "Camera Clone",
                        "inputKind": "source-clone",
                        "inputSettings": {"clone": "Camera", "width": 640, "height": 360},
                        "sceneItemEnabled": True,
                    },
                )
                self.assertTrue(created["requestStatus"]["result"])
                item_id = created["responseData"]["sceneItemId"]

                # CreateSourceFilter (advanced_masks_filter + mask_filter_v2)
                for fname, fkind in (
                    ("Rounded Mask", "advanced_masks_filter"),
                    ("Fallback Mask", "mask_filter_v2"),
                ):
                    res = await client.request(
                        "CreateSourceFilter",
                        {
                            "sourceName": "Camera Clone",
                            "filterName": fname,
                            "filterKind": fkind,
                            "filterSettings": {"shape": "circle"},
                        },
                    )
                    self.assertTrue(res["requestStatus"]["result"])

                await client.request(
                    "SetSourceFilterEnabled",
                    {"sourceName": "Camera Clone", "filterName": "Rounded Mask", "filterEnabled": False},
                )
                flist = (await client.request("GetSourceFilterList", {"sourceName": "Camera Clone"}))["responseData"]["filters"]
                by_name = {f["filterName"]: f for f in flist}
                self.assertFalse(by_name["Rounded Mask"]["filterEnabled"])
                self.assertTrue(by_name["Fallback Mask"]["filterEnabled"])

                # SetSceneItemTransform, Enabled, Locked
                await client.request(
                    "SetSceneItemTransform",
                    {
                        "sceneName": "Live",
                        "sceneItemId": item_id,
                        "sceneItemTransform": {"positionX": 120.0, "positionY": 80.0, "cropLeft": 16, "scaleX": 0.5},
                    },
                )
                tf = (await client.request("GetSceneItemTransform", {"sceneName": "Live", "sceneItemId": item_id}))["responseData"]["sceneItemTransform"]
                self.assertEqual(tf["positionX"], 120.0)
                self.assertEqual(tf["cropLeft"], 16)
                self.assertAlmostEqual(tf["width"], 320.0)

                await client.request("SetSceneItemEnabled", {"sceneName": "Live", "sceneItemId": item_id, "sceneItemEnabled": False})
                await client.request("SetSceneItemLocked", {"sceneName": "Live", "sceneItemId": item_id, "sceneItemLocked": True})
                self.assertFalse((await client.request("GetSceneItemEnabled", {"sceneName": "Live", "sceneItemId": item_id}))["responseData"]["sceneItemEnabled"])
                self.assertTrue((await client.request("GetSceneItemLocked", {"sceneName": "Live", "sceneItemId": item_id}))["responseData"]["sceneItemLocked"])

                # Audio: SetInputVolume & SetInputMute
                await client.request("SetInputVolume", {"inputName": "Mic", "inputVolumeMul": 0.5})
                vol = (await client.request("GetInputVolume", {"inputName": "Mic"}))["responseData"]
                self.assertAlmostEqual(vol["inputVolumeMul"], 0.5)
                self.assertLess(vol["inputVolumeDb"], 0.0)

                await client.request("SetInputMute", {"inputName": "Mic", "inputMuted": True})
                self.assertTrue((await client.request("GetInputMute", {"inputName": "Mic"}))["responseData"]["inputMuted"])

                # Studio Mode transition & scene switching
                await client.request("SetStudioModeEnabled", {"studioModeEnabled": True})
                await client.request("SetCurrentPreviewScene", {"sceneName": "BRB"})
                await client.request("TriggerStudioModeTransition")
                prog = (await client.request("GetCurrentProgramScene"))["responseData"]["currentProgramSceneName"]
                prev = (await client.request("GetCurrentPreviewScene"))["responseData"]["currentPreviewSceneName"]
                self.assertEqual(prog, "BRB")
                self.assertEqual(prev, "Live")

                # Streaming & Recording lifecycle
                self.assertTrue((await client.request("StartStream"))["requestStatus"]["result"])
                self.assertTrue((await client.request("GetStreamStatus"))["responseData"]["outputActive"])
                self.assertTrue((await client.request("StopStream"))["requestStatus"]["result"])
                self.assertFalse((await client.request("GetStreamStatus"))["responseData"]["outputActive"])

                self.assertTrue((await client.request("StartRecord"))["requestStatus"]["result"])
                self.assertTrue((await client.request("GetRecordStatus"))["responseData"]["outputActive"])
                stop_rec = await client.request("StopRecord")
                self.assertTrue(stop_rec["requestStatus"]["result"])
                self.assertIn("outputPath", stop_rec["responseData"])

                # RequestBatch (op 8 -> op 9)
                batch_results = await client.batch(
                    [
                        {"requestType": "CreateScene", "requestId": "b1", "requestData": {"sceneName": "Intermission"}},
                        {"requestType": "CreateSceneItem", "requestId": "b2", "requestData": {"sceneName": "Intermission", "sourceName": "Camera"}},
                        {"requestType": "SetCurrentProgramScene", "requestId": "b3", "requestData": {"sceneName": "Intermission"}},
                    ],
                    halt_on_failure=True,
                )
                self.assertEqual(len(batch_results), 3)
                self.assertTrue(all(r["requestStatus"]["result"] for r in batch_results))
                self.assertEqual((await client.request("GetCurrentProgramScene"))["responseData"]["currentProgramSceneName"], "Intermission")

            server.assert_no_screenshots()

    @_async_test
    async def test_privacy_sentinel_records_screenshot_attempts(self):
        async with fake_obs.FakeObsServer(port=0, plugins="all") as server:
            server.assert_no_screenshots()
            async with fake_obs.ObsWsClient("127.0.0.1", server.port) as client:
                shot = await client.request(
                    "GetSourceScreenshot",
                    {"sourceName": "Camera", "imageFormat": "png", "imageWidth": 64, "imageHeight": 36},
                )
                self.assertTrue(shot["requestStatus"]["result"])
                data_uri = shot["responseData"]["imageData"]
                self.assertTrue(data_uri.startswith("data:image/png;base64,"))
                png_bytes = base64.b64decode(data_uri.split(",", 1)[1])
                self.assertTrue(png_bytes.startswith(b"\x89PNG\r\n\x1a\n"))
                self.assertIn(fake_obs.PRIVACY_SENTINEL_MARKER, png_bytes)

                with tempfile.TemporaryDirectory() as tmp:
                    out_file = Path(tmp) / "shot.png"
                    saved = await client.request(
                        "SaveSourceScreenshot",
                        {"sourceName": "Camera", "imageFormat": "png", "imageFilePath": str(out_file)},
                    )
                    self.assertTrue(saved["requestStatus"]["result"])
                    self.assertIn(fake_obs.PRIVACY_SENTINEL_MARKER, out_file.read_bytes())

            self.assertEqual(len(server.screenshot_requests), 2)
            self.assertEqual([r.request_type for r in server.screenshot_requests], ["GetSourceScreenshot", "SaveSourceScreenshot"])
            with self.assertRaisesRegex(AssertionError, "Privacy violation"):
                server.assert_no_screenshots()


if __name__ == "__main__":
    unittest.main()
