"""An AI service is set up and answers chat. The service is a pretend one on this computer, with a made-up key."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import threading

from floating import wait
from journeys.chat import message


class Service(BaseHTTPRequestHandler):
    asked = None

    def log_message(self, *_):
        pass

    def answer(self, body):
        body = json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.answer({"data": [{"id": name} for name in ("quick-large-3", "quick-mini-3", "quick-mini-2")]})

    def do_POST(self):
        prompt = json.loads(self.rfile.read(int(self.headers["Content-Length"])))["messages"][-1]["content"]
        self.asked.append(prompt)
        said = json.dumps([{"viewer": 1, "answer": "At eight, every day!"}]) if "<read>" in prompt else "Hello"
        self.answer({"choices": [{"message": {"content": said}, "finish_reason": "stop"}],
                     "usage": {"prompt_tokens": 900, "completion_tokens": 60}})


def answers(w, locale="en_US"):
    words = json.loads((Path(__file__).resolve().parents[2] / f"assets/locales/{locale}.json").read_text())
    w.words = words
    asked = []
    server = ThreadingHTTPServer(("127.0.0.1", 0), type("Pretend", (Service,), {"asked": asked}))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    # The key goes to the file when the display has no keyring.
    w.expected.append(r"\[WARN\] Keyring unavailable .*")
    try:
        w.start(locale=locale, window=dict(w=1152, h=820, chat=dict(saveHistory=True)))
        w.ask("SimulateChatConnection", platform="twitch", connected=True)
        w.observe("Start with a connected chat", "Chat is ready.", words["chat.options"])
        x, y = w.at(words["nav.page.commands"])
        w.ui(f"wheel {x} {y} 2000")
        w.observe("Scroll the sidebar", "It offers AI & MCP.", words["nav.page.mcp"])
        w.click(words["nav.page.mcp"], "The page has a tab for AI services.", words["mcp.tab.services"])
        new = words["ai.service.new"]
        w.click(words["mcp.tab.services"], "It says what a service is for and offers to add one.", new)
        key = words["ai.service.field.key"]
        w.click(new, "The form asks for a key and says where they are made.", key)
        pick = words["ai.service.field.provider"]
        w.click(pick, "The services are in the list, with their logos.", None, role="ComboBox")
        other = words["ai.service.other"]
        w.begin(f"Pick {other}, the last one, with the keyboard", "It asks for an address too.")
        w.respond(lambda: w.desk.run("xdotool", "key", *["Down"] * 10, "Return"))
        w.check(words["ai.service.field.url"])
        w.type(words["ai.service.field.url"], f"http://127.0.0.1:{server.server_port}/v1")
        w.type(key, "made-up-key", role="PasswordInput")
        w.type(words["ai.service.field.name"], "Quick")
        w.click(words["btn.save"], "The service is there, and its small, newest model was picked.", "quick-mini-3")
        w.click(words["ai.service.test"], "It answered, and today's use is counted.", words["ai.service.state.works"])
        w.ui(f"wheel {x} {y} -2000")
        w.click(words["nav.page.templates"], "The Templates page opens.", words["templates.library"])
        w.click(words["templates.library"], "The ready-made ones are listed.", words["automation.recipe_answers"])
        name = words["automation.recipe_answers"]
        w.click(name, "It says what it does and that nothing is missing for it.", words["templates.install"], role="Cell")
        w.click(words["templates.install"], "It says its settings come next.", words["automation.create_enable"])
        w.click(words["automation.create_enable"],
                "Its settings are in parts: what it answers, what it says, how often and which AI.", words["answers.words"])
        w.click(words["btn.save"], "It is installed and on.", lambda: not w.has(words["answers.words"]))
        w.click(words["nav.page.chat"], "Chat is open.", words["chat.options"])
        w.begin("Sam asks one thing and says two others", "One question to the AI answers it, and the answer is in chat.")
        w.respond(lambda: [message(w, text) for text in ("hello everyone", "!ask when do you start", "nice hat")])
        # Reading takes them, so what the wait found is what there is.
        sent = wait(lambda: w.ask("GetChatOut")["messages"], 25)
        w.check(None)
        if [m["text"] for m in sent] != ["At eight, every day!"] or not sent[0].get("replyTo"):
            w.fail(f"Expected one reply, got {sent}")
        questions = [prompt for prompt in asked if "<read>" in prompt]
        if len(questions) != 1 or "nice hat" in questions[0] or "Sam" in questions[0]:
            w.fail(f"Expected one question with only what was asked, got {questions}")
    finally:
        server.shutdown()


def answers_pt(w):
    answers(w, "pt_BR")
