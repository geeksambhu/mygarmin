#!/usr/bin/env python3
"""Reject known malicious crate releases and unreviewed Cargo sources."""

from __future__ import annotations

import sys
import tomllib
from pathlib import Path


REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
DENIED_PACKAGES = {"proc-macro1", "proc-macro-en"}
DENIED_RELEASES = {
    ("arrayref", "0.3.10"),
    ("internment", "0.8.7"),
    ("append-only-vec", "0.1.9"),
}


def inspect(lockfile: Path) -> list[str]:
    data = tomllib.loads(lockfile.read_text(encoding="utf-8"))
    errors: list[str] = []
    for package in data.get("package", []):
        name, version = package["name"], package["version"]
        source = package.get("source")
        if name in DENIED_PACKAGES or (name, version) in DENIED_RELEASES:
            errors.append(f"denied package: {name} {version}")
        if source is not None:
            if source != REGISTRY:
                errors.append(f"unreviewed dependency source: {name} {version}")
            if "checksum" not in package:
                errors.append(f"registry package lacks checksum: {name} {version}")
    return errors


def main() -> int:
    lockfile = Path(sys.argv[1]) if len(sys.argv) == 2 else Path("Cargo.lock")
    try:
        errors = inspect(lockfile)
    except (OSError, KeyError, tomllib.TOMLDecodeError) as error:
        print(f"Cargo supply-chain check could not inspect lockfile: {error}", file=sys.stderr)
        return 2
    if errors:
        print("Cargo supply-chain check failed:", file=sys.stderr)
        for error in errors:
            print(f"- {error}", file=sys.stderr)
        return 1
    print("Cargo lockfile sources and known malicious-release checks passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
