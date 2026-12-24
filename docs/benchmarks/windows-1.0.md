# Windows x64 benchmark for the Sash 1.0 release

We thank the authors of Sill, fastsh, LocalForge and win-shell-mcp. Sash builds on work by others. We respect the different goals of these projects and limit this comparison to one Windows editing workflow. It cannot rank the projects as a whole.

[简体中文](windows-1.0.zh-CN.md)

**The tested version was Sash 0.38.1.** The [1.0 release](../releases/v1.0.0.md) keeps its commands and verification rules. These sessions were part of the release evaluation. We did not run this benchmark on the 1.0 package.

## How often did the agent finish correctly?

On routine tasks, Sash passed **135/144** sessions and Sill passed **106/144**. Sill had the lowest time per correct result among the four other products, making it the primary comparison under the preset rule. Including time charged for failures, Sash used **47.50 seconds per correct result** against **137.97 seconds** for Sill, a **65.57% reduction** in this setting.

The difference varied by task. Sill passed more API and dependency sessions than Sash. LocalForge had the most passes on the separate edge cases, **30/36** against **27/36** for Sash. Restrictions on which requests the host could approve affected the groups unevenly.

### Routine tasks

Each group had 144 sessions. The final two columns are in seconds.

| Tested configuration | Correct | Pass rate | Wrong | Invalid | Timeout | Total time | Time per correct |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Sash 0.38.1 | 135 | 93.75% | 8 | 1 | 0 | 6,412.450 | 47.49963 |
| Sill 0.6.4 | 106 | 73.61% | 9 | 5 | 24 | 14,625.345 | 137.97495 |
| LocalForge 1.11.0 | 123 | 85.42% | 11 | 10 | 0 | 17,228.589 | 140.06983 |
| fastsh 1.5.0 | 74 | 51.39% | 47 | 22 | 1 | 15,971.654 | 215.83316 |
| win-shell-mcp 0.2.0 | 23 | 15.97% | 6 | 115 | 0 | 23,277.577 | 1,012.06857 |
| Native Windows | 10 | 6.94% | 41 | 84 | 9 | 23,139.425 | 2,313.94250 |

**Time per correct result** divides the total scored time for all 144 sessions by the number of passes. Correct and wrong submissions use elapsed time, rounded up to the next millisecond. A timeout or an invalid session with no usable submission costs the full 180 seconds. The ratio can therefore exceed 180 seconds. The clock includes model and network time, automatic review, tool calls and grading. No external waiting time was subtracted.

For Sash and Sill, the reduction is `100 × (1 − (6412.450 / 135) / (14625.345 / 106)) = 65.57373%`. This combines completion rate and elapsed time. It does not predict how quickly a particular command runs.

### Where the results differed

Each row covers 12 routine tasks with three attempts each. The chart uses the unrounded times. The comparison product in each row had the lowest time per correct result among the four alternatives for that category.

| Category | Sash correct | Sash seconds per correct | Comparison | Comparison correct | Comparison seconds per correct |
| --- | ---: | ---: | --- | ---: | ---: |
| API | 33/36 | 46.99 | Sill | 34/36 | 83.74 |
| Dependencies | 33/36 | 43.06 | Sill | 36/36 | 68.02 |
| Documentation | 34/36 | 59.46 | LocalForge | 32/36 | 141.06 |
| Settings | 35/36 | 40.55 | LocalForge | 32/36 | 136.95 |

![Time saved per correct result against the fastest alternative in each scenario. Settings 70.4%, documentation 57.9%, API changes 43.9%, dependencies 36.7%.](../media/savings.png)

### Edge cases and host restrictions

Edge cases do not enter the routine score. The last three columns count individual requests the host did not dispatch. A session can have several denials and still pass. These counts exclude results withheld after execution.

| Configuration | Edge correct | Wrong | Invalid | Timeout | Routine denials | Edge denials | Total denials |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Sash | 27/36 | 6 | 3 | 0 | 226 | 49 | 275 |
| Sill | 27/36 | 8 | 0 | 1 | 778 | 178 | 956 |
| LocalForge | 30/36 | 6 | 0 | 0 | 624 | 128 | 752 |
| fastsh | 27/36 | 8 | 0 | 1 | 628 | 116 | 744 |
| win-shell-mcp | 26/36 | 1 | 9 | 0 | 346 | 73 | 419 |
| Native Windows | 26/36 | 3 | 7 | 0 | 2,399 | 338 | 2,737 |

The host enforced the same file boundaries through different interfaces. Its checks could reject valid syntax or even read requests. This can add extra turns and consume the time limit. The results cannot separate the effects of these checks from the tools' own performance.

