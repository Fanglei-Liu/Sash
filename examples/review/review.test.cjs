"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const reviewQuery = require("./review.cjs");
const {windowsCommandUnits, checkWindowsCommand} = require("./paths.cjs");

test("count Windows executable, quotes, escapes, UTF-16 and final NUL", () => {
  const exe = "C:\\Tool Kit\\sash.exe";
  const base = exe.length + 3;
  assert.equal(windowsCommandUnits(exe,[]),base);
  for (const [value,encoded] of [
    ["",'""'], ["中🚢","中🚢"], ["a b",'"a b"'], ["a\tb",'"a\tb"'],
    ["tail\\","tail\\"], ["x y\\",'"x y\\\\"'], ['a"b','"a\\"b"'],
    ['a\\"b','"a\\\\\\"b"'], ["a b\\\\c",'"a b\\\\c"'],
  ]) {
    assert.equal(windowsCommandUnits(exe,[value]),base+1+encoded.length,value);
  }
  const limit = "x".repeat(32767-base-1);
  assert.doesNotThrow(() => checkWindowsCommand(exe,[limit]));
  assert.throws(() => checkWindowsCommand(exe,[limit+"x"]),{code:"SASH_WINDOWS_COMMAND_TOO_LONG"});
});

test("Windows actually starts the quoted command at the predicted limit",
  {skip:process.platform !== "win32"}, () => {
    const {spawnSync} = require("node:child_process");
    const payload = ["D:\\A B\\", '中🚢\\"b', "", "two words"];
    const prefix = ["-e","console.log(JSON.stringify(process.argv.slice(1,-1)))","--",...payload];
    const n = 32767 - windowsCommandUnits(process.execPath,prefix) - 1;
    const args = [...prefix,"x".repeat(n)];
    const invoke = argv => spawnSync(process.execPath,argv,{
      shell:false,windowsHide:true,encoding:"utf8",timeout:15000,
    });
    assert.equal(windowsCommandUnits(process.execPath,args),32767);
    const ok = invoke(args);
    assert.equal(ok.status,0);
    assert.deepEqual(JSON.parse(ok.stdout),payload);
    const overflow = invoke([...prefix,"x".repeat(n+1)]);
    assert.ok(overflow.error);
    assert.equal(overflow.status,null);
});

const id = "R" + "aB9".repeat(8);
const archive = "settings/classic/Last Year.ini";
const current = "settings/current/Queue & Dock.ini";
const local = "settings/current/临时.ini";
const query = () => ({
  old: "EAST", new: "CENTRAL", scope: "working",
  paths: ["settings"], globs: ["*.ini"], encoding: ["settings/classic/**/*.ini=gbk"],
});

function sample() {
  const {old, new: next, scope, paths, globs, encoding} = query();
  function hit(path, codec, line, column, text) {
    return {path, encoding: codec, line, column, text, pattern: 0, clipped: false};
  }
  return {
    schema_version: 1, cli_exit: 0, verdict: "observed", observation: "single_pass",
    boundary: "git_root", complete: true, id, baseline: {
      exact_ready: true, index_ready: true, keep_on_verify: true,
    },
    query: {query: old, also: [next], scope, paths, globs, encoding,
      commit: null, regex: false, context: 0, hit_pattern: 0, limit: 100},
    files_read: 4, counts: [5, 1], total: 6, compact: true, retained: 5,
    page: 1, has_more: false, hit_pattern: 0, hit_capture_complete: true,
    capture_complete: false, issues: [], issue_count: 0, issues_truncated: false,
    hits: [
      hit(archive, "gbk", 2, 1, "EAST=EAST"),
      hit(archive, "gbk", 2, 6, "EAST=EAST"),
      hit(current, "utf-16le", 1, 3, "🚢=EAST"),
      hit(current, "utf-16le", 4, 1, "EAST"),
      hit(local, "utf-8", 8, 2, "#EAST"),
    ],
  };
}

function open(doc = sample()) {
  return reviewQuery(query()).inspect(doc);
}

const all = () => ({id, expect: 5, write: [1, 2, 3]});

test("builds literal search arguments and groups all OLD hits, including Unicode columns", () => {
  const review = reviewQuery(query());
  assert.deepEqual(review.find, [
    "find", "EAST", "--also", "CENTRAL", "--scope", "working", "--path", "settings",
    "-g", "*.ini", "--encoding", "settings/classic/**/*.ini=gbk",
    "--hit-pattern", "0", "--limit", "100", "--compact", "--ascii-json",
  ]);
  const {view, select} = review.inspect(sample());
  assert.equal(view.id, id);
  assert.equal(view.allowKeep, true);
  assert.deepEqual(view.files, [
    {file: 1, path: archive, encoding: "gbk", hits: [[2, 1, "EAST=EAST"], [2, 6, "EAST=EAST"]]},
    {file: 2, path: current, encoding: "utf-16le", hits: [[1, 3, "🚢=EAST"], [4, 1, "EAST"]]},
    {file: 3, path: local, encoding: "utf-8", hits: [[8, 2, "#EAST"]]},
  ]);
  assert.deepEqual(select(all()), [
    id, "--old", "EAST", "--new", "CENTRAL", "--scope", "working",
    "--expect", "5", "--write", archive, current, local,
  ]);
});

test("one exception protects every occurrence on the line and may exclude a whole file", () => {
  const choice = {id, expect: 2, write: [2, 3], keep: [[1, 2], [2, 4]]};
  assert.deepEqual(open().select(choice), [
    id, "--old", "EAST", "--new", "CENTRAL", "--scope", "working", "--expect", "2",
    "--keep-line", archive + ":2", "--keep-line", current + ":4", "--write", current, local,
  ]);
  for (const edit of [
    {expect: 3}, {write: [1, 2, 3]}, {write: [2]}, {write: [1, 3]},
    {keep: [[1, 2], [1, 2]]}, {keep: [[1, 2], [2, 3]]}, {keep: [[1, 2], [2, 4, 1]]},
  ]) assert.throws(() => open().select({...choice, ...edit}));
  const doc = sample();
  delete doc.baseline.keep_on_verify;
  assert.throws(() => open(doc).select(choice));
  assert.doesNotThrow(() => open(doc).select(all()));
});

