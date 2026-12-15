#!/usr/bin/env python3
"""Exercise MCP stdio initialize, discovery, and a synthetic metric call."""

import json
import os
import subprocess
import sys


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: smoke_mcp.py PATH_TO_MYGARMIN", file=sys.stderr)
        return 2

    requests = [
        {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "mygarmin-ci-smoke", "version": "0.1"},
            },
        },
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
        {
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "get_health_metrics",
                "arguments": {"metric": "user_summary", "date": "2026-12-15"},
            },
        },
    ]
    environment = os.environ | {"MYGARMIN_DEMO": "1"}
    process = subprocess.run(
        [sys.argv[1], "serve", "--stdio"],
        input="\n".join(json.dumps(request) for request in requests) + "\n",
        text=True,
        capture_output=True,
        env=environment,
        timeout=15,
        check=False,
    )
    if process.returncode:
        print("MCP process failed:", process.stderr[:500], file=sys.stderr)
        return 1

    try:
        responses = [json.loads(line) for line in process.stdout.splitlines() if line.strip()]
    except json.JSONDecodeError as error:
        print(f"MCP stdout was not JSON-RPC: {error}", file=sys.stderr)
        return 1
    by_id = {response.get("id"): response for response in responses if "id" in response}
    if 1 not in by_id or "result" not in by_id[1]:
        print("MCP initialize response is missing", file=sys.stderr)
        return 1
    tools_result = by_id.get(2, {}).get("result", {})
    tools = tools_result.get("tools", [])
    if not any(tool.get("name") == "get_health_metrics" for tool in tools):
        print("get_health_metrics is missing from tools/list", file=sys.stderr)
        return 1
    call_result = by_id.get(3, {}).get("result", {})
    structured = call_result.get("structuredContent", {})
    content = call_result.get("content", [])
    is_demo = structured.get("demo") is True or any(
        "synthetic" in item.get("text", "").lower() for item in content
    )
    if not is_demo:
        print("metric tool did not return clearly labelled synthetic data", file=sys.stderr)
        return 1

    print("MCP stdio initialize, tool discovery, and synthetic metric call passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
