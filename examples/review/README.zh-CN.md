# 在 Node.js 中审批 Sash 编辑

[English](README.md) · [API 参考](api.md#中文) · [写入器使用条件](../../docs/edit-host.md#中文) · [会话源码](session.cjs)

可信的 Node.js 应用可以列出带编号的命中位置，让用户选择保留行，再展示完整命令供审批。
会话只启动一次获批的写入器，随后对照原始审阅核验改动文件、剩余命中和 Git 暂存条目。

**写入器会原地修改文件。** 请先备份所有文件的当前内容，包括尚未提交的改动，
并停止其他写入操作。写入器不会自动回滚。

## 运行演示

在可信的源码仓库根目录运行。需要 Node.js 20 及以上版本、Git、Python 3.9 及以上版本，
以及[从源码构建的 Sash](../../docs/install.md)。无需安装 npm 包。
已有配套的 Sash 可执行文件时，可以跳过构建并替换程序路径。

```powershell
cargo build --locked --bin sash
node --test examples/review/review.test.cjs
node examples/review/demo.cjs target/debug/sash.exe python
```

Linux 和 macOS 上请把最后两个参数改成 `target/debug/sash python3`。
[演示程序](demo.cjs)在两个临时 Git 仓库中运行 [Python 写入器](../../scripts/sash-edit.py)。
第一份回执显示 `edits: 2`、一处保留命中和 `indexSame: true`。
第二次在审阅后改动一个文件，输出 `PASS refusal after file drift` 表示写入器拒绝了整批写入，
两个目标文件均保持写入器启动前的内容。

## 在同一次会话中审批并执行改名

Windows 1.0.0 压缩包的 `review/` 目录中有五个模块。请把
[session.cjs](session.cjs)、[prepare.cjs](prepare.cjs)、[review.cjs](review.cjs)、
[paths.cjs](paths.cjs) 和 [pairs.cjs](pairs.cjs) 一起放在项目之外，使用配套的 CLI 和写入器。

下例中 `rename` 的两个参数都由应用提供。调用前先取得指定范围的读取授权。
将 `sessionPath` 和 `sash` 设为可信的绝对路径，`cwd` 设为 Git 根目录。
固定 `env` 中的环境设置，确保能找到可信的 Git，并将 `SASH_STATE_DIR`
设为项目外私有目录的绝对路径。整个会话期间，由宿主掌握工具、状态目录和审批回调。

### 在 Windows 会话中使用原生编辑器

将 `nativeEditor` 设为[同一份已核验压缩包](../../docs/install.md)中 `sash-edit.exe` 的绝对路径。
请使用本地固定磁盘。若使用 [Python 写入器](api.md#在同一次会话中审批并执行改名)，
省去 `nativeEditor`，改用 `python` 和 `editor` 分别指定 Python 和 `sash-edit.py` 的绝对路径。
读取前选定一种写入器。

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

1. **选择文件和保留行。** `ui.selectMatches` 把整个审阅作为不可信纯文本展示，
   包括 ID、文件编号、编码、原文和命中坐标。编号、行号和列号均从 1 开始。显示不全时停止。
2. **审批命令。** `ui.confirmCommand` 须展示完整查询、工作目录、程序、参数数组和剩余命中的判定规则。
   只有独立审批后返回布尔值 `true` 才允许执行本次命令。拒绝、取消或审批失败后也不能重用有效选择。
3. **核验回执。** 核对 `id`、`verificationId`、`changed`、`edits`、`checkedFiles`、
   `indexSame` 和 `remaining` 中的每个坐标。回执记录本次编辑完成时的结果。项目测试仍需另行运行。

例如，文件 1 的两处命中都在第 2 行，文件 2 有一处要修改的命中。
选择 `{id, expect: 1, write: [2], keep: [[1, 2]]}` 会保留文件 1 第 2 行的两处命中。
使用界面展示的原始 ID。整份保留的文件不列入 `write`。仅在 `allowKeep` 为真时才能选择保留行。

## 选择替换规则

默认策略 `onlyKept` 要求只有保留行上的旧词可以留下。
如果新词包含旧词，会话会在搜索前拒绝请求。
如果替换可能在拼接处重新生成旧词，会话会在审批前停止。

### 每处原始命中只替换一次

任务明确要求只替换一遍时，读取前由可信宿主在 `start` 或 `propose` 的配置中设置
[`matchPolicy: "replaceOnce"`](api.md#每处原始命中只替换一次)。
例如，把 `assets///` 中的 `assets//` 换成 `assets/`，结果是 `assets//`。
审批时展示 `expectedRemaining` 中的每个预计位置，回执中的坐标必须全部相符。

### 在同一界面核对原文和待执行命令

任务明确要求全部替换 `{all: true}`，或按精确行首保留整行，例如 `{keepPrefix: "# legacy"}`，
才使用 [`propose`](api.md#在同一界面核对原文和待执行命令)。
宿主的 `chooseAndApprove` 展示规则、原文和完整命令，再返回独立确认的
`{id, expect, write, keep}`。全改也须明确给出 `keep: []`。需要结合上下文判断的例外请用两步会话。

### 一次提交多项改名

Windows 上的 [`proposePairs`](api.md#一次提交多项改名) 对原始命中同时应用 2 到 8 组字面量规则，
可用于名称互换或 `item → product_name`、`product_name → display` 这样的连续改名。
使用 `nativeEditor`，省去 `matchPolicy`，并审阅全部预计剩余位置。
有来源词未出现或原始命中范围重叠时，请求会停止。

## 单独接入各个步骤

[review.cjs](review.cjs) 只构建参数数组和检查响应，不启动进程。
由宿主检查退出码、完整展示数据、单独取得写入授权，再以 `shell: false` 执行写入器。

| 宿主任务 | API |
| --- | --- |
| 明确路径后执行一次已授权的读取。读取整个根目录时传 `paths: []`。 | [`prepare`](api.md#单独准备审阅) |
| 预览字面量规则。草稿不能授权写入。 | [`preview`](api.md#预览修改范围) |
| 分两次宿主调用取得完整审阅和完整回执。 | [`reviewQuery(input).native`](api.md#选择和复查) |
| 核对只剩保留位置上的旧词。 | [`selectKept`](api.md#核对保留位置) |
| 构建分页搜索，再把选定的文件编号展开为参数。 | [`reviewQuery`](api.md#按文件编号选择) |
| 超过 100 处命中时，用原始搜索 ID 收齐各页。 | [`collect`](api.md#审阅多页结果) |
| 成功回执的清单被截短时恢复完整结果。回读剩余位置要用核验 ID。 | [`readback`](api.md#恢复截短的回执) |

## 停止条件

遇到读取缺口、文本裁剪、结果过期或响应异常时，请停止操作。
单规则审阅最多支持 2,048 处完整留存的命中、64 个写入目标和 128 个保留行。
字节限制可能更早生效。

**回执丢失时，写入可能已经完成。** 如有 `error.report`，请私下保留。
检查 `phase`、`written`、`partial_path`、核验 ID、工作树文件和 Git 暂存区。
切勿为找回响应而切换编辑器或重复写入。

### Windows 命令长度

[`SASH_WINDOWS_COMMAND_TOO_LONG`](api.md#windows-命令长度) 表示整条命令超过 32,767 个
UTF-16 单元的上限，计算时包括引号和末尾的 NUL。该条命令尚未启动。
编辑清单过长时，可通过[按文件编号选择的 Windows 命令](../../docs/edit-host.md#中文)重新完整审阅并单独批准。

## 运行集成测试

使用[演示](#运行演示)所列的源码仓库和工具。测试使用临时仓库，部分样例会创建链接来验证拒绝行为。

```powershell
node examples/review/readback.test.cjs target/debug/sash.exe python
node examples/review/pages.test.cjs target/debug/sash.exe python
node examples/review/native.test.cjs target/debug/sash.exe python
node examples/review/prepare.test.cjs target/debug/sash.exe python
node examples/review/session.test.cjs target/debug/sash.exe python
```

如需测试 Windows 写入器，请同时构建两个程序，再运行专用测试。

```powershell
cargo build --locked --bin sash --example sash-edit
node examples/review/writer.test.cjs target/debug/sash.exe target/debug/examples/sash-edit.exe
```