test("a selection expands once and cannot be redirected by changing the display or original input", () => {
  const input = query(), doc = sample(), review = reviewQuery(input);
  input.old = "other";
  input.paths[0] = "other";
  const {view, select} = review.inspect(doc);
  doc.hits[0].path = "other";
  doc.id = "R" + "b".repeat(24);
  view.files.reverse();
  view.files[2].path = "other";
  view.files[2].hits.length = 0;
  assert.throws(() => select({...all(), id: doc.id}));
  const args = select(all());
  assert.equal(args[0], id);
  assert.equal(args[2], "EAST");
  assert.deepEqual(args.slice(-3), [archive, current, local]);
  assert.ok(Object.isFrozen(review.find) && Object.isFrozen(args));
  assert.throws(() => select(all()));
});

test("requires complete coverage, an exact saved search and one full page of OLD hits", () => {
  for (const change of [
    {id: null}, {id: id.slice(1)}, {id: id + "\n"}, {schema_version: 2},
    {cli_exit: 2}, {verdict: "unknown"}, {boundary: "directory"}, {observation: "rechecked"},
    {complete: false}, {issue_count: 1}, {issues: [{}]}, {issues_truncated: true},
    {storage_error: "write failed"}, {page: 2}, {has_more: true}, {retained: 4},
    {hit_pattern: 1}, {hit_capture_complete: false}, {counts: [4, 2]}, {counts: [5, -1]},
    {total: 5}, {files_read: 2}, {keep_line_count: 1}, {counts: [5, 1, 0]},
  ]) assert.throws(() => open({...sample(), ...change}), JSON.stringify(change));
  for (const key of ["exact_ready", "index_ready"]) {
    const doc = sample();
    doc.baseline[key] = false;
    assert.throws(() => open(doc));
  }
});

test("binds the query to exact literals, file filters, encodings and scope", () => {
  for (const change of [
    {query: "east"}, {also: ["central"]}, {also: ["CENTRAL", "EXTRA"]}, {scope: "tracked"},
    {paths: ["Settings"]}, {globs: ["*.cfg"]}, {encoding: []}, {commit: "HEAD"},
    {encoding_paths: ["settings/current=gbk"]}, {encoding_paths: null}, {suffixes: [".txt"]},
    {context: 2}, {regex: true}, {limit: 99}, {hit_pattern: 1}, {keep_lines: [archive + ":2"]},
  ]) {
    const doc = sample();
    Object.assign(doc.query, change);
    assert.throws(() => open(doc), JSON.stringify(change));
  }
  for (const change of [
    {old: ""}, {new: "EAST"}, {old: "--json"}, {new: "A\nB"}, {scope: "directory"},
    {paths: new Array(1)}, {globs: ["--all"]}, {encoding: null}, {unknown: true},
  ]) assert.throws(() => reviewQuery({...query(), ...change}));
});

test("rejects clipped, duplicate, invalid or inconsistent coordinates and encodings", () => {
  for (const change of [
    {pattern: 1}, {encoding: "latin1"}, {encoding: "utf-8"}, {clipped: true},
    {line: 0}, {column: 0}, {column: 4}, {text: "🚢=WEST"}, {column: 2.5},
    {line: 4, column: 1, text: "EAST"},
  ]) {
    const doc = sample();
    Object.assign(doc.hits[2], change);
    assert.throws(() => open(doc), JSON.stringify(change));
  }
});

test("requires exactly the non-overlapping literal columns of each original line", () => {
  const doc = sample();
  doc.query.query = "aa";
  doc.counts = [3, 1];
  doc.total = 4;
  doc.retained = 3;
  doc.hits = [2, 4, 7].map(column => ({
    ...doc.hits[2], text: "🚢aaaa🚢aaa", column,
  }));
  const review = reviewQuery({...query(), old: "aa"});
  const valid = review.inspect(doc);
  assert.equal(valid.select({id, expect: 3, write: [1]}).at(-1), current);
  for (const change of [
    {column: 3}, {column: 2}, {text: "🚢aaaa🚢aaa "}, {text: "🚢aaaa🚢aaa\n"},
  ]) {
    const hits = doc.hits.slice();
    hits[1] = {...hits[1], ...change};
    assert.throws(() => review.inspect({...doc, hits}), JSON.stringify(change));
  }
  assert.throws(() => review.inspect({
    ...doc, counts: [2, 1], total: 3, retained: 2, hits: doc.hits.slice(0, 2),
  }));
});

test("refuses unsafe Git spellings and preserves case when expanding filenames", () => {
  for (const name of [
    "", "-x", "/root", "C:/target", "a\\b", "a//b", "a/./b", "a/../b", "a/b.",
    "a/b ", "a/.GiT/index", "a/.GitIgnore", "name:stream", "a/*.ini", "a/\0b",
    "a/\u202eb", "a/\ud800", "a/\nfile",
  ]) {
    const doc = sample();
    doc.hits[4].path = name;
    assert.throws(() => open(doc), JSON.stringify(name));
  }
  const doc = sample();
  doc.hits[4].path = "settings/current/CASE.ini";
  assert.equal(open(doc).select(all()).at(-1), "settings/current/CASE.ini");
});

test("rejects unknown, repeated, missing, fractional and sparse selections", () => {
  for (const change of [
    {id: id.toLowerCase()}, {write: []}, {write: [1, 2]}, {write: [1, 2, 3, 1]},
    {write: [1, 2, 4]}, {write: [1, 2, , 3]}, {keep: new Array(1)}, {keep: [[2, ,]]},
    {keep: [[, 2]]}, {keep: [[4, 2]]}, {expected: 5}, {expect: 6}, {expect: 4},
  ]) assert.throws(() => open().select({...all(), ...change}));
  for (const n of [null, false, "1", 0, -1, NaN, 1.5, Infinity, 2 ** 53]) {
    assert.throws(() => open().select({...all(), expect: n}));
    assert.throws(() => open().select({...all(), write: [n, 2, 3]}));
    assert.throws(() => open().select({...all(), expect: 4, keep: [[2, n]]}));
  }
});

test("the CLI omits an empty glob list", () => {
  const doc = sample();
  delete doc.query.globs;
  assert.throws(() => open(doc));
  const unfiltered = reviewQuery({...query(), globs: []});
  assert.doesNotThrow(() => unfiltered.inspect(doc));
  doc.query.globs = null;
  assert.throws(() => unfiltered.inspect(doc));
});

test("plain text display escapes directional controls without altering data", () => {
  const text = "A\u0085\u061c\u200f\u202e\u2066\nB";
  const display = reviewQuery.display({text});
  assert.equal(display, '{"text":"A\\u0085\\u061c\\u200f\\u202e\\u2066\\nB"}');
  assert.equal(JSON.parse(display).text, text);
  assert.throws(() => reviewQuery({...query(),old:text.slice(0,2)}));
});

