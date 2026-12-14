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

module.exports = {absolute, outside};
