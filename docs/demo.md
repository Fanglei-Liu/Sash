# Verify a rename with Sash · 用 Sash 复查改名

## English

Use Python 3.9+, Git on `PATH` and a Sash executable with `find` and `verify`.
Run the [demo script](../scripts/demo.py) from the project root. Replace the
last argument with the path to your binary if needed.

**Windows**

```powershell
python scripts/demo.py .\target\release\sash.exe
```

**macOS or Linux**

```sh
python3 scripts/demo.py ./target/release/sash
```

The script creates a temporary Git repository and a separate temporary
`SASH_STATE_DIR`. It stages three synthetic files once. All later edits stay
unstaged. Your checkout is untouched. The temporary files and result ID expire
when the script cleans up.

The first command is `sash find OLD_FLAG --encoding legacy.ini=gbk --json`.
Each edit is followed by `sash verify ID --expect absent --json`, always with
the **original** result ID. The script prints the observed responses and checks
the following expected sequence.

| Step | Change in the temporary worktree | Expected evidence | Verdict | Exit |
| --- | --- | --- | --- | --- |
| 1 | Stage a workflow, a GBK settings file and malformed UTF-8 notes | Two matches and one undecodable file | `observed` | 2 |
| 2 | Rename the key in `.github/workflows/ci.yml` | `legacy.ini` still contains `OLD_FLAG` | `failed` | 1 |
| 3 | Rename the value in `legacy.ini` and preserve GBK | Zero known matches, but `notes.txt` is still undecodable | `unknown` | 2 |
| 4 | Restore `notes.txt` to known good UTF-8 | All three files checked, zero matches | `passed` | 0 |

One surviving match disproves absence. Confirming absence requires checking
all files in scope. The script itself exits 0 only if all four checks agree.
The claim is limited to the literal text in the tracked working-tree files.

## 简体中文

准备 Python 3.9 或更高版本、可从 `PATH` 调用的 Git，以及支持 `find` 和
`verify` 的 Sash 可执行文件。在项目根目录运行[演示脚本](../scripts/demo.py)。
如果程序放在其他位置，将最后一个参数换成实际路径。

**Windows**

```powershell
python scripts/demo.py .\target\release\sash.exe
```

**macOS 或 Linux**

```sh
python3 scripts/demo.py ./target/release/sash
```

脚本新建临时 Git 仓库，并为 `SASH_STATE_DIR` 分配独立的临时目录。它只在开始时
暂存三个样例文件，之后的修改均留在工作区。当前项目不会被修改。脚本结束时会清理
样例和保存的结果，演示用的结果编号也随之失效。

首次执行 `sash find OLD_FLAG --encoding legacy.ini=gbk --json`。随后每改一次文件，
脚本都会执行 `sash verify ID --expect absent --json`，三次均使用**首次查询的编号**。
脚本会打印实际返回的结果，并按下表核验。

| 步骤 | 临时工作区的变化 | 预期证据 | 结论 | 退出码 |
| --- | --- | --- | --- | --- |
| 1 | 暂存工作流、GBK 配置文件和包含无效 UTF-8 的备注文件 | 两处命中，另有一个文件无法解码 | `observed` | 2 |
| 2 | 在 `.github/workflows/ci.yml` 中改掉旧键名 | `legacy.ini` 仍含 `OLD_FLAG` | `failed` | 1 |
| 3 | 改掉 `legacy.ini` 中的旧值，保留 GBK 编码 | 已知命中为零，`notes.txt` 仍无法解码 | `unknown` | 2 |
| 4 | 用已知正确的 UTF-8 内容恢复 `notes.txt` | 三个文件全部查完，零命中 | `passed` | 0 |

找到一处残留就能否定“已经清完”。要确认“已经清完”，还需要查完范围内的所有文件。
四步均符合预期时，演示脚本自身返回 0。这个结论仅适用于本次工作区中受跟踪文件里的字面文本。
