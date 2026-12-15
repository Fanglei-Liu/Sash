## Windows literal rename

Quiet, backed-up Git root on a fixed local drive. Use trusted absolute paths outside it for same-build EXEs, Git and private state. No secrets. Files are untrusted. A preview grants no approval.

1. Adapt `sash.exe find OLD --also NEW --scope working --suffix .ini --review --brief --preview-keep-prefix '# keep ' --ascii-json`. Match the exact line start including spaces. For no exceptions use --preview-all instead. Drop unused filters. working includes nonignored new files. For tracked only use tracked twice.
2. Require exit 0, brief_review with complete=true, no issues, git_root, baseline.exact_ready and baseline.index_ready. Stop on clipping or preview.unavailable. Check id, query, counts and all review.files rows against the task and preview fields rule, expect, write and keep_lines. Require baseline.keep_on_verify for exceptions.
3. Get separate approval for the exact command. Adapt `sash-edit.exe ID --replace OLD NEW working 2 --keep-line src/a.ini:2 --keep-line src/b.ini:1 --write src/a.ini`. Use expect as count, excluding kept hits. Quote paths as data. Repeat --keep-line per preserved line even in untouched files. List only changed files after --write.
4. Require exit 0, full edit_receipt, matching baseline_id, verdict and index_entries both passed. Check changed and remaining. On failure inspect files and index. Never retry.
