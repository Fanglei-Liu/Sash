# Sash 命令行检查

[English](README.md) · [Agent 试验](trials/README.zh-CN.md) · [历史测量记录](measurements.md)

在临时目录中用合成文件复现搜索结果、排查编辑核验结论，或确认能否完整取回已保存的输出。

完整 Agent 会话的结果见 [1.0 发布时的 Windows 评测](../docs/benchmarks/windows-1.0.zh-CN.md)。
该评测使用 Sash 0.38.1。设计新试验时，请按[配对试验流程](trials/README.zh-CN.md)操作。

## 运行检查

从源码仓库根目录运行。需要 Git、Python 3.9 及以上版本和[从源码构建的 Sash](../docs/install.md)。
已有可信的 Sash 可执行文件时，可以跳过构建，替换下列命令中的程序路径。
脚本只用 Python 标准库，可离线运行。若 `PATH` 中有 ripgrep，搜索脚本也会核对它的结果。

```powershell
cargo build --locked --bin sash
python -B evals/run.py --sash target/debug/sash.exe
python -B evals/exact_faults.py target/debug/sash.exe
python -B evals/output_pages.py target/debug/sash.exe --check
```

Linux 和 macOS 上请改用 `python3` 和 `target/debug/sash`。
每条命令都应以 0 退出。查看各脚本的末尾输出即可确认结果。

| 脚本 | 预期结果 |
| --- | --- |
| [run.py](run.py) | 显示 `normal: 12/12 cases passed` 和 `edge: 8/8 cases passed`。未安装 `rg` 时会提示跳过。 |
| [exact_faults.py](exact_faults.py) | 显示 `PASS`，表示正确替换和三种人为引入的异常都得到了预期判定。 |
| [output_pages.py](output_pages.py) | 显示 `missing_navigation_checks 0`。分页读取标准输出和错误输出时不会重复启动子进程。 |

## 检查范围

[20 个手工标注的样例](cases.py)覆盖已跟踪和未跟踪的路径、忽略规则、UTF-8 与 GBK、
换行符、重复命中和读取不完整等情况。Git 列出候选文件，脚本按编码分组，
把字面路径交给 Git 和 ripgrep，并把字节位置转换成从 1 开始的 Unicode 码点列号，
再逐一核对命中的路径、行号和列号。

针对 Sash，脚本还会检查原文的字节范围、上下文、覆盖情况、异常路径、总数、分页和退出码。
改后复查覆盖等长改写并恢复原时间戳的情况。复查后用原搜索 ID 连续两次读取第 2 页，
确认原始快照内容一致。

### 如何解读结果

在 `run.py` 命令末尾加上 `--json`，可定位失败的样例并查看各次调用的退出码。
有检查失败时，脚本以 1 退出。若子进程的非零退出码符合预期，样例仍会通过。
对于 `verify --expect absent`，[判定结果](../docs/adr/0001-evidence.md)取决于复查取得的证据。

| 复查证据 | 结论 | Sash 退出码 |
| --- | --- | ---: |
| 至少还有一处命中，即使另有文件读不到 | `failed` | 1 |
| 未见命中，但读取不完整或范围为空 | `unknown` | 2 |
| 完整检查了非空范围且没有剩余命中 | `passed` | 0 |

Git 和 ripgrep 的首次搜索及每次复查各有一个退出码列表。列表内按编码排列，
先 `gbk`，再 `utf-8`。空列表表示没有候选文件，未启动搜索。
遇到缺失文件时，ripgrep 可能在返回有效命中的同时报告错误。

## 精确编辑的异常检查

[48 个文件的样例](exact_faults.py)先完成一次正确替换，再分别改动无关行的换行符、
移动一处命中、将一项预期修改加入暂存区。三次异常均保留相同的字面量计数。
前两次应判定字节检查失败，最后一次应判定暂存区检查失败。
每次核验都必须保持当时的 Git 暂存条目不变。

## 复现单项测量

[历史测量记录](measurements.md)列出了各次测量的构建版本、输入、命令和计时范围。
只在同一次测量内比较耗时。这些本地检查无法衡量 Agent 任务的成功率或端到端用时。

| 要核实的问题 | 测量方法与记录 |
| --- | --- |
| 第一次查询能提供哪些证据？ | [字面量搜索](measurements.md#literal-searches) |
| 如何复现单条命令的查找过程？ | [原版工具的搜索步骤](measurements.md#stock-search-procedure) |
| 紧凑 JSON 能减少多少标准输出？ | [紧凑响应](measurements.md#compact-replies) |
| 计划能取到已保存分页以外的命中吗？ | [收集字节范围](measurements.md#collecting-byte-ranges) |
| 什么时候可以合并多次读取？ | [独立行区间](measurements.md#independent-line-ranges) |
| 查看搜索结果后还能选择保留行吗？ | [搜索后选择保留行](measurements.md#choosing-lines-after-the-search) |
| 如何跨版本核对不同解码器的结果？ | [已保存编辑的解码过程](measurements.md#decoding-during-saved-edits) |
| 写入前中止后还能核对什么？ | [中止后检查暂存区](measurements.md#checking-staging-after-a-stop) |
| Git 是否改动了编辑范围以外的字节？ | [Git 补丁与换行符](measurements.md#git-patches-and-line-endings) |
| Git 收到的文件名是否完整？ | [Windows 上的 Git 文件名](measurements.md#git-filenames-on-windows) |
| 接收端收到的字节是否完整？ | [原生程序之间的字节传递](measurements.md#native-byte-transport) |
| 子进程收到的参数数组是否完全一致？ | [原生程序的参数传递](measurements.md#native-argument-handoff) |
| 哪些参数需要通过 JSON 管道传递？ | [PowerShell 命令选择](measurements.md#powershell-command-selection) |
| Git 包装程序增加了多少耗时？ | [Git for Windows 启动开销](measurements.md#git-for-windows-startup) |
| 哪些测量在 0.15.0 正式版上重复过？ | [Windows 0.15.0 发行包](measurements.md#windows-0150-download) |
