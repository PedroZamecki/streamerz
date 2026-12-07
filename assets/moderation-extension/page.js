(() => {
  if (window.streamerzModerationPage) return;
  window.streamerzModerationPage = true;
  let stop;
  const isYoutube = location.hostname === "www.youtube.com";
  const renderer = "yt-live-chat-auto-mod-message-renderer";
  const text = value => value?.simpleText ?? value?.runs?.map(run => run.text || "").join("") ?? "";

  // Native controls are scoped to the matching held item. Never click a generic chat button.
  function approval(element) {
    return [...element.querySelectorAll("button")].find(button => {
      const label = (button.getAttribute("aria-label") || button.textContent).trim().toLowerCase();
      return !button.disabled && ["show", "show message", "exibir", "mostrar", "mostrar mensagem", "exibir mensagem"].includes(label);
    });
  }

  window.addEventListener("message", event => {
    const message = event.data;
    if (event.source !== window || event.origin !== location.origin ||
        message?.streamerzModeration !== "tab" || message.op !== "start") return;
    stop?.();
    const { channel } = message;
    const send = (op, data) => window.postMessage({ ...data, streamerzModeration: "page", channel, op }, location.origin);
    let observer, observed, twitch;
    let held = new Map();
    const awaiting = new Set();

    function syncHeld() {
      const next = new Map();
      for (const element of document.querySelectorAll(renderer)) {
        const data = element.data;
        if (!data?.id || !approval(element)) continue;
        const user = text(data.authorName) || element.querySelector("#author-name")?.textContent.trim();
        const body = text(data.message) || element.querySelector("#message")?.textContent.trim();
        if (user && body) next.set(data.id, {
          element, user, text: body, userId: data.authorExternalChannelId || "",
        });
        if (next.size >= 20) break;
      }
      for (const id of held.keys()) {
        if (!next.has(id)) send("removed", { id });
      }
      for (const [id, {user, text, userId}] of next) {
        if (!held.has(id)) send("held", { id, user, text, userId });
      }
      held = next;
      if (awaiting.size) {
        for (const item of document.querySelectorAll("yt-live-chat-text-message-renderer")) {
          const id = item.data?.id;
          if (awaiting.delete(id)) send("approved", { id });
        }
      }
    }

    function observeChat() {
      const target = document.querySelector("yt-live-chat-item-list-renderer");
      if (!target || target === observed) return;
      observed = target;
      observer?.disconnect();
      syncHeld();
      observer = new MutationObserver(syncHeld);
      observer.observe(target, { childList: true, subtree: true });
    }

    function onTwitch(event) {
      let notice;
      try { notice = JSON.parse(event.detail); } catch { return; }
      if (notice?.type !== "chat-highlight") return;
      const { msg_id: id, highlights } = notice.data || {};
      const raid = Array.isArray(highlights) && highlights.find(item => item.type === "raider");
      if (id && raid?.source_channel_id) send("raid", { id, source: raid.source_channel_id });
    }

    const read = event => {
      const data = event.data;
      if (event.source !== window || event.origin !== location.origin ||
          data?.streamerzModeration !== "tab" || data.channel !== channel) return;
      if (data.op === "stop") stop();
      if (isYoutube && data.op === "approve") {
        const element = held.get(data.id)?.element;
        const button = element?.isConnected && approval(element);
        if (button) {
          if (awaiting.size >= 20) awaiting.delete(awaiting.values().next().value);
          awaiting.add(data.id);
          button.click();
        } else send("reviewFailed", { id: data.id });
      }
    };
    window.addEventListener("message", read);
    if (isYoutube) {
      observeChat();
      if (!observed) {
        customElements.whenDefined("yt-live-chat-item-list-renderer").then(() => {
          if (stop === disconnect) observeChat();
        });
      }
    } else {
      twitch = window.__twitch_pubsub_events;
      twitch?.addEventListener("notification", onTwitch);
    }
    function disconnect() {
      window.removeEventListener("message", read);
      observer?.disconnect();
      twitch?.removeEventListener("notification", onTwitch);
      held.clear();
      awaiting.clear();
      stop = null;
    }
    stop = disconnect;
  });
})();
