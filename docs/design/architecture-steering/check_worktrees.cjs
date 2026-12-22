const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
// Use Git lifecycle authority, native MCP registration and browser selection together.
const {chromium}=require("playwright");
const {execFileSync}=require("node:child_process");
const {join}=require("node:path");
const checkout=require("./checkout.cjs");
const {once}=require("node:events");
const {mkdirSync,readFileSync,writeFileSync,renameSync,rmSync}=require("node:fs");
const assert=require("node:assert/strict");

// Two independently valid projections can exceed the aggregate response
// budget. Replace one assignment while its continuation is in flight.
async function capacity(browser,server,local,roots,lanes){
  const scope=Array.from({length:16},(_,i)=>({kind:"file",path:"docs/"+"a".repeat(140)+i+".md"}));
  const terms={scope,outcome:"Check scope",completion:"Done",constraints:"private-capacity"};
  let replace,replaceEarlier,checkpoint;
  const reports=[];
  for(const [slot,root] of roots.entries()){
    for(let i=2;i<=32;i++){
      const target={project_instance:lanes[slot].target.project_instance,
        agent_instance:"actor-"+slot+"-"+i,assignment:i+"-test"};
      const update=(action,expected_revision)=>local(root,["memory","update","--input","-"],{
        scope:"assignment",target,expected_revision,change:{action,terms:{...terms,outcome:action+" scope"}}});
      const admitted=update("admit","0");
      assert.equal(admitted.status,"changed");
      const lane=await server.admit(target,admitted.revision,slot);
      const current="Working "+target.agent_instance+" "+"x".repeat(1650);
      reports.push(()=>lane.observe({sequence:1,status:"active",file:"source.ts",current,open:[]}));
      if(slot===1 && i===9) checkpoint=(expected_revision,change)=>local(root,["memory","update","--input","-"],{
        scope:"checkpoint",target,expected_revision,assignment_revision:admitted.revision,change});
      if(!slot && i===2) replace=()=>update("revise",admitted.revision);
      if(!slot && i===3) replaceEarlier=()=>update("revise",admitted.revision);
    }
  }
  for(const report of reports) await report();
  const url=new URL(server.url);
  const api=async input=>{
    const response=await fetch(url.origin+"/api",{method:"POST",
      headers:{Origin:url.origin,Authorization:"Bearer "+url.hash.slice(1),"Content-Type":"application/json"},
      body:JSON.stringify(input)});
    const body=await response.text();
    assert.ok(Buffer.byteLength(body)<=256*1024 && !body.includes("private-capacity"));
    assert.equal(response.status,200);
    return JSON.parse(body);
  };
  const full=()=>api({op:"workspace",slot:0,known:[]});
  const snapshot=await full();
  assert.deepEqual(snapshot.checkouts.map(row=>row.pages),[4,4]);
  const viewer=await browser.newPage();
  viewer.setDefaultTimeout(12000);
  let replacement,stalePage;
  await viewer.route("**/api",async route=>{
    const request=route.request().postDataJSON();
    if(request.op==="workspacePage" && request.slot===0 && request.page===1 && !replacement){
      replacement=replace();
      assert.equal(replacement.status,"changed");
      for(let attempt=0;attempt<30;attempt++){
        const [row]=(await full()).checkouts;
        if(row.status==="Current" && row.id!==request.id) break;
        await new Promise(resolve=>setTimeout(resolve,20));
      }
      const response=await route.fetch();
      stalePage=response.status();
      return route.fulfill({response});
    }
    await route.continue();
  });
  await viewer.goto(server.url);
  const rows=viewer.locator("button.agentRow");
  await rows.nth(63).waitFor();
  assert.equal(stalePage,409);
  assert.equal(await rows.count(),64);
  const actor=rows.filter({has:viewer.getByText("actor-0-2",{exact:true})});
  await actor.filter({hasText:"Unavailable"}).waitFor();
  assert.equal(await actor.filter({hasText:"Working"}).count(),0);
  await actor.click();
  await viewer.getByText("2-test · active · r"+replacement.revision,{exact:true}).waitFor();
  await rows.filter({hasText:"Working actor-1-32 "}).click();
  await viewer.getByText(scope.at(-1).path,{exact:false}).first().waitFor();
  // The ninth actor sorts onto a later page. No activity or assignment
  // revision changes when its independent public handoff is withdrawn.
  const index=await rows.evaluateAll(items=>items.findIndex(b=>b.textContent.includes("Working actor-1-9 ")));
  assert.ok(index>=32+8);
  await rows.nth(index).click();
  const published=checkpoint("0",{action:"replace",checkpoint:{progress:"private-capacity",next_action:"Check"},
    handoff:{summary:"Later page publication"}});
  assert.equal(published.status,"changed");
  await viewer.getByRole("button",{name:"Show published handoff"}).click();
  await viewer.getByText(/Later page publication/).waitFor();
  assert.equal(checkpoint(published.revision,{action:"withdraw"}).status,"changed");
  await viewer.getByText("No current publication.").waitFor({timeout:2000});
  await viewer.close();

  // A slow first scope may not monopolize the deadline, and a completed
  // first scope may not become Current if it changed before confirmation.
  for(const slow of [true,false]){
    const tab=await browser.newPage();
    tab.setDefaultTimeout(9000);
    await tab.addInitScript(()=>{
      window.seen=[];
      new MutationObserver(()=>{
        const rows=Array.from(document.querySelectorAll("button.agentRow"));
        if(rows.length) window.seen.push({
          count:rows.length,
          old:rows.some(r=>r.textContent.includes("Working actor-0-3 ")),
          peerOnly:rows.every(r=>r.querySelector("span:nth-of-type(2)")?.textContent==="feature")
        });
      }).observe(document,{subtree:true,childList:true});
    });
    let delayed,priorId,completed,advanced;
    let interrupted=false;
    // Keep every retry of the slow checkout pending until the peer actually
    // renders. A single delayed request can miss a concurrent peer refresh.
    let resume;
    const pending=new Promise(resolve=>{resume=resolve;});
    let blocked=slow;
    await tab.route("**/api",async route=>{
      const req=route.request().postDataJSON();
      // A private checkpoint can still be reconciling after the previous
      // tab closes. Start both ordering checks with a real two-scope page set.
      if(req.op==="workspace" && req.known.length===0) {
        for(let attempt=0;attempt<30;attempt++){
          const json=await full();
          if(json.checkouts.every(row=>row.status==="Current" && row.pages===4))
            return route.fulfill({json});
          await new Promise(resolve=>setTimeout(resolve,20));
        }
        throw Error("Both checkouts did not become ready for paging");
      }
      // Gate the confirmation itself. A slow write during the peer's
      // 320 ms page budget can otherwise let confirmation race ahead of
      // the observer, when the original publication is still legitimate.
      if(!slow && req.op==="workspace" && req.waitMs===undefined && !completed){
        // A partial first load can legitimately recover inline, skipping
        // the two-staged-publication race entirely. Retry the fixture until
        // the confirmation actually carries both completed page sets.
        if(!priorId || req.known[0].id!==priorId || !req.known[1].id)
          return route.abort();
        completed=replaceEarlier();
        for(let attempt=0;attempt<30;attempt++){
          const [row]=(await full()).checkouts;
          if(row.status==="Current" && row.id!==priorId){advanced=true;break;}
          await new Promise(resolve=>setTimeout(resolve,20));
        }
      }
      if(req.op!=="workspacePage") return route.continue();
      // Force one missed peer page to exercise that precondition.
      if(!slow && req.slot===1 && !interrupted){
        interrupted=true;
        return route.abort();
      }
      if(blocked && req.slot===0){
        delayed=true;
        await pending;
        return route.abort().catch(()=>{});
      }
      if(!slow && req.slot===0 && req.page===3) priorId=req.id;
      return route.continue();
    });
    const all=tab.locator("button.agentRow");
    try {
      await tab.goto(server.url);
      // A subsequent compact delta may already fit the other 32 actors
      // inline by the time an external locator runs. Inspect the first DOM update.
      if(slow) await tab.waitForFunction(()=>window.seen.length>0);
    } finally {
      blocked=false;
      resume();
    }
    await all.nth(63).waitFor();
    const seen=await tab.evaluate(()=>window.seen);
    if(slow){
      assert.ok(delayed);
      assert.deepEqual(seen[0],{count:32,old:false,peerOnly:true});
    }else{
      assert.ok(interrupted && priorId && advanced && completed?.status==="changed",
        JSON.stringify({interrupted,firstStaged:!!priorId,advanced:!!advanced,replaced:!!completed}));
      assert.ok(!seen.some(({old})=>old));
      await all.filter({has:tab.getByText("actor-0-3",{exact:true})}).filter({hasText:"Unavailable"}).waitFor();
    }
    await tab.close();
  }
  console.log("Verified bounded 64-agent paging, reassignment, slow peer isolation and final confirmation");
}