function response() {
  return {
    verdict:"passed", phase:"done", reason:null, partial_path:null, baseline_id:id,
    written:[current,local],
    verification:{
      verdict:"passed", cli_exit:0, complete:true, boundary:"git_root", baseline_id:id,
      id:"R"+"9".repeat(24), index_entries:{verdict:"passed",reason:null}, counts:[2,4],
      issue_count:0, issues:[], issues_truncated:false,
      replacement:{verdict:"passed",complete:true,baseline_files_read:4,checked_files:4,
        original_occurrences:5,verified_replacements:3,confirmed_counts:[2,4],
        mismatch_count:0,unavailable_count:0},
      edit_summary:{changed_path_count:2,changed_paths_truncated:false,changed_paths:[current,local],
        protected_occurrences:2,old_count:2,old_locations_truncated:false,
        old_locations:[{path:archive,line:2,column:1},{path:archive,line:2,column:6}]},
    },
  };
}

const exceptArchive = () => ({id,expect:3,write:[3,2],keep:[[1,2]]});

function many(n) {
  const doc = sample();
  const hits = Array.from({length:n}, (_,i) => ({
    ...doc.hits[4], line:i+1, column:1, text:"EAST",
  }));
  const pages = [];
  for (let i=0; i<n; i+=100) {
    pages.push({...doc, hits:hits.slice(i,i+100), page:i/100+1, counts:[n,1], total:n+1,
      retained:n, has_more:i+100<n, ...(i ? {stale_paths:[]} : {})});
  }
  return pages;
}

test("collect retains the first page and produces one complete review only", () => {
  const q = reviewQuery(query());
  for (const n of [1, 100, 101, 200, 201, 2048]) {
    const [first, ...rest] = many(n);
    if (n > 100) assert.throws(() => q.inspect(first));
    const pending = q.collect(first);
    assert.ok(Object.isFrozen(pending.pages) && pending.pages.every(Object.isFrozen));
    assert.deepEqual(pending.pages, rest.map((_,i) => ["show", id, "--page", String(i+2), "--ascii-json"]));
    first.hits[0].path = "wrong";
    first.counts[0] = 0;
    first.baseline.keep_on_verify = false;
    const review = pending.finish(rest);
    assert.equal(review.view.files[0].hits.length,n);
    assert.equal(review.view.allowKeep,true);
    assert.equal(review.select({id,expect:n,write:[1]}).at(-1),local);
    assert.throws(() => pending.finish(rest));
  }
});

test("a page must belong to the original search, with every OLD hit still available", () => {
  const q = reviewQuery(query()), [first,second] = many(101);
  for (const change of [{page:2}, {has_more:false}, {retained:100}, {hit_capture_complete:false},
    {hits:first.hits.slice(1)}, {storage_error:"disk"}, {stale_paths:[local]}]) {
    assert.throws(() => q.collect({...first,...change}));
  }
  assert.throws(() => q.collect(many(2049)[0]));
  const pending = q.collect(first);
  assert.throws(() => pending.finish([]));
  assert.throws(() => pending.finish([second,second]));
  for (const change of [{schema_version:2}, {observation:"rechecked"}, {id:"R"+"v".repeat(24)},
    {page:1}, {counts:[101,0]}, {total:101}, {files_read:3}, {stale_paths:[local]}, {stale_paths:undefined},
    {has_more:true}, {issues:[{}]}, {retained:100}, {hit_pattern:1}, {hit_capture_complete:false},
    {query:{...second.query,scope:"tracked"}}, {hits:[first.hits[0]]}, {hits:[]},
    {hits:[{...second.hits[0],clipped:true}]}, {hits:[{...second.hits[0],encoding:"gbk"}]}]) {
    assert.throws(() => pending.finish([{...second,...change}]), JSON.stringify(change));
  }
});

test("exception count and UTF-8 path length respect the CLI limits", () => {
  const [first,second] = many(130);
  const review = reviewQuery(query()).collect(first).finish([second]);
  const keep = Array.from({length:129}, (_,i) => [1,i+1]);
  assert.throws(() => review.select({id,expect:1,write:[1],keep}));
  review.select({id,expect:2,write:[1],keep:keep.slice(0,128)});
  const [two] = many(2);
  for (const h of two.hits) h.path = "站".repeat(1365) + "ab";
  assert.throws(() => open(two).select({id,expect:1,write:[1],keep:[[1,1]]}), /path too long/);
  for (const h of two.hits) h.path = h.path.slice(0,-1);
  open(two).select({id,expect:1,write:[1],keep:[[1,1]]});
});

test("a receipt includes remaining positions even in a fully protected file", () => {
  const review = open(), result = response();
  assert.throws(() => review.receipt(result));
  review.select(exceptArchive());
  const receipt = review.receipt(result);
  assert.deepEqual(receipt.changed, [current,local]);
  assert.deepEqual(receipt.remaining, result.verification.edit_summary.old_locations);
  assert.equal(receipt.edits, 3);
  assert.equal(receipt.indexSame, true);
  assert.equal(receipt.verificationId, result.verification.id);
  assert.equal(receipt.id, id);
  result.verification.edit_summary.old_locations.length = 0;
  assert.equal(receipt.remaining.length, 2);
});

test("no receipt for an unrelated, partial, mismatching or truncated write", () => {
  const review = open();
  review.select(exceptArchive());
  for (const [part, changes] of [
    [r => r, [{written:[archive,current]}, {written:[local,local]}, {partial_path:local},
      {verdict:"stopped"}, {phase:"verify"}, {baseline_id:"other"}]],
    [r => r.verification, [{cli_exit:1}, {baseline_id:"other"}, {id}, {storage_error:"blocked"},
      {query:{...sample().query,encoding_paths:["settings=gbk"]}},
      {issue_count:1}, {issues:[{}]}, {complete:false}, {counts:[1,4]}, {boundary:"directory"},
      {index_entries:{verdict:"unknown"}}, {index_entries:{verdict:"failed"}}]],
    [r => r.verification.replacement, [{verdict:"unknown"}, {complete:false}, {checked_files:3},
      {verified_replacements:4}, {confirmed_counts:[1,4]}, {mismatch_count:1}, {unavailable_count:1}]],
    [r => r.verification.edit_summary, [{changed_paths_truncated:true}, {old_locations_truncated:true},
      {changed_paths:[archive,local]}, {protected_occurrences:1}, {old_count:1}, {old_locations:[]},
      {old_locations:[{path:archive,line:2,column:1},{path:archive,line:2,column:1}]},
      {old_locations:[{path:archive,line:2,column:1},{path:"other",line:2,column:6}]}]],
  ]) {
    for (const change of changes) {
      const bad = response();
      Object.assign(part(bad),change);
      assert.throws(() => review.receipt(bad), JSON.stringify(change));
      assert.throws(() => review.readback(bad), JSON.stringify(change));
    }
  }
});

