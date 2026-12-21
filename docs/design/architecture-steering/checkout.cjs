const {execFileSync}=require("node:child_process");
const {existsSync,mkdtempSync,realpathSync}=require("node:fs");
const {tmpdir}=require("node:os");
const {dirname,join}=require("node:path");

// Atlas selects the enclosing worktree from a subdirectory. A project-local
// temporary directory needs its own boundary before even the first init.
module.exports=function checkout(prefix) {
  const root=mkdtempSync(join(tmpdir(),prefix));
  for(let parent=realpathSync(tmpdir());;parent=dirname(parent)){
    if(existsSync(join(parent,".git"))){
      execFileSync("git",["init","-q"],{cwd:root});
      break;
    }
    if(parent===dirname(parent)) break;
  }
  return root;
};
