// Keep page-world data and credentials away from the WebSocket pairing token.
if (!globalThis.streamerzModerationTab) {
  globalThis.streamerzModerationTab = true;
  chrome.runtime.onConnect.addListener(port => {
    if (port.name !== "streamerz-moderation") return;
    const channel = crypto.randomUUID();
    const post = (op, data = {}) => window.postMessage({ ...data, streamerzModeration: "tab", channel, op }, location.origin);
    const read = event => {
      const data = event.data;
      if (event.source === window && event.origin === location.origin &&
          data?.streamerzModeration === "page" && data.channel === channel) {
        const { streamerzModeration, channel: key, ...message } = data;
        port.postMessage(message);
      }
    };
    window.addEventListener("message", read);
    port.onMessage.addListener(({ op, id }) => {
      if (op === "approve") post("approve", { id });
      if (op === "refresh") post("refresh");
    });
    port.onDisconnect.addListener(() => {
      window.removeEventListener("message", read);
      post("stop");
    });
    post("start");
  });
}
