"""Check tracked documentation, bilingual examples and locked sources."""
from pathlib import Path
import json
import re
import subprocess

root = Path(__file__).resolve().parents[1]
tracked = subprocess.check_output(["git", "ls-files", "-z", "*.md"], cwd=root)
documents = {root / name for name in tracked.decode("utf8").split("\0") if name}


def examples(doc):
    return re.findall(r"^```([^\n]*)\n(.*?)^```", doc.read_text("utf8"), re.S | re.M)


for doc in sorted(documents):
    name = doc.relative_to(root)
    if doc.name in ("README.md", "README.zh-CN.md"):
        en, zh = doc.with_name("README.md"), doc.with_name("README.zh-CN.md")
        if not {en, zh} <= documents:
            raise SystemExit(f"Missing bilingual README pair for {name}")
        if doc == en and examples(en) != examples(zh):
            raise SystemExit(f"Synchronize English and Chinese examples for {name}")
    for link in re.findall(r'(?:\]\(|(?:href|src|srcset)=")([^ )"#]+)', doc.read_text("utf8")):
        if "://" not in link and not (doc.parent / link).is_file():
            raise SystemExit(f"Missing link in {name} to {link}")

metadata = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=root
))
for dep in metadata["packages"]:
    if not dep.get("license") and not dep.get("license_file"):
        raise SystemExit(f"Missing license in {dep['name']}")
    if dep["source"] and not dep["source"].startswith("registry+https://github.com/rust-lang/crates.io-index"):
        raise SystemExit(f"Review source for {dep['name']}")
print(f"Checked bilingual examples, links and {len(metadata['packages'])} package records")
