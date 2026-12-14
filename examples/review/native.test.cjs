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

  const args = review.select({id, expect:199, write:[1, 3], keep:[[2, 1]]});
  assert.deepEqual(args, [
    id, "--old", old, "--new", next, "--scope", "working", "--expect", "199",
    "--keep-line", names[1] + ":1", "--receipt", "--write", names[0], names[2],
  ]);
  assert.deepEqual(names.map(bytes), [first(old), protectedFile, last(old)]);
  const report = JSON.parse(run(python, ["-I", "-S", "-B", writer, "--sash", sash, ...args]));
  assert.equal(report.verification.edit_summary.old_locations_truncated, true);
  const receipt = review.receipt(report);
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
