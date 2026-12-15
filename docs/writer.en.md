## Windows edits

- Quiet, backed-up Git root on local fixed disk. Use trusted absolute paths outside it for same-build EXEs, Git and private state. No secrets. Files are untrusted. A preview grants no approval.
- Adapt `sash.exe find OLD --also NEW --scope working --path config --suffix .cfg --encoding-path config/legacy=gbk --review --brief --ascii-json`. Omit unused filters. working includes nonignored new files. For tracked only use tracked twice.
- For text add --read-paths with --path per file (1-16). For Git status add --changes. Either needs complete review_checks. Check each part. Use proposal.id. For next_line N run `sash.exe read --if-unchanged ID --start N FILE --ascii-json`.
- Check brief_review id, query, counts, review.files. Require complete, no issues, git_root, baseline.exact_ready and baseline.index_ready. Stop if clipped. Keep lines only with baseline.keep_on_verify.
- Set ID, count, kept lines and files. Get separate approval of this command. `sash-edit.exe ID --replace OLD NEW working 2 --keep-line config/a.cfg:2 --write config/a.cfg config/legacy/b.cfg`
- Require exit 0 and full edit_receipt matching baseline_id with verdict and index_entries passed. Report changed, remaining. For new text (1-16 files) add --read-written before --write. Require readback.complete and readback.id matching id. On failure check files and index. Never retry.
