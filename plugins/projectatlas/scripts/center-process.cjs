"use strict";
// Keep the close notification from launch, even if a child dies during startup.
const {spawn}=require("node:child_process");
const {once}=require("node:events");
const {createInterface}=require("node:readline");

function startLocal(executable,args,options) {
  const child=spawn(executable,args,options);
  const closed=new Promise(resolve=>child.once("close",()=>resolve(true)));
  const running=()=>child.exitCode===null && child.signalCode===null;
  const stop=signal=>{if(running()) child.kill(signal);};
  // Deliver startup failures through the awaited protocol, including broken stdin.
  const failed=new Promise(resolve=>{
    child.once("error",resolve);
    child.stdin?.once("error",resolve);
  });
  async function wait(ms) {
    let timer;
    try {
      return await Promise.race([closed,new Promise(resolve=>{timer=setTimeout(()=>resolve(false),ms);})]);
    } finally {clearTimeout(timer);}
  }
  async function close() {
    stop("SIGTERM");
    if(await wait(1500))return;
    stop("SIGKILL");
    if(await wait(1500))return;
    for(const pipe of child.stdio)pipe?.destroy();
    child.unref();
    throw Error("Local process did not close");
  }
  async function link(ms=10000) {
    const lines=createInterface({input:child.stdout});
    try {
      const result=await Promise.race([once(lines,"line",{signal:AbortSignal.timeout(ms)}),failed,closed]);
      if(!Array.isArray(result) || !/^http:\/\/127\.0\.0\.1:\d+\/#[a-f0-9]{64}$/.test(result[0]))
        throw Error("Center did not provide a complete local link");
      return result[0];
    } finally {lines.close();}
  }
  return {stdin:child.stdin,stdout:child.stdout,stderr:child.stderr,close,link};
}
module.exports={startLocal};
