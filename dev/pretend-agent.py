#!/usr/bin/env -S python3 -P
"""A pretend AI agent for testing Ask AI: speaks the Agent Client Protocol on stdin/stdout, has two
models, and calls Streamerz's real MCP server. Nothing goes to any provider. (-P: dev/locale.py would
stand in for Python's own module.)

What it does depends on the words of the request:
  command   writes, makes a chat command, writes again
  delete    makes a chat command, then deletes it
  build     makes six chat commands, with words in between
  ask       asks two questions, then answers with what was said
  plan      looks around, tries a change and writes a plan
  slow      writes for a minute, until it is stopped
  fail      ends with an error that needs a person
  drop      loses the connection after a call, the first two times, then finishes
  limit     reaches its usage limit for two minutes, the first time, then finishes
  stuck     says nothing more and ignores Stop
  die       ends in the middle, the first time
Anything else is answered with a line that names the model.
"""
import json
import os
import subprocess
import sys
import tempfile
import threading
import time

lines = iter(sys.stdin.readline, "")
picked = {"model": "small", "effort": "default"}
cancelled = threading.Event()
servers = []


def send(message):
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
    sys.stdout.flush()


def update(kind, **fields):
    send({"method": "session/update", "params": {"sessionId": "S", "update": {"sessionUpdate": kind, **fields}}})


def say(text):
    for word in text.split(" "):
        if cancelled.is_set():
            return
        update("agent_message_chunk", content={"type": "text", "text": word + " "})
        time.sleep(.02)


def options():
    def option(key, category, values):
        return {"id": key, "category": category, "type": "select", "currentValue": picked[key], "options": values}
    return [
        option("model", "model", [{"value": "small", "name": "Small", "description": "Quick answers"}, {"value": "large", "name": "Large", "description": "Long jobs"}]),
        option("effort", "thought_level", [{"value": value, "name": value} for value in ("default", "low", "high")]),
    ]


class Tools:
    """Streamerz's own MCP server, started as a real agent starts it."""

    def __init__(self, server):
        env = dict(os.environ, **{entry["name"]: entry["value"] for entry in server["env"]})
        self.child = subprocess.Popen([server["command"], *server["args"]], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.next = 0
        self.ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "pretend", "version": "1"}})

    def ask(self, method, params):
        self.next += 1
        self.child.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params}) + "\n")
        self.child.stdin.flush()
        for line in self.child.stdout:
            answer = json.loads(line)
            if answer.get("id") == self.next:
                return answer.get("result") or {"isError": True, "content": [{"type": "text", "text": json.dumps(answer.get("error"))}]}
        return {"isError": True, "content": []}

    def call(self, name, arguments):
        call = f"c{time.monotonic_ns()}"
        update("tool_call", toolCallId=call, title=f"streamerz/{name}", status="pending", rawInput=arguments)
        answer = self.ask("tools/call", {"name": name, "arguments": arguments})
        text = "".join(part.get("text", "") for part in answer.get("content", []))
        update("tool_call_update", toolCallId=call, status="failed" if answer.get("isError") else "completed", rawOutput=text)
        return text


def times(what):
    """How often this has happened to this Streamerz: each try is a new process, so a file counts."""
    path = os.path.join(tempfile.gettempdir(), f"pretend-agent-{what}-{os.getppid()}")
    try:
        with open(path) as file:
            count = int(file.read())
    except (OSError, ValueError):
        count = 0
    with open(path, "w") as file:
        file.write(str(count + 1))
    return count


def answer(number, prompt):
    try:
        work(number, prompt)
    except Exception as error:  # a thread that dies in silence would look like a request that never ends
        send({"id": number, "error": {"code": -32000, "message": f"The pretend agent broke: {error!r}"}})


