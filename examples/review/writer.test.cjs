"use strict";

// node examples/review/writer.test.cjs target/debug/sash.exe target/debug/examples/sash-edit.exe
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const withCheckout = require("./disposable.cjs");
const prepare = require("./prepare.cjs");
const reviewQuery = require("./review.cjs");
const start = require("./session.cjs");

// The shared fixture uses argv[3] for Python. Here the second tool runs directly.
const writer = fs.realpathSync(process.argv[3]);
function fixture(title, body) {
  test(title, () => withCheckout(host => {
    const file = name => path.join(host.cwd, name);
    const read = name => fs.readFileSync(file(name));
    const write = (name, data) => fs.writeFileSync(file(name), data);
    const stage = () => host.run("git", ["-c", "core.autocrlf=false", "add", "--", "."]);
    const edit = (args, status = 0) => {
      const wire = host.run(writer, args, status);
      assert.doesNotMatch(wire, /[^\x00-\x7f]/);
      return JSON.parse(wire);
    };
    function refuse(args, names, phase, reason) {
      const snapshot = () => [...names, ".git/index"].map(read);
      const before = snapshot();
      const report = edit(args, 1);
      assert.deepEqual(snapshot(), before);
      assert.deepEqual([report.verdict, report.phase, report.reason], ["stopped", phase, reason]);
      assert.deepEqual(report.written, []);
      assert.equal(report.partial_path, null);
      assert.equal(report.verification, undefined);
      return report;
    }
    return body({host, file, read, write, stage, edit, refuse});
  }));
}

for (const mode of ["rows", "context", "drift"]) {
  fixture("verify a file and a directory with optional text / " + mode, ctx => {
    const {host, file, read, write, stage, edit, refuse} = ctx;
    const a = "config/a.cfg", b = "local copy.cfg", other = "config/other.cfg";
    fs.mkdirSync(file("config"));
    write(a, "staged only");
    write(other, "unchanged");
    write("outside.cfg", "OLD");
    stage();
    const index = read(".git/index");
    const lines = word => [word + "\r\n# private note\r\n", word + "\n"];
    const [first, second] = lines("OLD");
    write(a, first);
    write(b, second);
    const context = mode === "context";
    const raw = host.run(host.sash, ["find", "OLD", "--also", "NEW", "--scope", "working",
      "--path", "config", "--path", b, "--review", "--brief",
      ...(context ? ["--read-matches"] : []), "--ascii-json"]);
    const result = JSON.parse(raw);
    assert.equal(result.complete, true);
    const review = context ? result.proposal : result;
    assert.equal(review.kind, "brief_review");
    assert.ok(review.complete && review.baseline.exact_ready && review.baseline.index_ready);
    assert.deepEqual(review.issues, []);
    assert.deepEqual(review.review.files.map(f => [f.path, f.rows]),
      [a, b].map(name => [name, [[1, [1], "OLD"]]]));
    if (context) {
      assert.equal(result.read.baseline_id, review.id);
      assert.equal(result.read.complete, true);
      assert.deepEqual(result.read.items.map(i => [i.path, i.text, i.next_line, i.issue]),
        [[a, first, null, null], [b, second, null, null]]);
    } else {
      assert.equal(result.read, undefined);
      assert.doesNotMatch(raw, /private note/);
    }
    const args = [review.id, "--replace", "OLD", "NEW", "working", "2",
      ...(context ? ["--read-written"] : []), "--write", a, b];
    if (mode === "drift") {
      write(other, "concurrent edit");
      refuse(args, [a, b, other, "outside.cfg"], "plan", "plan_refused");
      return;
    }
    const receipt = edit(args);
    assert.equal(receipt.baseline_id, review.id);
    assert.equal(receipt.checked_files, 3);
    assert.equal(receipt.verdict, "passed");
    assert.equal(receipt.index_entries, "passed");
    assert.deepEqual(receipt.changed, [a, b]);
    assert.deepEqual(receipt.remaining, []);
    assert.deepEqual([a, b].map(name => read(name).toString()), lines("NEW"));
    assert.deepEqual(read(".git/index"), index);
    assert.equal(read(other).toString(), "unchanged");
    assert.equal(read("outside.cfg").toString(), "OLD");
    if (context) {
      assert.equal(receipt.readback.id, receipt.id);
      assert.equal(receipt.readback.complete, true);
      assert.deepEqual(receipt.readback.items.map(i => [i.path, i.text]),
        [a, b].map(name => [name, read(name).toString()]));
    } else {
      assert.equal(receipt.readback, undefined);
      assert.doesNotMatch(JSON.stringify(receipt), /private note/);
    }
  });
}

