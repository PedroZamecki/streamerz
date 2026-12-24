// Entry of the background script. Firefox's `browser` answers with promises in every manifest version;
// Chromium has only `chrome`.
import { createBridge } from "./bridge.js";

createBridge({ ext: globalThis.browser ?? chrome, window: globalThis.window, document: globalThis.document, location: globalThis.location }).start();
