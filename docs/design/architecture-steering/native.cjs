"use strict";
// The installer chooses the runtime before any checkout or browser input is read.
const {lstatSync}=require("node:fs");
const {isAbsolute,join,toNamespacedPath}=require("node:path");
const {parseArgs}=require("node:util");

module.exports=function browserCheck({capture=false,fanout=false}={}) {
  const options={};
  if(capture)options.screenshot={type:"string"};
  if(fanout)options["graph-only"]={type:"boolean"};
  const {values}=parseArgs({options});
  // Only launch the fixed file in the installer's working directory. The supplied
  // path is a cross-check, never a path for filesystem or process operations.
  const executable=join(process.cwd(),process.platform==="win32"?"projectatlas.exe":"projectatlas");
  const expected=process.env.PROJECTATLAS_NATIVE;
  if(!expected || !isAbsolute(expected) || toNamespacedPath(expected)!==toNamespacedPath(executable)
      || !lstatSync(executable,{throwIfNoEntry:false})?.isFile())
    throw Error("PROJECTATLAS_NATIVE must match the installed executable in the working directory");
  return {executable,screenshot:values.screenshot,graphOnly:values["graph-only"]};
};