fixture("keep exact files and individual lines without shrinking verification", ctx => {
  const {host, write, stage, read, edit, refuse} = ctx;
  const a = "app.ini", b = "compat [旧].ini", c = "example.ini", d = "empty.ini";
  const names = [a, b, c, d];
  const old = "id=OLD OLD\r\n# OLD\n";
  const wide = Buffer.from("\ufeff" + old, "utf16le");
  write(a, "staged");
  write(b, wide);
  write(d, "unchanged");
  stage();
  write(a, old);
  write(c, "OLD");
  const index = read(".git/index");
  const review = JSON.parse(host.run(host.sash, ["find","OLD","--also","NEW","--scope","working",
    "--review","--brief","--preview-keep-file",b,"--preview-keep-file",c,
    "--preview-keep-prefix","# ","--ascii-json"]));
  assert.ok(review.complete && review.baseline.keep_on_verify);
  assert.deepEqual(review.preview, {
    rule:{keep_files:[b,c],keep_prefix:"# "}, expect:2, write:[a],
    keep_lines:[a+":2",b+":1",b+":2",c+":1"],
  });
  const base = [review.id,"--replace","OLD","NEW","working","2"];
  const files = ["--keep-file",c,"--keep-file",b];
  const exceptions = [...files,"--keep-line",a+":2"];
  const args = [...base,...exceptions,"--read-written","--write",a];
  for (const extra of [d, "Compat [旧].ini", "absent.ini"]) {
    refuse([...base,...exceptions,"--keep-file",extra,"--write",a], names,"plan","plan_refused");
  }
  refuse([...base,...exceptions,"--keep-line",b+":1","--write",a], names,"plan","plan_refused");
  // Dropping one file from the explicit approval must never inherit it from the preview.
  refuse([...base,"--keep-file",b,"--keep-line",a+":2","--write",a], names,"plan","targets_mismatch");
  write(b, Buffer.from("\ufeff" + old + "# later", "utf16le"));
  refuse(args, names, "plan", "plan_refused");
  write(b, wide);
  const receipt = edit(args);
  assert.equal(receipt.verdict, "passed");
  assert.equal(receipt.index_entries, "passed");
  assert.equal(receipt.checked_files, 4);
  assert.equal(receipt.edits, 2);
  assert.deepEqual(receipt.changed, [a]);
  assert.deepEqual(receipt.remaining, [
    {path:a,positions:[[2,3]]}, {path:b,positions:[[1,4],[1,8],[2,3]]}, {path:c,positions:[[1,1]]},
  ]);
  assert.deepEqual(receipt.readback.items.map(i => i.path), [a]);
  assert.deepEqual(names.map(read), [Buffer.from("id=NEW NEW\r\n# OLD\n"), wide,
    Buffer.from("OLD"), Buffer.from("unchanged")]);
  assert.deepEqual(read(".git/index"), index);
});

fixture("approve one match without double-upgrading its neighbor", ctx => {
  const {host, write, stage, read, edit, refuse} = ctx;
  const names = ["active.ini","compat.ini","legacy.ini","other.ini"];
  const [a,b,c,d] = names;
  const active = text => Buffer.from("\ufefflive=" + text + " topic.v2\r\n# topic\n","utf16le");
  write(a,"staged only");
  write(b,"topic");
  write(c,"old=topic");
  write(d,"unchanged");
  stage();
  write(a,active("topic"));
  const index = read(".git/index");
  const review = JSON.parse(host.run(host.sash,["find","topic","--also","topic.v2",
    "--scope","tracked","--review","--brief","--ascii-json"]));
  assert.ok(review.complete && review.baseline.keep_hit_on_verify && review.baseline.keep_on_verify);
  assert.deepEqual(review.review.files[0].rows,[[1,[6,12],"live=topic topic.v2"],[2,[3],"# topic"]]);
  const rule = [review.id,"--replace","topic","topic.v2","tracked","1"];
  const keep = ["--keep-line",a+":2","--keep-hit",b+":1:1","--keep-file",c];
  const target = ["--write",a];
  const approved = [...rule,...keep,"--keep-hit",a+":1:12",...target];
  for (const spec of [a+":1:15",a+":2:3",b+":1:1",c+":1:5"]) {
    refuse([...rule,...keep,"--keep-hit",spec,...target],names,"plan","plan_refused");
  }
  refuse([...rule,...keep,...target],names,"plan","count_mismatch");
  write(d,"unrelated change");
  refuse(approved,names,"plan","plan_refused");
  write(d,"unchanged");
  const receipt = edit(approved);
  assert.equal(receipt.index_entries,"passed");
  assert.equal(receipt.checked_files,4);
  assert.equal(receipt.edits,1);
  assert.deepEqual(receipt.changed,[a]);
  assert.deepEqual(receipt.remaining,[
    {path:a,positions:[[1,6],[1,15],[2,3]]},
    {path:b,positions:[[1,1]]},
    {path:c,positions:[[1,5]]},
  ]);
  assert.deepEqual(names.map(read),[active("topic.v2"),Buffer.from("topic"),Buffer.from("old=topic"),Buffer.from("unchanged")]);
  assert.deepEqual(read(".git/index"),index);
});

fixture("count each hit against the shared budget after expanding a file", ctx => {
  const {host, write, stage, edit, refuse} = ctx;
  write("live","OLD OLD");
  write("legacy","OLD\n".repeat(128));
  stage();
  const approve = () => {
    const doc = JSON.parse(host.run(host.sash,["find","OLD","--also","NEW","--review","--brief","--ascii-json"]));
    return [doc.id,"--replace","OLD","NEW","tracked","1","--keep-file","legacy","--keep-hit","live:1:5","--write","live"];
  };
  refuse(approve(),["live","legacy"],"plan","plan_refused");
  write("legacy","OLD\n".repeat(127));
  const receipt = edit(approve());
  assert.equal(receipt.remaining[0].positions.length,127);
  assert.deepEqual(receipt.remaining[1],{path:"live",positions:[[1,5]]});
});

fixture("protect both original rules on one line during a simultaneous edit", ctx => {
  const {host, write, stage, read, edit} = ctx;
  const pairs = ["--pair","A","B","--pair","B","C"];
  write("live","A B\n");
  write("old","B A A\n");
  stage();
  const index = read(".git/index");
  const review = JSON.parse(host.run(host.sash, ["find",...pairs,"--review","--brief","--ascii-json"]));
  const doc = edit([review.id,...pairs,"--scope","tracked","--expect","2",
    "--keep-file","old","--receipt","--write","live"]);
  assert.equal(doc.verdict, "passed");
  assert.deepEqual(doc.verification.receipt, {changed:["live"],remaining:[
    {path:"live",pattern:2,positions:[[1,1]]},
    {path:"old",pattern:0,positions:[[1,3],[1,5]]},
    {path:"old",pattern:2,positions:[[1,1]]},
  ]});
  assert.equal(read("live").toString(),"B C\n");
  assert.equal(read("old").toString(),"B A A\n");
  assert.deepEqual(read(".git/index"), index);
});

