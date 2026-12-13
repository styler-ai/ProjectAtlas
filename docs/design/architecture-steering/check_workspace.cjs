const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
// Exercise live source, assignment privacy and lifecycle on an isolated native checkout.
const { chromium } = require("playwright");
const { execFileSync } = require("node:child_process");
const { mkdtempSync, writeFileSync, renameSync, rmSync, copyFileSync, existsSync, readFileSync } = require("node:fs");
const { tmpdir } = require("node:os");
const { join, resolve } = require("node:path");
const assert = require("node:assert/strict");

async function check() {
  const executable=resolve(process.argv[2]);
  const cwd=mkdtempSync(join(tmpdir(),"atlas-live-"));
  const options={cwd,env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1"}};
  const cli=(args,data)=>JSON.parse(execFileSync(executable,["--format","json",...args],
    {...options,input:JSON.stringify(data)}));
  const update=data=>cli(["memory","update","--input","-"],data);
  const write=(path,data)=>writeFileSync(join(cwd,path),data);
  const model={version:1,root_view:"system",views:[{id:"system",title:"Reader system",kind:"system",
    elements:[{id:"reader",label:"Reader",source:{path:"reader.ts",symbol:"read",kind:"function"}}],edges:[]}]};
  model.views[0].explanation={purpose:"Orient the operator",responsibility:"Read saved files",
    decision:"Share the observer",specification:"spec.md",github:{repository:"example/reader",commit:"a".repeat(40)}};
  model.views.push({id:"flow",title:"Reader flow",kind:"flow",elements:[
    {...model.views[0].elements[0],id:"call",label:"Read a file"}],edges:[]});
  model.views[0].elements.push({id:"next",label:"Next",source:{path:"next.ts",symbol:"next",kind:"function"}});
  const catalog=()=>write("atlas.architecture.json",JSON.stringify(model));
  const initial="export function read() { return 'ready'; }\n";
  let browser,server;
  try {
    write("spec.md","# Local specification\n");
    write("reader.ts",initial);
    write("next.ts","export function next() {}\n");
    catalog();
    cli(["init"]);
    const state=cli(["memory","status"]);
    const target={project_instance:state.project_instance,agent_instance:"storage-worker",assignment:"1-storage-review"};
    const assignment=update({scope:"assignment",target,expected_revision:"0",change:{action:"admit",
      terms:{outcome:"Review",completion:"Done",constraints:"private-canary",scope:[{kind:"file",path:"reader.ts"}]}}});
    update({scope:"checkpoint",target,expected_revision:"0",assignment_revision:assignment.revision,
      change:{action:"replace",checkpoint:{progress:"private-canary",next_action:"Return"},
        handoff:{summary:"Shared checkpoint"}}});
    const lead={...target,agent_instance:"lead",assignment:"3-lead"};
    const parent=update({scope:"assignment",target:lead,expected_revision:"0",change:{action:"admit",
      terms:{outcome:"Manage",completion:"Done"}}});
    assert.equal(parent.status,"changed");
    const database=join(cwd,".projectatlas","projectatlas.db");
    const backup=join(cwd,".projectatlas","before.db");
    copyFileSync(database,backup);
    const key=require("node:crypto").randomBytes(32);
    server=startLocal(executable,["center","--host-stdin"],options);
    server.stdin.end(key);
    const url=await server.link(10000);
    const endpoint=new URL("/host",url);
    const admin=key.toString("hex");
    async function send(credential,input,expected=200) {
      const result=await fetch(endpoint,{method:"POST",headers:{"Content-Type":"application/json",
        Authorization:"Bearer "+credential},body:JSON.stringify(input)});
      assert.equal(result.status,expected,input.op+" "+(input.action||"")+" "+result.status+" "+(result.ok?"":await result.text()));
      if(result.ok) return await result.json();
    }
    const worker=await send(admin,{op:"admit",target,revision:assignment.revision});
    const manager=await send(admin,{op:"admit",target:lead,revision:parent.revision});
    const activity=(who,sequence,current)=>({op:"activity",session:who.session,event:{sequence,
      status:"active",current,open:["Review source","Publish results"],file:"reader.ts",symbol:"read"}});
    await send(worker.recipient,activity(manager,1,"Impersonation"),403);
    await send(worker.recipient,activity(worker,1,"Check the reader"));
    await send(worker.recipient,activity(worker,1,"Replay"),403);
    await send(admin,activity(manager,1,"Review results"));
    browser=await chromium.launch();
    let opened=false, errors=[];
    const tabs=[];
    for(const width of [1440,1080]) {
      const page=await browser.newPage({viewport:{width,height:900},reducedMotion:"reduce"});
      tabs.push(page);
      page.setDefaultTimeout(7500);
      page.on("pageerror",error=>errors.push(error.message));
      page.on("response",async response=>{
        if(!response.url().endsWith("/api")) return;
        const requested=opened;
        const body=await response.text().catch(()=>"");
        if(body.includes(worker.recipient) || body.includes(admin) || body.includes("private-canary") || (!requested && body.includes("Shared checkpoint"))) errors.push("Projection leaked content");
      });
      await page.goto(url);
      const button=name=>page.getByRole("button",{name,exact:true});
      await page.locator("button.agentRow").filter({hasText:"storage-worker"}).click();
      if (!opened) {
        opened=true;
        await button("Show published handoff").click();
        await page.getByText(/Shared checkpoint/).waitFor();
      }
      await button("Show in architecture ↗").click();
      await button("Follow agent").click();
      await page.locator(".entity.activity").filter({hasText:"2 active"}).waitFor();
      await page.getByText("Verified declaration",{exact:true}).waitFor();
      const scale=()=>page.locator(".diagram").evaluate(node=>Number(node.style.zoom));
      const initialScale=await scale();
      await button("+").click();
      assert.ok(await scale()>initialScale);
      await button("−").click();
      assert.ok(Math.abs(await scale()-initialScale)<.001);
      await button("+").click();
    }
    // A heartbeat must not rewrite unchanged status or age text on either tab.
    await Promise.all(tabs.map(async page=>{
      await page.evaluate(()=>{
        window.duplicateLabels=[];
        window.labelObserver=new MutationObserver(records=>{
          for(const {target,removedNodes,addedNodes} of records) {
            if(target.matches("#health,time[data-at]") && removedNodes.length===1 && addedNodes.length===1 &&
                removedNodes[0].textContent===addedNodes[0].textContent) window.duplicateLabels.push(target.tagName);
          }
        });
        window.labelObserver.observe(document.body,{subtree:true,childList:true});
      });
      for(let i=0;i<3;i++) await page.waitForResponse(r=>r.url().endsWith("/api") &&
        r.request().postDataJSON().op==="workspace" && r.ok());
      assert.deepEqual(await page.evaluate(()=>{
        window.labelObserver.disconnect();
        return window.duplicateLabels;
      }),[]);
    }));
    const waitFor=async text=>Promise.all(tabs.map(page=>page.getByText(text,{exact:true}).waitFor()));
    // Two views of the same agent. Only the opted-in view changes selection.
    await tabs[0].getByRole("button",{name:"Following",exact:true}).click();
    // Playwright keeps ordinary test tabs foregrounded. Drive the visibility
    // events explicitly and leave the other tab subscribed to the same host.
    const visibility=(tab,hidden)=>tab.evaluate(value=>{
      if(value) Object.defineProperty(document,"hidden",{value:true,configurable:true});
      else delete document.hidden;
      document.dispatchEvent(new Event("visibilitychange"));
    },hidden);
    const paused=tabs[1];
    let renewals=0;
    const countRenewals=req=>{
      if(req.url().endsWith("/api") && req.postDataJSON().op==="workspace") renewals++;
    };
    await visibility(paused,true);
    paused.on("request",countRenewals);
    assert.equal(await paused.locator(".entity.activity").count(),0);
    const move=activity(worker,2,"Inspect next");
    Object.assign(move.event,{file:"next.ts",symbol:"next"});
    await send(worker.recipient,move);
    await tabs[0].locator(".entity.activity[data-key=next]").waitFor();
    await tabs[0].waitForResponse(r=>r.url().endsWith("/api") &&
      r.request().postDataJSON().op==="workspace" && r.ok());
    paused.off("request",countRenewals);
    assert.equal(renewals,0,"hidden view renewed its lease");
    assert.equal(await paused.locator(".entity.activity").count(),0);
    assert.match(await paused.locator("#health").innerText(),/Historical/);
    await visibility(paused,false);
    for(const tab of tabs) {
      await tab.locator(".entity.activity[data-key=next]").filter({hasText:"storage-worker"}).waitFor();
      await tab.locator(".entity.activity[data-key=reader]").filter({hasText:"1 active"}).waitFor();
    }
    await tabs[1].locator('.entity[data-key=next][aria-pressed=true]').waitFor();
    assert.equal(await tabs[0].locator(".entity[data-key=reader]").getAttribute("aria-pressed"),"true");
    await tabs[0].getByRole("button",{name:"Find in diagram"}).click();
    const search=tabs[0].getByLabel("Search diagram");
    await search.fill("reader.ts");
    await send(worker.recipient,activity(worker,3,"Check the updated task"));
    await Promise.all(tabs.map(page=>page.locator("#tools").filter({hasText:"Check the updated task"}).waitFor()));
    for(const tab of tabs) await tab.locator(".entity.activity[data-key=reader]").filter({hasText:"2 active"}).waitFor();
    await tabs[1].locator('.entity[data-key=reader][aria-pressed=true]').waitFor();
    assert.equal(await search.inputValue(),"reader.ts");
    await search.press("Escape");
    await search.waitFor({state:"hidden"});
    const page=tabs[0];
    const button=name=>page.getByRole("button",{name,exact:true});
    await page.locator(".lane").filter({hasText:"lead"}).click();
    await page.locator("#tools").filter({hasText:"Review results"}).waitFor();
    await page.locator(".lane").filter({hasText:"storage-worker"}).click();
    await button("Follow agent").click();
    await button("Flow").click();
    await page.locator("#details h2").filter({hasText:"Read a file"}).waitFor();
    await button("← Back").click();
    await page.locator("#details h2").filter({hasText:"Reader"}).waitFor();
    await button("About this view").click();
    await page.getByText("Share the observer",{exact:true}).waitFor();
    assert.equal(await page.locator("#details a").getAttribute("href"),"https://github.com/example/reader/commit/"+"a".repeat(40));
    await button("Open specification ↗").click();
    await page.getByRole("dialog").getByText(/Local specification/).waitFor();
    await page.keyboard.press("Escape");
    await button("Follow agent").click();
    const permission=await send(admin,{op:"steering"});
    await button("Preview direction").click();
    await page.getByLabel("Instruction").fill("Check this exact declaration");
    await page.getByLabel("Steering key").fill(permission.key);
    // Keep the workstation clipboard untouched, including the denied-write path.
    await page.evaluate(()=>Object.defineProperty(navigator,"clipboard",{value:{
      async writeText(text) {
        if(!window.allowCopy) throw Error("Clipboard unavailable");
        window.copied=text;
      }
    }}));
    await button("Copy handoff").click();
    const fallback=page.locator("dialog.direction textarea").nth(1);
    const handoff=await fallback.inputValue();
    assert.ok(handoff.includes("storage-worker") && handoff.endsWith("Check this exact declaration"));
    assert.ok(!handoff.includes(permission.key));
    await page.evaluate(()=>{window.allowCopy=true;});
    await button("Copy handoff").click();
    await button("Copied").waitFor();
    assert.equal(await page.evaluate(()=>window.copied),handoff);
    await button("Review draft").click();
    await page.getByText("Drafted",{exact:true}).waitFor();
    const receipt=page.waitForResponse(r=>r.url().endsWith("/api") &&
      r.request().postDataJSON().action==="status" && r.ok());
    await button("Check receipt").click();
    assert.equal((await (await receipt).json()).state,"Drafted");
    let repeated=false;
    await page.route("**/api",async route=>{
      const data=route.request().postDataJSON();
      if(data.op!=="direction" || data.action!=="send") return route.continue();
      const first=await route.fetch();
      const again=await route.fetch();
      const changed=await route.fetch({postData:JSON.stringify({...data,draft:{...data.draft,text:"Different direction"}})});
      const a=await first.json(), b=await again.json();
      repeated=a.state==="Queued" && a.id===b.id && b.state==="Queued" && changed.status()===409;
      await route.fulfill({response:first});
    });
    await button("Send direction").click();
    await page.getByText("Queued",{exact:true}).waitFor();
    assert.ok(repeated);
    const claim={op:"inbox",action:"claim",session:worker.session};
    await send(manager.recipient,claim,403);
    const first=await send(worker.recipient,claim);
    assert.equal(first.draft.text,"Check this exact declaration");
    assert.equal((await send(worker.recipient,claim)).id,first.id);
    await page.getByText("Claimed · delivery unconfirmed",{exact:true}).waitFor();
    // A real recipient may edit the selected declaration before confirming receipt.
    write("reader.ts",initial.replace("read()","intermediate()"));
    await Promise.all(tabs.map(tab=>tab.locator("#details").getByText("Unresolved symbol",{exact:true}).waitFor()));
    const concurrent=await Promise.all(Array.from({length:4},()=>send(worker.recipient,claim)));
    assert.ok(concurrent.every(x=>x.id===first.id));
    await send(manager.recipient,{...claim,action:"ack",id:first.id},403);
    await send(worker.recipient,{...claim,action:"receipt",id:first.id});
    await page.getByText("Delivered",{exact:true}).waitFor();
    await send(worker.recipient,{...claim,action:"ack",id:first.id});
    await page.getByText("Acknowledged",{exact:true}).waitFor();
    await button("Close").click();
    write("reader.ts",initial);
    await waitFor("Verified declaration");
    const zoom=await tabs[0].locator(".diagram").evaluate(node=>node.style.zoom);
    write("reader.ts",initial.replace("read()","renamed()"));
    await waitFor("Unresolved symbol");
    await waitFor("Follow paused");
    assert.equal(await tabs[0].locator(".entity.activity").count(),0);
    write("reader.ts",initial);
    await waitFor("Verified declaration");
    await waitFor("Following");
    model.views[0].elements[0].label="Restored";
    catalog();
    await Promise.all(tabs.map(page=>page.locator(".entity").filter({hasText:"Restored"}).waitFor()));
    assert.equal(await tabs[0].locator(".diagram").evaluate(node=>node.style.zoom),zoom);
    await tabs[0].getByText(/^Inspect source/).click();
    await tabs[0].getByRole("dialog").getByText(/function read/).waitFor();
    await tabs[0].keyboard.press("Escape");
    await tabs[0].getByText("Open code and docs ↗").click();
    await tabs[0].locator("#options").waitFor();
    await button("Map dependencies").click();
    await page.locator(".dependencies .activeAgents").filter({hasText:"storage-worker"}).waitFor();
    write("reader.ts",initial+"export class Reader { read() { return 1; } }\nexport class Other { read() { return 2; } }\n");
    await page.getByText("Agent focus not verified",{exact:true}).waitFor();
    assert.equal(await page.locator(".dependencies .activeAgents").count(),0);
    await tabs[1].getByText("Follow paused",{exact:true}).waitFor();
    await tabs[1].getByText("Verified declaration",{exact:true}).waitFor();
    write("reader.ts",initial);
    await page.locator(".dependencies .activeAgents").first().waitFor();
    await button("Open code and docs ↗").click();
    await page.getByLabel("Exact symbol").fill("");
    await page.getByLabel("Relation").selectOption("imports");
    await button("Apply").click();
    await page.locator("#summary").filter({hasText:"0 edges"}).waitFor();
    write("reader.ts","import { next } from './next';\n"+initial);
    await page.locator(".node[title='next.ts']").waitFor();
    assert.equal(await page.getByLabel("Relation").inputValue(),"imports");
    // Keep an analysis open across two automatic publications. A file that
    // left the group must not remain selectable, even without a new task.
    await button("Find communities").click();
    const connected=page.locator("#canvas .result").filter({hasText:"next.ts"});
    await connected.waitFor();
    write("reader.ts",initial);
    await page.locator("#canvas .result").filter({hasText:"reader.ts"}).waitFor();
    await connected.waitFor({state:"detached"});
    await page.locator("#canvas .result").filter({hasText:"reader.ts"}).waitFor();
    assert.equal(await connected.count(),0);
    write("reader.ts","import { next } from './next';\n"+initial);
    await connected.waitFor();
    await page.locator("#canvas .result").filter({hasText:"reader.ts"}).click();
    await page.locator(".node[title='next.ts']").waitFor();
    await button("Map dependencies").click();
    await page.locator(".targets .dependency").filter({hasText:"next.ts"}).click();
    await send(admin,activity(manager,2,"Review source map"));
    await page.locator(".lane").filter({hasText:"Review source map"}).waitFor();
    assert.equal(await page.locator("#details h2").textContent(),"next.ts");
    await button("Open code and docs ↗").click();
    await page.locator(".node.focus[title='next.ts']").waitFor();
    // A changed ignore policy must withdraw the open source and the
    // search result. Restoring it should revive that same search.
    await button("Open file").click();
    const source=page.locator("#source[open] pre");
    await source.filter({hasText:"function next"}).waitFor();
    const ignore=join(cwd,".gitignore");
    const prior=existsSync(ignore)?readFileSync(ignore,"utf8"):null;
    write(".gitignore",(prior??"")+"\nnext.ts\n");
    await source.waitFor({state:"detached"});
    // Policy changes require full verification by the refresh owner.
    // The viewer must stay historical until that publication arrives.
    const historical=page.locator("#health").filter({hasText:/Refresh required.*Historical/});
    await historical.waitFor();
    assert.ok(await page.locator("#canvas").evaluate(node=>node.inert));
    cli(["watch","--once"]);
    await page.locator("#health").filter({hasText:"Current"}).waitFor();
    await page.getByLabel("File or purpose").fill("next.ts");
    await button("Find").click();
    // Ranked search can still return reader.ts for the shared extension.
    const matches=page.locator("#canvas .result");
    await matches.filter({hasText:"reader.ts"}).waitFor();
    assert.equal(await matches.filter({hasText:"next.ts"}).count(),0);
    if(prior===null) rmSync(ignore);
    else write(".gitignore",prior);
    await historical.waitFor();
    cli(["watch","--once"]);
    await matches.filter({hasText:"next.ts"}).waitFor();
    assert.equal(await page.getByLabel("File or purpose").inputValue(),"next.ts");
    assert.equal(await source.count(),0);
    await tabs[0].getByRole("button",{name:"Token Savings",exact:true}).click();
    await tabs[0].locator(".metric").first().click();
    await tabs[0].getByText("Unavailable by agent").waitFor();
    await page.getByLabel("Time range").selectOption("day");
    await page.getByText("No retained periods for this scope.").waitFor();
    await visibility(page,true);
    const tokenRefresh=page.waitForResponse(r=>r.url().endsWith("/api") &&
      r.request().postDataJSON().op==="tokens" && r.request().postDataJSON().range==="day" && r.ok(),{timeout:3000});
    await visibility(page,false);
    await tokenRefresh;
    assert.equal(await page.getByLabel("Time range").inputValue(),"day");
    const env={...options.env};
    delete env.PROJECTATLAS_NO_TELEMETRY;
    execFileSync(executable,["summary","reader.ts"],{cwd,env});
    await page.locator(".metric").first().click();
    await page.getByText("Estimated baseline",{exact:true}).waitFor();
    await button("Repository · last sync").click();
    await page.getByText("Retained repository totals").waitFor();
    // Check both sides of reassignment. An already queued note cannot be
    // claimed, and a preview can no longer be sent under the prior terms.
    await send(worker.recipient,activity(worker,4,"Finish this assignment"));
    const browserUrl=new URL(url);
    const api=async(data,expected=200)=>{
      const response=await fetch(new URL("/api",browserUrl),{method:"POST",
        headers:{"Content-Type":"application/json",Origin:browserUrl.origin,
          Authorization:"Bearer "+browserUrl.hash.slice(1)},body:JSON.stringify(data)});
      assert.equal(response.status,expected);
      if(response.ok)return response.json();
    };
    const revision=(await api({op:"workspace"})).checkouts[0].revision;
    const draft={session:worker.session,revision,view:"system",element:"reader",text:"Retire this review"};
    const request={op:"direction",key:permission.key,draft};
    const queued=await api({...request,action:"preview"});
    await api({...request,action:"send",id:queued.id});
    const unsent=await api({...request,action:"preview"});
    const revised=update({scope:"assignment",target,expected_revision:assignment.revision,
      change:{action:"revise",terms:{outcome:"Second review",completion:"Done"}}});
    await tabs[1].locator(".lane").filter({hasText:"storage-worker"}).filter({hasText:"No task reported"}).waitFor();
    await api({...request,action:"send",id:unsent.id},409);
    await send(worker.recipient,activity(worker,5,"Old assignment"),403);
    await send(worker.recipient,claim,403);
    const fresh=await send(admin,{op:"admit",target,revision:revised.revision});
    await send(fresh.recipient,activity(fresh,1,"New assignment"));
    await send(fresh.recipient,{...claim,session:fresh.session,id:queued.id},403);
    await tabs[1].locator(".lane").filter({hasText:"New assignment"}).waitFor();
    // POSIX permits namespace replacement even with an open SQLite handle.
    if(process.platform!=="win32") {
      renameSync(backup,database);
      write("reader.ts","export function replacement() {}\n");
      await tabs[1].locator("#health").filter({hasText:"Checkout changed"}).waitFor();
      await tabs[1].getByText("Historical · pending verification").waitFor();
    }
    assert.deepEqual(errors,[]);
    console.log("Verified two live tabs, privacy, explicit handoff, remapping, zoom, exact source, graph and scoped telemetry");
  } finally {
    await browser?.close();
    await server?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}
check().catch(error=>{console.error(error.message.replace(/[a-f0-9]{64}/g,"private").slice(0,600));process.exitCode=1;});
