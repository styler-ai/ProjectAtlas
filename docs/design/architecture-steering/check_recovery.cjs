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
    execFileSync("git",["init","-q"],opts);
    write(".git/info/exclude",".projectatlas/\n");
    execFileSync("git",["config","core.autocrlf","false"],opts);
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
    let failures=0,hold,offline=false,reconciling=false;
    const initialGraphs=[],networks=[];
    const delay=op=>new Promise((resolve,reject)=>{
      const timer=setTimeout(()=>reject(Error("No held "+op)),7500);
      hold={op,ready:()=>{clearTimeout(timer);resolve();}};
    });
    await page.route("**/api",async route=>{
      const op=route.request().postDataJSON().op;
      if(op==="graph" && initialGraphs.length<2) initialGraphs.push(route.request().postDataJSON());
      if(op==="network") networks.push(route.request().postDataJSON());
      if(offline && op==="workspace") return route.abort();
      if(reconciling && op==="workspace") return route.fulfill({json:{heldMs:0,graphOnly:false,
        checkouts:[{alias:"main",status:"Reconciling"}]}});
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
    assert.equal(await page.getByText("No architecture diagram yet",{exact:true}).count(),0);
    rmSync(join(cwd,"atlas.architecture.json"));
    await page.getByText("No architecture diagram yet",{exact:true}).waitFor();
    await entry.waitFor();
    await button("Code & Docs Graph").click();
    await page.locator(".networkPlot").waitFor();
    await button("Find").click();
    // A verification hint can arrive between selection and the first graph.
    // A fresh read at the same revision must still honor that selection.
    const health=page.locator("#health");
    const prior=await health.getAttribute("title");
    initialGraphs.length=0;
    const obsolete=delay("graph");
    await page.locator(".result").filter({hasText:"entry.ts"}).click();
    await obsolete;
    write("contract.md","# Pipeline updated\n");
    await page.waitForFunction(old=>{
      const health=document.querySelector("#health");
      return health.textContent==="Current" && health.title!==old;
    },prior);
    release();
    await page.locator("#canvas .result").filter({hasText:"entry.ts"}).waitFor();
    assert.equal(initialGraphs.length,1,"replayed an interrupted choice against a new publication");
    for(const [op,requests,target,view] of [
      ["network",networks,button("Network"),page.locator(".networkPlot")],
      ["graph",initialGraphs,page.locator(".result").filter({hasText:"entry.ts"}),edge("first")]
    ]) {
      requests.length=0;
      const pending=delay(op);
      await target.click();
      await pending;
      const selected=await health.getAttribute("title");
      reconciling=true;
      await health.filter({hasText:"Reconciling"}).waitFor();
      assert.ok(await page.locator("#canvas").evaluate(node=>node.inert));
      release();
      reconciling=false;
      await view.waitFor();
      assert.equal(await health.getAttribute("title"),selected);
      assert.equal(requests.length,2);
      assert.deepEqual(requests[1],requests[0]);
      if(op==="network") await button("← Back").click();
    }
    assert.ok(await button("← Back").isEnabled());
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
    // A Git fixture exercises source availability without switching the surrounding checkout.
    const git=(...args)=>execFileSync("git",args,{...opts,timeout:15000,encoding:"utf8"}).trim();
    const cli=(args,data)=>JSON.parse(execFileSync(exe,["--format","json",...args],
      {...opts,input:JSON.stringify(data),timeout:30000,encoding:"utf8"}));
    git("add","--","entry.ts");
    git("-c","user.name=Atlas test","-c","user.email=atlas@example.invalid","-c","commit.gpgSign=false",
      "commit","-qm","Record initial entry");
    const branch=git("branch","--show-current"),commit=git("rev-parse","HEAD");
    const target={project_instance:cli(["memory","status"]).project_instance,agent_instance:"reader",assignment:"1-entry"};
    const assigned=cli(["memory","update","--input","-"],{scope:"assignment",target,expected_revision:"0",
      change:{action:"admit",terms:{outcome:"Trace entry",completion:"Describe one component"}}});
    const reviewer={target,assignment_revision:assigned.revision};
    const propose=(title,request_id)=>{
      const scope={title,boundary:{kind:"component"},evidence:[{path:"entry.ts",role:"implementation"}]};
      const {project_instance,subject,revision,evidence_revision}=cli(["architecture","inspect","entry","--scope","-"],scope);
      return cli(["architecture","update","--input","-"],{reviewer,request:{project_instance,subject,
        expected_revision:revision,evidence_revision,request_id,change:{action:"propose",scope}}});
    };
    const initial=propose("Pipeline entry","entry-start");
    const at=()=>cli(["architecture","history","--at",initial.revision]);
    assert.equal(at().event.origin.checkout.branch,branch);
    assert.equal(at().event.origin.checkout.commit,commit);
    assert.equal(at().event.origin.checkout.dirty,false);
    assert.equal(at().event.evidence,"indexed");
    const entity=page.locator('.entity[data-key="entry"]');
    await entity.click();
    const zoom=await page.locator(".magnification").textContent();
    await button("History").click();
    const dialog=page.getByRole("dialog",{name:"Architecture history"});
    await dialog.locator(".checkoutStamp").filter({hasText:branch}).waitFor();
    git("switch","-qc","codex/replay-source");
    point("second");
    await dialog.locator(".recorded p").filter({hasText:"Evidence changed"}).waitFor();
    assert.equal(at().entries[0].evidence,"changed");
    const pendingHistory=delay("reviewHistory");
    await dialog.locator("[data-revision]").first().click();
    await pendingHistory;
    const latest=propose("Updated pipeline","entry-next");
    await dialog.getByText("Checkout context changed",{exact:true}).waitFor();
    release();
    // The remaining CLI checks block Node. Let Chromium renew the live
    // session directly once the last delayed response has been released.
    await page.unroute("**/api");
    await dialog.locator(".recorded h3").filter({hasText:"Pipeline entry"}).waitFor();
    const history=()=>cli(["architecture","history"]);
    const updated=history();
    const record=updated.entries[0];
    assert.equal(record.origin.checkout.branch,"codex/replay-source");
    assert.ok(record.origin.checkout.dirty);
    assert.deepEqual(updated.segments,[latest.revision]);
    const seek=dialog.getByRole("slider",{name:"Revision on this page"});
    assert.equal(await seek.getAttribute("aria-valuetext"),"Revision "+initial.revision);
    await button("Play page").click();
    await dialog.locator(".recorded h3").filter({hasText:"Updated pipeline"}).waitFor();
    await dialog.locator(".checkoutStamp").filter({hasText:"codex/replay-source"}).waitFor();
    await seek.press("Home");
    await dialog.locator(".recorded h3").filter({hasText:"Pipeline entry"}).waitFor();
    rmSync(join(cwd,"entry.ts"));
    await dialog.locator(".recorded p").filter({hasText:"Evidence missing"}).waitFor();
    const absent=at().event;
    assert.equal(absent.evidence,"missing");
    assert.equal(absent.title,"Pipeline entry");
    git("switch","-q",branch);
    point("first");
    // Confirm the live observer restored the file before starting a second publisher.
    await dialog.locator(".recorded p").filter({hasText:"Evidence matches this index"}).waitFor();
    cli(["scan","."]);
    assert.equal(at().event.evidence,"indexed");
    const policy=["architecture","compact","--max-bytes","0"];
    const plan=cli(policy);
    assert.equal(plan.through,initial.revision);
    assert.ok(plan.bytes>0);
    assert.equal(at().event.evidence,"indexed");
    cli([...policy,"--apply","--preview-token",plan.preview_token]);
    await dialog.locator(".recorded p").filter({hasText:"Source metadata removed"}).waitFor();
    const pruned=at(), retained=history();
    assert.equal(pruned.event.evidence,"pruned");
    assert.equal(pruned.entries[0].title,"Pipeline entry");
    assert.equal(retained.entries[0].revision,latest.revision);
    assert.equal(retained.gap,false);
    assert.deepEqual(retained.segments,[]);
    assert.equal(await dialog.getByText("Checkout context changed",{exact:true}).count(),0);
    await button("Return to Live").click();
    await entity.filter({hasText:"Updated pipeline"}).waitFor();
    assert.equal(await entity.getAttribute("aria-pressed"),"true");
    assert.equal(await page.locator(".magnification").textContent(),zoom);
    console.log("Verified branch switch, missing source, restored index, explicit compaction and Return to Live");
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
