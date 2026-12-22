const checkout=require("./checkout.cjs");
// Confirm a single explicit handoff independently of source and task changes.
const {chromium}=require("playwright");
const {execFileSync}=require("node:child_process");
const {writeFileSync,rmSync}=require("node:fs");
const {join}=require("node:path");
const assert=require("node:assert/strict");
const {startCenter}=require("../../../plugins/projectatlas/scripts/center-host.cjs");

async function check(){
  const {executable}=require("./native.cjs")();
  const cwd=checkout("atlas-publication-");
  const cli=(args,data)=>JSON.parse(execFileSync(executable,["--format","json",...args],
    {cwd,env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1"},input:JSON.stringify(data)}));
  const update=data=>cli(["memory","update","--input","-"],data);
  let browser,server;
  try {
    writeFileSync(join(cwd,"reader.ts"),"export function read() {}\n");
    cli(["init"]);
    const state=cli(["memory","status"]);
    const admit=(agent_instance,assignment)=>{
      const target={project_instance:state.project_instance,agent_instance,assignment};
      const {revision}=update({scope:"assignment",target,expected_revision:"0",change:{action:"admit",
        terms:{outcome:"Review",completion:"Done",constraints:"private-canary"}}});
      return {target,revision};
    };
    const worker=admit("storage","1-storage"),peer=admit("peer","2-peer");
    const checkpoint=({target,revision},expected_revision,change)=>{
      const result=update({scope:"checkpoint",target,expected_revision,assignment_revision:revision,change});
      assert.equal(result.status,"changed");
      return result.revision;
    };
    const replace={action:"replace",checkpoint:{progress:"private-canary",next_action:"Check"}};
    const publish=summary=>({action:"publish",handoff:{summary}});
    const initialNote={summary:"Initial handoff",references:[{kind:"file",path:"reader.ts"},{kind:"issue",issue:{number:5,repository:{owner:"example",name:"reader"}}}]};
    let revision=checkpoint(worker,"0",{...replace,handoff:initialNote});
    server=await startCenter({executable,cwd});
    const other=await server.admit(peer.target,peer.revision);
    browser=await chromium.launch();
    const page=await browser.newPage();
    page.setDefaultTimeout(6000);
    const errors=[];
    page.on("pageerror",error=>errors.push(error.message));
    const handoff=req=>req.url().endsWith("/api") && req.postDataJSON().op==="handoff";
    const nextCheck=()=>page.waitForResponse(r=>handoff(r.request()) && r.ok());
    let requests=0,delay=false,stall=false,hold,reconciling=true,polls=0;
    let refusal={status:"Reconciling"};
    await page.route("**/api",async route=>{
      const req=route.request();
      if(reconciling && req.postDataJSON().op==="workspace"){
        polls++;
        return route.fulfill({json:{heldMs:0,graphOnly:false,checkouts:[{alias:"main",...refusal}]}});
      }
      if(!handoff(req))return route.continue();
      requests++;
      const response=await route.fetch().catch(()=>null);
      if(!response)return route.abort().catch(()=>{});
      if(response.ok()){
        const data=await response.json();
        if(JSON.stringify(data).includes("private-canary"))errors.push("Private data in detail");
        if(delay && data.handoff?.handoff.summary==="Superseded in transit"){
          delay=false;
          revision=checkpoint(worker,revision,{action:"withdraw"});
        }
        if(stall) return route.abort();
        if(hold && !Object.hasOwn(data,"handoff")) {
          const release=hold;
          hold=null;
          await release();
        }
      }
      return route.fulfill({response}).catch(()=>{});
    });
    await page.goto(server.url);
    // A saturated host can only return immediate replies. Bound client retries
    // even then, and never turn pending verification into an empty catalog.
    await page.getByRole("button",{name:"Architecture",exact:true}).click();
    await page.waitForTimeout(1400);
    assert.ok(polls>1 && polls<=6,"Immediate workspace requests: "+polls);
    assert.doesNotMatch(await page.locator("body").innerText(),/publish diagrams|Start an architecture review/i);
    await page.locator("#health button").click();
    await page.locator("#recoveryHelp").filter({hasText:/atlas watch-status/}).waitFor();
    await page.keyboard.press("Escape");
    refusal={status:"Refresh required",reason:"source_changed",scope:"incremental"};
    await page.locator("#surface").filter({hasText:"atlas watch --once"}).waitFor();
    refusal={status:"Refresh required",reason:"policy_drift",scope:"full"};
    await page.locator("#surface").filter({hasText:"atlas scan"}).waitFor();
    refusal={status:"Reconciling"};
    reconciling=false;
    await page.locator("#health").filter({hasText:"Current"}).waitFor();
    await page.getByRole("button",{name:"Agents & Tasks",exact:true}).click();
    const select=name=>page.locator("button.agentRow").filter({hasText:name}).click();
    await select("storage");
    assert.equal(requests,0);
    const first=nextCheck();
    await page.getByRole("button",{name:"Show published handoff"}).click();
    const panel=page.getByRole("region",{name:"Published handoff"});
    await panel.filter({hasText:"Initial handoff"}).waitFor();
    await panel.getByText("reader.ts",{exact:true}).waitFor();
    assert.equal(await panel.getByRole("link",{name:"example/reader#5"}).getAttribute("href"),"https://github.com/example/reader/issues/5");
    assert.ok(await panel.locator("time").getAttribute("datetime"));
    assert.doesNotMatch(await panel.innerText(),/private-canary|published_at|local_operator/);
    const initial=await (await first).json();
    assert.match(initial.stamp,/^[a-f0-9]{64}$/);
    assert.equal(initial.handoff.revision,undefined);
    const mounted=await panel.elementHandle();
    revision=checkpoint(worker,revision,{action:"replace",
      checkpoint:{progress:"private-canary changed",next_action:"Check"},
      handoff:initialNote});
    checkpoint(peer,"0",replace);
    const unchanged=nextCheck();
    await other.observe({sequence:1,status:"active",current:"Unrelated work",open:[]});
    await page.getByText("Unrelated work",{exact:true}).waitFor();
    assert.deepEqual(await (await unchanged).json(),{stamp:initial.stamp});
    await panel.filter({hasText:"Initial handoff"}).waitFor();
    assert.ok(await mounted.evaluate(node=>node.isConnected));

    // A private write can briefly invalidate source observations. Force that
    // interleaving even on hosts where the observer usually finishes first.
    // Pause the browser's consumption of a real confirmation after the
    // response arrives. Aborting fetch alone cannot cancel this continuation.
    await page.evaluate(()=>{
      const decode=Response.prototype.json;
      Response.prototype.json=async function(...args){
        const body=await decode.apply(this,args);
        if(body?.stamp && !Object.hasOwn(body,"handoff")){
          Response.prototype.json=decode;
          await new Promise(release=>{window.releaseDetail=release;});
        }
        return body;
      };
    });
    await page.waitForFunction(()=>typeof window.releaseDetail==="function");
    reconciling=true;
    await other.observe({sequence:2,status:"active",current:"Rechecking",open:[]});
    await panel.waitFor({state:"detached"});
    const resumed=nextCheck();
    reconciling=false;
    const confirmation=await resumed;
    assert.equal(confirmation.request().postDataJSON().known,initial.stamp);
    assert.deepEqual(await confirmation.json(),{stamp:initial.stamp});
    await panel.filter({hasText:"Initial handoff"}).waitFor();
    assert.ok(await mounted.evaluate(node=>node.isConnected));

    await page.evaluate(async()=>{
      window.releaseDetail();
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve())));
    });
    assert.match(await panel.innerText(),/Initial handoff/);

    await page.getByRole("button",{name:"Hide details"}).click();
    const hiddenCount=requests;
    assert.doesNotMatch(await page.locator("#details").textContent(),/Initial handoff/);
    revision=checkpoint(worker,revision,publish("New evidence"));
    await page.waitForTimeout(1100);
    assert.equal(requests,hiddenCount,"collapsed handoff continued polling");
    await page.getByRole("button",{name:"Show details"}).click();
    await panel.filter({hasText:"New evidence"}).waitFor({timeout:2000});
    await page.evaluate(()=>{
      window.obsolete=false;
      new MutationObserver(records=>{
        for(const record of records)for(const node of record.addedNodes)
          if(node.textContent.includes("Superseded in transit")) window.obsolete=true;
      }).observe(document.querySelector("#details"),{childList:true,subtree:true});
    });
    delay=true;
    revision=checkpoint(worker,revision,publish("Superseded in transit"));
    await panel.filter({hasText:"No current publication."}).waitFor();
    assert.equal(delay,false);
    assert.equal(await page.evaluate(()=>window.obsolete),false);
    const renewed=page.waitForResponse(r=>handoff(r.request()) && r.ok() &&
      r.json().then(data=>data.handoff?.handoff.summary==="Initial handoff"));
    revision=checkpoint(worker,revision,publish("Initial handoff"));
    assert.notEqual((await (await renewed).json()).stamp,initial.stamp);
    await panel.filter({hasText:"Initial handoff"}).waitFor();
    stall=true;
    await panel.filter({hasText:"Publication unconfirmed."}).waitFor({timeout:2000});
    stall=false;
    await panel.filter({hasText:"Initial handoff"}).waitFor();
    // Hold an unchanged confirmation until well beyond the lease. A
    // withdrawal must survive the old response arriving after a retry.
    let release,arrived;
    const pending=new Promise(resolve=>{arrived=resolve;});
    hold=()=>new Promise(resolve=>{release=resolve;arrived();});
    await Promise.race([pending,page.waitForTimeout(3000).then(()=>{if(!release)throw Error("No held read");})]);
    revision=checkpoint(worker,revision,{action:"withdraw"});
    await panel.filter({hasText:"Initial handoff"}).waitFor({state:"detached",timeout:2000});
    await panel.filter({hasText:"No current publication."}).waitFor();
    release();
    await nextCheck();
    assert.equal(await panel.innerText(),"No current publication.");
    revision=checkpoint(worker,revision,publish("After recovery"));
    await panel.filter({hasText:"After recovery"}).waitFor();
    await page.context().setOffline(true);
    await panel.waitFor({state:"detached",timeout:2200});
    await page.context().setOffline(false);
    await panel.filter({hasText:"After recovery"}).waitFor();
    const visibility=hidden=>page.evaluate(value=>{
      if(value)Object.defineProperty(document,"hidden",{value:true,configurable:true});
      else delete document.hidden;
      document.dispatchEvent(new Event("visibilitychange"));
    },hidden);
    await visibility(true);
    await panel.waitFor({state:"detached"});
    const count=requests;
    revision=checkpoint(worker,revision,{action:"withdraw"});
    await page.waitForTimeout(1000);
    assert.equal(requests,count);
    await visibility(false);
    await panel.filter({hasText:"No current publication."}).waitFor();
    checkpoint(worker,revision,publish("Final evidence"));
    await panel.filter({hasText:"Final evidence"}).waitFor();
    // Hiding a handoff while sources reconcile does not mean the new
    // assignment revision is selectable. Keep the old row on screen first.
    reconciling=true;
    await other.observe({sequence:3,status:"active",current:"Revising",open:[]});
    await panel.waitFor({state:"detached",timeout:2000});
    await page.locator("#health").filter({hasText:"Reconciling"}).waitFor();
    const assignment=revision=>page.locator("#details").getByText(
      worker.target.assignment+" · active · r"+revision,{exact:true});
    await assignment(worker.revision).waitFor();
    const revised=update({scope:"assignment",target:worker.target,expected_revision:worker.revision,
      change:{action:"revise",terms:{outcome:"Change scope",completion:"Review"}}});
    assert.equal(revised.status,"changed");
    reconciling=false;
    await page.getByText("Previous assignment is historical. Select its current revision.",{exact:true})
      .waitFor();
    await select("storage");
    await assignment(revised.revision).waitFor();
    assert.equal(await panel.count(),0);
    await page.getByRole("button",{name:"Show published handoff"}).click();
    await panel.filter({hasText:"No current publication."}).waitFor();
    assert.equal(update({scope:"assignment",target:worker.target,expected_revision:revised.revision,
      change:{action:"complete"}}).status,"changed");
    await panel.waitFor({state:"detached",timeout:2000});
    await page.locator("button.agentRow").filter({hasText:"storage"}).waitFor({state:"detached"});
    const seq=Number(cli(["memory","status"]).sequence)+1;
    const returned=admit("storage",seq+"-next");
    checkpoint(returned,"0",{...replace,handoff:{summary:"New assignment"}});
    await select("storage");
    assert.equal(await panel.count(),0);
    await page.getByRole("button",{name:"Show published handoff"}).click();
    await panel.filter({hasText:"New assignment"}).waitFor();
    assert.equal(update({scope:"assignment",target:returned.target,expected_revision:returned.revision,
      change:{action:"cancel"}}).status,"changed");
    await panel.waitFor({state:"detached",timeout:2000});
    await page.locator("button.agentRow").filter({hasText:"storage"}).waitFor({state:"detached"});
    assert.deepEqual(errors,[]);
    console.log("Verified private isolation, publication replacement, withdrawal, late delivery, visibility and reassignment");
  } finally {
    await browser?.close();
    await server?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}
check().catch(error=>{console.error(error.message.replace(/[0-9a-f]{64}/g,"private").slice(0,420));process.exitCode=1;});
