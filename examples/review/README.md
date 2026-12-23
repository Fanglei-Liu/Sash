# Approve Sash edits from Node.js

[简体中文](README.zh-CN.md) · [API reference](api.md) · [Writer requirements](../../docs/edit-host.md) · [Session source](session.cjs)

A trusted Node.js application can show a numbered list of matches, ask which
lines to keep and present the exact command for approval. The session runs
the approved writer once, then checks the changed files, remaining matches
and Git staging against the original review.

**The writer edits files in place.** Back up all current bytes, including
uncommitted work. Stop concurrent writers. There is no automatic rollback.

## Try it

From a trusted source checkout, use Node.js 20+, Git, Python 3.9+ and a
[source build](../../docs/install.md). No npm packages are required. If you
already have the matching Sash executable, skip the build and use its path.

```powershell
cargo build --locked --bin sash
node --test examples/review/review.test.cjs
node examples/review/demo.cjs target/debug/sash.exe python
```

On Linux and macOS, replace the final two arguments with `target/debug/sash python3`.
The [demo](demo.cjs) uses the [Python writer](../../scripts/sash-edit.py) in two
temporary Git repositories. The first receipt shows `edits: 2`, one protected
match and `indexSame: true`. In the second, a file changes after review.
`PASS refusal after file drift` means the writer left both targets alone.

## Run one approved rename

The Windows 1.0.0 ZIP includes five modules in `review/`. Keep
[session.cjs](session.cjs), [prepare.cjs](prepare.cjs), [review.cjs](review.cjs),
[paths.cjs](paths.cjs) and [pairs.cjs](pairs.cjs) together outside the project.
Use a matching CLI and writer.

Your application supplies both arguments below. Authorize the read scope
before calling `rename`. Set `sessionPath` and `sash` to trusted absolute paths,
`cwd` to the Git root and `env` to a fixed environment with trusted Git and a
private, absolute `SASH_STATE_DIR` outside the project. Keep the tools, state
and approval callbacks under host control for the whole session.

### Use the Windows writer

