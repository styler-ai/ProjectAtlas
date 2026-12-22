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

// The browser process exiting does not imply Windows has released every
// profile file. Retry deletion of this test's private directory only. Keep
// the independent browser-exit deadline and fail on a persistent lock.
async function removeProfile(temp, remove=rmSync, pause=sleep) {
  for(let attempt=0;;attempt++) {
    try {
      remove(temp,{recursive:true,force:true});
      return;
    } catch(error) {
      if(attempt>=40 || !["EBUSY","ENOTEMPTY","EPERM","EACCES"].includes(error.code)) throw error;
      await pause(250);
    }
  }
}

async function checkProfileRelease() {
  const temp=mkdtempSync(join(tmpdir(),"atlas-profile-release-"));
  const busy=Object.assign(new Error("locked profile"),{code:"EBUSY"});
  try {
    let waits=0;
    const pause=async ms=>{assert.equal(ms,250);waits++;};
    await removeProfile(temp,(path,options)=>{
      assert.equal(path,temp);
      if(waits<7) throw busy;
      rmSync(path,options);
    },pause);
    assert.equal(waits,7);
    waits=0;
    await assert.rejects(removeProfile(temp,()=>{throw busy;},pause),busy);
    assert.equal(waits,40);
    await assert.rejects(removeProfile(temp,()=>{throw Error("unexpected");},pause),/unexpected/);
    assert.equal(waits,40);
  } finally { rmSync(temp,{recursive:true,force:true}); }
}

async function verify(stall=false) {
  const temp=mkdtempSync(join(tmpdir(),"atlas-browser-exit-"));
  // A cold Windows runner took over 12 seconds to launch and create a page.
  // Startup and the five-second post-kill exit check have separate clocks.
  const readyMs=windows?25000:10000;
  const driver=spawn(process.execPath,["-e",stall?"setInterval(()=>{},1000)":`
    (async()=>{
      const phase=name=>console.error("Chromium startup",Math.round(performance.now())+"ms",name);
      phase("loading Playwright");
      const {chromium}=require("playwright");
      phase("launching");
      const browser=await chromium.launch({timeout:${windows?15000:8000}});
      setTimeout(()=>browser.close(),Math.max(1,${readyMs+2000}-performance.now()));
      // Finish Chromium startup before killing the driver. On Windows the
      // browser can otherwise die while its network process is still suspended.
      phase("creating page");
      const page=await browser.newPage();
      phase("opening blank page");
      await page.goto("about:blank");
      phase("identifying process");
      const session=await browser.newBrowserCDPSession();
      const {processInfo}=await session.send("SystemInfo.getProcessInfo");
      console.log(processInfo.find(row=>row.type==="browser").id);
    })().catch(error=>{console.error(error.message);process.exitCode=1;});
  `],{cwd:__dirname,stdio:["ignore","pipe","inherit"],
    env:{...process.env,TMPDIR:temp,TEMP:temp,TMP:temp}});
  const exit=once(driver,"exit");
  // This guard is independent of the driver, including before launch returns.
  const deadline=setTimeout(()=>driver.kill("SIGKILL"),stall?500:readyMs+5000);
  const lines=createInterface({input:driver.stdout});
  let browser;
  try {
    const pid=Number(await Promise.race([
      once(lines,"line",{signal:AbortSignal.timeout(stall?200:readyMs)}).then(([line])=>line),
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
  } catch(error) {
    if(!stall && error.name==="AbortError")throw Error("Chromium did not report a ready process within "+readyMs+" ms",{cause:error});
    throw error;
  } finally {
    lines.close();
    try {
      if(browser) cleanup(browser);
    } finally {
      // Before validation let the driver close its own browser on the timer.
      try {await exit;} finally {clearTimeout(deadline);}
      await removeProfile(temp);
    }
  }
}

async function check() {
  await checkProfileRelease();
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