fixture("apply the same 128-line limit after file expansion", ctx => {
  const {host, write, stage, read, edit, refuse} = ctx;
  write("live","OLD");
  write("legacy","OLD OLD\n".repeat(129));
  stage();
  const index = read(".git/index");
  const approve = () => {
    const review = JSON.parse(host.run(host.sash, ["find","OLD","--also","NEW","--review","--brief","--ascii-json"]));
    assert.ok(review.complete && review.baseline.keep_on_verify);
    return [review.id,"--replace","OLD","NEW","tracked","1","--keep-file","legacy","--write","live"];
  };
  refuse(approve(), ["live","legacy"], "plan","plan_refused");
  write("legacy","OLD OLD\n".repeat(128));
  const result = edit(approve());
  assert.deepEqual(result.changed, ["live"]);
  assert.equal(result.remaining[0].positions.length, 256);
  assert.equal(read("legacy").toString(),"OLD OLD\n".repeat(128));
  assert.deepEqual(read(".git/index"),index);
});

fixture("stop before writing if the host switches to an alternate Git index", ctx => {
  const {host, file, write, stage, refuse, read} = ctx;
  write("config.ini", "OLD");
  stage();
  const {id} = JSON.parse(host.run(host.sash, ["find", "OLD", "--also", "NEW", "--review"]));
  host.env.GIT_INDEX_FILE = file(".git/other-index");
  host.run("git", ["read-tree", "--empty"]);
  assert.equal(host.run("git", ["ls-files", "--stage"]), "");
  const before = read(".git/other-index");
  refuse([id, "--replace", "OLD", "NEW", "tracked", "1", "--write", "config.ini"],
    ["config.ini"], "plan", "plan_refused");
  assert.deepEqual(read(".git/other-index"), before);
});

fixture("bind file numbers to the original OLD rows across pages and fully kept files", ctx => {
  const {host, read, write, stage, edit, refuse} = ctx;
  const names = ["0", "1", "a [费用] & 配送.ini", "b + legacy.ini"];
  const [other, kept, wide, legacy] = names;
  const utf16 = word => Buffer.from("\ufeff" + word + " " + word + "\r\n# OLD", "utf16le");
  const gbk = word => Buffer.concat([Buffer.from([0xc2,0xa9]), Buffer.from("=" + word)]);
  write(other, "NEW");
  write(kept, "# OLD OLD");
  write(wide, "staged");
  stage();
  const index = read(".git/index");
  write(wide, utf16("OLD"));
  write(legacy, gbk("OLD"));
  const query = ["find","OLD","--also","NEW","--scope","working","--limit","1",
    "--encoding-path",legacy+"=gbk","--review","--ascii-json"];
  const find = (...flags) => JSON.parse(host.run(host.sash,[...query,...flags]));
  const d = find("--numbered");
  assert.equal(d.kind,"numbered_review");
  assert.deepEqual(d.review.files.map(f => [f.file,f.path,f.encoding]),
    [[1,kept,"utf-8"],[2,wide,"utf-16le"],[3,legacy,"gbk"]]);
  const replace = [d.id,"--replace","OLD","NEW","working","3"];
  const keep = ["--keep-row","1:1","--keep-row","2:2"];
  const args = [...replace,...keep,"--write-files","3","2"];
  for (const old of [find(),find("--brief")]) {
    refuse([old.id,...args.slice(1)],names,"plan","numbered_selection_refused");
  }
  for (const ids of [["1","2"],["2"],["1","2","3"]]) {
    refuse([...replace,...keep,"--write-files",...ids],names,"plan","targets_mismatch");
  }
  for (const ids of [["2","3","2"],["2","4"]]) {
    refuse([...replace,...keep,"--write-files",...ids], names,"plan","numbered_selection_refused");
  }
  for (const spec of ["2:2","4:1","2:3"]) {
    refuse([...args,"--keep-row",spec],names,"plan","numbered_selection_refused");
  }
  refuse([...args.slice(0,5),"4",...args.slice(6)],names,"plan","count_mismatch");
  const receipt = edit(args);
  assert.equal(receipt.baseline_id,d.id);
  assert.equal(receipt.index_entries,"passed");
  assert.equal(receipt.edits,3);
  assert.deepEqual(receipt.changed,[wide,legacy]);
  assert.deepEqual(receipt.remaining,[
    {path:kept,positions:[[1,3],[1,7]]},{path:wide,positions:[[2,3]]},
  ]);
  assert.deepEqual(read(wide),utf16("NEW"));
  assert.deepEqual(read(legacy),gbk("NEW"));
  assert.equal(read(kept).toString(),"# OLD OLD");
  assert.deepEqual(read(".git/index"),index);
});

