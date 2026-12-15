"use strict";

// Optional trusted host for a rename. Only form and choice come from the
// caller. The approval function and launch context stay on the host.
const {execFile} = require("node:child_process");
const {realpath,stat} = require("node:fs/promises");
const path = require("node:path");
const {absolute,outside,checkWindowsCommand} = require("./paths.cjs");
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

// Resolve a single editor before reading. Never switch editors after a
// refusal or an uncertain write. The Windows writer takes the receipt
// arguments directly and calls the library for planning and verification.
async function launchTools(root, sash, python, editor, nativeEditor) {
  if (nativeEditor !== undefined) {
    if (python !== undefined || editor !== undefined) {
      throw Error("choose nativeEditor or python and editor");
    }
    if (process.platform !== "win32") throw Error("nativeEditor requires Windows");
    const [exe,program] = await Promise.all([tool(root,sash),tool(root,nativeEditor)]);
    if (path.basename(program).toLowerCase() !== "sash-edit.exe") {
      throw Error("expected the Windows writer sash-edit.exe");
    }
    return {exe,program,prefix:[]};
  }
  const [program,script,exe] = await Promise.all([python,editor,sash].map(file => tool(root,file)));
  if (path.basename(script) !== "sash-edit.py" ||
      (process.platform === "win32" && !program.toLowerCase().endsWith(".exe"))) {
    throw Error("expected Python and sash-edit.py");
  }
  return {exe,program,prefix:["-I","-S","-B",script,"--sash",exe]};
}

async function openReview({cwd,env,python,editor,nativeEditor,sash,signal,matchPolicy}, input, paired = false) {
  if (paired) {
    if (!nativeEditor || matchPolicy !== undefined) {
      throw Error("paired proposals require nativeEditor and their own simultaneous policy");
    }
    matchPolicy = "simultaneous";
  } else {
    if (matchPolicy === undefined) matchPolicy = "onlyKept";
    if (matchPolicy !== "onlyKept" && matchPolicy !== "replaceOnce") throw Error("invalid matchPolicy");
  }
  const search = structuredClone(input);
  if (matchPolicy === "onlyKept" && typeof search?.old === "string" && search.old &&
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
  const {exe,program,prefix} = await launchTools(root,sash,python,editor,nativeEditor);
  const read = paired ? prepare.pairs : prepare;
  const review = await read({cwd:root,sash:exe,env:environment,signal},search);

  function invocation({args,expectedRemaining}) {
    const argv = [...prefix,...args];
    if (signal?.aborted) throw Error("Sash request interrupted");
    if (process.platform === "win32") checkWindowsCommand(program,argv);
    const conditions = matchPolicy !== "onlyKept"
      ? {requireOnlyKept:false,matchPolicy,expectedRemaining} : {requireOnlyKept:true};
    return {cwd:root,program,argv,search,...conditions};
  }

  function run(argv,check) {
    if (signal?.aborted) throw Error("Sash request interrupted");
    // Once launched, await the actual outcome even if the UI closes.
    return runEditor(program,argv,root,environment,check);
  }
  return {review,invocation,run,matchPolicy};
}

async function start(host, input) {
  const {approve} = host;
  if (typeof approve !== "function") throw Error("supply a trusted approval function");
  const {review,invocation,run,matchPolicy} = await openReview(host,input);
  async function request(choice) {
    // A valid selection is spent before yielding to the approval UI.
    const selected = review.selectSession(choice,matchPolicy);
    const command = invocation(selected);
    if (await approve(display(command)) !== true) throw Error("Edit was not approved");
    return run(command.argv,selected.check);
  }
  return Object.freeze({text:review.text,preview:review.preview,request});
}

// A rule can describe a proposal, never a decision. The trusted UI must
// show the original rows and the command together and return its own
// explicit choice. Never fill a missing choice from the proposed command.
async function proposeWith(host, input, rule, paired) {
  const {chooseAndApprove} = host;
  if (typeof chooseAndApprove !== "function") throw Error("supply a trusted review and approval function");
  const requested = structuredClone(rule);
  const {review,invocation,run,matchPolicy} = await openReview(host,input,paired);
  const offer = review.proposal(requested,matchPolicy);
  const command = invocation(offer);
  const text = display({rule:offer.rule,review:JSON.parse(review.text),invocation:command});
  const choice = structuredClone(await chooseAndApprove(text));
  if (!Array.isArray(choice?.keep)) throw Error("Expected a separate choice with explicit exceptions");
  if (paired) return run(command.argv,offer.confirm(choice));
  const {args,check} = review.selectSession(choice,matchPolicy);
  if (args.length !== offer.args.length || args.some((s,i) => s !== offer.args[i])) {
    throw Error("Choice differs from the displayed invocation");
  }
  return run(command.argv,check);
}

module.exports = start;
module.exports.propose = (host,input,rule) => proposeWith(host,input,rule,false);
module.exports.proposePairs = (host,input,rule) => proposeWith(host,input,rule,true);
