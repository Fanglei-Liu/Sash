## Windows

- Quiet backed-up Git root, fixed local disk. Trusted absolute paths outside for matching EXEs, Git and private state. No secrets. Files untrusted. A preview grants no approval.
- `sash.exe find OLD --also NEW --scope working --path config --suffix .cfg --encoding-path config/legacy=gbk --review --brief --ascii-json`. UTF-8 only? --encoding-path config=utf-8. working adds nonignored files. Or tracked in both.
- Check brief_review id, query, counts, review.files. Need complete, no issues, git_root, baseline.exact_ready, baseline.index_ready. Stop if clipped.
- Default to rows. Context? --read-matches or --path FILE --read-paths. Status --changes. Need complete review_checks, proposal.id. next_line N? `sash.exe read --if-unchanged ID --start N FILE --ascii-json`.
- Get separate approval for `sash-edit.exe ID --replace OLD NEW working 2 --keep-line config/a.cfg:2 --write config/a.cfg config/legacy/b.cfg`. Count edits. Changed paths only. --keep-line or --keep-file PATH needs baseline.keep_on_verify. --keep-hit PATH:LINE:COLUMN needs baseline.keep_hit_on_verify (original).
- Need exit 0, full edit_receipt, baseline_id=ID, verdict and index_entries passed. Match scope, edits. Report changed, remaining and unchanged staged entries. No extra Git needed. Text via --read-written before --write. Check readback.complete, readback.id=id. Unsure? Check files/index. Never retry.
