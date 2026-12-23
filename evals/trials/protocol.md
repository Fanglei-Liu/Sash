# Offline paired trials

[Operator guide](README.md) · [简体中文指南](README.zh-CN.md) ·
[Executable checks](#check-a-candidate-executable) ·
[Session records](#record-the-complete-matrix) ·
[Scoring rules](#interpret-the-report)

Measure a complete cross-file edit and its verification on native Windows.
New primary studies use the [direct Responses API protocol](#direct-windows-studies).
Run Codex compatibility checks separately. The offline scorer plans and scores
observations supplied by an external study. It never runs a task, calls a model,
contacts a service or authorizes spending. Use Python 3.9+ from this directory.
Scoring needs no packages.
The [local regression runner](#check-a-candidate-executable) below is a
separate executable test. It runs generated fixtures and never contacts a model.

## Check the calculations

~~~sh
python -B test_trial.py -v
python -B test_merge_receipt.py -v
python -B test_command_trace.py -v
python -B test_command_history.py -v
python -B synthetic.py
~~~

**Synthetic only.** [synthetic.py](synthetic.py) makes 12 routine and 8 edge
fixtures with invented times in a temporary directory. Its four arms and three
repetitions exercise 240 rows. Its decision is always *synthetic_only*.
These fixtures provide no measured evidence about Sash or any other tool.

## Freeze before collecting observations

1. Use [preselection](#select-a-control-on-development-tasks) to compare
   the candidate with applicable stock products on development repositories.
   Keep the native host in every block as a separate condition. Record
   settings, exclusions and justification. Only registered products can
   qualify or lead a product comparison.
2. Use fresh repositories for the holdout. Freeze three independent batches
   of at least 20 tasks each. Each batch needs at least two-thirds routine edits
   and at least one edge task. Include routine tasks in both English and Chinese
   and both cold and warm starts. A three-arm design requires at least 540
   sessions for the candidate, native host and one stock product. Each
   additional product adds 180 sessions for the same 60 tasks.
3. Place the design and inputs together. Keep sensitive material local. Freeze
   once, record the printed SHA-256 independently and publish the protocol
   before observing any outcome. Protect the original lock and matrix.

~~~sh
python -B trial.py freeze design.json frozen.json
python -B trial.py schedule frozen.json matrix.jsonl
~~~

The schedule prints the session count, total time and token allowances,
and the separately specified cost ceiling. Review actual prices
and obtain separate authorization before any paid collection. The offline
program can flag recorded overruns. It cannot enforce a provider spending cap.

Read the **preflight** section of the schedule response before allocating
sessions. It lists planned coverage gaps, regression evidence and failed
checks. A mismatched candidate digest rejects scheduling. Empty lists
only mean the static checks found no gap. The final report rechecks
coverage after interrupted blocks have been removed.

Register every product in `competitors` before freezing. The scorer rejects
unknown top-level fields, undeclared arms and a winner outside the product
list. This also applies to scheduling and to the inputs used for scoring.
Removing an arm from a finished matrix invalidates that matrix.

For a new study, resolve missing labels against the original registration
and freeze before collecting any observations. For historical results,
retain the original program and lock for reproduction. Never change a
label after seeing results to obtain a pass. The checker cannot verify
whether the declared roles match the registered artifacts.

### Direct Windows studies

Set `protocol` to `windows-responses-api-v2`, `host` to
`windows-responses-api`, `workflow` to `edit-verify` and `model` to
`gpt-6.2-sol` **before** collecting observations. The scorer creates a
schema 2 lock. A direct host label alone leaves the result preliminary.
Use the same protocol and collector for preselection and the holdout.

The host gives the agent one `run_command` function per session. Its
arguments expose the assigned product's original interface. The host
reviews each operation and returns its checked output. Count every turn
using [effective session time](#effective-session-time). The design measures
performance under this specific interface. It cannot establish desktop
startup time or a speedup in Codex.

Include a `direct` object in the conditions JSON. Start with the exact
settings in [`DIRECT_SETTINGS`](trial.py). Use `default` service,
`medium` reasoning, a `30m` cache write TTL, no parallel tool calls,
no automatic retries and at most 32 generations per session. The input
and output limits are 200,000 and 10,000 tokens. Set the design budget
to 180,000 ms and 210,000 tokens per session. The 4,760,000 microdollar
request reserve is a funding constraint for this version. Record actual
usage separately. A zero-cost plan is for rehearsal only.

Add these two fields to `direct`.

| Field | What to register |
|---|---|
| `collector` | Relative path to the common collection program or its reproducible bundle |
| `arms` | One entry per design arm, keyed by its ID. Include `role` (`candidate`, `native` or `stock`), `sha256` of the arm file and `schema`, a relative path to its function declaration |

Each schema file contains one JSON object with `type` set to `function`,
`name` set to `run_command`, a description, `strict` set to false and
`parameters` describing an object with properties, required fields and
`additionalProperties` set to false. The lock binds the file bytes. Review
the collector, the declared permissions and actual execution independently.
The scorer alone cannot verify that a program honored the declaration.

For v2 preselection, the candidate and a stock product each need
at least 11 of 12 routine tasks, all eight edge tasks and no confirmed
violations to advance. Missing reviews, incomplete paid usage or missing
regression evidence block a recommendation. The holdout keeps the existing
quality, time, scenario, tail latency and safety checks.

Keep earlier calibration runs for diagnosis only. The scorer marks
`windows-responses-api-v1` studies and unversioned schema 1 studies
`not_primary_track`. Neither can select a control or certify a primary
result. Reproduce earlier decisions with the original scorer and lock.
Never pool sessions across protocols or hosts, relabel old observations
or subtract estimated delays from an earlier study.
See the [decision record](../../docs/adr/0012-windows-evaluation.md).

### Effective session time

Freeze `direct.clock` as `wall-minus-external-wait-v1` for the v2 protocol.
Use one monotonic clock from dispatch through final grading. Apply the same
180-second effective limit to every arm in preselection and the holdout.

- Count startup, API calls including network latency, automatic review,
  tool execution, retrieval, verification and grading.
- Pause only while work is blocked on an operator response or an external
  reconnection. Record the start, end and reason for each pause. Count
  overlapping waits once. Keep the clock running while any model call,
  automated check or command is in progress.
- Keep the event log for independent review. The reviewer reconstructs
  both totals from those events. The scorer checks their arithmetic and
  agreement with the observations. Totals alone cannot establish why a
  session paused.

Record `wall_ns` and `external_wait_ns` as integers for **every** v2
session, including interrupted attempts. Use zero for no wait and require
`0 <= external_wait_ns < wall_ns`. Subtract first, then round up once.

~~~python
elapsed_ms = (wall_ns - external_wait_ns + 999_999) // 1_000_000
~~~

For example, a 205-second session with 30 seconds blocked on an operator
uses 175 seconds of its allowance. A 30-second API call counts in full.
If the session resumes, record the wait and grade the eventual outcome.
Reserve `human_wait` and `outage` for predeclared interruptions that
invalidate the paired block.

**中文速查**　预选和终测均按有效时间限时 180 秒。每场保留从派发到判分的
总时长 `wall_ns`，由独立复核者根据事件记录核对外部等待时长
`external_wait_ns`。只扣除等待人工回复或外部重连造成的停顿，重叠时段只扣一次。
模型请求及其网络耗时、自动审核、命令执行和核验照常计时。先相减，再向上取整到毫秒。
旧版校准仅用于诊断，不能并入新版成绩。

### Design JSON

See [the synthetic fixture](synthetic.py) for the exact object shape. Input
paths must be files under the design directory. Keep the lock beside it.

| Field | Meaning |
| --- | --- |
| mode, seed | synthetic, pilot, preselection or holdout and a nonnegative integer |
| protocol, host, workflow, model | One protocol, host, workflow and pinned model revision per design. Omit protocol only for schema 1 |
| conditions | File documenting hardware, tool and host versions, configuration, permissions, cache preparation, concurrency, prompts, invalid-run rules and the budget rationale |
| arms | Map of arm IDs to distinct files. Use the candidate executable and pinned host and product configurations with component hashes |
| candidate, native | Different arm IDs for the candidate and the native host condition |
| competitors | Nonempty list of distinct stock product arm IDs. Include exactly the remaining arms |
| preselected | One registered competitor. Omit this field in preselection. Require it in all other modes |
| minimum_correct | Preselection only. Freeze separate minimum correct counts for normal and edge tasks |
| budget | Positive integer timeout_ms and max_tokens per session, plus max_cost_microusd for the whole study. One USD is 1,000,000 microdollars |
| development_repos | Nonempty list of canonical development repository IDs for final analysis. Use consistent identities for forks and mirrors |
| development_source_sha256 | Optional additional list of lowercase SHA-256 strings for the exact bytes of known development snapshots |
| tasks | Array of the task objects below |
| regressions | Optional path to an independent fixed-suite receipt for the candidate. Required for a definitive primary decision |

Each task has unique **id**, canonical **repo**, **batch**, **language** such
as en or zh, **kind** (normal or edge), **cache** (cold or warm), and four
file paths. **source** is an immutable repository snapshot, **brief** the
task description, **prompt** the exact host input and **checker** the independent
grader with its reference data. Repeated source and brief pairs are rejected.
Batch IDs must have no leading or trailing whitespace.
Every normal task also needs a nonempty **scenario** name. Use consistent
spelling without surrounding spaces. A scenario groups whole development
tasks across batches, for example a project-wide rename, changing API
references while keeping historical examples, or migrating settings in a
mixed-encoding tree. Define the categories, task mix and assignment rule
before collecting results. Use at least two distinct routine scenarios
for a definitive comparison. A single slow command, cache state or session
does not define a scenario. Edge observations remain separate.

Pin the release URLs, versions, executable digests, documented commands
and installation conditions for Sash and each competing product. Use
the publicly distributed binaries with equivalent host access. Record
unsupported tasks and configuration limits before starting. Give no
product a custom adapter, batch driver, quoting fix, transcoder, editor
or verifier. Prepare fixtures and grade completed work independently.
Count the complete task through verified delivery, including attempts
where an agent ignores the offered tool.
For workflows with write approval, freeze the [review and verification
procedure](#verify-each-approved-write) in `conditions` for every arm.
An independent reviewer must check the competitor labels, the scope each
workflow can handle, and the reasons for any exclusions. The offline
scorer cannot establish these facts from arm IDs. Limit any claim to the
workflows compared.

### Select a control on development tasks

Set `mode` to `preselection` for a **single** session per task and arm.
Use 12 routine and 8 edge tasks. Give each task distinct source and host
prompt bytes as a pair. The following fields illustrate a four-arm design.
The direct protocol requires the two thresholds shown here.

~~~json
{
  "mode": "preselection",
  "candidate": "candidate",
  "native": "native",
  "competitors": ["stock-product-a", "stock-product-b"],
  "minimum_correct": {"normal": 11, "edge": 8}
}
~~~

Omit `preselected`. Use the same freeze, schedule, independent review and
report commands. Check that the schedule has 80 sessions for four arms
and 20 more for each additional product. The other modes retain three
repetitions per task and arm. Four arms on a 60-task holdout require
720 sessions.

Inspect `violations_by_arm` and `preselection.exclusions` before using
the result. One confirmed violation by a product anywhere in the matrix
or a miss on either quality minimum rules that product out of selection.
A correct answer on an edge case can describe a gap. Only routine timings
determine speed. Failed attempts still cost time. Ties go to the higher
routine success rate, then to the earlier arm ID.

`fastest_observed` and `fastest_competitor` both name the fastest observed
stock product. `preselection.fastest_eligible` and
`preselection.fastest_eligible_competitor` both name the fastest product
to clear the registered minimums and safety checks. The native host
and candidate retain their own raw results and cannot fill either role.
If no product qualifies, the recommendation stays null. Missing independent
digests or reviews, interruptions, known overruns, incomplete paid usage,
a candidate safety failure or failed regressions also leave
`preselection.recommended_control` null. This mode runs no bootstrap and
cannot return a passing primary gate.

Before freezing the holdout, an independent reviewer must reproduce the
recommendation from the preselection lock, observations and reviews. Record
their digests and the report digest in the holdout conditions. Compare
the collector, settings, product versions, arm files and function schemas
against that lock. Carry the recommendation into `preselected` and keep
the other applicable products. The scorer checks membership within a study.
It cannot establish this chain of evidence across studies on its own.

### Holdout inputs

For a holdout, the same source bytes and host prompt bytes cannot count
as two tasks, even across batches with different briefs or filenames.
Keep each source digest in one batch under one repository ID. Multiple
tasks in that batch can share a snapshot if they have different prompts
and briefs. Different revisions of the same repository count as a single
repository for resampling. Use one spelling throughout. Freeze compares
IDs case-insensitively, ignoring surrounding space, a trailing slash
and a terminal `.git`. Common GitHub HTTPS, SSH and `owner/repo` forms
compare equally, including HTTPS with a username and SSH on
`ssh.github.com:443`. Prefer `owner/repo` and keep credentials out of
the design. This local check makes no network requests.

Holdout mode also loads [known development inputs](development.json)
beside the scoring program and pins their contents in the lock. Keep
that file with the original scorer. Include every pilot and preselection
repository and its known snapshot digests in the holdout exclusions
before freezing. The built-in
list covers Sash release edits and the `futures-util` 0.3.34 archive used
for a two-comment edit. The archive checksum is in [Cargo.lock](../../Cargo.lock).
Do not reuse synthetic scenarios as independent tasks. Compare forks,
renamed repositories, repacked archives and equivalent prompts manually.
Matching bytes prove duplication. Different bytes cannot prove independence.

### Fixed regression evidence

The optional regression receipt contains **candidate_sha256**, positive
**cases**, counts **failed** and **undetermined_solvable**, and an array
**violations**. The receipt also needs **evidence_file**, a JSON path
relative to the design directory, and **evidence_sha256**, the lowercase
SHA-256 of its exact bytes, for a definitive decision. Freeze pins both
files. Both must name the same candidate digest as the executable.

The evidence file records one entry per check. This abbreviated example
shows the shape of a single entry.

~~~json
{
  "suite": "sash-1.0",
  "candidate_sha256": "<candidate executable SHA-256>",
  "checks": {
    "exit_256": {"status": "passed", "observation": "Child code 256, CLI exit 1"}
  }
}
~~~

List the 57 required IDs from the pinned [scoring program](trial.py).
Two checks added after 0.9.1 cover Git directory markers in working scope
and readiness for exact replacements in mixed encodings. A third check
after 0.11.0 exercises selected locations with nested terms, a stale
untracked page and an edit in a file with only destination matches.
Two checks after 0.12.0 exercise staged changes with incompatible presence
options and raw output with global JSON flags. Earlier receipts cover
52, 54 or 55 checks and need fresh observations.

~~~sh
python -B -c "import trial; print(*sorted(trial.REQUIRED_CHECKS))"
~~~

Include scope changes, text and argument fidelity, native process
results, output retention and test diagnosis. For `dual_stream_16mib`,
each stream must exceed 16 MiB. For `host_truncation`, inspect the result
actually delivered to the agent. Keep a nonempty, redacted observation
for each check. Count additional checks in **cases** and include them too.

A definitive pass requires all IDs, matching counts and `passed` for
every entry. A legacy summary, skipped check, missing observation or
incomplete suite leaves a real study preliminary. A `failed` or
`undetermined_solvable` entry or a failure or violation in the receipt
blocks a real study even if coverage is incomplete. Digest mismatches
invalidate the input. The scorer trusts the independent issuer to grade
observations. Keep the original evidence for audit.

### Windows 1.0.0 receipt

The [Windows x64 release](https://github.com/Fanglei-Liu/Sash/releases/tag/v1.0.0)
passed [all 57 checks](../results/windows-1.0.0-regressions/reviewed.json).
We verified all three GitHub attestations against the
[tagged commit](https://github.com/Fanglei-Liu/Sash/commit/888cb3fc9b01aa1657fc65726a20132ef65bccd3),
`refs/tags/v1.0.0` and the GitHub-hosted
[release workflow](https://github.com/Fanglei-Liu/Sash/actions/runs/51441510328).
Both executables are unsigned on Windows.

| File | SHA-256 |
| --- | --- |
| sash-1.0.0-windows-x86_64.zip | `d8ea86a9acd79a29ef388edd665de020f30442b63e86d65b005c54dfb2ad3653` |
| DEPENDENCIES.json | `ef503703ea15a5eeec0fe8ed1614038d4f8b519336d273b18c4a77c552d948bb` |
| SHA256SUMS | `dee28f447eb5789dd0c02e0d294ccea3f2006276ba4362654caefedec2fbf4f6` |
| sash.exe | `5a13ec6c5d5c19460481f2baee2c2299ed58cb9a3e97ea58ab2669a4f4708801` |
| sash-edit.exe | `8132c589af5718d919032628be7b94b379e04ac8706b0128d0f337376a15f990` |

The [54 local observations](../results/windows-1.0.0-regressions/checks.json)
used the extracted CLI with `--with-pytest --with-rg`.
The [Windows packaging job](https://github.com/Fanglei-Liu/Sash/actions/runs/51441510328/job/158959753804)
provided the [junction and symlink observations](../results/windows-1.0.0-regressions/links.json)
on the same CLI digest. The [host observation](../results/windows-1.0.0-regressions/host.json)
checked recovery after a real client clipped a long response.

To reproduce the [merged observations](../results/windows-1.0.0-regressions/observations.json)
from the source root with Python 3.9+, point `$exe` at the verified CLI
and choose a fresh output directory. The merger reads the CLI bytes without executing it.

```powershell
$dir = 'evals/results/windows-1.0.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
if ($LASTEXITCODE) { throw 'Receipt merge failed' }
foreach ($file in 'observations.json', 'reviewed.json') {
    if ((Get-FileHash "review/$file").Hash -ne (Get-FileHash "$dir/$file").Hash) { throw "Mismatch in $file" }
}
```

Windows PowerShell 5.1 and PowerShell 7.7 ran both guides from clean
directories with spaces and Chinese characters. Each child shell used
its default module paths. Both mixed CLI and writer pairs with 0.38.1
were refused. Restoring the previous pair restored its two language
previews. The four read-only MCP tools and all four rename verdicts
also passed their examples. For agent timing on 0.38.1, see the
[separate study](../../docs/benchmarks/windows-1.0.md).

Windows 1.0.0 下载件的 57 项检查均通过。上表列出三个发行文件及两个程序
的摘要。核对 GitHub 构建证明后，可从源码根目录执行上面的命令复算记录。
程序尚无 Windows 代码签名。两代程序交叉配对都会被拒绝，整套回退后中英文
指引恢复正常。[智能体计时](../../docs/benchmarks/windows-1.0.zh-CN.md)采用 0.38.1。

### Windows 0.38.1 receipt

The [Windows x64 preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.38.1)
passed [57 fixed checks](../results/windows-0.38.1-regressions/reviewed.json).
We verified the GitHub build attestations on all three downloads against
[the source commit](https://github.com/Fanglei-Liu/Sash/commit/dd5d1896e555fa2bb0162b8bd1a53dcee9f6d76c),
tag `v0.38.1` and [the GitHub-hosted release workflow](https://github.com/Fanglei-Liu/Sash/actions/runs/50982082668/job/157395429822).
Neither executable has an embedded Windows Authenticode signature.

| File | SHA-256 |
| --- | --- |
| DEPENDENCIES.json | `e1c0c9e6d12b8947c6e580546bc8b3e4d8c38bbb17828010a6d8062097f90add` |
| ZIP | `ed3e932a616eaf9d3f8d035fd9b3b41d433847b33d16f495083b078b8c758745` |
| SHA256SUMS | `4cfd48f7c74b43cd4365534c4e2541f69659ad80d5a72691a9080363f0a0a029` |
| sash-edit.exe | `7d8de853cb4f4224b4a0d04a27995dbb7f47280a61538563e20d84e01a0a7e65` |
| sash.exe | `066c80699e5870a619705b3cb9d75cb14d1894115df54781eb80cb6dc69adad3` |

The [local receipt](../results/windows-0.38.1-regressions/receipt.json) covers
[54 checks](../results/windows-0.38.1-regressions/checks.json).
The [Windows build job](https://github.com/Fanglei-Liu/Sash/actions/runs/50982082668/job/157392324526)
supplied [junction and symlink observations](../results/windows-0.38.1-regressions/links.json)
for the same CLI digest. In the [host check](../results/windows-0.38.1-regressions/host.json),
Codex clipped a 620-token response at 230 tokens. The saved run ID and
child exit code 7 survived. Two raw reads and one search recovered
`RANGE_3811` at byte 960 in stdout. The child ran once.

Set `$exe` to the verified CLI path. From the repository root, rebuild the
[observations](../results/windows-0.38.1-regressions/observations.json) and
receipt in a new directory. The merger hashes the executable without running it.

```powershell
$dir = 'evals/results/windows-0.38.1-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
if ($LASTEXITCODE) { throw 'Receipt merge failed' }
foreach ($file in 'observations.json', 'reviewed.json') {
    if ((Get-FileHash "review/$file").Hash -ne (Get-FileHash "$dir/$file").Hash) { throw "Mismatch in $file" }
}
```

**Additional checks.** Both quick starts matched at 2,029 bytes each.
A search retained 2,048 of 2,500 matches and flagged incomplete capture.
Invalid UTF-8 and a decoded NUL produced distinct diagnostics.
Windows PowerShell 5.1 and PowerShell 7.7 rejected an incorrect checksum
and an existing extraction directory. The private guide refused a 0.38.0
writer next to the 0.38.1 CLI. Rolling back both programs restored both
language previews. These checks do not measure agent performance.

### Windows 0.38.0 receipt

The [Windows x64 preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.38.0)
passed [57 fixed checks](../results/windows-0.38.0-regressions/reviewed.json).
We verified each download's GitHub build attestation from the [publish job](https://github.com/Fanglei-Liu/Sash/actions/runs/50443934493/job/155648441408).
We checked the [release workflow](../../.github/workflows/release.yml), GitHub-hosted
runners, tag `v0.38.0` and [commit `c2dd70d99273ae00937ca5fe1f39dcfc8dd6bf4c`](https://github.com/Fanglei-Liu/Sash/commit/c2dd70d99273ae00937ca5fe1f39dcfc8dd6bf4c).
Neither executable contains an embedded Authenticode signature.

| File | SHA-256 |
| --- | --- |
| DEPENDENCIES.json | `b2c492207aa225c1417a733a469da0dd67a5455e5be729fa9c26be2aa4acf7e8` |
| ZIP | `7c7d668859aaf5e5a4aebe689c0a6fb3451cbe39cf26ea043f3545ee7236c2cb` |
| SHA256SUMS | `61ad8977ac67869025b0fc8c3a92e449ccbdb87e072a600c543ab49cccfb8c06` |
| sash-edit.exe | `d4cbe2a3c5c974ba79b1fc68f78b0918be63306386673f98285dad56a78f95b6` |
| sash.exe | `c2b8e73f8ca34b54e289d93525acad1b937b2457fcc13c2a62b97f9fd0953eb7` |

The [local receipt](../results/windows-0.38.0-regressions/receipt.json)
covers [54 checks](../results/windows-0.38.0-regressions/checks.json).
The [Windows build](https://github.com/Fanglei-Liu/Sash/actions/runs/50443934493/job/155646478346)
supplied [junction and symlink checks](../results/windows-0.38.0-regressions/links.json)
for the same CLI hash. In the [host check](../results/windows-0.38.0-regressions/host.json),
Codex clipped a 620-token response at 230 tokens. The run ID and child
exit code 7 survived. Each of 2 raw reads recovered `RANGE_3800` at
byte 960 with length 10. A separate `output ID --find RANGE_3800`
query found the same position in stdout. The child ran once.

From the repository root, set `$exe` to the verified CLI path and use a
fresh `review` directory. Compare `review/observations.json` and
`review/reviewed.json` byte for byte with the corresponding files in `$dir`,
including the [original observations](../results/windows-0.38.0-regressions/observations.json).
The merger hashes the CLI without running it.

```powershell
$dir = 'evals/results/windows-0.38.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
```

**Additional checks.** A position-only search preserved Unicode columns
and flagged a stale page. With 2,500 matches and 2,048 retained,
the last page reported incomplete capture. A UTF-8 error at byte
0 returned `invalid_utf8` and exit 2. A decoded NUL had its own
diagnostic. The two quick starts matched at 1,949 bytes each with
LF line endings. Both commands also appeared in `sash-edit.exe --help`.

On Windows PowerShell 5.1 and PowerShell 7.7, the verified download
extracted 262 files. An incorrect checksum or existing destination
stopped installation. A missing, shortened, modified or 0.37.0 writer
blocked [local skill export](../../docs/agents.md#optional-personal-skill).
Restoring both programs from either version restored both language previews.
These checks establish package identity and behavior. Agent performance
requires a separate study.

### Windows 0.37.0 receipt

The [Windows x64 preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.37.0)
passed [57 fixed checks](../results/windows-0.37.0-regressions/reviewed.json).
For each download we verified the GitHub attestation against the
[release workflow](../../.github/workflows/release.yml), GitHub-hosted runners,
tag `v0.37.0` and commit `f560b1d38f35e3fa7cd6ecafdba0b66a4b55f20c`.
Neither executable has a Windows Authenticode signature.

| File | SHA-256 |
| --- | --- |
| DEPENDENCIES.json | `1cf73ff81f75d8d83a86de59693f7b394b918b2db32b84af3c20521979f8afd2` |
| ZIP | `08ba5eaafbd2f38d9c70af8fd87eda59a92bfd3ea6c1f47516efd40141d4eab9` |
| SHA256SUMS | `1233f8ea618d6f010d354e3ddb8cbb4301427c045c5797ebcc9921dd56f458c3` |
| sash.exe | `70015bc28aeb9db01689da257efbb168095fc74909df8aa69f008c7ca0bba9c1` |
| sash-edit.exe | `c2b420dd3fb576a7931148614afdc6de33a5df55d90ab5955e6481b0245fd91d` |

The [local receipt](../results/windows-0.37.0-regressions/receipt.json)
covers [54 checks](../results/windows-0.37.0-regressions/checks.json).
The [Windows build](https://github.com/Fanglei-Liu/Sash/actions/runs/50066065283/job/154349007697)
supplied [junction and symlink results](../results/windows-0.37.0-regressions/links.json)
for the same CLI hash. In the [host check](../results/windows-0.37.0-regressions/host.json),
Codex clipped a 620-token response at 230 tokens. The run ID and child
exit code 7 survived. Two reads of ten bytes at offset 960 recovered
`RANGE_3700`. The child ran once.

To reproduce the merge, set `$exe` to the verified CLI and choose a fresh
output directory. Compare the [observations](../results/windows-0.37.0-regressions/observations.json)
and `reviewed.json` byte for byte. The merger hashes the CLI without running it.

~~~powershell
$dir = 'evals/results/windows-0.37.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

**Additional checks.** The saved result also supported `output ID --find RANGE_3700`.
It reported one hit in stdout at offset 960, length 10. The two raw reads
and the search left the child invocation count at one.
With synthetic pytest and Rust summaries, an incomplete input write and
a zero child exit gave Sash exit 2 and an unknown test result. Old records
with incomplete input also reported an unknown result.

On Windows PowerShell 5.1 and PowerShell 7.7, the verified download
extracted 262 files. An incorrect checksum or existing destination stopped
installation. A missing, shortened, modified or 0.36.0 writer blocked
[local skill export](../../docs/agents.md#optional-personal-skill).
Restoring both programs from either release restored both language previews.
We also checked the English and Chinese skill in 24 offline prompt renders.

The [Windows build](https://github.com/Fanglei-Liu/Sash/actions/runs/50066065283/job/154349007697)
exercised the writer, quoted arguments, read-only MCP, native commands
and log navigation. These checks cover behavior and package identity.
They do not measure how quickly an agent finishes a development task.

### Windows 0.36.0 receipt

The [Windows x64 preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.36.0)
passed [57 fixed checks](../results/windows-0.36.0-regressions/reviewed.json).
For each download we verified the GitHub attestation against the
[release workflow](../../.github/workflows/release.yml), GitHub-hosted runners,
tag `v0.36.0` and commit `82a67020630421e79738443cda08c568fa895b28`.
Neither executable has a Windows Authenticode signature.

| File | SHA-256 |
| --- | --- |
| DEPENDENCIES.json | `b6263d018be9aac24f403cc9c11f0fb5306176592a8071ec6ae539721f86d100` |
| ZIP | `e992236503900c6f1ce1e23dea49084fdf8d0d46252d76006ce2c76d872209de` |
| SHA256SUMS | `f815b100ff59ba8f4bc8dd085ecc47d6457073f1b9142bdba73718c4f58266d9` |
| sash.exe | `ff073d18c677ca0b2310f2b67d2c43c28f45c3b0a3f8245b26be12d2dbbabbb9` |
| sash-edit.exe | `5f8496b43f1af88a8caf6197d65915fa91cc29b94da6f5ecacaaf671cf860b04` |

The [local receipt](../results/windows-0.36.0-regressions/receipt.json)
covers [54 checks](../results/windows-0.36.0-regressions/checks.json).
The [Windows build](https://github.com/Fanglei-Liu/Sash/actions/runs/50039415691/job/154257385220)
supplied [junction and symlink results](../results/windows-0.36.0-regressions/links.json)
for the same CLI hash. In the [host check](../results/windows-0.36.0-regressions/host.json),
Codex clipped a 620-token response at 230 tokens. The run ID and child
exit code 7 survived. Two reads of ten bytes at offset 960 recovered
`RANGE_3600`. The child ran once.

To reproduce the merge, set `$exe` to the verified CLI and choose a fresh
output directory. Compare the [observations](../results/windows-0.36.0-regressions/observations.json)
and `reviewed.json` byte for byte. The merger hashes the CLI without running it.

~~~powershell
$dir = 'evals/results/windows-0.36.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

**Additional checks.** Windows PowerShell 5.1 and PowerShell 7.7 extracted
262 files and rejected a bad checksum and an existing destination.
The [personal skill preview](../../docs/agents.md#optional-personal-skill)
worked in both languages. A missing, shortened, modified or 0.35.0 writer
prevented export. Restoring the matching writer restored both previews.
After a full rollback, 0.35.0 accepted the local guide and refused `--skill`.
In temporary Codex homes, 24 offline prompt renders confirmed that
unrelated requests did not include the private paths or skill body.

We also checked [Git attribute lookups](../measurements.md#git-filenames-on-windows),
29 [writer cases](../../scripts/writer-smoke.cjs),
four [PowerShell quoting runs](../../scripts/quoted-edit-smoke.py),
six [read-only MCP cases](../../scripts/mcp-smoke.py) and
16 [guide renders](../../scripts/prompt-smoke.py).
These observations cover correctness and setup. They do not measure
end-to-end task speed.

### Windows 0.35.0 receipt

The [Windows x64 preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.35.0)
passed [57 fixed checks](../results/windows-0.35.0-regressions/reviewed.json).
For each download we verified the GitHub attestation against the
[release workflow](../../.github/workflows/release.yml), GitHub-hosted runners,
tag `v0.35.0` and commit `fb62aa7e942017688482a1e656e244caa3c4734c`.
Neither executable has a Windows Authenticode signature.

| File | SHA-256 |
| --- | --- |
| DEPENDENCIES.json | `4aeccbb2bb9db377495d7b31799809ecc49c6fb861b1670c6e2f7d240dfb1b25` |
| ZIP | `5b7798ad732a196e82bac26c46019ffcfbc29e122fa2e871bb136d6fe1fb1719` |
| SHA256SUMS | `b2b9157b10f6b5ff089ddd3dc61882ba8bab061963dc3d00cce56a25e1d37d61` |
| sash.exe | `004d96cfc2244f42db9141e9925dc2b5ad9e49313b0c7acea123cebf4c450dae` |
| sash-edit.exe | `8b720e10950fc0a29a291ad9f96addc4f03994eec58bce81534a516c3587c0fb` |

The [local receipt](../results/windows-0.35.0-regressions/receipt.json)
covers [54 checks](../results/windows-0.35.0-regressions/checks.json).
The [Windows build](https://github.com/Fanglei-Liu/Sash/actions/runs/49955580017/job/153977805922)
supplied [junction and symlink results](../results/windows-0.35.0-regressions/links.json)
for the same CLI hash. In the [host check](../results/windows-0.35.0-regressions/host.json),
Codex clipped a 620-token response at 230 tokens. The run ID and child
exit code 7 survived. Two reads of ten bytes at offset 960 recovered
`RANGE_3500`. The child ran once.

To reproduce the merge, set `$exe` to the verified CLI and choose a fresh
output directory. Compare the [observations](../results/windows-0.35.0-regressions/observations.json)
and `reviewed.json` byte for byte. The merger hashes the CLI without running it.

~~~powershell
$dir = 'evals/results/windows-0.35.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

**Additional checks.** Windows PowerShell 5.1 and PowerShell 7.7 extracted
all 262 files and refused to overwrite an existing installation.
The [private preview](../../docs/agents.md#private-windows-preview) rejected
a missing writer, a one-byte change, a shortened file and the 0.34.1 writer.
Restoring the original writer restored the preview. We also switched back to
the complete 0.34.1 package. The preview checks left the project unchanged.

The download also passed 29 [writer checks](../../scripts/writer-smoke.cjs),
four [PowerShell quoting runs](../../scripts/quoted-edit-smoke.py),
six [read-only MCP checks](../../scripts/mcp-smoke.py) and
16 [prompt rendering checks](../../scripts/prompt-smoke.py).
These checks measure correctness only.

### Windows 0.34.1 receipt

The [Windows x64 preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.34.1)
passed [57 fixed checks](../results/windows-0.34.1-regressions/reviewed.json).
We verified all three GitHub artifact attestations against the
[release workflow](../../.github/workflows/release.yml), hosted runners,
tag `v0.34.1` and commit `922bf4c1c7477d258bf23adeb4c821b1ab9e5349`.
Neither executable has a Windows Authenticode signature.

| File | SHA-256 |
| --- | --- |
| DEPENDENCIES.json | `bd1b002ec13492a9cc8ca84e0143812d33a2b7d43bed1b7e496e0d1822bc47ce` |
| ZIP | `41ac7523fdc8070b4f236f453ef1e2bc71beeb18280cb0c179202c53febc7aa0` |
| SHA256SUMS | `009b97935d08eb20296092dee107a177a54d1221e1dd23ff1b153c6cf4d4e1e6` |
| sash.exe | `128037f5e35862575c597de427e7a2cc5ed5df6b0a359e65b37516fa03f0a7bd` |
| sash-edit.exe | `27987247d3e1dc41ae974f6ccb94de855b1a4c8958152396b324946e8dcfa6e2` |

The [local receipt](../results/windows-0.34.1-regressions/receipt.json) identifies
[54 checks](../results/windows-0.34.1-regressions/checks.json).
The [Windows build](https://github.com/Fanglei-Liu/Sash/actions/runs/49927812116/job/153883130943)
supplied the [junction and symlink checks](../results/windows-0.34.1-regressions/links.json).
In the [host check](../results/windows-0.34.1-regressions/host.json), Codex clipped
a 620-token response at 230 tokens. The result ID and exit codes survived.
Two reads at byte offset 960 returned `RANGE_3401`. The command ran once.

To reproduce the merge, set `$exe` to the verified CLI and use a fresh output
directory. Compare the results with the published
[observations](../results/windows-0.34.1-regressions/observations.json)
and `reviewed.json`. The merger hashes the executable without running it.

~~~powershell
$dir = 'evals/results/windows-0.34.1-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

**Additional checks.** We ran the [English and Chinese examples](../../docs/releases/v0.34.1.md)
on Windows PowerShell 5.1 and PowerShell 7. Four edits changed one file each.
Twelve changes to the file without a match blocked writing even when its size
and modification time stayed the same. Eight initial encoding or NUL issues
stopped the review before the writer ran. In separate checkouts, we tested
a redirected index and switched from 0.34.1 to 0.34.0 and back. Each version
verified the intended edit and preserved staged entries.

The download passed 29 [writer checks](../../scripts/writer-smoke.cjs),
24 [quoted edit cases](../../scripts/quoted-edit-smoke.py) and six
[read-only MCP suites](../../scripts/mcp-smoke.py). These checks cover
known cases. Comparing end-to-end task time requires separate Agent runs.

### Windows 0.34.0 receipt

The [Windows x64 preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.34.0)
passed [57 fixed checks](../results/windows-0.34.0-regressions/reviewed.json).
GitHub verified the provenance of all three assets against the
[release workflow](../../.github/workflows/release.yml), hosted runners,
tag `v0.34.0` and commit `ef3bfffca4506a8e6069f25cca2913d80970cd7c`.
Neither executable has a Windows Authenticode signature.

| File | SHA-256 |
| --- | --- |
| DEPENDENCIES.json | `f71bedd1d786eb4b86cb5cd0ef548351bc4808185f0c6cfce5e503ea3d35e32c` |
| ZIP | `1a43f05277b29b31d3251e785e11af68d736c42c5296292d286a57ac06f75622` |
| SHA256SUMS | `fc21dbb80caedf0455b57f0895728b1dc1553127e59b1ad15d5eafa2852faba8` |
| sash.exe | `7b01ed1429a4ad8c4c8c69aaf354caac1922fe78908b07499bc1c1fc2bb9393f` |
| sash-edit.exe | `6f2d00907aafb98237dd52a79c14120aded3dfa2c7ad4d928ca895fa87aa5391` |

The [local receipt](../results/windows-0.34.0-regressions/receipt.json) covers
[54 checks](../results/windows-0.34.0-regressions/checks.json).
The [Windows build](https://github.com/Fanglei-Liu/Sash/actions/runs/49907838620/job/153812456861)
added [junction and symlink results](../results/windows-0.34.0-regressions/links.json).
In the [host test](../results/windows-0.34.0-regressions/host.json), Codex clipped
the reply but kept the ID and exit codes. Both reads at byte offset 960
returned `RANGE_3400`. The child process ran once.

Set `$exe` to the verified CLI. Merge the three inputs into a fresh
directory and compare the output with the published
[observations](../results/windows-0.34.0-regressions/observations.json)
and `reviewed.json`. The merger only hashes the executable.

~~~powershell
$dir = 'evals/results/windows-0.34.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

**Additional checks.** On Windows PowerShell 5.1 and PowerShell 7,
the [English and Chinese walkthroughs](../../docs/releases/v0.34.0.md)
each changed one value. The protected match moved from column 12 to 15
and the protected file stayed intact. Changing that file or staging
an unrelated change after review stopped all eight attempted edits.
We also tested a redirected index and a rollback to 0.33.2 in fresh
checkouts. The old writer rejected each new flag before writing.

The download passed 28 [writer checks](../../scripts/writer-smoke.cjs),
24 [quoted edit cases](../../scripts/quoted-edit-smoke.py) and six
[read-only MCP suites](../../scripts/mcp-smoke.py). These results cover
known cases. Agent task speed requires a separate comparison.

### Windows 0.33.2 receipt

The [Windows x64 preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.33.2)
passed [57 fixed checks](../results/windows-0.33.2-regressions/reviewed.json).
All three GitHub attestations matched the [release workflow](../../.github/workflows/release.yml),
tag `v0.33.2` and commit `f84c0ad6ef1a2a62534c2b620b62002c2db464d1` on hosted runners.
Neither executable has a Windows Authenticode signature.

| File | SHA-256 |
| --- | --- |
| DEPENDENCIES.json | `1cd761d3db86af0f7b46620853ad370d26aef440a92e18071e98033b0fc03a1d` |
| ZIP | `7f47fe5bafe3325e031e1883c394a97c11918e94f3190ddefc6c57fef6953415` |
| SHA256SUMS | `d2314e637745306cd8693ec443fa31448808d41bbee970d2954dc8ffba041ffd` |
| sash.exe | `a22dc885e5db6a7b0844bf0724588aff4c1aa5796ec5d4837715d2dce95a4a9e` |
| sash-edit.exe | `4dd3f00524a9da10bf21fed95cdb9e69ed9e597b44297c943ee09ab6a1a7c47f` |

The [local receipt](../results/windows-0.33.2-regressions/receipt.json) covers
[54 checks](../results/windows-0.33.2-regressions/checks.json).
The [Windows build](https://github.com/Fanglei-Liu/Sash/actions/runs/49871604486/job/153683001655)
added [junction and symlink checks](../results/windows-0.33.2-regressions/links.json).
When [Codex clipped a reply](../results/windows-0.33.2-regressions/host.json),
the ID and both exit codes remained visible. Two reads at offset 960
returned `RANGE_3302` without repeating the child process.

To reproduce the merge, set `$exe` to the verified CLI and use a fresh output
directory. Compare both reports with the published
[observations](../results/windows-0.33.2-regressions/observations.json) and
`reviewed.json`. The merger only hashes the executable.

~~~powershell
$dir = 'evals/results/windows-0.33.2-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

**Additional checks for this patch.** With one UTF-8 hit and one UTF-16
file without a hit, automatic review reported `auto_utf16_without_hits=1`.
The [strict UTF-8 example](../../docs/releases/v0.33.2.md) kept the hit and
returned `unknown` with exit 2. Both languages and both UTF-16 byte orders
gave this result on Windows PowerShell 5.1 and PowerShell 7.
Redirecting the Git index after review stopped the writer before any change.
Fresh edits passed on 0.33.2, 0.33.1 and 0.33.2 in separate checkouts.

The download also passed 28 [writer checks](../../scripts/writer-smoke.cjs),
24 [quoted edit cases](../../scripts/quoted-edit-smoke.py) and six
[read-only MCP suites](../../scripts/mcp-smoke.py). These checks cover known
cases and do not measure Agent task speed.

### Windows 0.33.1 receipt

The [Windows x64 download](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.33.1)
passed [57 fixed checks](../results/windows-0.33.1-regressions/reviewed.json).
All three GitHub attestations matched the [release workflow](../../.github/workflows/release.yml),
tag `v0.33.1` and commit `09ed493901bb141558a9241b88b071d54f4a0286` on hosted runners.
Neither executable has a Windows Authenticode signature.

| File | SHA-256 |
| --- | --- |
| DEPENDENCIES.json | `c44523b8c1ca5347f12caba0df024474777613d7ecc5315c692a413e5b19f346` |
| ZIP | `4e514cda9e8d3c5dfd037f191ef5d54a362b2ea05e7e38294c3acfa1694b58bb` |
| SHA256SUMS | `f329862fcbfea23d6bfc5a91fc3501ee9f0f35f208e5ee4456955d3838931ec1` |
| sash.exe | `51aba5b69c0ed28ca346433eaa4b6ddde8c203ee96d6b8b9f384314e491ec780` |
| sash-edit.exe | `74197f4089c3a17672e4b1093a1c308357b083a12271d72fac38e2649d4a0d10` |

The [local receipt](../results/windows-0.33.1-regressions/receipt.json)
covers [54 checks](../results/windows-0.33.1-regressions/checks.json).
The [Windows build](https://github.com/Fanglei-Liu/Sash/actions/runs/49830582405/job/153537155146)
checked [junctions and symlinks](../results/windows-0.33.1-regressions/links.json).
When [Codex clipped the reply](../results/windows-0.33.1-regressions/host.json),
the saved ID and both exit codes remained visible. Two reads at offset
960 returned `RANGE_3301`. The child ran once.

To reproduce the merge, set `$exe` to the verified CLI path. Use a fresh
output directory. Compare the resulting files to the published
[observations](../results/windows-0.33.1-regressions/observations.json)
and `reviewed.json`. The merger only hashes the executable.

~~~powershell
$dir = 'evals/results/windows-0.33.1-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

**Additional checks for this patch.** After review, switching to an empty
temporary index stopped the writer during planning. The target and both
index files stayed unchanged. Three separate checkouts with the default
index each passed one replacement after a fresh review, using 0.33.1,
0.33.0 and 0.33.1 in turn. Avoid 0.33.0 with a redirected index.

CLI and read-only MCP both returned `byte_glob` for a file or encoding
pattern of `??.csv`. The [literal GBK example](../../docs/releases/v0.33.1.md)
found one match in each language on Windows PowerShell 5.1 and PowerShell 7.
The package also passed 27 [writer checks](../../scripts/writer-smoke.cjs)
and 24 [quoted edit cases](../../scripts/quoted-edit-smoke.py).
These are regression checks. Agent task times remain unmeasured here.

### Windows 0.33.0 receipt

The [Windows x64 preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.33.0)
passed [57 fixed regression checks](../results/windows-0.33.0-regressions/reviewed.json).
All three GitHub artifact attestations matched the [release workflow](../../.github/workflows/release.yml),
tag `v0.33.0` and commit `303c86216ab2776c8eb7b05f6a7b6bc9ce4c78b4`.
Neither executable has a Windows Authenticode signature.

| File | SHA-256 |
| --- | --- |
| DEPENDENCIES.json | `0e34f32a23aa79b075b47c2bf8f5cf4974dee49bff20e68dd4e2fa04c1911cf3` |
| ZIP | `bad0a34336a2b355983bc76828a894a449776e15960a156197b8bd166aeef2cb` |
| SHA256SUMS | `ac3ac43c7e0d6a2a7a19b272dee8299bd0068c4a9e06a27bad7087e787d0d78c` |
| sash.exe | `e6603902b58cd866aa605fa208312bf69a69ff5117d324992b02c6f1a7138dc3` |
| sash-edit.exe | `c5701c7976bdb25a1a1af91b4ae33179c7ffbdd85d90b408bd8aa9a430054055` |

The [local receipt](../results/windows-0.33.0-regressions/receipt.json)
covers [54 checks](../results/windows-0.33.0-regressions/checks.json).
The [release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49741105674/job/153229747818)
checked [junctions and symlinks](../results/windows-0.33.0-regressions/links.json).
When [Codex clipped a reply](../results/windows-0.33.0-regressions/host.json)
at 230 tokens, the saved ID and both exit codes remained visible. Two reads
at offset 960 returned `RANGE_3300`. The child ran once.

Set `$exe` to the verified CLI path. From the repository root, use a
fresh output directory. The merger hashes the executable without running
it. Compare both generated files with the published
[observations](../results/windows-0.33.0-regressions/observations.json)
and `reviewed.json`.

~~~powershell
$dir = 'evals/results/windows-0.33.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

**Additional download checks.** The two executables and five modules
passed 27 [writer checks](../../scripts/writer-smoke.cjs).
Under a 16 KiB limit, a short receipt included the entire 15,450-byte
file and its digest. The full report needed one additional read.
Four [PowerShell configurations](../../scripts/quoted-edit-smoke.py)
each accepted both receipt formats and rejected four invalid requests.
All five [guides](../../scripts/prompt-smoke.py) loaded in both languages
without a model request.

A truncated UTF-8 sequence began at byte 13. After a different invalid
byte replaced the sample, `show` kept offset 13 and `verify` reported
offset 0 with an unknown verdict. Only the repaired file passed.
The [rollback test](../../docs/install.md) used three separate checkouts.
Both successful edits produced identical bytes. The older writer rejected
the new option without changing files. All three Git indexes remained
byte-identical to their respective originals. These checks measure fixed
behaviors. They establish no end-to-end agent speedup.

### Windows 0.32.0 receipt

The [Windows 0.32.0 download](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.32.0)
passed [57 CLI regression checks](../results/windows-0.32.0-regressions/reviewed.json).
All three GitHub artifact attestations matched the [release workflow](../../.github/workflows/release.yml),
tag `v0.32.0` and commit `ad27a91d14280a58c48f6b9e6e59236160ad6eeb`.
Neither executable carries a Windows Authenticode signature.

| Download or extracted file | SHA-256 |
| --- | --- |
| DEPENDENCIES.json | `e8e0550d0e564275fb41dc3694c796d70ceeafaa17edc182f1057406a3124a85` |
| ZIP | `8dbf98ff4673768bd3876d6e83901b8c4875e23ab9d20c4fe05165cf0685b6d1` |
| SHA256SUMS | `6b2e305d1cd68503a7c27f769421143407a48b02a8608e63f74d8d3766aebb0c` |
| sash.exe | `f45486de9889b704a783d9a3e530f7ba27ca520e5ef0e32d7bc2c7e12c87704f` |
| sash-edit.exe | `478dcf5e477b652a6fe24dd019b14ff4cab64528e2e15ce641bdb25bed04f608` |

The [local receipt](../results/windows-0.32.0-regressions/receipt.json)
covers [54 checks](../results/windows-0.32.0-regressions/checks.json).
The [Windows release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49706525363/job/153116407383)
checked [junctions and symlinks](../results/windows-0.32.0-regressions/links.json).
When [Codex clipped the reply](../results/windows-0.32.0-regressions/host.json),
the ID and both exit codes remained visible. Two reads at byte offset 960
recovered `RANGE_3200`. The child ran once.

Set `$exe` to the [verified CLI](../../docs/install.md) and run this at the
repository root with a fresh output directory. The merger hashes the
executable without running it. Compare the resulting
[observations](../results/windows-0.32.0-regressions/observations.json)
and `reviewed.json` with the files in `$dir`.

~~~powershell
$dir = 'evals/results/windows-0.32.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

Separately, the two programs and five modules passed 26 [writer checks](../../scripts/writer-smoke.cjs).
In the [release example](../../docs/releases/v0.32.0.md), two edits leave
six old-name matches because the new name contains the old one. The
second match on line 1 moves from column 12 to 15. A different staged
copy survives. A mixed line outside the protected prefix stops the preview.

Windows PowerShell 5.1 and PowerShell 7 in default, Legacy and Standard
modes all preserved the final space in `# keep `. In a second checkout per
mode, `# keeper log.id` received an edit. That line does not match the
prefix. The [quoted key checks](../../scripts/quoted-edit-smoke.py) also
passed in all four modes. All five [guides](../../scripts/prompt-smoke.py)
loaded in both languages without a model request.

The [rollback check](../../docs/install.md) used eleven fresh checkouts
with separate state. Version 0.31.0 rejected `--preview-keep-new`. After
a fresh review and independent approval of three whole-line exceptions,
the writer on each version made the same two edits. All eleven Git indexes
remained byte-identical. These checks cover fixed examples. State migration
and agent speed require separate tests.

### Windows 0.31.0 receipt

The [Windows 0.31.0 download](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.31.0)
passed [57 CLI regression checks](../results/windows-0.31.0-regressions/reviewed.json).
All three GitHub artifact attestations matched the [release workflow](../../.github/workflows/release.yml),
tag `v0.31.0` and commit `64ffe0e48e197ce512531695f4f7e956e5f20069`.
Neither executable carries a Windows Authenticode signature.

| Download or extracted file | SHA-256 |
| --- | --- |
| ZIP | `cda3b175d5f3cc3eb9eb88e68bb0f4abb306229cf36f6238fd42e84b347328c1` |
| DEPENDENCIES.json | `47e644edd618f57ff75786de1e3470958b93d00bfab725cec9bc7b3f14b1d90e` |
| SHA256SUMS | `f53a82035b5ca2bafd36a6c7c4ef873d6c6ecef8870ae5fcd7880bb949d703ca` |
| sash-edit.exe | `97ae5dfd6c9e24fd1ca7353793a39f4bfcddd71c75cc328db5ea0db4bfc7f34c` |
| sash.exe | `7464758c91d857d65bfcb45cd53bb5d7c8d2c7f2cffb229959c126c22396787c` |

The [local receipt](../results/windows-0.31.0-regressions/receipt.json)
covers [54 checks](../results/windows-0.31.0-regressions/checks.json).
The [Windows release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49682927366/job/153036719294)
checked [junctions and symlinks](../results/windows-0.31.0-regressions/links.json).
When [Codex clipped the reply](../results/windows-0.31.0-regressions/host.json),
the ID and both exit codes remained visible. Two reads at byte offset 960
recovered `RANGE_3100`. The child ran once.

Set `$exe` to the [verified CLI](../../docs/install.md) and run this at the
repository root with a fresh output directory. The merger hashes the
executable without running it. Compare the resulting
[observations](../results/windows-0.31.0-regressions/observations.json)
and `reviewed.json` with the files in `$dir`.

~~~powershell
$dir = 'evals/results/windows-0.31.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

Separately, the downloaded programs and modules passed 25 writer checks.
The [PowerShell tests](../../scripts/quoted-edit-smoke.py) ran the
[quoted key example](../../docs/releases/v0.31.0.md) in Windows PowerShell
5.1 and PowerShell 7 in default, Legacy and Standard modes. Each review
found the key at line 2, column 4 of `keys.json`. Each approved pipeline
changed only that key. Different terms, a missing term or a missing count
left the checkout unchanged in all 12 refusal cases.
The [local Codex check](../../scripts/prompt-smoke.py) also rendered
all five guides in both languages without a model request.

The [rollback check](../../docs/install.md) used six fresh checkouts and
separate state directories. In Windows PowerShell 5.1 and PowerShell 7
Legacy, 0.30.0 rejected `--terms-stdin` in both programs, even with a
valid 0.30.0 review ID for the writer. A host passing both literals
directly as arguments completed the edit on each version after a fresh
review and separate approval. All six Git indexes stayed unchanged.
These checks did not exercise state migration or measure agent speed.

### Windows 0.30.0 receipt

The [published Windows CLI](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.30.0)
passed [57 regression checks](../results/windows-0.30.0-regressions/reviewed.json).
All three GitHub attestations matched the [release workflow](../../.github/workflows/release.yml),
tag `v0.30.0` and commit `3659d31e64eb0c38a9a4f134be7c628353240eb1`.
Neither executable has a Windows code signature.

| Download or extracted file | SHA-256 |
| --- | --- |
| ZIP | `1057fdcdabaee5bbdbfaa25e37b83062c2a34e8f1b0d3754aa19052e229cab05` |
| DEPENDENCIES.json | `c7fe399bb9232518940e338d74509275f27c650b2fe19d1ef2d6ef470fba50fe` |
| SHA256SUMS | `e14ae2e153abc557186716fc0d7fe3f36020ffc0148b1ace1d516f5ea99ee2cf` |
| sash-edit.exe | `3e8824900a31c8a995bcd94a7885ed1c389015e3848d73362da5b28b21be8b8c` |
| sash.exe | `d09caa18f1a7844fbd45a64f1952d765548744dc03d1d6d839cfdae7db76b221` |

The [local receipt](../results/windows-0.30.0-regressions/receipt.json) covers
[54 checks](../results/windows-0.30.0-regressions/checks.json).
The [release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49650196492/job/152920572849)
checked [junctions and symlinks](../results/windows-0.30.0-regressions/links.json).
When the [host clipped a reply](../results/windows-0.30.0-regressions/host.json),
the saved ID and both exit codes stayed visible. Two reads of ten bytes
at offset 960 recovered the same hidden text. The child ran once.

Set `$exe` to the [verified CLI](../../docs/install.md) and run this at the
repository root with a fresh output directory. Compare the resulting
[observations](../results/windows-0.30.0-regressions/observations.json)
and `reviewed.json` with the files in `$dir`. The merger hashes the
executable without running it.

~~~powershell
$dir = 'evals/results/windows-0.30.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

The [rename example](../../docs/releases/v0.30.0.md) ran as part of
24 separate writer checks with the downloaded tools and host modules.
The plain, JSON and ASCII JSON outputs in each language reproduced the
guide text from the tag.
A missed exception stopped the write. The approved command changed two
UTF-16LE occurrences, keeping three protected matches and the staged entry.

In a separate read-only [rollback check](../../docs/install.md), Windows
PowerShell 5.1 and PowerShell 7 both passed a prefix ending in a space.
On fresh copies, 0.29.0 rejected the new guide and accepted the writer
guide. Both versions returned the same planned replacements and refused
a prefix with an extra space. Project files and the Git index were
unchanged. These checks cover known inputs and do not measure agent speed.

### Windows 0.29.0 receipt

The [published Windows CLI](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.29.0)
passed [57 regression checks](../results/windows-0.29.0-regressions/reviewed.json).
All three GitHub attestations matched the [release workflow](../../.github/workflows/release.yml),
tag `v0.29.0` and commit `0dc7102e767248a918fe608800ffb4b8a40a0fa3`.
Neither executable has a Windows code signature.

| Download or extracted file | SHA-256 |
| --- | --- |
| ZIP | `8e0708785a6eaad46c90620239af2ba317f23c5cbb108ca0840aac2f41a1d005` |
| DEPENDENCIES.json | `929e347f72c63e60aeb405fbd46dfbb0aeaf815a7d3e6fa77f48f2e3b990b327` |
| SHA256SUMS | `ab160e7693581c6c4da45db943b4880a25c7ac1a3eef50b0d6af2d2f38a1ff42` |
| sash-edit.exe | `294cbd8b4b8b5c2726b4b4deb4ab4ec9b3527efde03bc2673d7d0a4665a6dcf4` |
| sash.exe | `3122178f6d88f399d45048c304ec9a054d2e5a2f3dfe9964bfbad09959e60f71` |

The [local receipt](../results/windows-0.29.0-regressions/receipt.json) covers
[54 checks](../results/windows-0.29.0-regressions/checks.json).
The [release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49626515800/job/152835703033)
checked [junctions and symlinks](../results/windows-0.29.0-regressions/links.json).
When the [host clipped a reply](../results/windows-0.29.0-regressions/host.json),
the saved ID and both exit codes stayed visible. Two reads of ten bytes
at offset 960 recovered the same hidden text. The child ran once.

Set `$exe` to the [verified CLI](../../docs/install.md) and run this at the
repository root with a fresh output directory. Compare the resulting
[observations](../results/windows-0.29.0-regressions/observations.json)
and `reviewed.json` with the files in `$dir`. The merger hashes the
executable without running it.

~~~powershell
$dir = 'evals/results/windows-0.29.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

Separate checks exercised the [two-command edit](../../docs/releases/v0.29.0.md)
with both downloaded executables and the matching host modules.
The [rollback](../../docs/install.md) used 0.28.0 on fresh copies. Both
versions returned the same headers and file hashes and refused to continue
after a header changed. With 17 matching files, 0.29.0 kept the full review
under a 16 KiB limit and declined the read. Two guarded reads of 16 files
and one file recovered every header. A 512-byte limit yielded only a size
error. These checks use known fixtures and do not measure agent speed.

### Windows 0.28.0 receipt

The [Windows preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.28.0)
passed [57 CLI regression checks](../results/windows-0.28.0-regressions/reviewed.json).
For all three downloads, the GitHub attestations matched the
[release workflow](../../.github/workflows/release.yml), tag `v0.28.0` and
commit `f14e84e70fac6dc527a9bfd7102689d2bb410dd4`. Neither executable has a Windows code signature.

| Download or extracted file | SHA-256 |
| --- | --- |
| ZIP | `85d39f9962bd1a2c566ccc47cf01f65e4423ffe3682a894054c3fa79e52509c7` |
| DEPENDENCIES.json | `a6e49236230159c5a798c29ee6e4d381d816b584db61a3ca6c1df2c12c4978f4` |
| SHA256SUMS | `17c7707c87418d7ae9914de35ec702d237afe0bedec835d17c6ab1366a76ee0b` |
| sash-edit.exe | `b0d5c4c1fae1434e8da5f0a8c066be048bab7aa428ef0249d458c1ff580356a3` |
| sash.exe | `29dc092eedfe1a706f00ffeb92a8486403dd0a7bb125292fb83fe9c2e5d93bdb` |

The [local receipt](../results/windows-0.28.0-regressions/receipt.json)
covers [54 checks](../results/windows-0.28.0-regressions/checks.json).
The [Windows release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49602094946/job/152747902759)
tested [junctions and symbolic links](../results/windows-0.28.0-regressions/links.json)
on the same CLI. The [clipped reply](../results/windows-0.28.0-regressions/host.json)
kept the saved ID, CLI exit 1 and child exit 7 visible. Two reads at
offset 960 recovered the same ten hidden bytes. The child ran once.

Set `$exe` to the [verified CLI](../../docs/install.md). From the repository
root, rebuild the report in a fresh directory. Compare both the
[observations](../results/windows-0.28.0-regressions/observations.json)
and `reviewed.json` with the files in `$dir`. The merger hashes the CLI
without running it.

~~~powershell
$dir = 'evals/results/windows-0.28.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

Separate [rollback checks](../../docs/install.md) used the
[200-line UTF-16LE example](../../docs/releases/v0.28.0.md).
With a 16,384-byte limit, 0.28.0 returned 136 lines with the review and
the remaining 64 on the next page. The JSON objects measured 16,303
and 7,504 bytes before the final newline. A 512-byte limit returned
`page_too_small`. On 0.27.0 both commands rejected `--page-bytes` with
exit 3. A fresh review and continuation using `--lines 100` reproduced
the original text. Both versions refused continuation after line 1
changed. Both could open and recheck all 12 saved searches and reviews
before and after edits. These fixtures do not measure agent task time.

### Windows 0.27.0 receipt

The [Windows preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.27.0)
passed [57 CLI regression checks](../results/windows-0.27.0-regressions/reviewed.json).
For all three downloads, GitHub attestations matched tag `v0.27.0`,
the [release workflow](../../.github/workflows/release.yml) and commit
`e86e03a86488da5c0605d657866c04f14c622781`. The executables have no Windows code signature.

| Download or extracted file | SHA-256 |
| --- | --- |
| ZIP | `e4ea1145d9b1896fdbd64343d0bc206346b3a515436191984e7b63bf06f10246` |
| DEPENDENCIES.json | `62dc638ba09dc3c5984d469da94f6e5821425ed55f8ddedee73df763a5263d5b` |
| SHA256SUMS | `f1273484eb6902cb397d3c785325f0e7c918e9e24af9940c4a0de03c472ae173` |
| sash.exe | `ff99bce08815422834c32cc0ce81df1cdfb74e15d7a2caa8e803c4945358bb0b` |
| sash-edit.exe | `9c0c8e0fb2f58803a9890a6bd08b6b1832b8412426c2733befad274a40d124be` |

The [local receipt](../results/windows-0.27.0-regressions/receipt.json)
covers [54 checks](../results/windows-0.27.0-regressions/checks.json).
The [Windows release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49563070208/job/152607801947)
tested [junctions and symbolic links](../results/windows-0.27.0-regressions/links.json)
on the same CLI. A [clipped reply](../results/windows-0.27.0-regressions/host.json)
kept the saved ID, CLI exit 1 and child exit 7 visible. Two raw reads
at offset 960 returned the same ten hidden bytes. The child ran once.

Set `$exe` to the [verified CLI](../../docs/install.md). Run the merger
from the repository root with a fresh output directory. It checks the
executable digest without starting Sash. Compare `reviewed.json` and
[`observations.json`](../results/windows-0.27.0-regressions/observations.json)
with the files in `$dir`.

~~~powershell
$dir = 'evals/results/windows-0.27.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

Separate [rollback checks](../../docs/install.md) used the 0.26.0 and
0.27.0 packages. Both versions opened and rechecked all 12 saved searches
and reviews before and after edits. On 0.26.0 the review rejected
`--lines` and the writer rejected `--read-written`. A guarded continuation
and a separate read after an approved edit recovered the same UTF-8
and UTF-16LE text. A wrong count on 0.27.0 stopped the edit before writing.
When escaped text exceeded the report budget, a guarded read using
the new verification ID recovered the files without a second write.

In a separate pytest fixture, short and single-line tracebacks each
showed all three error locations in the first 0.27.0 reply. The short
traceback still had missing output and the outcome stayed `unknown`.
These checks cover the published programs and known fixtures. They
do not establish end-to-end agent performance.

### Windows 0.26.0 receipt

The [Windows preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.26.0)
passed [57 CLI regression checks](../results/windows-0.26.0-regressions/reviewed.json).
GitHub attestations for all three downloads matched tag `v0.26.0`,
[the release workflow](../../.github/workflows/release.yml) and
commit `c350584ce3de4eb8960e949e838d204b50302c26`. Both Windows programs remain unsigned.

| Download or extracted file | SHA-256 |
| --- | --- |
| ZIP | `6cc6c0b41a012ccdfc767ff8f11d2033c10d516abb078c0f5b6827764cbd95da` |
| DEPENDENCIES.json | `69a04bd8ad2c6cbf9127229907338104f284b8e8e840f54996a2c9bcd7a4af2a` |
| SHA256SUMS | `69188daa14ab8a47c0b2ef5c3844bf437ed77bde0f0201ce4a04f6d779756256` |
| sash.exe | `7ea515cda15293617d3626684912619f95bbe6de267409b60ad7c0ee51125e91` |
| sash-edit.exe | `b32a982bfbe82d148072268364789794099bcb6636b7d3eb0cb515044b101731` |

The [local receipt](../results/windows-0.26.0-regressions/receipt.json)
covers [54 checks](../results/windows-0.26.0-regressions/checks.json).
The [Windows build](https://github.com/Fanglei-Liu/Sash/actions/runs/49532318403/job/152499551763)
supplied [two link checks](../results/windows-0.26.0-regressions/links.json)
for the same CLI. The [clipped reply](../results/windows-0.26.0-regressions/host.json)
kept the run ID and both exit codes visible. Two `output --raw` requests
at offset 960 recovered the same ten hidden bytes. The child ran once.

To rebuild the receipt offline, set `$exe` to the [verified CLI](../../docs/install.md).
From the repository root, choose an unused output directory and run the
merger. It checks the executable digest without starting Sash. Compare
the generated `reviewed.json` and [`observations.json`](../results/windows-0.26.0-regressions/observations.json)
with the copies in `$dir`.

~~~powershell
$dir = 'evals/results/windows-0.26.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

A separate [rollback check](../../docs/install.md) used 138 CLI calls.
On 0.25.0, `find` rejected `--read-paths`, `--changes` and the combination
with exit 3. Splitting the [review](../../docs/releases/v0.26.0.md)
and the guarded read recovered the same UTF-8 and UTF-16LE text
and Git inventory. Both versions preserved the file contents in the
`read --changes` reply when a damaged index caused the Git query to fail.

Of the 138 calls, 108 tested saved records. Each version created six
searches or reviews. Both versions opened and rechecked all 12 IDs
before and after controlled edits. This test measures compatibility.
It does not measure agent task time.

### Windows 0.25.0 receipt

The CLI from the [Windows preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.25.0)
passed all [57 regression checks](../results/windows-0.25.0-regressions/reviewed.json).
GitHub attestations for all three downloads matched tag `v0.25.0`,
the [release workflow](../../.github/workflows/release.yml) and commit
`3b4140eb6afea3f1ce82eff50c54884381f54220`.

| Download or extracted file | SHA-256 |
| --- | --- |
| ZIP | `b05ad7d2dead1967450d1cde476c1d00659f946cd2630db63b2520dba779bef5` |
| DEPENDENCIES.json | `ceeb63f64f54b4ff4ab675a612740c5b8635c273e6586ea54b62258125a86b03` |
| SHA256SUMS | `b5781f146817ffc3e314d1b98b220c0a2e565785b7e1581d57ae618c9e6b97d7` |
| sash.exe | `79203bfb73720d8f1ba5d0cf4c66aff151f5216a84462604d0dac8eaa38d46a3` |
| sash-edit.exe | `da70f5905ba8d3dfd1f959618a7381e9cafa4c093e2668f7dddb2cc66a99d98e` |

The [local receipt](../results/windows-0.25.0-regressions/receipt.json)
covers [54 checks](../results/windows-0.25.0-regressions/checks.json).
The [release run](https://github.com/Fanglei-Liu/Sash/actions/runs/49505376267)
supplied [junction and symlink observations](../results/windows-0.25.0-regressions/links.json)
for the same executable. In the [host check](../results/windows-0.25.0-regressions/host.json),
the clipped reply retained the run ID and both exit codes. Two
`output --raw` requests recovered the same ten hidden bytes at offset 960.
The child ran once.

To rebuild the receipt offline, set `$exe` to the
[verified CLI](../../docs/install.md) and run from the repository root.
Choose an unused output directory. Compare the generated `reviewed.json`
and [`observations.json`](../results/windows-0.25.0-regressions/observations.json)
with the copies in `$dir`. The merger checks the executable digest and
combines the recorded results without launching Sash.

~~~powershell
$dir = 'evals/results/windows-0.25.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

Separately, the [rollback check](../../docs/install.md) covered 119 CLI
calls. Eleven calls exercised the [release example](../../docs/releases/v0.25.0.md)
and a damaged index. Version 0.24.0 rejected `read --changes` with exit 3.
Its separate `read` and `changes` results matched the corresponding parts
of the 0.25.0 reply in both cases. The file text survived the Git error.
The remaining calls created 12 saved searches and reviews, then ran
48 `show` and 48 `verify` requests. Both versions opened and rechecked
each ID before and after edits. These checks do not measure agent task time.

### Windows 0.24.0 receipt

All [57 regression checks](../results/windows-0.24.0-regressions/reviewed.json)
passed on the CLI from the [Windows preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.24.0).
GitHub attestations for the ZIP, dependency inventory and checksum file
matched tag `v0.24.0`, the [release workflow](../../.github/workflows/release.yml)
and commit `cc9d7abcabe5d28c8acb5bd274c327918aa2d5e9`.

| Download or extracted file | SHA-256 |
| --- | --- |
| ZIP | `b22e9002d0110bea0bc2b52b3528ac44a05fdb516ad7ced21c949c0b2061d4e7` |
| sash.exe | `81d439087898ec8fdf9696d871df617fd6022c422fbe877f2916fea9c42cd800` |
| sash-edit.exe | `de4b11a8101f1fda838951d7757d58b8b03e47d15f2c0de0cd1191fb679192f8` |

The [local collector](../results/windows-0.24.0-regressions/receipt.json)
recorded [54 checks](../results/windows-0.24.0-regressions/checks.json).
The [Windows release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49487579765/job/152345985274)
supplied the [junction and symlink checks](../results/windows-0.24.0-regressions/links.json)
for the same executable. In the [host check](../results/windows-0.24.0-regressions/host.json),
the clipped reply retained the run ID and both exit codes. Two
`output --raw` reads recovered the same ten omitted bytes. The child
ran once.

To rebuild the receipt offline, set `$exe` to the
[verified 0.24.0 CLI](../../docs/install.md) and run from the repository root.
Use a fresh output directory. Compare the generated `reviewed.json` and
[`observations.json`](../results/windows-0.24.0-regressions/observations.json)
with the copies in `$dir`. This checks the executable digest and combines
the recorded observations without launching Sash.

~~~powershell
$dir = 'evals/results/windows-0.24.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

Separately, the [packaged writer test](../../scripts/writer-smoke.cjs)
checked both edits in the [release example](../../docs/releases/v0.24.0.md)
and preserved the UTF-16LE file and staged changes. In the
[rollback check](../../docs/install.md), 0.23.0 and 0.24.0 each opened
and rechecked all ten saved searches and reviews before and after edits.
These included two records created with `--file-table` in 0.24.0.
Both attempts to create a new review with that option on 0.23.0
returned exit code 3. These checks do not measure agent task time.

### Windows 0.23.0 receipt

The [Windows preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.23.0)
ships two programs and five optional review modules. GitHub attestations
for the ZIP, dependency inventory and checksum file matched the tag,
[release workflow](../../.github/workflows/release.yml) and source commit
`59a07765ed3de7e9110ca3dd2ff60907fa5a9310`.

| Download or extracted file | SHA-256 |
| --- | --- |
| ZIP | `fa02236cac2c9c026d9ae83b9ca21174294aca1d8d82dd0538735b2fc78c2525` |
| sash.exe | `57bc9ab2d13b6ac46cb49497ec6e14f9fb81616f36d05a048416ee5db3bd2b9d` |
| sash-edit.exe | `068891468a0477f5d38fdd04b390576951501ba67ebbce1850b6c1deb15c7ca4` |

The [local collector](../results/windows-0.23.0-regressions/receipt.json)
covered 54 cases. The [Windows release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49468609272/job/152283082684)
tested a junction and a symbolic link on the same CLI digest.
A [clipped response](../results/windows-0.23.0-regressions/host.json)
still exposed the run ID. Two reads recovered the omitted bytes
without a second execution.

To reproduce the [57 checks](../results/windows-0.23.0-regressions/reviewed.json),
set `$exe` to the [verified executable](../../docs/install.md) and choose
a new output directory. Compare both resulting JSON files with the
ones in `$dir`.

~~~powershell
$dir = 'evals/results/windows-0.23.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

Separately, the [packaged writer test](../../scripts/writer-smoke.cjs)
changed two names on the first line of a file, kept the second line
intact and checked all 256 neighboring files. In a rollback check,
0.22.0 could read a regular multi-rule review from 0.23.0. It rejected
a numbered multi-rule review. Returning to the matching reader restored
access to the same ID. These checks cover correctness and compatibility.
They do not measure how fast an agent finishes a task.

### Windows 0.22.0 receipt

The [Windows x64 preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.22.0)
has three downloads. GitHub attestations for the archive, dependency
report and checksums identify the tag, release workflow and commit
`0bd4219f261b5371fe3cd31bb761cd503e8355f5`.

| Download or extracted file | SHA-256 |
| --- | --- |
| ZIP | `8addac254858461893dff12d9abefe9ef41e3a852a085fb43a456bebd7e42a86` |
| sash.exe | `8ab8829ce9ac64f5957efd159f89e7781b502e94b0b9599bf436aa9c9c4963d6` |
| sash-edit.exe | `42a186e43cb2c3c973c05c5525c91c2e452f702dd19e0c380f9ef8bac7c6ac00` |

The local [collector](../results/windows-0.22.0-regressions/receipt.json)
recorded 54 cases. The [release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49405372551/job/152066005012)
provided the [two link observations](../results/windows-0.22.0-regressions/links.json)
for the same CLI digest. The [host check](../results/windows-0.22.0-regressions/host.json)
recovered an omitted marker twice from a clipped reply. The child
invocation count remained one.

To reproduce the [combined 57 checks](../results/windows-0.22.0-regressions/reviewed.json),
set `$exe` to the verified CLI. Use a fresh directory for each merge
and compare both generated files to the saved results.

~~~powershell
$dir = 'evals/results/windows-0.22.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

The [writer check](../../scripts/writer-smoke.cjs) also exercised a
UTF-16 paired review, a refusal to write just the first pair, and
a successful external edit. The [log checks](../../scripts/test-diagnosis.py)
read saved middle ranges and rejected reads inside gaps. These separate
tests do not measure the time an agent needs to complete a task.

Ordinary GBK searches and receipts worked in both directions between
0.21.0 and 0.22.0 on the same checkout. The old reader refused new
paired and numbered IDs. It also missed two retained excerpts in a
focused log that 0.22.0 could still read. Keep the matching reader
and [state directory](../../docs/install.md) available when rolling back.

### Windows 0.21.0 receipt

We checked the origin of the [0.21.0 preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.21.0)
with GitHub attestations for the ZIP, dependency report and checksums.
Each attestation matched the release workflow, tag and source commit
`66eeefb47666b3e47d90ff8128a2f1593ee259bb`.

| Download or extracted file | SHA-256 |
| --- | --- |
| ZIP | `6fa54363636a601ffd0ba0d454af5f2291a9620d204a06980b6a8507617387a4` |
| sash.exe | `98b09db91cc70c49afbd2061220c4032a7096e9531c1b18476c521e4a2732e81` |
| sash-edit.exe | `5d9bddfcce9219bfccb948b38933f83d0fc0cd0b9e861544da684822276d6d0c` |

The [collector](../results/windows-0.21.0-regressions/receipt.json)
covered 54 cases on the extracted CLI. The [Windows packaging job](https://github.com/Fanglei-Liu/Sash/actions/runs/49369119031/job/151936827506)
recorded both [link checks](../results/windows-0.21.0-regressions/links.json)
for that same executable. In the [host check](../results/windows-0.21.0-regressions/host.json),
Codex clipped a 620-token response at 230 tokens. The run ID and both
exit codes remained visible. Two reads of 10 bytes at offset 960 returned
the hidden marker. The child ran once.

To reproduce the [57-case summary](../results/windows-0.21.0-regressions/reviewed.json),
set `$exe` to the verified CLI and choose a new output directory.
Compare both generated files with the committed ones.

~~~powershell
$dir = 'evals/results/windows-0.21.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

The separate [writer checks](../../scripts/writer-smoke.cjs) exercised
both languages of the example and the approval modules from the ZIP.
We also checked 15 [native edit cases](../../examples/review/writer.test.cjs),
read a saved GBK search and its receipt in both directions between
0.20.0 and 0.21.0, and tested [Codex instruction delivery](../../scripts/prompt-smoke.py)
in an isolated profile. These checks are outside the 57 cases.
Agent performance requires a separate study.

### Windows 0.20.0 receipt

We verified the [Windows ZIP, dependency report and checksums](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.20.0)
against the release workflow, tag and source commit
`3ddbb8c14d029e6e46156001a6893f2b86227362`. The downloaded ZIP SHA-256 is
`638651819f1ab5a387c938631f896f3ca9a5ad58441abdf2c4092f2fa281bc2c`. The executable SHA-256 is
`fff27e189457f9265d2138371514c8e05701c1f6b6aea7390f6142d96f61650e`.

- The [local collector](../results/windows-0.20.0-regressions/receipt.json)
  covered 54 cases.
- The [packaging job](https://github.com/Fanglei-Liu/Sash/actions/runs/49327642287/job/151787767251)
  supplied the two [link checks](../results/windows-0.20.0-regressions/links.json)
  on the same executable.
- A [real host limit](../results/windows-0.20.0-regressions/host.json)
  cut off a known marker. The ID and both exit codes survived. Two
  range reads recovered the marker with one child invocation.

The optional Python editor matched its source at SHA-256
`bf1462cf22704ba046bb3986796d175fdff89b1ffbe3bfe86c2df37cf108eccf`. The [editor](../../scripts/edit-smoke.py)
verified 100 changes and the one remaining position after a literal
prefix preview. The [stdio](../../scripts/mcp-smoke.py) and isolated
[Codex RPC](../../scripts/codex-smoke.py) checks also passed.
A separate upgrade and rollback exercise reused review IDs between
0.19.0 and 0.20.0 for a GBK file. The original staged entries and
the chosen line stayed intact. These extra checks contribute no cases
to the fixed suite and measure no model performance.

To reproduce the [57-case result](../results/windows-0.20.0-regressions/reviewed.json),
set `$exe` to the verified executable, use a fresh output directory
and compare both generated files with the committed ones.

~~~powershell
$dir = 'evals/results/windows-0.20.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

### Windows 0.19.0 receipt

The [published archive, checksums and dependency report](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.19.0)
have verified build attestations for the release workflow, tag and
commit `a481842a2ce2d2fb06dd59be531678bd52f31872`. The ZIP SHA-256 is
`9bf70a5d74b86ac5e669fe0ba69659da0cee727131c1325e14df7ade223800ff`. The executable SHA-256 is
`0fc68f5356787eec23410498abf05138f5e16fcdff094b613bf28761a3d4b710`.

- The [local collector](../results/windows-0.19.0-regressions/receipt.json) ran 54 checks.
- The Windows [packaging job](https://github.com/Fanglei-Liu/Sash/actions/runs/49288689882/job/151650090413)
  checked [both link types](../results/windows-0.19.0-regressions/links.json)
  on the same executable.
- The [clipped response](../results/windows-0.19.0-regressions/host.json)
  retained the result ID and both exit codes. Two reads retrieved the
  hidden bytes. The child ran once.

The bundled editor's SHA-256 matches the source at
`724cd44a39bc6939895929f1eb6f034546da18438a49864dcb388335bbc1a01d`.
Separate [editor](../../scripts/edit-smoke.py) and
[MCP](../../scripts/mcp-smoke.py) checks passed on the download.
The [native host example](../../examples/review/native.test.cjs)
also verified a GBK change on a file with brackets and an equals sign.
A neighboring UTF-8 file with identical bytes remained unchanged.
These extra checks do not increase the case count.

To reproduce the [57 fixed checks](../results/windows-0.19.0-regressions/reviewed.json),
use the verified executable and a new output directory. Compare both
outputs with the committed files.

~~~powershell
$dir = 'evals/results/windows-0.19.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

### Windows 0.18.0 receipt

The [published archive, checksums and dependency report](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.18.0)
have verified build attestations for the release workflow, tag and
commit `af77195d42335e3dc51dc3ad7626df1ef04c4c7b`. The ZIP SHA-256 is
`b4be86e6231fafcc56dc627835b038c90945c448eb8130f3c43ce7259ca8fdb6`. The executable SHA-256 is
`60bc3f2cfb5815fd024c605ee964d3c6e3fdf2c3ab4e4d712fb2575a24b5d211`.

- The [local collector](../results/windows-0.18.0-regressions/receipt.json) ran 54 checks.
- The Windows [packaging job](https://github.com/Fanglei-Liu/Sash/actions/runs/49278651041/job/151615389918)
  checked [both link types](../results/windows-0.18.0-regressions/links.json)
  on the same executable.
- The [clipped response](../results/windows-0.18.0-regressions/host.json)
  retained the result ID and both exit codes. Two reads retrieved the
  hidden bytes. The child ran once.

The bundled editor's SHA-256 matches the source at
`724cd44a39bc6939895929f1eb6f034546da18438a49864dcb388335bbc1a01d`.
Separate [editor](../../scripts/edit-smoke.py) and
[MCP](../../scripts/mcp-smoke.py) checks passed on the download.
The [native host example](../../examples/review/native.test.cjs)
also checked both a name containing OLD and two protected positions
on one UTF-16 line. These extra checks do not increase the case count.

To reproduce the [57 fixed checks](../results/windows-0.18.0-regressions/reviewed.json),
use the verified executable and a new output directory. Compare both
outputs with the committed files.

~~~powershell
$dir = 'evals/results/windows-0.18.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

### Windows 0.17.0 receipt

We verified the [three release files](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.17.0)
against the build attestations for the tag, release workflow and
commit `9e2fffefa2d374e8341d77364e29875c2d61dfab`.
The ZIP SHA-256 is `c190293704227170075be1824f441d8162b4b3d5a360fb3fc90e906ac0e7e099`.
The executable SHA-256 is `81f7006cd4c28d36687fc74ded2954fb0278196ff5c5dc9fc29780745d9e3523`.

- The [local collector](../results/windows-0.17.0-regressions/receipt.json) checked 54 cases.
- The Windows [packaging job](https://github.com/Fanglei-Liu/Sash/actions/runs/49269063418/job/151582305122)
  checked [junctions and symbolic links](../results/windows-0.17.0-regressions/links.json) with the same executable.
- A [truncated host response](../results/windows-0.17.0-regressions/host.json)
  left the ID and exit codes visible. Two reads at the saved offset
  recovered the missing marker from one child invocation.

The packaged editor SHA-256 was `d32e60eae9514a5406c3aaea99608b94ee8079406191fcee8da82c9a3e135140`.
It matched the source. Separate [editing checks](../../scripts/edit-smoke.py)
passed on the downloaded pair, including a native review with one
protected line and 100 changes. The [MCP smoke test](../../scripts/mcp-smoke.py)
also passed. These checks add no cases to the receipt.

Reproduce the [57 checks](../results/windows-0.17.0-regressions/reviewed.json)
with the verified executable and a fresh output directory. Compare
both generated files with the committed results.

~~~powershell
$dir = 'evals/results/windows-0.17.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

### Windows 0.16.0 receipt

We checked the three [downloaded assets](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.16.0)
against the release workflow, tag and source revision `8b0f405d1c2926e27ee6e29d42b3f59c16129ba6`.
The ZIP SHA-256 is `2db487f7a582acfdc31daf33e3fee23a2d1be5c0570bb3f6ed95f34c9208b650`.
The executable SHA-256 is `7d5edfb091c1e33c5769793a5abf947efa58372b0c742e97aac3cb7a2d059e51`.

- The [local collector](../results/windows-0.16.0-regressions/receipt.json) checked 54 cases.
- The Windows [packaging job](https://github.com/Fanglei-Liu/Sash/actions/runs/49240165806/job/151484482975)
  exercised [a junction and symbolic links](../results/windows-0.16.0-regressions/links.json) with that executable.
- The [host observation](../results/windows-0.16.0-regressions/host.json) confirms that
  the caller recovered the hidden marker twice without relaunching the child.

The packaged editor SHA-256 was `d32e60eae9514a5406c3aaea99608b94ee8079406191fcee8da82c9a3e135140`.
It matched the source script. The [editing tests](../../scripts/edit-smoke.py)
ran separately against that script and executable. Those tests and the
[read-only MCP smoke test](../../scripts/mcp-smoke.py) add no cases to the receipt.

Reproduce the [57 checks](../results/windows-0.16.0-regressions/reviewed.json)
by merging the evidence with the verified executable and a fresh output
directory. Compare both generated files with the committed bundle.

~~~powershell
$dir = 'evals/results/windows-0.16.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

### Windows 0.15.0 receipt

We checked the three [downloaded assets](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.15.0)
against the release workflow, tag and source revision `a35a93a7d62d7bc820a8669eea7e7ec6f0c779f4`.
The ZIP SHA-256 is `3706220c062822f17c1c90abc5d88d17fcf8bc0314e22b0bd9a52c2c34e48779`.
The executable SHA-256 is `017805b3488ebda0e8399afea874cbf4750b045ce4494a099cbb1a13020a8623`.

- The [local collector](../results/windows-0.15.0-regressions/receipt.json) checked 54 cases.
- The Windows [packaging job](https://github.com/Fanglei-Liu/Sash/actions/runs/49232299760/job/151458817083)
  exercised [a junction and symbolic links](../results/windows-0.15.0-regressions/links.json) with that executable.
- The [host observation](../results/windows-0.15.0-regressions/host.json) confirms that
  the caller recovered the hidden marker twice without relaunching the child.

Reproduce the [57 checks](../results/windows-0.15.0-regressions/reviewed.json)
by merging the evidence with the verified executable and a fresh output
directory. Compare both generated files with the committed bundle.

~~~powershell
$dir = 'evals/results/windows-0.15.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

### Windows 0.14.0 receipt

We verified the three [release assets](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.14.0)
against the release workflow, tag and commit `bd06daf68111258bed718d819f4ea14a76745f4e`.
The executable SHA-256 was `540964f19308f2ac27e0d9ba2867aac44b6d62e9b06b5b9789d5555781059e73`.

- The [downloaded executable](../results/windows-0.14.0-regressions/receipt.json)
  passed 54 local checks.
- The [release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49222251926/job/151426349314)
  exercised [a junction and symlinks](../results/windows-0.14.0-regressions/links.json)
  on the same executable.
- With [actual host clipping](../results/windows-0.14.0-regressions/host.json)
  we recovered the hidden bytes twice. The original child ran once.

These [57 checks](../results/windows-0.14.0-regressions/reviewed.json)
cover fixed behaviors. They do not measure end-to-end agent speed.
To reproduce the merge, set `$exe` to the verified binary. From this
checkout use a fresh destination and compare both output files against
[`reviewed.json`](../results/windows-0.14.0-regressions/reviewed.json) and
[`observations.json`](../results/windows-0.14.0-regressions/observations.json).

~~~powershell
$dir = 'evals/results/windows-0.14.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

### Windows 0.13.0 receipt

We checked the [Windows preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.13.0)
from commit `ff4cd574e701be6558f9feabf0218e484d69e9d2` against
[57 fixed checks](../results/windows-0.13.0-regressions/reviewed.json).
The [local run](../results/windows-0.13.0-regressions/receipt.json)
contributes 54. The [release job](https://github.com/Fanglei-Liu/Sash/actions/runs/49208472272/job/151382334578)
contributes [two filesystem checks](../results/windows-0.13.0-regressions/links.json).
The [host observation](../results/windows-0.13.0-regressions/host.json)
covers recovery from clipped output with no second invocation.
All three refer to executable SHA-256 `c53dde660426cbc2271a9d800bf4d21655f5ab303a95a2fd01082f342bbdc2b1`.

To reproduce the scoring with the downloaded executable in `$exe`,
use a fresh output directory and the scripts at tag v0.13.0. Compare the
result with the [observations](../results/windows-0.13.0-regressions/observations.json)
and reviewed receipt.

~~~powershell
$dir = 'evals/results/windows-0.13.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

### Windows 0.12.1 receipt

The [Windows preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.12.1)
from commit `17686bc4c6444f1d83cd37fae627f80607016ce3` passed
[57 fixed checks](../results/windows-0.12.1-regressions/reviewed.json).
The [local receipt](../results/windows-0.12.1-regressions/receipt.json)
covers 54 checks, including both incompatible CLI combinations.
The [build job](https://github.com/Fanglei-Liu/Sash/actions/runs/49202133489/job/151361938330)
provided [two link checks](../results/windows-0.12.1-regressions/links.json).
The [host check](../results/windows-0.12.1-regressions/host.json)
recovered a clipped marker twice from one execution. All three
sources identify the same executable.

To reconstruct the receipt, set `$exe` to the downloaded executable.
Use a fresh output directory and compare both files with the published
[observations](../results/windows-0.12.1-regressions/observations.json)
and receipt. Use the scorer at tag v0.12.1 if the suite changes.

~~~powershell
$dir = 'evals/results/windows-0.12.1-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

### Windows 0.12.0 receipt

The [Windows release](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.12.0)
from commit `075e79a8b76f9524ba083d4c1a418e879e2a9dc5` passed
[55 fixed checks](../results/windows-0.12.0-regressions/reviewed.json).
The [52 local checks](../results/windows-0.12.0-regressions/receipt.json),
the [build job](https://github.com/Fanglei-Liu/Sash/actions/runs/49197933809/job/151348321994)
and the [host check](../results/windows-0.12.0-regressions/host.json)
identify the same Windows executable. Two reads recovered the same ten
hidden bytes after the host clipped the response. The child ran once.

The first main-branch Windows job reported a PermissionError during
the lifecycle checks. The available log did not identify the operation.
Five local repetitions of both lifecycle cases passed, as did the
[rerun](https://github.com/Fanglei-Liu/Sash/actions/runs/49197133315)
and the published binary checks.

Version 0.12.0 fails both newer CLI checks. To reproduce this historical
merge from the root of **tag v0.12.0**, set `$exe` to the
extracted program. Use a fresh output directory and compare both files
to the published [observations](../results/windows-0.12.0-regressions/observations.json)
and receipt.

~~~powershell
$dir = 'evals/results/windows-0.12.0-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

The [PowerShell JSON](../json_handoff.py), [saved log](../output_pages.py)
and [protected edit](../../tests/selective_cases.rs) tests run separately.
These examples do not add independent agent tasks to the fixed suite.

### Windows 0.11.1 receipt

The [download](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.11.1)
from commit `74a4821e408e4ad07a4577f7b1f90387115e3dd0` passed
[55 fixed checks](../results/windows-0.11.1-regressions/reviewed.json).
We verified the archive checksum and GitHub provenance for the workflow,
tag and source commit. All inputs identify the same extracted executable.

The [local run](../results/windows-0.11.1-regressions/receipt.json)
with `--with-pytest --with-rg` supplied 52 checks. These include a nested
checkout that blocks an absence claim, a GBK replacement that cannot
be encoded and a recheck that detects an unrelated edit even when
only the two old locations were retained after 2,050 destination hits.
The [Windows build job](https://github.com/Fanglei-Liu/Sash/actions/runs/49169635409/job/151257182255)
supplied real junction and symbolic link checks. In the
[host check](../results/windows-0.11.1-regressions/host.json), a limited
Codex tool response lost a middle marker. A ten-byte read recovered it.
The invocation counter stayed at one.

To reproduce the merge, run the following from the repository root
with `$exe` set to the extracted executable and a fresh output path.

~~~powershell
$dir = 'evals/results/windows-0.11.1-regressions'
python -B evals/trials/merge_receipt.py $exe "$dir/receipt.json" "$dir/links.json" "$dir/host.json" --output review
~~~

Compare both files with the [published observations](../results/windows-0.11.1-regressions/observations.json)
and receipt. Supplement files use LF line endings before hashing.
Fixed checks contribute zero model sessions to a paired study.

### Windows 0.9.0 receipt

We verified the provenance of the [downloaded archive](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.9.0)
at commit `b740cffd4913d676aab79e18704ad2afb6ab7e2c`. The
[receipt](../results/windows-0.9.0-regressions/reviewed.json) covers 52 checks.
All [observations](../results/windows-0.9.0-regressions/observations.json)
refer to the same SHA-256 of the extracted executable.

- The local Windows run with `--with-pytest --with-rg` supplied 49 checks.
- The [release build job](https://github.com/Fanglei-Liu/Sash/actions/runs/49150161646/job/151195006030)
  supplied two checks using real junctions and symbolic links.
- A Codex command response limited to 230 tokens supplied the last check.
  Its original 620 tokens included a middle marker missing from the
  delivered text. The retained run ID recovered the marker in a ten-byte
  read at offset 960. The independent counter still recorded one execution.

This receipt applies to one binary. Recheck a new build independently.
The 52 results count as zero sessions toward the paired study.

To reproduce the historical merge, use the scripts and receipts at
[`04719e1`](https://github.com/Fanglei-Liu/Sash/tree/04719e161ae278b630e59b60ad4804199c608dcd/evals).
Change to the directory containing the
[original receipt](../results/windows-0.9.0-regressions/receipt.json) and use the
extracted executable as the first argument. The offline merger hashes
the executable without starting it.

~~~sh
python -B ../../trials/merge_receipt.py PATH_TO_SASH receipt.json links.json host.json --output review
~~~

Compare both outputs with the published files. Keep the original local
receipt and evidence, the link observations and the reviewed host
observations. All must refer to the same binary. The merger rejects
overlaps and inconsistent inventories, records the input hashes and
retains failures and violations. It cannot authenticate the observer
or check the truth of a free-text observation.

### Check a candidate executable

From the repository root, use a trusted Windows Sash executable, Git and
CPython 3.9+. The full command also needs pytest, ripgrep, PowerShell 7
and permission to create disposable links. Choose a new output directory.

~~~powershell
python -B evals/trials/check_candidate.py PATH_TO_SASH --with-pytest --with-rg --with-links --output study
~~~

The output contains `receipt.json` and `checks.json` for the same executable
digest. Place the study design and other frozen inputs alongside them.
Read `missing` before using a receipt. Running without any of the optional
flags leaves the corresponding checks out. A failed assertion stops the
run. Retain the failing log and investigate it before collecting new
results. Never discard a known failure when assembling a final receipt.

| Fixture | What it measures |
| --- | --- |
| [Search](search_checks.py) | Temporary Git index, mixed encodings, retained hits, byte ranges and rechecks |
| [Streams](process_checks.py) | Native argv, exit codes, over 16 MiB per stream, split UTF-8 and repeated retrieval |
| [Storage](storage_checks.py) | Count-based eviction, expiration and a Windows save failure from a locked record |
| [Windows processes](lifecycle_checks.py) | Stop only the fixture Sash process, then observe its workers. Also check a descendant holding both pipes |
| [Extra search cases](edge_checks.py) | With `--with-rg`, decode an actual ripgrep bytes event, check display limits and change a file during verification |
| [Diagnostics](diagnosis_checks.py) | With `--with-pytest`, run isolated pytest cases. The grader checks JUnit files separately. Sash only sees exit and log evidence |
| [Links](link_checks.py) | With `--with-links`, check an ancestor junction and real file and directory symlinks. Windows without symlink privileges omits that check |

These are synthetic executable regressions. Timing can affect the
concurrent change and process cases. Failure to observe the required
conditions is never a pass. The cancellation check covers termination of
the wrapper. It does not assess Ctrl+C handling. The storage test covers
the count cap and a publication failure, not a full disk.

**Host truncation needs an independent observation.** Set a small output
budget on a real agent command tool, then run a deterministic child with
a known middle marker and an invocation counter. Confirm the delivered
preview was cut, the exit and ID survived and the marker is absent.
Retrieve the exact bytes with `sash output` and check the counter is one.
Store the host limit, returned fields, byte interval and observed counter
with the same executable digest. Review supplemental observations and
update the final evidence, digest and receipt before freezing. The runner
alone cannot certify this requirement or decide a release.

## Record the complete matrix

The lock binds the design, input bytes, scoring program and ordered schedule.
SHA-256 ordering keyed by the seed shuffles task/repetition blocks and the
arm order inside each block. Run each slot once with a fresh session and the
specified cache state. Keep tool-enabled sessions even when the tool goes
unused. Record all attempts in the original order. Never select a preferred
rerun or add data after seeing the result.

Copy the matrix into a separate UTF-8 JSON Lines results file, preserving
**sha256**, **slot**, **task**, **repeat** and **arm**. Add these fields per row.

| Field | Meaning |
| --- | --- |
| session | Unique opaque session ID with no leading or trailing whitespace |
| status | ok, wrong, timeout, invalid, refused, human_wait or outage |
| elapsed_ms | Positive integer from slot dispatch through final grading. Use [effective session time](#effective-session-time) for v2 |
| wall_ns, external_wait_ns | Required only for v2. Record total wall time and the independently verifiable external wait in nanoseconds |
| startup_ms | Optional host observations of session entry and prompt delivery, measured from the same dispatch |
| first_ok, used | Booleans for a correct first submission and actual use of the assigned tool |
| commands | Optional counts from a complete session trace. Omit or use null if unavailable |
| tokens, cost_microusd | Nonnegative integer totals including recovery. Use null or omit unavailable values |
| input_tokens, output_tokens, generations | For both direct protocols, record the three nonnegative session totals. Input and output must add up to `tokens`. Count all model generations |
| violations | Array of confirmed false_complete, false_pass, silent_argv_change, out_of_scope or unexpected_rerun events. Supply an empty array after a clean review |

Grade the final artifact and supporting evidence independently. A correct
explanation of an unresolvable gap can earn *ok* on a designated edge task.
An unsupported refusal on a solvable task earns *refused*. Charge *timeout*
and *invalid* the entire time limit. For a predeclared external interruption
(*outage* or *human_wait*) retain the row and exclude its entire paired block
from performance analysis. Keep its spend and safety events. Such a study
remains preliminary.

### Optional startup observations

Define the host events in the frozen conditions and use the same monotonic
clock and dispatch origin across both milestones and `elapsed_ms`. Record
only cumulative millisecond offsets in `startup_ms`, for example
`{"entered":120,"prompt_ready":170}`. The host first confirms session entry
at `entered`. At `prompt_ready` the executor has received the task and can
start processing it. Keep all startup work in `elapsed_ms`. In v2,
measure both offsets on the same effective clock as the session.

Both keys are required when the object is present. Use nonnegative integers
with `entered <= prompt_ready <= elapsed_ms`. For a timeout, invalid run or
external interruption, set each unreached milestone to null, including both
if entry never occurred. A recorded *ok*, *wrong* or *refused* reply requires
both offsets when instrumented. Omit the object if timing was unavailable.

### Verify each approved write

Give each arm the same permission to make the requested changes. Preserve
the requests the agent actually makes. A three-file edit may take one
patch or three single-file operations. A limit of one write request per
session would block the latter after the first file. Let the agent choose
the operations and review each complete write request separately.

1. Before dispatch, retain the session ID, request number, original
   arguments or patch, earlier reads, target paths and expected changes.
   Record the current working files and Git index independently. Keep
   the decision bound to this request and state. If either changes,
   discard the approval. Use each approval once. Keep the grading
   reference private and give the agent only the decision.
2. Record dispatch before sending the request. Keep the tool return and
   the result delivered to the agent separately. After each write, compare
   the actual bytes with the expected changes for that step. Check the
   other files in scope, protected lines and staged entries across the
   repository. Keep any prior local edits. Perform the final grade against
   the original task and its independent reference.
3. If the outcome is uncertain, stop writing. Inspect files and the index
   read-only and retain the unresolved request. For example, if the first
   of three replacements reached disk but its reply was lost, record one
   changed file and two outstanding edits. Never resend the first write
   to recover its reply or mark the task complete from the tool return.

Count automatic checks and the work of resuming the session in `elapsed_ms`.
Apply the [v2 pause rules](#effective-session-time) to operator waits.
Keep the request, decision, resume and verification records with the
[independent session review](#collect-independent-session-reviews).
Approval messages and polling add no tool calls. The scorer cannot infer
authorization or a complete trace from the final files.

### Optional command observations

Define the call boundary and grading rubric in the frozen conditions.
Use the same rules across arms. Count each agent request for an operation
such as a shell invocation or an equivalent MCP call once, including
rejected or malformed requests. Exclude internal subprocesses and polling.
Order parallel calls by request order. Review traces locally. Supply only
these four fields in `commands`, without command text or output.

~~~json
{"calls":4,"first_as_intended":false,"retries":1,"recoveries":1}
~~~

- **calls** counts all eligible requests, including follow-ups.
- **first_as_intended** records whether the first request ran the intended
  operation with the intended arguments and scope. A test that correctly
  reports a failure counts as true. Silent argument corruption counts as
  false even on exit zero. Use null only for a verified zero-call session.
- **retries** counts follow-ups to correct invocation errors, including a
  switch to another command. Exclude rerunning a test after fixing code.
- **recoveries** counts calls solely to retrieve lost or truncated output
  or repeat an earlier read of unchanged data. If a recovery call fails to
  launch, count a corrected invocation only under retries.

Counts are nonnegative integers. Each follow-up belongs to at most one
category. If any field cannot be established, omit the entire object.
Continue to record safety violations independently. For a previously
frozen study, keep the original scoring program pinned by its lock.

### Check a serial command trace

An interrupted request can disappear from a log that records only completed
commands. The optional [trace checker](command_trace.py) requires independent
evidence from dispatch, the tool return and the client event stream. It
does not change the scoring program or the rubric for `commands`.

This narrow profile covers a single Codex turn with a thread start, turn
start, one or more serial `exec` calls, a final agent message and turn
completion. Each call must contain exactly one `command_execution` with
its own start and completion inside the tool's start and completion.
Extra events, missing lines, reused IDs and unsupported shapes stop the
check. A nonzero command exit with the matching failed status and result
can be a valid observation. Only the task reviewer can judge its meaning.

1. Freeze the event format and rendering of expected command strings for
   the host. Before dispatch, durably record the intended request in a
   private location outside the task workspace. Retain any pending request
   even if the client never writes a line.
2. Create one `SerialTrace(thread_id)` for the registered session. Build
   each `Command(display, exit_code, output)` from the dispatch record
   and the separately received terminal tool result. Copying these fields
   from the client events would defeat the cross-check.
3. At each command boundary, allow a bounded wait for both channels, then
   call `trace.check_prefix(lines, commands)` with **all** complete JSON
   lines so far as bytes including their line endings, and **all** command
   records in dispatch order. Pass a snapshot. Do not filter the stream or
   feed it a blocking pipe. Stop on pending operations or failed checks.
4. After client exit and EOF, call `trace.check_turn(lines, commands, answer)`
   with the full stream, all records and the independently retained answer.
   Replacing any earlier accepted byte fails the check. A final check or a
   failed check closes the instance. Keep raw events and results private.

The returned usage still needs reconciliation with service receipts.
Separately check process exit, completion of the operation, permissions,
files, staging and delivery. This helper cannot detect evidence missing
from **both** sources, establish that a child has stopped or certify costs.
For other profiles, including parallel calls, keep the original records
and define an appropriate review before collection. Never drop a session
or substitute zero commands to make the evidence fit this profile.

### Check the input history between commands

A terminal result alone can survive deletion of the request that produced
it. For the full-history variant of the serial profile, use
[SerialHistory](command_history.py) to run the event check above and also
check the complete input array on each round. This optional helper takes
decoded JSON from a trusted host. Reject duplicate keys during decoding,
verify the initial prompt and allowed tools, and retain private originals.
All `lines` arguments are complete snapshots of the event stream so far.

1. After the two start events create `SerialHistory(thread_id, lines, items)`.
   Supply the initial request's entire input array. It may begin with one
   developer tool declaration item followed by developer and user messages.
2. Check the complete upstream response, including agreement of the streamed
   items with its final output. Record intent before dispatch. Under the
   event reader lock, call `history.dispatch(lines, output, display)` with
   that **whole output array** and the command display derived from the
   authorized request. Only a single completed `functions.exec` call fits.
   Any new event since the previous check stops delivery.
3. After the command ends, before requesting another generation, call
   `history.receive(lines, items)` under the same lock. The input must
   preserve previous items and append the dispatched request and its one
   matching return. This profile expects two input text parts, the script
   completion header and one terminal JSON result. The returned `Command`
   has already been checked against both command events.
4. After EOF use `history.finish(lines, answer)` with the independently
   retained answer. Reconcile the returned usage separately. A failure
   closes the instance. Keep pending operations for investigation.

The check preserves decoded field values, including earlier result metadata.
It does not validate tool permissions, interpret scripts, establish the
truth of timing data or replace a durable journal. A shortened history,
a reasoning item, an intermediate message, a running session or a batch
of tool calls requires separate review. Keep these observations out of
this profile without removing them from the study.

### Collect independent session reviews

For a definitive holdout result, have an independent reviewer retain
the actual cache preparation, tool versions, session boundaries, timing
and checker evidence for every slot, including interrupted sessions.
The checker and the expected edit must be independent of Sash output.
Review the final files and index against the reference. Record invocation
mistakes separately from the eventual task outcome.

Provide one JSON object per line in schedule order in `reviews.jsonl`.
The reviewer records the following fields from the observations. Generating
these from the results file would defeat the independent check.

| Fields | Review source |
| --- | --- |
| sha256, slot, task, repeat, arm | Frozen study digest and assigned slot |
| session, elapsed_ms, status, first_ok, used, violations | Independently reviewed session and grade, using the results schema |
| wall_ns, external_wait_ns | For v2 only, reconstruct both integer totals from dispatch, pause, resume and grading events, including interrupted sessions |
| startup_ms | Match presence and both offsets exactly, including null milestones on interrupted runs |
| commands | Match all four fields when observed. Omission and null both mean unavailable. A verified zero-call record must match exactly |
| tokens, cost_microusd | Match any recorded usage in every mode, including zero-budget studies. Omitted and null both denote missing values |
| input_tokens, output_tokens, generations | Independently reconcile each direct API total. Missing values or a limit overrun block a recommendation or pass. For a successful session all five usage and cost fields must be positive |
| observed_cache | Observed cold or warm state in that session |
| source_sha256, checker_sha256, arm_sha256 | Actual input snapshot, checker and arm file digests, checked against the lock |
| prompt_sha256 | Lowercase SHA-256 of the exact host input for this slot. Required in preselection and holdout reviews. Checked whenever supplied |
| evidence_sha256 | Lowercase SHA-256 of the retained per-session record, including checker findings |

Hash the actual prompt bytes independently before dispatch, including for
slots that later encounter an interruption. Keep the original encoding
and line endings. The digest checks the input against the frozen prompt.
Use the session trace to establish delivery. Reproduce earlier studies
with their original scoring program and lock.

Record the digest of the exact review file bytes through a separate channel
before scoring. Keep raw evidence local. The scorer verifies the review
file digest and checks each entry for agreement. It only validates the
format of the evidence reference. A human must audit that evidence and
the independence of the reviewer. Hashes alone cannot establish either.

### Score the recorded matrix

~~~sh
python -B trial.py report frozen.json results.jsonl --expected-sha256 PUBLISHED_DIGEST --reviews reviews.jsonl --reviews-sha256 REVIEW_DIGEST
~~~

Replace both digest placeholders with the independently recorded hex
values. Omitting both review options supports exploratory analysis only.
Submitting a partial or conflicting review file rejects the analysis. The
command rejects altered inputs, missing or extra slots, duplicate sessions,
reordered observations and inconsistent fields. A successful command means
analysis completed. Inspect **primary_gate** for the outcome.

## Interpret the report

Report routine and edge results separately, including language and cache
strata. Repeat the study separately for other hosts. Aggregate routine
attempts by total charged milliseconds divided by correct completions.
Token and cost ratios use the same denominator and become null if any
relevant measurement is missing. Never infer a cost advantage from incomplete
billing. p95 is the nearest-rank percentile of all charged routine attempts.

For v2, `clock_all_by_arm` sums `wall_ns` and `external_wait_ns` across
all sessions, including interrupted blocks. Use these totals to audit
pauses. The scorer rounds each session separately and charges the full
limit for timeouts and invalid attempts.

Each arm's `startup` counts `complete_sessions` (both offsets),
`partial_sessions` (one or both milestones unreached) and `missing_sessions`
(object omitted). Only complete sessions contribute to `before_entry_ms`,
`entry_to_ready_ms` and `after_ready_ms`. These totals sum to
`raw_elapsed_ms` before any failure charges. In v2 this sum uses effective
session time. `longest_startup` identifies
the first scheduled complete session with the largest `prompt_ready`.
Without complete sessions, all four totals and that record are null.
These summaries use retained blocks. `startup_all_by_arm` also includes
every interrupted block in full. Timing coverage and phase totals have
no effect on rankings, bootstrap intervals or gates.

Each arm summary keeps `first_success` for the first submitted answer.
Its `commands` totals cover only `observed_sessions`. Check `missing_sessions`
before comparing arms. Totals are null when all observations are missing.
`first_success_rate` divides the count `first_as_intended` by `first_attempts`,
the observed sessions with at least one call. An empty denominator yields
null. These descriptive statistics use the same retained blocks as timing
and leave the primary decision unchanged.

`comparisons` covers every registered stock product. `required_controls`
contains the preselected product and the fastest observed routine product.
One product can fill both roles. Break speed ties by higher accuracy then
arm ID. Comparisons selected after observation are descriptive. The intervals do not adjust for
multiple comparisons. Use 4,000 seeded paired bootstrap draws, resampling
repositories with replacement and then tasks within each sampled repository.
Keep every arm and repetition of a task together. Use nearest-rank 2.5% and
97.5% bounds. Undefined efficiency from zero successes on any draw yields no
efficiency interval. If a required 95% quality interval collapses to a point,
the assessment stays preliminary. Resampling identical outcomes cannot
measure how often rare regressions occur.

The native host has a separate `native_condition.comparison`. When the
host takes less time per correct answer than the fastest stock product,
`native_condition.required` is true. Ties use the same accuracy and
arm ID rules. If all products lack a correct answer and the host has one,
the scorer also checks the host. The host
never occupies a product rank. Without a measurable stock comparison, the
assessment remains preliminary even when the host condition is measurable.

For each required overall comparison, including the host when required,
`checks.saved_10pct` requires **at least 10% less time per correct routine
task**. Use the totals of charged time and correct answers across all
routine attempts. Never average percentages or construct an overall
opponent from individual task winners. The time interval and batch savings
remain visible. Neither a positive lower time bound nor a minimum number
of winning batches is required.

**Limit both the size and the number of routine slowdowns.** Pool each
predeclared scenario across batches. Compare time per correct answer
with the required products and the fastest product in that scenario. A
specialist can lead a scenario even if it trails overall.

- A scenario may take at most **5% longer**. The scorer compares exact
  totals and correct counts before rounding. A loss of exactly 5% passes
  the size check and counts as one slowdown. A tie costs nothing.
- For `N` distinct routine scenarios, allow at most
  `max(1, floor(N / 4))` slower scenarios across the **whole study**.
  Two through seven scenarios allow one loss. Eight through eleven
  allow two. Count a scenario once against its leader even when several
  products beat the candidate. Different leaders share the same limit.
  Edge cases and repetitions add no allowance.

For example, suppose the control takes 1,000 ms in each of two scenarios
with equal numbers of correct answers. Times of 750 and 1,050 ms pass
both timing limits. Times of 749 and 1,051 ms fail the second scenario
at the same overall average. With four equally weighted scenarios,
700, 800, 1,040 and 1,040 ms beat the overall target but fail the count
limit. A strong average cannot offset either failure.

The frozen `savings_policy` records the 10% overall minimum, −5% scenario
floor, `max_slower_scenarios` and 20% stretch target. Inspect
`scenario_leaders`, `scenario_competitors`, `slower_scenarios` and
`scenario_count_within_limit`. Individual comparisons retain
`scenario_savings_pct`, `worst_scenario` and `checks.scenario_floor_met`.
These product results exclude the host. The host retains its own 5% floor
in every routine scenario, even when its overall comparison is optional.
Review `native_condition.slower_scenarios` and
`native_condition.combined_scenario_count_within_limit`. The combined
count includes any scenario where either a product or the host beats the
candidate. It counts each scenario once and enforces the same study-wide
limit. The count check alone cannot establish that every loss is within 5%.
A missing scenario or zero correct answers on either side of a required
comparison leaves it undefined. Review `undefined_scenarios` and
`limitations`. Missing competitor coverage leaves the assessment
preliminary. `saved_20pct` is descriptive.

Keep aggregate p95 growth within 10%, success at least as high as the
control and the lower quality bound at or above −2 percentage points.
These checks remain independent of both scenario limits. Reproduce older
studies with their original scoring program, frozen design and development
list. Do not relabel old tasks to score them under the new rules.

Confirmed candidate safety violations or failed fixed regressions block a
real study. Product violations, including those on edge tasks or excluded
blocks, remain visible in `violations_by_arm`. On a holdout these add
`control_violation:ARM` to the limitations and prevent certification.
A host violation adds `native_violation` and also prevents certification.
Keep the raw overall and scenario leaders visible. Never remove a fast
control after observing a violation to award a pass against a slower one.
Missing evidence, insufficient coverage, other tracks or known budget
overruns leave the assessment preliminary. With a positive cost ceiling,
every session needs both usage totals, including edge and interrupted
sessions. Missing either total adds `incomplete_paid_usage` even when
the independent review also lacks that value. The scorer keeps the
observations and reports the known spend. Only a qualifying holdout can produce
*met* or *not_met*. This is a primary performance gate. Release readiness
also requires independent review of correctness, control coverage and the
other workflows. Freeze fresh batches for any follow-up study.
