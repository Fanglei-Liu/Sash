"use strict";

// Integration check with trusted executables, one edit and read-only recovery.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const reviewQuery = require("./review.cjs");
const withCheckout = require("./disposable.cjs");

withCheckout(({cwd, run, sash, writer, python}) => {
  const read = argv => JSON.parse(run(sash, argv));
  const names = Array.from({length: 21}, (_, i) => String(i).padStart(2, "0") + ".ini");
  const lines = i => i < 16 ? 5 : 4;
  const remaining = [];
  names.forEach((name, i) => {
    fs.writeFileSync(path.join(cwd, name), "🚢=OLD\n".repeat(lines(i)));
    for (let line = 1; line <= lines(i); line++) {
      for (const column of [3, 7]) remaining.push({path: name, line, column});
    }
  });
  run("git", ["-c", "core.autocrlf=false", "--literal-pathspecs", "add", "--", ...names]);
  const index = fs.readFileSync(path.join(cwd, ".git/index"));
  const query = reviewQuery({old: "OLD", new: "OLD_OLD", scope: "tracked"});
  const found = read(query.find);
  const review = query.inspect(found);
  const args = review.select({id: found.id, write: names.map((_, i) => i + 1), expect: 100});
  assert.deepEqual(args, [
    found.id, "--old", "OLD", "--new", "OLD_OLD", "--scope", "tracked", "--expect", "100",
    "--write", ...names,
  ]);
  const report = JSON.parse(run(python, ["-I", "-S", "-B", writer, "--sash", sash, ...args]));
  const {id, edit_summary: summary} = report.verification;
  assert.equal(summary.changed_paths_truncated, true);
  assert.equal(summary.old_locations_truncated, true);
  assert.throws(() => review.receipt(report));
  const readback = review.readback(report);
  assert.deepEqual(readback.pages, ["1", "2"].map(n => ["show", id, "--page", n, "--ascii-json"]));
  const [first, second] = readback.pages.map(read);
  assert.deepEqual(readback.finish([first, second]), {
    id: found.id, verificationId: id, changed: names, edits: 100, indexSame: true, checkedFiles: 21, remaining,
  });
  for (const replies of [
    [first], [first, first], [first, {...second, id: found.id}],
    [first, {...second, query: {...second.query, query: "OTHER"}}],
    [first, {...second, complete: false}], [first, {...second, hits: second.hits.slice(1)}],
  ]) assert.throws(() => readback.finish(replies));

  names.forEach((name, i) => {
    assert.equal(fs.readFileSync(path.join(cwd, name), "utf8"), "🚢=OLD_OLD\n".repeat(lines(i)));
  });
  const last = names.at(-1);
  fs.writeFileSync(path.join(cwd, last), "external change\n");
  const stale = read(readback.pages[1]);
  assert.deepEqual(stale.stale_paths, [last]);
  assert.throws(() => readback.finish([first, stale]));
  assert.equal(fs.readFileSync(path.join(cwd, last), "utf8"), "external change\n");
  assert.deepEqual(fs.readFileSync(path.join(cwd, ".git/index")), index);
  console.log("PASS two saved pages, 21 paths, 200 remaining locations and stale page refusal");
});
