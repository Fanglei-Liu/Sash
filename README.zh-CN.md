# Sash

[English](README.md) · [命令参考](docs/cli.md) · [运行演示](docs/demo.md) · [开发进度](docs/PROGRESS.md)

**让 Agent 在 Windows 上传对命令参数，改完代码能查清遗漏。**
Sash 提供原生命令行和四个只读 MCP 工具。复杂参数可以按数组传递，
命令失败后可直接取回上次输出，改名后可区分仍有残留、证据不足和已查完。

[安装 Windows x64 版 Sash 1.0](docs/install.md) · [试试传递空参数和带引号的 JSON](docs/releases/v1.0.0.md#中文)

**写完还要再搜一遍吗？** [0.38.1 示例](docs/releases/v0.38.1.md#中文)说明怎么核对回执，
以及命中次数没变时，怎样查出后续改动。

**只想知道命中位置？** [0.38.0](docs/releases/v0.38.0.md#中文) 可用 `sash find OLD --locations --ascii-json`。
先[检查覆盖范围和翻页状态](docs/cli.md#hit-positions)，再判断是否找全。
默认仍会在本地保存命中原文。加上 `--no-store` 可取消保存，同时也会关闭翻页。

**错误埋在长日志里时**，用 [0.37.0](docs/releases/v0.37.0.md#中文) 的
`sash output ID --find TS2322` 同时查找两路输出。若只知道正常进度行的格式，
可[排除整行匹配的内容](docs/run.md#中文速查)，查看其余记录。

为 Agent 选择一份[项目指引](docs/agents.md#中文)，提供首条命令和核验示例。
只需读取时，参见[只读 MCP 接入方式](docs/mcp.md)。
使用自己的编辑器时，用 `sash guide --agent edits --lang zh` 查看专项指引。
选用独立 Windows 编辑器时，
全部替换或按一个精确行首前缀保留例外可用 `sash guide --agent rename --lang zh`。
其他修改用 `sash guide --agent writer --lang zh`。这些命令只打印指引，配置前请先审核。

**首次为 Windows Agent 配置工具时**，核验 ZIP 后运行
`sash.exe guide --agent writer --local-paths --lang zh`，即可[核对配套编辑器](docs/agents.md#本机路径预览)
并预览两份程序的路径和操作指引。要跨项目复用，可加 `--skill` 预览[个人 Codex 技能](docs/agents.md#可选的个人技能)。
预览不会启动编辑器。路径仅供本机使用，写入仍需逐次批准。

检查了两份文件，为什么只看到一份？[0.34.1 示例](docs/releases/v0.34.1.md#中文)
展示如何核对整个范围的解码情况。没有命中的文件仍参与写后核验。

同一行里既有 `log.id`，又有 `log.id.v2` 时，整行预览会停下。
可以在单独批准的写入命令中用 `--keep-hit` [按原始位置保留一处命中](docs/releases/v0.34.0.md#中文)，
避免重复追加后缀。用 `--keep-file` 整份保留兼容文件，写后仍会核验它的内容。

## 快速试用

下载 Windows x64 压缩包，按[安装说明](docs/install.md)核验文件。自 0.9.0 起，
不确定 Agent 的 PowerShell 如何传参时，可在它实际使用的命令工具中原样运行一次。

```powershell
sash doctor --json --handoff -- a '' b '{"x":"a b"}' c '中文' d 'path with space\'
```

查看 [`handoff`](docs/cli.md#check-the-current-shell-invocation)，了解哪些参数被丢弃或改写。
发现异常时先核对示例，再参考 [JSON 数组传参](docs/run.md#choose-the-argument-source)。
改名时若要连同双引号一起匹配 `"label"`，Windows PowerShell 5.1 和使用 Legacy
模式的 PowerShell 7 可能丢掉引号。从 0.31.0 起可在[审阅和写入时都用 `--terms-stdin`](docs/edit-host.md#中文)。
即使命中次数正确，也要核对实际收到的两个词和命中路径。
从 0.33.0 起，可在审批前选择 [`--receipt --brief`](docs/releases/v0.33.0.md#中文) 缩短成功回执。
错误报告保留原样。写入结果不明时先核对文件和暂存内容，勿重写。

在 Git 根目录搜索。下面的例子假设 `legacy.ini` 采用 GBK。让 Agent 直接接收
[JSON 输出](docs/cli.md#reading-an-observation)，这样在 PowerShell 无法创建输出管道时也能读取结果。

```powershell
sash find OLD_FLAG --encoding 'legacy.ini=gbk' --context 1 --ascii-json
```

检查 `hits`、`issues` 和 `complete`，记下返回的 `id`。用习惯的编辑器修改后，
把下方的 `ID` 换成刚才的值，按原范围复查。

```powershell
sash verify ID --expect absent
```

| 复查结果 | 结论 | 退出码 |
| --- | --- | --- |
| 仍有一处确定命中，同时有文件未读 | 未通过 | 1 |
| 没有命中，仍有文件未读 | 无法确认 | 2 |
| 没有命中，已完整检查 | 通过 | 0 |

用 `sash show ID --page 2` 取回原结果的第二页。文件已变时会提示。
默认检查 Git 跟踪文件的工作区内容。`--scope working` 会加入未被忽略的新文件，
`--scope directory` 可用于 Git 仓库外的目录。

要同时检查旧名称已删除、新名称已出现，可以先用一次搜索记录两项计数，
编辑后在同一次复查中按顺序验证两个条件。即使有文件未读，只要确认旧名称仍存在，复查就会失败。

```powershell
sash find OLD_FLAG --also NEW_FLAG --ascii-json
# Check counts, save this id and edit the files. Replace ID below.
sash verify ID --expect-all absent,present
```

如果要求**只替换指定字面量**，从 0.7.0 起还可用
[`sash verify ID --exact-replacement`](docs/cli.md#verify-an-exact-replacement)。
即使原本就有新名称，误删了含旧名称的整行也能被发现。复查不会修改项目文件。

**多项改名** · 从 0.22.0 起，可用[一次查询同时核验多项改名](docs/cli.md#verify-several-renames-together)。
例如 `sash find --pair A B --pair B C --json` 预期把 `A B` 改为 `B C`，
只有原有的 B 会变为 C。在 Git 根目录加 [`--review`](docs/cli.md#review-the-original-names-in-a-batch)
可按行查看各组旧词，每行只列一次。用自己的编辑器对照原文完成整批修改，
再运行 `sash verify ID --receipt --json`。Python 编辑器每次只接受一对替换。
从 0.23.0 起，Windows 的[独立写入器](docs/edit-host.md#apply-simultaneous-renames-on-windows)
可以按一次批准的多组规则同时改名，并复核全部剩余来源位置。
路径和保留行太多导致命令过长时，可在写入前[按编号审批多项改名](docs/edit-host.md#中文)。
宿主会截断长回复时，可以选用[文件表和编号回执](docs/releases/v0.24.0.md)。
保留完整映射，逐个还原并核对路径后再审批。

使用配套的 1.0.0 模块时，Windows 上的 Node.js 宿主可[一次提交多项改名](examples/review/README.md#一次提交多项改名)，
由审批人核对原文、文件、保留行和预计剩余的每个来源词位置。

两个包可能恰好用了同一个版本号。**编辑前**先确定哪些行要保留。
单组替换的首查结果有 [`baseline.keep_on_verify=true`](docs/cli.md#choose-protected-lines-at-verification)
时，沿用原 ID，在精确复查时为每个保留行加一次 `--keep-line 路径:原行号`。
需要保留行但该标记缺失或为假时，须在编辑前[带上例外重新查询](docs/cli.md#preserve-specific-lines)，
核对计划替换数并改用新 ID。

从 0.10.0 起，编辑前可先看[两项检查](docs/cli.md#verify-an-exact-replacement)。
即使搜索完整，新文本也可能无法用原编码表示。下例从 Git 根目录出发，
在 `src` 内递归选择 Rust 文件。[暂存条目检查](docs/cli.md#preserve-staged-entries)覆盖整个仓库。
从 0.11.0 起，加 [`--hit-pattern 0`](docs/cli.md#keep-locations-for-one-pattern)
可以只保留旧词位置。即使已有数千处新词，也不会挤掉待改行。两个词仍会分别统计。

```powershell
$base = sash find OLD_FLAG --also NEW_FLAG --hit-pattern 0 --scope working --path src -g '*.rs' --compact | ConvertFrom-Json
if (!$base.baseline.exact_ready -or !$base.baseline.index_ready) { throw 'Review the baseline.' }
$base | Select-Object id, counts, hit_capture_complete, has_more, hits | ConvertTo-Json -Depth 6
# Edit the files here.
sash verify $base.id --exact-replacement --same-index --compact
```

`--same-index` 配合 `--exact-replacement` 使用，同时核对替换结果和
[`index_entries.verdict`](docs/cli.md#preserve-staged-entries)。
0.14.0 起还可[单独检查暂存条目](docs/cli.md#check-staging-after-a-stop)。
0.12.0 及更早版本在检查词是否存在时，可能静默跳过要求的暂存区检查。

补丁应用成功后，文件的换行仍可能改变。0.14.0 起会在精确复查失败时尝试
[定位换行变化](docs/cli.md#diagnose-a-line-ending-mismatch)。如果只转换换行就能匹配
预期的完整文件摘要，`replacement.mismatches` 中会给出转换方向。文件保持原样。

编辑前看 `hit_capture_complete` 确认旧词位置是否留全。只有在 `has_more` 为真
且拿到结果 ID 时，才能取回后续页。
`counts` 按旧名、新名的顺序给出计数。[精简回复](docs/cli.md#compact-replies)在完整复查
通过时省略重复的命中行。用新结果 ID 调用 `show` 可取回保留的完整页面。

**0.19.0 新增** · 用 `--suffix .ini --encoding-path legacy=gbk` 搜索各级目录的
INI 文件，仅对 `legacy` 下选中的文件按 GBK 解码。旧版 `--encoding`
规则以 `./` 开头时可能漏报，请[核对范围后重新搜索](docs/encoding.md#中文)。
若所有文件必须是 UTF-8，请[在审阅前指定编码](docs/encoding.md#中文)。
自动解码也接受带 BOM 的 UTF-16，即使这些文件没有命中。

从 0.18.0 起，完成已批准的修改后，用原始搜索 ID 运行
`sash verify ID --receipt --ascii-json`。只为搜索后选定的例外加 `--keep-line`，
已在搜索中指定的保留行无需再传。
[复查回执](docs/cli.md#get-every-verified-location-in-one-response)列出所有改动文件和
剩余旧词的位置，包括新名称中的旧词。请核对范围、字节和暂存条目的检查结果。
缺少回执时请先查看已有证据，切勿为补全输出重复写入。

仅搜索时用 `sash find OLD --ascii-json` 加所需筛选条件。
审阅替换时即使只看旧词所在行，也要同时传入新旧词。
命中跨多页或多行内容相同时，可用
`sash find OLD --also NEW --review --context 1 --ascii-json`。
[原生审阅](docs/cli.md#review-all-old-lines-together)按文件和行汇总旧词的所有列号，
相邻行只展示一次。用原始 ID 生成计划和复查，无需 Node.js。

**0.20.0 新增** · 任务明确要求全改或按行首保留时，可加
[`--preview-all` 或 `--preview-keep-prefix`](docs/cli.md#preview-a-literal-rule)，
对照原文确认次数、文件和保留行。[只读 MCP](docs/mcp.md#一次审阅和一次复查)
也可在修改前取得完整审阅，改后一次取回核验结果和剩余位置。写入仍由宿主单独获准后执行。

例如，要审阅各级目录下的 `.ini` 文件，包含未被忽略的新文件，并保留
从行首精确匹配 `# keep` 的整行，可以运行

```powershell
sash find OLD --also NEW --suffix .ini --scope working --review --brief --preview-keep-prefix '# keep' --ascii-json
```

出现 `preview.unavailable` 时停下。对照原文确认次数、文件和保留行。
ID 不保存例外，写入时须逐项传入获批的 `--keep-line`。
即使某个文件全部命中都要保留，也要指定保留行，同时从 `--write` 中去掉该文件。

从 0.13.0 起，字节核对通过时还会返回 [`edit_summary`](docs/cli.md#report-the-changed-files)。
列出改动路径和剩余旧词位置前，请先检查各自的截断标记。

用 `sash changes --json` 查看已暂存和未暂存的变动。
从 0.25.0 起，在可信 Git 根目录运行 `sash read src/lib.rs --changes --ascii-json`，
可[一次查看文件和变动](docs/cli.md#read-files-and-check-changes-together)。
即使其中一项失败，也请检查两项结果。使用 0.24.0 时需分开运行。

从 [0.29.0](docs/releases/v0.29.0.md) 起，事先不知道文件名时，可在 `find --review` 后加
[`--read-matches`](docs/cli.md#read-files-discovered-by-a-review)，
同时读取命中旧词的文件首页，最多 16 份。含保留行在内的原文可能有敏感信息。
0.28.0 需先审阅，再用 `--if-unchanged ID` 读取这些文件。

从 0.26.0 起，已知文件和替换规则时，可在 `find --review` 后加 `--read-paths`，
[审阅时一起读原文](docs/cli.md#read-named-files-with-a-review)。最多明确指定 16 份文件。
审阅编号在 `proposal.id`，写入仍需单独批准。
从 [0.27.0](docs/releases/v0.27.0.md) 起，短行较多时可用 `--lines 250` 调大首屏行数。
从 0.28.0 起，若宿主限制回复字节数，可改用
[`--page-bytes 16384`](docs/releases/v0.28.0.md) 限制整份 JSON。
按 `next_line` 用同一编号续读，文件已变化时停下。
还需要修改后原文时，在申请批准前给 Windows 写入命令加上 `--read-written`。

用 `--commit` 加完整哈希可检查[指定 Git 提交](docs/cli.md#inspect-the-exact-bytes-of-an-existing-git-commit)。
复查该结果时仍读取原提交，工作区的新编辑不会改变结论。

**隐私** · 查询和匹配片段以明文保存在本机。使用 `--no-store` 跳过保存。详见[范围与存储限制](docs/cli.md)。

**0.15.0 新增** · 需要跨多页替换时，一次搜索即可取得
[完整字节区间和预期摘要](docs/cli.md#plan-literal-edits)。写入仍由宿主控制。
[可运行示例](scripts/plan-demo.py)只改动自行创建的临时仓库。

**Windows 编辑器** · 审阅搜索结果后，单独批准确切文件、次数和例外行。
独立的 [`sash-edit.exe`](docs/edit-host.md#中文) 在同一进程内生成计划、写入和复查，
无需 Python。简短回执列出改动路径、全部旧词残留位置和 Git 暂存条目核对结果。
仍可选用原有 Python 脚本。审批前选定一个编辑器。请先备份并停止其他写入者，
中断可能留下部分修改，不能为了取回执重复写入。

**按编号审批** · 遇到带空格、方括号或中文的路径，可核对完整路径后
[按文件编号选择](docs/edit-host.md#中文)。请使用同一份 1.0.0 压缩包里的两个程序。
0.21.0 下载版仍使用完整路径。

开发 Agent 宿主时，可参考 [Node.js 示例](examples/review/README.md#中文)。
压缩包的 `review/` 目录包含运行所需的模块。
宿主可先收齐多页命中。调用方按编号选择文件，审批时展示完整路径，复查通过后可直接取得改动清单和剩余位置。
结果清单被截断时，可只读补全，无需再次写入。已有明确搜索表单和读取授权时，
宿主也可[在交付任务时附上完整审阅](examples/review/README.md#中文)，省去一次请求。
普通改名可用[会话示例](examples/review/README.md#中文)保留原查询，
由宿主的审批界面确认完整命令后调用编辑器一次。程序会原地写入，请先备份。
规则明确时，可信界面也可[同时展示原文和待执行命令](examples/review/README.md#在同一界面核对原文和待执行命令)，
由审批者另行确认具体文件、次数和例外行。
任务只要求替换一遍时，即使新词内部或拼接处仍有旧词，宿主也能
[提前列出并逐一核对这些位置](examples/review/README.md#每处原始命中只替换一次)。
在 Windows 上可按可信绝对路径[指定原生编辑器](examples/review/README.md#在-windows-会话中使用原生编辑器)。
宿主需提供自己的审批界面。

## 测试失败后直接查原记录

从 PowerShell 7 调用 Windows PowerShell 5.1 时，如果突然找不到内置命令，
先[检查子进程的模块路径](docs/run.md#windows-powershell-找不到内置命令)。

用[本地执行命令](docs/run.md)启动已授权的程序，分别保留标准输出和错误输出。
`sash output` 按字节位置读取，`sash diagnose` 定位 pytest 和 Rust 测试中的失败。
从 0.22.0 起可[直接显示断言原文](docs/run.md#read-a-failing-assertion-directly)，并给出原始流与字节范围。
长日志可在运行前加 [`--focus`](docs/run.md#focus-on-failures-inside-a-long-log)，额外保留中间的失败线索。
0.14.0 起可把[完整保留的标准输出](docs/run.md#send-saved-stdout-as-bytes)按原始字节交给
另一个已授权的程序，避免 Windows PowerShell 管道改动编码或换行。
读取旧记录不会再次启动程序。长日志可在 `run` 时加入 `--tail-bytes 65536`，
从 `tail_evidence` 查看末尾线索。首尾间未保留的字节会明确标出。

## 只读接入

使用 `sash guide --lang zh` 查看示例，也可接入[只读 MCP](docs/mcp.md)。
用 `sash read a.txt b.txt --lines 40` 同时读取多个文件，拼接多次读取结果前请核对内容哈希。

0.14.0 起可[一次读取多个行段](docs/cli.md#read-different-ranges-together)。例如
`sash read --range a.rs:9-14 --range b.ini:23:gbk` 同时读取六行 Rust 和一行 GBK 配置。
加上 `--if-unchanged ID` 时省略编码，由上次搜索提供编码规则并核对完整文件摘要。
已变化或有检查缺口的文件不返回文本，其他范围仍可用。

## 验证范围

[Windows 历史测试](docs/comparison.md#stock-command-line-search)仅计量
Sash 0.23.0 和 fastsh 1.5.0 各执行一条搜索命令的耗时。
两者都找全了预期的命中行，24 组配对均由 fastsh 先完成。
另有 [20 个搜索样例](evals/README.md#what-gets-checked)和[判定规则](docs/adr/0001-evidence.md)
说明如何核对搜索覆盖范围。
[配对实验](evals/recheck.md)比较了对同一批 48 个文件分别复查两次和合并复查一次的命令行耗时。
这些检查无法证明整个 Agent 会话的耗时会缩短。Sash 支持字面文本和逐行正则表达式。文本检查无法证明行为迁移完成。

## 项目与设计

[Fanglei Liu](https://github.com/Fanglei-Liu) 主导 Sash。
[Jiayue Zhao](https://github.com/Yue3335) 共同设计了[搜索范围与编码规则](docs/adr/0002-search-coverage.md)、修改后复查和只读 MCP 接口。

[贡献指南](CONTRIBUTING.md) · [安全报告](SECURITY.md) · [变更记录](CHANGELOG.md) · [MIT 许可](LICENSE)
