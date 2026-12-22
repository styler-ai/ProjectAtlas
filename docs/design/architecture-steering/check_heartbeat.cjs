const checkout=require("./checkout.cjs");
// Exercise the packaged loopback server without a browser's connection pool.
const {execFileSync}=require("node:child_process");
const {writeFileSync,rmSync}=require("node:fs");
const {join}=require("node:path");
const {setTimeout:sleep}=require("node:timers/promises");
const assert=require("node:assert/strict");
const {isDeepStrictEqual}=require("node:util");
const {startCenter}=require("../../../plugins/projectatlas/scripts/center-host.cjs");

async function check(){
  const {executable}=require("./native.cjs")();
  const cwd=checkout("atlas-heartbeat-");
  const cli=(args,data)=>JSON.parse(execFileSync(executable,["--format","json",...args],
    {cwd,input:JSON.stringify(data),env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1"}}));
  const save=value=>writeFileSync(join(cwd,"source.ts"),"export const value = "+value+";\n");
  let server;
  try {
    save(1);
    cli(["init"]);
    const target={project_instance:cli(["memory","status"]).project_instance,
      agent_instance:"listener",assignment:"1-listen"};
    const update=(action,expected_revision)=>cli(["memory","update","--input","-"],{
      scope:"assignment",target,expected_revision,change:{action,terms:{
        outcome:action+" observation",completion:"Verified",constraints:"private-canary"}}});
    const {revision}=update("admit","0");
    server=await startCenter({cwd,executable});
    const lane=await server.admit(target,revision);
    const observe=sequence=>lane.observe({sequence,status:"active",file:"source.ts",current:"Work "+sequence,open:[]});
    await observe(1);
    const url=new URL(server.url);
    const query=async(body,signal)=>{
      const response=await fetch(url.origin+"/api",{method:"POST",signal:signal||AbortSignal.timeout(2500),
        headers:{Origin:url.origin,Authorization:"Bearer "+url.hash.slice(1),"Content-Type":"application/json"},
        body:JSON.stringify(body)});
      assert.equal(response.status,200);
      const text=await response.text();
      assert.ok(!text.includes("private-canary") && !text.includes(lane.binding.key));
      return JSON.parse(text);
    };
    const snapshot=(row,waitMs,signal)=>query({op:"workspace",slot:0,waitMs,
      known:row?[{id:row.id,catalog:row.revision,activityId:row.activityId}]:[]},signal);
    async function ready(previous){
      const start=performance.now();
      while(performance.now()-start<10000){
        const {heldMs,checkouts:[row]}=await snapshot();
        assert.equal(heldMs,0);
        if(row.status==="Current" && row.revision!==previous)return row;
        await sleep(40);
      }
      throw Error("No current publication");
    }
    const row=await ready();
    assert.equal(row.activity[0].event.current,"Work 1");
    const idle=await snapshot(row,180);
    assert.ok(idle.heldMs>=170 && idle.heldMs<1000);
    assert.equal(idle.checkouts[0].activity,undefined);
    // Two held sockets leave an ordinary immediate read and a third tab serviceable.
    const held=[snapshot(row,1400),snapshot(row,1400)];
    await sleep(150);
    const extra=await snapshot(row,1400);
    assert.equal(extra.heldMs,0);
    assert.equal((await snapshot(row)).heldMs,0);
    const start=performance.now();
    await observe(2);
    for(const result of await Promise.all(held)){
      assert.ok(result.heldMs>=60 && result.heldMs<1400);
      assert.equal(result.checkouts[0].activity[0].event.current,"Work 2");
    }
    const activityMs=Math.round(performance.now()-start);
    const active=await ready();
    const abort=new AbortController();
    const closed=snapshot(active,1400,abort.signal).then(()=>false,e=>e.name==="AbortError");
    await sleep(150);
    abort.abort();
    assert.ok(await closed);
    await sleep(150);
    const pending=[snapshot(active,1400),snapshot(active,1400)];
    await sleep(150);
    const beforeSave=performance.now();
    save(2);
    for(const result of await Promise.all(pending)){
      assert.ok(result.heldMs>=60 && result.heldMs<1400);
      const next=result.checkouts[0];
      assert.ok(next.status!=="Current" || next.revision!==active.revision);
    }
    const saveMs=Math.round(performance.now()-beforeSave);
    const fresh=await ready(active.revision);
    assert.equal(fresh.activity[0].event.current,"Work 2");
    assert.equal(fresh.activity[0].stale,false);
    // A second publication makes a wait against the old revision return
    // immediately. Count elapsed time, not replies, and advance the cursor
    // without replacing the activity whose expiry we are testing.
    save(3);
    await ready(fresh.revision);
    let known=fresh, stale, advanced=false;
    const deadline=start+21600;
    while(performance.now()<deadline){
      const {heldMs,checkouts:[r]}=await snapshot(known,1200);
      if(r.status==="Current"){
        if(r.revision!==fresh.revision) advanced=true;
        known=r;
        const item=r.activity?.[0];
        if(item) {
          assert.equal(item.session,fresh.activity[0].session);
          assert.equal(item.event.current,"Work 2");
          assert.equal(item.stale,item.age>=15);
          if(item.stale){stale=r;break;}
        }
      }
      if(heldMs<30) await sleep(30);
    }
    assert.ok(advanced,"missed the second publication");
    assert.ok(stale && stale.activityId!==fresh.activityId,"missing activity expiry");
    assert.ok(performance.now()-start>=15000 && performance.now()<deadline);
    const revised=snapshot(stale,1400);
    await sleep(150);
    const replacement=update("revise",revision);
    assert.equal(replacement.status,"changed");
    const committed=performance.now();
    const changed=await revised;
    assert.ok(changed.heldMs<1400);
    // Loss of verification can wake a held request before the external
    // commit is visible. Require the exact new assignment within the same
    // bounded interval, even if an earlier Current row was still in flight.
    const replaced=row=>row.status==="Current" && row.id!==stale.id &&
      row.assignments?.rows.some(a=>isDeepStrictEqual(a.target,target) && a.revision===replacement.revision);
    let latest=changed.checkouts[0];
    while(!replaced(latest) && performance.now()-committed<1400){
      await sleep(30);
      latest=(await snapshot()).checkouts[0];
    }
    const replacementMs=Math.round(performance.now()-committed);
    assert.ok(replacementMs<1400);
    assert.equal(latest.status,"Current");
    assert.notEqual(latest.id,stale.id);
    assert.equal(latest.assignments.rows.length,1);
    assert.deepEqual(latest.assignments.rows[0].target,target);
    assert.equal(latest.assignments.rows[0].revision,replacement.revision);
    assert.deepEqual(latest.activity,[]);
    // A changed ignore policy must interrupt a live wait immediately. After
    // acknowledgement the same refusal may wait, even without a verified frame.
    writeFileSync(join(cwd,".gitignore"),"source.ts\n");
    let refusal;
    const stop=performance.now()+8000;
    while(performance.now()<stop){
      const {checkouts:[row]}=await snapshot();
      if(row.status==="Refresh required"){refusal=row;break;}
      await sleep(60);
    }
    assert.ok(refusal && !refusal.id && !refusal.catalog);
    assert.equal(refusal.scope,"full");
    assert.ok(["policy_drift","paths_changed"].includes(refusal.reason));
    const waiting=await query({op:"workspace",waitMs:250,known:[{status:refusal.status}]});
    assert.ok(waiting.heldMs>=230 && waiting.heldMs<1200);
    assert.equal(waiting.checkouts[0].status,refusal.status);
    assert.equal((await snapshot()).heldMs,0);
    cli(["watch","--once"]);
    const recovered=await ready(latest.revision);
    assert.notEqual(recovered.revision,latest.revision);
    console.log("Verified bounded waits, saturation, legacy callers, disconnect, stale activity and reassignment",{activityMs,saveMs,replacementMs});
  } finally {
    await server?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}
check().catch(e=>{console.error(e.message.slice(0,320),e.stack.split("\n").filter(l=>l.includes("check_heartbeat.cjs")).at(0));process.exitCode=1;});
