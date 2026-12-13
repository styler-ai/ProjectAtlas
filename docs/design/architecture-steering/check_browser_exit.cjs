"use strict";
// Playwright starts Chromium in a separate Unix process group. Exercise the
// actual driver pipe and keep an independent cleanup path for a failed check.
const {execFileSync,spawn}=require("node:child_process");
const {once}=require("node:events");
const {setTimeout:sleep}=require("node:timers/promises");
const {createInterface}=require("node:readline");
const {mkdtempSync,rmSync}=require("node:fs");
const {tmpdir}=require("node:os");
const {join}=require("node:path");
const assert=require("node:assert/strict");
const windows=process.platform==="win32";

function alive(pid) {
  try { process.kill(pid,0); return true; }
  catch(error) { if(error.code==="ESRCH") return false; throw error; }
}

function cleanup(pid) {
  if(!alive(pid)) return;
  try {
    if(windows) {
      // The enclosing Rust installer job also closes on all exit paths.
      execFileSync(join(process.env.SystemRoot,"System32","taskkill.exe"),
        ["/PID",String(pid),"/T","/F"],{timeout:5000,windowsHide:true});
    } else {
      process.kill(-pid,"SIGKILL");
    }
  } catch(error) {
    if(alive(pid)) throw error;
  }
}

async function verify(stall=false) {
  const temp=mkdtempSync(join(tmpdir(),"atlas-browser-exit-"));
  const driver=spawn(process.execPath,["-e",stall?"setInterval(()=>{},1000)":`
    (async()=>{
      const browser=await require("playwright").chromium.launch({timeout:8000});
      setTimeout(()=>browser.close(),12000);
      const session=await browser.newBrowserCDPSession();
      const {processInfo}=await session.send("SystemInfo.getProcessInfo");
      console.log(processInfo.find(row=>row.type==="browser").id);
    })().catch(error=>{console.error(error.message);process.exitCode=1;});
  `],{cwd:__dirname,stdio:["ignore","pipe","inherit"],
    env:{...process.env,TMPDIR:temp,TEMP:temp,TMP:temp}});
  const exit=once(driver,"exit");
  // This guard is independent of the driver, including before launch returns.
  const deadline=setTimeout(()=>driver.kill("SIGKILL"),stall?500:15000);
  const lines=createInterface({input:driver.stdout});
  let browser;
  try {
    const pid=Number(await Promise.race([
      once(lines,"line",{signal:AbortSignal.timeout(stall?200:10000)}).then(([line])=>line),
      exit.then(()=>NaN)
    ]));
    assert.ok(Number.isSafeInteger(pid)&&pid>1&&alive(pid),"missing Chromium process");
    if(!windows) {
      const identity=execFileSync("ps",["-p",String(pid),"-o","ppid=","-o","pgid="],
        {encoding:"utf8",timeout:2000}).trim().split(/\s+/).map(Number);
      assert.deepEqual(identity,[driver.pid,pid]);
    }
    browser=pid;
    assert.ok(driver.kill("SIGKILL"));
    await exit;
    for(let i=0;i<100;i++){
      if(!alive(pid)){browser=undefined;return;}
      await sleep(50);
    }
    throw Error("Chromium survived loss of its Playwright driver");
  } finally {
    lines.close();
    try {
      if(browser) cleanup(browser);
    } finally {
      // Before validation let the driver close its own browser on the timer.
      try {await exit;} finally {clearTimeout(deadline);}
      rmSync(temp,{recursive:true,force:true,maxRetries:5});
    }
  }
}

async function check() {
  // A deliberately surviving stand-in exercises the failure cleanup itself.
  const stuck=spawn(process.execPath,["-e","setTimeout(()=>{},10000)"],
    {detached:!windows,stdio:"ignore"});
  const exit=once(stuck,"exit");
  await once(stuck,"spawn");
  cleanup(stuck.pid);
  await exit;
  assert.ok(!alive(stuck.pid));
  await assert.rejects(verify(true),{name:"AbortError"});
  await verify();
}
check().then(()=>console.log("Verified Chromium exit after abrupt driver loss")).catch(error=>{
  console.error(error.message);process.exitCode=1;
});
