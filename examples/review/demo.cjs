"use strict";

// Run from the source tree with a trusted Sash executable and Python.
// Both examples create their own disposable checkout and private result store.
const assert = require("node:assert/strict");
const {spawnSync} = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const reviewQuery = require("./review.cjs");

const [, , executable, python] = process.argv;
assert(executable && python, "Usage: node examples/review/demo.cjs SASH_EXE PYTHON");
const sash = fs.realpathSync(executable);
const writer = fs.realpathSync(path.join(__dirname, "../../scripts/sash-edit.py"));
const temp = fs.realpathSync(os.tmpdir());

function runDemo(base, drift) {
  const cwd = path.join(base, "project");
  fs.mkdirSync(cwd);
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(GIT|SASH)_/i.test(k)));
  Object.assign(env, {
    HOME: base, USERPROFILE: base, XDG_CONFIG_HOME: base, SASH_STATE_DIR: path.join(base, "state"),
    GIT_CONFIG_GLOBAL: path.join(base, "empty.gitconfig"), GIT_CONFIG_NOSYSTEM: "1", GIT_ATTR_NOSYSTEM: "1",
    GIT_OPTIONAL_LOCKS: "0", GIT_CEILING_DIRECTORIES: base, GIT_ALLOW_PROTOCOL: "",
  });
  fs.writeFileSync(env.GIT_CONFIG_GLOBAL, "");
  function run(program, argv, expected = 0) {
    const p = spawnSync(program, argv, {cwd, env, shell: false, timeout: 30000, encoding: "utf8"});
    if (p.error) throw p.error;
    assert.equal(p.status, expected, p.stderr || p.stdout);
    return p.stdout;
  }

  const first = "a [East] 设置.ini";
  const second = "b O'Brien.ini";
  const write = (name, bytes) => fs.writeFileSync(path.join(cwd, name), bytes);
  const read = name => fs.readFileSync(path.join(cwd, name));
  const utf16 = value => Buffer.from("\uFEFFqueue=" + value + "\r\n", "utf16le");
  run("git", ["init", "-q", "--template="]);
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

for (const drift of [false, true]) {
  const base = fs.mkdtempSync(path.join(temp, "sash-review-"));
  try {
    runDemo(base, drift);
  } finally {
    assert.equal(path.dirname(base), temp);
    assert.equal(fs.realpathSync(base), base);
    fs.rmSync(base, {recursive: true, maxRetries: 3});
  }
}
