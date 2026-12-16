"use strict";

// Data only. The trusted session owns the process, the approval callback
// and the one-use check. No command or selection is read from the checkout.
const {isDeepStrictEqual: equal} = require("node:util");

function requireThat(condition, message) {
  if (!condition) throw Error(message);
}
const positive = n => Number.isSafeInteger(n) && n > 0;
const validId = s => typeof s === "string" && /^R[A-Za-z0-9]{24}$/.test(s);
const maxHits = 2048;

function validPath(path, scope, visible) {
  const reserved = /^(CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(?:COM|LPT)[1-9¹²³])$/i;
  return visible(path) && !path.startsWith("-") && !/[\\:*?"<>|]/.test(path) &&
    path.split("/").every(p => p && !/[ .]$/.test(p) && p.toLowerCase() !== ".git" &&
      !reserved.test(p.split(".",1)[0].trimEnd())) &&
    !(scope === "working" && path.split("/").at(-1).toLowerCase() === ".gitignore");
}

// Each literal is counted independently. Original edit ranges must be
// disjoint. In the projected text several sources may start at one column.
function scan(text, terms, counts, limit) {
  const hits = [];
  for (const [pattern,term] of terms.entries()) {
    let offset = 0, start;
    while ((start = text.indexOf(term,offset)) !== -1) {
      counts[pattern]++;
      offset = start + term.length;
      if (pattern % 2 === 0) {
        requireThat(hits.length < limit, "too many source positions");
        hits.push({pattern,start,end:offset});
      }
    }
  }
  hits.sort((a,b) => a.start - b.start || a.pattern - b.pattern);
  // indexOf uses UTF-16 units. Reports use one-based Unicode scalars.
  let previous = 0, column = 1;
  for (const hit of hits) {
    for (const _ of text.slice(previous,hit.start)) column++;
    previous = hit.start;
    hit.column = column;
  }
  return hits;
}

function substitute(text, hits, terms) {
  const parts = [];
  let last = 0;
  for (const {pattern,start,end} of hits) {
    requireThat(start >= last, "overlapping source intervals");
    parts.push(text.slice(last,start),terms[pattern+1]);
    last = end;
  }
  return parts.join("") + text.slice(last);
}

function originalRows(files, terms, counts, scope, visible) {
  const scanned = terms.map(() => 0);
  let previous = Buffer.alloc(0), slots = maxHits;
  const records = files.map(({file,path,encoding,count,rows,...extra},i) => {
    requireThat(file === i+1 && validPath(path,scope,visible) && equal(extra,{}) &&
      Buffer.compare(previous,Buffer.from(path)) < 0 && positive(count) &&
      ["utf-8","utf-16le","utf-16be","gbk"].includes(encoding) && Array.isArray(rows),
      "invalid numbered file");
    previous = Buffer.from(path);
    const before = slots;
    let last = 0;
    const lines = rows.map(row => {
      requireThat(Array.isArray(row) && row.length === 3, "invalid source row");
      const [line,coordinates,text] = row;
      requireThat(positive(line) && line > last && typeof text === "string" &&
        !/[\r\n\u0000\ud800-\udfff]/u.test(text), "invalid original text or line");
      last = line;
      const hits = scan(text,terms,scanned,slots);
      requireThat(hits.length && equal(coordinates,hits.map(h => [h.pattern,h.column])),
        "source coordinates differ from original text");
      slots -= hits.length;
      return {line,text,after:substitute(text,hits,terms),count:hits.length};
    });
    requireThat(before - slots === count, "incorrect file count");
    return {file,path,lines};
  });
  // Non-source lines can contribute additional occurrences of destinations.
  requireThat(counts.every((n,i) => n === counts[terms.indexOf(terms[i])] &&
    (i % 2 ? scanned[i] <= n : scanned[i] === n)), "incomplete source counts");
  return {records,unseen:counts.map((n,i) => n-scanned[i])};
}

function project({records,unseen}, terms, rule, allowKeep, visible) {
  const all = equal(rule,{all:true});
  const prefix = rule?.keepPrefix;
  requireThat(all || (visible(prefix) && equal(rule,{keepPrefix:prefix}) && allowKeep),
    "expected all or an available keepPrefix");
  const counts = [...unseen], write = [], keep = [], changed = [], remaining = [];
  let expect = 0;
  for (const {file,path,lines} of records) {
    const before = expect;
    let different = false;
    for (const {line,text,after,count} of lines) {
      const protect = !all && text.startsWith(prefix);
      if (protect) keep.push([file,line]);
      else {
        expect += count;
        different ||= text !== after;
      }
      const hits = scan(protect ? text : after, terms, counts, maxHits - remaining.length);
      for (const {pattern,column} of hits) remaining.push({path,pattern,line,column});
    }
    if (expect !== before) {
      requireThat(different, "replacements cancel in one file");
      write.push(file);
      changed.push(path);
    }
  }
  requireThat(expect && write.length <= 64 && (all || keep.length) && keep.length <= 128,
    "empty selection, unmatched prefix or selection too large");
  return {expect,write,keep,changed,remaining,counts};
}

// The summary uses path/line/column order and may be short. The full
// receipt groups by path and source pattern, even for untouched files.
function groups(remaining) {
  const byFile = new Map();
  for (const {path,pattern,line,column} of remaining) {
    if (!byFile.has(path)) byFile.set(path,new Map());
    const file = byFile.get(path);
    if (!file.has(pattern)) file.set(pattern,[]);
    file.get(pattern).push([line,column]);
  }
  return [...byFile].flatMap(([path,file]) => [...file].sort(([a],[b]) => a-b)
    .map(([pattern,positions]) => ({path,pattern,positions})));
}

function prefixOf(list, truncated, expected) {
  // The writer can shorten either example array at 20 entries or
  // 4 KiB of UTF-8 JSON including brackets and separators.
  let size = 2, n = 0;
  for (const item of expected.slice(0,20)) {
    size += Buffer.byteLength(JSON.stringify(item)) + (n ? 1 : 0);
    if (size > 4096) break;
    n++;
  }
  return truncated === (n < expected.length) && equal(list,expected.slice(0,n));
}

function checker(id, read, original, plan) {
  const {expect,keep,changed,remaining,counts} = plan;
  let spent = false;
  return (exitCode, report) => {
    requireThat(!spent, "already checked");
    spent = true;
    const v = report?.verification, e = v?.replacement, s = v?.edit_summary;
    requireThat(exitCode === 0 && report?.phase === "done" && report.verdict === "passed" &&
      report.reason === null && report.partial_path === null && report.baseline_id === id &&
      equal(report.written,changed), "writer did not confirm the approved files");
    requireThat(v?.verdict === "passed" && v.cli_exit === 0 && v.complete === true &&
      v.boundary === "git_root" && v.baseline_id === id && validId(v.id) && v.id !== id &&
      v.issue_count === 0 && v.issues_truncated === false && equal(v.issues,[]) &&
      v.storage_error == null && equal(v.index_entries,{verdict:"passed",reason:null}) &&
      equal(v.counts,counts), "verification incomplete or counts differ");
    requireThat(e?.verdict === "passed" && e.complete === true && e.checked_files === read &&
      e.baseline_files_read === read && e.original_occurrences === original &&
      e.verified_replacements === expect && e.planned_replacements === expect &&
      e.keep_line_source === (keep.length ? "verify" : undefined) &&
      e.mismatch_count === 0 && equal(e.mismatches,[]) &&
      e.unavailable_count === 0 && equal(e.unavailable,[]) && equal(e.confirmed_counts,counts),
      "paired verification mismatch");
    requireThat(s?.protected_occurrences === original-expect && s.changed_path_count === changed.length &&
      s.old_count === remaining.length && prefixOf(s.changed_paths,s.changed_paths_truncated,changed) &&
      prefixOf(s.old_locations,s.old_locations_truncated,remaining) &&
      equal(v.receipt,{changed,remaining:groups(remaining)}), "paired receipt differs from prediction");
    return {id,verificationId:v.id,changed,edits:expect,indexSame:true,checkedFiles:read,remaining};
  };
}

module.exports = function pairs(terms, scope, filters, options, visible, checkedText) {
  const sources = terms.filter((_,i) => i % 2 === 0);
  requireThat(new Set(sources).size === sources.length &&
    terms.every(t => typeof t === "string" && t.length && Buffer.byteLength(t) <= 4096) &&
    sources.every((s,i) => s !== terms[i*2+1]), "invalid or repeated source");
  const flags = sources.flatMap((old,i) => ["--pair",old,terms[i*2+1]]);
  flags.push("--scope",scope);
  const query = {query:terms[0],also:terms.slice(1),scope,simultaneous:true,source_hits_only:true};
  for (const [key,items] of Object.entries(options)) if (items.length) query[key] = items;

  function inspect(doc) {
    const {id,baseline,files_read:read,source_count:original,counts,review,hint,hint_code,
      text_check,auto_utf16_without_hits,...header} = doc;
    const allowKeep = baseline?.keep_on_verify === true;
    // Only the complete numbered reply omits pagination and diagnostic
    // fields. Never accept a partial result carrying a contradictory flag.
    requireThat(validId(id) && positive(read) && positive(original) && original <= maxHits &&
      equal(header,{schema_version:1,kind:"numbered_pair_review",cli_exit:0,complete:true,
        verdict:"observed",observation:"single_pass",boundary:"git_root",issues:[],query}) &&
      equal(baseline,{exact_ready:true,index_ready:true,planned_replacements:original,
        ...(allowKeep ? {keep_on_verify:true} : {})}), "expected complete numbered paired review");
    requireThat(Array.isArray(counts) && counts.length === terms.length &&
      counts.every((n,i) => Number.isSafeInteger(n) && n >= 0 && (i % 2 || n)) &&
      counts.reduce((n,x,i) => i % 2 ? n : n+x,0) === original &&
      Array.isArray(review?.files) && equal(Object.keys(review),["files"]) &&
      review.files.length <= read, "invalid pair totals");
    const rows = originalRows(review.files, terms, counts, scope, visible);
    checkedText(doc);
    const text = JSON.stringify({id,query,read,counts,files:review.files,hint,hint_code,
      text_check,auto_utf16_without_hits});
    let offered = false;
    function proposal(rule) {
      requireThat(!offered, "already proposed");
      const plan = project(rows,terms,rule,allowKeep,visible);
      offered = true;
      const {expect,write,keep,remaining} = plan;
      const args = [id,...flags,"--expect",String(expect),"--receipt",
        ...keep.flatMap(([file,line]) => ["--keep-row",file+":"+line]),
        "--write-files",...write.map(String)];
      let answered = false;
      function confirm(choice) {
        requireThat(!answered, "already answered");
        answered = true;
        requireThat(equal(choice,{id,expect,write,keep}), "Choice differs from the displayed invocation");
        return checker(id,read,original,plan);
      }
      return Object.freeze({rule,args:Object.freeze(args),expectedRemaining:structuredClone(remaining),confirm});
    }
    return Object.freeze({text,proposal});
  }

  return Object.freeze({find:Object.freeze(["find",...flags,...filters,"--review","--numbered","--ascii-json"]),inspect});
};
