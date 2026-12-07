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
    let observer, documentObserver, observed, twitch, restoreTwitch;
    let held = new Map();
    const awaiting = new Set();
    let ready;

    function status(value) {
      if (ready === value) return;
      ready = value;
      send("feed", { ready });
    }

    function syncHeld() {
      if (!observed) return;
      const next = new Map();
      for (const element of observed.querySelectorAll(renderer)) {
        const data = element.data;
        if (!data?.id) continue;
        const user = text(data.authorName) || element.querySelector("#author-name")?.textContent.trim();
        const body = text(data.message) || element.querySelector("#message")?.textContent.trim();
        if (user && body) next.set(data.id, {
          element, user, text: body, userId: data.authorExternalChannelId || "",
          canApprove: Boolean(approval(element)),
        });
        if (next.size >= 20) break;
      }
      for (const id of held.keys()) {
        if (!next.has(id)) send("removed", { id });
      }
      for (const [id, {user, text, userId, canApprove}] of next) {
        const previous = held.get(id);
        if (!previous || previous.canApprove !== canApprove || previous.text !== text ||
            previous.user !== user || previous.userId !== userId) {
          send("held", { id, user, text, userId, canApprove });
        }
      }
      held = next;
      if (awaiting.size) {
        for (const item of observed.querySelectorAll("yt-live-chat-text-message-renderer")) {
          const id = item.data?.id;
          if (awaiting.delete(id)) send("approved", { id });
        }
      }
    }

    function observeChat() {
      const target = document.querySelector("yt-live-chat-item-list-renderer");
      if (target === observed) return;
      observed = target;
      observer?.disconnect();
      status(Boolean(target));
      if (!target) {
        for (const id of held.keys()) send("removed", { id });
        held.clear();
        return;
      }
      syncHeld();
      observer = new MutationObserver(syncHeld);
      observer.observe(target, { childList: true, subtree: true, attributes: true,
        attributeFilter: ["disabled", "aria-label"] });
    }

    function onTwitch(event) {
      let notice;
      try { notice = JSON.parse(event.detail); } catch { return; }
      if (notice?.type !== "chat-highlight") return;
      const { msg_id: id, highlights } = notice.data || {};
      const raid = Array.isArray(highlights) && highlights.find(item => item.type === "raider");
      if (id && raid?.source_channel_id) send("raid", { id, source: raid.source_channel_id });
    }

    function bindTwitch(value) {
      const source = typeof value?.addEventListener === "function" &&
        typeof value?.removeEventListener === "function" ? value : undefined;
      if (twitch !== source) {
        twitch?.removeEventListener("notification", onTwitch);
        twitch = source;
        twitch?.addEventListener("notification", onTwitch);
      }
      status(Boolean(twitch));
    }

    function watchTwitch() {
      const name = "__twitch_pubsub_events";
      const before = Object.getOwnPropertyDescriptor(window, name);
      let value = window[name];
      bindTwitch(value);
      if ((before && (!before.configurable || !before.writable)) || (!before && !Object.isExtensible(window))) return;
      const get = () => value;
      Object.defineProperty(window, name, { configurable: true, enumerable: before?.enumerable ?? true,
        get, set(next) { value = next; bindTwitch(next); } });
      restoreTwitch = () => {
        if (Object.getOwnPropertyDescriptor(window, name)?.get !== get) return;
        if (before || value !== undefined) {
          Object.defineProperty(window, name, before ? { ...before, value } :
            { configurable: true, enumerable: true, writable: true, value });
        } else delete window[name];
      };
    }

    const read = event => {
      const data = event.data;
      if (event.source !== window || event.origin !== location.origin ||
          data?.streamerzModeration !== "tab" || data.channel !== channel) return;
      if (data.op === "stop") disconnect();
      if (data.op === "refresh") {
        if (isYoutube) observeChat();
        else bindTwitch(window.__twitch_pubsub_events);
      }
      if (isYoutube && data.op === "approve") {
        const element = held.get(data.id)?.element;
        const button = element?.isConnected && element.data?.id === data.id && approval(element);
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
      documentObserver = new MutationObserver(() => {
        if (!observed?.isConnected) observeChat();
      });
      documentObserver.observe(document, { childList: true, subtree: true });
    } else watchTwitch();
    function disconnect() {
      window.removeEventListener("message", read);
      observer?.disconnect();
      documentObserver?.disconnect();
      twitch?.removeEventListener("notification", onTwitch);
      restoreTwitch?.();
      held.clear();
      awaiting.clear();
      stop = null;
    }
    stop = disconnect;
  });
})();