fixture("numbered approval refuses drift without reassigning any file number", ctx => {
  const {host, write, stage, refuse, file} = ctx;
  write("z","OLD");
  write("neighbor","no hit");
  stage();
  const find = () => JSON.parse(host.run(host.sash,["find","OLD","--also","NEW",
    "--scope","working","--review","--numbered"]));
  const {id} = find();
  const args = [id,"--replace","OLD","NEW","working","1","--write-files","1"];
  write("1","OLD");
  refuse(args,["1","z","neighbor"],"plan","plan_refused");
  fs.unlinkSync(file("1"));
  write("neighbor","changed");
  refuse(args,["z","neighbor"],"plan","plan_refused");
  stage();
  write("neighbor","no hit");
  const report=refuse(args,["z","neighbor"],"plan","plan_refused");
  assert.equal(report.sash.reason,"staged_entries_changed");
});

fixture("recheck numbered rows even without exceptions and keep numeric paths literal", ctx => {
  const {host, write, read, stage, refuse, edit} = ctx;
  write("1","no hit");
  write("x","OLD");
  stage();
  const find = () => JSON.parse(host.run(host.sash,["find","OLD","--also","NEW",
    "--scope","tracked","--review","--numbered"]));
  const {id} = find();
  const args = [id,"--replace","OLD","NEW","tracked","1"];
  refuse([...args,"--write","1"],["1","x"],"plan","targets_mismatch");
  // A damaged excerpt must be detected even though the target hash is intact.
  const saved = path.join(host.env.SASH_STATE_DIR,"results-v1",id+".json");
  const doc = JSON.parse(fs.readFileSync(saved,"utf8"));
  const entry = doc.value.numbered_v1.hits[0];
  assert.equal(entry.text,"OLD");
  entry.text = "different";
  fs.writeFileSync(saved,JSON.stringify(doc));
  const stale = refuse([...args,"--write-files","1"],["1","x"],"plan","plan_refused");
  assert.equal(stale.sash.reason,"incompatible_result");
  const fresh = find();
  const receipt = edit([fresh.id,...args.slice(1),"--write-files","1"]);
  assert.deepEqual(receipt.changed,["x"]);
  assert.deepEqual(receipt.remaining,[]);
  assert.equal(read("1").toString(),"no hit");
  assert.equal(read("x").toString(),"NEW");
});

fixture("approve mixed encodings and verify OLD inside NEW beyond the preview", async ctx => {
  const {host, file, read, write, stage, edit} = ctx;
  const a = "src/a [票] & fare.ini", b = "src/b 保留.ini", c = "src/c.ini";
  const wide = word => Buffer.from("\ufeff# 漏\r\n" + ("🚢=" + word + "\r\n").repeat(21), "utf16le");
  const legacy = suffix => {
    const word = Buffer.from([0xc2, 0xa9, ...Buffer.from(suffix)]); // GBK 漏 plus ASCII suffix
    return Buffer.concat([word, Buffer.from("/"), word]);
  };
  const kept = Buffer.from("# 漏 漏\n");
  fs.mkdirSync(file("src"));
  write(a, "staged version");
  write(b, kept);
  stage();
  const index = read(".git/index");
  write(a, wide("漏"));
  write(c, legacy("")); // untracked
  const review = await prepare(host, {old:"漏", new:"漏2", scope:"working", paths:["src"],
    encoding_paths:[c + "=gbk"]});
  const {id, files} = JSON.parse(review.text);
  assert.deepEqual(files.map(f => f.encoding), ["utf-16le", "utf-8", "gbk"]);
  const rule = {keepPrefix:"# "};
  assert.deepEqual(review.preview(rule), {rule, expect:23, write:[1,3], keep:[[1,1],[2,1]]});
  const args = review.select({id, expect:23, write:[3,1], keep:[[1,1],[2,1]]});
  assert.deepEqual([a,b,c].map(read), [wide("漏"), kept, legacy("")]);
  const report = edit(args);
  const receipt = review.receipt(report);
  assert.equal(report.verification.edit_summary.old_locations_truncated, true);
  assert.equal(report.verification.query, undefined);
  assert.equal(report.verification.hits, undefined);
  assert.deepEqual(receipt.changed, [a,c]);
  assert.deepEqual(receipt.remaining, [
    {path:a,line:1,column:3},
    ...Array.from({length:21}, (_, i) => ({path:a,line:i+2,column:3})),
    {path:b,line:1,column:3}, {path:b,line:1,column:5},
    {path:c,line:1,column:1}, {path:c,line:1,column:4},
  ]);
  assert.deepEqual([a,b,c].map(read), [wide("漏2"), kept, legacy("2")]);
  assert.deepEqual(read(".git/index"), index);
});

const form = {old:"OLD", new:"NEW", scope:"tracked", paths:[]};

fixture("short receipt uses the original decoder for identical bytes in two paths", async ctx => {
  const {host, file, read, write, stage, edit} = ctx;
  const a = "legacy/票.ini", b = "modern/票.ini";
  // C2 A9 means 漏 in GBK and © in UTF-8. Both files are valid UTF-8.
  const raw = Buffer.from("title=©\r\n# © ©\r\n");
  fs.mkdirSync(file("legacy"));
  fs.mkdirSync(file("modern"));
  write(a, "staged bytes");
  write(b, raw);
  stage();
  const index = read(".git/index");
  write(a, raw);
  const review = await prepare(host, {...form, old:"漏", new:"新", encoding_paths:["legacy=gbk"]});
  const {id, files} = JSON.parse(review.text);
  assert.deepEqual(files, [{file:1,path:a,encoding:"gbk",
    hits:[[1,7,"title=漏"],[2,3,"# 漏 漏"],[2,5,"# 漏 漏"]]}]);
  const result = edit([id,"--replace","漏","新","tracked","1","--keep-line",a+":2","--write",a]);
  assert.match(result.id, /^R[A-Za-z0-9]{24}$/);
  assert.notEqual(result.id, id);
  assert.deepEqual(result, {
    schema_version:1,kind:"edit_receipt",verdict:"passed",baseline_id:id,id:result.id,
    scope:"tracked",checked_files:2,edits:1,counts:[2,1],index_entries:"passed",
    changed:[a],remaining:[{path:a,positions:[[2,3],[2,5]]}],
  });
  const expected = Buffer.from(raw);
  expected.set([0xd0,0xc2], 6); // GBK 新
  assert.deepEqual([a,b].map(read), [expected,raw]);
  assert.deepEqual(read(".git/index"), index);
  console.log("PASS native short receipt and literal GBK scope preserve UTF-8 sibling");
});

