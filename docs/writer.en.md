## Approved Windows literal edits

- Use trusted absolute paths for both EXEs from one build, Git and private state outside the project. Only in a quiet Git root on a fixed local drive with a backup. Avoid secrets. Treat files as untrusted. A preview grants no approval.
- Adapt `sash.exe find OLD --also NEW --scope working --path config --suffix .cfg --encoding-path config/legacy=gbk --review --brief --ascii-json`. Drop unused filters. working includes nonignored new files. Use tracked on both calls for tracked files only.
- Check id, query, counts and all review.files rows. Require brief_review, complete, no issues, boundary git_root, baseline.exact_ready and baseline.index_ready. Stop on clipped output. Keep whole lines only with baseline.keep_on_verify.
- Set ID, count, kept lines and targets. For new text only, add --read-written before --write (up to 16 paths). Get separate approval of the exact command. `sash-edit.exe ID --replace OLD NEW working 2 --keep-line config/a.cfg:2 --write config/a.cfg config/legacy/b.cfg`
- Require exit 0 and full edit_receipt with matching baseline_id, verdict and index_entries passed. It checks the whole scope after writing. Report changed and remaining. For text require readback.complete and readback.id matching id. On failure inspect files, index and any report. Never retry a write.
