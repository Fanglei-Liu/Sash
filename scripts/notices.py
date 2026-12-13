"""Check locked registry dependencies and optionally stage their notices (Python 3.9+)."""

import argparse
import hashlib
import json
import re
import subprocess
import sys
import tarfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
NOTICE = re.compile(
    r"(?:licen[cs]e|unlicen[cs]e|copying|notice|copyright|authors|patents)(?:[-_.][\w.-]+)?",
    re.IGNORECASE,
)

# Review new expressions when updating Cargo.lock. Copy all available notices
# and check for the listed full texts. r-efi bundles its MIT terms in AUTHORS.
REQUIRED = {
    "MIT": ("MIT",),
    "MIT OR Apache-2.0": ("MIT", "Apache-2.0"),
    "MIT/Apache-2.0": ("MIT", "Apache-2.0"),
    "Apache-2.0 OR MIT": ("MIT", "Apache-2.0"),
    "Unlicense OR MIT": ("Unlicense", "MIT"),
    "(MIT OR Apache-2.0) AND Unicode-3.0": ("MIT", "Apache-2.0", "Unicode-3.0"),
    "(Apache-2.0 OR MIT) AND BSD-3-Clause": ("Apache-2.0", "MIT", "BSD-3-Clause"),
    "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT": ("Apache-2.0", "LLVM-exception", "MIT"),
    "MIT OR Apache-2.0 OR LGPL-2.1-or-later": ("MIT",),
}
MARKERS = {
    "MIT": b"permission is hereby granted, free of charge",
    "Apache-2.0": b"apache license version 2.0",
    "Unlicense": b"free and unencumbered software released into the public domain",
    "Unicode-3.0": b"unicode license v3",
    "BSD-3-Clause": b"neither the name",
    "LLVM-exception": b"llvm exceptions to the apache 2.0 license",
}


def locked_checksums():
    # cargo metadata omits the archive digest. Read only Cargo's generated
    # registry fields, which are plain quoted strings even on pre-tomllib Python.
    lock = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    result = {}
    for block in lock.split("[[package]]")[1:]:
        fields = dict(re.findall(r'^(name|version|source|checksum) = "([^"\\]+)"$', block, re.M))
        if "checksum" in fields:
            result[fields["name"], fields["version"], fields["source"]] = fields["checksum"]
    return result


def license_texts(package, checksum):
    crate = f"{package['name']}-{package['version']}"
    expression = package["license"]
    if expression not in REQUIRED:
        raise ValueError(f"{crate}: review license expression {expression!r}")

    # Use Cargo's original .crate, even if someone edited the unpacked source
    # tree. Copy bytes verbatim without extracting arbitrary archive paths.
    registry = Path(package["manifest_path"]).parent.parent
    archive = registry.parent.parent / "cache" / registry.name / f"{crate}.crate"
    texts = {}
    with archive.open("rb") as stream:
        digest = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
        if digest.hexdigest() != checksum:
            raise ValueError(f"{crate}: archive checksum differs from Cargo.lock")
        stream.seek(0)
        with tarfile.open(fileobj=stream, mode="r:gz") as files:
            for member in files:
                folder, _, name = member.name.partition("/")
                if folder == crate and member.isfile() and NOTICE.fullmatch(name):
                    texts[f"licenses/{crate}/{name}"] = files.extractfile(member).read()

    # These markers catch missing texts (including unicode-ident and
    # encoding_rs supplementary terms). They do not constitute legal review.
    combined = b" ".join(b"\n".join(texts.values()).lower().split())
    for identifier in REQUIRED[expression]:
        if MARKERS[identifier] not in combined:
            raise ValueError(f"{crate}: missing or unrecognized {identifier} text")
    return texts


def collect():
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=ROOT
    ))
    checksums = locked_checksums()
    dependencies = []
    files = {}
    root_id = metadata["resolve"]["root"]
    packages = sorted(metadata["packages"], key=lambda p: (p["name"], p["version"]))
    root = next(package for package in packages if package["id"] == root_id)
    for package in packages:
        if package["id"] == root_id:
            continue
        key = (package["name"], package["version"], package["source"])
        checksum = checksums.get(key)
        if not checksum:
            raise ValueError(f"{key}: missing registry checksum in Cargo.lock")
        texts = license_texts(package, checksum)
        if files.keys() & texts.keys():
            raise ValueError(f"{key}: duplicate license output path")
        files.update(texts)
        dependencies.append({
            **{k: package[k] for k in ("name", "version", "source", "repository", "license")},
            "checksum": checksum,
            "license_files": sorted(texts),
        })
    return {
        "package": root["name"],
        "version": root["version"],
        "checksum_algorithm": "SHA-256",
        "dependencies": dependencies,
    }, files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="write DEPENDENCIES.json and licenses/ to a new or empty directory")
    output = parser.parse_args().output
    inventory, files = collect()
    if output is not None:
        output.mkdir(parents=True, exist_ok=True)
        if any(output.iterdir()):
            raise ValueError(f"output directory must be empty: {output}")
        files["DEPENDENCIES.json"] = (json.dumps(inventory, indent=2) + "\n").encode("utf-8")
        for name, content in files.items():
            path = output / name
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as target:
                target.write(content)
    print(f"Verified {len(inventory['dependencies'])} locked dependencies and their license texts.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, tarfile.TarError, subprocess.CalledProcessError) as error:
        sys.exit(f"notices: {error}")
