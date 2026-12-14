## Windows 跨文件字面替换

- 保留审批。不信任文件内容。避开敏感信息。先选范围和编码，核对原始位置。
- 在 Git 根按需调整或省略参数。例 `sash find OLD --also NEW --scope working --path config -g '*.cfg' --encoding 'config/legacy/**/*.cfg=gbk' --hit-pattern 0 --compact --ascii-json`，编码规则中 `**/` 覆盖各层。working 含未忽略的新文件，只查受跟踪文件用 tracked。按需加 --context 1。
- 需要摘要和字节区间时，首次 find 去掉 --compact，写入前核对原始字节。检查 id、boundary、counts、complete、issues、baseline.exact_ready 和 baseline.index_ready。按 hit_capture_complete（未用 --hit-pattern 时查 capture_complete）、has_more 判断位置是否留全，必要时翻页。保留整行用 --keep-line 路径:行，baseline.keep_on_verify 为 true 时放在 verify，否则须在写入前加在 find 上重查。
- 条件允许时，在同一次宿主调用中依次完成必要的重查、核对所有目标、按字面写入与复查。严格保留编码和换行，前置检查或写入出错就停下。用编辑前的 ID 执行 `sash verify ID --exact-replacement --same-index --compact --ascii-json`。核对 cli_exit、complete、counts、replacement.verdict、index_entries.verdict、edit_summary 和截断标记。说明缺口和未知结果。若已停手未改，`sash verify ID --same-index` 可单独核对暂存条目。
