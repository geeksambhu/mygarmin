#!/usr/bin/env python3
"""Emit an SPDX 2.3 SBOM directly from Cargo.lock using only Python stdlib."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import tomllib
from datetime import datetime, timezone
from pathlib import Path


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument("--lockfile", type=Path, default=Path("Cargo.lock"))
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--release-tag", required=True)
    parser.add_argument("--repository", default="https://github.com/geeksambhu/mygarmin")
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    lock_bytes = args.lockfile.read_bytes()
    lock = tomllib.loads(lock_bytes.decode("utf-8"))
    cargo_packages = lock.get("package", [])
    by_name: dict[str, list[dict[str, object]]] = {}
    for package in cargo_packages:
        by_name.setdefault(str(package["name"]), []).append(package)

    identifiers = {
        (str(package["name"]), str(package["version"]), str(package.get("source", ""))): f"SPDXRef-Package-{index}"
        for index, package in enumerate(cargo_packages, start=1)
    }
    spdx_packages: list[dict[str, object]] = []
    relationships: list[dict[str, str]] = []
    roots: list[dict[str, object]] = []

    for package in cargo_packages:
        name, version = str(package["name"]), str(package["version"])
        source = str(package.get("source", ""))
        spdx_id = identifiers[(name, version, source)]
        if not source:
            roots.append(package)
        item: dict[str, object] = {
            "SPDXID": spdx_id,
            "name": name,
            "versionInfo": version,
            "downloadLocation": f"https://crates.io/crates/{name}/{version}" if source.startswith("registry+") else "NOASSERTION",
            "filesAnalyzed": False,
            "licenseConcluded": "NOASSERTION",
            "licenseDeclared": "NOASSERTION",
            "copyrightText": "NOASSERTION",
            "externalRefs": [{
                "referenceCategory": "PACKAGE-MANAGER",
                "referenceType": "purl",
                "referenceLocator": f"pkg:cargo/{name}@{version}",
            }],
        }
        checksum = package.get("checksum")
        if checksum:
            item["checksums"] = [{"algorithm": "SHA256", "checksumValue": str(checksum)}]
        spdx_packages.append(item)
        for dependency in package.get("dependencies", []):
            fields = str(dependency).split()
            dependency_name = fields[0]
            candidates = by_name.get(dependency_name, [])
            dependency_version = fields[1] if len(fields) > 1 and re.fullmatch(r"\d+\.\d+\.\d+[^ ]*", fields[1]) else None
            if dependency_version:
                candidates = [candidate for candidate in candidates if str(candidate["version"]) == dependency_version]
            if len(candidates) == 1:
                target = candidates[0]
                target_id = identifiers[(str(target["name"]), str(target["version"]), str(target.get("source", "")))]
                relationships.append({"spdxElementId": spdx_id, "relationshipType": "DEPENDS_ON", "relatedSpdxElement": target_id})

    if not roots:
        raise SystemExit("Cargo.lock contains no local workspace package.")
    root_ids = [identifiers[(str(p["name"]), str(p["version"]), str(p.get("source", "")))] for p in roots]
    for root_id in root_ids:
        relationships.append({"spdxElementId": "SPDXRef-DOCUMENT", "relationshipType": "DESCRIBES", "relatedSpdxElement": root_id})

    lock_hash = hashlib.sha256(lock_bytes).hexdigest()
    created = datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")
    document = {
        "spdxVersion": "SPDX-2.3",
        "dataLicense": "CC0-1.0",
        "SPDXID": "SPDXRef-DOCUMENT",
        "name": f"mygarmin-{args.release_tag}",
        "documentNamespace": f"{args.repository}/spdx/{args.release_tag}/{lock_hash}",
        "creationInfo": {
            "created": created,
            "creators": ["Tool: scripts/generate_sbom.py"],
            "licenseListVersion": "3.26",
        },
        "packages": spdx_packages,
        "relationships": relationships,
        "externalDocumentRefs": [],
        "annotations": [{
            "annotationDate": created,
            "annotationType": "OTHER",
            "annotator": "Tool: scripts/generate_sbom.py",
            "comment": "Generated from the committed Cargo.lock. Registry checksums are copied from Cargo.lock; package license declarations require independent review.",
        }],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(f"SPDX SBOM created: {args.output} ({len(spdx_packages)} packages)")


if __name__ == "__main__":
    main()