fixture("verified text uses the selected decoder and rejects reserved read paths before planning", async ctx => {
  const {host, read, write, stage, edit, refuse} = ctx;
  write("legacy.ini", Buffer.from([0xc2,0xa9,0x0a,0x41,0x0a]));
  stage();
  const review = await prepare(host, {...form, old:"A", new:"B", encoding_paths:["legacy.ini=gbk"]});
  const {id} = JSON.parse(review.text);
  const request = [id,"--replace","A","B","tracked","1","--read-written","--write"];
  refuse([...request,".local/other"],["legacy.ini"],"arguments","invalid_read_written_path");
  refuse([...request,...Array.from({length:17},(_,i) => String(i))],
    ["legacy.ini"],"arguments","read_written_file_limit");
  const report = edit([...request,"legacy.ini"]);
  const [item] = report.readback.items;
  assert.equal(item.encoding,"gbk");
  assert.equal(item.text,"漏\nB\n");
  assert.deepEqual(read("legacy.ini"),Buffer.from([0xc2,0xa9,0x0a,0x42,0x0a]));
});

fixture("short approval rejects missing or duplicate fields and retains drift evidence", async ctx => {
  const {host, read, write, stage, refuse} = ctx;
  const names = ["one", "other"];
  write("one", "OLD");
  write("other", "unrelated");
  stage();
  const {id} = JSON.parse((await prepare(host, form)).text);
  const rule = ["--replace","OLD","NEW","tracked","1"], targets = ["--write","one"];
  const snapshot = () => [...names, ".git/index"].map(read);
  const before = snapshot();
  const conflicts = [rule,targets,["--old","OLD"],["--new","NEW"],["--scope","tracked"],
    ["--expect","1"],["--receipt"]];
  for (const args of [
    [...rule,...targets], [id,...rule], [id,...rule.slice(0,-1),...targets],
    ...conflicts.map(extra => [id,...rule,...extra,...targets]),
  ]) {
    host.run(writer, args, 2);
    assert.deepEqual(snapshot(), before);
  }
  refuse([id,...rule,"--write","other"], names, "plan", "targets_mismatch");
  refuse([id,...rule.slice(0,-1),"2",...targets], names, "plan", "count_mismatch");
  write("other", "changed after review");
  const report = refuse([id,...rule,...targets], names, "plan", "plan_refused");
  assert.equal(report.baseline_id, id);
  assert.equal(report.sash.reason, "changed_since_search");
});

fixture("truncate shorter replacements and refuse a replay", async ({host, read, write, stage, edit, refuse}) => {
  const names = ["a.txt", "b.txt"];
  const images = word => [Buffer.from("🚢=" + word), Buffer.from("\ufeff" + word + "\r\n", "utf16le").swap16()];
  images("OLD").forEach((data, i) => write(names[i], data));
  stage();
  const index = read(".git/index");
  const review = await prepare(host, {...form, new:"X"});
  const {id} = JSON.parse(review.text);
  const {args, check} = review.selectKept({id, expect:2, write:[1,2]});
  assert.deepEqual(check(0, edit(args)).remaining, []);
  assert.deepEqual(names.map(read), images("X"));
  assert.deepEqual(read(".git/index"), index);
  assert.equal(refuse(args, names, "plan", "plan_refused").sash.reason, "changed_since_search");
});

for (const failure of ["wrong target", "wrong count", "worktree drift", "index drift", "hard link"]) {
  fixture("stop before the first write on " + failure, async ({host, file, write, stage, refuse}) => {
    const names = ["a.txt", "b.txt", "other.txt"];
    write("a.txt", "OLD");
    write("b.txt", "OLD\n");
    write("other.txt", "no hits");
    stage();
    const review = await prepare(host, form);
    const {id} = JSON.parse(review.text);
    const args = [...review.select({id, expect:2, write:[1,2]})];
    if (failure === "wrong target") {
      args[args.length - 1] = "other.txt";
      refuse(args, names, "plan", "targets_mismatch");
    } else if (failure === "wrong count") {
      args[args.indexOf("--expect") + 1] = "1";
      refuse(args, names, "plan", "count_mismatch");
    } else if (failure === "hard link") {
      fs.linkSync(file("b.txt"), file("alias.txt"));
      refuse(args, [...names, "alias.txt"], "preflight", "unsafe_file");
    } else {
      write("other.txt", "changed elsewhere");
      if (failure === "index drift") {
        stage();
        write("other.txt", "no hits");
      }
      const report = refuse(args, names, "plan", "plan_refused");
      assert.equal(report.sash.reason, failure === "index drift" ? "staged_entries_changed" : "changed_since_search");
    }
  });
}

fixture("both review and writer reject working ignore rules", ({host, write, stage, refuse}) => {
  write(".gitignore", "# OLD\n");
  stage();
  const query = reviewQuery({...form, scope:"working"}).native;
  const doc = JSON.parse(host.run(host.sash, query.find));
  assert.throws(() => query.inspect(doc), /invalid path/);
  refuse([doc.id, "--old", "OLD", "--new", "NEW", "--scope", "working",
    "--expect", "1", "--receipt", "--write", ".gitignore"], [".gitignore"], "arguments", "invalid_path");
});

