<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/sash-dark.svg">
    <img alt="Sash" src="docs/media/sash-light.svg" width="280">
  </picture>
</h1>

<p align="center"><strong>From the first command to the final check, Sash helps AI coding agents work faster on Windows.</strong></p>

<p align="center">
  <a href="https://github.com/Fanglei-Liu/Sash/releases/tag/v1.0.0"><img alt="Windows x64 · v1.0.0" src="https://img.shields.io/badge/Windows_x64-v1.0.0-1467bd"></a>
  <a href="docs/install.md#scoop"><img alt="Scoop · project bucket" src="https://img.shields.io/badge/Scoop-project_bucket-3566a8"></a>
  <a href="https://github.com/Fanglei-Liu/Sash/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Fanglei-Liu/Sash/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="docs/mcp.md"><img alt="MCP · read-only" src="https://img.shields.io/badge/MCP-read--only-007e72"></a>
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-526480"></a>
  <a href="https://doi.org/10.5281/zenodo.25586837"><img alt="Zenodo DOI for Sash" src="https://zenodo.org/badge/DOI/10.5281/zenodo.25586837.svg"></a>
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a> · <a href="#performance-and-correctness">Performance</a> · <a href="#design-and-inspiration">Design</a> · <a href="#quick-start">Quick start</a> · <a href="docs/install.md">Install</a> · <a href="docs/cli.md">CLI</a> · <a href="https://github.com/Fanglei-Liu/Sash/issues">Feedback</a>
</p>

[![Rename check. One old reference survives in a GBK file. After the last replacement an unreadable file keeps the verdict unknown until all three files are covered.](docs/media/rename.gif)](docs/demo.md)

**Would you trust zero matches?** In this [14-second replay](docs/demo.md), the count reaches zero twice. Only the second search can rule out the old name. The animation summarizes real CLI results. Run the example in a disposable checkout with [the demo script](scripts/demo.py).

## Performance and correctness

> **A note on comparison.** Sash’s design owes much to those who came before us. We thank the authors of the tools below and admire the ingenuity of their designs. As I continue to build Sash, I stand on the shoulders of giants.