// The same issue is explicitly authorized twice. The second checkout has
// different local state and must never inherit the first one's checkmarks.
async function checkTasks(browser,server,local,roots,lanes,issue,fixture){
  const pages=[];
  try {
    for(const [slot,dir] of roots.entries()) {
      const row=lanes[slot], assignment={target:row.target,assignment_revision:row.revision};
      const board=local(dir,["architecture","tasks","--input","-"],assignment);
      assert.deepEqual(board.issues,[issue]);
      assert.equal(board.changes[0].state,"current");
      assert.deepEqual(board.changes[0].assigned,{done:0,total:1});
      const page=await browser.newPage();
      pages.push(page);
      if(slot===1){
        const lane=await server.admit(lanes[1].target,lanes[1].revision,1);
        const branch=execFileSync("git",["branch","--show-current"],{cwd:roots[1],encoding:"utf8"}).trim();
        const result=require("node:child_process").spawnSync(process.execPath,["--input-type=module","-e",
          readFileSync(join(roots[1],"source.ts"),"utf8")+'import assert from "node:assert/strict";assert.equal(select(),1)']);
        assert.equal(result.status,1);
        assert.match(result.stderr.toString(),/AssertionError/);
        await lane.observe({sequence:1,status:"active",file:"source.ts",current:"Review failure",open:[],branch,
          blocker:"Missing return value",check:{name:"Return value",passed:result.status===0}});
      }
      page.setDefaultTimeout(12000);
      await page.goto(server.url);
      await page.locator("button.agentRow").nth(slot).click();
      await page.getByText("Task progress",{exact:true}).click();
      await page.getByText("Assigned 0/1 · Overall 1/2",{exact:true}).waitFor();
      await page.getByText("1 other task",{exact:true}).click();
      await page.locator(".taskProgress details[open]").getByText(/1\.1 Model/).waitFor();
      await page.getByRole("button",{name:"Connect #41"}).click();
      await page.getByText("Awaiting host approval",{exact:true}).waitFor();
      assert.equal(fixture.calls,slot);
      const [view]=await server.tracker.windows(slot);
      assert.deepEqual(view.assignment,assignment);
      assert.deepEqual(view.issue,issue);
      assert.equal(view.approved,false);
      await assert.rejects(server.tracker.grant(view.window,1-slot));
      await server.tracker.grant(view.window,slot);
      await page.getByText("Checklist matches OpenSpec",{exact:true}).waitFor();
      await page.locator(".taskProgress details[open]").getByText(/1\.1 Model/).waitFor();
      assert.equal(fixture.calls,1);
    }
    const [main,sibling]=pages;
    const source=join(roots[1],fixture.path);
    await sibling.getByRole("button",{name:"Open checklist"}).click();
    await sibling.locator("#source pre").getByText(/2.1 Verify/).waitFor();
    await sibling.keyboard.press("Escape");
    await sibling.locator("#source").waitFor({state:"hidden"});
    writeFileSync(source,fixture.initial.replace("[ ]","[x]"));
    await sibling.getByText("Assigned 1/1 · Overall 2/2",{exact:true}).waitFor();
    await sibling.getByText("GitHub checklist differs from OpenSpec.",{exact:true}).waitFor();
    const panel=sibling.locator("#details");
    await panel.getByText("Reported branch · feature",{exact:true}).waitFor();
    await panel.getByText("Last check · Return value · Failed",{exact:true}).waitFor();
    await panel.getByText("Blocked · Missing return value",{exact:true}).waitFor();
    await panel.locator(".agentReport").getByText(/Host observation/).waitFor();
    assert.doesNotMatch(await main.locator("#details").innerText(),/Return value|Missing return value/);
    assert.match(await main.locator(".taskProgress").innerText(),/Assigned 0\/1 · Overall 1\/2/);
    // Only the explicit pre-admission conflict may be retried. A refused
    // grant must remain refused and should never look like a fresh read.
    const manual=main.getByRole("button",{name:"Refresh issue"});
    let attempts=0;
    await main.route("**/api",async route=>{
      const data=route.request().postDataJSON();
      if(data.op!=="tasks" || !data.refresh) return route.continue();
      attempts++;
      if(attempts===1) return route.fulfill({status:403,body:"Unavailable"});
      if(attempts===2) {
        const response=await route.fetch({data:{...data,model:"unconfirmed"}});
        assert.equal(response.status(),409);
        return route.fulfill({response});
      }
      return route.continue();
    });
    await manual.click();
    await main.getByText("Issue refresh unconfirmed. Try again.",{exact:true}).waitFor();
    assert.equal(attempts,1);
    assert.equal(fixture.calls,1);
    await manual.click();
    await main.getByText(/GitHub offline/).waitFor();
    assert.equal(attempts,3);
    await main.unroute("**/api");
    assert.equal(await main.getByText("Issue refresh unconfirmed. Try again.",{exact:true}).count(),0);
    await sibling.getByText(/GitHub offline/).waitFor();
    assert.equal(fixture.calls,2);
    assert.deepEqual(fixture.etags,[null,'"revision"']);
    assert.match(await sibling.locator(".taskProgress").innerText(),/Checked/);
    assert.equal(require("node:fs").readFileSync(source,"utf8"),fixture.initial.replace("[ ]","[x]"));
    const [view]=await server.tracker.windows(1);
    await server.tracker.revoke(view.window,1);
    await sibling.getByRole("button",{name:"Connect #41"}).waitFor();
    assert.doesNotMatch(await sibling.locator(".taskProgress").innerText(),/Checked|GitHub offline/);
    await main.getByRole("button",{name:"Disconnect",exact:true}).click();
    await main.getByRole("button",{name:"Connect #41"}).waitFor();
    const connect=async()=>{
      await main.getByRole("button",{name:"Connect #41"}).click();
      await main.getByText("Awaiting host approval",{exact:true}).waitFor();
      const [next]=await server.tracker.windows();
      await server.tracker.grant(next.window);
    };
    fixture.read=async()=>({result:"issue",state:"open",body:"x".repeat(256*1024)});
    await connect();
    await main.getByText("GitHub offline",{exact:true}).waitFor();
    assert.equal(fixture.calls,3);
    await main.getByRole("button",{name:"Disconnect",exact:true}).click();
    // Revoking consent must interrupt the network request, not just hide its response.
    let started;
    const pending=new Promise(resolve=>{started=resolve;});
    fixture.read=async signal=>{
      started(signal);
      await once(signal,"abort");
      throw Error("cancelled");
    };
    await connect();
    const signal=await Promise.race([pending,main.waitForTimeout(5000)]);
    assert.ok(signal && !signal.aborted);
    const cancelled=once(signal,"abort",{signal:AbortSignal.timeout(4000)});
    await main.getByRole("button",{name:"Disconnect",exact:true}).click();
    await cancelled;
    assert.ok(signal.aborted);
    assert.deepEqual(await server.tracker.windows(),[]);
    console.log("Verified exact worktree progress, one conditional issue read, offline history, oversized reply and in-flight cancellation");
  } finally {for(const page of pages)await page.close();}
}

