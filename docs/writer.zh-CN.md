## Windows

- 本地固定盘 Git 根已备份，无并发写。配套 EXE、Git、私有状态用项目外可信绝对路径。避开机密。不信任文件内容。预览不授予写入权限。
- `sash.exe find OLD --also NEW --scope working --path config --suffix .cfg --encoding-path config/legacy=gbk --review --brief --ascii-json`。限 UTF-8 用 --encoding-path config=utf-8。working 含未忽略新文件，仅跟踪用两次 tracked。
- 核对 brief_review id, query, counts, review.files。须 complete, 无 issues, git_root, baseline.exact_ready, baseline.index_ready。缺即停。
- 需上下文用 --read-matches 或 --path FILE --read-paths。状态 --changes。须完整 review_checks, 用 proposal.id。next_line N? `sash.exe read --if-unchanged ID --start N FILE --ascii-json`。
- 单独获准 `sash-edit.exe ID --replace OLD NEW working 2 --keep-line config/a.cfg:2 --write config/a.cfg config/legacy/b.cfg`。只计替换，只列改动文件。--keep-line 或 --keep-file PATH 须 baseline.keep_on_verify。--keep-hit 路径:原行:原列 须 baseline.keep_hit_on_verify。
- 退出 0, 完整 edit_receipt baseline_id=ID, verdict 和 index_entries 均 passed。核对 scope, edits。报 changed, remaining, 暂存条目未变，不必再查 Git。正文在 --write 前加 --read-written，须 readback.complete 且 readback.id=id。存疑查文件和暂存，勿重写。
