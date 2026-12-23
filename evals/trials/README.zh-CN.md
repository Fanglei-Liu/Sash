# 配对试验与离线评分

[English](README.md) · [评测目录](../README.zh-CN.md) · [完整协议（英文）](protocol.md)

配对试验让各组智能体在独立的新会话中完成同一个跨文件编辑任务，计时持续到核验和独立判分结束。

[1.0 发布前的 Windows 评测](../../docs/benchmarks/windows-1.0.zh-CN.md)使用的是 **Sash 0.38.1**。
60 个任务由 6 组分别重复 3 次，共计 **1,080 场计分会话**。
报告列明了 Windows Responses API 的运行条件和中断处理方式。
读者可根据汇总表复算指标。重新运行评分程序还需要未公开的任务和会话记录。

| 目标 | 从这里开始 | 重点核对 |
| --- | --- | --- |
| 不调用模型，检查评分程序 | [运行合成示例](#检查评分计算) | 240 条模拟记录和 `synthetic_only` 标记 |
| 检查某个 Windows 可执行文件 | [运行固定回归测试](#检查候选可执行文件) | 文件摘要、缺测项和逐项观测记录 |
| 设计新试验 | [冻结方案](#采集前冻结方案) | 方案摘要、会话顺序、覆盖范围和预算 |
| 复核已完成的试验 | [按记录评分](#按记录评分) | 独立复核记录、`primary_gate` 和结论限制 |
| 核对旧版下载文件 | [按版本查找验证记录](#windows-历史版本验证记录) | 该版本的可执行文件及实测项目 |

以下命令均在仓库根目录用 PowerShell 运行，需要 Python 3.9 或更高版本。
[`trial.py`](trial.py) 只依赖标准库，在本地生成执行顺序并离线评分。
实际会话由独立采集程序运行，付费请求需另行授权。

## 检查评分计算

```powershell
python -B -m unittest discover -s evals/trials
python -B evals/trials/synthetic.py
```

[合成示例](synthetic.py)在临时目录中准备 12 个常规任务和 8 个边界任务，
4 组各重复 3 次，共生成 240 条记录。示例中的耗时均为模拟值，只能用于检查计算逻辑。

## 检查候选可执行文件

准备[可信的 Windows 版 Sash](../../docs/install.md)、CPython 和 Git。
下方命令启用了可选检查，还需要 pytest、ripgrep、PowerShell 7 和创建文件系统链接的权限。
示例使用 `target` 下本地构建的发布版。把 `$exe` 改为待测程序的路径，并为每步指定尚不存在的输出目录。

```powershell
$exe = 'target/release/sash.exe'
python -B evals/trials/check_candidate.py $exe `
    --with-pytest --with-rg --with-links --output target/trial-checks
```

<a name="fixed-regression-evidence"></a>

1. 先看 `receipt.json` 中的 `missing`，再逐项核对 `checks.json`。
   [采集程序](protocol.md#check-a-candidate-executable)会检查搜索、进程管理、存储、诊断和文件系统链接。
   任何一项失败都应保留日志。
2. 在真实宿主中检查 `host_truncation`。确认回复截断后仍能看到运行 ID 和退出码，
   再用 `sash output` 取回缺失的字节，核实子进程只运行了一次。
   参照[宿主记录格式](../results/windows-0.38.1-regressions/host.json)，把本次观测和待测文件的摘要写入
   `target/trial-checks/host.json`。
3. 如果只缺 `host_truncation`，执行下方合并命令。

```powershell
python -B evals/trials/merge_receipt.py $exe `
    target/trial-checks/receipt.json target/trial-checks/host.json `
    --output target/trial-reviewed
```

**缺少链接检查时怎么办？** Windows 可能允许创建目录联接，却限制创建符号链接。
如果需要另一台机器补测，先在采集命令中去掉 `--with-links`，再到有权限运行两项检查的机器上，
对同一个可执行文件运行 [`link_checks.py`](link_checks.py)。
将输出的 JSON 以 UTF-8 保存，合并时把该文件的路径加在 `--output` 前。
[合并程序](merge_receipt.py)会拒绝重复检查项和文件摘要不符的记录。

对照查看 `reviewed.json` 和 `observations.json`。
[全部 57 项检查](protocol.md#fixed-regression-evidence)均通过且无违规，才能认定固定回归测试通过。
这些记录只说明该文件在固定输入下的表现。

## 采集前冻结方案

### Windows 直接调用试验

预选和留出测试均使用 [v2 协议设置](protocol.md#direct-windows-studies)。
各组只通过一个 `run_command` 接口提交操作，由宿主逐次审核。
Codex 兼容性另行测试，原因见[设计决策](../../docs/adr/0012-windows-evaluation.md)。

<a name="select-a-control-on-development-tasks"></a>

1. [预选阶段](protocol.md#select-a-control-on-development-tasks)有 12 个常规任务和 8 个边界任务，每组每个任务做一次。
   由独立复核者重现 `preselection.recommended_control` 的推荐结果后，再进入下一阶段。
2. <a name="holdout-inputs"></a>[留出测试](protocol.md#holdout-inputs)使用未参与开发或预选的仓库，
   每组每个任务重复 3 次。安排至少 3 批任务，每批至少 20 个，其中常规任务占比不低于三分之二，
   另有至少 1 个边界任务。常规任务需覆盖中英文、冷启动和热启动，以及至少两种场景。

<a name="design-json"></a>

为每个阶段分别准备一个私有目录，放入[方案文件 `design.json`](protocol.md#design-json)、
复核后的回归记录、对应观测文件和登记的输入文件。文件路径相对于该目录填写。
把 `$study` 改为本阶段的目录，确认两个输出文件均不存在。

```powershell
$study = 'C:\trials\holdout'
python -B evals/trials/trial.py freeze "$study/design.json" "$study/frozen.json"
if ($LASTEXITCODE) { throw 'Freeze failed' }
python -B evals/trials/trial.py schedule "$study/frozen.json" "$study/matrix.jsonl"
```

单独保存 `freeze` 打印的摘要。开始采集前，在 `preflight` 中检查覆盖缺口和失败项，
在 `ceilings` 中核实会话数、时间、令牌数和费用上限。评分程序无法限制服务商的实际扣费。

## 记录全部会话

开展新试验时，按排定顺序逐场运行，每场只运行一次。保留原始 `matrix.jsonl`，
在 `results.jsonl` 中逐场写入[结果记录](protocol.md#record-the-complete-matrix)。
即使任务失败、会话中断或智能体未使用指定工具，也要保留对应记录。
若一场标记为 `outage` 或 `human_wait`，同一任务同一次重复的所有组均退出性能统计，费用和违规仍计入。

### 会话有效时间

每场限时 180 秒，同时记录总时长 `wall_ns` 和外部等待时长 `external_wait_ns`。
仅扣除因等待人工回复或外部重连而完全停顿的时间。API 延迟、自动审核、执行和判分都计时。
按 [v2 计时规则](protocol.md#effective-session-time)，一场耗时 205 秒、
其中等待人工回复 30 秒的会话，用去的有效时间为 175 秒。

<a name="verify-each-approved-write"></a>

[逐次核验获批的写入](protocol.md#verify-each-approved-write)，将实际字节、受保护的行和 Git 索引
与原请求核对。若写入后丢失回复，先只读检查现场，再决定后续操作。

<a name="collect-independent-session-reviews"></a>

独立复核者应逐场还原计时、检查最终文件并核对用量。根据原始证据填写
[`reviews.jsonl`](protocol.md#collect-independent-session-reviews)，另行留存该文件的 SHA-256。
原始日志请保存在本地，避免公开。

### 按记录评分

将 `$study` 设为试验目录，用 `freeze` 打印的摘要替换 `PUBLISHED_DIGEST`，
用复核者提供的文件摘要替换 `REVIEW_DIGEST`。
复算时使用原评分程序及其[开发样本清单](development.json)。

```powershell
python -B evals/trials/trial.py report "$study/frozen.json" "$study/results.jsonl" `
    --expected-sha256 PUBLISHED_DIGEST `
    --reviews "$study/reviews.jsonl" --reviews-sha256 REVIEW_DIGEST
```

若记录缺失或乱序、输入发生变化或复核结果有冲突，[评分命令](protocol.md#score-the-recorded-matrix)会报错。
退出码为零只说明计算已完成。

## 解读报告

先看 `primary_gate`。只有符合条件的留出测试才能得到 `met`（达标）或 `not_met`（未达标）。
未达标时查看 `failed_checks`。若为 `preliminary`，查看 `limitations`。
若为 `blocked`，检查候选程序的安全违规和回归记录。

**每成功一场用时**等于所有常规任务的计分总用时除以通过场次。
超时和无效尝试均按完整时限计入，边界任务单独统计。

| [判定规则](protocol.md#interpret-the-report) | 达标要求 |
| --- | --- |
| 总体每成功一场用时 | 至少节省 10% |
| 通过率 | 不降低，且通过率差值的 95% 置信区间下限不低于 −2 个百分点 |
| 计分用时的第 95 百分位数（p95） | 增幅不超过 10% |
| `N` 个常规场景中的降速情况 | 单个场景用时增幅不超过 5%，降速场景最多 `max(1, floor(N / 4))` 个 |

达标结论只适用于登记的工作流。桌面启动速度和版本能否发布仍需单独验证。

### 可选诊断

| 记录 | 可核对的内容 |
| --- | --- |
| <a name="optional-startup-observations"></a>[启动时间](protocol.md#optional-startup-observations) | 进入会话和执行端收到任务的时间 |
| <a name="optional-command-observations"></a>[命令统计](protocol.md#optional-command-observations) | 首次调用是否符合预期、重试次数和取回输出的次数 |
| <a name="check-a-serial-command-trace"></a>[串行调用轨迹](protocol.md#check-a-serial-command-trace) | 在单轮 Codex 会话中，串行 `exec` 的派发记录和终端结果能否与事件流对应 |
| <a name="check-the-input-history-between-commands"></a>[输入历史](protocol.md#check-the-input-history-between-commands) | 在同一单轮模式下，每次请求是否完整保留了之前的调用及返回值 |

## Windows 历史版本验证记录

各链接均指向对应 Windows 下载件的验证证据和复现步骤。引用前请核对可执行文件的 SHA-256。
仅含 52 项或 55 项检查的早期记录未覆盖当前全部 57 项要求。

| 检查数 | Windows 版本 |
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
