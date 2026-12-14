"use strict";

const path = require("node:path");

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

// Length of the direct execFile command with Node's default Windows quoting.
// JS length counts UTF-16 units. Charge one separator per argument, with
// the last separator standing for the terminating NUL of CreateProcessW.
function windowsCommandUnits(program, argv) {
  let units = 0;
  for (const arg of [program, ...argv]) {
    units += arg.length + 1;
    if (arg && !/[ \t"]/.test(arg)) continue;
    units += 2;
    // Quoted arguments escape embedded quotes and double the run of
    // backslashes immediately before each embedded or closing quote.
    let slashes = 0;
    for (const c of arg) {
      if (c === "\\") {
        slashes++;
        continue;
      }
      if (c === '"') units += slashes + 1;
      slashes = 0;
    }
    units += slashes;
  }
  return units;
}

function checkWindowsCommand(program, argv) {
  if (windowsCommandUnits(program, argv) > 32767) {
    const error = Error("Windows command exceeds 32,767 UTF-16 units. No process started for this command.");
    error.code = "SASH_WINDOWS_COMMAND_TOO_LONG";
    throw error;
  }
}

module.exports = {absolute, outside, windowsCommandUnits, checkWindowsCommand};
