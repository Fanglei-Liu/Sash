<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/sash-dark.svg">
    <img alt="Sash" src="docs/media/sash-light.svg" width="280">
  </picture>
</h1>

<p align="center"><strong>从第一条命令到最后一次核验，Sash 让 AI 编程智能体在 Windows 上开发得更快。</strong></p>

<p align="center">
  <a href="https://github.com/Fanglei-Liu/Sash/releases/tag/v1.0.0"><img alt="Windows x64 · v1.0.0" src="https://img.shields.io/badge/Windows_x64-v1.0.0-1467bd"></a>
  <a href="docs/install.md#scoop"><img alt="Scoop · 项目自维护软件源" src="https://img.shields.io/badge/Scoop-project_bucket-3566a8"></a>
  <a href="https://github.com/Fanglei-Liu/Sash/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Fanglei-Liu/Sash/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="docs/mcp.md"><img alt="MCP · read-only" src="https://img.shields.io/badge/MCP-read--only-007e72"></a>
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-526480"></a>
  <a href="https://doi.org/10.5281/zenodo.25586837"><img alt="Sash 项目的 Zenodo DOI" src="https://zenodo.org/badge/DOI/10.5281/zenodo.25586837.svg"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong> · <a href="#性能与正确率">性能</a> · <a href="#设计与灵感">设计</a> · <a href="#快速上手">快速上手</a> · <a href="docs/install.md">安装</a> · <a href="docs/cli.md">命令参考</a> · <a href="https://github.com/Fanglei-Liu/Sash/issues">反馈</a>
</p>

[![改名复查。先发现 GBK 文件中漏改的一处旧名。全部替换后还有文件无法解码，直到三份文件都能读全，复查才通过。](docs/media/rename.zh-CN.gif)](docs/demo.md)

**搜到零处，就能确认旧名全改完了吗？** 这段[约 14 秒的演示](docs/demo.md)里，命中数两次变成零。第一次还有一份文件无法解码，第二次才有把握确认旧名已消失。动画根据实际命令行结果制作，可用[演示脚本](scripts/demo.py)在临时仓库中复现。

## 性能与正确率

> **比较说明**　Sash 的设计得益于前人的探索。我们尊重并感谢下列工具的作者，他们有很多令人印象深刻的设计，让我能站在巨人们的肩膀上继续工作。

