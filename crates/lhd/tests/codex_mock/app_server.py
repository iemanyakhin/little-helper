#!/usr/bin/env python3
"""Fake `codex app-server` for lhd tests (change add-codex-executor).

Speaks the subset of the Codex app-server protocol (v2, JSON-RPC lines without "jsonrpc",
checked against codex-cli 0.169.1 `generate-ts`) that Little Helper uses. Every message it
receives is appended to $FAKE_CODEX_LOG as one JSON line. The turn's behaviour follows words in
the task text:

- "команд"  -> asks item/commandExecution/requestApproval for `cargo test`
- "файл"    -> asks item/fileChange/requestApproval, writes hello.txt on accept, sends a diff
- "refresh" -> asks account/chatgptAuthTokens/refresh
- "долго"   -> waits up to 10 s for turn/interrupt (then status interrupted)
- "сломай"  -> the turn fails

Models (change fix-codex-defaults): `model/list` offers gpt-fake-codex (default), gpt-fake-mini
and the hidden gpt-fake-hidden (none with FAKE_CODEX_NO_MODEL_LIST=1); `config/read` reports
FAKE_CODEX_CONFIG_MODEL, which a thread without a model uses. A turn of a model listed in
FAKE_CODEX_UNSUPPORTED (comma-separated) fails like Codex does with a ChatGPT account.
"""
import json
import os
import sys
import time

LOG = os.environ.get("FAKE_CODEX_LOG")
THREAD = "thr-1"
TURN = "turn-1"
next_id = [100]
CONFIG_MODEL = os.environ.get("FAKE_CODEX_CONFIG_MODEL") or None
UNSUPPORTED = [m for m in os.environ.get("FAKE_CODEX_UNSUPPORTED", "").split(",") if m]
MODELS = [("gpt-fake-codex", False, True), ("gpt-fake-mini", False, False), ("gpt-fake-hidden", True, False)]
thread_model = [None]


def log(msg):
    if LOG:
        with open(LOG, "a") as f:
            f.write(json.dumps(msg, ensure_ascii=False) + "\n")