test("a shortened path list uses the checked writer result without a second command", () => {
  const review = open(), report = response();
  assert.throws(() => review.readback(report));
  review.select(exceptArchive());
  const expected = review.receipt(report);
  const summary = report.verification.edit_summary;
  summary.changed_paths_truncated = true;
  summary.changed_paths = [local];
  assert.throws(() => review.readback(report), /path mismatch/);
  summary.changed_paths = [current];
  assert.throws(() => review.receipt(report), /summary incomplete/);
  const pending = review.readback(report);
  assert.deepEqual(pending.pages, []);
  report.written.pop();
  summary.old_locations[0].path = local;
  assert.throws(() => pending.finish([{}]));
  const first = pending.finish([]);
  assert.deepEqual(first, expected);
  first.changed.pop();
  first.remaining.pop();
  assert.deepEqual(pending.finish([]), expected);
});

test("only the verified OLD page can complete a short list of protected locations", () => {
  const review = open(), report = response();
  review.select(exceptArchive());
  const expected = review.receipt(report);
  const v = report.verification, summary = v.edit_summary;
  summary.old_locations.pop();
  summary.old_locations_truncated = true;
  assert.throws(() => review.receipt(report));
  const {pages, finish} = review.readback(report);
  assert.deepEqual(pages, [["show", v.id, "--page", "1", "--ascii-json"]]);
  assert.ok(Object.isFrozen(pages) && Object.isFrozen(pages[0]));
  const page = {...sample(), id:v.id, observation:"rechecked", stale_paths:[],
    counts:[2,4], hits:sample().hits.slice(0,2), retained:2};
  assert.deepEqual(finish([page]), expected);
  for (const change of [
    {stale_paths:[archive]}, {hits:page.hits.slice().reverse()}, {hits:[page.hits[0],page.hits[0]]},
    {hits:page.hits.map(h => ({...h, clipped:true}))}, {hit_pattern:1}, {retained:1},
    {files_read:3}, {counts:[2,3]}, {issue_count:1}, {cli_exit:1}, {page:2}, {has_more:true},
    {hits:page.hits.map(h => ({...h, text:"EAST=EAST=EAST"}))},
  ]) assert.throws(() => finish([{...page, ...change}]), JSON.stringify(change));
  summary.old_count = v.counts[0] = v.replacement.confirmed_counts[0] = 2049;
  assert.throws(() => review.readback(report), /retention limit/);
});

function nativeSample() {
  const {page, has_more, hits, compact, ...doc} = sample();
  return {...doc, kind:"search_review", review:{files:[
    {path:archive, encoding:"gbk", count:2, rows:[[2,[1,6],"EAST=EAST"]]},
    {path:current, encoding:"utf-16le", count:2, rows:[[1,[3],"🚢=EAST"],[4,[1],"EAST"]]},
    {path:local, encoding:"utf-8", count:1, rows:[[8,[2],"#EAST"]]},
  ]}};
}

test("the host sends the canonical encoding pattern and requires the same rule back", () => {
  const encoding = ["./settings/./classic/**/*.ini=gbk"];
  const q = reviewQuery({...query(),encoding}).native;
  assert.deepEqual(q.find, reviewQuery(query()).native.find);
  q.inspect(nativeSample());
  const mismatched = nativeSample();
  mismatched.query.encoding = encoding;
  assert.throws(() => q.inspect(mismatched), /query mismatch/);
  for (const pat of ["/root","app/../x","./","app//dir","app/.","C:/x"]) {
    assert.throws(() => reviewQuery({...query(),encoding:[pat+"=gbk"]}));
  }
  if (process.platform === "win32") {
    const windows = [String.raw`.\settings\classic\**\*.ini=gbk`];
    assert.deepEqual(reviewQuery({...query(),encoding:windows}).native.find, q.find);
  }
});

test("suffixes bind effective globs and literal encoding paths retain brackets and equals", () => {
  const input = {...query(), globs:[], encoding:[], suffixes:[".ini",".tar.gz"],
    encoding_paths:["./settings//classic/./=gbk", "./settings/current/[A]=B.ini=utf-16le"]};
  const paths = ["settings/classic=gbk", "settings/current/[A]=B.ini=utf-16le"];
  const q = reviewQuery(input), doc = nativeSample();
  Object.assign(doc.query, {globs:["*.ini","*.tar.gz"], encoding:[], encoding_paths:paths});
  doc.review.files[1].path = "settings/current/[A]=B.ini";
  const flags = ["--suffix",".ini","--suffix",".tar.gz","--encoding-path",paths[0],"--encoding-path",paths[1]];
  for (const args of [q.find, q.native.find]) assert.deepEqual(args.slice(8,16), flags);
  if (process.platform === "win32") {
    const windows = input.encoding_paths.map(s => s.replaceAll("/", "\\"));
    assert.deepEqual(reviewQuery({...input,encoding_paths:windows}).find, q.find);
  }
  input.suffixes.pop();
  input.encoding_paths.pop();
  const {view} = q.native.inspect(doc);
  assert.deepEqual(view.globs, doc.query.globs);
  assert.deepEqual(view.encoding_paths, paths);
  for (const change of [
    {globs:[".ini",".tar.gz"]}, {globs:["*.ini"]}, {suffixes:[".ini"]}, {encoding:["*.ini=gbk"]},
    {encoding_paths:undefined}, {encoding_paths:[]}, {encoding_paths:[...paths].reverse()},
    {encoding_paths:[paths[0],"settings/current/A=B.ini=utf-16le"]},
  ]) assert.throws(() => q.native.inspect({...doc,query:{...doc.query,...change}}), /query mismatch/);
});

