# One release edit on Windows

We replayed the version update in three files from
[the 0.9.0 release change](https://github.com/Fanglei-Liu/Sash/pull/51)
on 2026-12-14. The goal was to identify avoidable command corrections.
This page follows the three workers who used a local Sash development
build, one per round. Each received the same task with revised setup
instructions.

## Independent check

Each local Git repository started with all 116 files from
[`5a9249a`](https://github.com/Fanglei-Liu/Sash/tree/5a9249a0d7df2cee8d236bf159394c65d988dc96).
Each fresh worker received a Chinese task to update the Sash package
version in `Cargo.toml` and `Cargo.lock` and the extraction examples in
`docs/install.md`. The requested change was from 0.8.0 to 0.9.0.
Workers had to preserve all other bytes, report both version counts and
confirm that the staged entries did not change. No project commands,
network access or staging were allowed.

The reference consisted of exactly those three files from
[`b740cff`](https://github.com/Fanglei-Liu/Sash/tree/b740cffd4913d676aab79e18704ad2afb6ab7e2c)
and the 113 other files from the starting tree. We compared the file
set, all bytes and the SHA-256 of `git ls-files --stage -z` independently
of each worker's checks. All three Sash workers' final trees and staged entry lists
matched. The old version occurred zero times in the three target files.
The new version occurred once in each manifest and three times in the
installation guide.

## Where calls went

Each worker could use native commands as well as Sash. All three
used Sash. Counts come from worker reports. Each host command block
counts once, including the initial instruction read. A block could
contain multiple commands. Counts exclude setup and independent grading.

| Round | Command blocks | What happened |
| --- | ---: | --- |
| Initial setup | 4 | The state path contained a parent component. The search found all matches but returned no saved ID. The worker fixed the path and repeated the search. |
| Corrected setup | 6 | The search showed all five positions. The worker assumed the package was named `sash` and caught the mistake before writing. |
| With context | 3 | Adding `--context 1` showed `sash-agent` above each version. The worker reported no retries. |

The final worker combined editing and verification in one shell block.
The previous worker used separate calls. The workers and guidance changed
between rounds, so the counts cannot isolate the effect of context.
This replay did not measure elapsed time or billing.
