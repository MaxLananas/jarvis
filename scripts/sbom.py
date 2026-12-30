#!/usr/bin/env python3
"""Emit a CycloneDX 1.5 SBOM from `cargo metadata --format-version 1`.

No external dependency: reproduces the same package list in CI and offline.
"""
import json
import subprocess
import sys


def main():
    output = sys.argv[1] if len(sys.argv) > 1 else "sbom.cdx.json"
    metadata = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--no-deps"], text=True))
    root = metadata.get("workspace_root", ".")
    lock = open(f"{root}/Cargo.lock", encoding="utf-8").read()
    packages = []
    for block in lock.split("[[package]]")[1:]:
        name = version = source = None
        for line in block.splitlines():
            if line.startswith("name = "):
                name = line.split('"')[1]
            elif line.startswith("version = "):
                version = line.split('"')[1]
            elif line.startswith("source = "):
                source = line.split('"')[1]
        if name:
            purl = f"pkg:cargo/{name}@{version}"
            if source:
                purl += f"?registry={source.split('+', 1)[-1].split('#', 1)[0]}"
            packages.append({"bom-ref": purl, "type": "library", "name": name, "version": version, "purl": purl,
                             "externalReferences": [{"type": "vcs", "url": source}] if source and source.startswith("git+") else []})
    sbom = {
        "bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
        "metadata": {"component": {"bom-ref": "pkg:github/MaxLananas/jarvis", "type": "application", "name": "jarvis"},
                     "tools": [{"name": "scripts/sbom.py"}]},
        "components": packages,
    }
    with open(output, "w", encoding="utf-8") as f:
        json.dump(sbom, f, indent=2, ensure_ascii=False)
        f.write("\n")
    print(f"SBOM OK: {len(packages)} components -> {output}")


if __name__ == "__main__":
    main()