test("every saved page must retain the requested encoding paths and suffix scope", () => {
  const q = reviewQuery({...query(), globs:[], suffixes:[".ini"], encoding:[],
    encoding_paths:["settings/classic=gbk"]});
  const [first, second] = many(101);
  Object.assign(first.query, {encoding:[], encoding_paths:["settings/classic=gbk"]});
  second.query = {...first.query};
  const pending = q.collect(first);
  for (const change of [{encoding_paths:["settings=gbk"]},{globs:["*.cfg"]}]) {
    assert.throws(() => pending.finish([{...second, query:{...second.query,...change}}]), /query mismatch/);
  }
  assert.deepEqual(pending.finish([second]).view.encoding_paths, first.query.encoding_paths);
  const original = reviewQuery({...query(), encoding:[]});
  assert.throws(() => original.collect(first), /query mismatch/);
});

test("rejects mixed filters, invalid suffixes and overlapping literal encoding paths", () => {
  const input = {...query(), globs:[], encoding:[]};
  assert.throws(() => reviewQuery({...query(), suffixes:[".ini"]}));
  assert.throws(() => reviewQuery({...query(), encoding_paths:["settings=gbk"]}));
  for (const s of ["env",".","..env",".env.",".a b",".a\u3000b",".a\nb",...Array.from("/\\:*?[]{}", c => ".x"+c)]) {
    assert.throws(() => reviewQuery({...input, suffixes:[s]}), s);
  }
  const build = (...encoding_paths) => reviewQuery({...input, encoding_paths});
  for (const s of ["","./","/abs","C:/x","a:b","a\nb","a/*","a?","a/../b"]) {
    assert.throws(() => build(s+"=gbk"), s);
  }
  for (const s of ["legacy","legacy=","legacy=invalid"]) assert.throws(() => build(s), s);
  for (const child of ["./legacy/","legacy//child"]) {
    assert.throws(() => build("legacy=gbk", child+"=utf8"), /overlapping/);
    assert.throws(() => build(child+"=utf8", "legacy=gbk"), /overlapping/);
  }
  if (process.platform === "win32") {
    for (const s of ["d/CON.ini","d/LPT1","d/file.","d/file "]) assert.throws(() => build(s+"=gbk"));
  } else {
    assert.throws(() => build("d\\file=gbk"));
  }
  assert.doesNotThrow(() => build("legacy=gbk","legacy2=utf8"));
});

test("native previews count hits, keep whole lines and leave the choice open", () => {
  assert.equal(open().preview, undefined);
  const doc = nativeSample(), review = reviewQuery(query()).native.inspect(doc);
  doc.review.files[0].rows.length = 0;
  review.view.files.reverse();
  const rule = {keepPrefix:"EAST"};
  const draft = review.preview(rule);
  assert.deepEqual(draft, {rule, expect:2, write:[2,3], keep:[[1,2],[2,4]]});
  assert.throws(() => review.select(draft));
  assert.throws(() => review.select({id,...draft}));
  assert.deepEqual(review.preview({all:true}), {rule:{all:true}, expect:5, write:[1,2,3], keep:[]});
  const {args, check} = review.selectKept(exceptArchive());
  assert.deepEqual(args.slice(-6), ["--keep-line", archive+":2", "--receipt", "--write", local, current]);
  assert.throws(() => review.preview(rule));
  assert.equal(check(0, keptReport()).edits, 3);
});

function unavailable(review, rule) {
  const draft = review.preview(rule);
  assert.deepEqual(draft, {rule, unavailable:draft.unavailable});
  assert.equal(typeof draft.unavailable, "string");
  assert.ok(draft.unavailable.length);
}

test("prefixes are literal, case sensitive and anchored at the start of the original line", () => {
  const doc = nativeSample();
  doc.review.files[2].rows = [[8,[5]," #.*EAST"]];
  const review = reviewQuery(query()).native.inspect(doc);
  for (const keepPrefix of [" ", " #.*", " #.*E"]) {
    assert.deepEqual(review.preview({keepPrefix}), {rule:{keepPrefix}, expect:4, write:[1,2], keep:[[3,8]]});
  }
  assert.deepEqual(review.preview({keepPrefix:"🚢"}), {
    rule:{keepPrefix:"🚢"}, expect:4, write:[1,2,3], keep:[[2,1]],
  });
  for (const keepPrefix of ["#.*", ".*", "east", "=EAST"]) unavailable(review, {keepPrefix});
});

test("require an explicit preview rule and respect the baseline's exception capability", () => {
  const doc = nativeSample();
  delete doc.baseline.keep_on_verify;
  const review = reviewQuery(query()).native.inspect(doc);
  for (const rule of [
    undefined, null, {}, [], "all", {all:false}, {all:1}, {all:true,keepPrefix:"#"},
    {keepPrefix:"#",write:[1]}, {all:true,id}, Object.create({all:true}),
  ]) assert.throws(() => review.preview(rule));
  for (const keepPrefix of [null, 1, "", "\n", "\r", "\0", "#\t", "\u202e", "\u2066", "\ud800"]) {
    assert.throws(() => review.preview({keepPrefix}));
  }
  unavailable(review, {keepPrefix:"EAST"});
  assert.equal(review.preview({all:true}).expect, 5);
  assert.doesNotThrow(() => review.select(all()));
});

test("preview refuses empty edits and selections beyond the file, line or path limits", () => {
  const q = reviewQuery(query()).native;
  function fixture(n, lines) {
    const doc = nativeSample();
    doc.review.files = Array.from({length:n}, (_,i) => ({
      path:"settings/" + i + ".ini", encoding:"utf-8", count:lines,
      rows:Array.from({length:lines}, (_,j) => j ? [j+1,[2],"#EAST"] : [1,[1],"EAST"]),
    }));
    doc.files_read = n;
    doc.counts = [n*lines,0];
    doc.total = doc.retained = n*lines;
    return doc;
  }
  const rule = {keepPrefix:"#"};
  const limit = q.inspect(fixture(64,3)).preview(rule);
  assert.equal(limit.write.length, 64);
  assert.equal(limit.keep.length, 128);
  unavailable(q.inspect(fixture(65,1)), {all:true});
  unavailable(q.inspect(fixture(2,1)), {keepPrefix:"EAST"});
  unavailable(q.inspect(fixture(1,130)), rule);
  const doc = fixture(1,2);
  doc.review.files[0].path = "settings/" + "中/".repeat(1024) + "x.ini";
  unavailable(q.inspect(doc), rule);
});