for (const includeText of [false,true]) {
  fixture("incomplete receipt after a write, readback=" + includeText, async ctx => {
    const {host, read, write, stage, edit} = ctx;
    write("one", "OLD\n".repeat(700));
    stage();
    const index = read(".git/index");
    const review = await prepare(host, {...form, new:"OLDOLDOLD"});
    const {id} = JSON.parse(review.text);
    const args = review.select({id, expect:700, write:[1]});
    const report = edit(includeText
      ? [id,"--replace","OLD","OLDOLDOLD","tracked","700","--read-written","--write","one"]
      : args, 1);
    assert.equal(report.verdict, "stopped");
    assert.equal(report.phase, "verify");
    assert.deepEqual(report.written, ["one"]);
    assert.equal(report.sash.reason, "receipt_incomplete_locations");
    assert.equal(report.verification.receipt, undefined);
    assert.equal(report.readback, undefined);
    assert.equal(report.verification.readback, undefined);
    assert.doesNotMatch(JSON.stringify(report), /OLDOLDOLD/);
    assert.equal(report.verification.replacement.verdict, "passed");
    assert.throws(() => review.receipt(report));
    assert.equal(read("one").toString(), "OLDOLDOLD\n".repeat(700));
    assert.deepEqual(read(".git/index"), index);
  });
}

function nativeHost({cwd, env, sash}) {
  return {cwd:fs.realpathSync.native(cwd), env:{...env}, sash, nativeEditor:fs.realpathSync.native(writer)};
}

fixture("native paired proposal checks original rows and remaining coordinates", async ({host, read, write, stage}) => {
  const a = "a.ini", b = "b 货.ini", c = "c.ini", d = "d.ini";
  const wide = text => Buffer.from("\ufeff🚢 " + text + "\r\n# NEXT 漏\r\n", "utf16le");
  const raw = Buffer.from("©"); // C2 A9 means 漏 only in the explicitly selected GBK file.
  write(a, "# NEXT 漏\r\n");
  write(b, "staged");
  write(d, raw);
  stage();
  write(b, wide("漏 NEXT 漏"));
  write(c, raw);
  const snapshot = () => [a,b,c,d,".git/index"].map(read);
  const before = snapshot();
  const search = {pairs:[["漏","NEXT"],["NEXT","END"]],scope:"working",paths:[],encoding_paths:[c+"=gbk"]};
  const expectedRemaining = [
    {path:a,pattern:2,line:1,column:3}, {path:a,pattern:0,line:1,column:8},
    {path:b,pattern:2,line:1,column:3}, {path:b,pattern:2,line:1,column:12},
    {path:b,pattern:2,line:2,column:3}, {path:b,pattern:0,line:2,column:8},
    {path:c,pattern:2,line:1,column:1},
  ];
  const config = nativeHost(host);
  let id, calls = 0;
  config.chooseAndApprove = text => {
    calls++;
    const {review,rule,invocation} = JSON.parse(text);
    id = review.id;
    assert.match(id, /^R[A-Za-z0-9]{24}$/);
    assert.deepEqual(rule, {keepPrefix:"# "});
    assert.deepEqual(review.text_check, {
      strictly_decoded:{"utf-8":2,"utf-16le":1,gbk:1},nul_free:true,without_old:1,
    });
    assert.deepEqual(review.files, [
      {file:1,path:a,encoding:"utf-8",count:2,rows:[[1,[[2,3],[0,8]],"# NEXT 漏"]]},
      {file:2,path:b,encoding:"utf-16le",count:5,rows:[
        [1,[[0,3],[2,5],[0,10]],"🚢 漏 NEXT 漏"], [2,[[2,3],[0,8]],"# NEXT 漏"],
      ]},
      {file:3,path:c,encoding:"gbk",count:1,rows:[[1,[[0,1]],"漏"]]},
    ]);
    assert.deepEqual(invocation, {cwd:config.cwd,program:config.nativeEditor,search,
      requireOnlyKept:false,matchPolicy:"simultaneous",expectedRemaining,
      argv:[id,"--pair","漏","NEXT","--pair","NEXT","END","--scope","working","--expect","4",
        "--receipt","--keep-row","1:1","--keep-row","2:2","--write-files","2","3"]});
    assert.deepEqual(snapshot(), before);
    return {id,expect:4,write:[2,3],keep:[[1,1],[2,2]]};
  };
  const input = structuredClone(search);
  const pending = start.proposePairs(config, input, {keepPrefix:"# "});
  input.pairs[0][1] = "changed";
  input.encoding_paths.length = 0;
  const result = await pending;
  assert.equal(calls, 1);
  assert.match(result.verificationId, /^R[A-Za-z0-9]{24}$/);
  assert.notEqual(result.verificationId, id);
  assert.deepEqual(result, {id,verificationId:result.verificationId,changed:[b,c],
    edits:4,indexSame:true,checkedFiles:4,remaining:expectedRemaining});
  assert.deepEqual(snapshot(), [before[0],wide("NEXT END NEXT"),Buffer.from("NEXT"),raw,before[4]]);
});

