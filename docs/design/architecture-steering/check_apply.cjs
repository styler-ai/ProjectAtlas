"use strict";
// This host changes one local file only after a new, committed start. The
// recipient and verifier are independent of the two browser windows.
const assert=require("node:assert/strict");
const { execFileSync,spawnSync }=require("node:child_process");
const { writeFileSync,rmSync }=require("node:fs");
const { join }=require("node:path");
const { chromium }=require("playwright");
const { startCenter,recipient }=require("../../../plugins/projectatlas/scripts/center-host.cjs");
const {executable}=require("./native.cjs")();
const checkout=require("./checkout.cjs");

async function check(){
  const cwd=checkout("atlas-apply-");
  const button=(p,name)=>p.getByRole("button",{name,exact:true});
  const cli=(args,data,binding)=>JSON.parse(execFileSync(executable,["--format","json",...args],
    {cwd,env:binding?{...process.env,PROJECTATLAS_CENTER_BINDING:JSON.stringify(binding)}:process.env,
      input:JSON.stringify(data),timeout:30000,encoding:"utf8"}));
  const file=join(cwd,"policy.cjs"), test="policy.test.cjs";
  const subject="limits";
  const scope={title:"Request limits",boundary:{kind:"component"},evidence:[
    {path:"policy.cjs",role:"implementation"},{path:test,role:"test"}]};
  const inspect=(...args)=>cli(["architecture","inspect",subject,...args],args.length?scope:undefined);
  const review=({project_instance,revision:expected_revision,evidence_revision},request_id,change)=>
    ({subject,project_instance,expected_revision,evidence_revision,request_id,change});
  const errors=[];
  let server,browser,peer;
  try {
    writeFileSync(file,"exports.accept = n => n >= 0;\n");
    writeFileSync(join(cwd,test),"const assert=require('node:assert/strict'),policy=require('./policy.cjs');assert.equal(policy.accept(0),false);assert.equal(policy.accept(1),true);\n");
    const run=()=>spawnSync(process.execPath,[test],{cwd,timeout:10000}).status;
    assert.equal(run(),1);
    cli(["init"]);
    const {project_instance}=cli(["memory","status"]);
    const target={project_instance,agent_instance:"validator",assignment:"1-limits"};
    const {revision}=cli(["memory","update","--input","-"],{scope:"assignment",target,expected_revision:"0",
      change:{action:"admit",terms:{outcome:"Review input limits",completion:"Check zero and positive input"}}});
    const reviewer={target,assignment_revision:revision};
    const update=(detail,id,change)=>cli(["architecture","update","--input","-"],{reviewer,request:review(detail,id,change)});
    const assess=(name,finding)=>{
      update(inspect(),"claim-"+name,{action:"claim"});
      update(inspect(),name,{action:"assess",assessment:{finding,recommendation:"Reject zero before admission",
        alternatives:"Keep one shared validation rule",tags:["architecture"],
        outcome:{kind:"finding",impact:"high",confidence:"reproduced"}}});
    };
    update(inspect("--scope","-"),"scope",{action:"propose",scope});
    assess("before","Zero is accepted");
    browser=await chromium.launch();
    const launch=async()=>{server=await startCenter({executable,cwd});};
    const newTab=async(width=1220,host=server)=>{
      const page=await browser.newPage({viewport:{width,height:900},reducedMotion:"reduce"});
      page.setDefaultTimeout(7500);
      page.on("pageerror",error=>errors.push(error.message));
      await page.goto(host.url);
      await button(page,"Architecture").click();
      await page.locator('[data-key="limits"]').click();
      await button(page,"Review with host").waitFor();
      return page;
    };
    const currentModel=(tab,model)=>tab.waitForRequest(async request=>{
      if(!request.url().endsWith("/api") || request.postDataJSON().op!=="workspace")return false;
      const response=await request.response();
      if(!response?.ok())return false;
      const current=(await response.json()).checkouts[0];
      return current.status==="Current" && current.model===model;
    });
    const dialog=p=>p.getByRole("dialog",{name:"Review proposal"});
    const key=async(p,host=server)=>dialog(p).getByLabel("Steering key").fill(await host.steering());
    let seq=0;
    async function connect(){
      const lane=await server.admit(target,revision,0,{apply:true});
      const pulse=()=>lane.observe({sequence:++seq,status:"active",file:"policy.cjs",current:"Review limits",open:[]});
      await pulse();
      return {pulse,agent:recipient(lane.binding),binding:lane.binding};
    }
    await launch();
    const earlier=await server.admit(target,revision);
    await earlier.observe({sequence:1,status:"idle",open:[]});
    const page=await newTab();
    await button(page,"Review proposal").click();
    await dialog(page).getByText(/No compatible agent/).waitFor();
    assert.equal(await button(dialog(page),"Apply").count(),0);
    await button(dialog(page),"Close").click();
    const first=await connect();
    const narrow=await newTab(420);
    await page.locator(".lane").filter({hasText:"Review limits"}).waitFor({state:"attached"});
    await page.locator('[data-key="limits"]').press("Shift+F10");
    await button(page.getByRole("region",{name:"Saved context"}),"Review proposal").click();
    await key(page);
    const modal=dialog(page);
    const actions=[];
    page.on("request",r=>{
      if(!r.url().endsWith("/api"))return;
      const body=r.postDataJSON();
      if(body.op==="apply" && ["preview","confirm"].includes(body.action))actions.push({action:body.action,model:body.model});
    });
    const checkPaused=async(message,draft)=>{
      const notice=modal.getByText(message,{exact:true});
      await notice.waitFor();
      for(const name of ["Review request","Apply"])assert.ok(await modal.getByText(name,{exact:true}).isDisabled());
      assert.equal(await modal.getByLabel("Requested change").inputValue(),draft);
      assert.ok(await modal.getByLabel("Steering key").inputValue()===await server.steering(),"Steering key lost");
      assert.equal(await notice.getAttribute("aria-live"),"polite");
    };
    const waiting="Waiting for current evidence.";
    const initial=await modal.getByLabel("Requested change").inputValue();
    await button(modal,"Review request").click();
    await button(modal,"Apply").waitFor();
    assert.equal(actions.length,1);
    // A real source change invalidates this preview. Reopen to review the new assessment.
    writeFileSync(file,"exports.accept = n => Number.isInteger(n) && n >= 0;\n");
    cli(["watch","--once"]);
    await checkPaused("Evidence changed. Reopen the proposal to review it.",initial);
    await button(modal,"Close").click();
    assess("revised","Zero still accepted");
    await page.getByText("Zero still accepted",{exact:true}).waitFor();
    await first.pulse();
    await button(page,"Review proposal").click();
    await key(page);
    await button(modal,"Review request").click();
    await button(modal,"Apply").waitFor();
    assert.deepEqual(actions.map(a=>a.action),["preview","preview"]);
    const reviewed=actions.at(-1).model;
    assert.notEqual(reviewed,actions[0].model);
    await assert.rejects(first.agent.apply.claim(),{status:409});
    const instruction="Reject zero. Check both cases.";
    await modal.getByLabel("Requested change").fill(instruction);
    assert.equal(await button(modal,"Apply").count(),0);
    await button(modal,"Review request").click();
    await button(modal,"Apply").click();
    await modal.getByRole("status").filter({hasText:"Approved"}).waitFor();
    await assert.rejects(first.agent.claim(),{status:403});
    await button(narrow,"Review proposal").click();
    await key(narrow);
    const other=dialog(narrow);
    await button(other,"Check delivery").click();
    await other.getByRole("status").filter({hasText:"Approved"}).waitFor();
    assert.ok(await other.evaluate(el=>el.scrollWidth<=el.clientWidth+1));
    // A separate Center can withdraw an already claimed approval. The first
    // process must not deliver the canceled message again or block its successor.
    peer=await startCenter({executable,cwd});
    const second=await newTab(1220,peer);
    await button(second,"Review proposal").click();
    await key(second,peer);
    await button(dialog(second),"Check delivery").click();
    await first.pulse();
    const previous=await first.agent.apply.claim();
    await button(dialog(second),"Cancel request").click();
    await dialog(second).getByRole("status").filter({hasText:"Canceled"}).waitFor();
    await modal.getByRole("status").filter({hasText:"Canceled"}).waitFor();
    await second.close();
    await peer.close();
    peer=null;
    // Lose the workspace while the next preview is already in flight.
    await assert.rejects(first.agent.apply.claim(),{status:409});
    await first.pulse();
    await currentModel(page,reviewed);
    const sent=actions.length;
    let interrupted=false;
    const disconnect=async route=>{
      const body=route.request().postDataJSON();
      if(body.op==="apply" && body.action==="preview"){
        interrupted=true;
        await modal.getByText(waiting,{exact:true}).waitFor();
        return route.abort("connectionreset");
      }
      return interrupted && body.op==="workspace"?route.abort("connectionreset"):route.continue();
    };
    await page.route("**/api",disconnect);
    await button(modal,"Review request").click();
    await modal.getByRole("status").filter({hasText:"Review interrupted"}).waitFor();
    await checkPaused(waiting,instruction);
    await page.unroute("**/api",disconnect);
    await first.pulse();
    await currentModel(page,reviewed);
    await button(modal,"Review request").click();
    await button(modal,"Apply").click();
    await modal.getByRole("status").filter({hasText:"Approved"}).waitFor();
    assert.deepEqual(actions.slice(sent).map(a=>a.action),["preview","preview","confirm"]);
    const {receipt,proposal}=cli(["center","inbox","--input","-"],{apply:true,action:"claim"},first.binding);
    assert.equal(proposal.instruction,instruction);
    const {approval}=receipt;
    assert.equal(approval.subject,subject);
    assert.notEqual(approval.apply_id,previous.receipt.approval.apply_id);
    assert.equal(approval.digest,previous.receipt.approval.digest);
    await first.pulse();
    assert.deepEqual((await first.agent.apply.claim()).receipt,receipt);
    await assert.rejects(first.agent.apply.start(approval),{status:409});
    await assert.rejects(first.agent.apply.receipt({...approval,digest:"a".repeat(64)}),{status:409});
    const delivered=await first.agent.apply.receipt(approval);
    assert.deepEqual(await first.agent.apply.receipt(approval),delivered);
    await assert.rejects(first.agent.apply.claim(),{status:409});
    await first.agent.apply.acknowledge(approval);
    assert.equal((await first.agent.apply.start(approval)).permit,true);
    assert.equal((await first.agent.apply.start(approval)).permit,false);
    await modal.getByRole("status").filter({hasText:"In progress"}).waitFor();
    await server.close();
    writeFileSync(file,"exports.accept = n => n > 0;\n");
    assert.equal(run(),0);
    cli(["watch","--once"]);
    await launch();
    const next=await connect();
    await assert.rejects(next.agent.apply.claim(),{status:409});
    await assert.rejects(next.agent.apply.start(approval),{status:409});
    const resumed=await newTab();
    await button(resumed,"Approved work").click();
    const status=resumed.getByRole("dialog",{name:"Approved work"});
    await status.getByLabel("Steering key").fill(await server.steering());
    await button(status,"Check delivery").click();
    await status.getByText(/Outcome unknown/).waitFor();
    assert.equal((await status.innerText()).includes(instruction),false);
    await next.pulse();
    await next.agent.apply.report(approval);
    await button(status,"Check delivery").click();
    await status.getByRole("status").filter({hasText:"Reported complete"}).waitFor();
    await button(status,"Close").click();
    assert.equal(cli(["architecture","monitor"]).open,1);
    assess("updated","Zero now fails the guard");
    await resumed.getByText("Zero now fails the guard",{exact:true}).waitFor();
    // Lose the browser's revocation after a decision. A granted window can
    // still precede the new verification request in the host's list.
    await resumed.route("**/api",route=>{
      const body=route.request().postDataJSON();
      return body.op==="reviews" && body.action==="revoke"?route.abort("connectionreset"):route.continue();
    });
    const share=async role=>{
      await button(resumed,"Review with host").click();
      await button(resumed,"Share this review").click();
      const label=await resumed.getByText(/Waiting for host approval/).innerText();
      const candidates=(await server.reviews()).filter(row=>
        row.subject===subject && !row.grant && label.includes(row.window.slice(0,10)));
      assert.equal(candidates.length,1);
      const [context]=candidates;
      await server.grant(context.window,{role});
      return context;
    };
    const {window:architect}=await share("architect");
    await resumed.getByLabel("Decision",{exact:true}).selectOption("accept");
    await resumed.getByLabel("Reason",{exact:true}).fill("Reject zero");
    await button(resumed,"Confirm decision").click();
    await resumed.getByText(/Decision recorded/).waitFor();
    await button(resumed.getByRole("dialog"),"Close").click();
    await resumed.getByText(/Awaiting checks · r/).waitFor();
    const {window,model}=await share("verifier");
    assert.notEqual(window,architect);
    assert.ok((await server.reviews()).some(row=>row.window===architect && row.grant?.role==="architect"));
    const accepted=inspect();
    await assert.rejects(server.verifyApply(approval,accepted.revision),{status:409});
    // Even a refused mutation renews source observation. Wait for a new
    // browser read confirming the shared model before the one verifier submit.
    await currentModel(resumed,model);
    const checked=await server.verify(window,review(accepted,"verified",
      {action:"verify",tests:[test],passed:true,summary:"Zero rejected"}));
    const result=await server.verifyApply(approval,checked.revision);
    assert.deepEqual(result.receipt.history.at(-1).progress,{state:"verified",revision:checked.revision});
    assert.equal(cli(["architecture","monitor"]).open,0);
    assert.deepEqual(errors,[]);
    console.log("Verified private Apply, two windows, withdrawal, duplicate start, interrupted outcome and correlated verification");
  } finally {
    await browser?.close();
    await peer?.close();
    await server?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}
check().catch(error=>{console.error(error);process.exitCode=1;});