test("native review binds the same explicit selection and requests the full receipt", () => {
  const q = reviewQuery(query()), doc = nativeSample();
  assert.deepEqual(q.native.find, [
    "find", "EAST", "--also", "CENTRAL", "--scope", "working", "--path", "settings",
    "-g", "*.ini", "--encoding", "settings/classic/**/*.ini=gbk",
    "--limit", "100", "--review", "--ascii-json",
  ]);
  const review = q.native.inspect(doc);
  assert.deepEqual(review.view, open().view);
  doc.review.files[1].path = "other";
  review.view.files.reverse();
  assert.throws(() => review.select({...all(), write:[1,2]}));
  const args = review.select(exceptArchive());
  assert.ok(Object.isFrozen(q.native.find) && Object.isFrozen(args));
  assert.deepEqual(args.slice(-6), ["--keep-line", archive+":2", "--receipt", "--write", local, current]);
  assert.throws(() => review.select(all()));
  const report = response(), v = report.verification;
  assert.throws(() => review.receipt(report));
  v.receipt = {changed:[current,local], remaining:[{path:archive, positions:[[2,1],[2,6]]}]};
  const got = review.receipt(report);
  assert.deepEqual(got.remaining, v.edit_summary.old_locations);
  assert.deepEqual(got.changed, [current,local]);
  assert.equal(got.verificationId, v.id);
  v.edit_summary.changed_paths = [current];
  v.edit_summary.changed_paths_truncated = true;
  assert.deepEqual(review.receipt(report), got);
  v.receipt.changed.reverse();
  assert.throws(() => review.receipt(report));
});

test("native receipt represents a verified zero with an explicit empty list", () => {
  const review = reviewQuery(query()).native.inspect(nativeSample());
  const {check} = review.selectKept(all());
  const report = response(), v = report.verification;
  report.written = [archive,current,local];
  v.counts = [0,6];
  Object.assign(v.replacement, {verified_replacements:5,confirmed_counts:[0,6]});
  Object.assign(v.edit_summary, {changed_path_count:3,changed_paths:report.written,
    protected_occurrences:0,old_count:0,old_locations:[]});
  v.receipt = {changed:[...report.written],remaining:[]};
  assert.deepEqual(review.receipt(report).remaining, []);
  assert.deepEqual(check(0, report).remaining, []);
  delete v.receipt.remaining;
  assert.throws(() => review.receipt(report));
});

function keptReport() {
  const report = response();
  report.verification.receipt = {changed:[current,local],remaining:[{path:archive,positions:[[2,1],[2,6]]}]};
  return report;
}

test("only kept positions are accepted once, using the original private columns", () => {
  assert.equal(open().selectKept, undefined);
  const sample = nativeSample(), review = reviewQuery(query()).native.inspect(sample);
  const choice = exceptArchive(), {args, check} = review.selectKept(choice);
  assert.deepEqual(args, reviewQuery(query()).native.inspect(nativeSample()).select(exceptArchive()));
  assert.ok(Object.isFrozen(args));
  choice.keep[0][1] = 3;
  sample.review.files[0].rows[0][1].reverse();
  review.view.files[0].hits.pop();
  assert.throws(() => review.selectKept(all()), /already selected/);
  assert.throws(() => review.select(all()), /already selected/);
  const report = keptReport();
  assert.deepEqual(check(0, report), review.receipt(report));
  assert.throws(() => check(0, report), /already used/);
});

test("same number of remaining OLD hits on different paths, lines or columns is insufficient", () => {
  for (const [path,line,second] of [[local,2,6],[archive,3,6],[archive,2,7]]) {
    const review = reviewQuery(query()).native.inspect(nativeSample());
    const {check} = review.selectKept(exceptArchive());
    review.view.files[0].hits[1][1] = second;
    const report = keptReport(), v = report.verification;
    v.edit_summary.old_locations = [{path,line,column:1},{path,line,column:second}];
    v.receipt.remaining = [{path, positions:[[line,1],[line,second]]}];
    assert.deepEqual(review.receipt(report).remaining, v.edit_summary.old_locations);
    assert.throws(() => check(0, report), /positions differ/);
    assert.throws(() => check(0, keptReport()), /already used/);
  }
});

test("single pass rejects a forged position even if both displayed lists are changed", () => {
  const doc = nativeSample();
  doc.query.also = ["EAST2"];
  const review = reviewQuery({...query(),new:"EAST2"}).native.inspect(doc);
  const {check,expectedRemaining} = review.selectSession(exceptArchive(),"replaceOnce");
  assert.deepEqual(expectedRemaining, [
    {path:archive,line:2,column:1},{path:archive,line:2,column:6},
    {path:current,line:1,column:3},{path:current,line:4,column:1},{path:local,line:8,column:2},
  ]);
  expectedRemaining.at(-1).column++;
  const report = keptReport(), v = report.verification;
  v.counts = v.replacement.confirmed_counts = [5,4];
  v.edit_summary.old_count = 5;
  v.edit_summary.old_locations = expectedRemaining;
  v.receipt.remaining.push({path:current,positions:[[1,3],[4,1]]},{path:local,positions:[[8,3]]});
  assert.deepEqual(review.receipt(report).remaining,expectedRemaining);
  assert.throws(() => check(0,report),/positions differ/);
  assert.throws(() => check(0,report),/already used/);
});

test("predict joins between edits, skip protected rows and bound remaining positions", () => {
  function row(text, next, columns) {
    const doc = nativeSample(), count = columns.length;
    doc.query.query = "aa";
    doc.query.also = [next];
    doc.review.files = [{path:current,encoding:"utf-8",count,rows:[[1,columns,text]]}];
    doc.counts = [count,0];
    doc.total = doc.retained = count;
    return reviewQuery({...query(),old:"aa",new:next}).native.inspect(doc);
  }
  const rule = {all:true};
  assert.throws(() => row("aaaa","a",[1,3]).proposal(rule,"onlyKept"),/creates OLD/);
  const repeated = row("aaaaa","aaa",[1,3]).proposal(rule,"replaceOnce");
  assert.deepEqual(repeated.expectedRemaining.map(h=>h.column),[1,3,5]);
  const doc = nativeSample();
  doc.query.also = ["EAS"];
  doc.review.files[0].rows = [[2,[1,7],"EASTT=EAST"]];
  const review = reviewQuery({...query(),new:"EAS"}).native.inspect(doc);
  const kept = review.selectSession(exceptArchive(),"onlyKept");
  assert.deepEqual(kept.expectedRemaining.map(h=>h.column),[1,7]);
  const full = row("aa","aa".repeat(2048),[1]).proposal(rule,"replaceOnce");
  assert.equal(full.expectedRemaining.length,2048);
  assert.throws(() => row("aa","aa".repeat(2049),[1]).proposal(rule,"replaceOnce"),/2048/);
});

