// Runs before the page does, in its main document only. A new call takes back what the last one did first: a change of
// the options needs no reload, and the page keeps its place.
({clear, locked, messages, chat, opacity, css}) => {
    const key = Symbol.for("Streamerz.backdrop"), mark = "data-streamerz", ink = "--streamerz-ink";
    window[key]?.();
    if (!clear && opacity >= 1) return;

    // Their class names come and go. What stays is where the messages are: the rest is beside them.
    const extras = {
        twitch: '.stream-chat-header,.chat-input,.chat-room__viewer-card,.snackbar-overlay__list,.community-highlight-stack__card,.chat-room__content:has([class*="chat-list--"])>:not([class*="chat-list--"]):not(:has([class*="chat-list--"]))',
        youtube: 'yt-live-chat-header-renderer,yt-live-chat-message-input-renderer,yt-live-chat-ticker-renderer,yt-live-chat-banner-manager,yt-live-chat-viewer-engagement-message-renderer,yt-live-chat-restricted-participation-renderer,#input-panel,#action-panel,#panel-pages,#separator',
        kick: '#channel-chatroom :has(#chatroom-messages)>:not(#chatroom-messages):not(:has(#chatroom-messages))',
    }[chat];
    const panels = {
        twitch: '.chat-room,.stream-chat,.chat-shell,.chat-scrollable-area__message-container,.chat-line__message',
        youtube: 'yt-live-chat-app,yt-live-chat-renderer,yt-live-chat-item-list-renderer,yt-live-chat-text-message-renderer,#contents,#items',
        kick: '#chatroom,#chatroom-messages,[data-chat-entry]',
    }[chat];

    // WebKit's bars lie over the page, so it stays as it is without them, and a clear one still has an outline there.
    const over = navigator.vendor.startsWith("Apple") ? ";scrollbar-width:none!important" : "";
    // The white set here is a step off, so a page's own white is never taken for it.
    // What is important in a layer wins over a page's own importants, and an earlier layer over a later one: the
    // user's come first.
    const yours = new CSSStyleSheet(), ours = new CSSStyleSheet();
    const sheets = [yours, ours];
    yours.replaceSync(`@layer streamerz-yours,streamerz-custom,streamerz;@layer streamerz-yours{${css}}`);
    // Match the priority of our rules even when the person's CSS is ordinary. Keep their explicit
    // importants in the earlier layer. Do this once, not by matching every element against every rule.
    if (css) {
        const custom = new CSSStyleSheet();
        custom.replaceSync(`@layer streamerz-custom{${css}}`);
        const overrides = ["background-color", "color", "text-shadow", "display", "opacity",
            "scrollbar-width", "scrollbar-color", "border-color", "transition"];
        const promote = rules => {
            for (const rule of rules) {
                if (rule.cssRules) promote(rule.cssRules);
                if (!rule.selectorText || !rule.style) continue;
                for (const name of overrides) {
                    const value = rule.style.getPropertyValue(name);
                    if (value) rule.style.setProperty(name, value, "important");
                }
            }
        };
        promote(custom.cssRules);
        sheets.push(custom);
    }
    ours.replaceSync(`@layer streamerz{${opacity < 1 ? `html{opacity:${opacity}!important}` : ""}${!clear ? "" : `
        html,body,[${mark}~=clear]${panels ? "," + panels : ""}{background-color:transparent!important}
        [${mark}~=over]{text-shadow:0 1px 2px #000,0 0 4px #000,0 0 1px #000!important}
        [${mark}~=flat]{text-shadow:none!important}
        [${mark}~=light]{color:#feffff!important}
        [${mark}~=own]{color:var(${ink})!important}
        [${mark}~=tint]{color:color-mix(in oklab,var(${ink}),#fff 55%)!important}
        [${mark}=""]{transition:none!important}
        ${locked ? `*{scrollbar-color:transparent transparent!important${over}}
            ::-webkit-scrollbar-thumb,::-webkit-scrollbar-track{background:transparent!important;border-color:transparent!important}` : ""}
        ${locked && messages && extras ? `:is(${extras}){display:none!important}` : ""}`}}`);
    const dress = () => {
        if (!document.adoptedStyleSheets.includes(ours)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, ...sheets];
    };
    const undress = () => {
        document.adoptedStyleSheets = document.adoptedStyleSheets.filter(sheet => !sheets.includes(sheet));
    };
    dress();
    if (!clear) {
        window[key] = () => { undress(); delete window[key]; };
        return;
    }

    // How light a colour is, from 0 to 1, how much of it there is, and whether it is more than a grey.
    function tone(color) {
        const kind = color.slice(0, color.indexOf("("));
        const [a = 0, b = 0, c = 0, alpha = 1] = (color.slice(kind.length + 1).replace(/^[a-z][\w-]* /, "")
            .match(/-?[\d.]+(?:e-?\d+)?/g) || []).map(Number);
        if (kind.startsWith("ok")) return {light: a, alpha, hue: Math.hypot(b, kind === "oklab" ? c : 0) > .06};
        if (kind.startsWith("l")) return {light: a / 100, alpha, hue: Math.hypot(b, kind === "lab" ? c : 0) > 20};
        const most = kind.startsWith("rgb") ? 255 : 1;
        return {light: (a * .213 + b * .715 + c * .072) / most, alpha, hue: Math.max(a, b, c) - Math.min(a, b, c) > most * .25};
    }

    // Everything is read first and written after: a page is measured once for a change, however much came.
    function look(all) {
        for (const el of all) if (/light|tint|own|flat/.test(el.getAttribute(mark))) el.setAttribute(mark, "");
        const seen = new Map();
        const read = el => {
            let was = seen.get(el);
            if (was) return was;
            const style = getComputedStyle(el), box = el.getBoundingClientRect();
            const wide = Math.min(innerWidth, box.right) - Math.max(0, box.left);
            const high = Math.min(innerHeight, box.bottom) - Math.max(0, box.top);
            const most = el === document.documentElement || el === document.body
                || (wide > 0 && high > 0 && wide * high >= innerWidth * innerHeight * .6);
            const picture = style.backgroundImage !== "none";
            const clears = most && !picture;
            const own = picture || (!clears && tone(style.backgroundColor).alpha >= .4);
            const up = el.parentElement && read(el.parentElement);
            // A card starts here. What only came down to it is as it was before the text around it changed.
            const card = own && up && !up.on;
            // Its colour without what was changed here.
            const plain = /light|tint/.test(el.getAttribute(mark)) ? el.style.getPropertyValue(ink)
                : up && style.color === up.style.color ? up.plain : style.color;
            was = {style, clears, plain, on: own || !!up?.on, flat: card && style.textShadow === up.style.textShadow,
                own: card && style.color === up.style.color};
            seen.set(el, was);
            return was;
        };
        const marks = [];
        for (const el of all) {
            const {style, clears, plain, on, flat, own} = read(el);
            const found = [clears && "clear", flat && "flat", own && "own"].filter(Boolean);
            let color = own && plain;
            // Text with something of the page behind it is as readable as the page made it.
            if (!on && (clears || Array.from(el.childNodes).some(n => n.nodeType === 3 && n.data.trim()))) {
                const {light, alpha, hue} = tone(style.color);
                found.push("over");
                if (light < .55 || alpha < .7) {
                    const keep = hue && alpha >= .7;
                    found.push(keep ? "tint" : "light");
                    color = style.color;
                }
            }
            marks.push([el, found.join(" "), color]);
        }
        for (const [el, found, color] of marks) {
            if (color) el.style.setProperty(ink, color);
            else if (el.style.length) el.style.removeProperty(ink);
            if (!found) el.removeAttribute(mark);
            else if (el.getAttribute(mark) !== found) el.setAttribute(mark, found);
        }
        // What was written here is no news.
        changes.takeRecords();
    }
    const every = () => {
        dress();
        look(Array.from(document.getElementsByTagName("*")).filter(el => el instanceof HTMLElement && !el.closest("head")));
    };
    const changes = new MutationObserver(records => {
        dress();
        const all = new Set();
        const add = el => { if (el instanceof HTMLElement && el.isConnected && !el.closest("head")) all.add(el); };
        for (const {type, target, addedNodes} of records) {
            // A theme is often a class up there, and changes everything under it.
            if (type === "attributes" && (target === document.documentElement || target === document.body)) return every();
            add(target);
            if (type === "attributes") continue;
            for (const node of addedNodes) {
                if (all.has(node) || !(node instanceof HTMLElement)) continue;
                add(node);
                if (all.has(node)) for (const child of node.getElementsByTagName("*")) add(child);
            }
            // What holds it may have grown.
            for (let up = target.parentElement; up && !all.has(up); up = up.parentElement) {
                if (!up.getAttribute(mark)?.includes("clear")) add(up);
            }
        }
        if (all.size) look(all);
    });
    // A style sheet that came later has no other sign.
    const loaded = event => { if (event.target === document || event.target.sheet) every(); };
    changes.observe(document, {childList: true, subtree: true, attributes: true, attributeFilter: ["class", "style"]});
    addEventListener("resize", every);
    addEventListener("load", loaded, true);
    if (document.documentElement) every();
    window[key] = () => {
        changes.disconnect();
        removeEventListener("resize", every);
        removeEventListener("load", loaded, true);
        undress();
        for (const el of document.querySelectorAll(`[${mark}]`)) {
            el.removeAttribute(mark);
            el.style.removeProperty(ink);
        }
        delete window[key];
    };
}