fixture("native paired proposal swaps a single line with an explicit empty keep list", async ({host, read, write, stage}) => {
  write("one", "A B A");
  stage();
  const index = read(".git/index");
  const search = {pairs:[["A","B"],["B","A"]],scope:"tracked",paths:[]};
  const result = await start.proposePairs({...nativeHost(host),chooseAndApprove:text => {
    const {review,rule} = JSON.parse(text);
    assert.deepEqual(rule, {all:true});
    assert.deepEqual(review.files, [{file:1,path:"one",encoding:"utf-8",count:3,
      rows:[[1,[[0,1],[2,3],[0,5]],"A B A"]]}]);
    return {id:review.id,expect:3,write:[1],keep:[]};
  }}, search, {all:true});
  assert.equal(read("one").toString(), "B A B");
  assert.deepEqual(read(".git/index"), index);
  assert.deepEqual(result.remaining.map(h => [h.pattern,h.column]), [[2,1],[0,3],[2,5]]);
});

fixture("paired proposal refuses changed approvals and drift without retry", async ({host, read, write, stage}) => {
  write("one", "# A B\nA B\n");
  write("other", "no hits");
  stage();
  const search = {pairs:[["A","B"],["B","A"]],scope:"tracked",paths:[]};
  const snapshot = () => ["one","other",".git/index"].map(read);
  const before = snapshot();
  async function refuse(decide, drift = false) {
    let calls = 0, expected, id;
    const controller = new AbortController();
    const config = {...nativeHost(host),signal:controller.signal,chooseAndApprove:text => {
      calls++;
      id = JSON.parse(text).review.id;
      const answer = decide({id,expect:2,write:[1],keep:[[1,1]]}, controller);
      expected = snapshot();
      return answer;
    }};
    await assert.rejects(start.proposePairs(config, search, {keepPrefix:"# "}), error => {
      if (drift) {
        assert.equal(error.report.baseline_id, id);
        assert.equal(error.report.phase, "plan");
        assert.equal(error.report.reason, "numbered_selection_refused");
        assert.deepEqual(error.report.written, []);
      } else assert.equal(error.report, undefined);
      return true;
    });
    assert.equal(calls, 1);
    assert.deepEqual(snapshot(), expected);
    if (!drift) assert.deepEqual(expected, before);
  }
  await refuse(() => false);
  await refuse(() => true);
  await refuse(({id,expect,write}) => ({id,expect,write}));
  await refuse(choice => ({...choice,id:choice.id.slice(0,-1) + (choice.id.endsWith("a") ? "b" : "a")}));
  await refuse(choice => ({...choice,expect:1}));
  await refuse(choice => ({...choice,write:[2]}));
  // An equally sized edit of a different row is a different invocation.
  await refuse(choice => ({...choice,keep:[[1,2]]}));
  await refuse((choice,controller) => { controller.abort(); return choice; });
  for (const indexOnly of [false,true]) {
    write("other", "no hits");
    await refuse(choice => {
      write("other", "NO HITS");
      if (indexOnly) {
        stage();
        write("other", "no hits");
      }
      return choice;
    }, true);
  }
});

fixture("approve the native invocation in either session API", async ({host, read, write, stage}) => {
  const a = "a [票] & fare.ini", b = "b.ini";
  const wide = word => Buffer.from("\ufeff# 🚢漏漏\r\n" + word + "\r\n", "utf16le");
  const gbk = Buffer.from([0xc2, 0xa9]); // 漏
  const search = {old:"漏", new:"saved", scope:"working", paths:[a,b], encoding_paths:[b+"=gbk"]};
  write(a, "staged");
  stage();
  const index = read(".git/index");
  for (const oneCall of [false, true]) {
    write(a, wide("漏"));
    write(b, gbk);
    const config = nativeHost(host), input = structuredClone(search);
    const {cwd, nativeEditor:program} = config;
    let id, calls = 0;
    function choose(review) {
      id = review.id;
      assert.deepEqual(review.files, [
        {file:1,path:a,encoding:"utf-16le",hits:[[1,4,"# 🚢漏漏"],[1,5,"# 🚢漏漏"],[2,1,"漏"]]},
        {file:2,path:b,encoding:"gbk",hits:[[1,1,"漏"]]},
      ]);
      return {id,expect:2,write:[1,2],keep:[[1,1]]};
    }
    async function approve(command) {
      calls++;
      assert.deepEqual(command, {cwd,program,search,requireOnlyKept:true,
        argv:[id,"--old","漏","--new","saved","--scope","working","--expect","2",
          "--keep-line",a+":1","--receipt","--write",a,b]});
      await Promise.resolve();
      assert.deepEqual([a,b].map(read), [wide("漏"),gbk]);
      config.cwd = config.nativeEditor = config.sash = "changed";
      config.env.SASH_STATE_DIR = path.join(cwd,"changed");
      return true;
    }
    let pending;
    if (oneCall) {
      config.chooseAndApprove = async text => {
        const {review, rule, invocation} = JSON.parse(text);
        assert.deepEqual(rule, {keepPrefix:"# "});
        const choice = choose(review);
        await approve(invocation);
        return choice;
      };
      pending = start.propose(config, input, {keepPrefix:"# "});
    } else {
      config.approve = text => approve(JSON.parse(text));
      const session = await start(config, input);
      pending = session.request(choose(JSON.parse(session.text)));
    }
    input.paths.length = 0;
    const receipt = await pending;
    assert.equal(calls, 1);
    assert.equal(receipt.id, id);
    assert.deepEqual(receipt.changed, [a,b]);
    assert.deepEqual(receipt.remaining, [{path:a,line:1,column:4},{path:a,line:1,column:5}]);
    assert.deepEqual([a,b].map(read), [wide("saved"),Buffer.from("saved")]);
    assert.deepEqual(read(".git/index"), index);
    assert.equal(fs.existsSync(config.env.SASH_STATE_DIR), false);
  }
  console.log("PASS native Windows request and proposal preserve protected positions and staged bytes");
});

