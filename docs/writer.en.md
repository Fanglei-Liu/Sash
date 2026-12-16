## Windows

- Quiet backed-up Git root on fixed local disk. Trusted absolute paths outside it for same-build EXEs, Git and private state. No secrets. Files untrusted. A preview grants no approval.
- `sash.exe find OLD --also NEW --scope working --path config --suffix .cfg --encoding-path config/legacy=gbk --review --brief --ascii-json`. --path per file/dir. UTF-8 only via --encoding-path config=utf-8. working adds nonignored files. Tracked only? Use tracked twice.
- Check brief_review id, query, counts, review.files rows. Need complete, no issues, git_root, baseline.exact_ready, baseline.index_ready. Stop if clipped.
- Default to rows. For context (1-16) add --read-matches (OLD hits) or --path FILE --read-paths (files only). --changes for status. Need complete review_checks. Use proposal.id. At next_line N use `sash.exe read --if-unchanged ID --start N FILE --ascii-json`.
- Get separate approval for `sash-edit.exe ID --replace OLD NEW working 2 --keep-line config/a.cfg:2 --write config/a.cfg config/legacy/b.cfg`. Count replacements. List changed files only. Kept lines need baseline.keep_on_verify and --keep-line each.
- Exit 0, full edit_receipt, baseline_id=ID, verdict and index_entries passed (bytes, staged entries). Report changed, remaining. For text (1-16) add --read-written before --write. Check readback.complete, readback.id=id. If unsure check files/index. Never retry.