def work(number, prompt):
    request = prompt.rsplit("Request:\n", 1)[-1].lower()
    reason = "end_turn"
    if "fail" in request:
        return send({"id": number, "error": {"code": -32000, "message": "Authentication required: the pretend agent failed on purpose"}})
    if "drop" in request and times("drop") < 2:
        Tools(servers[0]).call("list_actions", {})
        say("I looked at your actions, and")
        return send({"id": number, "error": {"code": -32603, "message": "Internal error", "data": "stream disconnected before completion"}})
    if "limit" in request and times("limit") < 1:
        until = time.strftime("%H:%M", time.localtime(time.time() + 120))
        return send({"id": number, "error": {"code": -32603, "message": f"You've hit your usage limit. Try again at {until}."}})
    if "die" in request.split() and times("die") < 1:
        say("I am about to")
        os._exit(1)
    if "stuck" in request:
        while True:
            time.sleep(60)
    if "slow" in request:
        # Paragraphs and lists, as a real answer has: one endless paragraph is laid out again at every word.
        while not cancelled.is_set() and time.monotonic() < started + 60:
            say("Still **writing** this answer, " + "with words enough to fill a few lines of the chat " * 3 + "in `one` paragraph.\n\n")
            say("- **First** thing it would do\n- Second thing, a little longer than the first\n\n")
    elif "ask" in request.split():
        said = Tools(servers[0]).call("ask_streamer", {"questions": [
            {"question": "Which colour should the alerts have?", "options": [
                {"label": "Teal", "about": "Calm, and it matches your overlay"}, {"label": "Red", "about": "Hard to miss"}]},
            {"question": "Which platforms?", "multiple": True, "options": ["Twitch", "YouTube", "Kick"]}]})
        say(f"Then this is it: `{said}`")
    elif "plan" in request.split():
        tools = Tools(servers[0])
        tools.call("list_actions", {})
        tools.call("create_chat_command", {"name": "Planned", "aliases": ["!planned"], "reply": "Hi"})
        say("Here is what I would do:\n\n1. Make a command `!hello`\n2. Show it on your [Commands](streamerz:commands) page\n\n```json\n{\"reply\": \"Hi\"}\n```")
    elif "build" in request.split():
        tools = Tools(servers[0])
        say("I'll look at what you have.")
        tools.call("list_actions", {})
        for n in range(1, 7):
            tools.call("create_chat_command", {"name": f"Built {n}", "aliases": [f"!built{n}"], "reply": "Hello %user%"})
            if n == 3:
                say("Half of them are there. Now the others.")
        say("All six commands are there. See them on [Commands](streamerz:commands).")
    elif "command" in request or "delete" in request:
        tools = Tools(servers[0])
        say("I'll look at your setup first.")
        tools.call("list_actions", {})
        name = "Pretend gone" if "delete" in request else "Pretend"
        made = tools.call("create_chat_command", {"name": name, "aliases": ["!" + name.replace(" ", "-").lower()], "reply": "Hello %user%"})
        if "delete" in request:
            tools.call("delete", {"what": "command", "id": json.loads(made)["id"]})
        say("Done.\n\n- **Command** `!pretend` answers in chat\n- Try it in the Commands page")
        tools.child.kill()
    else:
        say(f"Answered by {picked['model']} at {picked['effort']} effort.")
    if cancelled.is_set():
        reason = "cancelled"
    send({"id": number, "result": {"stopReason": reason}})


for line in lines:
    message = json.loads(line)
    number, params = message.get("id"), message.get("params", {})
    method = message.get("method")
    if method == "initialize":
        send({"id": number, "result": {"protocolVersion": 1, "agentInfo": {"name": "pretend", "version": "1.0"}, "agentCapabilities": {}}})
    elif method == "session/new":
        servers = params["mcpServers"]
        send({"id": number, "result": {"sessionId": "S", "configOptions": options()}})
    elif method == "session/set_config_option":
        picked[params["configId"]] = params["value"]
        send({"id": number, "result": {"configOptions": options()}})
    elif method == "session/cancel":
        cancelled.set()
    elif method == "session/prompt":
        started = time.monotonic()
        text = "".join(part.get("text", "") for part in params["prompt"])
        threading.Thread(target=answer, args=(number, text), daemon=True).start()