Set `nativeEditor` to the absolute path of `sash-edit.exe` from the
[same verified ZIP](../../docs/install.md). Use a fixed local drive.
For the [Python writer](api.md#run-one-approved-rename), omit `nativeEditor`
and supply `python` and `editor` as absolute paths to Python and `sash-edit.py`.
Choose one writer before reading.

```js
async function rename({ sessionPath, ...tools }, ui) {
  const start = require(sessionPath);
  const session = await start({
    ...tools,
    approve: text => ui.confirmCommand(text),
  }, {
    old: "OLD", new: "NEW", scope: "tracked",
    paths: ["config"], suffixes: [".ini"],
  });
  const choice = await ui.selectMatches(session.text);
  return session.request(choice);
}
```

1. **Select.** `ui.selectMatches` must display the complete review as untrusted
   plain text. Show the ID, numbered files, encodings, original lines and
   coordinates. Stop if anything is clipped. Numbers start at 1.
2. **Approve.** `ui.confirmCommand` must show the entire query, directory,
   executable, argument array and remaining-match policy. Only an independent
   boolean `true` authorizes that exact invocation. A valid selection is spent
   even if approval is declined, interrupted or fails.
3. **Verify.** Inspect `id`, `verificationId`, `changed`, `edits`, `checkedFiles`,
   `indexSame` and every coordinate in `remaining`. The receipt describes the
   completed edit. Run project tests separately.

For example, suppose file 1 contains two matches on line 2 and file 2 has
one match to change. The decision `{id, expect: 1, write: [2], keep: [[1, 2]]}`
preserves both matches on that line. Use the displayed ID. A fully protected
file stays out of `write`. Use exceptions only when `allowKeep` is true.

## Choose a replacement rule

By default, `onlyKept` requires every OLD outside the protected lines to
disappear. The session rejects NEW containing OLD before searching. If a
replacement would recreate OLD across a boundary, it stops before approval.

### Replace each original match once

For an explicit single pass, set [`matchPolicy: "replaceOnce"`](api.md#replace-each-original-match-once)
in the trusted options to `start` or `propose` before reading. Replacing
`assets//` with `assets/` in `assets///` leaves `assets//`. Show every predicted
position in `expectedRemaining` at approval. The receipt must match them all.

### Review a literal rule and command together

Use [`propose`](api.md#review-a-literal-rule-and-command-together) for an explicit
`{all: true}` or an exact line prefix such as `{keepPrefix: "# legacy"}`.
The host's `chooseAndApprove` displays the rule, original rows and invocation,
then returns a separate `{id, expect, write, keep}` decision. Include `keep: []`
when changing all matches. Use the two-step session for exceptions that
require judgment.

### Propose simultaneous renames

On Windows, [`proposePairs`](api.md#propose-simultaneous-renames) applies 2–8
literal pairs to original occurrences in one pass. This supports swaps and
chains such as `item → product_name` and `product_name → display`. Use
`nativeEditor`, omit `matchPolicy` and review all predicted positions.
Missing sources or overlapping original matches stop the request.

## Integrate individual steps

[review.cjs](review.cjs) builds argument arrays and checks replies without
starting processes. The host must check exits, display complete data and
obtain separate approval before executing a writer with `shell: false`.

| Host task | API |
| --- | --- |
| <a name="start-with-a-search-form"></a>Prepare one authorized read with explicit paths. Use `paths: []` for the whole root. | [`prepare`](api.md#start-with-a-search-form) |
| <a name="preview-a-literal-selection"></a>Preview a literal rule. A draft never authorizes an edit. | [`preview`](api.md#preview-a-literal-selection) |
| <a name="two-calls-from-a-host"></a>Retrieve the entire review and then a full receipt in two host calls. | [`reviewQuery(input).native`](api.md#two-calls-from-a-host) |
| <a name="require-only-the-protected-positions"></a>Check that only protected OLD positions remain. | [`selectKept`](api.md#require-only-the-protected-positions) |
| <a name="connect-a-host"></a>Build a paged search and expand the approved file numbers. | [`reviewQuery`](api.md#connect-a-host) |
| <a name="review-more-than-one-page"></a>Collect more than 100 matches with the original search ID. | [`collect`](api.md#review-more-than-one-page) |
| <a name="recover-a-shortened-result"></a>Recover a shortened successful result using the verification ID for saved locations. | [`readback`](api.md#recover-a-shortened-result) |

## Stop conditions

Stop on gaps, clipped text, stale results or unexpected replies. Single-rule
reviews allow up to 2,048 retained matches, 64 write targets and 128
protected lines. Byte limits may apply earlier.

**A missing receipt can follow a completed write.** Keep `error.report`
private when available. Check `phase`, `written`, `partial_path`, the
verification ID, the working files and the Git index. Never switch editors
or retry a write to recover a response.

### Windows command length

[`SASH_WINDOWS_COMMAND_TOO_LONG`](api.md#windows-command-length) means the
command exceeded 32,767 UTF-16 units including quoting and the final NUL.
That command did not start. A long edit list can use a fresh review and
separate approval through the [numbered Windows CLI](../../docs/edit-host.md#approve-numbered-files-on-windows).

## Run integration tests

Use the source checkout and tools from [Try it](#try-it). The tests use
temporary repositories. Some cases create links to verify refusal behavior.

```powershell
node examples/review/readback.test.cjs target/debug/sash.exe python
node examples/review/pages.test.cjs target/debug/sash.exe python
node examples/review/native.test.cjs target/debug/sash.exe python
node examples/review/prepare.test.cjs target/debug/sash.exe python
node examples/review/session.test.cjs target/debug/sash.exe python
```

For the Windows writer, build the pair together and run its separate suite.

```powershell
cargo build --locked --bin sash --example sash-edit
node examples/review/writer.test.cjs target/debug/sash.exe target/debug/examples/sash-edit.exe
```
