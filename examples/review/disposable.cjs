"use strict";

const assert = require("node:assert/strict");
const {spawnSync} = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

// Test and demo runner. Never operate on the caller's checkout.
module.exports = function withCheckout(body) {
  const [, script, executable, python] = process.argv;
  assert(executable && python, "Usage: node " + path.basename(script) + " SASH_EXE PYTHON");
  const sash = fs.realpathSync(executable);
  const writer = fs.realpathSync(path.join(__dirname, "../../scripts/sash-edit.py"));
  const temp = fs.realpathSync(os.tmpdir());
  const base = fs.mkdtempSync(path.join(temp, "sash-review-"));
  function cleanup() {
    assert.equal(path.dirname(base), temp);
    assert.equal(fs.realpathSync(base), base);
    fs.rmSync(base, {recursive: true, maxRetries: 3});
  }
  let result;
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
    function run(program, argv, expected = 0) {
      const p = spawnSync(program, argv, {cwd, env, shell: false, timeout: 30000,
        maxBuffer: 16 * 1024 * 1024, encoding: "utf8"});
      if (p.error) throw p.error;
      assert.equal(p.status, expected, p.stderr || p.stdout);
      return p.stdout;
    }
    run("git", ["init", "-q", "--template="]);
    result = body({cwd, env, run, sash, writer, python});
  } finally {
    if (!(result instanceof Promise)) cleanup();
  }
  if (result instanceof Promise) return result.finally(cleanup);
  return result;
};
