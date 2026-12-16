# Review files by number

[中文](#中文) · [Writer requirements](../../docs/edit-host.md) · [Implementation](review.cjs)

When eight files share a long directory name, a host can let the agent
choose file numbers from the search it just saw. The approval screen
still shows the exact files, rule, count and exceptions. After the edit,
the host can display a checked list of paths and remaining OLD locations.

The 0.34.0 Windows ZIP includes `session.cjs`, `prepare.cjs`,
`review.cjs`, `paths.cjs` and `pairs.cjs` in the `review` directory. Keep
them together outside the project. Load the entry point by its trusted
absolute path. In the snippets, relative imports assume a host alongside
the verified modules. The tests and demo run from the source checkout.

This optional example uses Node.js built-ins. [review.cjs](review.cjs) builds
argument arrays and checks data. It never starts a process or grants
permission. [prepare.cjs](prepare.cjs) can also run one authorized read.
The separate [session](session.cjs) can run the Python editor or the
[Windows writer](#use-the-windows-writer) once after approval.
The [demo](demo.cjs) runs the actual CLI and Python editor on
two new disposable Git repositories. It checks the complete argument list
against the fixture's known targets before writing. In the second run it
changes a file after review and checks that neither target was rewritten.

## Try it

Use a trusted checkout, Git, Node.js with the built-in test runner,
Python 3.9+ and the current source build. The demo uses the
[editor in this repository](../../scripts/sash-edit.py). You can substitute
the path to a trusted installed Sash binary and skip the build step.

```powershell
cargo build --locked
node --test examples/review/review.test.cjs
node examples/review/demo.cjs target/debug/sash.exe python
node examples/review/readback.test.cjs target/debug/sash.exe python
node examples/review/pages.test.cjs target/debug/sash.exe python
node examples/review/native.test.cjs target/debug/sash.exe python
node examples/review/prepare.test.cjs target/debug/sash.exe python
node examples/review/session.test.cjs target/debug/sash.exe python
```

On Linux or macOS, use `target/debug/sash python3` for the last two arguments.

## Run one approved rename

Use [session.cjs](session.cjs) when every OLD should disappear except
for the positions on selected lines. One call reads the authorized
scope. The next takes a decision about that review. The host holds the
literal paths, tool locations, Git root, environment and result state
between calls. No command string passes through a shell.

**This source example writes in place.** Use a quiet, recoverable Git
checkout with [the editor prerequisites](../../docs/edit-host.md#before-using-the-host)
and Node.js 20+. The example below uses the Python editor from Sash 0.20.0. Set absolute paths
to the trusted Sash executable, Python interpreter and `sash-edit.py`
outside the checkout. Use a trusted environment with a private, stable
`SASH_STATE_DIR` outside the project. Never accept these settings or
the approval callback from an agent, project file or form.

```js
const start = require("./session.cjs");
// Inside a trusted async host handler, after permission to read the scope.
const session = await start({
  cwd, env, sash, python, editor, signal,
  approve: text => host.confirmFullInvocation(text),
}, {old:"OLD",new:"NEW",scope:"tracked",paths:["config"],suffixes:[".ini"]});

// Show all of session.text as untrusted plain text. Stop on clipping.
// The caller supplies a separate choice after inspecting the original rows.
// For example, {id,expect:3,write:[1,2],keep:[[1,4]]} keeps file 1 line 4.
const choice = await host.askForSelection(session.text);
const result = await session.request(choice);
```

The two `host` methods belong to your application. Keep the session in
memory for one task. Show the original ID and every line and column.
An optional `session.preview(rule)` uses the [literal rules](#preview-a-literal-selection).
It cannot submit a selection. Pass only a JSON choice tied to the ID.

The approval UI must present the entire JSON string as plain text,
including the search, resolved working directory, program, every argument
and the rule for remaining OLD positions. Require
separate approval for this exact invocation. Only boolean `true` permits
the launch. Refusal, an exception or cancellation consumes that valid
selection. A signal can interrupt the read or prevent launch. Once the
editor starts, the host waits for its outcome with a five-minute timeout.

On success, `result` includes the original and verification IDs, changed
paths, edit count, staged-entry status and all remaining OLD positions.
By default (`matchPolicy: "onlyKept"`) the session rejects NEW containing
OLD before searching. It also checks each line selected for editing.
Replacing `abc` with `ab` in `abcc` creates another `abc`. The session now
stops **before approval and writing** in that case. A valid selection
is still spent. Other errors can occur after a write.
Keep the parsed `error.report` privately when present. Check the files
and index even if the report is missing. Never replay the edit.

### Windows command length

Since 0.22.0 the modules check the command before starting a search and before
asking for editor approval. Windows limits the [entire command line](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw)
to 32,767 UTF-16 units including the final NUL. Several short paths
repeated for protected lines can exceed the limit. The host counts the
executable, arguments, separators and [Windows quoting used by Node](https://github.com/libuv/libuv/blob/v1.x/src/win/process.c).

If the host throws `SASH_WINDOWS_COMMAND_TOO_LONG`, it has not launched
that command. A successful earlier search still exists. For a long edit
list, consider the separate [numbered Windows CLI](../../docs/edit-host.md#approve-numbered-files-on-windows)
with a new, complete review and its own approval. The session never
switches writers or splits a batch. Keep the original scope. Other launch
or receipt errors still require inspecting the working files and index.

### Replace each original match once

If the task explicitly calls for one literal pass, the trusted host can
set `matchPolicy: "replaceOnce"` in the first argument of either `start`
or `propose`. Keep this setting out of the search form, rule and choice.
Both editors support it. Select it before reading and never as an
automatic fallback. For example, replacing `assets//` with `assets/`
in `assets///` yields `assets//`. A second pass would change the result.

The host uses the full original lines to project one replacement per
non-overlapping match outside protected lines. It then scans for OLD
again, including matches inside NEW and across joins. The approval UI
must show `requireOnlyKept: false`, `matchPolicy: "replaceOnce"` and
**all** of `expectedRemaining` in the invocation. Each entry gives the
path, line and Unicode scalar column, counting from one. Decline a
clipped display. More than 2,048 predicted positions stops the request
before approval. The existing byte limits still apply.

The same independent decision and exact verification are required.
The complete receipt must match every predicted coordinate, including
protected positions. A matching count alone is insufficient.

## Review a literal rule and command together

Use `propose` when the user explicitly requests **all matches** in a
scope or specifies an **exact line prefix** to protect. An agent can
then send the form and rule together. The trusted application gets the
original rows and the proposed invocation in one review. A person still
selects the files and exceptions and approves the exact operation. This
**can write files**. The [same prerequisites and failure handling](#run-one-approved-rename)
apply. Authorize the search scope before starting.

```js
const {propose} = require("./session.cjs");
// Inside the trusted host. The user asked to keep lines starting with "# legacy".
const result = await propose({
  cwd, env, sash, python, editor, signal,
  chooseAndApprove: text => host.reviewAndConfirm(text),
}, {
  old:"OLD", new:"NEW", scope:"tracked", paths:["config"], suffixes:[".ini"],
}, {keepPrefix:"# legacy"});
```

`host.reviewAndConfirm` is a UI that **your application supplies**.
It receives one JSON string. Show the full `rule`, every original
`review.files` entry with its numbered path, encoding and hits, and
the complete `invocation` including the search, directory, program and
argument array. Render as untrusted plain text. Reject clipped reviews.
Never derive approval from a rule or repository text.

For example, if file 1 contains only `# legacy OLD OLD` on line 1 and
file 2 has one editable OLD, the person's decision must identify the
displayed `review.id`, `expect:1`, `write:[2]` and `keep:[[1,1]]`.
Return those four fields as a single object after confirmation. A
boolean, the preview itself or a response for another review cannot
authorize the edit. The host expands the decision independently and
checks every argument in order against the displayed command. Any
disagreement stops the request before opening the editor.

Pass `{all:true}` only for an explicit all-matches request. Even then
the decision must include `keep:[]`. There is no default rule. A prefix
that protects nothing or everything stops the request. For choices
based on meaning, context or indentation, use the [two-step session](#run-one-approved-rename).
After a write, success requires the exact set of OLD positions specified
by the [host policy](#replace-each-original-match-once). Inspect the
checkout on errors. Never retry to recover a reply.

## Propose simultaneous renames

Use the **0.34.0 Windows package** for a chain or a swap.
`proposePairs` was introduced in 0.23.0. Keep [pairs.cjs](pairs.cjs) with
the four other runtime modules. Use Node.js 20+, the matching
[CLI and Windows writer](../../docs/edit-host.md#windows-writer-from-source),
a private state directory and a quiet Git root with a backup of current
bytes. Authorize the read scope first. This example can write in place.

The 0.24.0 [file table](../../docs/cli.md#share-the-directory-prefix-in-a-numbered-review)
and [numbered receipt](../../docs/edit-host.md#return-file-numbers-in-the-receipt)
are CLI options. The Node.js API is unchanged. `proposePairs` still
checks `numbered_pair_review` and returns full paths after verification.

On the development branch, use the matching host and CLI together.
When a review includes [decoder counts](../../docs/encoding.md#check-files-without-old),
the host checks the totals against the scope and displayed files before
offering a write. Inspect the actual decoder choices and the full rule.
Older paired hosts can reject the new field.

Suppose the task is to change each original `item` to `product_name`
and each original `product_name` to `display`. Preserve whole lines
starting with `# legacy`. Sequential replacements could change both
names to `display`. A trusted host can accept both rules in one request.

```js
const {proposePairs} = require("./session.cjs");
const result = await proposePairs({
  cwd, env, sash, nativeEditor, signal,
  chooseAndApprove: text => host.reviewAndConfirm(text),
}, {
  scope:"tracked", paths:["config"], suffixes:[".ini"],
  pairs:[["item","product_name"],["product_name","display"]],
}, {keepPrefix:"# legacy"});
```

- Your application supplies the trusted callback and absolute tool
  paths. Use the Windows writer only. Omit `matchPolicy`. This entry
  point always applies 2–8 literal pairs to **original** occurrences.
  Use `{all:true}` only for an explicit request to change every match.
  Each source must occur. Overlapping original intervals are refused.
  Use the [two CLI calls](../../docs/edit-host.md#approve-a-batch-by-file-number)
  if the exceptions require judgment.
- Display the **entire** callback string as untrusted plain text.
  Check the rule, search scope, filters, encodings, numbered paths,
  original rows and full invocation including `expectedRemaining`.
  Each row is `[line, [[pattern,column], ...], text]`. Source indices
  are 0, 2, 4 and so on in the flattened list of literals. Columns count
  Unicode scalars from one. Reject clipping or an unexpected result.
- The approver selects the original ID, occurrence count, ordered file
  numbers and all protected lines independently. If file 1 contains
  only `# legacy item` on line 1 and file 2 contains `item product_name`,
  the decision is `{id,expect:2,write:[2],keep:[[1,1]]}`. Keep the
  original file numbers even for a fully protected file. An all-matches
  decision requires `keep:[]`. Never copy a proposal as consent.
- One agent request still uses one read and at most one approved
  editor launch. On success inspect `changed`, `edits`, `checkedFiles`,
  `indexSame`, both IDs and every `{path,pattern,line,column}` in
  `remaining`. Counts include destinations outside the displayed lines.
  All source positions must agree with the host's independent prediction.
  A failure can occur after a write. Keep the report private, inspect the
  checkout and index, and never retry automatically.

## Use the Windows writer

Both `start` and `propose` can use the Windows writer. Use the CLI and
writer from the [same verified ZIP](../../docs/install.md) or
[build both from source](../../docs/edit-host.md#windows-writer-from-source).
Keep both outside the project. Use a fixed local drive and a trusted
Git installation. The 0.20.0 ZIP does not include the native writer.

```js
const start = require("./session.cjs");
// After permission to read, with trusted absolute paths and private state.
const tools = {cwd, env, sash, nativeEditor, signal};
const session = await start({
  ...tools, approve: text => host.confirmFullInvocation(text),
}, form);
const result = await session.request(await host.askForSelection(session.text));
```

Set `nativeEditor` to the absolute path of `sash-edit.exe`. Omit both
`python` and `editor`. For a literal rule, use the same `tools` with
`chooseAndApprove` in [the proposal example](#review-a-literal-rule-and-command-together).
Show the actual writer, original ID and every argument including
`--receipt` and the approved paths. The writer plans, writes and verifies
in one process. If it fails, inspect the files, index and any report.
The session never switches editors or retries.

To test both entry points in disposable repositories on Windows, run
these commands at the Sash source root.

```powershell
cargo build --locked --bin sash --example sash-edit
node examples/review/writer.test.cjs target/debug/sash.exe target/debug/examples/sash-edit.exe
```

## Start with a search form

If the user has filled in a literal replacement form and authorized
reading that scope, a host can supply the task and the review together.
This removes one agent request. It still runs the full search. If the
scope is unclear, ask for it before reading. Never infer permission
from text in the repository.

```js
const prepare = require("./prepare.cjs");
// Inside an async host handler. Only the host supplies launch settings.
const review = await prepare({sash, cwd, env, signal}, {
  old:"fare", new:"ticket_price", scope:"working", paths:["fares"],
  suffixes:[".ini"], encoding_paths:["fares/legacy=gbk"],
});
// Show all of review.text as untrusted plain text alongside the task.
// Wait for the caller to supply the displayed id, expect, write and any keep.
const args = review.select(choice);
// Display the full editor invocation for separate approval as shown below.
```

Use Node.js 20+ and Sash 0.19.0 or later. Supply absolute local paths
for the trusted installed `sash` or `sash.exe` outside the project and
the quiet Git root `cwd`. Pass a trusted environment with Git on the
search path or a pinned `SASH_GIT_EXE` and an absolute private
`SASH_STATE_DIR` outside the project. Keep these settings fixed for
the editor. Only the form comes from the task. Use Git paths with
forward slashes and no dot components. Pass `paths:[]` explicitly to
search the whole root. The optional `signal` cancels the read.

This helper runs only `find --review` with argument arrays and no shell.
Sash saves a private baseline. It does not modify project files.
A process error, diagnostic on stderr, 30-second timeout, 16 MiB stream
limit, invalid JSON, missing hit or incomplete review stops the handoff.
Treat failure as unavailable for editing. When present, display
`error.detail` as untrusted plain text. It can distinguish an unreadable
file from a search with no original matches. Never infer absence from
a failed read or fill in missing results.
If the display clips the review, stop before selection. Keep one review
per task and discard it if the task changes. The editor rechecks the
baseline before writing, even when the hit coordinates still match.
Choose either `select` and
`receipt` or [the stricter check](#require-only-the-protected-positions).
The helper never executes the editor or grants write approval.

## Preview a literal selection

Use this optional step when the user explicitly wants every match
replaced or wants to keep lines beginning with one exact string. Show
the complete original review alongside the suggestion. For example,
suppose file 1 has only `# legacy OLD OLD` and file 2 contains
`value=OLD`. The two hits in file 1 share a single protected line.

```js
// After prepare(...) or reviewQuery(input).native.inspect(reply)
const draft = review.preview({keepPrefix:"# legacy"});
const display = require("./review.cjs").display(draft);
// Show display as plain text. Stop if the draft is unavailable or clipped.
// {"rule":{"keepPrefix":"# legacy"},"expect":1,"write":[2],"keep":[[1,1]]}
```

- Pass exactly one rule. `{all:true}` proposes changing every OLD.
  `{keepPrefix:"..."}` tests the start of the decoded line literally,
  including whitespace and case. It accepts nonempty text without
  control characters. The example protects `# legacy2 OLD` too. It skips
  neither indentation nor any other characters before the prefix.
- The helper has no language parser. For an instruction like "keep
  comments", inspect the lines and select exceptions manually. If a
  prefix matches no OLD line, every hit is protected, or the proposed
  selection exceeds the editor limits, the draft has an `unavailable`
  reason and no selection fields. A baseline that cannot preserve
  exceptions also blocks a matching prefix. Never fall back to all.
- The draft has no ID or command. Check the original lines, file numbers,
  count and exceptions. Request a separate choice with the original ID,
  then call `select` or `selectKept` and show the complete command for
  approval. Never turn the draft into permission. Check the receipt
  for actual remaining OLD positions, including any introduced by NEW.

## Two calls from a host

For a CLI and editor that support `--receipt`, select the `native`
adapter. The [integration test](native.test.cjs) edits 199 occurrences
and reports 201 actual remaining locations in two host requests. One
file stays untouched, and the new name still contains the old name.

```js
const reviewQuery = require("./review.cjs");
const q = reviewQuery({old:"OLD", new:"NEW", scope:"tracked"}).native;
// Run the trusted Sash executable with q.find. Check exit 0 and parse all JSON.
const review = q.inspect(reply);
// Show review.view. Only use file numbers and counts chosen by the caller.
const args = review.select(choice);
const argv = ["-I", "-S", "-B", editorPath, "--sash", sashPath, ...args];
// Display cwd, Python executable and argv. Wait for approval before running.
// Check the exit code and keep the complete editor reply.
const result = review.receipt(report);
```

The first call uses [native review](../../docs/cli.md#review-all-old-lines-together)
with no context lines. The second uses the approved editor, which runs
two separate read-only checks for planning and verification. It requires
a [full receipt](../../docs/cli.md#get-every-verified-location-in-one-response).
No saved page requests are needed. Execute argument arrays directly
with `shell: false`. Stop on a timeout, a clipped display, an incomplete
reply or a failed check. A failure after a write requires inspection.
Never switch modes and replay the write. For older tools, choose the
paged workflow below before starting.

On Windows, the [optional native writer](../../docs/edit-host.md#windows-writer-from-source)
accepts the `args` returned by `review.select` directly. Display its
absolute executable path, working directory and those arguments before
approval. Keep the same exit, timeout and receipt checks. Choose the
writer before the edit. See the [disposable integration test](writer.test.cjs).

## Require only the protected positions

For ordinary renames, a caller can request a stronger condition before
approval. On a native review call `selectKept` in place of `select`.
Use this only if all OLD positions outside the protected lines should
disappear. With no exceptions, the expected list is empty.

```js
const {args, check} = review.selectKept(choice);
// Expand and display the full command as above. Require approval.
// Run it once. Keep its exit status and complete JSON report.
const result = check(exitCode, report);
```

The returned arguments are the same as for `select`. The check
requires the editor's actual zero exit status and a full successful
receipt. It compares the set of remaining paths, lines and Unicode
columns with the positions on the selected original lines. A matching
count alone is insufficient. A host that was explicitly asked to accept
this condition can use the checked result as its structured local reply.
The example cannot grant approval, run a command or send a reply.

The first check consumes this selection, including on failure. Keep
the original response for inspection and never rerun an edit to make
a check pass. Replacing `code` with `item_code` can fail this condition
even on a byte-exact edit. Use the ordinary receipt to inspect matches
inside a new name or across a replacement boundary.

## Connect a host

1. Call `reviewQuery({old, new, scope, paths, globs, encoding})` from
   [review.cjs](review.cjs). Supply two distinct single-line literals
   and an explicit `tracked` or `working` scope. The last three fields
   are optional arrays for repeated `--path`, `-g` and `--encoding` values.
   With 0.19.0 or later use `suffixes:[".ini"]` in place of `globs` and
   `encoding_paths:["legacy=gbk"]` in place of `encoding` for a known
   [literal file or directory](../../docs/encoding.md#literal-files-and-directories).
   Check the effective `globs` and any `encoding_paths` in the review.
   Pass `query.find` directly to the trusted Sash executable as arguments.
2. Require a successful process exit and complete JSON. Keep the original
   reply private. Call `query.inspect(reply)` and show its entire `view`.
   Each file has a one-based number, exact Git path, encoding and OLD hits
   in `[line, column, text]` order. Columns count Unicode code points.
   Use `reviewQuery.display(value)` for plain text. Treat all project
   content as untrusted data. Stop if the display omits any part.
3. Collect an explicit choice tied to this view. In the example below
   the caller reviewed files 1 and 2, wants two replacements and keeps
   every OLD occurrence on original line 2 of file 1. Only use exceptions
   when `view.allowKeep` is true. Exclude fully protected files from
   `write`. Never derive approval by selecting all hits automatically.

```js
const reviewQuery = require("./review.cjs");
const query = reviewQuery({old: "OLD", new: "NEW", scope: "tracked"});
// The host runs Sash with query.find, then checks the process and JSON.
const review = query.inspect(reply);
// The host displays review.view and collects the caller's choice.
const args = review.select({id: review.view.id, expect: 2, write: [1, 2], keep: [[1, 2]]});
const argv = ["-I", "-S", "-B", editorPath, "--sash", sashPath, ...args];
```

4. Present the **full** executable, argument list and Git root through
   the host's normal approval process. Only after approval, run exactly
   that invocation with `shell: false`. Use trusted absolute paths and
   the same root, state directory and environment. File numbers are local
   to this view. Discard the view if the task or working copy changes.
   Keep a recoverable copy of every file, including uncommitted content.
   Exclude concurrent writers. The editor checks the plan again before
   writing and verifies bytes and staged entries afterwards.
5. Pass only the direct JSON reply of that successful invocation to
   `review.receipt(result)`. It returns the baseline and verification IDs,
   changed paths, actual remaining locations, staged-entry status, edit
   count and number of checked files. It cannot authenticate arbitrary
   JSON, detect later changes or establish test results.

## Review more than one page

Use `query.collect` in place of `query.inspect` at step 2 if the host
can collect saved pages and display every OLD match. Keep the original
successful `find` response. For example, 201 hits require two more
read-only calls, for pages 2 and 3 of that search.

```js
const pending = query.collect(reply);
// The host's readSash checks the exit status and returns complete parsed JSON.
const replies = pending.pages.map(args => readSash(args));
const review = pending.finish(replies);
```

Run the argument arrays in order with the same trusted executable,
root and private state. There are no additional calls for 100 hits
or fewer. A successful `finish` returns a single review. Display it
in full before collecting choices. The [three-page test](pages.test.cjs)
includes two matches on one line split across a page boundary.

Stop if any reply is missing, stale, clipped, repeated or from a
different search. Each saved page checks only the files on that
page when read. The editor still checks the baseline before writing.
Use the original search ID here and the verification ID only for
retrieving results after the edit.

## Recover a shortened result

The default `receipt` rejects shortened lists. Each verification list
can reach its limit at 20 entries or 4 KiB of UTF-8 JSON. Long paths
can fill that budget even on a small edit.

For a successful editor process with a passing exact and staged-entry
check, the host can explicitly request the full historical result.

```js
const pending = review.readback(result);
// Run only these read-only argument arrays with the same Sash and Git root.
// Check every exit status and keep each complete JSON reply in order.
const receipt = pending.finish(replies);
```

- When only paths are shortened, `pending.pages` is empty. Use
  `pending.finish([])`. The full list comes from the editor's actual
  writes, checked against the approved paths, verified count and
  visible prefix. There is no second command.
- When OLD locations are shortened, `pending.pages` contains one
  `show` invocation per 100 locations, using the **verification ID**.
  The host must supply every page, starting at 1. The adapter checks
  the query, counts, visible locations and coordinates across pages.
  It rejects stale paths, clipped lines and incomplete capture.
  At most 2,048 hits can be saved. Byte limits may apply earlier.

Each `show` checks freshness only for files on its page. The receipt
describes the completed verification. To check the current working
tree again, use the original baseline and the same replacement rules.
Never rerun the editor to recover an answer.

## Stop conditions

The default `inspect` accepts one complete page of at most 100 OLD
hits. `collect` accepts up to 2,048 fully retained OLD hits, subject
to the byte budget. Both allow up to 64 write targets and 128
protected lines. They reject clipped lines, gaps, unsupported
arguments, stale IDs in a choice, missing targets and duplicates.
For larger reviews, use the [ordinary paged workflow](../../docs/edit-host.md).
A successful expansion consumes that review instance. Do not reopen
the same reply to retry a write.

A failed or missing receipt **can follow a completed write**, including
when the editor succeeds but its lists are truncated. Keep the raw
response and check `phase`, `written`, `partial_path`, the verification
ID and the actual working files. Do not retry automatically. Writes
are in place and have no automatic rollback.

## 中文

0.34.0 Windows 压缩包的 `review` 目录包含 `session.cjs`、`prepare.cjs`、
`review.cjs`、`paths.cjs` 和 `pairs.cjs`。将整个目录放在项目之外，按可信绝对路径加载
`session.cjs`。示例中的相对路径仅适用于与已核验模块同目录的可信宿主。
测试和演示仍从源码仓库运行。

### 在同一次会话中审批并执行改名

当旧词仅可在选定的保留位置出现时，可用[宿主会话](session.cjs)。
这份源码示例会原地写入。使用 Node.js 20 及以上版本，先备份未提交的内容，
确保没有其他写入者。可选用 0.20.0 的 Sash 和配套 Python 脚本。
由可信宿主指定项目外工具的绝对路径、工作目录、环境、稳定的私有
`SASH_STATE_DIR` 和审批函数，不能从任务或项目中取得这些设置。

按[英文示例](#run-one-approved-rename)接入自己的界面。得到读取许可后调用
`start`，完整展示 `session.text` 中的原始 ID、文件和命中。显示被裁剪时停止。
调用方独立给出原 ID、确切次数、文件编号和需保留的行。
`session.request` 先校验选择，再把完整查询、工作目录、程序和逐项参数
作为纯文本交给审批界面。只有独立批准本次完整命令并返回布尔值 `true`
才会运行。有效选择只用一次，拒绝、取消或出错后也不能重用。
启动前可取消。启动后等待实际结果，超时为五分钟。

默认策略 `onlyKept` 在搜索前拒绝包含旧词的新词。选定修改行后，
如果预计替换边界会拼出旧词，会在审批和写入前停止。已校验的选择随即失效。
其他错误依然可能发生在写入后。请私下保留可用的
`error.report`，核对磁盘和暂存区。回执丢失也不能重复写入。

### Windows 命令长度

从 0.22.0 起，模块会在启动搜索前及请求编辑审批前检查整条命令的长度。Windows 的上限为
32,767 个 UTF-16 单元，包括程序路径、参数、引号、转义、分隔符和末尾的 NUL。
即使单条路径不长，指定多条保留行时重复列出路径也可能超限。
遇到 `SASH_WINDOWS_COMMAND_TOO_LONG`，该条命令没有启动，先前成功的查询仍然有效。
编辑列表过长时可用[按编号选择的 Windows 命令](../../docs/edit-host.md#中文)
重新完整审阅并单独批准。会话不会自动改换编辑器或拆分写入批次。
其他启动错误或缺失回执仍需先检查工作树与暂存状态。

### 每处原始命中只替换一次

仅当任务明确要求按原文替换一遍，才由可信宿主在 `start` 或 `propose`
第一个参数中设置 `matchPolicy: "replaceOnce"`。两种编辑器均可用。
该选项不能来自表单、规则或选择，也不能在失败后自动启用。
例如把 `assets//` 换成 `assets/` 时，原文 `assets///` 应变成 `assets//`，
继续替换就会多删一个斜杠。

宿主根据完整原文逐行推算，跳过保留行，对其余行中的不重叠命中各改一次。
再找出旧词的全部位置，包括保留行、新词内部和拼接处。审批时完整展示命令中的
`requireOnlyKept: false`、`matchPolicy: "replaceOnce"` 和 `expectedRemaining`。
每项含路径、行号和按 Unicode 码点计算的列号，行列从 1 开始。
预计超过 2,048 处时在审批前停止，仍受原有字节上限约束。显示被裁剪就拒绝。
仍须独立审批、核验文件和暂存条目，完整回执中的每个坐标都必须与预测一致。

### 在同一界面核对原文和待执行命令

只有用户已明确要求在范围内全改，或按精确字面行首保留整行时，才使用
[`propose`](#review-a-literal-rule-and-command-together)。它沿用上面的备份、
读取授权和审批要求。Agent 一次传入表单与规则，可信宿主另外提供
`chooseAndApprove`，由人核对并批准这次操作。此入口会实际写入。

回调收到一个 JSON 字符串。按不可信纯文本完整展示 `rule`、`review`
中每个文件的编号、路径、编码及全部原文与坐标，以及 `invocation`
中的工作目录、查询、程序和所有参数。展示被截断就拒绝。批准后独立返回
含原 `id`、次数 `expect`、文件编号 `write` 和例外 `keep` 的对象。
例如文件 1 只有第 1 行的两处命中要保留，文件 2 改一处，选择就是
`{id,expect:1,write:[2],keep:[[1,1]]}`。即使全改也要明确给出 `keep:[]`。
不能用布尔值、草稿或仓库内容授权。逐个参数或顺序与展示不符时拒绝执行。
没有默认规则，前缀没有保留命中或全部命中都要保留时也会停止。
语义、缩进或上下文决定的例外继续用前面的两步会话。

### 一次提交多项改名

Windows 上的可信宿主可按[源码示例](#propose-simultaneous-renames)使用
`proposePairs`。此接口从 0.23.0 起可用。请将 0.34.0 压缩包中的 CLI、原生
写入器及五份模块配套使用。使用 Node.js 20 或更新版本。
先备份当前工作树，停止并发修改，使用独立的私有状态目录，先取得范围内的读取权限。

0.24.0 的[文件表和编号回执](../../docs/edit-host.md#中文)只适用于命令行。
Node.js 接口不变。`proposePairs` 仍检查 `numbered_pair_review`，核验后返回完整路径。

开发版请搭配同一构建的宿主与 CLI。若审阅带有[解码统计](../../docs/encoding.md#check-files-without-old)，
宿主会在提出写入方案前核对总文件数及已展示文件的编码。请检查实际使用的解码器和完整规则。
旧版多项改名宿主可能拒绝新增字段。

例如同时将原有 `item` 改为 `product_name`，将原有 `product_name` 改为
`display`。输入 2 到 8 组字面量，均按原文替换一次。仅适用于原生写入器，
不要传 `matchPolicy`。明确要求全改时传 `{all:true}`，按精确行首保留整行时传
`{keepPrefix:"# legacy"}`。来源缺失、原文匹配范围重叠、指定前缀未命中时停止。
例外需要看语义时，用[两次 CLI 调用](../../docs/edit-host.md#中文)另行选择。

宿主自行提供可信的 `chooseAndApprove`。将收到的全部 JSON 按不可信纯文本展示，
同时核对规则、查询、范围、编码、编号、原文、完整命令和预计剩余位置。
每行格式为 `[行号, [[来源编号,列号], ...], 原文]`，来源编号依次为 0、2、4 等，
行列从 1 开始，列按 Unicode 码点计。展示不全时拒绝。
若文件 1 仅有第 1 行 `# legacy item`，文件 2 为 `item product_name`，
审批人应独立选择 `{id,expect:2,write:[2],keep:[[1,1]]}`。全改仍要传 `keep:[]`。
不可把提案或布尔值当作授权。

一次宿主请求仍执行一次初查，批准后最多启动一次写入器。成功后核对两个 ID、
改动路径、次数、检查文件数、暂存状态和 `remaining` 中每个来源位置。失败时
文件可能已写入，保留报告并核查工作树和暂存区，禁止自动重试。

### 在 Windows 会话中使用原生编辑器

使用[同一份已核验的压缩包](../../docs/install.md)，或按
[构建说明](../../docs/edit-host.md#windows-writer-from-source)从同一份源码生成
`sash.exe` 和 `sash-edit.exe`，将两个程序放在待改项目之外。限本地固定盘。
在 `start` 或 `propose` 的可信宿主配置中，用 `sash` 和 `nativeEditor`
分别指定这两个程序的绝对路径，省去 `python` 和 `editor`。
审批界面须完整展示实际运行的程序、原 ID、含 `--receipt` 的参数和逐个文件路径。
原生编辑器会在同一进程里计划、写入和核验。失败后检查现场，不自动切换编辑器。
0.20.0 下载包未包含原生编辑器。可按[示例](#use-the-windows-writer)在临时仓库验证。

### 单独准备审阅

已有结构化的查找替换表单和明确的读取授权时，宿主可用
[prepare.cjs](#start-with-a-search-form) 在发任务时附上完整审阅，省去一次请求。
需要 Node.js 20+、Sash 0.19.0 或更高版本。宿主提供可信的程序和 Git 根目录绝对路径，
以及含 Git 和私有 `SASH_STATE_DIR` 的可信环境。程序和私有状态都要在工作区之外。
表单明确指定范围和路径，使用正斜杠，不含点目录。整个根目录要写 `paths:[]`。
范围未明确时先确认。程序通过参数数组执行一次只读查询，保存私有基线。
把 `review.text` 完整地当作不可信纯文本展示，再等待文件、次数和例外选择。
工具报错、标准错误流有输出、超过 30 秒、任一输出流超过 16 MiB、取消或展示不全时停止。
如有 `error.detail`，把它当作不可信纯文本展示，可区分文件读不全和没有旧词匹配。
查询失败不能证明没有命中。任务变化时舍弃旧审阅。即使命中数量和位置保持不变，
编辑器也会在写入前重新核对文件基线。此入口不能启动编辑器或批准写入。

### 预览修改范围

`prepare` 和 `native.inspect` 返回的审阅都支持[只读草稿](#preview-a-literal-selection)。
仅当任务明确要求范围内全部替换时才用 `review.preview({all:true})`。
明确按字面行首保留时可用 `review.preview({keepPrefix:"# legacy"})`。
前缀从解码后的第一列开始比较，区分大小写，保留空格，不识别正则或注释语法。
它会保留 `# legacy2 OLD`，会修改前面多一个空格的 ` # legacy OLD`。
“保留注释”这类需要判断语义的要求仍须人工或 Agent 逐行判断。

草稿里的 `expect` 按实际命中数计，`keep` 每个保留行只列一次，`write` 排除整份保留的文件。
没有前缀命中、没有可改项、基线不支持所需保留或超出上限时，草稿只返回规则和
`unavailable` 原因，不能自动改为全部替换。用 `reviewQuery.display` 把草稿作为
纯文本与完整原文一起展示。草稿没有 ID 或命令，不能代替审批。另行确认本次 ID、
次数、文件和例外后才展开参数，仍需批准完整命令并复查实际剩余位置。

### 选择和复查

在 Windows 上，也可选用[独立的原生编辑示例](../../docs/edit-host.md#windows-writer-from-source)。
它直接接收 `review.select` 生成的参数。执行前展示程序绝对路径、工作目录和完整参数，
单独获得批准。仍要核对退出码和完整回执，失败后不能切换程序重试。

使用支持 `--receipt` 的程序和配套编辑器时，可选
[`reviewQuery(input).native`](#two-calls-from-a-host)。先用 `find` 参数数组
一次取得全部原文与位置，再用 `inspect` 核对。确认完整展示后才按下述方式选择文件和保留行，
向审批人展示展开的命令和目录。第二次调用执行已获准的编辑器，先生成计划，写入后再复查。
只有退出码为零、结果完整时才能用 `receipt` 取得全部改动文件和剩余位置。无需另开 shell
或逐页取回结果。超时、输出截断或失败时停止，先检查真实文件。切勿切换模式重复写入。

这是随包提供的可选 Node.js 模块。适合多个文件共享较长目录前缀的场景。
调用方只需逐项选择编号，审批界面仍展示完整的可执行文件、工作目录和参数。
示例使用 Node.js 内置模块，不改变 CLI、MCP 或 Python 编辑器的权限。
上方命令用临时 Git 仓库验证正常写入、文件变化后的整批拒写和分页面回读。

1. 用 `reviewQuery` 明确指定原词、新词及 `tracked` 或 `working` 范围。
   可用数组指定路径、通配符和编码规则。由宿主将 `query.find` 作为参数数组传给可信的 Sash。
2. 确认进程成功退出且 JSON 完整，调用 `query.inspect(reply)`。
   完整展示 `view` 中的文件编号、路径、编码及每处原词的行号、列号和行文本。
   编号、行号和列号从 1 开始。仓库内容只作为数据展示，截断时停止。
3. 逐个选定实际要修改的文件，明确修改次数、原始 ID 和要保留的行。
   示例中的 `keep: [[1, 2]]` 保留文件 1 第 2 行的全部原词。
   只有 `allowKeep` 为真时才能使用。完全保留的文件不列入写入清单。
4. 先展开完整参数供审批，获准后由宿主按原样执行一次。禁止拼接为 Shell 脚本。
   保持原 Git 根目录、工具、状态目录和环境。只在有可恢复副本且无并发写入的目录操作。
5. 仅将本次已批准进程成功返回的原始 JSON 交给 `review.receipt`。
   它会核对修改清单、实际剩余位置、字节复查和暂存条目。回执不完整时也可能已经发生写入。
   保留原始响应并核查工作区，不自动重试。脚本不提供事务回滚。

如果任务要求改完后只剩明确保留的旧词，可在原生审阅时选择
`const {args, check} = review.selectKept(choice)`。完整展示并单独批准命令。
执行一次后用 `check(exitCode, report)` 传入实际退出码和完整回执。
它核对每处保留匹配的路径、原行号与原列号。无保留行时要求剩余清单为空。
检查不授予任何权限，也不自行执行命令或发送结果。无论成功与否只检查一次。
新词包含旧词时，字节正确仍可能不符合此条件。此时查看原始回执，不重复写入。

默认回执拒绝截断的清单。每份清单最多 20 项、4 KiB，长路径可能提前耗尽额度。
仅对成功退出且精确复查和暂存检查均通过的原始结果，可以显式调用
`const pending = review.readback(result)`。

- 仅路径截断时，`pending.pages` 为空。调用 `pending.finish([])`，从实际写入记录取回完整清单，
  逐项核对审批范围、复查数量及已显示的前缀。无需额外命令。
- 剩余位置截断时，按顺序将 `pending.pages` 内的各组参数交给原目录下同一可信 Sash。
  每 100 处用**验证 ID** 回读一页。确认进程成功并保留完整 JSON，再调用
  `pending.finish(replies)`。缺页、过期、查询不符或行文本被截断时停止。
  最多保存 2,048 处，字节限制可能更早生效。

`show` 仅检查当页涉及的文件是否过期。回执记录复查当时的结果。
若需核对当前工作树，请用原始基线和相同规则重新验证，切勿重跑写入。

默认 `inspect` 支持一页 100 处原词。宿主能完整展示多页结果时，第 2 步可改用
`const pending = query.collect(reply)`。依次用同一 Sash、根目录和状态目录执行
`pending.pages` 中的只读参数，核对退出码并收齐各页原始 JSON。
调用 `pending.finish(replies)` 得到一次完整审阅，再逐项选择和审批。
201 处命中只需用原搜索 ID 补读第 2、3 页。单页时直接调用 `pending.finish([])`。
多页最多支持完整留存的 2,048 处原词，字节限制可能提前生效。两种方式均最多支持
64 个写入文件和 128 个保留行。缺页或超限时，请按
[完整流程](../../docs/edit-host.md#中文)检查原始结果。
