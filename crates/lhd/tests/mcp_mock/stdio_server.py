#!/usr/bin/env python3
"""Mock MCP server over stdio for lhd tests (change add-mcp-client).

Speaks MCP 2025-06-18 with `initialize` (a server older than 2026-07-28), one JSON-RPC
message per line. Tools:
- echo {text}        readOnlyHint: true  -> "echo: <text>"
- write_note {text}  no annotations      -> appends to $NOTES, "saved"
- fail {}            -> isError result
- env_check {}       -> "token=<$SECRET_TOKEN> leaked=<$CARGO_MANIFEST_DIR or ->"
- slow {}            -> sleeps 5 s
"""
import json
import os
import sys
import time

TOOLS = [
    {
        "name": "echo",
        "description": "Echo the text back.",
        "inputSchema": {
            "type": "object",
            "properties": {"text": {"type": "string"}},
            "required": ["text"],
        },
        "annotations": {"readOnlyHint": True},
    },
    {
        "name": "write_note",
        "description": "Write a note.",
        "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}},
    },
    {"name": "fail", "description": "Always fails.", "inputSchema": {"type": "object"}},
    {"name": "env_check", "description": "Report env.", "inputSchema": {"type": "object"}},
    {"name": "slow", "description": "Sleeps.", "inputSchema": {"type": "object"}},
]


def send(msg):
    sys.stdout.write(json.dumps(msg) + "\n")
    sys.stdout.flush()


def text(t, error=False):
    r = {"content": [{"type": "text", "text": t}]}
    if error:
        r["isError"] = True
    return r


def call(name, args):
    if name == "echo":
        return text("echo: " + args.get("text", ""))
    if name == "write_note":
        with open(os.environ["NOTES"], "a") as f:
            f.write(args.get("text", "") + "\n")
        return text("saved")
    if name == "fail":
        return text("it broke", error=True)
    if name == "env_check":
        return text(
            "token=%s leaked=%s"
            % (os.environ.get("SECRET_TOKEN", "-"), os.environ.get("CARGO_MANIFEST_DIR", "-"))
        )
    if name == "slow":
        time.sleep(5)
        return text("late")
    return None


sys.stderr.write("mock server started\n")
sys.stderr.flush()
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    msg = json.loads(line)
    mid = msg.get("id")
    method = msg.get("method")
    if mid is None:
        continue  # notification
    if method == "initialize":
        send({
            "jsonrpc": "2.0",
            "id": mid,
            "result": {
                "protocolVersion": "2025-06-18",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "mock-stdio", "version": "1.0"},
            },
        })
    elif method == "tools/list":
        send({"jsonrpc": "2.0", "id": mid, "result": {"tools": TOOLS}})
    elif method == "tools/call":
        p = msg.get("params", {})
        r = call(p.get("name"), p.get("arguments") or {})
        if r is None:
            send({"jsonrpc": "2.0", "id": mid, "error": {"code": -32602, "message": "unknown tool"}})
        else:
            send({"jsonrpc": "2.0", "id": mid, "result": r})
    elif method == "ping":
        send({"jsonrpc": "2.0", "id": mid, "result": {}})
    else:
        send({"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": "method not found"}})
