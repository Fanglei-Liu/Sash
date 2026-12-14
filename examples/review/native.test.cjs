"use strict";

// An already approved edit in an isolated fixture. The harness launches
// programs with argv arrays and no shell. Never run against a caller's files.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const reviewQuery = require("./review.cjs");
const withCheckout = require("./disposable.cjs");

withCheckout(({cwd, run, sash, writer, python}) => {
  const write = (name, data) => fs.writeFileSync(path.join(cwd, name), data);
  const bytes = name => fs.readFileSync(path.join(cwd, name));
  const names = ["a [West] & East.ini", "b 保留.ini", "c O'Brien.ini"];
  const old = "TEMP", next = "TEMP_2";
  const first = word => Buffer.from((word + "\r\n").repeat(99) + "🚢=" + word + "/" + word);
  const last = word => Buffer.from("\uFEFF" + (word + "\n").repeat(98), "utf16le");
  const protectedFile = Buffer.from("TEMP TEMP\n");
  write(names[0], "existing staged change");
  write(names[1], protectedFile);
  run("git", ["-c", "core.autocrlf=false", "--literal-pathspecs", "add", "--", ...names.slice(0, 2)]);
  const index = bytes(".git/index");
  write(names[0], first(old));
  write(names[2], last(old)); // untracked

  const query = reviewQuery({old, new:next, scope:"working", globs:["*.ini"]}).native;
  const review = query.inspect(JSON.parse(run(sash, query.find)));
  const {id, files, counts} = review.view;
  assert.deepEqual(counts, [201, 0]);
  assert.deepEqual(files.map(f => f.path), names);
  assert.deepEqual(files.map(f => f.hits.length), [101, 2, 98]);
  assert.deepEqual(files[0].hits.slice(-2), [[100, 3, "🚢=TEMP/TEMP"], [100, 8, "🚢=TEMP/TEMP"]]);
  assert.deepEqual(files[1].hits, [[1, 1, "TEMP TEMP"], [1, 6, "TEMP TEMP"]]);
  assert.equal(files[2].encoding, "utf-16le");

  const {args,check} = review.selectKept({id, expect:199, write:[1, 3], keep:[[2, 1]]});
  assert.deepEqual(args, [
    id, "--old", old, "--new", next, "--scope", "working", "--expect", "199",
    "--keep-line", names[1] + ":1", "--receipt", "--write", names[0], names[2],
  ]);
  assert.deepEqual(names.map(bytes), [first(old), protectedFile, last(old)]);
  const report = JSON.parse(run(python, ["-I", "-S", "-B", writer, "--sash", sash, ...args]));
  assert.equal(report.verification.edit_summary.old_locations_truncated, true);
  const receipt = review.receipt(report);
  // The edit is byte-exact, but the new name contains the old one.
  assert.throws(() => check(0,report), /positions differ/);
  assert.equal(receipt.indexSame, true);
  assert.equal(receipt.edits, 199);
  assert.deepEqual(receipt.changed, [names[0], names[2]]);
  const onePerLine = (path, n) => Array.from({length:n}, (_, i) => ({path, line:i+1, column:1}));
  assert.deepEqual(receipt.remaining, [
    ...onePerLine(names[0], 99), {path:names[0], line:100, column:3}, {path:names[0], line:100, column:10},
    {path:names[1], line:1, column:1}, {path:names[1], line:1, column:6}, ...onePerLine(names[2], 98),
  ]);
  assert.deepEqual(names.map(bytes), [first(next), protectedFile, last(next)]);
  assert.deepEqual(bytes(".git/index"), index);
  console.log("PASS two host calls, 199 edits, 201 remaining positions and unchanged staging");
});

withCheckout(({cwd, run, sash, writer, python}) => {
  const file = path.join(cwd,"a.ini"), index = path.join(cwd,".git/index");
  const bytes = word => Buffer.from("\uFEFFkey=" + word + "\r\n🚢=OLD OLD\r\n", "utf16le");
  fs.writeFileSync(file, bytes("staged"));
  run("git", ["-c","core.autocrlf=false","add","--","a.ini"]);
  const staged = fs.readFileSync(index);
  fs.writeFileSync(file, bytes("OLD"));
  const query = reviewQuery({old:"OLD",new:"NEW",scope:"tracked"}).native;
  const review = query.inspect(JSON.parse(run(sash,query.find)));
  assert.deepEqual(review.view.files[0].hits, [
    [1,5,"key=OLD"],[2,3,"🚢=OLD OLD"],[2,7,"🚢=OLD OLD"],
  ]);
  const {id} = review.view;
  const {args,check} = review.selectKept({id,expect:1,write:[1],keep:[[1,2]]});
  assert.deepEqual(args, [id,"--old","OLD","--new","NEW","--scope","tracked","--expect","1",
    "--keep-line","a.ini:2","--receipt","--write","a.ini"]);
  const report = JSON.parse(run(python,["-I","-S","-B",writer,"--sash",sash,...args]));
  const result = check(0,report); // run() already checked the actual process exit
  assert.deepEqual(result.remaining, [
    {path:"a.ini",line:2,column:3},{path:"a.ini",line:2,column:7},
  ]);
  assert.throws(() => check(0,report), /already used/);
  assert.deepEqual(fs.readFileSync(file),bytes("NEW"));
  assert.deepEqual(fs.readFileSync(index),staged);
  console.log("PASS one-shot check with multiple protected positions and unchanged staging");
});

withCheckout(({cwd, run, sash, writer, python}) => {
  const chosen = "[A]=test.ini", sibling = "A=test.ini";
  const bytes = Buffer.from([0xc2, 0xa9]); // GBK 漏 or UTF-8 ©
  for (const name of [chosen,sibling]) fs.writeFileSync(path.join(cwd,name),bytes);
  run("git", ["-c","core.autocrlf=false","add","--","."]);
  const query = reviewQuery({old:"漏", new:"NEW", scope:"tracked",
    suffixes:[".ini"], encoding_paths:["./"+chosen+"=gbk"]}).native;
  const review = query.inspect(JSON.parse(run(sash,query.find)));
  const {id, files, read, globs, encoding_paths} = review.view;
  assert.deepEqual([read,globs,encoding_paths], [2,["*.ini"],[chosen+"=gbk"]]);
  assert.deepEqual(files.map(f => [f.path,f.encoding]), [[chosen,"gbk"]]);
  const {args,check} = review.selectKept({id,expect:1,write:[1],keep:[]});
  const report = JSON.parse(run(python,["-I","-S","-B",writer,"--sash",sash,...args]));
  assert.deepEqual(check(0,report).remaining, []);
  assert.deepEqual(fs.readFileSync(path.join(cwd,chosen)),Buffer.from("NEW"));
  assert.deepEqual(fs.readFileSync(path.join(cwd,sibling)),bytes);
  console.log("PASS literal GBK file and untouched UTF-8 sibling");
});
