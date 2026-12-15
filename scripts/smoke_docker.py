#!/usr/bin/env python3
"""Check container health, OAuth resource metadata, and auth denial."""

import json
import os
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.request


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: smoke_docker.py IMAGE", file=sys.stderr)
        return 2
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    base = f"http://127.0.0.1:{port}"
    command = [
        "docker", "run", "--rm", "--user", f"{os.getuid()}:{os.getgid()}",
        "--publish", f"127.0.0.1:{port}:18787",
        "--env", "MYGARMIN_DEMO=1",
        "--env", "MYGARMIN_PUBLIC_URL=https://mygarmin.example.com",
        "--env", "MYGARMIN_ACCESS_TEAM_DOMAIN=https://example.cloudflareaccess.com",
        "--env", "MYGARMIN_ACCESS_AUD=synthetic-audience",
        "--env", "MYGARMIN_ACCESS_OWNER_SUBJECT=synthetic-owner",
        "--env", "MYGARMIN_ALLOW_NON_LOOPBACK_BIND=1",
        sys.argv[1], "serve", "--http", "--bind", "0.0.0.0:18787",
    ]
    process = subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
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

        with urllib.request.urlopen(base + "/.well-known/oauth-protected-resource", timeout=2) as response:
            metadata = json.load(response)
        if metadata.get("resource") != "https://mygarmin.example.com":
            print("container OAuth metadata has an unexpected resource", file=sys.stderr)
            return 1

        request = urllib.request.Request(
            base + "/mcp", data=b'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}',
            headers={"Content-Type": "application/json", "Accept": "application/json, text/event-stream"},
            method="POST",
        )
        try:
            urllib.request.urlopen(request, timeout=3)
            print("unauthenticated container MCP request unexpectedly succeeded", file=sys.stderr)
            return 1
        except urllib.error.HTTPError as error:
            if error.code != 401 or "oauth-protected-resource" not in error.headers.get("WWW-Authenticate", ""):
                print("container MCP request did not receive the OAuth challenge", file=sys.stderr)
                return 1
        print("Docker health, OAuth metadata, and unauthenticated denial passed")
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
