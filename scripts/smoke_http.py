#!/usr/bin/env python3
"""Check HTTP startup, OAuth resource metadata, and unauthenticated denial."""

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
        print("usage: smoke_http.py PATH_TO_MYGARMIN", file=sys.stderr)
        return 2

    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    base = f"http://127.0.0.1:{port}"
    environment = os.environ | {
        "MYGARMIN_DEMO": "1",
        "MYGARMIN_PUBLIC_URL": "https://mygarmin.example.com",
        "MYGARMIN_ACCESS_TEAM_DOMAIN": "https://example.cloudflareaccess.com",
        "MYGARMIN_ACCESS_AUD": "synthetic-audience",
        "MYGARMIN_ACCESS_OWNER_SUBJECT": "synthetic-owner",
    }
    process = subprocess.Popen(
        [sys.argv[1], "serve", "--http", "--bind", f"127.0.0.1:{port}"],
        env=environment,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        for _ in range(50):
            if process.poll() is not None:
                print("HTTP MCP server exited during startup", file=sys.stderr)
                return 1
            try:
                urllib.request.urlopen(base + "/healthz", timeout=0.5).close()
                break
            except Exception:
                time.sleep(0.1)
        else:
            print("HTTP MCP server did not become ready", file=sys.stderr)
            return 1

        with urllib.request.urlopen(base + "/.well-known/oauth-protected-resource", timeout=2) as response:
            metadata = json.load(response)
        if metadata.get("resource") != "https://mygarmin.example.com":
            print("OAuth protected-resource metadata has an unexpected resource", file=sys.stderr)
            return 1
        if metadata.get("authorization_servers") != ["https://mygarmin.example.com"]:
            print("OAuth metadata does not identify the configured authorization server", file=sys.stderr)
            return 1

        request = urllib.request.Request(
            base + "/mcp",
            data=b'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}',
            headers={"Content-Type": "application/json", "Accept": "application/json, text/event-stream"},
            method="POST",
        )
        try:
            urllib.request.urlopen(request, timeout=2)
            print("unauthenticated MCP request unexpectedly succeeded", file=sys.stderr)
            return 1
        except urllib.error.HTTPError as error:
            challenge = error.headers.get("WWW-Authenticate", "")
            if error.code != 401 or "oauth-protected-resource" not in challenge:
                print("unauthenticated MCP request did not receive the OAuth challenge", file=sys.stderr)
                return 1

        request.add_header("Cf-Access-Jwt-Assertion", "malformed.synthetic.assertion")
        try:
            urllib.request.urlopen(request, timeout=2)
            print("malformed Cloudflare assertion unexpectedly succeeded", file=sys.stderr)
            return 1
        except urllib.error.HTTPError as error:
            if error.code != 401:
                print("malformed Cloudflare assertion was not rejected", file=sys.stderr)
                return 1
        print("HTTP OAuth metadata and unauthenticated denial passed")
        return 0
    finally:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)


if __name__ == "__main__":
    raise SystemExit(main())
