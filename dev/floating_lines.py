"""Chat lines for the floating chat's tests, as the core sends them, with pictures made here."""
from pathlib import Path

from PIL import Image, ImageDraw


def pictures(folder):
    """A moving emote (10 frames a second), a still one, a badge and a face."""
    folder = Path(folder)
    wave, still, badge, face = (folder / name for name in ("wave.gif", "still.png", "badge.png", "face.png"))
    if not face.exists():
        frames = []
        for n in range(6):
            frame = Image.new("RGBA", (56, 56))
            draw = ImageDraw.Draw(frame)
            draw.ellipse((4, 4, 52, 52), fill="#ffcc33")
            draw.ellipse((8 + n * 6, 18, 18 + n * 6, 28), fill="#222222")
            frames.append(frame)
        frames[0].save(wave, save_all=True, append_images=frames[1:], duration=100, loop=0, disposal=2)
        shape = Image.new("RGBA", (112, 56))
        ImageDraw.Draw(shape).rounded_rectangle((2, 2, 110, 54), 20, fill="#e0409a")
        shape.save(still)
        mark = Image.new("RGBA", (36, 36), "#00ad03")
        ImageDraw.Draw(mark).polygon([(8, 28), (18, 6), (28, 28)], fill="white")
        mark.save(badge)
        Image.new("RGB", (100, 100), "#7ab8d8").save(face)
    return [str(p) for p in (wave, still, badge, face)]


def emote(folder):
    return {"user": "Sam", "platform": "twitch", "parts": [{"e": "Wave", "u": "https://t/wave"}],
            "files": {"https://t/wave": pictures(folder)[0]}}


def LINES(folder):
    wave, still, badge, face = pictures(folder)
    files = {"https://t/wave": wave, "https://t/still": still, "https://t/badge": badge, "https://t/face": face}
    line = lambda platform, user, color, *parts, **more: dict(
        platform=platform, user=user, color=color, time="18:25", files=files,
        parts=[p if isinstance(p, dict) else {"t": p} for p in parts], **more)
    waves, stays = {"e": "Wave", "u": "https://t/wave"}, {"e": "Still", "u": "https://t/still"}
    return [
        line("twitch", "Jo", "#0000ff", "Just made it! What did I miss? ", waves, badges=[{"url": "https://t/badge"}]),
        line("youtube", "Maya", "#ff8686", "@pedro that was so close", avatar="https://t/face"),
        line("kick", "Ari", "#6fe68d", "One more round? ", stays, badges=[{"art": "kick-moderator"}, {"art": "kick-vip"}]),
        line("tiktok", "נועה", "#6acaff", "שלום עולם, משחק טוב 7 פעמים"),
        line("twitch", "a_name_as_long_as_they_get", "#bd9bff", "This is my favourite map. Take the path on the left after the bridge.",
             reply={"user": "Maya", "text": "which way now? I always get lost right after the bridge"}),
        line("kick", "Yuki", "#ff9d5c", "こんにちは！今日の配信も楽しみにしています。頑張ってください"),
        line("youtube", "Lea", "#ffd75c", "waves at everyone", action=True),
        line("twitch", "Nia", "#5cffd1", "hello from a new place", tag="First message", accent="#9146ff"),
        line("kick", "Ari", "#6fe68d", event="Gifted 5 subscriptions", icon="gift", accent="#53fc18"),
        line("twitch", "Kai", "#ff7ab6", {"e": "Cheer", "u": "https://t/still", "bits": 500, "color": "#1db2a6"}, " good luck", event="Cheered", icon="gem", accent="#9146ff", cost=500, costIcon="gem"),
    ]