test("nonzero or missing exit, unrelated baseline and incomplete evidence consume the check", () => {
  for (const code of [1, null, "0", undefined]) {
    const {check} = reviewQuery(query()).native.inspect(nativeSample()).selectKept(exceptArchive());
    assert.throws(() => check(code, keptReport()), /exit/);
    assert.throws(() => check(0, keptReport()), /already used/);
  }
  for (const change of [
    v => v.baseline_id = v.id, v => delete v.receipt, v => v.index_entries.verdict = "unknown",
    v => v.replacement.checked_files--, v => v.receipt.remaining[0].positions.pop(),
  ]) {
    const {check} = reviewQuery(query()).native.inspect(nativeSample()).selectKept(exceptArchive());
    const report = keptReport();
    change(report.verification);
    assert.throws(() => check(0, report), String(change));
    assert.throws(() => check(0, keptReport()), /already used/);
  }
});

test("native review rejects partial, mismatched and malformed line groups", () => {
  const q = reviewQuery(query());
  assert.throws(() => q.native.inspect(sample()));
  assert.throws(() => q.inspect(nativeSample()));
  for (const change of [
    d => d.kind = "search", d => d.hits = [], d => d.page = 1, d => d.has_more = true,
    d => d.hit_capture_complete = false, d => d.query.context = 1, d => d.review.files[0].nearby = [[1,"x"]],
    d => d.baseline.index_ready = false, d => d.query.globs = [], d => d.issues = [{}],
    d => d.review.files.pop(), d => d.review.files[1].count++,
    d => d.review.files[2].path = current, d => d.review.files[1].rows.reverse(),
    d => d.review.files[0].rows[0][1].reverse(), d => d.review.files[0].rows[0][1].pop(),
    d => d.review.files[1].rows[0][1][0] = 4, d => d.review.files[0].rows[0][1][1] = 1,
    d => d.review.files[1].rows[1].push("extra"), d => d.review.files[2].rows[0][2] = "#EAST EAST",
  ]) {
    const doc = nativeSample();
    change(doc);
    assert.throws(() => q.native.inspect(doc), String(change));
  }
});

test("native receipt checks the full list against the verified prefix and final counts", () => {
  const doc = nativeSample(), n = 21;
  doc.query.also = ["PRE_EAST"];
  doc.counts = [n,0];
  doc.total = doc.retained = n;
  doc.capture_complete = true;
  doc.review.files = [{path:local, encoding:"utf-8", count:n,
    rows:Array.from({length:n}, (_,i) => [i+1,[1],"EAST"])}];
  const review = reviewQuery({...query(),new:"PRE_EAST"}).native.inspect(doc);
  review.select({id,expect:n,write:[1]});
  const report = response(), v = report.verification;
  report.written = [local];
  v.counts = [n,n];
  Object.assign(v.replacement, {original_occurrences:n, verified_replacements:n, confirmed_counts:[n,n]});
  const expected = Array.from({length:n}, (_,i) => ({path:local,line:i+1,column:5}));
  Object.assign(v.edit_summary, {changed_path_count:1, changed_paths:[local], protected_occurrences:0,
    old_count:n, old_locations_truncated:true, old_locations:expected.slice(0,20)});
  v.receipt = {changed:[local], remaining:[{path:local,positions:expected.map(h => [h.line,h.column])}]};
  assert.deepEqual(review.receipt(report).remaining, expected);
  for (const change of [
    r => r.id = id, r => r.index_entries.verdict = "failed", r => r.receipt.changed = [],
    r => r.receipt.remaining[0].path = current, r => r.edit_summary.old_locations[0].column++,
    r => r.receipt.remaining[0].positions.pop(), r => r.receipt.remaining[0].positions[20] = [20,5],
    r => r.receipt.remaining[0].positions[20] = [21,0], r => r.receipt.remaining[0].positions[20] = [21,5,1],
    r => r.receipt.remaining.push({path:local,positions:[r.receipt.remaining[0].positions.pop()]}),
  ]) {
    const bad = JSON.parse(JSON.stringify(report));
    change(bad.verification);
    assert.throws(() => review.receipt(bad), String(change));
  }
});

// Original "🚢 XC AB BC T" becomes "🚢 ABC T Z T". The new BC
// crosses a replacement boundary and overlaps the new AB.
function batch() {
  const id = "R"+"a".repeat(24), name = "src/entry.ini";
  const form = {pairs:[["X","AB"],["AB","T"],["BC","Z"]], paths:["src"],
    scope:"tracked",suffixes:[".ini"],encoding_paths:["src=auto"]};
  const query = {query:"X",also:["AB","AB","T","BC","Z"],paths:["src"],scope:"tracked",
    globs:["*.ini"],encoding_paths:["src=auto"],simultaneous:true,source_hits_only:true};
  const files = [{file:1,path:name,count:3,encoding:"utf-8",
    rows:[[1,[[0,3],[2,6],[4,9]],"🚢 XC AB BC T"]]}];
  const doc = {schema_version:1,kind:"numbered_pair_review",id,cli_exit:0,boundary:"git_root",
    complete:true,observation:"single_pass",verdict:"observed",files_read:2,source_count:3,
    baseline:{exact_ready:true,index_ready:true,planned_replacements:3},
    issues:[],counts:[1,1,1,2,1,0],query,review:{files}};
  const counts = [0,1,1,3,1,1]; // One T was already on a line without sources.
  const remaining = [{path:name,pattern:2,line:1,column:3},{path:name,pattern:4,line:1,column:4}];
  const report = {phase:"done",verdict:"passed",partial_path:null,reason:null,baseline_id:id,
    written:[name],verification:{id:"R"+"b".repeat(24),cli_exit:0,baseline_id:id,complete:true,
      verdict:"passed",boundary:"git_root",issues:[],issue_count:0,issues_truncated:false,
      counts,index_entries:{verdict:"passed",reason:null},
      replacement:{verdict:"passed",complete:true,checked_files:2,baseline_files_read:2,
        original_occurrences:3,verified_replacements:3,planned_replacements:3,
        mismatch_count:0,mismatches:[],unavailable_count:0,unavailable:[],confirmed_counts:[...counts]},
      edit_summary:{protected_occurrences:0,changed_path_count:1,changed_paths:[name],
        changed_paths_truncated:false,old_count:2,old_locations:structuredClone(remaining),
        old_locations_truncated:false},
      receipt:{changed:[name],remaining:remaining.map(h => ({
        path:name,pattern:h.pattern,positions:[[h.line,h.column]],
      }))}}};
  return {form,doc,report,remaining,choice:{id,expect:3,write:[1],keep:[]}};
}

