"""Check tracked documentation, bilingual examples and locked sources."""
from pathlib import Path
import json
import re
import subprocess

root = Path(__file__).resolve().parents[1]
en, zh = [root / name for name in ("README.md", "README.zh-CN.md")]
examples = lambda p: re.findall(r"```(?:powershell|sh)\n(.*?)```", p.read_text("utf8"), re.S)
if examples(en) != examples(zh):
    raise SystemExit("Synchronize the English and Chinese command examples")
tracked = subprocess.check_output(["git", "ls-files", "-z", "*.md"], cwd=root)
for name in tracked.decode("utf8").split("\0"):
    if not name:
        continue
    doc = root / name
    for link in re.findall(r"\]\(([^ )#]+)", doc.read_text("utf8")):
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
