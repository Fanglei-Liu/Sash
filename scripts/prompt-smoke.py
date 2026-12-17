"""Check generated instructions in Codex's local debug rendering. No model turn."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def check_prompt(codex, env, root, guide, prompt, prior=None, unique=()):
    output = subprocess.check_output(
        [codex, "debug", "prompt-input", prompt], cwd=root, env=env, timeout=30,
        stderr=subprocess.DEVNULL,
    )
    # Inspect only the synthetic marker and generated text. Never print the prompt.
    texts = [
        part["text"].replace("\r\n", "\n")
        for item in json.loads(output)
        if item.get("role") == "user" and item.get("type") == "message"
        for part in item.get("content", []) if isinstance(part.get("text"), str)
    ]
    where = [i for i, text in enumerate(texts) if guide in text]
    if (len(where) != 1 or texts[where[0]].count(guide) != 1
            or prompt not in texts[where[0] + 1:]):
        raise ValueError("expected the entire guide once before the user request")
    if prior and (prior not in texts[where[0]] or texts[where[0]].index(prior) > texts[where[0]].index(guide)):
        raise ValueError("expected existing project guidance before the appended edit snippet")
    for part in unique:
        if part not in guide or sum(text.count(part) for text in texts) != 1:
            raise ValueError("expected each local path and the original snippet once")


def main(exe, writer=None):
    codex = shutil.which("codex")
    if not codex:
        raise SystemExit("This optional check requires Codex CLI with debug prompt-input")
    with tempfile.TemporaryDirectory(prefix="sash-guide-") as folder:
        base = Path(folder).resolve()
        home, root = base / "home", base / "project"
        home.mkdir()
        root.mkdir()
        env = {k: v for k, v in os.environ.items()
               if k.upper() in {"PATH", "PATHEXT", "SYSTEMROOT", "TEMP", "TMP", "WINDIR", "COMSPEC"}}
        env.update(CODEX_HOME=str(home), HOME=str(home), USERPROFILE=str(home),
                   LOCALAPPDATA=str(home), APPDATA=str(home), XDG_CONFIG_HOME=str(home))
        instructions = root / "AGENTS.md"
        if writer is not None:
            tools = base / "示例 tools"
            tools.mkdir()
            cli = shutil.copyfile(exe, tools / "sash.exe")
            sibling = shutil.copyfile(writer, tools / "sash-edit.exe")
        for mode in ("cli", "mcp"):
            for lang in ("en", "zh"):
                raw = subprocess.check_output(
                    [exe, "guide", "--agent", mode, "--lang", lang],
                    cwd=root, env=env, timeout=10,
                )
                guide = raw.decode().replace("\r\n", "\n").strip()
                instructions.write_bytes(raw)
                check_prompt(codex, env, root, guide, "Review the sample rename.")
                print(f"PASS Codex input, {mode}/{lang}, {len(raw)} UTF-8 bytes before user request")
        snippets = {
            "edits": ("--exact-replacement --same-index",),
            "writer": ("sash-edit.exe ID --replace", "edit_receipt", "baseline_id", "index_entries"),
            "rename": ("--preview-all", "--preview-keep-prefix '# keep '", "baseline.keep_on_verify",
                       "sash-edit.exe ID --replace", "index_entries"),
        }
        prior = "Preserve this sample project rule."
        docs = Path(__file__).resolve().parents[1] / "docs"
        english, chinese = (docs / "agents.md").read_text(encoding="utf-8").split("\n## 中文\n")
        for lang, section in (("en", english), ("zh-CN", chinese)):
            note, = [line[2:] for line in section.splitlines()
                     if line.startswith("> ") and "Sash" in line]
            instructions.write_bytes(f"{prior}\n\n{note}\n".encode())
            check_prompt(codex, env, root, note, "Review a possible rename.", prior)
            print(f"PASS Codex input, tool description/{lang} after existing rule")
        for mode, markers in snippets.items():
            for lang in ("en", "zh-CN"):
                snippet = docs / f"{mode}.{lang}.md"
                flags = ["--lang", "zh"] if lang == "zh-CN" else []
                raw = subprocess.check_output(
                    [exe, "guide", "--agent", mode, *flags],
                    cwd=root, env=env, timeout=10,
                )
                if raw != snippet.read_bytes():
                    raise ValueError(f"embedded {mode} guide differs from the reviewed snippet")
                guide = raw.decode().replace("\r\n", "\n").strip()
                if len(raw) > 1400 or not all(marker in guide for marker in markers):
                    raise ValueError(f"unexpected {mode} guide")
                instructions.write_bytes(prior.encode() + b"\n\n" + raw)
                check_prompt(codex, env, root, guide, "Check a literal edit and staged entries.", prior)
                print(f"PASS Codex input, {mode}/{lang}, {len(raw)} UTF-8 bytes before user request")
                if writer is None or mode == "edits":
                    continue
                result = subprocess.check_output(
                    [cli, "guide", "--agent", mode, *flags, "--local-paths", "--ascii-json"],
                    cwd=root, env=env, timeout=10, stderr=subprocess.DEVNULL,
                )
                doc = json.loads(result.decode("ascii"))
                local = doc["guide"]
                if doc["cli_exit"] != 0 or not local.endswith(raw.decode()):
                    raise ValueError("expected the portable snippet after the local paths")
                instructions.write_bytes(f"{prior}\n\n{local}".encode())
                check_prompt(codex, env, root, local.replace("\r\n", "\n").strip(),
                             "Check a literal edit and staged entries.", prior,
                             unique=(str(cli), str(sibling), guide))
                print(f"PASS Codex input, local paths and {mode}/{lang} after existing rule")


if __name__ == "__main__":
    if len(sys.argv) == 2:
        main(Path(sys.argv[1]).resolve(strict=True))
    elif len(sys.argv) == 3 and os.name == "nt":
        try:
            main(Path(sys.argv[1]).resolve(strict=True), Path(sys.argv[2]).resolve(strict=True))
        except (OSError, subprocess.SubprocessError, ValueError, KeyError, TypeError) as exc:
            # Failure details can contain the installation path or the synthetic prompt.
            raise SystemExit(f"Local guide check failed ({type(exc).__name__})") from None
    else:
        raise SystemExit("Pass the Sash CLI and optionally its matching Windows writer")
