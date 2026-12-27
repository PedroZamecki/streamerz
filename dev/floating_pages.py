"""Local pages for the floating window's tests, the same on Linux and on Windows. No network.

The chats are put together as Twitch, YouTube and Kick do it (seen signed out in December 2026): their own names, their
page's own backdrop, rules that are important or in a layer, everything added after the page loaded, and all of it made
again a moment later. Every part has a fixed place, so a test only looks at a few points.
"""
# In points from the corner of the page, which is WIDE by HIGH.
WIDE, HIGH = 400, 466
HEAD, EXTRA, FIRST, SECOND, CARD, BLANK, INPUT = 20, 58, 92, 122, 160, 300, 436

_LATE = """<script>
const make=()=>{document.querySelector("%(root)s")?.remove();document.body.insertAdjacentHTML("beforeend",`%(body)s`)};
setTimeout(make,60);setTimeout(()=>{document.documentElement.className="again";make()},900);setTimeout(make,1000)</script>"""
_BOX = """*{box-sizing:border-box}body{margin:0;font:700 18px sans-serif}
.column{height:100vh;display:flex;flex-direction:column}.head{height:40px}.extra{height:36px}.foot{height:60px}.list{flex:1;min-height:0}
.line{height:30px;padding:4px 10px;line-height:22px}.card{margin:4px 10px;height:40px;padding:8px}"""

TWITCH = f"""<!doctype html><style>{_BOX}body{{background:#0e0e10;color:#efeff1}}</style><style id=late></style><body><script>
const rules=late.sheet;  // As its style library does: no element says that a rule came.
rules.insertRule(".Layout-a{{display:flex!important;flex-direction:column}}");
rules.insertRule(".Layout-b{{background-color:#18181b!important}}");</script>
""" + _LATE % dict(root=".stream-chat", body="""<div class="stream-chat column">
<div class="Layout-a Layout-b stream-chat-header head">Stream Chat</div>
<section class="Layout-a Layout-b chat-room" style="flex:1"><div class="Layout-a chat-room__content" style="flex:1">
<div class="Layout-a Layout-b extra"><button class=x>Top gifters</button></div>
<div class="Layout-a chat-list--default list"><div class="chat-scrollable-area__message-container" role=log>
<div class="chat-line__message line">Kim: Hello</div><div class=line><span style="color:#0000ff">Sam</span>: <span>Bye</span></div>
<div class=card style="background:#5c16c5">Announcement</div></div></div>
<div class="Layout-a Layout-b chat-input foot">Send a message</div></div></section></div>""")

YOUTUBE = f"""<!doctype html><style>{_BOX}yt-live-chat-app{{display:block}}yt-live-chat-renderer{{background:#fff;color:#0f0f0f}}
yt-live-chat-header-renderer,#input-panel{{display:block;background:#fff}}yt-live-chat-ticker-renderer{{display:block;background:#eee}}
yt-live-chat-text-message-renderer,yt-live-chat-paid-message-renderer{{display:block}}</style><body>
""" + _LATE % dict(root="yt-live-chat-app", body="""<yt-live-chat-app><yt-live-chat-renderer class=column>
<yt-live-chat-header-renderer class=head>Live chat</yt-live-chat-header-renderer>
<yt-live-chat-ticker-renderer class=extra>Members</yt-live-chat-ticker-renderer>
<div id=contents class=list><div id=items><yt-live-chat-text-message-renderer class=line>Kim Hello</yt-live-chat-text-message-renderer>
<yt-live-chat-text-message-renderer class=line><span style="color:#606060">Sam</span> <span>Bye</span></yt-live-chat-text-message-renderer>
<yt-live-chat-paid-message-renderer class=card style="background:#1de9b6">US$5</yt-live-chat-paid-message-renderer></div></div>
<div id=input-panel class=foot>Chat...</div></yt-live-chat-renderer></yt-live-chat-app>""")

KICK = f"""<!doctype html><style>@layer base,utilities;{_BOX}body{{background:#090b0f;color:#fff}}
@layer utilities{{.surface{{background-color:oklch(.22 .01 260)}}.quiet{{color:rgb(255 255 255/.4)}}}}</style><body>
""" + _LATE % dict(root="#channel-chatroom", body="""<div id=channel-chatroom class="surface column"><div class=column style="flex:1">
<div class="surface head">Chat</div><div class="surface extra">Leaderboard</div>
<div class="list"><div id=chatroom-messages><div class=line>Kim: Hello</div><div class=line><button class=quiet
style="all:unset;color:rgb(255 255 255/.4)">Replying to: Kim</button></div><div class=card style="background:#f3f4f6;color:#111">Gift</div></div></div>
<div id=chatroom-footer class="surface foot">Send a message</div></div></div>""")

# The colour of the card, which is a thing of the chat and stays as it is.
CHATS = {"twitch": (TWITCH, (92, 22, 197)), "youtube": (YOUTUBE, (29, 233, 182)), "kick": (KICK, (243, 244, 246))}

# A page with sound and video of its own, in every way there is. It turns green once all of its script ran.
MEDIA = """<!doctype html><style>body{margin:0;background:#a00;color:#fff}</style><body>Playing<video autoplay loop muted src="none.webm"></video>
<audio autoplay src="none.wav"></audio><div id=ok style="position:fixed;left:100px;top:100px;width:100px;height:60px;background:#f00"></div><script>
const all=[document.querySelector("video"),new Audio("none.wav"),document.createElement("audio")];
// Chromium never answers for a sound with no source.
const wait=()=>new Promise(done=>setTimeout(done,500));
Promise.allSettled(all.map(one=>Promise.race([one.play(),wait()]))).then(()=>ok.style.background="#0f0");
if(window.AudioContext)new AudioContext()</script></body>"""


def judge(at, part, name, locked, only=True):
    """Whether a chat looks as it should. `at(x, y)` is the colour of a point of the page and `part(x, y, w, h)` all the
    colours of a piece of it, as (r, g, b), or None for what is behind the window. Returns what is wrong."""
    card = CHATS[name][1]
    wrong = []
    # With the header and the banner gone, the messages come up.
    up = HEAD * 2 + 36 if locked and only else 0

    def clear(what, y, wanted=True):
        # On both ends: text may be in the middle.
        found = [at(x, y) for x in (300, 380)]
        if (found == [None, None]) != wanted:
            wrong.append(f"{what} is {'not ' if wanted else ''}see-through: {found}")

    clear("the empty part", BLANK)
    clear("beside a message", FIRST - up)
    if at(300, CARD - up) != card:
        wrong.append(f"the card changed: {at(300, CARD - up)}")
    elif set(part(14, CARD - up - 8, 3, 16)) != {card}:
        wrong.append("the words of the card have an outline")
    elif name == "twitch" and max(min(c) for c in part(18, CARD - up - 8, 90, 16) if c) < 180:
        wrong.append("the light words of the card changed colour")
    elif name != "twitch" and min(max(c) for c in part(18, CARD - up - 8, 60, 16) if c) > 60:
        wrong.append("the dark words of the card changed colour")
    if locked and only:
        clear("the input box", INPUT)
    else:
        clear("the header", HEAD, False)
        if name != "youtube" and max((min(c) for c in part(10, 8, 100, 24) if c), default=0) < 180:
            wrong.append("the words of the header changed colour")
    for what, y in (("a message", FIRST), ("a quiet name", SECOND)):
        light = max((min(c) for c in part(10, y - up - 12, 150, 24) if c), default=0)
        if light < 150:
            wrong.append(f"{what} is hard to read: {light}")
    return wrong