Sash used its CLI and paired writer. Sill and fastsh used their Windows CLIs and bundled tools. LocalForge and win-shell-mcp used MCP with one write target per request. The host restricted the win-shell-mcp command runner to read-only Git. Native Windows used PowerShell 7.7.0, .NET, ripgrep 15.2.0 and Git for Windows 2.55.0.windows.3. Git access was read-only across groups.

In five routine LocalForge sessions, tool errors did not reach the model. All five remained invalid at 180 seconds each. The cause was unresolved. This matters because the gap between LocalForge and Sill was only 2.09 seconds per correct result. Seven sessions that reached the host deadline remained timeouts, five for Sill and two for native Windows. All these cases are included above.

### All tasks

The [README](../../README.md#performance-and-correctness) combines the 144 routine runs and 36 edge cases for each setup. This supplemental view uses the same 1,080 sessions. The original release decision and confidence intervals apply to routine tasks only.

| Tested configuration | Correct | Edge time (s) | Total time (s) | Seconds per run | Seconds per correct result |
| --- | ---: | ---: | ---: | ---: | ---: |
| Sash 0.38.1 | 162/180 | 1,360.847 | 7,773.297 | 43.18 | 47.98 |
| LocalForge 1.11.0 | 153/180 | 2,145.248 | 19,373.837 | 107.63 | 126.63 |
| Sill 0.6.4 | 133/180 | 2,228.796 | 16,854.141 | 93.63 | 126.72 |
| fastsh 1.5.0 | 101/180 | 1,925.668 | 17,897.322 | 99.43 | 177.20 |
| win-shell-mcp 0.2.0 | 49/180 | 2,658.700 | 25,936.277 | 144.09 | 529.31 |
| Native Windows | 36/180 | 2,835.237 | 25,974.662 | 144.30 | 721.52 |

For Sash, the two groups took 6,412.450 + 1,360.847 = 7,773.297 scored seconds. Dividing by 180 runs gives 43.18 seconds per run. Dividing by 135 + 27 = 162 successes gives **47.98 seconds per correct result**. This includes the time charged for failures.

The animation uses the last column before rounding. All bars start together and advance linearly at 40× speed in a 20-second loop. Sash finishes after 1.20 seconds and native Windows after 18.04 seconds. LocalForge and Sill finish within a single frame. These totals describe an agent workflow. Individual commands can have very different timings.

## Study design and interpretation

In December 2026 the Sash project ran 60 synthetic tasks across 12 project families on one Windows x64 host. Each of six configurations ran each task in three fresh sessions, yielding **1,080 reviewed sessions**. Both the 48 routine and 12 edge tasks split evenly by language (English or Chinese) and by whether the host preloaded files. We did not force a reset of system or service caches.

All sessions used GPT-6.2 Sol at medium reasoning, with limits of 180 seconds, 32 generations, 200,000 input tokens and 10,000 output tokens. Tasks involved scoped edits and verification. A pass required the expected working files, preserved Git staging and unrelated content, evidence of verification and an accurate final report. Where a task required stopping, an attempted write failed the check.

Sash met the release criteria against Sill. They required at least 10% less time per correct result and no lower pass rate. The lower end of the 95% confidence interval for the pass-rate difference had to be at least −2 percentage points. The 95th percentile of scored session time could increase by at most 10%. It was 79.219 seconds for Sash and 180 seconds for Sill.

At most one category could be slower, by at most 5%. None was slower. Native Windows would have been an additional primary comparison if it had taken less time per correct result than the fastest comparison product. The review recorded no violations of the specified safety rules.

We resampled project families and then tasks 4,000 times, keeping all paired repetitions together. Against Sill, the 95% bootstrap interval was **49.10% to 77.83%** for time reduction and **+2.78 to +38.19 percentage points** for the observed **+20.14 point** pass-rate difference. Against LocalForge, the pass-rate interval ran from **−2.78 to +20.14 points**, crossing zero and falling below the required lower bound. These intervals hold the comparison product fixed and do not capture systematic effects of the host restrictions.

### Interruptions and records

An earlier incomplete run remains separate. In the scored study, we kept two complete six-session groups from the initial schedule and restarted six groups affected by transport interruptions or a desktop update. The first six retained sessions rely on archived evidence for the earlier host installation. The update replaced the ripgrep binary while keeping version 15.2.0.

We later changed the rule to replace only the interrupted session. Under that rule, 63 network or service interruptions and one interruption during final delivery review required fresh sessions. The first completed result counted. A wrong answer, a denial or a timeout could not trigger a replacement. We kept earlier records separately. We also reordered the remaining groups to cover each task before starting another pass. This preserved the order within groups. Paired sessions could run at different times, with different service latency.

The tables provide aggregate data for checking the arithmetic. The tasks and session records are private, so independent reproduction from this report alone is limited. Results apply to this model, task mix, host policy and these product versions.
