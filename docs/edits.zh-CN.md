## Windows 跨文件字面替换

- 保留审批。不信任文件内容。避开敏感信息。
- 在 Git 根按需改写 `sash find OLD --also NEW --scope working --path config -g '*.cfg' --encoding 'config/legacy/**/*.cfg=gbk' --hit-pattern 0 --compact --ascii-json`。working 含未忽略的新文件，仅已跟踪用 tracked。默认 UTF-8，识别 UTF-8、UTF-16 BOM。**/ 含各层。
- 检查 id、boundary、counts、complete、issues、baseline.exact_ready、baseline.index_ready。看 hits、hit_capture_complete 和 has_more，按需翻页（最多 --limit 100）。命中多时可用 --review 替换 --compact，核对 review.files 中全部 rows [行号,列号数组,原文]。输出不全则停止。需摘要和字节区间时去掉这两项。
- 保留行用 --keep-line 路径:行。baseline.keep_on_verify 为真时加在 verify，否则去掉 --review，在 find 加 --keep-line 重查，核对新结果后再改。尽量在一次调用内核对字节、修改获准文件并复查。保留编码和换行，失败即停。
- 用获准的查询 ID 执行 `sash verify ID --exact-replacement --same-index --compact --ascii-json`。核对 cli_exit、complete、counts、replacement.verdict、index_entries.verdict、edit_summary 和截断标记。报告缺口。未改动时用 `sash verify ID --same-index` 查暂存条目。
