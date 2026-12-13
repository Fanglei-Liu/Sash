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

# Each tuple is a group of alternatives. All groups must be satisfied. Keep
# the reviewed SPDX expressions explicit rather than accepting arbitrary ORs.
# The old Cargo slash syntax also offers a choice. ident_case ships MIT only.
DUAL = ("MIT", "Apache-2.0")
REQUIRED = {
    "MIT": (("MIT",),),
    "Apache-2.0": (("Apache-2.0",),),
    "MIT OR Apache-2.0": (DUAL,),
    "MIT/Apache-2.0": (DUAL,),
    "Apache-2.0 OR MIT": (DUAL,),
    "Unlicense OR MIT": (("MIT", "Unlicense"),),
    "(MIT OR Apache-2.0) AND Unicode-3.0": (DUAL, ("Unicode-3.0",)),
    "(Apache-2.0 OR MIT) AND BSD-3-Clause": (DUAL, ("BSD-3-Clause",)),
    "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT": (DUAL,),
    "MIT OR Apache-2.0 OR LGPL-2.1-or-later": (DUAL,),
    "Zlib OR Apache-2.0 OR MIT": (("MIT", "Apache-2.0", "Zlib"),),
}
# Require markers from the beginning and end of a single text. For example,
# the Unicode license also contains the first sentence of the MIT grant.
MARKERS = {
    "MIT": (b"permission is hereby granted, free of charge", b"other dealings in the software"),
    "Apache-2.0": (b"apache license version 2.0", b"end of terms and conditions"),
    "Unlicense": (b"free and unencumbered software released into the public domain",
                  b"other dealings in the software"),
    "Unicode-3.0": (b"unicode license v3", b"authorization of the copyright holder"),
    "BSD-3-Clause": (b"redistribution and use in source and binary forms", b"neither the name",
                     b"even if advised of the possibility of such damage"),
    "Zlib": (b"the origin of this software must not be misrepresented",
             b"this notice may not be removed or altered from any source distribution"),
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
    root_texts = []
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
                parts = name.split("/")
                if folder != crate or not member.isfile() or not NOTICE.fullmatch(parts[-1]):
                    continue
                # Preserve nested notices (regex-syntax, tracing-core) but
                # never interpret archive names as arbitrary Windows paths.
                if any(not re.fullmatch(r"[\w-]+(?:\.[\w-]+)*", part)
                       or re.match(r"(?i)^(con|aux|prn|nul|com\d|lpt\d)(\.|$)", part)
                       for part in parts):
                    raise ValueError(f"{crate}: unsafe license path {name!r}")
                path = f"licenses/{crate}/{name}"
                if path in texts:
                    raise ValueError(f"{crate}: duplicate license path {name!r}")
                texts[path] = files.extractfile(member).read()
                if len(parts) == 1:
                    root_texts.append(b" ".join(texts[path].lower().split()))

    # A notice for bundled code cannot substitute for the crate's own terms.
    # Keep all notices verbatim, including rmcp's Apache/MIT transition notice.
    # These format checks are a packaging guard, not legal review.
    for alternatives in REQUIRED[expression]:
        if not any(all(marker in text for marker in MARKERS[identifier])
                   for identifier in alternatives for text in root_texts):
            expected = " OR ".join(alternatives)
            raise ValueError(f"{crate}: missing or unrecognized {expected} text")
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
