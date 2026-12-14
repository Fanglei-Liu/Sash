"use strict";

// Optional trusted host for a rename. Only form and choice come from the
// caller. The approval function and launch context stay on the host.
const {execFile} = require("node:child_process");
const {realpath,stat} = require("node:fs/promises");
const path = require("node:path");
const {absolute,outside} = require("./paths.cjs");
const prepare = require("./prepare.cjs");
const {display} = require("./review.cjs");

async function tool(root, supplied) {
  const file = await realpath(absolute(supplied));
  if (!outside(root,file) || !outside(root,supplied) || !(await stat(file)).isFile()) {
    throw Error("use trusted tools outside the project");
  }
  return file;
}

// Keep the parsed report for the host, even if a successful edit fails
// the stricter position check. Never echo raw process errors or stderr.
function runEditor(program, argv, cwd, env, check) {
  return new Promise((resolve,reject) => {
    const options = {cwd,env,shell:false,windowsHide:true,encoding:"buffer",
      timeout:300_000,maxBuffer:16*1024*1024};
    execFile(program,argv,options,(error,stdout,stderr) => {
      const stop = (reason,report) => {
        const failure = Error(reason + ". Inspect files before any further action.");
        Object.defineProperty(failure,"report",{value:report});
        reject(failure);
      };
      let report;
      try {
        if (stdout.some(byte => byte > 127)) throw Error();
        report = JSON.parse(stdout.toString("ascii"));
      } catch {
        return stop("Missing or invalid editor report");
      }
      if (error || stderr.length) return stop("Editor failed or produced diagnostics",report);
      try {
        resolve(check(0,report));
      } catch (e) {
        stop(e.message,report);
      }
    });
  });
}

async function start({cwd,env,python,editor,sash,approve,signal}, input) {
  if (typeof approve !== "function") throw Error("supply a trusted approval function");
  const search = structuredClone(input);
  if (typeof search?.old === "string" && search.old &&
      typeof search.new === "string" && search.new.includes(search.old)) {
    throw Error("NEW contains OLD. Review the actual remaining positions with the ordinary editor.");
  }
  const environment = {...env};
  if (Object.values(environment).some(value => typeof value !== "string") ||
      (process.platform === "win32" && Object.keys(environment).some(
        key => key.toUpperCase() === "SASH_STATE_DIR" && key !== "SASH_STATE_DIR"))) {
    throw Error("supply a fixed string environment with one SASH_STATE_DIR");
  }
  const root = await realpath(absolute(cwd));
  const [program,script,exe] = await Promise.all([python,editor,sash].map(file => tool(root,file)));
  if (path.basename(script) !== "sash-edit.py" ||
      (process.platform === "win32" && !program.toLowerCase().endsWith(".exe"))) {
    throw Error("expected Python and sash-edit.py");
  }
  const review = await prepare({cwd:root,sash:exe,env:environment,signal},search);

  async function request(choice) {
    // A valid selection is spent before yielding to the approval UI.
    const {args,check} = review.selectKept(choice);
    const argv = ["-I","-S","-B",script,"--sash",exe,...args];
    if (signal?.aborted) throw Error("Sash request interrupted");
    const approved = await approve(display({cwd:root,program,argv,search,requireOnlyKept:true}));
    if (approved !== true) throw Error("Edit was not approved");
    if (signal?.aborted) throw Error("Sash request interrupted");
    // Once launched, await the actual outcome even if the UI closes.
    return runEditor(program,argv,root,environment,check);
  }
  return Object.freeze({text:review.text,preview:review.preview,request});
}

module.exports = start;
