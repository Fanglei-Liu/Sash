"use strict";

// Collect three search pages before approving one edit in a disposable checkout.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const reviewQuery = require("./review.cjs");
const withCheckout = require("./disposable.cjs");

withCheckout(({cwd, run, sash, writer, python}) => {
  const read = argv => JSON.parse(run(sash, argv));
  const bytes = name => fs.readFileSync(path.join(cwd, name));
  const names = ["a config.ini", "b 保留.ini", "c tail.ini"];
  // Hits 100 and 101 share one line. The two OLD hits on the next line
  // belong to a different file and must both survive the approved edit.
  const contents = word => [
    Buffer.from((word + "\n").repeat(99) + `🚢=${word}/${word}\r\n`),
    Buffer.from("\uFEFF# OLD OLD\r\n" + (word + "\r\n").repeat(97), "utf16le"),
    Buffer.from("NEW\n" + word),
  ];
  const before = contents("OLD");
  names.forEach((name, i) => fs.writeFileSync(path.join(cwd, name), before[i]));
  run("git", ["-c", "core.autocrlf=false", "--literal-pathspecs", "add", "--", ...names]);
  const index = bytes(".git/index");

  const query = reviewQuery({old: "OLD", new: "NEW", scope: "tracked"});
  const first = read(query.find);
  assert.deepEqual(first.counts, [201, 1]);
  assert.throws(() => query.inspect(first));
  const pending = query.collect(first);
  assert.deepEqual(pending.pages, ["2", "3"].map(n => ["show", first.id, "--page", n, "--ascii-json"]));
  assert.ok(Object.isFrozen(pending.pages) && pending.pages.every(Object.isFrozen));
  const [second, third] = pending.pages.map(read);
  const other = query.collect(read(query.find));
  const [otherSecond, otherThird] = other.pages.map(read);
  assert.notEqual(otherThird.id, first.id);
  for (const replies of [[second], [second, second], [third, second], [second, otherThird]]) {
    assert.throws(() => query.collect(first).finish(replies));
  }
  const review = pending.finish([second, third]);
  const {files} = review.view;
  assert.deepEqual(files.map(f => f.path), names);
  assert.deepEqual(files.map(f => f.hits.length), [101, 99, 1]);
  assert.deepEqual(files[0].hits.slice(-2), [[100, 3, "🚢=OLD/OLD"], [100, 7, "🚢=OLD/OLD"]]);
  assert.deepEqual(files[1].hits.slice(0, 2), [[1, 3, "# OLD OLD"], [1, 7, "# OLD OLD"]]);
  assert.deepEqual(files[2].hits, [[2, 1, "OLD"]]);
  assert.throws(() => review.select({id: first.id, write: [1, 2], keep: [[2, 1]], expect: 198}));
  const args = review.select({id: first.id, write: [1, 2, 3], keep: [[2, 1]], expect: 199});
  assert.deepEqual(args, [
    first.id, "--old", "OLD", "--new", "NEW", "--scope", "tracked", "--expect", "199",
    "--keep-line", names[1] + ":1", "--write", ...names,
  ]);
  assert.deepEqual(names.map(bytes), before);
  const report = JSON.parse(run(python, ["-I", "-S", "-B", writer, "--sash", sash, ...args]));
  assert.deepEqual(review.receipt(report), {
    id: first.id, verificationId: report.verification.id, changed: names, edits: 199, indexSame: true,
    checkedFiles: 3, remaining: [3, 7].map(column => ({path: names[1], line: 1, column})),
  });
  // The second search was never approved. Its final page is now stale.
  const stale = read(other.pages[1]);
  assert.deepEqual(stale.stale_paths, [names[2]]);
  assert.throws(() => other.finish([otherSecond, stale]));
  assert.deepEqual(names.map(bytes), contents("NEW"));
  assert.deepEqual(bytes(".git/index"), index);
  console.log("PASS three search pages, 199 replacements, protected UTF-16 line and stale page refusal");
});