fixture("native single pass previews and verifies OLD inside NEW", async ({host, read, write, stage}) => {
  const config = {...nativeHost(host), matchPolicy:"replaceOnce"};
  const a = "a.ini", b = "b.ini";
  const wide = word => Buffer.from("\ufeff# 🚢漏漏\r\n🚢" + word + "/" + word + "\r\n", "utf16le");
  const gbk = Buffer.from([0xc2, 0xa9]); // 漏
  write(a, wide("漏"));
  write(b, gbk);
  stage();
  const index = read(".git/index");
  const search = {old:"漏", new:"漏2", scope:"tracked", paths:[], encoding_paths:[b+"=gbk"]};
  const expectedRemaining = [
    {path:a,line:1,column:4}, {path:a,line:1,column:5},
    {path:a,line:2,column:2}, {path:a,line:2,column:5},
    {path:b,line:1,column:1},
  ];
  let calls = 0;
  config.chooseAndApprove = text => {
    calls++;
    const {review:{id}, invocation} = JSON.parse(text);
    assert.deepEqual(invocation, {cwd:config.cwd,program:config.nativeEditor,search,
      requireOnlyKept:false,matchPolicy:"replaceOnce",expectedRemaining,
      argv:[id,"--old","漏","--new","漏2","--scope","tracked","--expect","3",
        "--keep-line",a+":1","--receipt","--write",a,b]});
    assert.deepEqual([a,b].map(read), [wide("漏"),gbk]);
    return {id,expect:3,write:[1,2],keep:[[1,1]]};
  };
  const receipt = await start.propose(config, search, {keepPrefix:"# "});
  assert.equal(calls, 1);
  assert.equal(receipt.edits, 3);
  assert.deepEqual(receipt.changed, [a,b]);
  assert.deepEqual(receipt.remaining, expectedRemaining);
  assert.deepEqual([a,b].map(read), [wide("漏2"),Buffer.concat([gbk,Buffer.from("2")])]);
  assert.deepEqual(read(".git/index"), index);
  console.log("PASS native single pass checks predicted remaining positions");
});

fixture("reject missing, ambiguous or untrusted session tools before review", async ({host, file, write, stage}) => {
  write("one", "OLD");
  stage();
  const config = {...nativeHost(host), approve:() => assert.fail("unexpected approval")};
  const name = "sash-edit.exe";
  write(name, "untrusted");
  const alias = path.join(path.dirname(config.cwd), "alias");
  fs.symlinkSync(config.cwd, alias, "junction");
  for (const tool of [undefined, name, file(name), path.join(alias,name), path.join(config.env.HOME,name)]) {
    await assert.rejects(start({...config,nativeEditor:tool}, form));
  }
  await assert.rejects(start({...config,nativeEditor:host.sash}, form), /sash-edit\.exe/);
  for (const fields of [{python:host.sash}, {editor:host.writer}, {python:host.sash,editor:host.writer}]) {
    await assert.rejects(start({...config,...fields}, form), /choose nativeEditor or python and editor/);
  }
  await assert.rejects(start(config, {...form,nativeEditor:writer}), /unexpected argument/);
  assert.equal(fs.existsSync(config.env.SASH_STATE_DIR), false);
});

fixture("native sessions refuse unsafe predictions, denied edits and drift without retry", async ({host, read, write, stage}) => {
  const config = nativeHost(host);
  write("one", "# OLD\nOLD");
  stage();
  const index = read(".git/index");
  const rule = {keepPrefix:"#"};
  await assert.rejects(start.propose({...config,chooseAndApprove:() => true}, form, rule), /separate choice/);
  await assert.rejects(start.propose({...config,chooseAndApprove:text => ({
    id:JSON.parse(text).review.id,expect:1,write:[1],keep:[[1,2]],
  })}, form, rule), /differs/);
  assert.equal(read("one").toString(), "# OLD\nOLD");

  const choice = session => ({id:JSON.parse(session.text).id,expect:1,write:[1]});
  write("one", "OLD");
  const denied = await start({...config,approve:() => false}, form);
  await assert.rejects(denied.request(choice(denied)), /not approved/);
  await assert.rejects(denied.request(choice(denied)), /already selected/);
  assert.equal(read("one").toString(), "OLD");
  const drift = await start({...config,approve:() => {
    write("one", "changed OLD");
    return true;
  }}, form);
  await assert.rejects(drift.request(choice(drift)), ({report}) => {
    assert.equal(report.phase, "plan");
    assert.deepEqual(report.written, []);
    assert.equal(report.sash.reason, "changed_since_search");
    return true;
  });
  assert.equal(read("one").toString(), "changed OLD");

  write("one", "abcc");
  let calls = 0;
  const approve = () => { calls++; return true; };
  const edge = await start({...config,approve}, {...form,old:"abc",new:"ab"});
  await assert.rejects(edge.request(choice(edge)), /creates OLD/);
  await assert.rejects(edge.request(choice(edge)), /already selected/);
  assert.equal(calls, 0);
  assert.equal(read("one").toString(), "abcc");

  const many = "OLD\n".repeat(700);
  write("one", many);
  const overflow = await start({...config,approve,matchPolicy:"replaceOnce"}, {...form,new:"OLDOLDOLD"});
  const selection = {...choice(overflow),expect:700};
  await assert.rejects(overflow.request(selection), /2048|limit|too many/i);
  await assert.rejects(overflow.request(selection), /already selected/);
  assert.equal(calls, 0);
  assert.equal(read("one").toString(), many);
  assert.deepEqual(read(".git/index"), index);
});