// Compare the control subject even when the sibling has no proposals of its own.
function checkComparisons(local,cwd,other,lane,siblingId){
  const paths=["source.ts","alternate.ts"];
  const subject="selection";
  const scope={title:"Selection contract",boundary:{kind:"component"},evidence:[
    {path:paths[0],role:"implementation"},{path:paths[1],role:"contract"}]};
  const detail=local(cwd,["architecture","inspect",subject,"--scope","-"],scope);
  const reviewer={target:lane.target,assignment_revision:lane.revision};
  const request={subject,project_instance:detail.project_instance,request_id:"propose-selection",
    expected_revision:detail.revision,evidence_revision:detail.evidence_revision,change:{action:"propose",scope}};
  const receipt=local(cwd,["architecture","update","--input","-"],{reviewer,request});
  const compare=()=>local(cwd,["architecture","pending","--worktree","feature"]);
  const initial=compare();
  assert.equal(initial.control.project,detail.project_instance);
  assert.equal(initial.sibling.worktree,"feature");
  assert.equal(initial.sibling.project,siblingId);
  const same={subject,revision:receipt.revision,control_state:"pending",changed:[],missing:[],missing_control:[],connections:[],incomplete:[]};
  assert.deepEqual(initial.subjects,[same]);
  const path=join(other,paths[1]);
  const original=readFileSync(path);
  const history=()=>local(cwd,["architecture","history",subject]);
  const before=history();
  try{
    writeFileSync(path,"export function alternate(){return false;}\n");
    assert.throws(compare,error=>{
      const {refresh_required}=JSON.parse(error.stderr).error;
      return refresh_required?.worktree==="feature" && refresh_required.reason==="source_changed";
    });
    local(other,["scan","."]);
    const affected={...same,changed:[paths[1]]};
    assert.deepEqual(compare().subjects,[affected]);
    rmSync(path);
    local(other,["scan","."]);
    assert.deepEqual(compare().subjects,[{...affected,changed:[],missing:[paths[1]]}]);
  } finally {
    writeFileSync(path,original);
    local(other,["scan","."]);
  }
  assert.deepEqual(compare().subjects,[same]);
  // The only edit now is an uncited caller moving to another endpoint.
  const caller=join(other,"caller.ts"), saved=readFileSync(caller);
  try{
    writeFileSync(caller,'import {alternate} from "./alternate"; alternate();\n');
    local(other,["scan","."]);
    assert.deepEqual(compare().subjects,[{...same,connections:["alternate.ts","source.ts"]}]);
  } finally {
    writeFileSync(caller,saved);
    local(other,["scan","."]);
  }
  assert.deepEqual(compare().subjects,[same]);
  assert.deepEqual(history(),before);
  assert.deepEqual(local(other,["architecture","overview"]).subjects,[]);
  console.log("Verified one control finding across changed, missing and restored sibling evidence");
  return compare;
}