def send(msg):
    sys.stdout.write(json.dumps(msg, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def notify(method, params):
    send({"method": method, "params": params})


def read():
    line = sys.stdin.readline()
    if not line:
        sys.exit(0)
    msg = json.loads(line)
    log(msg)
    return msg


def request(method, params):
    """Send a server request and wait for its response (other messages are logged)."""
    next_id[0] += 1
    rid = next_id[0]
    send({"id": rid, "method": method, "params": params})
    while True:
        msg = read()
        if msg.get("id") == rid and "method" not in msg:
            return msg


def delta(text):
    notify("item/agentMessage/delta", {"threadId": THREAD, "turnId": TURN, "itemId": "msg-1", "delta": text})


def finish(status, error=None):
    notify("thread/tokenUsage/updated", {
        "threadId": THREAD, "turnId": TURN,
        "tokenUsage": {
            "total": {"totalTokens": 150, "inputTokens": 120, "cachedInputTokens": 0, "cacheWriteInputTokens": 0, "outputTokens": 30, "reasoningOutputTokens": 0},
            "last": {"totalTokens": 150, "inputTokens": 120, "cachedInputTokens": 0, "cacheWriteInputTokens": 0, "outputTokens": 30, "reasoningOutputTokens": 0},
            "modelContextWindow": None,
        },
    })
    notify("turn/completed", {"threadId": THREAD, "turn": {
        "id": TURN, "rootTurnId": None, "items": [], "itemsView": "notLoaded", "status": status,
        "error": error, "startedAt": None, "completedAt": None, "durationMs": None}})


def run_turn(params):
    text = " ".join(i.get("text", "") for i in params.get("input", []))
    cwd = params.get("cwd") or os.getcwd()
    notify("turn/started", {"threadId": THREAD, "turn": {"id": TURN, "status": "inProgress"}})
    if thread_model[0] in UNSUPPORTED:
        notify("error", {"threadId": THREAD, "turnId": TURN, "willRetry": False, "error": {
            "message": "The '%s' model is not supported when using Codex with a ChatGPT account." % thread_model[0]}})
        finish("failed", {"message": "The '%s' model is not supported when using Codex with a ChatGPT account." % thread_model[0],
                          "codexErrorInfo": None, "additionalDetails": None, "misalignment": None})
        return
    delta("Смотрю проект. ")
    if "refresh" in text:
        r = request("account/chatgptAuthTokens/refresh", {"reason": "unauthorized", "previousAccountId": "acc-1"})
        delta("refresh: %s " % ("ok" if "result" in r else "failed"))
    if "команд" in text:
        r = request("item/commandExecution/requestApproval", {
            "kind": "command", "threadId": THREAD, "turnId": TURN, "itemId": "cmd-1",
            "startedAtMs": int(time.time() * 1000), "environmentId": None,
            "reason": "запустить тесты", "command": "cargo test", "cwd": cwd})
        decision = r.get("result", {}).get("decision")
        if decision in ("accept", "acceptForSession"):
            notify("item/completed", {"threadId": THREAD, "turnId": TURN, "completedAtMs": 0, "item": {
                "type": "commandExecution", "id": "cmd-1", "command": "cargo test", "cwd": cwd,
                "status": "completed", "aggregatedOutput": "test result: ok", "exitCode": 0}})
        else:
            delta("Команда отклонена (%s). " % decision)
    if "файл" in text:
        r = request("item/fileChange/requestApproval", {
            "threadId": THREAD, "turnId": TURN, "itemId": "fc-1",
            "startedAtMs": int(time.time() * 1000), "reason": "создать hello.txt"})
        if r.get("result", {}).get("decision") in ("accept", "acceptForSession"):
            with open(os.path.join(cwd, "hello.txt"), "w") as f:
                f.write("hello\n")
            notify("item/completed", {"threadId": THREAD, "turnId": TURN, "completedAtMs": 0, "item": {
                "type": "fileChange", "id": "fc-1", "status": "completed",
                "changes": [{"path": "hello.txt", "kind": {"type": "add"}, "diff": "+hello"}]}})
            notify("turn/diff/updated", {"threadId": THREAD, "turnId": TURN,
                                         "diff": "--- /dev/null\n+++ b/hello.txt\n@@\n+hello\n"})
    if "долго" in text:
        deadline = time.time() + 10
        while time.time() < deadline:
            msg = read()
            if msg.get("method") == "turn/interrupt":
                send({"id": msg["id"], "result": {}})
                finish("interrupted")
                return
        finish("completed")
        return
    if "по частям" in text:
        # a long message streamed slower than the client polls (#25)
        for part in ["Добавил в README ", "раздел «Назначение». ", "В нём описал проект ", "до самого конца."]:
            delta(part)
            time.sleep(0.5)
        notify("item/completed", {"threadId": THREAD, "turnId": TURN, "completedAtMs": 0, "item": {
            "type": "agentMessage", "id": "msg-1", "text": "Готово.", "phase": None}})
        finish("completed")
        return
    if "сломай" in text:
        finish("failed", {"message": "модель недоступна", "codexErrorInfo": None,
                          "additionalDetails": None, "misalignment": None})
        return
    notify("item/completed", {"threadId": THREAD, "turnId": TURN, "completedAtMs": 0, "item": {
        "type": "agentMessage", "id": "msg-1", "text": "Готово.", "phase": None}})
    delta("Готово.")
    finish("completed")


while True:
    msg = read()
    method = msg.get("method")
    mid = msg.get("id")
    p = msg.get("params") or {}
    if method == "initialize":
        send({"id": mid, "result": {"userAgent": "fake-codex/0.1"}})
    elif method == "initialized":
        pass
    elif method == "account/login/start":
        if p.get("type") != "chatgptAuthTokens" or p.get("accessToken") == "bad":
            send({"id": mid, "error": {"code": -32600, "message": "login rejected"}})
        else:
            send({"id": mid, "result": {"type": "chatgptAuthTokens"}})
    elif method == "model/list" and os.environ.get("FAKE_CODEX_NO_MODEL_LIST") != "1":
        data = [{"id": m, "model": m, "displayName": m, "hidden": h, "isDefault": d}
                for (m, h, d) in MODELS if h is False or p.get("includeHidden")]
        send({"id": mid, "result": {"data": data, "nextCursor": None}})
    elif method == "config/read":
        send({"id": mid, "result": {"config": {"model": CONFIG_MODEL}, "origins": {}, "layers": None}})
    elif method == "thread/start":
        thread_model[0] = p.get("model") or CONFIG_MODEL or "gpt-fake-codex"
        send({"id": mid, "result": {"thread": {"id": THREAD}, "model": thread_model[0],
                                     "modelProvider": "openai", "cwd": p.get("cwd"),
                                     "approvalPolicy": p.get("approvalPolicy"), "sandbox": {"type": "workspaceWrite"}}})
    elif method == "turn/start":
        send({"id": mid, "result": {"turn": {"id": TURN, "status": "inProgress", "items": []}}})
        run_turn(p)
    elif mid is not None:
        send({"id": mid, "error": {"code": -32601, "message": "method not found"}})
