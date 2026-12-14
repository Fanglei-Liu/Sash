"use strict";

// Run from the source tree with a trusted Sash executable and Python.
// Both examples create their own disposable checkout and private result store.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const reviewQuery = require("./review.cjs");
const withCheckout = require("./disposable.cjs");

function runDemo({cwd, run, sash, writer, python}, drift) {
  const first = "a [East] 设置.ini";
  const second = "b O'Brien.ini";
  const write = (name, bytes) => fs.writeFileSync(path.join(cwd, name), bytes);
  const read = name => fs.readFileSync(path.join(cwd, name));
  const utf16 = value => Buffer.from("\uFEFFqueue=" + value + "\r\n", "utf16le");
  write(first, "staged=OLD\n");
  write(second, utf16("OLD"));
  run("git", ["-c", "core.autocrlf=false", "--literal-pathspecs", "add", "--", first, second]);
  const index = read(".git/index");
  write(first, "live=OLD\r\n# OLD\n");

  const query = reviewQuery({old: "OLD", new: "NEW", scope: "tracked"});
  const found = JSON.parse(run(sash, query.find));
  const review = query.inspect(found);
  console.log(reviewQuery.display(review.view));

  // Only these fixture files and these two edits are authorized. A real host
  // must present the expanded executable and arguments for approval here.
  const choice = {id: found.id, write: [1, 2], keep: [[1, 2]], expect: 2};
  const args = review.select(choice);
  assert.deepEqual(args, [
    found.id, "--old", "OLD", "--new", "NEW", "--scope", "tracked", "--expect", "2",
    "--keep-line", first + ":2", "--write", first, second,
  ]);
  const argv = ["-I", "-S", "-B", writer, "--sash", sash, ...args];
  console.log(reviewQuery.display({cwd, program: python, argv}));
  if (drift) write(second, utf16("external change"));
  const result = JSON.parse(run(python, argv, drift ? 1 : 0));
  assert.deepEqual(read(".git/index"), index);
  if (drift) {
    assert.equal(result.phase, "plan");
    assert.equal(result.sash.reason, "changed_since_search");
    assert.deepEqual(result.written, []);
    assert.throws(() => review.receipt(result));
    assert.deepEqual(read(first), Buffer.from("live=OLD\r\n# OLD\n"));
    assert.deepEqual(read(second), utf16("external change"));
    console.log("PASS refusal after file drift");
    return;
  }
  assert.deepEqual(read(first), Buffer.from("live=NEW\r\n# OLD\n"));
  assert.deepEqual(read(second), utf16("NEW"));
  const receipt = review.receipt(result);
  assert.equal(receipt.id, found.id);
  assert.equal(receipt.checkedFiles, 2);
  assert.deepEqual(receipt.changed, [first, second]);
  assert.deepEqual(receipt.remaining, [{path: first, line: 2, column: 3}]);
  assert.equal(receipt.indexSame, true);
  assert.equal(receipt.edits, 2);
  console.log(reviewQuery.display(receipt));
}

for (const drift of [false, true]) withCheckout(tools => runDemo(tools, drift));
