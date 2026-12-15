## Windows 已审批的字面替换

- 使用同一版本的两个 EXE、Git 和私有状态，均指定项目外的可信绝对路径。仅限本地固定盘、已备份且无其他写入者的 Git 根目录。避开敏感信息。不信任文件内容。预览不授予写入权限。
- 按需调整 `sash.exe find OLD --also NEW --scope working --path config --suffix .cfg --encoding-path config/legacy=gbk --review --brief --ascii-json`，删去无关筛选。working 含未忽略的新文件，仅已跟踪时两次都用 tracked。
- 核对 id、query、counts 和 review.files 全部原文。要求 brief_review、complete、无 issues、boundary 为 git_root、baseline.exact_ready 和 baseline.index_ready 均为真。输出不全即停。保留整行须有 baseline.keep_on_verify。
- 按实际替换 ID、次数、例外和目标。需要改后原文时在 --write 前加 --read-written（最多 16 个路径）。完整命令须单独获准。 `sash-edit.exe ID --replace OLD NEW working 2 --keep-line config/a.cfg:2 --write config/a.cfg config/legacy/b.cfg`
- 要求退出码 0，完整 edit_receipt 中 baseline_id 一致，verdict 和 index_entries 均为 passed。写后已复查整个范围，报告 changed 和 remaining。取原文须确认 readback.complete 和 readback.id 与 id 一致。失败时核对现场、暂存区与已有报告，勿重写。