**Version note.** We timed **Sash 0.38.1**. [Sash 1.0.0](docs/releases/v1.0.0.md) shipped with the same Rust source. Its Windows ZIP [passed 57 separate checks](evals/trials/protocol.md#windows-100-receipt).

**With Sash, the agent completed 162 of 180 runs correctly.** Across all tasks, Sash used **47.98 seconds per correct result**, 62.11% less time than LocalForge, the fastest alternative on this measure.

| Configuration | Successful runs (all tasks) | Seconds per correct result |
| --- | ---: | ---: |
| **Sash 0.38.1** | **162/180** | **47.98** |
| [LocalForge 1.11.0](https://github.com/takattowo/localforge-mcp) | 153/180 | 126.63 |
| [Sill 0.6.4](https://github.com/lemonadesaltbagel/sill) | 133/180 | 126.72 |
| [fastsh 1.5.0](https://github.com/QwinkleTee/fastsh) | 101/180 | 177.20 |
| [win-shell-mcp 0.2.0](https://github.com/1072636071/win-shell-mcp) | 49/180 | 529.31 |
| Native Windows | 36/180 | 721.52 |

[![Six bars start together at 40× speed. Sash finishes first, followed by LocalForge and Sill almost together, then fastsh, win-shell-mcp and native Windows.](docs/media/benchmark.gif)](docs/benchmarks/windows-1.0.md#all-tasks)

[![Sash saved 70.4% on settings and 57.9% on documentation versus LocalForge, and 43.9% on API changes and 36.7% on dependencies versus Sill.](docs/media/savings.png)](docs/benchmarks/windows-1.0.md#where-the-results-differed)

**How to read the charts.** The 20-second animation shows all six setups at 40× speed. Each bar stops at the [total scored time for 180 runs divided by the number of successes](docs/benchmarks/windows-1.0.md#all-tasks). The second chart shows the time saved against the fastest alternative in each of four routine task categories.

Timing includes failed attempts, model responses, network time and tool calls. Native Windows included PowerShell 7.7, .NET, ripgrep and Git for Windows.

**Where the comparison has limits.** These measurements describe one Windows editing workflow, and say little about the many other jobs those projects do. Host approval rules blocked requests unevenly, especially on native Windows. LocalForge passed three more edge cases than Sash. Sill passed one more API task and three more dependency tasks. The [release study](docs/benchmarks/windows-1.0.md) scores routine tasks separately and explains interruptions, refusals and confidence intervals. See the [evaluation guide](evals/README.md) for the checks.

## Design and inspiration

A shell can run a second search. **Sash remembers the question.** In the stock interfaces we tested, we did not find an equivalent single operation that reapplies the original selection and decoders, reports unread files and checks a rename against the saved bytes and staging state. Other tools can combine separate operations to answer parts of the question.

| What the agent needs | How Sash handles it |
| --- | --- |
| Did the program receive an empty argument, embedded quotes and a trailing backslash? | [Check the handoff](docs/releases/v1.0.0.md#try-the-argument-check). Pass an argument array through JSON when the shell would rewrite it. |
| Where did the test fail? | [Capture stdout and stderr separately](docs/run.md). Read a byte range, search a saved log or inspect pytest and Rust failures by run ID. Truncation stays visible. |
| Did the rename reach every selected file? | [Replay the original search](docs/adr/0002-search-coverage.md). An unread file can turn an apparent zero into `unknown`. Files without hits still count toward coverage. |
| Did anything else change? | [Verify an exact replacement](docs/cli.md#verify-an-exact-replacement) against expected bytes. Add `--same-index` to check staged entries. A text check alone cannot prove behavior. |

The [byte-plan design](docs/adr/0006-byte-plans.md) draws on [ripgrep's replacement previews](https://github.com/BurntSushi/ripgrep/blob/master/GUIDE.md), [sd](https://github.com/chmln/sd) and [Git's patch checks](https://git-scm.com/docs/git-apply). Sash maps decoded matches back to byte ranges, preserves untouched spans and checks expected file digests after the edit. This matters when a file has a BOM, mixed line endings or GBK text.

The Rust CLI uses `encoding_rs` for decoding and `sha2` for digests. The [optional Windows writer](docs/adr/0008-windows-writer.md) has a separate approval boundary. The [MCP server](docs/mcp.md) exposes only `sash_find`, `sash_show`, `sash_read` and `sash_verify`. It cannot launch the writer or run commands.

## Quick start

**Install with Scoop.** On Windows x64, add the [bucket maintained by Sash](https://github.com/Fanglei-Liu/Sash/blob/main/bucket/sash.json) from PowerShell.

```powershell
scoop bucket add sash https://github.com/Fanglei-Liu/Sash
scoop install sash/sash
sash --version
```

To verify the paired writer, use the [numbered version directory](docs/install.md#scoop).

**Install manually.** [Download the Windows x64 ZIP and SHA256SUMS](https://github.com/Fanglei-Liu/Sash/releases/tag/v1.0.0). The executables are unsigned. [Verify and install the pair](docs/install.md#zip) before running it. The guide also covers upgrades, rollback and removal.

**1. Search from a trusted Git root.** In the same PowerShell session, try a name that exists in your repository. Keep the GBK override only if it matches your file. By default Sash searches tracked files as they are on disk.

```powershell
$before = sash find OLD_FLAG --encoding 'legacy.ini=gbk' --context 1 --ascii-json | ConvertFrom-Json
$before | Select-Object id, total, complete, hits, issues
```

**2. Review the hits and gaps, then edit in your own editor.** Keep the same working directory and private state directory. Use the original ID to ask whether the old name is gone.

```powershell
if (-not $before.id) { throw 'No saved search. Check the original result.' }
sash verify $before.id --expect absent --ascii-json
```

| Verdict | Exit | What to do |
| --- | ---: | --- |
| `failed` | 1 | At least one match survived. Inspect the file. |
| `unknown` | 2 | Check the reported gaps before claiming absence. |
| `passed` | 0 | The old name is absent in the covered selection. Run the project's tests. |

**3. Inspect one command twice.** This starts Git once and reads back the first 256 saved stdout bytes. An empty stream is normal on a clean tree.

```powershell
$git = (Get-Command git.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
$run = sash run --ascii-json -- $git status --short | ConvertFrom-Json
if ($run.id) { sash output $run.id --stream stdout --offset 0 --length 256 --ascii-json }
```

Check `$run.code`, `$run.stderr` and `$run.storage_error` if the result is unexpected. A command can succeed even if saving its output fails. Never repeat a write just to recover its log.

### Connect an agent

- [Choose a CLI guide](docs/agents.md) or [connect a read-only MCP client](docs/mcp.md). Authorize one workspace and keep the host sandbox enabled.
- [Review a proposed edit](docs/edit-host.md) or [integrate the Node.js approval callbacks](examples/review/README.md). Keep state outside the checkout. Paths, snippets and logs can contain secrets.
- [Run the four-step demo](docs/demo.md) · [Build from source](docs/install.md#from-source--源码构建) · [Read the release checks](evals/trials/README.md) · [Report a security issue](SECURITY.md)

[Fanglei Liu](https://github.com/Fanglei-Liu) leads Sash. [Jiayue Zhao](https://github.com/Yue3335) co-designed the search scope, decoding rules, edit verification and read-only MCP interface.

**Cite Sash.** For work that used version 1.0.0, cite the [archived source on Zenodo](https://doi.org/10.5281/zenodo.25586838). For a general reference to Sash, use the [project DOI](https://doi.org/10.5281/zenodo.25586837).

[Changelog](CHANGELOG.md) · [Development log](docs/PROGRESS.md) · [Third-party notices](THIRD_PARTY_NOTICES.md) · [Contribute](CONTRIBUTING.md) · [MIT](LICENSE)
