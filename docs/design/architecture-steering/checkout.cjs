const {execFileSync}=require("node:child_process");
const {existsSync,mkdirSync,mkdtempSync,realpathSync}=require("node:fs");
const {tmpdir}=require("node:os");
const {dirname,join}=require("node:path");

// Atlas selects the enclosing worktree from a subdirectory. A project-local
// temporary directory needs its own boundary before even the first init.
module.exports=function checkout(prefix) {
  // Windows reports unrelated activity in TEMP as changes to a watched ancestor.
  const base=process.platform==="win32"?join(__dirname,"../../../.tmp"):tmpdir();
  mkdirSync(base,{recursive:true});
  const root=mkdtempSync(join(base,prefix));
  for(let parent=realpathSync(base);;parent=dirname(parent)){
    if(existsSync(join(parent,".git"))){
      execFileSync("git",["init","-q"],{cwd:root});
      break;
    }
    if(parent===dirname(parent)) break;
  }
  return root;
};

// An earlier Current badge can predate the operation that woke the observer.
module.exports.currentModel=(tab,model)=>tab.waitForRequest(async request=>{
  if(!request.url().endsWith("/api") || request.postDataJSON().op!=="workspace")return false;
  const response=await request.response();
  if(!response?.ok())return false;
  const current=(await response.json()).checkouts[0];
  return current.status==="Current" && current.model===model;
});
