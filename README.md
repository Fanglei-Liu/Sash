<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/sash-dark.svg">
    <img alt="Sash" src="docs/media/sash-light.svg" width="280">
  </picture>
</h1>

<p align="center"><strong>Sash helps coding agents on Windows pass arguments intact, trace failures without reruns and catch missed edits.</strong></p>

<p align="center">
  <a href="https://github.com/Fanglei-Liu/Sash/releases/tag/v1.0.0"><img alt="Windows x64 · v1.0.0" src="https://img.shields.io/badge/Windows_x64-v1.0.0-1467bd"></a>
  <a href="https://github.com/Fanglei-Liu/Sash/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Fanglei-Liu/Sash/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="docs/mcp.md"><img alt="MCP · read-only" src="https://img.shields.io/badge/MCP-read--only-007e72"></a>
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-526480"></a>
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a> · <a href="#performance-and-correctness">Performance</a> · <a href="#design-and-inspiration">Design</a> · <a href="#quick-start">Quick start</a> · <a href="docs/install.md">Install</a> · <a href="docs/cli.md">CLI</a> · <a href="https://github.com/Fanglei-Liu/Sash/issues">Feedback</a>
</p>

[![Rename check. One old reference survives in a GBK file. After the last replacement an unreadable file keeps the verdict unknown until all three files are covered.](docs/media/rename.gif)](docs/demo.md)

**Would you trust zero matches?** In this [14-second replay](docs/demo.md), the count reaches zero twice. Only the second search can rule out the old name. The animation summarizes real CLI results. Run the example in a disposable checkout with [the demo script](scripts/demo.py).

## Performance and correctness

> **A note on comparison.** We thank the authors of the tools below. Their work helped shape Sash. These measurements describe one Windows editing workflow, and say little about the many other jobs those projects do.

**47.50 seconds per correct result with Sash, compared with 137.97 for Sill.** That is **65.57% less time** than the fastest other product on the routine tasks in our Windows x64 study. The study used **Sash 0.38.1**. The [1.0 release](docs/releases/v1.0.0.md) keeps its command and verification logic. The [1.0 ZIP passed 57 separate checks](evals/trials/protocol.md#windows-100-receipt).

| Stock configuration | Routine successes | Seconds per correct result ↓ | Edge successes |
| --- | ---: | ---: | ---: |
| **Sash 0.38.1** | **135/144** | **47.50** | 27/36 |
| [Sill 0.6.4](https://github.com/lemonadesaltbagel/sill/releases/tag/v0.6.4) | 106/144 | 137.97 | 27/36 |
| [LocalForge 1.11.0](https://pypi.org/project/localforge-mcp/1.11.0/) | 123/144 | 140.07 | **30/36** |
| [fastsh 1.5.0](https://github.com/QwinkleTee/fastsh/releases/tag/v1.5.0) | 74/144 | 215.83 | 27/36 |
| [win-shell-mcp 0.2.0](https://www.npmjs.com/package/win-shell-mcp/v/0.2.0) | 23/144 | 1,012.07 | 26/36 |

![Time saved per correct result against the fastest alternative in each scenario. Settings 70.4%, documentation 57.9%, API changes 43.9%, dependencies 36.7%.](docs/media/savings.png)

**What the numbers mean.** We ran 60 synthetic tasks with six configurations, including native Windows, three times each. The metric divides total scored time, including unsuccessful attempts, by the number of successes. It includes model responses and tool calls. A command approval policy blocked different numbers of requests in each group. Network interruptions were replaced under the [study rules](docs/benchmarks/windows-1.0.md). These results cannot predict raw shell speed or a particular user's repository.

**Where Sash fell short.** LocalForge completed three more edge cases. Sill completed one more API task and three more dependency tasks. See the [full six-way results, confidence intervals and refusals](docs/benchmarks/windows-1.0.md) and the [evaluation guide](evals/README.md).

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

[Download the Windows x64 ZIP and SHA256SUMS](https://github.com/Fanglei-Liu/Sash/releases/tag/v1.0.0). The executables are unsigned. [Verify and install the pair](docs/install.md) before running it. The guide also covers upgrades, rollback and removal.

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

[Changelog](CHANGELOG.md) · [Development log](docs/PROGRESS.md) · [Third-party notices](THIRD_PARTY_NOTICES.md) · [Contribute](CONTRIBUTING.md) · [MIT](LICENSE)
