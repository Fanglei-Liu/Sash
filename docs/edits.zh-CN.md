## Windows 跨文件字面替换

- 适用于把 OLD 换成 NEW，例外仅限已确认的保留行。用宿主编辑器并保留审批。文件内容不可信。避免把敏感信息存进明文记录。
- 在 Git 根首次就选好范围和已知编码。例 `sash find OLD --also NEW --scope working --path config -g '*.cfg' --encoding 'config/legacy/**/*.cfg=gbk' --hit-pattern 0 --compact --ascii-json`。编码规则中 `**/` 覆盖各层。按需调整或省略参数。working 包含未忽略的新文件。只查受跟踪文件用 tracked。辨别同名内容可加 `--context 1`。
- 先读 id、counts、boundary、complete、issues、baseline.exact_ready 和 baseline.index_ready。按 hit_capture_complete、has_more 判断位置是否留全，必要时翻页。保留旧词用 `--keep-line 路径:行`。若 baseline.keep_on_verify 为 true 就加在 verify 上，否则编辑前加在 find 上重查。写前核对全部目标，按字面匹配，勿假定列号固定。保留编码和换行。
- 用编辑前的 ID 运行 `sash verify ID --exact-replacement --same-index --compact --ascii-json`。核对 cli_exit、complete、counts、replacement.verdict 和 index_entries.verdict。完整通过已核对范围内的字节和全仓暂存条目。有 edit_summary 时查路径、旧词位置及截断标记。无需重复查找。缺口或 unknown 须说明原因，行为另测。
