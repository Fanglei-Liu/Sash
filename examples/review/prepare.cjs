"use strict";

const {execFile} = require("node:child_process");
const {realpath} = require("node:fs/promises");
const path = require("node:path");
const reviewQuery = require("./review.cjs");

function absolute(value) {
  if (typeof value !== "string" || !path.isAbsolute(value) ||
      (process.platform === "win32" && !/^[A-Za-z]:[\\/]/.test(value)) ||
      value.split(path.sep === "\\" ? /[\\/]/ : "/").includes("..")) {
    throw Error("expected an absolute local path");
  }
  return value;
}

function outside(root, file) {
  const relative = path.relative(root, file);
  return path.isAbsolute(relative) || relative === ".." || relative.startsWith(".." + path.sep);
}

// A new state directory may not exist yet. Resolve its nearest existing
// ancestor so aliases (including Windows short names) cannot hide the root.
async function stateLocation(dir) {
  const missing = [];
  for (;;) {
    try {
      return path.join(await realpath(dir), ...missing.reverse());
    } catch (error) {
      const parent = path.dirname(dir);
      if (error.code !== "ENOENT" || parent === dir) throw error;
      missing.push(path.basename(dir));
      dir = parent;
    }
  }
}

// Preserve useful coverage diagnostics without forwarding partial source
// lines, a saved ID or anything a caller could use as a selection.
function stopped(doc) {
  const error = Error("Sash review unavailable");
  if (doc?.schema_version === 1 && doc.kind === "search_review" &&
      (doc.verdict === "unknown" || doc.baseline?.exact_ready === false)) {
    error.detail = reviewQuery.display({
      reason:doc.reason ?? doc.baseline?.reason,
      issue_count:doc.issue_count, issues:doc.issues, issues_truncated:doc.issues_truncated,
    });
  }
  return error;
}

// Only the host supplies the trusted launch context. The form is a separate
// JSON record. Call once, after read authorization, on a quiet Git root.
async function prepare({sash, cwd, env, signal}, form) {
  if (!Array.isArray(form?.paths) || !form.paths.every(p => typeof p === "string" &&
      !/[\\:*?]/.test(p) && p.split("/").every(s => s && s !== "." && s !== ".."))) {
    throw Error("supply explicit paths or [] for the entire root");
  }
  const query = reviewQuery(form).native;
  const state = absolute(env?.SASH_STATE_DIR);
  const environment = {...env};
  const [root, exe] = await Promise.all([realpath(absolute(cwd)), realpath(absolute(sash))]);
  const name = path.basename(exe);
  if (!outside(root, exe) || (process.platform === "win32" ?
      name.toLowerCase() !== "sash.exe" : name !== "sash")) {
    throw Error("use a trusted Sash installation outside the project");
  }
  if (!outside(cwd, state) || !outside(root, await stateLocation(state))) {
    throw Error("use private Sash state outside the project");
  }
  const options = {
    cwd:root, env:environment, shell:false, windowsHide:true, signal,
    encoding:"buffer", timeout:30_000, maxBuffer:16 * 1024 * 1024,
  };
  if (signal?.aborted) throw Error("Sash read interrupted");
  const doc = await new Promise((resolve, reject) => {
    execFile(exe, query.find, options, (error, stdout, stderr) => {
      // Node process errors can contain the whole command and file content.
      // Never pass them, a partial response or raw stderr to the agent.
      const refused = error?.code === 2 && !error.killed && !error.signal;
      if ((error && !refused) || stderr.length) {
        reject(Error("Sash read failed or was interrupted"));
        return;
      }
      try {
        if (stdout.some(byte => byte > 127)) throw Error();
        const result = JSON.parse(stdout.toString("ascii"));
        if (refused) reject(stopped(result));
        else resolve(result);
      } catch {
        reject(Error("invalid Sash ASCII JSON"));
      }
    });
  });
  if (signal?.aborted) throw Error("Sash read interrupted");
  if (doc?.baseline?.exact_ready === false) throw stopped(doc);
  const {view, preview, select, selectKept, receipt} = query.inspect(doc);
  return Object.freeze({text:reviewQuery.display(view), preview, select, selectKept, receipt});
}

module.exports = prepare;