test("paired host predicts joins and checks both receipt orderings exactly once", () => {
  const {form,doc,report,remaining,choice} = batch();
  const query = reviewQuery.pairs(form);
  assert.deepEqual(query.find,["find","--pair","X","AB","--pair","AB","T","--pair","BC","Z",
    "--scope","tracked","--path","src","--suffix",".ini","--encoding-path","src=auto",
    "--review","--numbered","--ascii-json"]);
  form.pairs[0][1] = "changed";
  const review = query.inspect(doc);
  doc.review.files[0].rows.length = 0;
  const offer = review.proposal({all:true});
  assert.throws(() => review.proposal({all:true}));
  assert.deepEqual(offer.expectedRemaining,remaining);
  offer.expectedRemaining[0].column++;
  const check = offer.confirm(choice);
  assert.throws(() => offer.confirm(choice));
  assert.deepEqual(check(0,report).remaining,remaining);
  assert.throws(() => check(0,report));
});

test("native hosts check decoder totals against both the scope and the displayed files", () => {
  const one = nativeSample();
  const q = reviewQuery(query()).native;
  const totals = {"utf-8":2,"utf-16le":1,gbk:1};
  one.text_check = {strictly_decoded:totals,nul_free:true,without_old:1};
  const view = q.inspect(one).view;
  assert.deepEqual(view.text_check,one.text_check);
  totals["utf-8"] = 3;
  assert.equal(view.text_check.strictly_decoded["utf-8"],2);
  assert.throws(() => q.inspect(one));

  const {form,doc} = batch();
  const pairs = reviewQuery.pairs(form);
  const check = {strictly_decoded:{"utf-8":2},nul_free:true,without_old:1};
  const inspect = fields => JSON.parse(pairs.inspect({...doc,...fields}).text);
  assert.deepEqual(inspect({text_check:check}).text_check,check);
  const wide = {...check,strictly_decoded:{"utf-8":1,"utf-16be":1}};
  assert.equal(inspect({text_check:wide,auto_utf16_without_hits:1}).auto_utf16_without_hits,1);
  for (const text_check of [
    null, {}, {...check,nul_free:false}, {...check,without_old:0}, {...check,without_old:2},
    {...check,evidence:"other"}, {...check,strictly_decoded:{"utf-8":1}},
    {...check,strictly_decoded:{"utf-8":1,unknown:1}}, {...check,strictly_decoded:{"utf-8":2,gbk:0}},
    {...check,strictly_decoded:{"utf-16be":2}}, {...check,strictly_decoded:{"utf-8":1.5,gbk:0.5}},
  ]) assert.throws(() => inspect({text_check}));
  assert.throws(() => inspect({text_check:check,auto_utf16_without_hits:1}));
  assert.throws(() => inspect({text_check:wide,auto_utf16_without_hits:2}));
  assert.throws(() => inspect({text_check:wide,unrecognized:true}));
});

test("paired host rejects forged source positions and inconsistent totals", () => {
  for (const mutate of [
    d => d.kind = "pair_review", d => d.complete = false, d => d.page = 1,
    d => d.hit_capture_complete = false, d => d.stale_count = 1, d => d.keep_line_count = 1,
    d => d.display_limited = true, d => d.baseline.reason = "unavailable",
    d => d.query.also.reverse(), d => delete d.query.encoding_paths,
    d => d.query.globs = ["*"], d => d.query.keep_lines = ["src/entry.ini:1"],
    d => d.baseline.index_ready = false, d => d.baseline.planned_replacements--,
    d => d.counts[1]++, d => d.source_count++, d => d.review.files[0].file++,
    d => d.review.files[0].path = "src/../other",
    d => d.review.files[0].rows[0][1][0][0] = 2, d => d.review.files[0].rows[0][1][0][1]++,
    d => d.review.files[0].rows[0][2] += " X",
  ]) {
    const {form,doc} = batch();
    mutate(doc);
    assert.throws(() => reviewQuery.pairs(form).inspect(doc));
  }
  for (const mutate of [
    v => v.counts[3] = v.replacement.confirmed_counts[3] = 2,
    v => v.receipt.remaining.reverse(), v => v.receipt.remaining.pop(),
    v => v.receipt.remaining[0].pattern = v.edit_summary.old_locations[0].pattern = 4,
    v => v.receipt.remaining[0].positions[0][1] = v.edit_summary.old_locations[0].column = 1,
    v => v.edit_summary.old_locations.reverse(), v => v.replacement.checked_files--,
    v => Object.assign(v.edit_summary,{old_locations:[],old_locations_truncated:true}),
    v => v.index_entries.verdict = "unknown", v => v.receipt.changed.pop(),
  ]) {
    const {form,doc,report,choice} = batch();
    mutate(report.verification);
    const check = reviewQuery.pairs(form).inspect(doc).proposal({all:true}).confirm(choice);
    assert.throws(() => check(0,report));
    assert.throws(() => check(0,batch().report), /already checked/);
  }
});

test("paired host requires an explicit rule and bounded nonoverlapping ranges", () => {
  const {form,doc,choice} = batch();
  for (const pairs of [[],[["X","Y"]],[["X","X"],["Y","X"]],[["X","Y"],["X","Z"]],
    [["X","Y"],["Z","--scope"]],[["X","Y"],["Z","a\nb"]],Array(9).fill(["X","Y"])]) {
    assert.throws(() => reviewQuery.pairs({...form,pairs}));
  }
  assert.throws(() => reviewQuery(form));
  const query = reviewQuery.pairs(form);
  for (const rule of [undefined,{},true,{all:false},{all:true,keepPrefix:"# "},{keepPrefix:"# "}]) {
    assert.throws(() => query.inspect(doc).proposal(rule));
  }
  const offer = query.inspect(doc).proposal({all:true});
  assert.throws(() => offer.confirm({...choice,expect:2}));
  assert.throws(() => offer.confirm(choice), /already answered/);

  const file = doc.review.files[0];
  file.rows = [[1,[[0,1],[2,3],[4,4]],"X ABC T"]];
  assert.throws(() => query.inspect(doc), /overlapping/);
  file.rows = [[1,[[0,1],[2,3],[4,6]],"X AB BC T"]];
  const repeated = "X".repeat(2049);
  form.pairs[0][1] = doc.query.also[0] = repeated;
  doc.counts[1] = 0;
  assert.throws(() => reviewQuery.pairs(form).inspect(doc).proposal({all:true}), /too many/);
});
