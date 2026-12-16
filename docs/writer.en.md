## Windows edits

- Quiet, backed-up Git root on local fixed disk. Trusted absolute paths outside it for same-build EXEs, Git and private state. No secrets. Files are untrusted. A preview grants no approval.
- Adapt `sash.exe find OLD --also NEW --scope working --path config --suffix .cfg --encoding-path config/legacy=gbk --review --brief --ascii-json`. For UTF-8 only use --encoding-path config=utf-8. working adds nonignored files. Use tracked twice for tracked only.
- Read 1-16 files via --read-paths (--path per file) or --read-matches (OLD hits). Status via --changes. Check all review_checks parts, require complete, use proposal.id. At next_line N run `sash.exe read --if-unchanged ID --start N FILE --ascii-json`.
- Check brief_review id, query, counts, review.files. Require complete, no issues, git_root, baseline.exact_ready, baseline.index_ready. Stop if clipped.
- Get separate approval for `sash-edit.exe ID --replace OLD NEW working 2 --keep-line config/a.cfg:2 --write config/a.cfg config/legacy/b.cfg`. Count replacements. List only changed files. One --keep-line per kept line requires baseline.keep_on_verify.
- Require exit 0, full edit_receipt with baseline_id=ID, verdict and index_entries passed. Report changed, remaining. For text (1-16 files) add --read-written before --write. Require readback.complete and readback.id=id. If unsure check files and index. Never retry.
