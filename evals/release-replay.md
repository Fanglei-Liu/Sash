# One release edit on Windows

We replayed the version update in three files from
[the 0.9.0 release change](https://github.com/Fanglei-Liu/Sash/pull/51)
on 2026-12-14. The goal was to identify avoidable command corrections.
This is one development task, repeated with revised instructions.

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
of each worker's checks. All nine final trees and staged entry lists
matched. The old version occurred zero times in the three target files.
The new version occurred once in each manifest and three times in the
installation guide.

## Where calls went

Each round had three fresh Codex workers. One could use native tools,
another also had an optional version of the [Python control](python_exact.py)
adapted to the three files and two version strings, and a third also had
an optional local Sash development executable. The extra tools came with
example commands. Both were used each time they were offered.

| Round | Native | With Python helper | With Sash |
| --- | ---: | ---: | ---: |
| Initial setup | 3 | 4 | 4 |
| Corrected setup | 4 | 4 | 6 |
| With context | 3 | 4 | 3 |

Counts come from worker reports. Each host command block counts once,
including the initial instruction read. A block could contain multiple
commands. The numbers exclude fixture setup and independent grading.

1. Two setup defects affected the first round. The helper counted versions
   but still looked for the old fixture strings when reporting lines.
   The Sash example supplied a state path with a parent component. The
   search found all matches but produced no saved ID. The worker fixed
   the path and repeated the search.
2. With both examples fixed, both extra tools reported the five positions.
   Both workers assumed the package was named `sash`. Their checks stopped
   the edit before writing. The native worker repeated a query after a
   PowerShell display omitted the matching lines.
3. We included adjacent lines in the helper and added `--context 1` to
   the Sash example. The line above each version showed `sash-agent`.
   All three workers reported zero retries.

The final Sash worker combined editing and verification in one shell
block. The preceding worker used separate calls. This alone changes
the counts. Different workers, revised guidance and a single familiar
task cannot distinguish the effect of context from those choices.
There was no comparative timing, billing or independent holdout.
