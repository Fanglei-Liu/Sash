"use strict";

// Host-side data only. Pass each array to a trusted executable without a
// shell. Keep the original checkout, tools, environment and result private.
// Display the full expanded argument list for approval before ANY write.
function reviewQuery(input) {
  return queryFor(input, false);
}

function queryFor(input, paired) {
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
  function checkedText(doc) {
    const {text_check:check, auto_utf16_without_hits:wide, files_read:read} = doc;
    const files = doc.review.files;
    if (Object.hasOwn(doc,"auto_utf16_without_hits")) {
      requireThat(positive(wide) && wide <= read-files.length, "invalid automatic UTF-16 count");
    }
    if (!Object.hasOwn(doc,"text_check")) return;
    keys(check, ["strictly_decoded","nul_free","without_old"]);
    const totals = check.strictly_decoded;
    keys(totals, ["utf-8","gbk","utf-16le","utf-16be"]);
    requireThat(check.nul_free === true && positive(check.without_old) &&
      check.without_old === read-files.length && Object.values(totals).every(positive) &&
      Object.values(totals).reduce((a,b) => a+b,0) === read, "invalid decoder totals");
    const unseen = new Map(Object.entries(totals));
    for (const {encoding} of files) {
      requireThat(positive(unseen.get(encoding)), "decoder totals omit a reviewed file");
      unseen.set(encoding,unseen.get(encoding)-1);
    }
    requireThat((wide ?? 0) <= (unseen.get("utf-16le") ?? 0)+(unseen.get("utf-16be") ?? 0),
      "automatic UTF-16 count exceeds unmatched files");
    return check;
  }
  const options = (flag, values) => values.flatMap(v => [flag, v]);
  const literals = (values = []) => {
    requireThat(list(values, x => string(x) && !x.startsWith("-")), "invalid argument");
    return [...values];
  };
  const fields = paired ? ["pairs"] : ["old","new"];
  keys(input, [...fields,"scope","paths","globs","suffixes","encoding","encoding_paths"]);
  const {scope} = input;
  requireThat(["working","tracked"].includes(scope), "invalid literal or scope");
  const paths = literals(input.paths), patterns = literals(input.globs), suffixes = literals(input.suffixes);
  requireThat(!patterns.length || !suffixes.length, "choose globs or suffixes");
  const globs = suffixes.length ? suffixes.map(s => {
    requireThat(s.startsWith(".") && !s.startsWith("..") && !s.endsWith(".") &&
      !/[\s\\/:*?\[\]{}]/u.test(s), "invalid suffix");
    return "*" + s;
  }) : patterns;
  const portable = s => process.platform === "win32" ? s.replaceAll("\\", "/") : s;
  const encoding = literals(input.encoding).map(rule => {
    const split = rule.lastIndexOf("=");
    requireThat(split > 0, "expected GLOB=ENCODING");
    const parts = portable(rule.slice(0,split)).split("/");
    requireThat(parts.at(-1) !== "." && parts.every(s => s && s !== ".." && !/[\\:]/.test(s)),
      "invalid encoding path");
    return parts.filter(s => s !== ".").join("/") + rule.slice(split);
  });
  const roots = [];
  const encodingPaths = literals(input.encoding_paths).map(rule => {
    const split = rule.lastIndexOf("=");
    requireThat(split > 0 && /^(auto|gbk|utf-?(8|16le|16be))$/i.test(rule.slice(split+1)),
      "expected PATH=ENCODING");
    const raw = portable(rule.slice(0,split));
    const parts = raw.split("/").filter(s => s && s !== ".");
    const path = parts.join("/");
    requireThat(path && !raw.startsWith("/") && !path.startsWith("-") && !parts.includes("..") &&
      !/[\\:*?]/.test(path), "invalid literal encoding path");
    if (process.platform === "win32") {
      const device = /^(CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(?:COM|LPT)[1-9¹²³])$/i;
      requireThat(parts.every(s => !/[ .]$/.test(s) && !device.test(s.split(".",1)[0].trimEnd())),
        "invalid Windows encoding path");
    }
    requireThat(!roots.some(p => p === path || p.startsWith(path+"/") || path.startsWith(p+"/")),
      "overlapping encoding paths");
    roots.push(path);
    return path + rule.slice(split);
  });
  requireThat(!encoding.length || !encodingPaths.length, "choose encoding or encoding_paths");
  const filters = [...options("--path", paths),
    ...options("-g", patterns), ...options("--suffix", suffixes),
    ...options("--encoding", encoding), ...options("--encoding-path", encodingPaths)];
  if (paired) {
    requireThat(list(input.pairs, p => Array.isArray(p) && p.length === 2) &&
      input.pairs.length >= 2 && input.pairs.length <= 8, "expected two to eight pairs");
    const terms = input.pairs.flatMap(([a,b]) => literals([a,b]));
    return require("./pairs.cjs")(terms, scope, filters,
      {paths,globs,encoding,encoding_paths:encodingPaths}, string, checkedText);
  }
  const [old, next] = literals([input.old, input.new]);
  requireThat(old !== next, "invalid literal or scope");
  const args = ["find", old, "--also", next, "--scope", scope, ...filters];
  const find = [...args, "--hit-pattern","0","--limit","100","--compact","--ascii-json"];

  function checkQuery(doc) {
    const q = doc.query;
    requireThat(q?.query === old && same(q.also,[next]) && q.scope === scope && q.regex === false &&
      q.commit === null && q.context === 0 && q.limit === 100 && q.hit_pattern === 0 &&
      same(q.paths,paths) && same(q.globs === undefined ? [] : q.globs, globs) &&
      (q.suffixes === undefined || same(q.suffixes, [])) && same(q.encoding,encoding) &&
      same(q.encoding_paths === undefined ? [] : q.encoding_paths, encodingPaths) &&
      q.keep_lines === undefined && doc.keep_line_count === undefined, "query mismatch");
  }

  // Use the CLI's non-overlapping, one-based Unicode scalar columns for
  // both the original rows and the projected lines.
  const width = Array.from(old).length;
  function* columnsOf(text) {
    let offset = 0, at, position = 1;
    while ((at = text.indexOf(old,offset)) !== -1) {
      for (const _ of text.slice(offset,at)) position++;
      yield position;
      offset = at + old.length;
      position += width;
    }
  }

  function groupHits(hits) {
    const groups = new Map(), lines = new Map();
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
        lines.set(key, {text,columns:new Set(columnsOf(text))});
      }
      const current = lines.get(key);
      requireThat(current.text === text && current.columns.delete(column), "invalid hit");
      if (!groups.has(path)) groups.set(path,{file:groups.size+1,path,encoding:codec,hits:[]});
      const group = groups.get(path);
      requireThat(group.encoding === codec,"inconsistent encoding");
      group.hits.push([line,column,text]);
    }
    for (const row of lines.values()) requireThat(!row.columns.size,"incomplete line");
    return groups;
  }

  function pageRequests(id, start, last) {
    return Object.freeze(Array.from({length:last-start+1}, (_,i) => Object.freeze(
      ["show", id, "--page", String(start+i), "--ascii-json"]
    )));
  }

  function savedHits(replies, {id, counts, read, observation, start}) {
    const total = counts[0], last = Math.ceil(total / 100);
    requireThat(Array.isArray(replies) && replies.length === last-start+1, "missing or extra page");
    const hits = [];
    for (const [i,p] of replies.entries()) {
      const page = start+i;
      requireThat(p.schema_version === 1 && p.id === id && p.storage_error == null &&
        p.verdict === "observed" && p.cli_exit === 0 && p.observation === observation &&
        p.complete === true && p.issue_count === 0 && same(p.issues, []) &&
        p.issues_truncated === false && same(p.stale_paths, []) &&
        p.boundary === "git_root" && p.files_read === read && same(p.counts, counts) &&
        p.total === total + counts[1] && p.retained === total && p.hit_pattern === 0 &&
        p.hit_capture_complete === true && p.page === page && p.has_more === (page < last) &&
        Array.isArray(p.hits) && p.hits.length === Math.min(100, total-(page-1)*100),
        "stale or incomplete saved page");
      checkQuery(p);
      hits.push(...p.hits);
    }
    return hits;
  }

  function searchHeader(doc) {
    const {id, baseline:b, counts, files_read:read} = doc;
    requireThat(doc.schema_version === 1 && doc.cli_exit === 0 && doc.verdict === "observed" &&
      doc.boundary === "git_root" && doc.observation === "single_pass" && doc.complete === true &&
      doc.issue_count === 0 && same(doc.issues,[]) && doc.issues_truncated === false &&
      doc.storage_error == null && doc.stale_paths === undefined && resultId(id) &&
      b?.exact_ready === true && b.index_ready === true, "search not ready");
    checkQuery(doc);
    requireThat(positive(read) && list(counts, count) &&
      counts.length === 2 && counts[0] > 0 && counts[0] <= 2048 &&
      doc.total === counts[0]+counts[1] && doc.hit_pattern === 0 && doc.hit_capture_complete === true &&
      doc.retained === counts[0], "incomplete hit list");
    return {id, read, counts, allowKeep:b.keep_on_verify === true};
  }

  function collect(doc) {
    const {id, read, counts, allowKeep} = searchHeader(doc);
    const {hits} = doc;
    requireThat(Array.isArray(hits) && hits.length === Math.min(counts[0],100) &&
      doc.page === 1 && doc.has_more === (counts[0]>100), "incomplete hit list");
    const pages = pageRequests(id, 2, Math.ceil(counts[0] / 100));
    const confirmed = [...counts], first = hits.map(h => ({...h}));
    let finished = false;
    function finish(replies) {
      requireThat(!finished, "already collected");
      const rest = savedHits(replies, {id, counts:confirmed, read, observation:"single_pass", start:2});
      // OLD can occur on both sides of a page break in the very same line.
      const review = buildReview(id, read, confirmed, allowKeep, first.concat(rest));
      finished = true;
      return review;
    }
    return {pages, finish};
  }

  function inspect(doc) {
    const pending = collect(doc);
    requireThat(!pending.pages.length, "incomplete hit list");
    return pending.finish([]);
  }

  // Native review is exhaustive. Reuse the same literal, encoding and
  // approval checks without assembling or requesting any saved pages.
  function inspectNative(doc) {
    const {id,read,counts,allowKeep} = searchHeader(doc);
    const files = doc.review?.files;
    requireThat(doc.kind === "search_review" && doc.hits === undefined && doc.page === undefined &&
      doc.has_more === undefined && Array.isArray(files) && files.length <= read, "expected native review");
    const seen = new Set(), hits = [];
    for (const file of files) {
      keys(file, ["path","encoding","count","rows"]);
      const {path,encoding,rows} = file;
      requireThat(!seen.has(path) && positive(file.count) && Array.isArray(rows), "invalid file");
      seen.add(path);
      const start = hits.length;
      let last = 0;
      for (const row of rows) {
        requireThat(Array.isArray(row) && row.length === 3, "invalid row");
        const [line,cols,text] = row;
        requireThat(positive(line) && line > last && Array.isArray(cols) && cols.length, "invalid line");
        last = line;
        let previous = 0;
        for (const column of cols) {
          requireThat(positive(column) && column > previous && hits.length < counts[0], "invalid column");
          previous = column;
          hits.push({path,encoding,line,column,text,pattern:0,clipped:false});
        }
      }
      requireThat(hits.length - start === file.count, "file count");
    }
    requireThat(hits.length === counts[0], "incomplete review");
    const result = buildReview(id, read, [...counts], allowKeep, hits, true);
    const check = checkedText(doc);
    if (check) result.view.text_check = structuredClone(check);
    return result;
  }

  function buildReview(id, read, counts, allowKeep, hits, native = false) {
    const groups = groupHits(hits);
    const files = [...groups.values()];
    requireThat(files.length <= read, "file count");
    const view = {id,old,new:next,scope,paths,globs,encoding,
      ...(encodingPaths.length ? {encoding_paths:encodingPaths} : {}),read,counts,allowKeep,files};
    const snapshot = JSON.stringify(view);
    const original = counts[0];
    const maxTargets = 64, maxKeep = 128;
    const fitsKeep = path => encodeURIComponent(path).replace(/%../g,"x").length <= 4096;
    let selection;

    // Count occurrences, not lines. A protected line can account for many
    // hits, and a file can have both protected and editable lines.
    function tally(retained) {
      let expect = 0;
      const write = [];
      for (const f of files) {
        const before = expect;
        for (const [line] of f.hits) {
          if (!retained.has(f.path+":"+line)) expect++;
        }
        if (expect > before) write.push(f.file);
      }
      return {expect,write};
    }

    // This is a display aid. Never accept a draft as a choice or use it
    // to supply missing fields in a later selection.
    function preview(rule) {
      requireThat(!selection, "already selected");
      keys(rule, ["all","keepPrefix"]);
      const fields = Object.keys(rule);
      requireThat(fields.length === 1, "choose one preview rule");
      const all = fields[0] === "all";
      const prefix = all ? null : rule.keepPrefix;
      requireThat(all ? rule.all === true : string(prefix), "invalid preview rule");
      const shown = all ? {all:true} : {keepPrefix:prefix};
      const unavailable = reason => ({rule:shown, unavailable:reason});
      const retained = new Set(), keep = [];
      if (!all) {
        for (const f of files) {
          for (const [line,,text] of f.hits) {
            const key = f.path+":"+line;
            if (retained.has(key) || !text.startsWith(prefix)) continue;
            if (!allowKeep) return unavailable("exceptions_unavailable");
            if (!fitsKeep(f.path)) return unavailable("exception_path_too_long");
            if (keep.length === maxKeep) return unavailable("too_many_exceptions");
            retained.add(key);
            keep.push([f.file,line]);
          }
        }
        if (!keep.length) return unavailable("prefix_not_found");
      }
      const {expect,write} = tally(retained);
      if (!expect) return unavailable("no_edits");
      if (write.length > maxTargets) return unavailable("too_many_targets");
      return {rule:shown,expect,write,keep};
    }

    function argumentsFor(expect, approved, kept) {
      return Object.freeze([id,"--old",old,"--new",next,"--scope",scope,"--expect",String(expect),
        ...options("--keep-line",kept),...(native ? ["--receipt"] : []),"--write",...approved]);
    }

    // Only reviewed rows can change. Re-scan each edited line once, including
    // joins between replacements and their neighbors. split/join treats NEW
    // literally even when it contains JavaScript replacement patterns.
    function projected(retained, policy) {
      requireThat(policy === "onlyKept" || policy === "replaceOnce", "invalid matchPolicy");
      const positions = [];
      const add = (path,line,column) => {
        requireThat(positions.length < 2048, "more than 2048 remaining positions");
        positions.push({path,line,column});
      };
      for (const {path,hits} of files) {
        let previous = 0;
        for (const [line,column,text] of hits) {
          if (retained.has(path+":"+line)) {
            add(path,line,column);
            continue;
          }
          if (line === previous) continue;
          previous = line;
          const parts = text.split(old);
          const size = text.length + (parts.length-1)*(next.length-old.length);
          requireThat(size <= 8*1024*1024, "projected line exceeds file limit");
          for (const col of columnsOf(parts.join(next))) {
            requireThat(policy === "replaceOnce", "replacement creates OLD on an edited line");
            add(path,line,col);
          }
        }
      }
      return positions;
    }

    // Render a possible invocation without spending the selection. Only a
    // separately supplied decision can arm the receipt check.
    function proposal(rule, policy) {
      const draft = preview(rule);
      if (draft.unavailable) throw Error("proposal unavailable: " + draft.unavailable);
      const approved = draft.write.map(n => files[n-1].path);
      const kept = draft.keep.map(([n,line]) => files[n-1].path+":"+line);
      const offer = {rule:draft.rule,args:argumentsFor(draft.expect,approved,kept)};
      if (policy !== undefined) offer.expectedRemaining = projected(new Set(kept),policy);
      return offer;
    }

    function select(choice) {
      requireThat(!selection,"already selected");
      keys(choice,["id","expect","write","keep"]);
      const {expect,write,keep=[]} = choice;
      const validFile = n => positive(n) && n <= files.length;
      requireThat(choice.id === id && positive(expect) && list(write,validFile) && write.length > 0 &&
        write.length <= maxTargets && new Set(write).size === write.length, "invalid selection");
      requireThat(list(keep,p => Array.isArray(p) && p.length === 2 && validFile(p[0]) && positive(p[1])) &&
        keep.length <= maxKeep &&
        (!keep.length || allowKeep), "invalid exceptions");
      const retained = new Set();
      for (const [n,line] of keep) {
        const f = files[n-1], key = f.path+":"+line;
        requireThat(fitsKeep(f.path), "exception path too long");
        requireThat(!retained.has(key) && f.hits.some(h => h[0] === line),"unknown or duplicate exception");
        retained.add(key);
      }
      const {expect:edits,write:targets} = tally(retained);
      requireThat(write.length === targets.length && targets.every(n => write.includes(n)), "check every target");
      const approved = write.map(n => files[n-1].path);
      requireThat(edits === expect,"wrong edit count");
      const argv = argumentsFor(expect,approved,[...retained]);
      selection = {edits, approved, retained};
      return argv;
    }

    // Optional host postcondition for ordinary renames. Capture the private
    // review and selection, never the caller's mutable view or exception list.
    function selectKept(choice) {
      const args = select(choice);
      const positions = [];
      for (const file of files) {
        for (const [line,column] of file.hits) {
          if (selection.retained.has(file.path+":"+line)) positions.push({path:file.path,line,column});
        }
      }
      return Object.freeze({args,check:positionCheck(positions,"the protected lines")});
    }

    function selectSession(choice, policy) {
      const args = select(choice);
      const expectedRemaining = projected(selection.retained,policy);
      const check = positionCheck(expectedRemaining,"the reviewed prediction");
      return Object.freeze({args,check,expectedRemaining});
    }

    function positionCheck(positions, description) {
      const key = ({path,line,column}) => JSON.stringify([path,line,column]);
      const expected = new Set(positions.map(key));
      let used = false;
      return function check(exitCode, report) {
        requireThat(!used, "check already used");
        used = true;
        requireThat(exitCode === 0, "editor did not exit successfully");
        const result = receipt(report);
        // receipt() already rejects duplicate coordinates. Match as a set
        // so file ordering cannot change the meaning of a selection.
        requireThat(result.remaining.length === expected.size &&
          result.remaining.every(h => expected.has(key(h))),
          "remaining positions differ from " + description);
        return result;
      };
    }

    // Accept only the direct response of the approved process. The host must
    // check its OS status, keep the raw result and never retry a partial write.
    function checkedEdit(report) {
      requireThat(selection, "no selection");
      const {approved, edits} = selection;
      const matches = names => list(names, string) && same([...names].sort(), [...approved].sort());
      const v = report.verification, exact = v?.replacement, summary = v?.edit_summary;
      if (v?.query !== undefined) checkQuery(v);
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
      requireThat(summary?.changed_path_count === approved.length &&
        summary.protected_occurrences === original - edits && summary.old_count === v.counts[0] &&
        list(summary.changed_paths, string) && summary.changed_paths.length <= approved.length &&
        summary.changed_paths_truncated === (summary.changed_paths.length < approved.length) &&
        Array.isArray(summary.old_locations) && summary.old_locations.length <= summary.old_count &&
        summary.old_locations_truncated === (summary.old_locations.length < summary.old_count),
        "summary incomplete");
      // Both lists are in Git path order. A successful write covers every
      // approved path, and the independent exact check confirms the same
      // number of changed paths. Cross-check even a shortened prefix.
      requireThat(same(summary.changed_paths, report.written.slice(0, summary.changed_paths.length)),
        "changed path mismatch");
      return {
        result: {id, verificationId:v.id, changed:[...report.written], edits, indexSame:true, checkedFiles:read},
        prefix: locations(summary.old_locations), counts:[...v.counts],
        shortPaths:summary.changed_paths_truncated, shortHits:summary.old_locations_truncated,
      };
    }

    function locations(rows) {
      const seen = new Set();
      return Array.from(rows, ({path,line,column}) => {
        const key = JSON.stringify([path,line,column]);
        requireThat(groups.has(path) && positive(line) && positive(column) && !seen.has(key),
          "invalid remaining location");
        seen.add(key);
        return {path,line,column};
      });
    }

    function receipt(report) {
      const {result,prefix,shortPaths,shortHits,counts:confirmed} = checkedEdit(report);
      if (!native) {
        requireThat(!shortPaths && !shortHits, "summary incomplete");
        return {...result, remaining:prefix};
      }
      const full = report.verification.receipt;
      keys(full, ["changed","remaining"]);
      requireThat(same(full.changed,result.changed) && Array.isArray(full.remaining) &&
        confirmed[0] <= 2048, "missing receipt");
      const paths = new Set(), rows = [];
      for (const group of full.remaining) {
        keys(group, ["path","positions"]);
        const {path,positions} = group;
        requireThat(!paths.has(path) && Array.isArray(positions) && positions.length, "invalid group");
        paths.add(path);
        let last = [0,0];
        for (const pair of positions) {
          requireThat(Array.isArray(pair) && pair.length === 2 &&
            (pair[0] > last[0] || (pair[0] === last[0] && pair[1] > last[1])) &&
            rows.length < confirmed[0], "invalid position");
          last = pair;
          rows.push({path,line:pair[0],column:pair[1]});
        }
      }
      const remaining = locations(rows);
      requireThat(remaining.length === confirmed[0] && prefix.every((h,i) =>
        h.path === remaining[i].path && h.line === remaining[i].line &&
        h.column === remaining[i].column), "location mismatch");
      return {...result, remaining};
    }

    // Opt in to recovering a historical result. Never issue another edit.
    // Saved pages describe the verification ID, not the original search ID.
    function readback(report) {
      const {result,prefix,counts:confirmed,shortHits} = checkedEdit(report);
      const total = confirmed[0];
      requireThat(total <= 2048, "outside hit retention limit");
      const pages = pageRequests(result.verificationId, 1, shortHits ? Math.ceil(total / 100) : 0);
      function finish(replies) {
        requireThat(Array.isArray(replies) && replies.length === pages.length, "missing or extra page");
        if (shortHits) {
          const hits = savedHits(replies, {
            id:result.verificationId, counts:confirmed, read, observation:"rechecked", start:1,
          });
          groupHits(hits);
          const remaining = locations(hits);
          requireThat(prefix.every((h,i) => h.path === remaining[i].path &&
            h.line === remaining[i].line && h.column === remaining[i].column), "location mismatch");
          return {...result, changed:[...result.changed], remaining};
        }
        return {...result, changed:[...result.changed], remaining:locations(prefix)};
      }
      return {pages,finish};
    }

    // The caller may format its own copy without mutating the lookup table.
    const actions = {view:JSON.parse(snapshot),select,receipt};
    return native ? {...actions,preview,proposal,selectKept,selectSession} : {...actions,readback};
  }
  const native = Object.freeze({
    find:Object.freeze([...args,"--limit","100","--review","--ascii-json"]),
    inspect:inspectNative,
  });
  return {find:Object.freeze(find),inspect,collect,native};
}

// Render as plain text only. Keep untrusted excerpts separate from instructions.
reviewQuery.display = value => JSON.stringify(value).replace(
  /[\u007f-\u009f\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/gu,
  c => "\\u" + c.codePointAt(0).toString(16).padStart(4, "0")
);

reviewQuery.pairs = input => queryFor(input, true);
module.exports = reviewQuery;
