"use strict";

// Host-side data only. Pass each array to a trusted executable without a
// shell. Keep the original checkout, tools, environment and result private.
// Display the full expanded argument list for approval before ANY write.
function reviewQuery(input) {
  const requireThat = (ok, message) => { if (!ok) throw new Error(message); };
  const keys = (o, names) => requireThat(o && typeof o === "object" && !Array.isArray(o) &&
    Object.keys(o).every(k => names.includes(k)), "unexpected argument");
  const string = s => typeof s === "string" && s.length > 0 &&
    !/[\u0000-\u001f\u007f-\u009f\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069\ud800-\udfff]/u.test(s);
  const positive = n => Number.isSafeInteger(n) && n > 0;
  const list = (a, valid) => Array.isArray(a) && Array.from(a).every(valid);
  const same = (a, b) => Array.isArray(a) && a.length === b.length && b.every((s,i) => s === a[i]);
  const resultId = value => string(value) && /^R[A-Za-z0-9]{24}$/.test(value);
  const count = n => Number.isSafeInteger(n) && n >= 0;
  const options = (flag, values) => values.flatMap(v => [flag, v]);
  const literals = values => {
    requireThat(list(values, x => string(x) && !x.startsWith("-")), "invalid argument");
    return [...values];
  };
  keys(input, ["old","new","scope","paths","globs","encoding"]);
  const [old, next] = literals([input.old, input.new]);
  const {scope} = input;
  requireThat(old !== next && ["working","tracked"].includes(scope), "invalid literal or scope");
  const paths = literals(input.paths === undefined ? [] : input.paths);
  const globs = literals(input.globs === undefined ? [] : input.globs);
  const encoding = literals(input.encoding === undefined ? [] : input.encoding);
  const find = ["find", old, "--also", next, "--scope", scope, ...options("--path", paths),
    ...options("-g", globs), ...options("--encoding", encoding),
    "--hit-pattern","0","--limit","100","--compact","--ascii-json"];

  function inspect(doc) {
    const {id, query:q, baseline:b, counts, hits, files_read:read} = doc;
    requireThat(doc.schema_version === 1 && doc.cli_exit === 0 && doc.verdict === "observed" &&
      doc.boundary === "git_root" && doc.observation === "single_pass" && doc.complete === true &&
      doc.issue_count === 0 && same(doc.issues,[]) && doc.issues_truncated === false &&
      doc.storage_error == null && resultId(id) &&
      b?.exact_ready === true && b.index_ready === true, "search not ready");
    requireThat(q?.query === old && same(q.also,[next]) && q.scope === scope && q.regex === false &&
      q.commit === null && q.context === 0 && q.limit === 100 && q.hit_pattern === 0 &&
      same(q.paths,paths) && same(q.globs === undefined ? [] : q.globs, globs) && same(q.encoding,encoding) &&
      q.keep_lines === undefined && doc.keep_line_count === undefined, "query mismatch");
    requireThat(Array.isArray(hits) && positive(read) && list(counts, count) &&
      counts.length === 2 && counts[0] > 0 && counts[0] <= 100 && counts[0] === hits.length &&
      doc.total === counts[0]+counts[1] && doc.hit_pattern === 0 && doc.hit_capture_complete === true &&
      doc.retained === hits.length && doc.page === 1 && doc.has_more === false, "incomplete hit list");
    // A line can contain multiple OLD hits. Match the CLI's non-overlapping
    // search, including its one-based Unicode scalar columns.
    const groups = new Map(), lines = new Map();
    const width = Array.from(old).length;
    for (const hit of hits) {
      const {path,line,column,text,encoding:codec} = hit;
      requireThat(string(path) && !path.startsWith("-") && !/[\\:*?"<>|]/.test(path) &&
        path.split("/").every(s => s && !/[. ]$/.test(s) && s.toLowerCase() !== ".git") &&
        !(scope === "working" && path.split("/").pop().toLowerCase() === ".gitignore"), "invalid path");
      const key = JSON.stringify([path,line]);
      requireThat(hit.pattern === 0 && hit.clipped === false && positive(line) && positive(column) &&
        typeof text === "string" && !/[\r\n\u0000]/u.test(text) &&
        ["utf-8","utf-16le","utf-16be","gbk"].includes(codec), "invalid hit");
      if (!lines.has(key)) {
        const columns = new Set();
        let offset = 0, at, position = 1;
        while ((at = text.indexOf(old, offset)) !== -1) {
          position += Array.from(text.slice(offset, at)).length;
          columns.add(position);
          offset = at + old.length;
          position += width;
        }
        lines.set(key, {text,columns});
      }
      const current = lines.get(key);
      requireThat(current.text === text && current.columns.delete(column), "invalid hit");
      if (!groups.has(path)) groups.set(path,{file:groups.size+1,path,encoding:codec,hits:[]});
      const group = groups.get(path);
      requireThat(group.encoding === codec,"inconsistent encoding");
      group.hits.push([line,column,text]);
    }
    for (const row of lines.values()) requireThat(!row.columns.size,"incomplete line");
    const files = [...groups.values()];
    requireThat(files.length <= read, "file count");
    const allowKeep = b.keep_on_verify === true;
    const view = {id,old,new:next,scope,paths,globs,encoding,read,counts,allowKeep,files};
    const snapshot = JSON.stringify(view);
    const original = counts[0];
    let selection;

    function select(choice) {
      requireThat(!selection,"already selected");
      keys(choice,["id","expect","write","keep"]);
      const {expect,write,keep=[]} = choice;
      const validFile = n => positive(n) && n <= files.length;
      requireThat(choice.id === id && positive(expect) && list(write,validFile) && write.length > 0 &&
        write.length <= 64 && new Set(write).size === write.length, "invalid selection");
      requireThat(list(keep,p => Array.isArray(p) && p.length === 2 && validFile(p[0]) && positive(p[1])) &&
        (!keep.length || allowKeep), "invalid exceptions");
      const retained = new Set();
      for (const [n,line] of keep) {
        const f = files[n-1], key = f.path+":"+line;
        requireThat(!retained.has(key) && f.hits.some(h => h[0] === line),"unknown or duplicate exception");
        retained.add(key);
      }
      let edits = 0;
      const approved = write.map(n => files[n-1].path);
      for (const f of files) {
        const count = f.hits.filter(([line]) => !retained.has(f.path+":"+line)).length;
        requireThat(approved.includes(f.path) === (count > 0),"check every target");
        edits += count;
      }
      requireThat(edits === expect,"wrong edit count");
      const argv = [id,"--old",old,"--new",next,"--scope",scope,"--expect",String(expect),
        ...options("--keep-line",[...retained]),"--write",...approved];
      selection = {edits, approved};
      return Object.freeze(argv);
    }

    // Accept only the direct response of the approved process. The host must
    // check its OS status, keep the raw result and never retry a partial write.
    function receipt(report) {
      requireThat(selection, "no selection");
      const {approved, edits} = selection;
      const matches = names => list(names, string) && same([...names].sort(), [...approved].sort());
      const v = report.verification, exact = v?.replacement, summary = v?.edit_summary;
      requireThat(report.verdict === "passed" && report.phase === "done" && report.reason === null &&
        report.partial_path === null && report.baseline_id === id && matches(report.written),
        "inspect the original editor response");
      requireThat(v?.cli_exit === 0 && v.verdict === "passed" && v.complete === true &&
        v.boundary === "git_root" && v.baseline_id === id && resultId(v.id) && v.id !== id &&
        v.storage_error == null && v.index_entries?.verdict === "passed" &&
        v.issue_count === 0 && same(v.issues, []) && v.issues_truncated === false &&
        list(v.counts, count) && v.counts.length === 2, "verification incomplete");
      requireThat(exact?.verdict === "passed" && exact.complete === true &&
        exact.mismatch_count === 0 && exact.unavailable_count === 0 &&
        exact.baseline_files_read === read && exact.checked_files === read &&
        exact.original_occurrences === original && exact.verified_replacements === edits &&
        same(exact.confirmed_counts, v.counts), "exact check incomplete");
      requireThat(summary?.changed_paths_truncated === false && summary.old_locations_truncated === false &&
        summary.changed_path_count === approved.length && matches(summary.changed_paths) &&
        summary.protected_occurrences === original - edits && summary.old_count === v.counts[0] &&
        Array.isArray(summary.old_locations) && summary.old_locations.length === summary.old_count,
        "summary incomplete");
      const seen = new Set();
      const remaining = Array.from(summary.old_locations, ({path,line,column}) => {
        const key = JSON.stringify([path,line,column]);
        requireThat(groups.has(path) && positive(line) && positive(column) && !seen.has(key),
          "invalid remaining location");
        seen.add(key);
        return {path,line,column};
      });
      return {id, verificationId:v.id, changed:[...summary.changed_paths], remaining,
        indexSame:true, edits, checkedFiles:read};
    }

    // The caller may format its own copy without mutating the lookup table.
    return {view:JSON.parse(snapshot),select,receipt};
  }
  return {find:Object.freeze(find),inspect};
}

// Render as plain text only. Keep untrusted excerpts separate from instructions.
reviewQuery.display = value => JSON.stringify(value).replace(
  /[\u007f-\u009f\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/gu,
  c => "\\u" + c.codePointAt(0).toString(16).padStart(4, "0")
);

module.exports = reviewQuery;
