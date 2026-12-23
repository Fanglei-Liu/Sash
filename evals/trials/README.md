# Offline paired trials

[简体中文](README.zh-CN.md) · [Evaluation index](../README.md) · [Full protocol](protocol.md)

A paired trial gives each configuration the same cross-file edit in a fresh
session. The clock runs through verification and independent grading.

The [Windows study for the 1.0 release](../../docs/benchmarks/windows-1.0.md)
tested **Sash 0.38.1**. It covered 60 tasks across six configurations with
three repetitions each, for **1,080 scored sessions**. The report documents
the Windows Responses API setup and how interruptions were handled. Its
tables let you check the arithmetic. Rerunning the scorer requires the
private task and session records.

| Goal | Start here | What to inspect |
| --- | --- | --- |
| Test the scoring code without a model | [Run the synthetic study](#check-the-calculations) | 240 invented observations and `synthetic_only` |
| Check one Windows executable | [Collect fixed regressions](#check-a-candidate-executable) | Executable digest, missing checks and per-case evidence |
| Plan a new study | [Freeze the design](#freeze-before-collecting-observations) | Study digest, session order, coverage and budget |
| Audit an existing study | [Score the records](#score-the-recorded-matrix) | Independent reviews, `primary_gate` and limitations |
| Verify an earlier download | [Find a receipt by version](#windows-release-receipts) | The exact binary and checks for that release |

Run the examples in PowerShell from the repository root with Python 3.9+.
[`trial.py`](trial.py) uses the standard library. It schedules and scores
offline. A separate collector runs the sessions and needs separate approval
for paid requests.

## Check the calculations

```powershell
python -B -m unittest discover -s evals/trials
python -B evals/trials/synthetic.py
```

[The example](synthetic.py) creates temporary inputs for 12 routine tasks
and 8 edge cases. Four conditions and three repetitions give 240 rows.
The example checks the arithmetic. Its timings provide no performance evidence.

## Check a candidate executable

Use a [trusted Windows build](../../docs/install.md), CPython and Git.
The optional checks below also need pytest, ripgrep, PowerShell 7 and
permission to create links. Set `$exe` to your binary and choose fresh
output directories. This example uses a local release build under `target`.

```powershell
$exe = 'target/release/sash.exe'
python -B evals/trials/check_candidate.py $exe `
    --with-pytest --with-rg --with-links --output target/trial-checks
```

<a name="fixed-regression-evidence"></a>

1. Inspect `missing` in `receipt.json` and the observations in `checks.json`.
   The [collector](protocol.md#check-a-candidate-executable) exercises search,
   process handling, storage, diagnostics and links. Keep any failure logs.
2. Check `host_truncation` in a real host. Confirm that a clipped reply still
   carries the run ID and exit code. Retrieve the missing bytes with
   `sash output` and verify that the child ran once. Record the observation
   in `target/trial-checks/host.json` using the [host record format](../results/windows-0.38.1-regressions/host.json)
   and the digest of your own executable.
3. If only `host_truncation` is missing, merge that record as shown below.

```powershell
python -B evals/trials/merge_receipt.py $exe `
    target/trial-checks/receipt.json target/trial-checks/host.json `
    --output target/trial-reviewed
```

**Missing link checks?** Windows can allow junctions while blocking symlinks.
If you need a second machine, omit `--with-links` from the first command.
Run [`link_checks.py`](link_checks.py) on the same executable where both
checks are available. Save its JSON output as UTF-8 and include that file
before `--output` when merging. [The merger](merge_receipt.py) rejects
duplicate checks and mismatched digests.

Review `reviewed.json` and `observations.json` together. A complete pass
requires [all 57 checks](protocol.md#fixed-regression-evidence) and no
failures or violations. These checks cover the binary on fixed inputs.

## Freeze before collecting observations

### Direct Windows studies

Use the [v2 settings](protocol.md#direct-windows-studies) for both stages.
Each condition gets one reviewed `run_command` interface. Keep Codex
compatibility checks separate as described in the [design decision](../../docs/adr/0012-windows-evaluation.md).

<a name="select-a-control-on-development-tasks"></a>

1. [Preselection](protocol.md#select-a-control-on-development-tasks) runs
   12 routine tasks and 8 edge cases once per condition. Independently
   reproduce `preselection.recommended_control` before proceeding.
2. <a name="holdout-inputs"></a>[Holdout](protocol.md#holdout-inputs) uses
   fresh repositories and three repetitions per condition. Plan at least
   three batches of 20 or more tasks, each with at least two-thirds routine
   tasks and one or more edge cases. Cover English and Chinese, cold and
   warm starts, and at least two scenarios across the routine tasks.

<a name="design-json"></a>

Prepare a separate private directory for each stage. Place [`design.json`](protocol.md#design-json),
the reviewed receipt, its observations and the registered inputs there.
Use relative paths within the directory. Set `$study` to the stage you are
freezing. Both output files must be new.

```powershell
$study = 'C:\trials\holdout'
python -B evals/trials/trial.py freeze "$study/design.json" "$study/frozen.json"
if ($LASTEXITCODE) { throw 'Freeze failed' }
python -B evals/trials/trial.py schedule "$study/frozen.json" "$study/matrix.jsonl"
```

Record the digest printed by `freeze` independently. Before collection,
inspect `preflight` for coverage gaps and failed checks. Review `ceilings`
for session count, time, tokens and cost. The scorer cannot enforce a
provider spending limit.

## Record the complete matrix

For a new study, run each slot once in schedule order. Keep the original
`matrix.jsonl`. Write one [result row](protocol.md#record-the-complete-matrix) per slot in
`results.jsonl`, including failures, interruptions and sessions where the
agent never used the tool. An `outage` or `human_wait` removes the whole
paired block from performance analysis. Its costs and violations still count.

### Effective session time

Allow 180 seconds per session. Record `wall_ns` and `external_wait_ns`.
Only pauses blocked on an operator or external reconnection qualify.
API latency, automated review, execution and grading count. Under the
[v2 clock](protocol.md#effective-session-time), a 205-second session with a
30-second operator pause uses 175 seconds.

<a name="verify-each-approved-write"></a>

[Review each write](protocol.md#verify-each-approved-write) against its
original request. Check the resulting bytes, protected lines and Git index.
If a reply is lost, inspect the state before attempting any further writes.

<a name="collect-independent-session-reviews"></a>

An independent reviewer reconstructs timing, checks the final files
and reconciles usage for every slot. Write [`reviews.jsonl`](protocol.md#collect-independent-session-reviews)
from the original evidence and record its SHA-256 separately. Keep raw logs private.

### Score the recorded matrix

Set `$study` to the study directory. Replace `PUBLISHED_DIGEST` with the
value printed by `freeze` and `REVIEW_DIGEST` with the reviewer's file digest.
Use the original scorer and [development list](development.json).

```powershell
python -B evals/trials/trial.py report "$study/frozen.json" "$study/results.jsonl" `
    --expected-sha256 PUBLISHED_DIGEST `
    --reviews "$study/reviews.jsonl" --reviews-sha256 REVIEW_DIGEST
```

The [report command](protocol.md#score-the-recorded-matrix) rejects missing
or reordered slots, altered inputs and conflicting reviews. Exit zero means
the calculation completed.

## Interpret the report

Read `primary_gate` first. Only a qualifying holdout can return `met` or
`not_met`. For `not_met`, inspect `failed_checks`. For `preliminary`, inspect
`limitations`. For `blocked`, check candidate safety violations and
regression evidence.

**Time per correct result** divides the total scored time of routine
attempts by the number of correct routine completions. Timeouts and
invalid attempts cost the full allowance. Edge cases appear separately.

| [Decision rules](protocol.md#interpret-the-report) | Required result |
| --- | --- |
| Overall time per correct result | At least 10% lower |
| Pass rate | No decrease, with a 95% lower confidence bound on the difference of at least −2 percentage points |
| 95th percentile of scored time | At most 10% higher |
| Slowdowns across `N` routine scenarios | At most 5% in any scenario, in at most `max(1, floor(N / 4))` scenarios |

A passing result covers the registered workflow. Desktop startup and
release readiness need separate checks.

### Optional diagnostics

| Record | What it can establish |
| --- | --- |
| <a name="optional-startup-observations"></a>[Startup](protocol.md#optional-startup-observations) | When the session started and the task reached the executor |
| <a name="optional-command-observations"></a>[Command counts](protocol.md#optional-command-observations) | First-call accuracy, retries and output recovery |
| <a name="check-a-serial-command-trace"></a>[Serial trace](protocol.md#check-a-serial-command-trace) | Whether dispatch records and terminal results match events for one Codex turn with serial `exec` calls |
| <a name="check-the-input-history-between-commands"></a>[Input history](protocol.md#check-the-input-history-between-commands) | Whether each round preserved the prior requests and returns in that same single-turn profile |

## Windows release receipts

Each link opens the evidence and reproduction steps for one Windows
download. Match the executable SHA-256 before using a receipt. Earlier
suites with 52 or 55 checks leave gaps in the current 57-check suite.

| Checks | Windows versions |
| ---: | --- |
| 57 | <a name="windows-100-receipt"></a>[1.0.0](protocol.md#windows-100-receipt) |
| 57 | <a name="windows-0381-receipt"></a>[0.38.1](protocol.md#windows-0381-receipt) · <a name="windows-0380-receipt"></a>[0.38.0](protocol.md#windows-0380-receipt) · <a name="windows-0370-receipt"></a>[0.37.0](protocol.md#windows-0370-receipt) · <a name="windows-0360-receipt"></a>[0.36.0](protocol.md#windows-0360-receipt) · <a name="windows-0350-receipt"></a>[0.35.0](protocol.md#windows-0350-receipt) |
| 57 | <a name="windows-0341-receipt"></a>[0.34.1](protocol.md#windows-0341-receipt) · <a name="windows-0340-receipt"></a>[0.34.0](protocol.md#windows-0340-receipt) · <a name="windows-0332-receipt"></a>[0.33.2](protocol.md#windows-0332-receipt) · <a name="windows-0331-receipt"></a>[0.33.1](protocol.md#windows-0331-receipt) · <a name="windows-0330-receipt"></a>[0.33.0](protocol.md#windows-0330-receipt) · <a name="windows-0320-receipt"></a>[0.32.0](protocol.md#windows-0320-receipt) |
| 57 | <a name="windows-0310-receipt"></a>[0.31.0](protocol.md#windows-0310-receipt) · <a name="windows-0300-receipt"></a>[0.30.0](protocol.md#windows-0300-receipt) · <a name="windows-0290-receipt"></a>[0.29.0](protocol.md#windows-0290-receipt) · <a name="windows-0280-receipt"></a>[0.28.0](protocol.md#windows-0280-receipt) · <a name="windows-0270-receipt"></a>[0.27.0](protocol.md#windows-0270-receipt) |
| 57 | <a name="windows-0260-receipt"></a>[0.26.0](protocol.md#windows-0260-receipt) · <a name="windows-0250-receipt"></a>[0.25.0](protocol.md#windows-0250-receipt) · <a name="windows-0240-receipt"></a>[0.24.0](protocol.md#windows-0240-receipt) · <a name="windows-0230-receipt"></a>[0.23.0](protocol.md#windows-0230-receipt) · <a name="windows-0220-receipt"></a>[0.22.0](protocol.md#windows-0220-receipt) |
| 57 | <a name="windows-0210-receipt"></a>[0.21.0](protocol.md#windows-0210-receipt) · <a name="windows-0200-receipt"></a>[0.20.0](protocol.md#windows-0200-receipt) · <a name="windows-0190-receipt"></a>[0.19.0](protocol.md#windows-0190-receipt) · <a name="windows-0180-receipt"></a>[0.18.0](protocol.md#windows-0180-receipt) · <a name="windows-0170-receipt"></a>[0.17.0](protocol.md#windows-0170-receipt) |
| 57 | <a name="windows-0160-receipt"></a>[0.16.0](protocol.md#windows-0160-receipt) · <a name="windows-0150-receipt"></a>[0.15.0](protocol.md#windows-0150-receipt) · <a name="windows-0140-receipt"></a>[0.14.0](protocol.md#windows-0140-receipt) · <a name="windows-0130-receipt"></a>[0.13.0](protocol.md#windows-0130-receipt) · <a name="windows-0121-receipt"></a>[0.12.1](protocol.md#windows-0121-receipt) |
| 55 | <a name="windows-0120-receipt"></a>[0.12.0](protocol.md#windows-0120-receipt) · <a name="windows-0111-receipt"></a>[0.11.1](protocol.md#windows-0111-receipt) |
| 52 | <a name="windows-090-receipt"></a>[0.9.0](protocol.md#windows-090-receipt) |
