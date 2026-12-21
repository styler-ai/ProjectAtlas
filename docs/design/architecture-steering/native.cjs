"use strict";
// The installer chooses the runtime before any checkout or browser input is read.
const {lstatSync,realpathSync}=require("node:fs");
const {basename,isAbsolute}=require("node:path");
const {parseArgs}=require("node:util");

module.exports=function browserCheck({capture=false,fanout=false}={}) {
  const options={};
  if(capture)options.screenshot={type:"string"};
  if(fanout)options["graph-only"]={type:"boolean"};
  const {values}=parseArgs({options});
  const selected=process.env.PROJECTATLAS_NATIVE;
  const name=process.platform==="win32"?"projectatlas.exe":"projectatlas";
  if(!selected || !isAbsolute(selected) || basename(selected)!==name || !lstatSync(selected).isFile())
    throw Error("Set PROJECTATLAS_NATIVE to the absolute path of the installed projectatlas executable");
  return {executable:realpathSync(selected),screenshot:values.screenshot,graphOnly:values["graph-only"]};
};
