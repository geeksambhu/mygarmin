#!/usr/bin/env python3
"""Smoke-test the container's loopback publication and protected MCP route."""

import json
import os
import pathlib
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request


TOKEN = "synthetic-only-origin-token-for-docker-smoke"


def post(base: str, headers: dict[str, str], message: dict) -> tuple[object, list[dict]]:
    request = urllib.request.Request(
        base + "/mcp",
        data=json.dumps(message).encode(),
        headers=headers,
        method="POST",
    )
    response = urllib.request.urlopen(request, timeout=4)
    events = []
    for line in response.read().decode().splitlines():
        if line.startswith("data: ") and line[6:]:
            try:
                events.append(json.loads(line[6:]))
            except json.JSONDecodeError:
                continue
    return response.headers, events


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: smoke_docker.py IMAGE", file=sys.stderr)
        return 2

    with tempfile.TemporaryDirectory(prefix="mygarmin-docker-smoke-") as directory:
        token_file = pathlib.Path(directory) / "origin-token"
        descriptor = os.open(token_file, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(descriptor, "w") as output:
            output.write(TOKEN)

        sock = socket.socket()
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
        sock.close()
        base = f"http://127.0.0.1:{port}"

        command = [
            "docker",
            "run",
            "--rm",
            "--user",
            f"{os.getuid()}:{os.getgid()}",
            "--publish",
            f"127.0.0.1:{port}:18787",
            "--mount",
            f"type=bind,source={token_file},target=/run/secrets/origin-token,readonly",
            "--env",
            "MYGARMIN_DEMO=1",
            "--env",
            "MYGARMIN_HTTP_BEARER_TOKEN_FILE=/run/secrets/origin-token",
            "--env",
            "MYGARMIN_ALLOW_NON_LOOPBACK_BIND=1",
            "--env",
            f"MYGARMIN_ALLOWED_HOSTS=127.0.0.1:{port}",
            sys.argv[1],
            "serve",
            "--http",
            "--bind",
            "0.0.0.0:18787",
        ]
        process = subprocess.Popen(
            command,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            for _ in range(80):
                if process.poll() is not None:
                    print("Docker MCP container exited during startup", file=sys.stderr)
                    return 1
                try:
                    urllib.request.urlopen(base + "/healthz", timeout=0.5).close()
                    break
                except Exception:
                    time.sleep(0.25)
            else:
                print("Docker MCP container did not become ready", file=sys.stderr)
                return 1

            initialize = {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-11-25",
                    "capabilities": {},
                    "clientInfo": {"name": "mygarmin-docker-smoke", "version": "0.1"},
                },
            }
            denied_request = urllib.request.Request(
                base + "/mcp",
                data=json.dumps(initialize).encode(),
                headers={"Content-Type": "application/json", "Accept": "application/json, text/event-stream"},
                method="POST",
            )
            try:
                urllib.request.urlopen(denied_request, timeout=3)
                print("unauthenticated container MCP request unexpectedly succeeded", file=sys.stderr)
                return 1
            except urllib.error.HTTPError as error:
                if error.code != 401 or error.headers.get("WWW-Authenticate") != "Bearer":
                    print("container MCP request did not receive the expected bearer challenge", file=sys.stderr)
                    return 1

            headers = {
                "Content-Type": "application/json",
                "Accept": "application/json, text/event-stream",
                "Authorization": "Bearer " + TOKEN,
            }
            session_headers, initialized = post(base, headers, initialize)
            if not initialized or initialized[0].get("id") != 1:
                print("authenticated container MCP initialize failed", file=sys.stderr)
                return 1
            session_id = session_headers.get("Mcp-Session-Id")
            if not session_id:
                print("container MCP response omitted its session ID", file=sys.stderr)
                return 1

            headers.update({"Mcp-Session-Id": session_id, "MCP-Protocol-Version": "2025-11-25"})
            _, listed = post(base, headers, {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
            tools = listed[0].get("result", {}).get("tools", []) if listed else []
            if not any(tool.get("name") == "get_health_metrics" for tool in tools):
                print("container tools/list omitted get_health_metrics", file=sys.stderr)
                return 1

            _, called = post(
                base,
                headers,
                {
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "tools/call",
                    "params": {
                        "name": "get_health_metrics",
                        "arguments": {"metric": "user_summary", "date": "2026-12-15"},
                    },
                },
            )
            result = called[0].get("result", {}) if called else {}
            if result.get("structuredContent", {}).get("demo") is not True:
                print("container metric call did not return labelled synthetic data", file=sys.stderr)
                return 1

            print("Docker loopback mapping, origin bearer, MCP session, and synthetic query passed")
            return 0
        finally:
            if process.poll() is None:
                process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=3)


if __name__ == "__main__":
    raise SystemExit(main())
