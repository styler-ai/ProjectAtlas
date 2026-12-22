const checkout=require("./checkout.cjs");
const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
// Exercise live source, assignment privacy and lifecycle on an isolated native checkout.
const { chromium } = require("playwright");
const { execFileSync } = require("node:child_process");
const { writeFileSync, renameSync, rmSync, copyFileSync, existsSync, readFileSync } = require("node:fs");
const { join } = require("node:path");
const assert = require("node:assert/strict");

async function check() {
  const {executable}=require("./native.cjs")();
  const cwd=checkout("atlas-live-");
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
  // Reuse the same label and key for a different declaration. Only a
  // verified source match may transfer selection or live agent activity.
  const [reader,next]=model.views[0].elements;
  const unrelated={...next,id:"type",label:"Reader"};
  model.views.push(
    {id:"sequence",title:"Reader sequence",kind:"sequence",elements:[
      unrelated,{...reader,id:"receiver",label:"Receive read"}],edges:[]},
    {id:"types",title:"Reader types",kind:"class",elements:[
      {...next,id:"receiver"},{...reader,id:"type",label:"Reader"}],edges:[]},
    {id:"platform",title:"Deployment",kind:"platform",elements:[unrelated],edges:[]});
  const catalog=()=>write("atlas.architecture.json",JSON.stringify(model));
  const initial="export function read() { return 'ready'; }\n";
  let browser,server;
  const lastReport={};
  const lastObservation={};
  try {
    write("spec.md","# Local specification\n");
    write("reader.ts",initial);
    write("next.ts","export function next() {}\n");
    // Make the file list taller than the viewport to exercise scroll restoration.
    for(let i=0;i<20;i++)write("sibling"+i+".ts","export const item = "+i+";\n");
    catalog();
    cli(["init"]);
    const state=cli(["memory","status"]);
    const target={project_instance:state.project_instance,agent_instance:"storage-worker",assignment:"1-storage-review"};
    const assignment=update({scope:"assignment",target,expected_revision:"0",change:{action:"admit",
      terms:{parent:{project_instance:state.project_instance,agent_instance:"lead"},outcome:"Review",completion:"Done",
        initiative:{kind:"issue",issue:{number:42,repository:{owner:"example",name:"reader"}}},
        constraints:"private-canary",scope:[{kind:"file",path:"reader.ts"}]}}});
    update({scope:"checkpoint",target,expected_revision:"0",assignment_revision:assignment.revision,
      change:{action:"replace",checkpoint:{progress:"private-canary",next_action:"Return"},
        handoff:{summary:"Shared checkpoint"}}});
    const lead={...target,agent_instance:"lead",assignment:"3-lead"};
    const parent=update({scope:"assignment",target:lead,expected_revision:"0",change:{action:"admit",
      terms:{outcome:"Manage",completion:"Done",initiative:{kind:"issue",issue:{number:43}}}}});
    assert.equal(parent.status,"changed");
    const planner={...target,agent_instance:"planner",assignment:"4-spec"};
    const plan=update({scope:"assignment",target:planner,expected_revision:"0",change:{action:"admit",
      terms:{outcome:"Plan",completion:"Reviewed",scope:[{kind:"file",path:"spec.md"}],initiative:{kind:"open_spec_task",change:"read-files",task:"2.3"}}}});
    assert.equal(plan.status,"changed");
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
    const idle=await send(admin,{op:"admit",target:planner,revision:plan.revision});
    await send(admin,{op:"activity",session:idle.session,event:{sequence:1,status:"idle",open:[]}});
    const activity=(who,sequence,current)=>({op:"activity",session:who.session,event:
      typeof current==="string" ? {sequence,status:"active",current,open:["Review source","Publish results"],
        file:"reader.ts",symbol:"read"} : {...current,sequence}});
    // Every live report and renewal goes through the same per-lane counter.
    function reporter(who,credential,role) {
      let sequence=0;
      return async (current,location,expected=200)=>{
        const report=activity(who,++sequence,current);
        Object.assign(report.event,location);
        await send(credential,report,expected);
        if(expected===200)lastReport[role]=performance.now();
      };
    }
    const reportWorker=reporter(worker,worker.recipient,"worker");
    const reportLead=reporter(manager,admin,"lead");
    const currentTask="Check the updated task";
    const together=(task=currentTask)=>Promise.all([reportWorker(task),reportLead("Review results")]);
    await send(worker.recipient,activity(manager,1,"Impersonation"),403);
    const malformed=activity(worker,1,"Check the reader");
    malformed.event.check={passed:true};
    await send(worker.recipient,malformed,403);
    malformed.event.check={name:"Tests",passed:true,log:"private-canary"};
    await send(worker.recipient,malformed,403);
    await together("Check the reader");
    await send(worker.recipient,activity(worker,1,"Replay"),403);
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
        if(body && response.ok() && response.request().postDataJSON().op==="workspace") {
          for(const row of JSON.parse(body).checkouts[0].activity || []) {
            const role=row.session===worker.session?"worker":row.session===manager.session?"lead":null;
            if(role)lastObservation[role]={age:row.age,stale:row.stale};
          }
        }
        if(body.includes(worker.recipient) || body.includes(admin) || body.includes("private-canary") || (!requested && body.includes("Shared checkpoint"))) errors.push("Projection leaked content");
      });
      await together("Check the reader");
      await page.goto(url);
      const button=name=>page.getByRole("button",{name,exact:true});
      const choose=name=>page.locator("button.agentRow").filter({hasText:name}).click();
      const inspector=page.locator("#details");
      const filter=page.locator("#tools").getByRole("combobox",{name:"Filter agents"});
      await filter.selectOption({label:"lead"});
      assert.equal(await page.locator("button.agentRow").count(),1);
      await page.getByLabel("Include subtasks").check();
      assert.equal(await page.locator("button.agentRow").count(),2);
      assert.equal(await page.locator("button.agentRow").filter({hasText:"planner"}).count(),0);
      await page.locator("#tools").getByRole("button",{name:"Reset"}).click();
      assert.equal(await page.locator("button.agentRow").count(),3);
      await choose("planner");
      await inspector.getByText("No active task",{exact:true}).waitFor();
      await inspector.getByText(/Host observation · idle/).waitFor();
      await inspector.locator("summary").filter({hasText:"OpenSpec task 2.3"}).click();
      await inspector.getByText("read-files",{exact:true}).waitFor();
      await choose("lead");
      await inspector.getByText(/#43.*repository unavailable/i).waitFor();
      assert.equal(await inspector.locator("a").count(),0);
      // Sample the selection in the click itself, before another poll can fill in the age.
      await page.evaluate(()=>document.addEventListener("click",()=>{
        window.initialAge=document.querySelector("#details time")?.textContent;
      },{once:true}));
      await choose("storage-worker");
      assert.match(await page.evaluate(()=>window.initialAge),/^\d+s ago$/);
      const issue=inspector.getByRole("link",{name:"example/reader#42"});
      assert.equal(await issue.getAttribute("href"),"https://github.com/example/reader/issues/42");
      assert.equal(await issue.getAttribute("rel"),"noopener noreferrer");
      for(const task of ["Check the reader","Review source"]){
        const summary=inspector.locator("summary").filter({hasText:task});
        await summary.focus();
        await page.keyboard.press("Enter");
        const panel=inspector.locator("details[open]").filter({hasText:task});
        await panel.getByText(/Self-report · active/).waitFor();
        await panel.locator("time").filter({hasText:/s ago/}).waitFor();
        if(task==="Check the reader") await panel.getByText("reader.ts · read",{exact:true}).waitFor();
        await summary.click();
      }
      if (!opened) {
        opened=true;
        await button("Show published handoff").click();
        await page.getByText(/Shared checkpoint/).waitFor();
      }
      await together("Check the reader");
      await button("Show in architecture ↗").click();
      await page.locator(".entity.activity").filter({hasText:"2 active"}).waitFor();
      await page.getByText("Verified declaration",{exact:true}).waitFor();
      if(width===1440){
        await page.getByRole("button",{name:/^Tasks & Memory · storage-worker/}).click();
        await inspector.getByRole("heading",{name:"storage-worker"}).waitFor();
        await button("Show in architecture ↗").click();
        await page.locator(".entity.activity").filter({hasText:"2 active"}).waitFor();
      }
      const scale=()=>page.locator(".diagram").evaluate(node=>Number(node.style.zoom));
      const initialScale=await scale();
      await button("+").click();
      assert.ok(await scale()>initialScale);
      await button("−").click();
      assert.ok(Math.abs(await scale()-initialScale)<.001);
      await button("+").click();
      await button("Follow agent").click();
      await page.locator('.entity.followed[data-key=reader]').waitFor();
      assert.equal(await page.locator(".lane.followed").count(),1);
    }
    // A heartbeat must not rewrite unchanged status or age text on either tab.
    await Promise.all(tabs.map(async page=>{
      await page.evaluate(()=>{
        window.duplicateLabels=[];
        window.labelObserver=new MutationObserver(records=>{
          for(const {target,removedNodes,addedNodes,attributeName} of records) {
            if(attributeName==="hidden") window.duplicateLabels.push(target.id);
            if(target.matches("#healthText,time[data-at]") && removedNodes.length===1 && addedNodes.length===1 &&
                removedNodes[0].textContent===addedNodes[0].textContent) window.duplicateLabels.push(target.tagName);
          }
        });
        window.labelObserver.observe(document.body,{subtree:true,childList:true});
        // Rewriting hidden can announce the entire status, even with identical text.
        window.labelObserver.observe(document.querySelector("#health [role=status]"),{
          subtree:true,attributeFilter:["hidden"]
        });
      });
      for(let i=0;i<3;i++) await page.waitForResponse(r=>r.url().endsWith("/api") &&
        r.request().postDataJSON().op==="workspace" && r.ok());
      assert.deepEqual(await page.evaluate(()=>{
        window.labelObserver.disconnect();
        return window.duplicateLabels;
      }),[]);
    }));
    const waitFor=async text=>Promise.all(tabs.map(page=>page.getByText(text,{exact:true}).waitFor()));
    // Follow may move only the opted-in camera. Both reader selections stay put.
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
    await reportLead("Review results");
    // Keep dragging in the independent window while a new worker report arrives.
    // A report may replace the pane between resolving a locator and measuring it.
    const mouse=tabs[0].mouse;
    const dragViewport=()=>tabs[0].evaluate(()=>{
      const pane=document.getElementById("viewport");
      const {x,y}=pane.getBoundingClientRect();
      return {x,y,left:pane.scrollLeft};
    });
    const {x,y}=await dragViewport();
    await mouse.move(x+12,y+12);
    await mouse.down();
    await mouse.move(x+23,y+17);
    await tabs[0].locator("#viewport.dragging").waitFor();
    await reportWorker("Inspect next",{file:"next.ts",symbol:"next"});
    await tabs[0].locator(".entity.activity[data-key=next]").waitFor();
    const {left}=await dragViewport();
    await mouse.move(x+67,y+38,{steps:4});
    await mouse.up();
    assert.ok(Math.abs(left-(await dragViewport()).left-44)<3,"Activity interrupted the drag");
    assert.equal(await tabs[0].locator("#viewport.dragging").count(),0);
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
    await paused.locator('.entity.followed[data-key=next][aria-pressed=false]').waitFor();
    assert.equal(await paused.locator('.entity[data-key=reader]').getAttribute("aria-pressed"),"true");
    assert.equal(await paused.locator("#details h2").textContent(),"Reader");
    assert.equal(await tabs[0].locator(".entity.followed").count(),0);
    assert.equal(await paused.locator(".entity.followed").count(),1);
    assert.match(await paused.locator(".entity.followed").getAttribute("aria-description"),/Following storage-worker/);
    assert.equal(await tabs[0].locator(".entity[data-key=reader]").getAttribute("aria-pressed"),"true");
    async function holdSource(page){
      await page.evaluate(()=>{
        const read=Response.prototype.json;
        Response.prototype.json=async function(){
          const data=await read.call(this);
          if(data.slice?.content){
            Response.prototype.json=read;
            await new Promise(resolve=>{window.releaseSlice=resolve;});
          }
          return data;
        };
      });
      await page.getByText(/^Inspect source/).click();
      await page.waitForFunction(()=>typeof window.releaseSlice==="function");
    }
    // A camera move must not invalidate a deliberate read on the same publication.
    await paused.locator(".entity[data-key=next]").click();
    await paused.getByRole("button",{name:"Follow agent",exact:true}).waitFor();
    assert.equal(await paused.locator(".followed").count(),0);
    await paused.getByRole("button",{name:"Follow agent",exact:true}).click();
    const follow=paused.getByRole("button",{name:"Follow agent",exact:true});
    const viewport=paused.locator("#viewport");
    for(const width of [420,1280,1080]) {
      await paused.setViewportSize({width,height:900});
      await paused.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
      assert.ok(await paused.locator(".entity.followed").evaluate(node=>{
        const pane=node.closest("#viewport"),box=node.getBoundingClientRect(),frame=pane.getBoundingClientRect();
        return frame.left<=box.left && box.right<=frame.left+pane.clientWidth+1 &&
          frame.top<=box.top && box.bottom<=frame.top+pane.clientHeight+1;
      }),"Follow lost on resize to "+width);
    }
    await viewport.press("Space");
    await follow.waitFor();
    await viewport.press("Home");
    await viewport.press("Equal");
    await follow.click();
    await paused.locator(".entity.followed").waitFor();
    // A native scrollbar can move without a pointer event on the map.
    await viewport.evaluate(pane=>pane.scrollBy(pane.scrollLeft>20?-20:20,0));
    await follow.waitFor();
    const beforeScroll=await viewport.evaluate(pane=>pane.scrollLeft);
    await paused.waitForResponse(r=>r.url().endsWith("/api") &&
      r.request().postDataJSON().op==="workspace" && r.ok());
    assert.equal(await viewport.evaluate(pane=>pane.scrollLeft),beforeScroll);
    assert.equal(await paused.locator(".followed").count(),0);
    await follow.click();
    await holdSource(tabs[1]);
    await tabs[0].getByRole("button",{name:"Find in diagram"}).click();
    const search=tabs[0].getByLabel("Search diagram");
    await search.fill("reader.ts");
    await together();
    await Promise.all(tabs.map(page=>page.locator("#tools").filter({hasText:"Check the updated task"}).waitFor()));
    for(const tab of tabs) await tab.locator(".entity.activity[data-key=reader]").filter({hasText:"2 active"}).waitFor();
    await paused.locator('.entity.followed[data-key=reader][aria-pressed=false]').waitFor();
    assert.equal(await paused.locator('.entity[data-key=next]').getAttribute("aria-pressed"),"true");
    await tabs[1].evaluate(async()=>{
      window.releaseSlice();
      delete window.releaseSlice;
      await new Promise(requestAnimationFrame);
    });
    await paused.locator("#source[open]").getByText(/function next/).waitFor();
    await paused.keyboard.press("Escape");
    await paused.locator(".entity[data-key=reader]").click();
    await paused.getByRole("button",{name:"Follow agent",exact:true}).click();
    assert.equal(await search.inputValue(),"reader.ts");
    await search.press("Escape");
    await search.waitFor({state:"hidden"});
    const page=tabs[0];
    const button=name=>page.getByRole("button",{name,exact:true});
    await button("Hide details").click();
    assert.ok(await page.locator("#details").isHidden());
    for(const tab of tabs) await tab.locator(".lanes summary").click();
    await together();
    await page.locator(".lane").filter({hasText:"lead"}).click();
    await page.locator("#tools").filter({hasText:"Review results"}).waitFor();
    assert.ok(await page.locator("#details").isVisible(),"rail selection kept details hidden");
    await button("Hide details").click();
    await page.locator(".lane").filter({hasText:"storage-worker"}).press("Enter");
    await page.locator("#details").getByText("reader.ts · read",{exact:true}).waitFor();
    assert.equal(await page.locator("#toggleDetails").getAttribute("aria-expanded"),"true");
    await button("Follow agent").click();
    // A report can replace the pane between locator resolution and the read.
    // A detached pane keeps its zoom but reports both offsets as zero.
    const camera=()=>page.evaluate(()=>{
      const pane=document.getElementById("viewport");
      return [pane.scrollLeft,pane.scrollTop,pane.firstChild.style.zoom];
    });
    const lane=page.locator('.lane[aria-pressed=true]');
    const checkoutName=await page.locator("#worktrees option:checked").textContent();
    assert.equal(checkoutName,require("node:path").basename(cwd));
    const checkBoundary=async(key,label)=>{
      await page.locator('.entity.activity[aria-pressed=true][data-key="'+key+'"]')
        .filter({hasText:"2 active · storage-worker"}).waitFor();
      assert.equal(await page.locator(".entity.activity").count(),1);
      assert.equal(await page.locator("#details h2").textContent(),label);
      await page.locator("#details").getByText("reader.ts · read",{exact:true}).waitFor();
      await lane.filter({hasText:"storage-worker"}).filter({hasText:checkoutName+" · Current · "+label}).waitFor();
    };
    await together();
    await checkBoundary("reader","Reader");
    const systemCamera=await camera();
    await button("Flow").click();
    await checkBoundary("call","Read a file");
    const fitted=await camera();
    await button("+").click();
    const flowCamera=await camera();
    assert.ok(Number(flowCamera[2])>Number(fitted[2]));
    assert.ok(flowCamera[0]>0 && flowCamera[1]>0,"Zoom did not move the Flow viewport");
    await together("Review the flow");
    await page.locator("#tools").filter({hasText:"Review the flow"}).waitFor();
    assert.deepEqual(await camera(),flowCamera,"Activity moved the Flow viewport");
    await button("Sequence").click();
    await checkBoundary("receiver","Receive read");
    // Span the real 15 s lifetime. Only the participants in this phase report.
    const waitAcrossExpiry=async renew=>{
      await page.waitForTimeout(8100);
      await renew();
      await page.waitForTimeout(8100);
    };
    await together();
    await waitAcrossExpiry(together);
    await button("Types").click();
    await checkBoundary("type","Reader");
    await together();
    await button("Platform").click();
    await page.locator("#details h2").filter({hasText:"Deployment"}).waitFor();
    assert.equal(await page.locator(".entity[data-key=type]").count(),1);
    assert.equal(await page.locator(".entity.activity,.entity[aria-pressed=true]").count(),0);
    for(const [key,label] of [["type","Reader"],["receiver","Receive read"],
                              ["call","Read a file"],["reader","Reader"]]){
      await together();
      await button("← Back").click();
      await checkBoundary(key,label);
      if(key==="call") assert.deepEqual(await camera(),flowCamera,"Back moved the Flow viewport");
    }
    assert.deepEqual(await camera(),systemCamera,"Back moved the System viewport");
    // Leave the worker reporting while the lead stops. No timer can renew it.
    await together();
    await waitAcrossExpiry(()=>reportWorker(currentTask));
    await page.locator(".lane").filter({hasText:"lead"}).filter({hasText:"Stale"}).waitFor();
    await page.locator(".entity.activity[aria-pressed=true][data-key=reader]")
      .filter({hasText:"1 active · storage-worker"}).waitFor();
    await reportWorker(currentTask);
    console.log("Verified delayed Reader navigation, Back and isolated lead expiry");
    await button("About this view").click();
    await page.getByText("Share the observer",{exact:true}).waitFor();
    assert.equal(await page.locator("#details a").getAttribute("href"),"https://github.com/example/reader/commit/"+"a".repeat(40));
    await button("Open specification ↗").click();
    await page.getByRole("dialog").getByText(/Local specification/).waitFor();
    await page.keyboard.press("Escape");
    const permission=await send(admin,{op:"steering"});
    await send(admin,{op:"activity",session:idle.session,event:{sequence:2,status:"idle",open:[]}});
    await button("Explain").click();
    await page.getByLabel("Recipient",{exact:true}).selectOption(idle.session);
    await page.getByLabel("Steering key").fill(permission.key);
    await button("Review question").click();
    await button("Send question").click();
    await page.getByText("Queued · awaiting agent",{exact:true}).waitFor();
    const viewInbox=action=>send(idle.recipient,{op:"inbox",session:idle.session,...action});
    const {id,draft:viewDraft}=await viewInbox({action:"claim"});
    assert.equal(viewDraft.view,"system");
    assert.equal(viewDraft.element,"system");
    assert.deepEqual(viewDraft.question,{target:{kind:"view"},source:"spec.md"});
    await viewInbox({action:"ack",id});
    await page.locator(".entity[data-key=reader]").click();
    const answerView={source:"spec.md",observations:"The diagram cites a local spec.",intent:"Orient the operator.",
      interpretation:"A shared observer simplifies updates.",unknowns:"Polling cost is unknown."};
    await viewInbox({action:"answer",id,answer:answerView});
    assert.equal(await page.getByText(answerView.observations).count(),0);
    await button("About this view").click();
    await button("Explain").click();
    await page.getByText(answerView.observations).waitFor();
    await page.locator(".entity[data-key=reader]").click();
    await button("Follow agent").click();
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
    assert.ok(handoff.startsWith(checkoutName+" · "));
    assert.ok(!handoff.includes(permission.key));
    await page.evaluate(()=>{window.allowCopy=true;});
    await button("Copy handoff").click();
    await button("Copied").waitFor();
    assert.equal(await page.evaluate(()=>window.copied),handoff);
    const actions=[];
    page.on("request",request=>{
      if(!request.url().endsWith("/api"))return;
      const data=request.postDataJSON();
      if(data.op==="direction" && data.action!=="status")actions.push(data.action);
    });
    const conflict=route=>route.request().postDataJSON().op==="direction"?
      route.fulfill({status:409}):route.continue();
    await page.route("**/api",conflict);
    await button("Review draft").click();
    await page.getByText(/Draft retained/).waitFor();
    await page.unroute("**/api",conflict);
    await visibility(page,true);
    assert.ok(await button("Review draft").isDisabled(),"Historical draft could be reviewed");
    await page.getByText("Waiting for current evidence.",{exact:true}).waitFor();
    await visibility(page,false);
    await page.locator("#healthText").filter({hasText:"Current"}).waitFor();
    assert.equal(await page.getByLabel("Instruction").inputValue(),"Check this exact declaration");
    assert.ok(await page.getByLabel("Steering key").inputValue()===permission.key,"Draft lost its steering key");
    assert.deepEqual(actions,["preview"]);
    await button("Review draft").click();
    await page.getByText("Drafted",{exact:true}).waitFor();
    assert.deepEqual(actions,["preview","preview"]);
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
    const browserUrl=new URL(url);
    const api=async(data,expected=200)=>{
      const response=await fetch(new URL("/api",browserUrl),{method:"POST",
        headers:{"Content-Type":"application/json",Origin:browserUrl.origin,
          Authorization:"Bearer "+browserUrl.hash.slice(1)},body:JSON.stringify(data)});
      assert.equal(response.status,expected);
      if(response.ok)return response.json();
    };
    const claim={op:"inbox",action:"claim",session:worker.session};
    await send(manager.recipient,claim,403);
    const first=await send(worker.recipient,claim);
    assert.equal(first.draft.text,"Check this exact declaration");
    assert.equal((await send(worker.recipient,claim)).id,first.id);
    await page.getByText("Claimed · delivery unconfirmed",{exact:true}).waitFor();
    // A question left unclaimed at this publication cannot block newer mail.
    const orphan={op:"direction",key:permission.key,draft:{...first.draft,
      question:{target:{kind:"component"},source:"reader.ts"}}};
    const oldQuestion=await api({...orphan,action:"preview"});
    await api({...orphan,id:oldQuestion.id,action:"send"});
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
    await reportWorker(currentTask);
    const zoom=await tabs[0].locator(".diagram").evaluate(node=>node.style.zoom);
    await button("Preview direction").click();
    await page.getByLabel("Instruction").fill("Recheck this declaration");
    await page.getByLabel("Steering key").fill(permission.key);
    await button("Review draft").click();
    await page.getByText("Drafted",{exact:true}).waitFor();
    write("reader.ts",initial.replace("read()","renamed()"));
    await waitFor("Unresolved symbol");
    await page.getByText("Target changed. Reopen the current assignment.",{exact:true}).waitFor();
    assert.ok(await button("Send direction").isDisabled(),"Changed target could receive a draft");
    assert.equal(await page.getByLabel("Instruction").inputValue(),"Recheck this declaration");
    assert.deepEqual(actions,["preview","preview","send","preview"]);
    await button("Close").click();
    await waitFor("Follow paused");
    for(const tab of tabs) assert.equal(await tab.locator(".followed").count(),0);
    assert.equal(await tabs[0].locator(".entity.activity").count(),0);
    write("reader.ts",initial);
    await waitFor("Verified declaration");
    await waitFor("Following");
    model.views[0].elements[0].label="Restored";
    catalog();
    await Promise.all(tabs.map(page=>page.locator(".entity").filter({hasText:"Restored"}).waitFor()));
    assert.equal(await tabs[0].locator(".diagram").evaluate(node=>node.style.zoom),zoom);
    // An unrelated agent can report while a verified slice is in flight.
    // Hold the real result across the passive redraw on this same revision.
    await reportWorker(currentTask);
    await holdSource(page);
    await reportLead("Check related work");
    await page.locator(".lane").filter({hasText:"Check related work"}).waitFor();
    await page.evaluate(()=>{window.releaseSlice();delete window.releaseSlice;});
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
    await page.locator(".dependencies .activeAgents").filter({hasText:"storage-worker"}).waitFor();
    await button("Open code and docs ↗").click();
    await page.getByLabel("Exact symbol").fill("");
    await page.getByLabel("Relation").selectOption("imports");
    await button("Apply").click();
    await page.locator("#summary").filter({hasText:"0 edges"}).waitFor();
    await button("Hide details").click();
    assert.equal(await page.locator("#toggleDetails").getAttribute("aria-controls"),"inspector");
    write("reader.ts","import { next } from './next';\n"+initial);
    await page.locator(".node[title='next.ts']").waitFor();
    assert.equal(await page.getByLabel("Relation").inputValue(),"imports");
    assert.ok(await page.locator("#inspector").isHidden());
    const neighbor=page.locator(".node[title='next.ts']").first();
    const beforeClick=await neighbor.boundingBox();
    await neighbor.click();
    // A second click must still hit the same file to open Focus.
    assert.deepEqual(await neighbor.boundingBox(),beforeClick);
    await button("Show details").click();
    await page.locator("#inspector").getByText("next.ts",{exact:true}).first().waitFor();
    assert.equal(await page.locator("#toggleDetails").getAttribute("aria-expanded"),"true");
    await page.locator(".node.focus").first().click();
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
    await reportLead("Review source map");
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
    const breakdown=page.locator("#details");
    await breakdown.getByText("Full file compression · 1 call",{exact:true}).click();
    for(const text of ["Baseline","Confidence","Estimated savings","Report fields"])
      await breakdown.getByText(text,{exact:true}).waitFor();
    assert.equal(await breakdown.locator("pre:visible").count(),0);
    await breakdown.getByText("Report fields").click();
    const bucket=JSON.parse(await breakdown.locator("pre:visible").innerText());
    assert.equal(bucket.token_savings_bucket,"full_file_compression");
    assert.ok((await breakdown.innerText()).includes(bucket.estimated_saved.toLocaleString()));
    await breakdown.getByText("Report fields").click();
    await button("Repository").click();
    await page.getByText("Retained repository totals").waitFor();
    // Check both sides of reassignment. An already queued note cannot be
    // claimed, and a preview can no longer be sent under the prior terms.
    await reportWorker("Finish this assignment");
    const {model:revision}=(await api({op:"workspace"})).checkouts[0];
    const draft={session:worker.session,revision,view:"system",element:"reader",text:"Retire this review"};
    const request={op:"direction",key:permission.key,draft};
    // A typed explanation stays on the reader's channel. It cannot broaden
    // the assignment, masquerade as an assessment or replace a prior answer.
    const question={target:{kind:"component"},source:"reader.ts"};
    const ask={...request,draft:{...draft,question,text:"What does Reader do?"}};
    const preview={...ask,action:"preview"};
    await api({...preview,draft:{...ask.draft,question:{...question,source:"next.ts"}}},409);
    await api({...preview,draft:{...ask.draft,element:"next",question:{...question,source:"next.ts"}}},409);
    await api({...preview,draft:{...ask.draft,element:"system",question:{target:{kind:"view"},source:"spec.md"}}},409);
    const {id:questionId}=await api(preview);
    const confirm={...ask,action:"send",id:questionId};
    assert.equal((await api(confirm)).state,"Queued");
    assert.equal((await api(confirm)).id,questionId);
    const inbox=(who,message)=>{
      const binding={port:Number(endpoint.port),slot:0,session:who.session,key:who.recipient};
      return JSON.parse(execFileSync(executable,["--format","json","center","inbox",...(message?["--input","-"]:[])],
        {...options,env:{...options.env,PROJECTATLAS_CENTER_BINDING:JSON.stringify(binding)},input:JSON.stringify(message),stdio:"pipe"}));
    };
    await send(worker.recipient,{...claim,id:oldQuestion.id},403);
    const mail=inbox(worker);
    assert.deepEqual(mail.draft,ask.draft);
    assert.equal(mail.id,questionId);
    const answer={observations:"Reader returns ready.",intent:"No rationale is recorded.",
      interpretation:"A helper would add no reuse here.",unknowns:"Callers need further review.",source:"reader.ts"};
    const reply={action:"answer",id:questionId,answer};
    assert.throws(()=>inbox(worker,reply),"a claim alone must not count as acknowledgment");
    assert.equal(inbox(worker,{id:questionId,action:"ack"}).state,"Acknowledged");
    await send(manager.recipient,{...claim,...reply},403);
    await send(worker.recipient,{...claim,...reply,answer:{...answer,source:"next.ts"}},403);
    await send(worker.recipient,{...claim,...reply,answer:{...answer,run:"unexpected"}},403);
    assert.equal(inbox(worker,reply).state,"Answered");
    assert.equal((await send(worker.recipient,{...claim,...reply})).state,"Answered");
    await send(worker.recipient,{...claim,...reply,answer:{...answer,observations:"Overwrite"}},403);
    const status={op:"direction",key:permission.key,id:questionId,action:"status"};
    assert.deepEqual((await api(status)).answer,answer);
    assert.ok(!JSON.stringify(await api({op:"workspace"})).includes(answer.observations));
    const canceled=await api(preview);
    await api({...confirm,id:canceled.id});
    assert.equal((await api({...status,id:canceled.id,action:"cancel"})).state,"Canceled");
    await send(worker.recipient,{...claim,id:canceled.id},403);
    // A disconnected or silent worker must lose both the marker and delivery access.
    const tracking=tabs[1];
    const observed=tracking.locator(".lane").filter({hasText:"storage-worker"});
    await reportLead("Peer review");
    await tracking.locator(".entity.activity").filter({hasText:"2 active"}).waitFor();
    await reportWorker({status:"disconnected",open:[]});
    await observed.filter({hasText:"disconnected"}).waitFor();
    assert.deepEqual(await api(status),{id:questionId,state:"Unavailable"});
    await tracking.locator(".entity.activity").filter({hasText:"1 active"}).waitFor();
    assert.equal(await tracking.locator(".entity.followed,.lane.followed").count(),0);
    assert.equal(await tracking.getByRole("button",{name:"Preview direction"}).count(),0);
    await api({...request,action:"preview"},409);
    await reportWorker("Reconnected");
    await tracking.locator(".entity.activity").filter({hasText:"2 active"}).waitFor();
    await observed.filter({hasText:"Stale"}).waitFor({timeout:20000});
    assert.equal(await tracking.locator(".entity.followed,.lane.followed,.entity.activity").count(),0);
    assert.equal(await tracking.getByRole("button",{name:"Preview direction"}).count(),0);
    await api({...request,action:"preview"},409);
    await reportWorker("Finish this assignment");
    const queued=await api({...request,action:"preview"});
    await api({...request,action:"send",id:queued.id});
    const unsent=await api({...request,action:"preview"});
    const revised=update({scope:"assignment",target,expected_revision:assignment.revision,
      change:{action:"revise",terms:{outcome:"Second review",completion:"Done"}}});
    await tabs[1].locator(".lane").filter({hasText:"storage-worker"}).filter({hasText:"No task reported"}).waitFor();
    await api({...request,action:"send",id:unsent.id},409);
    assert.deepEqual(await api(status),{id:questionId,state:"Unavailable"});
    await reportWorker("Old assignment",{},403);
    await send(worker.recipient,claim,403);
    const fresh=await send(admin,{op:"admit",target,revision:revised.revision});
    await send(fresh.recipient,activity(fresh,1,"New assignment"));
    await send(fresh.recipient,{...claim,session:fresh.session,id:queued.id},403);
    await tabs[1].locator(".lane").filter({hasText:"New assignment"}).waitFor();
    // Select the new session explicitly. Follow across views without changing
    // the reader's evidence, reopening hidden filters or stealing another tab.
    await button("Architecture").click();
    const lanes=page.locator(".lanes");
    if(!await lanes.evaluate(node=>node.open))await lanes.locator("summary").click();
    await lanes.locator(".lane").filter({hasText:"New assignment"}).click();
    await button("Follow agent").click();
    await button("Code & Docs Graph").click();
    await button("Network").click();
    const point=file=>page.locator('.networkFile[title="'+file+'"]');
    const trackedFile=file=>page.locator('#canvas .followed[data-graph-file="'+file+'"]');
    const centered=async file=>{
      const mark=trackedFile(file);
      await mark.waitFor();
      assert.match(await mark.getAttribute("aria-description"),/Following storage-worker/);
      await page.waitForFunction(path=>{
        const node=document.querySelector(".networkPlot .followed");
        if(node?.dataset.graphFile!==path)return false;
        const frame=node.parentElement.getBoundingClientRect(),box=node.getBoundingClientRect();
        return Math.abs(box.left+box.width/2-frame.left-frame.width/2)<2 &&
          Math.abs(box.top+box.height/2-frame.top-frame.height/2)<2;
      },file);
    };
    const restoreCamera=async file=>{
      await centered(file);
      await button("Following").click();
      const marker=point(file);
      const position=()=>marker.evaluate(node=>[node.style.left,node.style.top]);
      await marker.press("ArrowRight");
      const manual=await position();
      await button("Follow agent").click();
      await centered(file);
      assert.notDeepEqual(await position(),manual);
      await button("Following").click();
      assert.deepEqual(await position(),manual);
      await button("Follow agent").click();
      await centered(file);
      await button("List view").click();
      await trackedFile(file).first().waitFor();
      await button("Following").click();
      await button("Graph view").click();
      await point(file).waitFor();
      assert.deepEqual(await position(),manual,"leaving Follow in List lost the graph camera");
      await button("Follow agent").click();
      await centered(file);
    };
    await restoreCamera("reader.ts");
    const entry=point("reader.ts");
    await entry.click();
    await button("Show details").click();
    const evidence=page.locator("#inspector h2").first();
    const selectedFile=await evidence.innerText();
    assert.match(selectedFile,/reader.ts/);
    const report=(sequence,file,symbol)=>send(fresh.recipient,{op:"activity",session:fresh.session,
      event:{sequence,status:"active",file,symbol,current:"Check "+file,open:[]}});
    await report(2,"next.ts");
    await centered("next.ts");
    assert.equal(await evidence.innerText(),selectedFile);
    assert.equal(await point("reader.ts").getAttribute("aria-pressed"),"true");
    assert.equal(await tracking.locator(".networkPlot:visible").count(),0);
    await button("3D").click();
    await centered("next.ts");
    await page.getByRole("combobox",{name:"Content",exact:true}).selectOption("documentation");
    await button("Follow paused").waitFor();
    assert.equal(await page.locator("#canvas .activity").count(),0);
    await page.getByRole("combobox",{name:"Content",exact:true}).selectOption("both");
    await centered("next.ts");
    await button("List view").click();
    await trackedFile("next.ts").waitFor();
    await button("Following").click();
    const results=page.locator("#canvas");
    const bottom=await results.evaluate(node=>{node.scrollTop=node.scrollHeight;return node.scrollTop;});
    assert.ok(bottom>0);
    await button("Follow agent").click();
    await trackedFile("next.ts").waitFor();
    assert.ok(await results.evaluate(node=>node.scrollTop)<bottom);
    await button("Following").click();
    assert.equal(await results.evaluate(node=>node.scrollTop),bottom);
    await button("Follow agent").click();
    await button("Graph view").click();
    await report(3,"next.ts","unknown");
    await button("Follow paused").waitFor();
    assert.equal(await page.locator("#canvas .activity").count(),0);
    await report(4,"reader.ts","read");
    await centered("reader.ts");
    await point("reader.ts").press("ArrowRight");
    await button("Follow agent").waitFor();
    assert.equal(await page.locator("#canvas .followed").count(),0);
    await report(5,"next.ts");
    await page.locator('.networkFile.activity[title="next.ts"]').waitFor();
    assert.equal(await page.locator("#canvas .followed").count(),0);
    await visibility(page,true);
    assert.equal(await page.locator("#canvas .activity").count(),0);
    await visibility(page,false);
    await page.locator('.networkFile.activity[title="next.ts"]').waitFor();
    await button("Follow agent").click();
    await centered("next.ts");
    await point("reader.ts").press("Shift+Enter");
    await page.locator(".focusPlot").waitFor();
    await restoreCamera("next.ts");
    await page.getByLabel("Layout",{exact:true}).selectOption("dependencies");
    await trackedFile("next.ts").waitFor();
    await button("List view").click();
    await trackedFile("next.ts").first().waitFor();
    await send(fresh.recipient,{op:"activity",session:fresh.session,event:{sequence:6,status:"disconnected",open:[]}});
    await button("Follow paused").waitFor();
    assert.equal(await page.locator("#canvas .activity").count(),0);
    // POSIX permits namespace replacement even with an open SQLite handle.
    if(process.platform!=="win32") {
      renameSync(backup,database);
      write("reader.ts","export function replacement() {}\n");
      await tabs[1].locator("#health").filter({hasText:"Checkout changed"}).waitFor();
      await tabs[1].getByText("Historical · pending verification").waitFor();
    }
    assert.deepEqual(errors,[]);
    console.log("Verified two live tabs, cross-view identity and viewport restoration, privacy, explicit handoff, remapping, zoom, exact source, graph and scoped telemetry");
  } catch(error) {
    for(const [role,at] of Object.entries(lastReport))
      console.error(role,Math.round(performance.now()-at),"ms since report",lastObservation[role] ?? "no observation");
    throw error;
  } finally {
    await browser?.close();
    await server?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}
check().catch(error=>{console.error(error.message.replace(/[a-f0-9]{64}/g,"private").slice(0,600));process.exitCode=1;});