**版本说明**　实测的 **Sash 0.38.1** 与正式版 [Sash 1.0.0](docs/releases/v1.0.0.md#中文) 的 Rust 源码一致。1.0.0 的 Windows 下载包[另行通过了 57 项检查](evals/trials/protocol.md#windows-100-receipt)。

**使用 Sash 的智能体通过了 180 场测试中的 162 场。** 合并常规任务和边界任务后，Sash **每成功一场用时 47.98 秒**。其他工具中用时最少的是 LocalForge（126.63 秒），Sash 比它少用 62.11% 的时间。

| 参评配置 | 所有任务成功数 | 每成功一场用时（秒） |
| --- | ---: | ---: |
| **Sash 0.38.1** | **162/180** | **47.98** |
| [LocalForge 1.11.0](https://github.com/takattowo/localforge-mcp) | 153/180 | 126.63 |
| [Sill 0.6.4](https://github.com/lemonadesaltbagel/sill) | 133/180 | 126.72 |
| [fastsh 1.5.0](https://github.com/QwinkleTee/fastsh) | 101/180 | 177.20 |
| [win-shell-mcp 0.2.0](https://github.com/1072636071/win-shell-mcp) | 49/180 | 529.31 |
| Windows 原生 | 36/180 | 721.52 |

[![六条进度条以 40 倍速同时出发。Sash 最先完成，LocalForge 和 Sill 几乎同时完成，随后依次是 fastsh、win-shell-mcp 和 Windows 原生组。](docs/media/benchmark.zh-CN.gif)](docs/benchmarks/windows-1.0.zh-CN.md#全部任务)

[![配置和文档任务中，Sash 比 LocalForge 分别节省 70.4% 和 57.9% 的时间。API 变更和依赖变更中，Sash 比 Sill 分别节省 43.9% 和 36.7% 的时间。](docs/media/savings.zh-CN.png)](docs/benchmarks/windows-1.0.zh-CN.md#各类任务的表现)

**怎么看这两张图？** 动画每轮 20 秒，以 40 倍速同步展示六组的[每成功一场用时](docs/benchmarks/windows-1.0.zh-CN.md#全部任务)，即全部 180 场的计分总用时除以成功场次。第二张图只看四类常规任务，展示 Sash 相比每类中最快的其他工具节省了多少时间。

计时包含失败尝试、模型响应、网络和工具调用时间。Windows 原生组配有 PowerShell 7.7、.NET、ripgrep 和 Git for Windows。

**比较有哪些局限？** 这些数据只展示特定 Windows 编辑流程中的表现，不能用来评价各项目的整体优劣。宿主审批对各组的拦截次数不同，Windows 原生组受影响尤其明显。LocalForge 比 Sash 多通过 3 场边界任务，Sill 在 API 变更和依赖变更中分别多通过 1 场和 3 场。[发布评测](docs/benchmarks/windows-1.0.zh-CN.md)对常规任务单独计分，并列出中断、拦截记录和置信区间。核验方法见[评测指南](evals/README.zh-CN.md)。

## 设计与灵感

重新搜一次很容易。**难的是复查时还在问同一个问题。** 在本次使用的原版接口中，我们没有找到一条现成操作，能同时重用原始选区和解码规则、报告没读到的文件，并按原始字节和暂存状态核对改名。其他工具可以组合多步操作完成其中部分检查。

| 智能体要回答的问题 | Sash 如何核实 |
| --- | --- |
| 空参数、内嵌引号和末尾反斜杠传对了吗？ | [核对实际收到的参数](docs/releases/v1.0.0.md#中文)。遇到终端改写参数时，可用 JSON 数组传入。 |
| 测试在哪里失败？ | [分开保存标准输出和错误流](docs/run.md)。按运行编号读取字节、搜索日志或定位 pytest 和 Rust 测试失败。输出被截断时保留缺口。 |
| 改名覆盖了选区内的所有文件吗？ | [重放原始查询](docs/adr/0002-search-coverage.md)。文件读不全时，零命中也可能得到 `unknown`。没有命中的文件仍在核验范围内。 |
| 是否改到了其他内容？ | [核验精确替换](docs/cli.md#verify-an-exact-replacement)，比对预期字节。加上 `--same-index` 还能核对 Git 暂存条目。文本检查通过后，仍需测试程序行为。 |

[按字节规划替换](docs/adr/0006-byte-plans.md)的设计参考了 [ripgrep 的替换预览](https://github.com/BurntSushi/ripgrep/blob/master/GUIDE.md)、[sd](https://github.com/chmln/sd) 和 [Git 的补丁检查](https://git-scm.com/docs/git-apply)。Sash 将解码后的命中映射回原文件的字节范围，保留未触及的字节，修改后再比对预期文件摘要。遇到 BOM、混合换行或 GBK 文本时，这能帮助发现意外改写。

命令行程序用 Rust 编写，通过 `encoding_rs` 解码，用 `sha2` 计算摘要。[可选的 Windows 写入器](docs/adr/0008-windows-writer.md)需单独授权。[MCP 服务](docs/mcp.md)只提供 `sash_find`、`sash_show`、`sash_read` 和 `sash_verify` 四个只读工具，不能启动写入器或执行命令。

## 快速上手

**通过 Scoop 安装。** 在 Windows x64 上用 PowerShell 添加 Sash 项目维护的[软件源](https://github.com/Fanglei-Liu/Sash/blob/main/bucket/sash.json)。

```powershell
scoop bucket add sash https://github.com/Fanglei-Liu/Sash
scoop install sash/sash
sash --version
```

需要核验配套编辑器时，请使用[实际版本目录](docs/install.md#scoop)。

**手动安装。** [下载 Windows x64 压缩包和 SHA256SUMS](https://github.com/Fanglei-Liu/Sash/releases/tag/v1.0.0)。程序尚未做 Windows 代码签名，请按[安装指南](docs/install.md#zip)核对摘要、构建来源和程序配对。指南也涵盖升级、回退和卸载。

**1. 在可信 Git 仓库根目录搜索。** 沿用安装时的 PowerShell 会话，换成仓库中的实际名称。仅当 `legacy.ini` 确实采用 GBK 编码时才保留对应参数。默认搜索 Git 跟踪文件在工作区中的当前内容。

```powershell
$before = sash find OLD_FLAG --encoding 'legacy.ini=gbk' --context 1 --ascii-json | ConvertFrom-Json
$before | Select-Object id, total, complete, hits, issues
```

**2. 查看命中和未读文件，再用自己的编辑器改名。** 保持工作目录和私有状态目录不变，用最初的搜索编号检查旧名是否还在。

```powershell
if (-not $before.id) { throw 'No saved search. Check the original result.' }
sash verify $before.id --expect absent --ascii-json
```

| 结论 | 退出码 | 接下来做什么 |
| --- | ---: | --- |
| `failed` | 1 | 至少有一处漏改，检查对应文件。 |
| `unknown` | 2 | 检查报告中的缺口，暂时无法确认旧名已消失。 |
| `passed` | 0 | 覆盖范围内已无旧名，接下来运行项目测试。 |

**3. 只运行一次，随时回看。** 下面只启动一次 Git，然后读回已保存的标准输出的前 256 字节。工作区干净时，输出为空很正常。

```powershell
$git = (Get-Command git.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
$run = sash run --ascii-json -- $git status --short | ConvertFrom-Json
if ($run.id) { sash output $run.id --stream stdout --offset 0 --length 256 --ascii-json }
```

结果异常时，查看 `$run.code`、`$run.stderr` 和 `$run.storage_error`。命令执行成功后，保存输出仍可能失败。切勿为了找回日志重复执行写入。

### 接入智能体

- [选择命令行指引](docs/agents.md#中文)或[接入只读 MCP 客户端](docs/mcp.md)。只授权一个工作区，保持宿主隔离。
- [审阅编辑计划](docs/edit-host.md)或[在 Node.js 中接入审批回调](examples/review/README.zh-CN.md)。将状态目录放在仓库外，妥善保管可能含敏感信息的路径、片段和日志。
- [运行四步演示](docs/demo.md) · [从源码构建](docs/install.md#from-source--源码构建) · [查看发布检查](evals/trials/README.zh-CN.md) · [报告安全问题](SECURITY.md)

[Fanglei Liu](https://github.com/Fanglei-Liu) 主导 Sash 的开发。[Jiayue Zhao](https://github.com/Yue3335) 参与设计了搜索范围、解码规则、修改后核验和只读 MCP 接口。

**引用 Sash。** 如果研究使用了 1.0.0 版，请引用 [Zenodo 上的该版本源码](https://doi.org/10.5281/zenodo.25586838)。如果只需介绍 Sash 项目，请使用[项目 DOI](https://doi.org/10.5281/zenodo.25586837)。

[更新日志](CHANGELOG.md) · [开发记录](docs/PROGRESS.md) · [第三方声明](THIRD_PARTY_NOTICES.md) · [MIT 许可证](LICENSE)
