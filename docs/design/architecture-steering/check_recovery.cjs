const checkout=require("./checkout.cjs");
const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
// Delay real local replies across publication and liveness boundaries.
const {chromium}=require("playwright");
const {execFileSync}=require("node:child_process");
const {join}=require("node:path");
const {writeFileSync,rmSync}=require("node:fs");
const assert=require("node:assert/strict");

async function check(){
  const {executable:exe,screenshot}=require("./native.cjs")({capture:true});
  const cwd=checkout("atlas-races-");
  const opts={cwd,env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1"}};
  const write=(file,content)=>writeFileSync(join(cwd,file),content);
  const point=name=>write("entry.ts","import { step } from './"+name+"';\nexport function run(){step();}\n");
  let browser,server,release;
  try {
    for(const name of ["first","second","third","last"]) write(name+".ts","export function step(){}\n");
    point("first");
    execFileSync(exe,["init"],opts);
    server=startLocal(exe,["center"],opts);
    const url=await server.link(10000);
    browser=await chromium.launch();
    const page=await browser.newPage();
    page.setDefaultTimeout(7500);
    const errors=[];
    page.on("pageerror",error=>errors.push(error.message));
    let failures=0,hold,offline=false;
    const delay=op=>new Promise((resolve,reject)=>{
      const timer=setTimeout(()=>reject(Error("No held "+op)),7500);
      hold={op,ready:()=>{clearTimeout(timer);resolve();}};
    });
    await page.route("**/api",async route=>{
      const op=route.request().postDataJSON().op;
      if(offline && op==="workspace") return route.abort();
      if(failures && op==="graph") return route.fulfill({status:--failures?503:409,body:"Retry"});
      if(hold?.op!==op) return route.continue();
      const {ready}=hold;
      hold=null;
      const response=await route.fetch();
      assert.equal(response.status(),200);
      const gate=new Promise(resolve=>{release=resolve;});
      ready();
      await gate;
      await route.fulfill({response}).catch(()=>{});
    });
    await page.goto(url);
    const button=name=>page.getByRole("button",{name,exact:true});
    const edge=name=>page.locator(".node[title='"+name+".ts']");
    await page.locator("#health").filter({hasText:"Current"}).waitFor();
    const files=page.locator(".startingPoints .result");
    const entry=files.filter({hasText:"entry.ts"});
    await button("Architecture").click();
    await entry.waitFor();
    assert.equal(await files.count(),4);
    assert.equal(await page.locator(".entity").count(),0);
    const purpose="Start the selected processing step";
    execFileSync(exe,["purpose","set","entry.ts",purpose],opts);
    await entry.getByText(purpose,{exact:true}).waitFor();
    const snapshot=await page.locator("#health").getAttribute("title");
    write("contract.md","# Pipeline\nSee [entry](./entry.ts).\n");
    const guide=files.filter({hasText:"contract.md"});
    await guide.waitFor();
    assert.equal(await files.count(),5);
    assert.equal(await page.evaluate(async snapshot=>(await fetch("/api",{
      method:"POST",headers:{"Content-Type":"application/json",Authorization:"Bearer "+token},
      body:JSON.stringify({op:"starting_points",slot:0,snapshot})
    })).status,snapshot),409);
    await page.setViewportSize({width:400,height:820});
    await page.locator(".firstMap summary").click();
    await page.evaluate(()=>Object.defineProperty(navigator,"clipboard",{configurable:true,value:{
      writeText:async text=>{window.requestText=text;}
    }}));
    await button("Copy request").click();
    const handoff=await page.evaluate(()=>window.requestText);
    assert.match(handoff,/atlas architecture/);
    assert.ok(!handoff.includes(purpose) && !handoff.includes(cwd) && !handoff.includes("entry.ts"));
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    await page.setViewportSize({width:1280,height:720});
    await guide.click();
    await button("Inspect source").click();
    await page.getByRole("dialog").getByText(/# Pipeline/).waitFor();
    await page.keyboard.press("Escape");
    await button("← Architecture").click();
    write("atlas.architecture.json","{broken");
    await page.getByText("Invalid catalog",{exact:true}).waitFor();
    assert.equal(await page.getByText("No map yet",{exact:true}).count(),0);
    rmSync(join(cwd,"atlas.architecture.json"));
    await page.getByText("No map yet",{exact:true}).waitFor();
    await entry.waitFor();
    await button("Code & Docs Graph").click();
    await page.locator(".result").filter({hasText:"entry.ts"}).click();
    await edge("first").waitFor();
    failures=2;
    point("second");
    await page.locator("#status").filter({hasText:"retrying verification"}).waitFor();
    assert.ok(await edge("first").isVisible());
    assert.ok(await page.locator("#canvas").evaluate(node=>node.inert));
    await edge("second").waitFor();
    assert.equal(failures,0);
    for(const [op,next] of [["graph","third"],["slice","last"],["graph",null],["slice",null]]) {
      const held=delay(op);
      await button(op==="graph"?"Refresh":"Open file").click();
      await held;
      if(next) {
        point(next);
        await edge(next).waitFor();
      } else {
        offline=true;
        await page.locator("#health").filter({hasText:"Disconnected"}).waitFor();
      }
      release();
      await page.waitForTimeout(200);
      assert.equal(await page.locator("#source").isVisible(),false);
      if(!next) {
        assert.match(await page.locator("#status").innerText(),/Historical/);
        offline=false;
      }
      await edge(next || "last").waitFor();
      await page.locator("#status").filter({hasText:"Verified snapshot"}).waitFor();
    }
    await button("Open file").click();
    await page.getByRole("dialog").getByText(/from '.\/last'/).waitFor();
    await page.keyboard.press("Escape");
    await button("Map dependencies").click();
    const dependency=name=>page.locator(".targets .dependency").filter({hasText:name});
    await dependency("last.ts").waitFor();
    point("first");
    await dependency("first.ts").click();
    assert.equal(await dependency("last.ts").count(),0);
    await button("Inspect source").click();
    await page.getByRole("dialog").getByText(/function step/).waitFor();
    await page.keyboard.press("Escape");
    write("first.ts","export function step(){ return 7; }\n");
    await page.waitForFunction(()=>document.querySelector("#details h2")?.textContent==="first.ts");
    point("second");
    await dependency("second.ts").waitFor();
    await page.getByText("Selection unavailable",{exact:true}).waitFor();
    point("first");
    await dependency("first.ts").waitFor();
    await button("← Architecture").click();
    await page.locator("#surface .result").filter({hasText:"entry.ts"}).click();
    await dependency("first.ts").waitFor();
    if(screenshot) await page.screenshot({path:screenshot});
    await button("← Architecture").click();
    for(const file of ["first.ts","second.ts","third.ts","last.ts","entry.ts","contract.md"]) rmSync(join(cwd,file));
    await page.getByText("No indexed code or documents",{exact:true}).waitFor();
    assert.equal(await files.count(),0);
    assert.equal(await page.locator(".firstMap summary").count(),0);
    point("first");
    await entry.waitFor();
    assert.deepEqual(errors,[]);
    console.log("Verified automatic recovery from 503 and 409, delayed graph and source over publication and disconnect");
  } finally {
    release?.();
    await browser?.close();
    await server?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}
check().catch(error=>{console.error(error.message.slice(0,480));process.exitCode=1;});