async function check(){
  const {executable:exe}=require("./native.cjs")();
  const root=checkout("atlas-routing-");
  const cwd=join(root,"control"), other=join(root,"feature");
  const opts={cwd,env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1"}};
  const git=(...args)=>execFileSync("git",args,opts);
  const local=(path,args,input)=>JSON.parse(execFileSync(exe,["--format","json",...args],
    {...opts,cwd:path,input:JSON.stringify(input),stdio:"pipe"}));
  const write=(dir,text)=>writeFileSync(join(dir,"source.ts"),text);
  let browser,server,mcp;
  try {
    mkdirSync(cwd);
    git("init","-q","-b","main");
    writeFileSync(join(cwd,".gitignore"),".projectatlas/\n");
    write(cwd,"export function select(){}\n");
    writeFileSync(join(cwd,"caller.ts"),'import {select} from "./source"; select();\n');
    writeFileSync(join(cwd,"alternate.ts"),"export function alternate(){}\n");
    writeFileSync(join(cwd,"atlas.architecture.json"),JSON.stringify({version:1,root_view:"root",views:[
      {id:"root",title:"Checkout",kind:"system",elements:[{id:"owner",label:"Owner",
        source:{path:"source.ts",symbol:"select"}},{id:"alternate",label:"Alternate",
        source:{path:"alternate.ts",symbol:"alternate"}}],edges:[]}]}));
    const repository={owner:"demo",name:"shop"},issue={repository,number:41};
    const fixture={path:"openspec/changes/shop/tasks.md",initial:"- [x] 1.1 Model\n- [ ] 2.1 Verify\n",calls:0,etags:[]};
    mkdirSync(join(cwd,"openspec/changes/shop"),{recursive:true});
    writeFileSync(join(cwd,fixture.path),fixture.initial);
    writeFileSync(join(cwd,"openspec/issue-map.json"),JSON.stringify({schema_version:2,repository,changes:{shop:41}}));
    git("add",".");
    git("-c","user.name=Local fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false",
      "commit","-qm","Fixture");
    git("worktree","add","-q","-b","feature",other);
    // Avoid a Git line-ending conversion appearing as an unrelated evidence change.
    for(const file of ["source.ts","alternate.ts","caller.ts"])writeFileSync(join(other,file),readFileSync(join(cwd,file)));
    local(cwd,["init"]);
    mcp=startLocal(exe,["mcp"],opts);
    const call=await require("./mcp-client.cjs")(mcp);
    const tool=async(name,args)=>{
      const result=await call("tools/call",{name,arguments:args});
      assert.ok(!result.isError);
      return result.content.map(x=>x.text).join("\n");
    };
    const inventory=await tool("atlas_worktree_list",{include_retired:false});
    // This disposable repository contains exactly one linked checkout.
    // Native paths may be displayed in short, expanded or verbatim form.
    // Select by the MCP row's structural fields, then verify the project ID.
    assert.match(inventory,/total_worktrees: 2\s+truncated: false/);
    const candidates=[...inventory.matchAll(/^[ \t]*"(wt-[0-9a-f]+)",null,linked,available,active,unregistered,/gm)];
    assert.equal(candidates.length,1,"expected one active unregistered linked checkout");
    const selector=candidates[0][1];
    assert.match(await tool("atlas_worktree_add",{worktree:selector,alias:"feature"}),/status: registered/);
    await tool("atlas_init",{worktree:"feature"});
    const registered=await tool("atlas_worktree_list",{include_retired:false});
    const feature=registered.split("\n").find(line=>line.trimStart().startsWith(
      '"'+selector+'",feature,linked,available,active,registered,'));
    assert.ok(feature,"missing registered sibling");
    const siblingId=local(other,["memory","status"]).project_instance;
    assert.equal(feature.split(",").at(-2).replaceAll('"',""),siblingId);
    assert.notEqual(siblingId,local(cwd,["memory","status"]).project_instance);
    // Capture the control-only report before the sibling contributes.
    const env={...opts.env};
    delete env.PROJECTATLAS_NO_TELEMETRY;
    const record=dir=>execFileSync(exe,["summary","source.ts"],{cwd:dir,env});
    record(cwd);
    const mainReport=local(cwd,["token"]);
    record(other);
    record(other);
    let siblingReport=local(other,["token"]);
    assert.equal(mainReport.calls,1);
    assert.equal(siblingReport.calls,2);
    const lanes=[];
    for(const dir of [cwd,other]){
      const project=local(dir,["memory","status"]).project_instance;
      const target={project_instance:project,agent_instance:"same-name",assignment:"1-scope"};
      const admitted=local(dir,["memory","update","--input","-"],{scope:"assignment",target,expected_revision:"0",
        change:{action:"admit",terms:{outcome:"Review",completion:"Done",
          scope:[{kind:"issue",issue},{kind:"open_spec",change:"shop",task:"2.1"},
            {kind:"file",path:"source.ts"},{kind:"file",path:"alternate.ts"}]}}});
      assert.equal(admitted.status,"changed");
      lanes.push({target,revision:admitted.revision});
    }
    const compareFindings=checkComparisons(local,cwd,other,lanes[0],siblingId);
    const {startCenter,recipient}=require("../../../plugins/projectatlas/scripts/center-host.cjs");
    const readIssue=async (target,etag,signal)=>{
      fixture.etags.push(etag ?? null);
      fixture.calls++;
      assert.deepEqual(target,issue);
      if(fixture.read)return fixture.read(signal);
      if(fixture.calls>1)throw Error("offline");
      return {result:"issue",state:"open",etag:'"revision"',body:"## Implementation Tasks\n"+fixture.initial};
    };
    server=await startCenter({executable:exe,cwd,worktrees:["feature"],readIssue});
    browser=await chromium.launch();
    await checkTasks(browser,server,local,[cwd,other],lanes,issue,fixture);
    const {url}=server;
    let reportSibling,reportMain;
    for(const [slot,lane] of lanes.entries()){
      const {observe,binding}=await server.admit(lane.target,lane.revision,slot);
      const event={sequence:1,status:"active",file:"source.ts",symbol:"select",
        current:slot?"Check sibling":"Check control",open:[]};
      if(slot){
        const peer=recipient(binding);
        reportSibling=(sequence,current,target={})=>peer.report({...event,sequence,current,...target});
        await reportSibling(1,event.current);
      } else {
        await observe(event);
        reportMain=()=>observe({...event,sequence:2,current:"Still working on main"});
      }
    }
    const page=await browser.newPage();
    page.setDefaultTimeout(9000);
    await page.goto(url);
    const rows=page.locator("button.agentRow");
    await rows.nth(1).waitFor();
    const filter=page.locator("#tools").getByRole("combobox",{name:"Filter agents"});
    await filter.selectOption({label:"same-name · feature"});
    assert.equal(await rows.count(),1);
    assert.match(await rows.innerText(),/Check sibling/);
    await filter.selectOption({label:"main · control"});
    assert.equal(await rows.count(),1);
    assert.match(await rows.innerText(),/Check control/);
    await page.locator("#tools").getByRole("button",{name:"Reset"}).click();
    assert.equal(await rows.count(),2);
    const group=page.locator("#tools").getByRole("combobox",{name:"Group agents"});
    await group.selectOption("worktree");
    assert.deepEqual(await page.locator(".rosterGroup").allTextContents(),["main · control","feature"]);
    await group.selectOption("assignment");
    await rows.filter({hasText:"feature"}).click();
    const picker=page.getByRole("combobox",{name:"Worktree"});
    assert.deepEqual(await picker.locator("option").allTextContents(),["main · control","feature"]);
    assert.equal(await picker.inputValue(),"feature");
    await page.getByRole("button",{name:"Architecture",exact:true}).click();
    const owner=page.locator(".entity[data-key=owner]");
    const choose=async()=>owner.click();
    await choose();
    const verify=async text=>page.getByText(text,{exact:true}).waitFor();
    await verify("Verified declaration");
    const sibling=page.locator(".lane").filter({hasText:"Check sibling"});
    const control=page.locator(".lane").filter({hasText:"Check control"});
    await page.locator(".lanes summary").click();
    await control.filter({hasText:"Current · Owner"}).waitFor();
    await sibling.filter({hasText:"Current · Owner"}).waitFor();
    const alternate={file:"alternate.ts",symbol:"alternate"};
    const follow=page.getByRole("button",{name:"Follow agent",exact:true});
    await follow.click();
    await reportSibling(2,"Confirm alternate",alternate);
    await page.locator(".entity.activity.followed[data-key=alternate][aria-pressed=false]").waitFor();
    await page.locator(".lane").filter({hasText:"Confirm alternate"}).filter({hasText:"Current · Alternate"}).waitFor();
    await reportSibling(3,"Check sibling");
    await page.locator(".entity.activity.followed[data-key=owner][aria-pressed=true]").waitFor();
    // Hold a real focus report across the switch. Watch every lane update
    // so a transient replay cannot be hidden by the next successful poll.
    await page.evaluate(()=>{
      window.replayed=false;
      const read=Response.prototype.json;
      Response.prototype.json=async function(){
        const data=await read.call(this);
        if(data.checkouts?.[1]?.activity?.some(a=>a.event.current==="Earlier focus")){
          Response.prototype.json=read;
          await new Promise(resolve=>{window.releaseFocus=resolve;});
        }
        return data;
      };
      window.laneChanges=new MutationObserver(records=>{
        const obsolete=".entity[data-key=alternate]:is(.activity,[aria-pressed=true])";
        if(document.querySelector(obsolete)) window.replayed=true;
        for(const record of records) for(const node of record.addedNodes)
          if(node.textContent.includes("Earlier focus") || node.matches?.(obsolete) ||
              node.querySelector?.(obsolete)) window.replayed=true;
      });
      window.laneChanges.observe(document.body,{subtree:true,childList:true,attributeFilter:["aria-pressed","class"]});
    });
    await reportSibling(4,"Earlier focus",alternate);
    await page.waitForFunction(()=>typeof window.releaseFocus==="function");
    await control.click();
    assert.equal(await picker.inputValue(),"main");
    await follow.waitFor();
    await reportSibling(5,"Check sibling again");
    await page.evaluate(()=>window.releaseFocus());
    await sibling.filter({hasText:"Check sibling again"}).waitFor();
    assert.equal(await page.evaluate(()=>{
      window.laneChanges.disconnect();
      delete window.releaseFocus;
      return window.replayed;
    }),false);
    assert.equal(await picker.inputValue(),"main");
    assert.equal(await follow.getAttribute("aria-pressed"),"false");
    assert.equal(await owner.getAttribute("aria-pressed"),"true");
    await verify("Verified declaration");
    write(other,"export function renamed(){}\n");
    await sibling.filter({hasText:"Current · Unmapped"}).waitFor();
    await control.filter({hasText:"Current · Owner"}).waitFor();
    await sibling.click();
    await choose();
    await verify("Unresolved symbol");
    await picker.selectOption("main");
    await choose();
    await verify("Verified declaration");
    await picker.selectOption("feature");
    await choose();
    await verify("Unresolved symbol");
    // The same path resolves differently on each side. Switching from an
    // open graph must drop the previous source, search and Back history.
    await page.getByRole("button",{name:"Code & Docs Graph",exact:true}).click();
    const file=page.locator(".networkFile[title='source.ts']");
    const openFromNetwork=async()=>{
      await file.press("Enter");
      await page.getByRole("button",{name:"Explore connections",exact:true}).click();
    };
    const snapshots=new Map();
    const responseFor=op=>page.waitForResponse(r=>r.url().endsWith("/api") &&
      r.request().postDataJSON().op===op && r.ok());
    for(const [alias,declaration] of [["feature","renamed"],["main","select"],["feature","renamed"]]){
      if(await picker.inputValue()!==alias) await picker.selectOption(alias);
      const graph=responseFor("graph");
      await file.dblclick();
      const slice=responseFor("slice");
      await page.getByRole("button",{name:"Open file",exact:true}).click();
      // Same relative path, two independent checkout snapshots. A return
      // visit without a publication must recover the original binding.
      const {snapshot}=await (await graph).json();
      assert.ok(snapshot);
      assert.equal((await (await slice).json()).snapshot,snapshot);
      if(snapshots.has(alias)) assert.equal(snapshot,snapshots.get(alias));
      else assert.ok(![...snapshots.values()].includes(snapshot));
      snapshots.set(alias,snapshot);
      const text=await page.locator("#source[open] pre").innerText();
      assert.equal(text.trim(),"export function "+declaration+"(){}");
      await page.keyboard.press("Escape");
      await page.getByRole("button",{name:"← Back",exact:true}).click();
      await file.waitFor();
      assert.equal(await file.getAttribute("aria-pressed"),"true");
      assert.ok(await page.getByRole("button",{name:"← Back",exact:true}).isDisabled());
      await openFromNetwork();
      await page.getByRole("button",{name:"Open file",exact:true}).waitFor().catch(async error=>{
        const state=await page.locator("#health,#summary,#status,#inspector h2").allTextContents();
        throw new Error(alias+" after Back · "+state.join(" · ")+" · "+error.message);
      });
    }
    // Hold a real decoded slice past checkout selection. Even a completed
    // read that can no longer be stopped must not replace the new source.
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
    const open=page.getByRole("button",{name:"Open file",exact:true});
    await open.click();
    await page.waitForFunction(()=>typeof window.releaseSlice==="function");
    await picker.selectOption("main");
    await openFromNetwork();
    await open.click();
    const currentSource=page.locator("#source[open] pre");
    assert.equal((await currentSource.innerText()).trim(),"export function select(){}");
    await page.evaluate(async()=>{
      window.releaseSlice();
      delete window.releaseSlice;
      await new Promise(requestAnimationFrame);
    });
    assert.equal((await currentSource.innerText()).trim(),"export function select(){}");
    await page.keyboard.press("Escape");
    await picker.selectOption("feature");
    await page.getByRole("button",{name:"Architecture",exact:true}).click();
    await choose();
    await verify("Unresolved symbol");
    await capacity(browser,server,local,[cwd,other],lanes);
    const button=name=>page.getByRole("button",{name,exact:true});
    const metric=name=>page.locator(".metric").filter({hasText:name});
    const verifyNumber=async(row,value)=>assert.equal(await row.locator("strong").evaluate(
      (node,expected)=>node.textContent===expected.toLocaleString(),value),true);
    const compare=async(label,report)=>{
      await page.getByRole("heading",{name:label,exact:true}).waitFor();
      for(const [name,key] of [["Calls","calls"],["Average tokens avoided","average_tokens_avoided"],
        ["Measured savings","measured_tokens_saved"],["Modeled savings","average_modeled_tokens_avoided"],
        ["Maximum avoided","maximum_tokens_avoided"]])
        await verifyNumber(metric(name),report[key]);
      await metric("Average tokens avoided").click();
      const details=page.locator("#details");
      await details.getByText(report.estimator,{exact:true}).waitFor();
      await details.getByText(report.detail_availability,{exact:true}).waitFor();
      const policy=report.average_policy;
      await details.getByText(policy.directory_walk_baseline_percent+"% of folder baseline · "+
        policy.atlas_payload_percent+"% of Atlas payload",{exact:true}).waitFor();
      const bucket=report.buckets[0];
      const labelText=bucket.token_savings_bucket.replaceAll("_"," ");
      await button(labelText.charAt(0).toUpperCase()+labelText.slice(1)+" · "+bucket.calls+(bucket.calls===1?" call":" calls")).click();
      await details.getByText("Report fields",{exact:true}).click();
      assert.equal(JSON.parse(await details.locator("pre").textContent()).estimated_saved,bucket.estimated_saved);
    };
    await button("Token Savings").click();
    const range=page.getByLabel("Time range");
    assert.equal(await range.inputValue(),"7d");
    const headline=page.locator(".total .metric");
    await verifyNumber(headline,siblingReport.average_tokens_avoided);
    assert.ok(await headline.locator("span").evaluate((split,report)=>
      split.textContent.includes(report.measured_tokens_saved.toLocaleString()+" measured") &&
      split.textContent.includes(report.average_modeled_tokens_avoided.toLocaleString()+" modeled"),siblingReport));
    await page.locator(".week button.day[aria-pressed=true]").click();
    await page.getByText("Categories and confidence").click();
    await page.locator(".dayInfo details[open] p").first().waitFor();
    await button("Rate").click();
    await page.locator(".daily .dot").first().waitFor();
    // Two summaries of a tiny file cost more than the baseline. The rate
    // must stay visible below zero, even when overhead exceeds 100%.
    const dailyRates=await page.locator(".daily button.day").evaluateAll(days=>days.map(day=>({
      period:day.dataset.period,label:day.querySelector("b").textContent,
      position:parseFloat(day.querySelector(".dot").style.top)
    })));
    const trendDays=local(other,["token","--trend","day"]).periods;
    assert.ok(dailyRates.length && dailyRates.every(day=>day.position>=0 && day.position<=100));
    assert.ok(await page.locator(".daily .zero").evaluate(rule=>parseFloat(rule.style.top)<100));
    await button("Calls").click();
    await page.locator(".daily .bar").first().waitFor();
    await button("Table").click();
    assert.equal(await page.locator(".trend tbody tr").count(),7);
    for(const {period,label} of dailyRates){
      const row=page.locator(".trend tr").filter({has:page.locator('[data-period="'+period+'"]')});
      const {savings_rate}=trendDays.find(day=>day.period===period);
      assert.equal(label,await page.evaluate(rate=>
        rate.toLocaleString(undefined,{style:"percent",maximumFractionDigits:1}),savings_rate));
      assert.equal(await row.locator("td").nth(4).textContent(),label);
      const date=row.getByRole("button");
      assert.ok((await date.getAttribute("aria-label")).includes(await date.innerText()));
    }
    await range.selectOption("30d");
    await page.waitForFunction(()=>document.querySelectorAll(".daily .day").length===30);
    await page.locator(".sourceBar").first().press("Enter");
    await page.locator(".sourceBar[aria-pressed=true]").waitFor();
    await range.selectOption("");
    await compare("feature · local events",siblingReport);
    assert.equal(await button("Repository").count(),0);
    await picker.selectOption("main");
    await button("Repository").click();
    const calls=page.locator(".stat").filter({hasText:"Calls"}).locator("strong");
    await calls.getByText("3",{exact:true}).waitFor();
    await page.getByText(/^Synced /).waitFor();
    const second=await browser.newPage();
    await second.goto(url);
    await second.getByRole("button",{name:"Token Savings",exact:true}).click();
    await second.getByRole("button",{name:"Repository",exact:true}).click();
    const peerCalls=second.locator(".stat").filter({hasText:"Calls"}).locator("strong");
    await peerCalls.getByText("3",{exact:true}).waitFor();
    await button("Rate").click();
    const day=page.locator(".daily button[aria-pressed=true]");
    await day.focus();
    const selectedDay=await day.getAttribute("data-period");
    assert.ok((await day.getAttribute("aria-label")).includes(await day.locator(".dayLabel").innerText()));
    record(other);
    // Neither tab may rely on a CLI report to import this event.
    await Promise.all([calls,peerCalls].map(row=>row.getByText("4",{exact:true}).waitFor({timeout:5000})));
    assert.equal(await day.getAttribute("data-period"),selectedDay);
    assert.ok(await day.evaluate(b=>b===document.activeElement));
    assert.equal(await button("Rate").getAttribute("aria-pressed"),"true");
    await second.close();
    await range.selectOption("");
    siblingReport=local(other,["token"]);
    assert.equal(siblingReport.calls,3);
    const current=local(cwd,["token"]);
    assert.equal(current.calls,4);
    await compare("Retained repository totals",current);
    const dashboard=(...args)=>require("node:util").stripVTControlCharacters(
      execFileSync(exe,["token","--view","tui",...args],{...opts,encoding:"utf8"}));
    const tui=dashboard();
    assert.ok(tui.includes("Lookups: "+current.calls));
    assert.ok(tui.includes(current.average_tokens_avoided.toLocaleString("en-US")));
    // Withhold only the disposable sibling's Git link. Keep all retained events.
    const link=join(other,".git"),paused=join(other,".git-paused");
    renameSync(link,paused);
    try {
      await page.getByText(/^Partial · feature unavailable · Last full sync /).waitFor();
      await verifyNumber(metric("Calls"),current.calls);
      await verifyNumber(metric("Average tokens avoided"),current.average_tokens_avoided);
    } finally {renameSync(paused,link);}
    await page.getByText(/^Synced /).waitFor();
    assert.equal(local(cwd,["token"]).calls,current.calls);
    await picker.selectOption("feature");
    await button("Architecture").click();
    assert.match(await tool("atlas_worktree_remove",{worktree:"feature"}),/status: retired/);
    assert.throws(compareFindings,error=>error.status===1 && !error.stdout.length);
    await page.locator("#health").filter({hasText:"Checkout changed"}).waitFor();
    // A held refusal in one checkout must wake on activity in the other.
    await reportMain();
    await page.locator(".lane").filter({hasText:"Still working on main"}).waitFor();
    assert.equal(await picker.inputValue(),"feature");
    write(other,"export function select(){}\n");
    await picker.selectOption("main");
    await choose();
    await verify("Verified declaration");
    const combined=local(cwd,["token"]);
    assert.equal(combined.calls,mainReport.calls+siblingReport.calls);
    assert.equal(combined.measured_tokens_saved,mainReport.measured_tokens_saved+siblingReport.measured_tokens_saved);
    await button("Token Savings").click();
    await range.selectOption("");
    await compare("main · control · local events",mainReport);
    await button("Repository").click();
    await compare("Retained repository totals",combined);
    const trend=local(cwd,["token","--trend","day"]);
    const byDay=dashboard("--trend","day");
    assert.ok(byDay.includes("window: day") && byDay.includes(trend.estimate_scope));
    await page.getByLabel("Time range").selectOption("day");
    await page.getByText("Estimated savings by day · "+trend.estimator+" · "+trend.detail_availability,{exact:true}).waitFor();
    assert.ok(trend.periods.length);
    for(const period of trend.periods){
      const row=metric(period.period+" · "+period.calls+(period.calls===1?" call":" calls"));
      await verifyNumber(row,period.estimated_saved);
      await row.click();
      await page.locator("#details").getByText(trend.estimate_scope,{exact:true}).waitFor();
      const categories=page.locator("#details .category");
      assert.equal(await categories.count(),period.buckets.length);
      for(const [index,bucket] of period.buckets.entries()){
        const category=categories.nth(index);
        await category.locator(":scope > summary").press("Enter");
        await category.getByText(bucket.confidence,{exact:true}).waitFor();
        await category.getByText(bucket.baseline_kind.replaceAll("_"," "),{exact:true}).waitFor();
        assert.equal(await category.locator("p").first().evaluate(
          (node,value)=>node.textContent===value.toLocaleString(),bucket.estimated_saved),true);
        await category.getByText("Report fields",{exact:true}).click();
        assert.deepEqual(JSON.parse(await category.locator("pre").textContent()),bucket);
      }
    }
    console.log("Verified exact checkout metrics and retained repository totals, policy, breakdown and daily trend");
    console.log("Verified private checkout mapping, shared display names, alias retirement and continued control navigation");
  } finally {
    await browser?.close();
    await server?.close();
    await mcp?.close();
    rmSync(root,{recursive:true,force:true});
  }
}
check().catch(error=>{console.error(error.message.slice(0,480));process.exitCode=1;});
