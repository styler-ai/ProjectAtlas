"use strict";
// No authored catalog and no code import. The only link is the proposed API contract.
const checkout=require("./checkout.cjs");
const {assertOutlineFocus}=require("./camera.cjs");
const { chromium }=require("playwright");
const { startCenter,recipient }=require("../../../plugins/projectatlas/scripts/center-host.cjs");
const {execFileSync,spawnSync}=require("node:child_process");
const {readFileSync,writeFileSync,rmSync}=require("node:fs");
const {basename,join}=require("node:path");
const assert=require("node:assert/strict");

async function check(){
  const {executable:exe}=require("./native.cjs")();
  const cwd=checkout("atlas-review-");
  let server,browser;
  function cli(args,data) {
    return JSON.parse(execFileSync(exe,["--format","json",...args],
      {cwd,input:JSON.stringify(data),timeout:30000,encoding:"utf8"}));
  }
  const inspect=(id="reference",scope)=>cli(["architecture","inspect",id,...scope?["--scope","-"]:[]],scope);
  function request({project_instance,subject,revision:expected_revision,evidence_revision},request_id,change){
    return {project_instance,subject,expected_revision,evidence_revision,request_id,change};
  }
  const button=(page,name)=>page.getByRole("button",{name,exact:true});
  const inspector=page=>page.locator("#details");
  async function recheck(page,during) {
    const checking=route=>route.request().postDataJSON().op==="workspace"
      ? route.fulfill({json:{checkouts:[{alias:"main",status:"Reconciling"}]}})
      : route.continue();
    await page.route("**/api",checking);
    await page.locator("#health").filter({hasText:"Reconciling"}).waitFor();
    await during?.();
    await page.unroute("**/api",checking);
    await page.locator("#health").filter({hasText:"Current"}).waitFor();
  }
  const errors=[],tabs=[];
  const launch=async()=>{
    server=await startCenter({executable:exe,cwd});
    browser=await chromium.launch();
    for(const width of [1440,1080]){
      const page=await browser.newPage({viewport:{width,height:900},hasTouch:width===1080,reducedMotion:"reduce"});
      tabs.push(page);
      page.on("pageerror",error=>errors.push(error.message));
      page.on("response",async response=>{
        if(!response.url().endsWith("/api") || !response.ok())return;
        const body=await response.text().catch(()=>"");
        if(body.includes("private-judgment") || body.includes("private-assignment"))errors.push("Private data disclosed");
      });
      page.setDefaultTimeout(7500);
      await page.goto(server.url);
      await button(page,"Architecture").click();
      await page.locator('[data-key="@reference"]').click();
      await button(page,"Review with host").waitFor();
      const picker=page.getByRole("combobox",{name:"Worktree"});
      assert.equal(await picker.inputValue(),"main");
      assert.equal(await picker.locator("option:checked").textContent(),basename(cwd));
      assert.equal(await page.locator("nav .brand img").evaluate(img=>img.naturalWidth),96);
      assert.equal(await page.locator(".entity small").count(),0);
      assert.doesNotMatch(await page.locator(".connector").getAttribute("aria-label"),/Pending review|In review/);
      assert.equal(await page.locator(".entity").count(),3);
      assert.equal(await page.locator(".connector").count(),1);
      const link=await page.locator('[data-key="@reference"]').boundingBox();
      const target=await page.locator('[data-key="payments"]').boundingBox();
      const source=await page.locator('[data-key="orders"]').boundingBox();
      assert.ok(link.height<source.height,"Long proposal title obscured the diagram");
      assert.match(await inspector(page).locator("h2").innerText(),/POST \/v1\/charges/);
      assert.ok(target.x-link.x-link.width>link.height/4,"Payment arrow must remain visible beside its label");
    }
  };
  const visible=async label=>Promise.all(tabs.map(page=>inspector(page).getByText(label,{exact:true}).first().waitFor()));
  const camera=tab=>tab.locator(".diagram").first().evaluate(el=>el.style.transform);
  function guidance(lane) {
    const {binding}=lane;
    let sequence=0;
    const [page]=tabs;
    const observe=(file="orders.cjs",current="Compare contract")=>lane.observe({sequence:++sequence,status:"active",file,current,open:[]});
    const requestGrant=async(navigate,connection)=>{
      await observe();
      await button(page,"Share selection").click();
      if(navigate) await page.getByLabel("Allow one highlight in this window").check();
      if(connection) await page.getByRole("combobox",{name:/Highlight target/}).selectOption(connection);
      await button(page,"Share selection now").click();
      await page.getByText(/Waiting for host approval/).waitFor();
      const [context]=await server.reviews();
      assert.equal(context.highlight_allowed,navigate);
      assert.equal(context.connection?.subject,connection);
      return context;
    };
    const pair=async(navigate,connection)=>{
      const context=await requestGrant(navigate,connection);
      const grant={role:"guide",session:binding.session,navigate};
      await assert.rejects(server.grant(context.window,{role:"architect"}));
      if(connection) await assert.rejects(server.grant(context.window,{...grant,navigate:false}));
      if(!navigate)await assert.rejects(server.grant(context.window,{...grant,navigate:true}));
      await server.grant(context.window,grant);
      await page.getByText(navigate?/Selection and highlight/:/Selection only/).waitFor();
      return context.window;
    };
    const command=(window,data,credentials=binding)=>{
      const args=["--format","json","center",data?"navigate":"context","--session",window];
      if(data) args.push("--input","-");
      const {stdout,stderr,status}=spawnSync(exe,args,{cwd,timeout:8500,encoding:"utf8",
        input:JSON.stringify(data),env:{...process.env,PROJECTATLAS_CENTER_BINDING:JSON.stringify(credentials)}});
      assert.ok(![binding.key,"private-assignment","private-judgment","http://"].some(s=>(stdout+stderr).includes(s)));
      if(status===0)return JSON.parse(stdout);
      assert.equal(status,1);
      assert.match(stderr,/Center unavailable/);
      assert.equal(stdout,"");
      return null;
    };
    return {requestGrant,pair,command,observe};
  }
  async function checkQuestion(lane) {
    const [page,other]=tabs;
    const agent=recipient(lane.binding);
    const orders=page.locator('.entity[data-key="orders"]');
    const payments=page.locator('.entity[data-key="payments"]');
    const preview=page.getByRole("region",{name:"Saved context"});
    const touch=other.getByRole("region",{name:"Saved context"});
    const card=other.locator('.entity[data-key="orders"]');
    await button(other,"Hide details").click();
    await button(other,"Fit").click();
    const before=await card.boundingBox();
    await card.tap();
    await touch.getByText("Orders",{exact:true}).waitFor();
    assert.ok(await inspector(other).isHidden());
    assert.deepEqual(await card.boundingBox(),before);
    await agent.report({sequence:1,status:"active",file:"orders.cjs",current:"Inspect the contract",open:[]});
    await other.locator(".lane").filter({hasText:"Inspect the contract"}).waitFor({state:"attached"});
    assert.equal(await other.locator('[data-key="@reference"]').getAttribute("aria-pressed"),"true");
    await button(other,"Explain Orders").tap();
    await other.getByRole("region",{name:"Explain Orders"}).waitFor();
    await button(other,"Back to details").tap();
    await other.locator('[data-key="@reference"]').tap();
    await touch.getByText("Orders → Payments",{exact:true}).waitFor();
    await button(other,"Select").tap();
    await touch.waitFor({state:"hidden"});
    assert.equal(await other.locator('[data-key="@reference"]').getAttribute("aria-pressed"),"true");
    await orders.hover();
    await preview.getByText("Orders",{exact:true}).waitFor();
    await preview.hover();
    await page.keyboard.press("Escape");
    await preview.waitFor({state:"hidden"});
    await assert.rejects(agent.claim());
    await orders.press("Shift+F10");
    await preview.getByRole("button").press("Enter");
    const note=page.getByLabel("Question",{exact:true});
    await note.fill("What does Orders check?");
    await note.press("ArrowLeft");
    await agent.report({sequence:2,status:"active",file:"orders.cjs",current:"Reading the contract",open:[]});
    await page.locator(".lane").filter({hasText:"Reading the contract"}).waitFor({state:"attached"});
    assert.ok(await note.evaluate(el=>document.activeElement===el && el.selectionStart===el.value.length-1));
    await page.getByLabel("Steering key").fill(await server.steering());
    await button(page,"Review question").click();
    await button(page,"Send question").waitFor();
    await assert.rejects(agent.claim());
    await button(page,"Send question").click();
    await page.getByText("Queued · awaiting agent",{exact:true}).waitFor();
    const mail=await agent.claim();
    assert.equal(mail.draft.element,"orders");
    assert.equal(mail.draft.question.source,"orders.cjs");
    await agent.receipt(mail.id);
    await agent.acknowledge(mail.id);
    await payments.click();
    const reply={observations:"Orders checks the reference before sending it.",source:"orders.cjs",
      intent:"The contract rejects blank references.",interpretation:"<em>Validation</em> avoids a round trip.",
      unknowns:"Which clients send blank strings?"};
    await agent.answer(mail.id,reply);
    await inspector(page).locator("h2").filter({hasText:"Payments"}).waitFor();
    assert.equal(await page.getByText(reply.observations).count(),0);
    await orders.click();
    await button(page,"Explain").click();
    await page.getByText(reply.interpretation,{exact:true}).waitFor();
    assert.equal(await page.locator(".question em").count(),0);
    assert.equal(await other.getByText(reply.interpretation).count(),0);
    await button(page,"Back to details").click();
    const edge=page.locator('[data-key="@reference"]');
    // Also cover browsers that send contextmenu before pointerup.
    await edge.hover();
    await page.mouse.down({button:"right"});
    await edge.dispatchEvent("contextmenu");
    assert.equal(await preview.isVisible(),false);
    await page.mouse.up({button:"right"});
    await preview.getByRole("button").waitFor();
    await page.keyboard.press("Escape");
    await preview.waitFor({state:"hidden"});
    await edge.click({button:"right"});
    await preview.getByRole("button").click();
    await note.fill("What is the direction?");
    await page.getByLabel("Steering key").fill(await server.steering());
    await button(page,"Review question").click();
    await button(page,"Send question").click();
    await page.getByText("Queued · awaiting agent",{exact:true}).waitFor();
    const relation=await agent.claim();
    assert.deepEqual(relation.draft.question.target,{kind:"relationship",from:"orders",to:"payments"});
    assert.equal(relation.draft.element,"reference");
    await button(page,"Cancel question").click();
    await page.getByText("Canceled",{exact:true}).waitFor();
    await assert.rejects(agent.acknowledge(relation.id));
    await button(page,"New question").click();
    await page.getByLabel("Steering key").fill(await server.steering());
    await button(page,"Review question").click();
    await button(page,"Send question").click();
    await page.getByText("Queued · awaiting agent",{exact:true}).waitFor();
    const retry=await agent.claim();
    assert.notEqual(retry.id,relation.id);
    await agent.fail(retry.id);
    await page.getByText("Failed",{exact:true}).waitFor();
    await button(page,"Back to details").click();
    console.log("Verified private component and edge questions, late replies and cancellation");
  }
  // Only the visible browser can renew the paired window. Observe its next
  // heartbeat after confirming the model, then send the highlight once.
  async function readyToHighlight(page,model,window) {
    await checkout.currentModel(page,model);
    await page.waitForResponse(async response=>{
      if(!response.ok() || !response.url().endsWith("/api"))return false;
      const request=response.request().postDataJSON();
      return request.op==="reviews" && request.action==="status" && (await response.json()).window===window;
    });
  }
  async function checkConnection(lane) {
    const {pair,command,observe}=guidance(lane);
    const [page,other]=tabs;
    const orders=page.locator('.entity[data-key="orders"]');
    await orders.click();
    const window=await pair(true,"reference");
    const context=command(window);
    const {model,selection,connection}=context;
    assert.equal(selection.subject,"orders");
    assert.equal(selection.revision,inspect("orders").revision);
    assert.equal(connection.subject,"reference");
    assert.deepEqual(connection.boundary,{kind:"relationship",from:"orders",to:"payments"});
    assert.equal(connection.evidence_revision,inspect().evidence_revision);
    // Reading the connection and running CLI probes do not renew agent activity.
    await observe();
    const navigation={request_id:"show-path",model,subject:connection.subject,revision:connection.revision};
    assert.equal(command(window,{...navigation,revision:"0"}),null);
    assert.equal(command(window,{...navigation,subject:selection.subject,revision:selection.revision}),null);
    assert.equal(command(window,{...navigation,subject:"inventory"}),null);
    const before=await Promise.all(tabs.map(camera));
    await readyToHighlight(page,model,window);
    const receipt=command(window,navigation);
    assert.deepEqual(receipt,{window,navigation,rendered:true});
    assert.equal(await orders.getAttribute("aria-pressed"),"true");
    assert.equal(await page.locator('[data-key="@reference"].guided').count(),1);
    assert.equal(await other.locator(".guided").count(),0);
    assert.deepEqual(await Promise.all(tabs.map(camera)),before);
    await require("./embedded.cjs")({browser,exe,cwd,binding:lane.binding,window,expected:context,receipt,
      revoke:()=>server.revoke(window)});
    await page.locator("dialog.paired").waitFor({state:"detached"});
    assert.equal(command(window),null);
    await page.locator('[data-key="@reference"]').click();
    console.log("Verified CLI and embedded connection grant while Orders stays selected");
  }
  async function checkGuidance(lane,detail) {
    const {binding}=lane;
    const {requestGrant,pair,command,observe}=guidance(lane);
    const [page,other]=tabs;
    const refusePath=async state=>{
      assert.equal(inspect().state,state);
      await page.locator('.entity[data-key="orders"]').click();
      const stale=await requestGrant(true,"reference");
      await assert.rejects(server.grant(stale.window,{role:"guide",session:binding.session,navigate:true}));
      assert.equal(command(stale.window),null);
      assert.equal(command(stale.window,{...stale.connection,model:stale.model,request_id:"not-granted"}),null);
      // A refused guide can expire while the two CLI probes run.
      await page.keyboard.press("Escape");
      await page.getByRole("dialog",{name:"Share review"}).waitFor({state:"hidden"});
      await page.locator('[data-key="@reference"]').click();
      assert.ok(!(await server.reviews()).some(row=>row.window===stale.window));
    };
    const contract=join(cwd,"payment-api.md"), originalContract=readFileSync(contract);
    rmSync(contract);
    await visible("Evidence missing · r"+detail.revision);
    await refusePath("missing_evidence");
    writeFileSync(contract,originalContract);
    await visible("Needs reassessment · r"+detail.revision);
    await refusePath("needs_reassessment");
    detail=inspect();
    const selection=await pair(false);
    const {window,model,selection:summary,project_instance,generation,navigate}=command(selection);
    assert.equal(window,selection);
    assert.equal(project_instance,detail.project_instance);
    assert.equal(generation,detail.generation);
    assert.equal(summary.evidence_revision,detail.evidence_revision);
    assert.equal(summary.subject,"reference");
    assert.deepEqual(summary.boundary,{kind:"relationship",from:"orders",to:"payments"});
    assert.equal(navigate,false);
    assert.ok(!summary.events);
    const nav={request_id:"show-contract",subject:summary.subject,revision:summary.revision,model};
    assert.equal(command(selection,nav),null);
    await button(page,"Stop sharing").click();
    await page.locator("dialog.paired").waitFor({state:"detached"});
    assert.equal(command(selection),null);
    const guide=await pair(true);
    // An ordinary shell command can wake the observer even with unchanged evidence.
    await recheck(page);
    assert.ok(await button(page,"Stop sharing").isVisible(),"A recheck of the same model revoked the selection");
    await observe();
    const before=await Promise.all(tabs.map(camera));
    assert.equal(command(guide,undefined,{...binding,key:"0".repeat(64)}),null);
    assert.equal(command(guide,{...nav,subject:"inventory"}),null);
    assert.equal(command(guide,{...nav,revision:"0"}),null);
    assert.equal(command(guide,{...nav,model:"old"}),null);
    const outline=()=>page.locator('[data-key="@reference"]').evaluate(el=>getComputedStyle(el).outlineColor);
    const selectedColor=await outline();
    await readyToHighlight(page,model,guide);
    const receipt=command(guide,nav);
    assert.deepEqual(receipt,{window:guide,navigation:nav,rendered:true});
    assert.deepEqual(command(guide,nav),receipt);
    assert.equal(command(guide,{...nav,request_id:"again"}),null);
    assert.equal(await page.locator('[data-key="@reference"].guided').count(),1);
    assert.equal(await other.locator(".guided").count(),0);
    assert.deepEqual(await Promise.all(tabs.map(camera)),before);
    const original=await page.locator('[data-key="@reference"]').elementHandle();
    await observe("payments.cjs","Compare responder");
    await page.waitForFunction(old=>!old.isConnected,original);
    await original.dispose();
    assert.equal(await page.locator('[data-key="@reference"].guided').count(),1);
    assert.notEqual(await outline(),selectedColor);
    assert.equal(await other.locator(".guided").count(),0);
    await require("./embedded.cjs")({browser,exe,cwd,binding,window:guide,expected:command(guide),receipt,
      revoke:()=>server.revoke(guide)});
    assert.equal(command(guide,nav),null);
    await page.locator("dialog.paired").waitFor({state:"detached"});
    assert.equal(await page.locator(".guided").count(),0);
    const moved=await pair(true);
    await page.locator('[data-key="inventory"]').click();
    assert.equal(command(moved),null);
    assert.equal(command(moved,nav),null);
    assert.equal(await page.locator(".guided").count(),0);
    await page.locator('[data-key="@reference"]').click();
    const lost=await pair(true);
    let dropped=false,release,started;
    const heartbeat=new Promise(resolve=>{started=resolve;});
    const held=new Promise(resolve=>{release=resolve;});
    const disconnect=route=>{
      const request=route.request().postDataJSON();
      if(request.op==="reviews" && request.action==="status"){
        started();
        return held.then(()=>route.continue().catch(()=>{}));
      }
      if(request.op==="reviews" && request.action==="revoke"){
        dropped=true;
        return route.abort();
      }
      return route.continue();
    };
    await page.route("**/api",disconnect);
    await Promise.race([heartbeat,page.waitForTimeout(4000).then(()=>{throw Error("No status check");})]);
    await button(page,"Stop sharing").click();
    release();
    await page.waitForTimeout(3200); // Last delivered heartbeat expires even when revoke was lost.
    await page.unroute("**/api",disconnect);
    assert.ok(dropped);
    assert.equal(command(lost),null);
    assert.equal(command(lost,nav),null);
    console.log("Verified scoped CLI selection, rendered highlight in one window, retry, denial and revocation");
  }
  const share=async(page,grant)=>{
    await button(page,"Review with host").click();
    await button(page,"Share this review").click();
    const modal=page.getByRole("dialog",{name:"Share review"});
    await modal.getByText(/Waiting for host approval/).waitFor().catch(async error=>{
      console.error("Review status",await modal.locator("[role=status]").textContent({timeout:500}));
      throw error;
    });
    const rows=await server.reviews();
    assert.equal(rows.length,1);
    const [context]=rows;
    assert.equal(context.subject,"reference");
    assert.equal(context.grant,null);
    assert.ok(!("key" in context));
    assert.ok((await modal.innerText()).includes(context.window.slice(0,10)));
    if(grant) {
      await checkout.currentModel(page,context.model);
      await server.grant(context.window,grant);
    }
    assert.equal(await tabs[1].locator("dialog[open]").count(),0);
    return context;
  };
  const decide=async(disposition,reason)=>{
    const [page]=tabs;
    await share(page,{role:"architect"});
    await page.getByLabel("Decision",{exact:true}).selectOption(disposition);
    await page.getByLabel("Reason",{exact:true}).fill(reason);
    const dialog=page.getByRole("dialog",{name:"Share review"});
    if(disposition==="redirect"){
      const attempts=[];
      let recorded;
      const interrupt=async route=>{
        const body=route.request().postDataJSON();
        if(body.action==="submit"){
          attempts.push(body.request);
          if(attempts.length===2){
            // Commit the decision, then lose the response on the way back.
            const response=await route.fetch();
            if(!response.ok())return route.fulfill({response});
            recorded=await response.json();
          }
          if(attempts.length<=2)return route.fulfill({status:503,body:"Unavailable"});
        }
        return route.continue();
      };
      await page.route("**/api",interrupt);
      await button(page,"Confirm decision").click();
      await button(page,"Retry decision").waitFor();
      assert.match(await dialog.getByRole("alert").innerText(),/Decision unconfirmed/);
      assert.equal(await page.getByLabel("Reason",{exact:true}).inputValue(),reason);
      await button(page,"Retry decision").click();
      await visible(reason);
      assert.ok(recorded?.revision);
      const draft=page.getByLabel("Reason",{exact:true});
      await draft.fill("A different decision");
      assert.ok(await button(page,"Confirm decision").isDisabled());
      await draft.fill(reason);
      await button(page,"Retry decision").click();
      await dialog.getByText("Decision recorded · r"+recorded.revision,{exact:true}).waitFor();
      await page.unroute("**/api",interrupt);
      assert.ok(attempts[0].request_id);
      assert.deepEqual(attempts,[attempts[0],attempts[0],attempts[0]]);
      assert.equal(inspect().revision,recorded.revision);
    }else await button(page,"Confirm decision").click();
    await dialog.getByText(/Decision recorded/).waitFor();
    await button(page,"Close").click();
    await visible(reason);
  };
  try {
    const correct="exports.accepts = ref => typeof ref === 'string' && ref.trim().length > 0;\n";
    for(const name of ["orders","payments"]){
      writeFileSync(join(cwd,name+".cjs"),correct);
      writeFileSync(join(cwd,name+".test.cjs"),[
        "const assert=require('node:assert/strict');",
        "const {accepts}=require('./"+name+".cjs');",
        "assert.equal(accepts('abc'),true);",
        "assert.equal(accepts(''),false);",
        "assert.equal(accepts(' '),false);"
      ].join("\n"));
    }
    writeFileSync(join(cwd,"payment-api.md"),"# Payment request\nOrders calls Payments with POST /v1/charges. Reject blank references.\n");
    writeFileSync(join(cwd,"inventory.cjs"),"exports.available = n => n > 0;\n");
    cli(["init"]);
    const pending=(...args)=>cli(["architecture","pending",...args]);
    assert.deepEqual(pending().unassigned??[],[]);
    const extra=Array.from({length:25},(_,i)=>"module-"+String(i).padStart(2,"0")+".cjs");
    for(const path of extra)writeFileSync(join(cwd,path),"exports.enabled = true;\n");
    writeFileSync(join(cwd,"orders.cjs"),correct+"// API entry\n");
    cli(["scan","."]);
    const first=pending();
    assert.equal(first.subjects.length,0);
    assert.ok(first.next_after_path);
    assert.deepEqual([...first.unassigned,...pending("--after-path",first.next_after_path).unassigned]
      .map(row=>row.path),[...extra,"orders.cjs"]);
    const {project_instance}=cli(["memory","status"]);
    const target={project_instance,agent_instance:"payments-reviewer",assignment:"1-reference"};
    const assigned=cli(["memory","update","--input","-"],{scope:"assignment",target,expected_revision:"0",
      change:{action:"admit",terms:{outcome:"Compare payment APIs",completion:"Check both services",constraints:"private-assignment"}}});
    const reviewer={target,assignment_revision:assigned.revision};
    const update=(detail,id,change)=>cli(["architecture","update","--input","-"],{reviewer,request:request(detail,id,change)});
    const component=name=>({title:name,boundary:{kind:"component"},evidence:[{path:name.toLowerCase()+".cjs",role:"implementation"}]});
    const edge={title:"Payment reference validation on POST /v1/charges",boundary:{kind:"relationship",from:"orders",to:"payments"},evidence:[
      {path:"orders.cjs",role:"caller"},{path:"payments.cjs",role:"handler"},{path:"payment-api.md",role:"contract"},
      {path:"orders.test.cjs",role:"test"},{path:"payments.test.cjs",role:"test"}]};
    for(const [id,scope] of Object.entries({orders:component("Orders"),payments:component("Payments"),inventory:component("Inventory"),reference:edge})){
      const detail=inspect(id,scope), proposal={action:"propose",scope};
      const receipt=update(detail,"propose-"+id,proposal);
      assert.deepEqual(receipt,update(detail,"propose-"+id,proposal));
      assert.equal(inspect(id).state,"pending");
    }
    const report=finding=>({action:"assess",assessment:{finding,recommendation:"Use the contract examples",
      alternatives:"A shared library couples releases",tags:["contracts","dry"],outcome:{kind:"finding",impact:"high",confidence:"reproduced"}}});
    const inventory=inspect("inventory"),payments=inspect("payments");
    assert.deepEqual(pending("--after-path",first.next_after_path).unassigned.map(row=>row.path),extra.slice(24));
    update(inspect(),"claim-first",{action:"claim"});
    // Read the same model before any listener, browser or embedded server exists.
    const headless=cli(["architecture","overview"]);
    assert.equal(headless.project_instance,project_instance);
    assert.equal(headless.subjects.find(row=>row.subject==="orders").revision,inspect("orders").revision);
    await launch();
    await checkQuestion(await server.admit(target,assigned.revision));
    await checkConnection(await server.admit(target,assigned.revision));
    await visible("In review · r5");
    const health=tabs[0].locator("#health");
    const graph=await health.getAttribute("title");
    assert.ok(graph);
    // Keep diagnostic identifiers out of the spoken checkout status.
    assert.equal(await health.getByRole("status").getAttribute("title"),null);
    assert.ok(!(await health.getByRole("status").ariaSnapshot()).includes(graph));
    const monitor=await browser.newPage({viewport:{width:1440,height:940},reducedMotion:"reduce"});
    monitor.on("pageerror",error=>errors.push(error.message));
    monitor.setDefaultTimeout(10000);
    await monitor.goto(server.url);
    await button(monitor,"Architecture Monitor").click();
    const count=value=>monitor.locator(".openCount").filter({hasText:new RegExp("^"+value+"$")}).waitFor();
    await count("—");
    const announcements=monitor.locator('#monitorStatus[role="status"]');
    assert.match(await announcements.textContent(),/Open count unavailable/);
    const assessed=update(inspect(),"assess-first",report("Both services reject blank input"));
    await visible("Both services reject blank input");
    await count(1);
    const audit=cli(["architecture","monitor","--impact","high","--confidence","reproduced"]);
    assert.equal(audit.open,1);
    assert.equal(audit.topics.dry.open,1);
    assert.equal(audit.topics.contracts.open,1);
    assert.equal(audit.trend.length,1);
    const ctl=name=>monitor.locator('[data-control="'+name+'"]');
    const selected=async name=>{
      const choice=monitor.locator('[data-control="'+name+'"][aria-pressed=true]');
      await choice.waitFor();
      assert.ok(await choice.evaluate(b=>document.activeElement===b));
    };
    const dryTopic=await ctl("breakdown-dry").textContent();
    const topic=await ctl("tag-dry").getAttribute("aria-label");
    assert.ok(topic.replace(",","").startsWith(await ctl("tag-dry").textContent()));
    assert.match(topic,/DRY, 1 open · Pending, 1 assessed, 1 pending, Impact 1 high, Confidence 1 reproduced, Last check .+/);
    await ctl("tag-dry").press("Enter");
    await selected("tag-dry");
    const liveCount=await announcements.textContent();
    assert.match(liveCount,/.+, Live, DRY, 1 open finding$/);
    await monitor.context().setOffline(true);
    await announcements.filter({hasText:"Disconnected · waiting for verified evidence"}).waitFor({state:"attached"});
    assert.equal(await monitor.locator(".openCount").count(),0);
    await monitor.context().setOffline(false);
    await selected("tag-dry");
    assert.equal(await announcements.textContent(),liveCount);
    await ctl("coverage").press("Enter");
    assert.equal(await ctl("tag-dry").isVisible(),false);
    assert.equal(await ctl("breakdown-dry").getAttribute("aria-label"),topic);
    await monitor.setViewportSize({width:420,height:818});
    await ctl("breakdown-contracts").press("Enter");
    await selected("breakdown-contracts");
    assert.ok(await ctl("breakdown-contracts").evaluate(b=>{
      const table=b.closest(".changeTable"),row=b.closest("tr").getBoundingClientRect();
      return table.scrollWidth<=table.clientWidth && row.top>=table.getBoundingClientRect().top &&
        row.bottom<=table.getBoundingClientRect().bottom;
    }));
    await monitor.setViewportSize({width:1440,height:940});
    assert.match(await announcements.textContent(),/Live, Contracts, 1 open finding$/);
    await ctl("breakdown-dry").press("Enter");
    await selected("breakdown-dry");
    await ctl("coverage").press("Enter");
    await ctl("tag-dry").waitFor();
    await ctl("filters").click();
    await monitor.getByRole("combobox",{name:"Impact",exact:true}).selectOption("high");
    await ctl("apply").click();
    await monitor.getByText("Filters · high",{exact:true}).waitFor();
    await ctl("filters").click();
    await ctl("finding-reference").click();
    const reportDetails=ctl("finding-reference").locator("..");
    assert.ok((await reportDetails.innerText()).includes("r"+assessed.revision+" · "+audit.opportunities[0].agent));
    await button(monitor,"Show in architecture").click();
    await inspector(monitor).getByText("Both services reject blank input",{exact:true}).first().waitFor();
    assert.ok((await inspector(monitor).innerText()).includes(dryTopic));
    await button(monitor,"Back to finding").click();
    await button(monitor,"Show in architecture").waitFor();
    await monitor.getByText("Potential improvement",{exact:true}).waitFor();
    await ctl("finding-reference").press("Shift+F10");
    assert.ok(await ctl("review-reference").evaluate(b=>document.activeElement===b));
    await ctl("review-reference").press("Enter");
    const proposal=monitor.getByRole("dialog",{name:"Review proposal"});
    await proposal.getByText("Both services reject blank input",{exact:true}).waitFor();
    assert.equal(await proposal.getByLabel("Requested change").inputValue(),"Use the contract examples");
    assert.equal(await button(proposal,"Apply").count(),0);
    await button(proposal,"Close").click();
    await button(monitor,"Back to finding").click();
    await button(monitor,"Discuss").click();
    await monitor.locator('[data-key="@reference"][aria-pressed=true]').waitFor();
    assert.match(await monitor.getByLabel("Question",{exact:true}).inputValue(),/Discuss the assessment.*POST/);
    await button(monitor,"Back to finding").click();
    await button(monitor,"Learn").click();
    await monitor.getByText(/No current observations/).waitFor();
    await ctl("construction").press("Enter");
    await monitor.getByText(/A Factory helps/).waitFor();
    await button(monitor,"Back to findings").click();
    await monitor.getByText("Filters · high",{exact:true}).waitFor();
    await button(monitor,"Show in architecture").waitFor();
    const point=await ctl("point-"+assessed.revision).getAttribute("aria-label");
    assert.match(point,/^r[0-9]+, Reported, .+, 1 open$/);
    await ctl("point-"+assessed.revision).press("Enter");
    await selected("point-"+assessed.revision);
    const spoken=await announcements.textContent();
    assert.ok(spoken.includes("History r"+assessed.revision+", DRY, Filters · high, 1 open finding"));
    await button(monitor,"Return to Live").press("Enter");
    await ctl("table").press("Enter");
    assert.equal(await monitor.locator(".historyPlot").isVisible(),false);
    const revision="revision-"+assessed.revision;
    assert.equal(await ctl(revision).getAttribute("aria-label"),point);
    await ctl(revision).press("Enter");
    await selected(revision);
    assert.equal(await announcements.textContent(),spoken);
    await button(monitor,"Return to Live").waitFor();
    await monitor.getByText(/high impact · Historical/).waitFor();
    assert.equal(await button(monitor,"Show in architecture").count(),0);
    assert.equal(await tabs[0].locator("#health").getAttribute("title"),graph);
    const draft=await share(tabs[0],{role:"architect"});
    const reason=tabs[0].getByLabel("Reason",{exact:true});
    await reason.fill("private-judgment");
    await server.revoke(draft.window);
    await tabs[0].getByText(/Sharing has ended/).waitFor();
    assert.equal(await reason.inputValue(),"private-judgment");
    await reason.fill("private-judgment revised");
    assert.ok(await button(tabs[0],"Confirm decision").isDisabled());
    await button(tabs[0],"Close").click();
    await decide("exception","Keep both validators while services deploy separately");
    const old=inspect();
    assert.equal(old.state,"exception");
    await monitor.locator(".monitor .heading").filter({hasText:"Open finding"}).waitFor();
    assert.equal(cli(["architecture","monitor","--at",assessed.revision]).trend.length,1);
    assert.equal(await monitor.locator(".changeTable tbody tr").first().isVisible(),true);
    await count(1);
    await button(monitor,"Return to Live").click();
    await count(0);
    assert.equal(await ctl("tag-dry").getAttribute("aria-pressed"),"true");
    assert.equal(await monitor.locator(".opportunities details").count(),0);
    await monitor.locator(".changeTable td").getByText("Exception",{exact:true}).waitFor();
    await ctl("filters").click();
    await ctl("search").fill("draft still being typed");
    for(let i=0;i<8;i++)writeFileSync(join(cwd,"orders.cjs"),"exports.accepts = ref => typeof ref === 'string'; // "+i+"\n");
    await visible("Needs reassessment · r"+old.revision);
    await ctl("tag-dry").filter({hasText:"Stale"}).waitFor();
    assert.equal(await ctl("search").inputValue(),"draft still being typed");
    assert.ok(await ctl("search").evaluate(input=>document.activeElement===input));
    await ctl("filters").click();
    await visible("Keep both validators while services deploy separately");
    assert.notEqual(await tabs[0].locator("#health").getAttribute("title"),graph);
    assert.equal(inspect("inventory").evidence_revision,inventory.evidence_revision);
    assert.notEqual(inspect("payments").evidence_revision,payments.evidence_revision);
    assert.equal(inspect("payments").impact.reason,"scope");
    assert.equal(cli(["architecture","pending"]).subjects.filter(s=>s.subject==="reference").length,1);
    const [page]=tabs;
    const guide=await server.admit(target,assigned.revision);
    await checkGuidance(guide,inspect());
    let sequence=0;
    const lane=await server.admit(target,assigned.revision);
    const agent=recipient(lane.binding);
    const grant={role:"agent",session:lane.binding.session};
    await lane.observe({sequence:++sequence,status:"active",file:"orders.cjs",current:"Compare contract",open:[]});
    const close=()=>button(page,"Stop sharing").click();
    const claim=request(inspect(),"claim-again",{action:"claim"});
    const revoked=await share(page,grant);
    await server.revoke(revoked.window);
    await assert.rejects(agent.review(revoked.window,claim),{status:403});
    await close();
    const claiming=await share(page,grant);
    await assert.rejects(server.verify(claiming.window,claim),{status:403});
    const receipt=await agent.review(claiming.window,claim);
    assert.deepEqual(receipt,await agent.review(claiming.window,claim));
    await visible("In review · r"+receipt.revision);
    await close();
    const holding=inspect();
    await lane.observe({sequence:++sequence,status:"active",file:"payments.cjs",current:"Review results",open:[]});
    const assessing=await share(page,grant);
    await assert.rejects(agent.review(assessing.window,request(holding,"decide-self",
      {action:"decide",disposition:"accept",reason:"private-judgment"})),{status:409});
    await checkout.currentModel(page,assessing.model);
    await agent.review(assessing.window,request(holding,"assess-again",report("Orders accepts blank input")));
    await visible("Orders accepts blank input");
    await close();
    const tests=["orders.test.cjs","payments.test.cjs"];
    const checkTest=file=>spawnSync(process.execPath,[file],{cwd,timeout:5000}).status;
    assert.deepEqual(tests.map(checkTest),[1,0]);
    const pendingChecks=inspect();
    const failed=await share(page,{role:"verifier"});
    await server.verify(failed.window,request(pendingChecks,"failed",{action:"verify",tests,passed:false,summary:"Orders failed the blank example"}));
    await visible("Orders failed the blank example");
    await ctl("tag-dry").filter({hasText:"Failed"}).waitFor();
    await count(1);
    await monitor.setViewportSize({width:420,height:880});
    assert.ok(await monitor.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    await close();
    await decide("redirect","Check whitespace on both sides");
    writeFileSync(join(cwd,"orders.cjs"),correct);
    await visible("Previous assessment");
    update(inspect(),"final-claim",{action:"claim"});
    update(inspect(),"final-assessment",report("Both services trim the reference"));
    await visible("Both services trim the reference");
    await decide("accept","Both boundaries enforce the same rule");
    assert.deepEqual(tests.map(checkTest),[0,0]);
    const accepted=inspect();
    const verifying=await share(page,{role:"verifier"});
    const result={action:"verify",tests,passed:true,summary:"Both contract tests passed"};
    await assert.rejects(server.verify(verifying.window,request(accepted,"partial",{...result,tests:tests.slice(1)})),{status:409});
    await checkout.currentModel(page,verifying.model);
    const verified=await server.verify(verifying.window,request(accepted,"verified",result));
    await visible("Verified · r"+verified.revision);
    await count(0);
    const series=cli(["architecture","monitor","--topic","dry"]);
    assert.deepEqual(series.trend.map(p=>[p.change,p.open]),[["reported",1],["exception",0],["reopened",1],["failed",1],["fixed",0]]);
    // Two targets of one caller should fit side by side without a manual zoom.
    const availability={title:"Check available stock",boundary:{kind:"relationship",from:"orders",to:"inventory"},
      evidence:[{path:"orders.cjs",role:"caller"},{path:"inventory.cjs",role:"handler"}]};
    update(inspect("stock-check",availability),"propose-stock-check",{action:"propose",scope:availability});
    await button(monitor,"Architecture").click();
    const stockLink=monitor.locator('[data-key="@stock-check"]');
    await stockLink.waitFor();
    assert.ok(await stockLink.evaluate(node=>node.scrollHeight<=node.clientHeight+1),"A short diagonal label was clipped");
    const visiblePair=count=>monitor.waitForFunction(count=>{
      const pane=document.querySelector("#viewport");
      if(!pane || pane.querySelectorAll(".entity").length!==count) return false;
      const frame=pane.getBoundingClientRect();
      const x=frame.left+pane.clientLeft,y=frame.top+pane.clientTop;
      return ["orders","inventory","payments"].every(key=>{
        const box=pane.querySelector('[data-key="'+key+'"]')?.getBoundingClientRect();
        return box && box.left>=x && box.right<=x+pane.clientWidth && box.top>=y && box.bottom<=y+pane.clientHeight;
      });
    },count);
    await visiblePair(3);
    // Adding a third branch must not push the first two off opposite edges.
    const shipping={...component("Shipping"),evidence:[{path:extra[1],role:"implementation"}]};
    const delivery={title:"Check delivery",boundary:{kind:"relationship",from:"orders",to:"shipping"},
      evidence:[{path:"orders.cjs",role:"caller"},{path:extra[1],role:"handler"}]};
    update(inspect("shipping",shipping),"propose-shipping",{action:"propose",scope:shipping});
    update(inspect("delivery",delivery),"propose-delivery",{action:"propose",scope:delivery});
    await monitor.locator('[data-key="@delivery"]').waitFor();
    await visiblePair(4);
    // The preview should leave adjacent links and their targets clickable.
    for(const target of [stockLink,monitor.locator('.entity[data-key="inventory"]')]){
      await monitor.locator('.entity[data-key="orders"]').hover();
      await monitor.getByRole("region",{name:"Saved context"}).getByText("Orders",{exact:true}).waitFor();
      await target.click();
      assert.equal(await target.getAttribute("aria-pressed"),"true");
    }
    await button(monitor,"Architecture Monitor").click();
    await button(monitor,"Learn").click();
    const lesson={finding:"Inventory checks availability in one place.",tags:["dry"],outcome:{kind:"observation"},
      recommendation:"Keep a single lookup.",alternatives:"Each caller could repeat the query."};
    update(inspect("inventory"),"inventory-claim",{action:"claim"});
    update(inspect("inventory"),"inventory-design",{action:"assess",assessment:lesson});
    const observed=cli(["architecture","monitor","--status","observed"]);
    assert.equal(observed.observations[0].subject,"inventory");
    assert.equal(observed.open,0);
    assert.deepEqual(observed.opportunities,[]);
    await ctl("finding-inventory").click();
    await monitor.getByText(lesson.recommendation).waitFor();
    await ctl("readiness").click();
    assert.ok(await monitor.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    await button(monitor,"Discuss").click();
    await monitor.locator('[data-key="inventory"][aria-pressed=true]').waitFor();
    assert.match(await monitor.getByLabel("Question",{exact:true}).inputValue(),/Discuss the assessment of Inventory/);
    await button(monitor,"Back to Learn").click();
    await monitor.getByText(lesson.recommendation).waitFor();
    await monitor.getByText(/Delay startup/).waitFor();
    writeFileSync(join(cwd,"inventory.cjs"),"exports.available = n => n >= 1;\n");
    await monitor.getByText(/No current observations/).waitFor();
    assert.equal(await ctl("finding-inventory").count(),0);
    assert.equal(cli(["architecture","monitor","--status","observed"]).checked,0);
    await close();
    // Linked by parent ID only. A matching name or file does not create a child.
    const child={...component("Inventory"),title:"Availability",boundary:{kind:"component",parent:"inventory"}};
    const proposed=update(inspect("available",child),"propose-available",{action:"propose",scope:child});
    const branch=page.locator('.entity[data-key="inventory"]');
    const nested=page.locator('.entity[data-key="available"]');
    const leaf=page.locator('.outline .leaf[data-subject="available"]');
    await button(page,"Expand Inventory").waitFor();
    assert.equal(await nested.count(),0);
    assert.ok(await leaf.isHidden());
    await branch.press("Enter");
    await inspector(page).getByRole("heading",{name:"Inventory",exact:true}).waitFor();
    await button(page,"Share selection").waitFor();
    assert.equal(await nested.count(),0);
    await button(page,"Open Inventory").press("Enter");
    await nested.waitFor();
    assert.ok(await inspector(page).isHidden());
    assert.equal(await page.locator(".entity").count(),1);
    assert.equal(await nested.locator("code").innerText(),"inventory.cjs");
    assert.equal(await page.locator("#source[open]").count(),0);
    await button(page,"← Back").click();
    assert.equal(await branch.getAttribute("aria-pressed"),"true");
    await button(page,"Collapse Inventory").click();
    const search=page.getByRole("searchbox",{name:"Filter outline"});
    await search.fill("avail");
    await button(page,"Inventory / Availability").click();
    await nested.waitFor();
    assert.equal(await nested.getAttribute("aria-pressed"),"true");
    assert.equal(await search.inputValue(),"");
    await button(page,"Show details").click();
    await inspector(page).getByText("Pending review · r"+proposed.revision,{exact:true}).first().waitFor();
    await button(page,"← Back").click();
    await branch.press("Enter");
    await nested.waitFor();
    await button(page,"← Back").click();
    await branch.click();
    assert.ok(await inspector(page).isHidden());
    await button(page,"Explain").click();
    await page.getByRole("region",{name:"Explain Inventory"}).waitFor();
    await button(page,"Back to details").click();
    await button(page,"Hide details").click();
    await branch.dblclick();
    await nested.waitFor();
    await button(page,"← Back").click();
    const scale=page.locator(".magnification");
    const scaleBefore=await scale.innerText();
    await page.locator("#viewport").dispatchEvent("wheel",{deltaY:-120});
    assert.equal(await scale.innerText(),scaleBefore);
    await button(page,"Open Inventory layer").click();
    await nested.waitFor();
    await lane.observe({sequence:++sequence,status:"active",file:"inventory.cjs",current:"Review availability",open:[]});
    await page.locator(".lane").filter({hasText:"Review availability"}).waitFor({state:"attached"});
    await nested.click();
    await button(page,"Explain").click();
    await page.getByLabel("Steering key").fill(await server.steering());
    await button(page,"Review question").click();
    await button(page,"Send question").click();
    await page.getByText("Queued · awaiting agent",{exact:true}).waitFor();
    const leafMail=await agent.claim();
    assert.equal(leafMail.draft.element,"available");
    assert.deepEqual(leafMail.draft.question,{target:{kind:"component"},source:"inventory.cjs"});
    await agent.acknowledge(leafMail.id);
    await button(page,"← Back").click();
    const leafAnswer={observations:"Availability belongs to Inventory.",source:"inventory.cjs",
      intent:"Determine stock.",interpretation:"Isolate the read.",unknowns:"Freshness is unspecified."};
    await agent.answer(leafMail.id,leafAnswer);
    assert.equal(await page.getByText(leafAnswer.observations).count(),0);
    await button(page,"Open Inventory layer").click();
    await nested.click();
    await button(page,"Explain").click();
    await page.getByText(leafAnswer.observations).waitFor();
    await button(page,"Back to details").click();
    await nested.dispatchEvent("wheel",{deltaY:-120});
    assert.equal(await nested.count(),1,"a leaf stays in Components");
    await nested.dispatchEvent("wheel",{deltaY:120});
    await branch.waitFor();
    assert.equal(await branch.getAttribute("aria-pressed"),"true");
    assert.equal(await scale.innerText(),scaleBefore);
    // Opposite momentum in the same gesture cannot reopen the component.
    await branch.dispatchEvent("wheel",{deltaY:-120});
    assert.equal(await nested.count(),0);
    await branch.hover();
    await page.waitForTimeout(300);
    await page.mouse.wheel(0,-120);
    await nested.waitFor();
    await button(page,"← Back").click();
    assert.equal(await tabs[1].locator('.entity[data-key="available"]').count(),0);
    // An internal connection belongs inside this branch, even on a paged model.
    const lookup={title:"Check available stock for an order",boundary:{kind:"relationship",from:"inventory",to:"available"},
      evidence:[{path:"inventory.cjs",role:"handler"}]};
    update(inspect("lookup",lookup),"propose-lookup",{action:"propose",scope:lookup});
    // A single column has room for a two-line label on the vertical link.
    await button(page,"Open Inventory layer").click();
    const vertical=page.locator('.connector[data-key="@lookup"]');
    await vertical.waitFor();
    assert.ok(await vertical.evaluate(node=>node.scrollHeight<=node.clientHeight+1),
      "Centering the connection clipped a label that fits the card width");
    await button(page,"← Back").click();
    const resultLink={...lookup,title:"Return availability",boundary:{kind:"relationship",from:"available",to:"inventory"}};
    const requestLink={...availability,title:"Request availability",boundary:{kind:"relationship",from:"orders",to:"available"}};
    update(inspect("result",resultLink),"propose-result",{action:"propose",scope:resultLink});
    update(inspect("request",requestLink),"propose-request",{action:"propose",scope:requestLink});
    await button(monitor,"Back to findings").click();
    for(const id of ["lookup","result"]){
      const finding="Review "+id+" in Inventory";
      update(inspect(id),"claim-"+id,{action:"claim"});
      update(inspect(id),"assess-"+id,report(finding));
      await ctl("finding-"+id).click();
      await ctl("show-"+id).click();
      await monitor.locator('[data-key="@'+id+'"][aria-pressed=true]').waitFor();
      await monitor.locator("#tools .route").getByText("Inventory",{exact:true}).waitFor();
      await inspector(monitor).getByText(finding,{exact:true}).waitFor();
      await button(monitor,"Back to finding").click();
    }
    await monitor.close();
    const internal=page.locator('[data-key="@lookup"]');
    async function checkLayer(){
      await button(page,"Open Inventory layer").click();
      await internal.waitFor();
      await nested.waitFor();
      assert.equal(await button(page,"Open Inventory layer").count(),0);
      assert.equal(await branch.locator("small").innerText(),"Parent");
      await branch.click();
      await branch.press("Enter");
      await branch.dispatchEvent("wheel",{deltaY:-120});
      assert.equal(await branch.getAttribute("aria-pressed"),"true");
      assert.equal(await button(page,"Open Inventory").count(),0);
      const caller=page.locator('.entity.related[data-key="orders"]');
      await caller.getByText("Related component").waitFor();
      await caller.click();
      await inspector(page).getByText("orders.cjs",{exact:true}).first().waitFor();
      await button(page,"Hide details").click();
      await internal.click();
      assert.equal(await internal.getAttribute("aria-pressed"),"true");
      await lane.observe({sequence:++sequence,status:"active",file:"orders.cjs",current:"Review caller",open:[]});
      await page.locator('.entity.activity[data-key="orders"]').waitFor();
      if(!await page.locator(".lanes").evaluate(el=>el.open)) await page.locator(".lanes summary").click();
      await page.locator(".lane").filter({hasText:"Review caller"}).click();
      await button(page,"Follow agent").click();
      await page.locator('.entity.related.followed[data-key="orders"]').waitFor();
      assert.equal(await internal.getAttribute("aria-pressed"),"true");
      assert.equal(await page.locator("#tools .route b").innerText(),"Inventory");
      await button(page,"Following").click();
      await button(page,"← Back").click();
      await page.locator('.entity[data-key="inventory"][aria-pressed=true]').waitFor();
      assert.equal(await internal.count(),0);
      assert.equal(await page.locator('[data-key="@result"]').count(),0);
      await page.locator('[data-key="@request"]').waitFor();
      assert.equal(await nested.locator("small").innerText(),"In Inventory");
    }
    await checkLayer();
    await button(page,"More view options").click();
    await button(page,"All levels").click();
    const routed=page.locator('.connector[data-key="@request"]');
    await routed.waitFor();
    assert.ok(await routed.evaluate(node=>node.scrollHeight<=node.clientHeight+1),"A short label above a row was clipped");
    await button(page,"More view options").click();
    await button(page,"Top level").click();
    // The relationship sorts past its components. Only one window changes pages.
    const stock=component("Inventory");
    for(let i=0;i<12;i++){
      const id="stock-"+i;
      update(inspect(id,stock),"propose-"+id,{action:"propose",scope:stock});
    }
    const remote="transfer";
    update(inspect(remote,edge),"propose-transfer",{action:"propose",scope:edge});
    const section={...stock,title:"Warehouse"};
    update(inspect("z-section",section),"propose-section",{action:"propose",scope:section});
    const bin={...stock,title:"Bin",boundary:{kind:"component",parent:"z-section"},
      evidence:[{path:extra[0],role:"implementation"}]};
    update(inspect("a-item",bin),"propose-bin",{action:"propose",scope:bin});
    // The parent and child sort onto different pages. A keyset boundary is never a root.
    await button(page,"Expand Warehouse").waitFor();
    await checkLayer();
    const desktop=page.viewportSize();
    await page.setViewportSize({width:420,height:800});
    const tasksTab=page.getByRole("button",{name:"Agents & Tasks",exact:true});
    assert.equal(await tasksTab.innerText(),"Tasks");
    await page.locator(".outline:not([open]) summary").click();
    await search.fill("Bin");
    await button(page,"Warehouse / Bin").press("Enter");
    const item=page.locator('.entity[data-key="a-item"]');
    await item.waitFor();
    assert.equal(await item.getAttribute("aria-pressed"),"true");
    assert.equal(await page.locator(".entity").count(),1);
    assert.equal(await tabs[1].locator('.entity[data-key="a-item"]').count(),0);
    await assertOutlineFocus(item);
    await page.keyboard.press("Escape");
    await page.setViewportSize(desktop);
    await button(page,"← Back").click();
    await page.locator('.entity[data-key="z-section"][aria-pressed=true]').waitFor();
    // Resolve the hidden child across pages. A file shared by many proposals is ambiguous.
    await lane.observe({sequence:++sequence,status:"active",file:extra[0],current:"Review shelf",open:[]});
    await page.locator('.entity.activity[data-key="z-section"]').waitFor();
    await page.locator('.leaf[data-subject="z-section"] .workerCount').waitFor();
    await lane.observe({sequence:++sequence,status:"active",file:"inventory.cjs",current:"Review inventory",open:[]});
    await page.locator(".lane").filter({hasText:"Ambiguous"}).waitFor({state:"attached"});
    assert.equal(await page.locator(".entity.activity").count(),0);
    await lane.observe({sequence:++sequence,status:"idle",open:[]});
    await button(page,"Previous subjects").click();
    await page.locator('[data-key="@reference"]').waitFor();
    await search.fill("Bin");
    await button(page,"Warehouse / Bin").click();
    await item.focus();
    const moved={...child,title:"Reserved stock"};
    const previous=inspect("a-item",moved);
    update(previous,"relocate-bin",{action:"propose",scope:moved});
    await page.locator('.entity[data-key="a-item"][aria-pressed=true]').getByText("Reserved stock").waitFor();
    await button(page,"Inventory / Reserved stock").waitFor();
    assert.ok(await item.evaluate(button=>button===document.activeElement));
    const timeline=cli(["architecture","history"]);
    const latestChange=timeline.entries[0];
    assert.equal(latestChange.title,moved.title);
    assert.equal(latestChange.agent,target.agent_instance);
    assert.ok(!JSON.stringify(timeline).includes(target.assignment));
    assert.ok(latestChange.origin.generation);
    assert.equal(latestChange.change.action,"revised");
    const past=cli(["architecture","history","--at",previous.revision]);
    assert.equal(past.entries.find(entry=>entry.subject==="a-item").title,bin.title);
    assert.equal(past.entries.find(entry=>entry.subject==="a-item").boundary.parent,"z-section");
    assert.equal(cli(["architecture","history","a-item"])[0].revision,latestChange.revision);
    const liveScale=await page.locator(".magnification").textContent();
    await button(page,"History").click();
    const history=page.getByRole("dialog",{name:"Architecture history"});
    await history.locator(".recorded li").filter({hasText:moved.title}).waitFor();
    await history.getByText("Before · Bin · In Warehouse",{exact:true}).waitFor();
    await history.getByText("Agent "+latestChange.agent+" · ").waitFor();
    await history.locator("[data-changed]").filter({hasText:"In Inventory"}).waitFor();
    const seek=history.getByRole("slider",{name:"Revision on this page"});
    await button(page,"Play page").click();
    await button(page,"Pause").click();
    assert.equal(await seek.inputValue(),"0");
    await seek.press("End");
    await history.locator(".recorded li").filter({hasText:moved.title}).waitFor();
    for(let i=0;i<3;i++)await seek.press("ArrowLeft");
    const play=button(page,"Play page");
    await play.click();
    const warehouse=history.locator(".recorded [data-changed]").filter({hasText:"Warehouse"});
    await warehouse.waitFor();
    const stopped="Revision "+timeline.entries[2].revision;
    assert.equal(await seek.getAttribute("aria-valuetext"),stopped);
    assert.ok(await button(page,"Pause").isVisible());
    await recheck(page,async()=>{
      await history.getByText("Verifying checkout…",{exact:true}).waitFor();
      assert.equal(await seek.isVisible(),false);
    });
    // Confirmation restores the same revision. Only a reader can resume playback.
    await warehouse.waitFor();
    assert.ok(await play.isVisible());
    assert.equal(await seek.getAttribute("aria-valuetext"),stopped);
    await play.click();
    await history.locator(".recorded li").filter({hasText:"In Warehouse"}).waitFor();
    await history.locator(".recorded li").filter({hasText:moved.title}).waitFor();
    await button(page,"Play page").waitFor();
    await history.locator('[data-revision="'+previous.revision+'"]').press("Enter");
    await history.locator(".recorded li").filter({hasText:"In Warehouse"}).waitFor();
    assert.equal(await history.locator(".recorded").getByText(moved.title,{exact:true}).count(),0);
    assert.equal(await history.getByText("Before · Bin · In Warehouse",{exact:true}).count(),0);
    assert.equal(await history.locator("textarea,[data-key]").count(),0);
    assert.equal(await tabs[1].getByRole("dialog").count(),0);
    await button(page,"Older changes").press("Enter");
    await button(page,"Newer changes").waitFor();
    assert.ok(await button(page,"Newer changes").evaluate(b=>b===document.activeElement));
    await button(page,"Return to Live").click();
    assert.equal(await page.locator(".magnification").textContent(),liveScale);
    assert.equal(await item.getAttribute("aria-pressed"),"true");
    assert.equal(cli(["architecture","history"]).entries[0].revision,latestChange.revision);
    await button(page,"← Back").click();
    await page.locator('.entity[data-key="inventory"][aria-pressed=true]').waitFor();
    // Hide the claimant beyond the visible assignment list, then revoke its claim.
    for(let i=0;i<32;i++) cli(["memory","update","--input","-"],{
      scope:"assignment",target:{...target,agent_instance:"inventory-"+i},expected_revision:"0",
      change:{action:"admit",terms:{outcome:"Check inventory",completion:"Review counts"}}
    });
    await button(page,"Next subjects").click();
    const transfer=page.locator('[data-key="@transfer"]');
    await transfer.click();
    await button(page,"Review with host").waitFor();
    for(const id of ["orders","payments"]) await page.locator('[data-key="'+id+'"]').waitFor();
    assert.equal(await tabs[1].locator('[data-key="@transfer"]').count(),0);
    await tabs[1].locator('[data-key="@reference"]').waitFor();
    const claimed=update(inspect(remote),"claim-transfer",{action:"claim"});
    await inspector(page).getByText("In review · r"+claimed.revision,{exact:true}).first().waitFor();
    cli(["memory","update","--input","-"],{scope:"assignment",target,expected_revision:assigned.revision,
      change:{action:"revise",terms:{outcome:"Review refunds",completion:"Check refunds"}}});
    await inspector(page).getByText("Pending review · r"+claimed.revision,{exact:true}).first().waitFor();
    await button(page,"Previous subjects").click();
    await page.locator('[data-key="@reference"]').waitFor();
    writeFileSync(join(cwd,"atlas.architecture.json"),"{broken");
    const warning=page.locator("#tools .warn").filter({hasText:"Invalid catalog"});
    await warning.waitFor();
    assert.ok(await page.locator('[data-key="@reference"]').isVisible());
    // The catalog already uses the full allowance of 100 selectors over 64 files.
    const views=["a","b"].map((id,part)=>({id,kind:"system",title:"Authored "+id,
      elements:Array.from({length:50},(_,i)=>{
        const path="part-"+((i+part*50)%64)+".cjs";
        writeFileSync(join(cwd,path),"exports.ready=true;\n");
        return {id:id+i,label:path,source:{path}};
      }),edges:[]}));
    writeFileSync(join(cwd,"atlas.architecture.json"),JSON.stringify({version:1,root_view:"a",views}));
    // Publishing 64 new source files together can exceed the observer's incremental limit.
    cli(["scan","."]);
    const options=button(page,"More view options");
    const types=page.getByRole("group",{name:"Diagram type"});
    await types.getByRole("button",{name:"Authored a"}).waitFor();
    assert.equal(await warning.count(),0);
    assert.equal(await button(page,"Components").getAttribute("aria-pressed"),"true");
    const about=button(page,"About this view");
    async function refreshToolbar(step,expected) {
      const current=await page.locator("#health").getAttribute("title");
      writeFileSync(join(cwd,extra[4]),"exports.state = "+step+";\n");
      await page.waitForFunction(old=>{
        const revision=document.querySelector("#health").title;
        return revision && revision!==old && document.querySelector("#healthText").textContent==="Current";
      },current);
      // Resolve the role and focus together. A heartbeat can replace a node between lookup and evaluation.
      await expected.and(page.locator(":focus")).waitFor();
    }
    await options.press("Enter");
    await about.waitFor();
    await about.focus();
    await refreshToolbar(1,about);
    await page.keyboard.press("Escape");
    await about.waitFor({state:"hidden"});
    await options.and(page.locator(":focus")).waitFor();
    await refreshToolbar(2,options);
    assert.ok(await about.isHidden());
    const findControl=button(page,"Find in diagram");
    await findControl.focus();
    await refreshToolbar(3,findControl);
    // An unchanged heartbeat replaces the selected checkout without redrawing the picker.
    await page.waitForResponse(r=>r.url().endsWith("/api") &&
      r.request().postDataJSON().op==="workspace" && r.ok());
    await button(page,"Authored a").click();
    await page.locator('[data-key="a49"]').waitFor();
    await button(page,"Authored b").click();
    await page.locator('[data-key="b49"]').waitFor();
    await button(page,"← Back").click();
    await page.locator('[data-key="a49"]').waitFor();
    await button(page,"← Back").click();
    await page.locator('[data-key="@reference"]').waitFor();
    await button(page,"Authored b").click();
    await button(page,"Components").click();
    await page.locator('[data-key="@reference"]').waitFor();
    await server.close();
    assert.equal(inspect().state,"verified");
    assert.equal(cli(["architecture","pending"]).subjects.some(s=>s.subject==="reference"),false);
    assert.deepEqual(errors,[]);
  } finally {
    await browser?.close();
    await server?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}
check().catch(error=>{console.error(error);process.exitCode=1;});
