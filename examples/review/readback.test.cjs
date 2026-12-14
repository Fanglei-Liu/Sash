"use strict";

// Integration check with trusted executables, one edit and read-only recovery.
const assert = require("node:assert/strict");
const {spawnSync} = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const reviewQuery = require("./review.cjs");

const [, , executable, python] = process.argv;
assert(executable && python, "Usage: node examples/review/readback.test.cjs SASH_EXE PYTHON");
const sash = fs.realpathSync(executable);
const writer = fs.realpathSync(path.join(__dirname, "../../scripts/sash-edit.py"));
const temp = fs.realpathSync(os.tmpdir());
const base = fs.mkdtempSync(path.join(temp, "sash-readback-"));
try {
  const cwd = path.join(base, "project");
  fs.mkdirSync(cwd);
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(GIT|SASH)_/i.test(k)));
  Object.assign(env, {
    HOME: base, USERPROFILE: base, XDG_CONFIG_HOME: base, SASH_STATE_DIR: path.join(base, "state"),
    GIT_CONFIG_GLOBAL: path.join(base, "empty.gitconfig"), GIT_CONFIG_NOSYSTEM: "1", GIT_ATTR_NOSYSTEM: "1",
    GIT_OPTIONAL_LOCKS: "0", GIT_CEILING_DIRECTORIES: base, GIT_ALLOW_PROTOCOL: "",
  });
  fs.writeFileSync(env.GIT_CONFIG_GLOBAL, "");
  function run(program, argv) {
    const p = spawnSync(program, argv, {cwd, env, shell: false, timeout: 30000, encoding: "utf8"});
    if (p.error) throw p.error;
    assert.equal(p.status, 0, p.stderr || p.stdout);
    return p.stdout;
  }
  const read = argv => JSON.parse(run(sash, argv));
  const names = Array.from({length: 21}, (_, i) => String(i).padStart(2, "0") + ".ini");
  const lines = i => i < 16 ? 5 : 4;
  const remaining = [];
  run("git", ["init", "-q", "--template="]);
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
} finally {
  assert.equal(path.dirname(base), temp);
  assert.equal(fs.realpathSync(base), base);
  fs.rmSync(base, {recursive: true, maxRetries: 3});
}
