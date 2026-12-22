const checkout=require("./checkout.cjs");
const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
// Confirm a dense frontier stays paged and the second hop changes actual topology.
const {mcpEvidence}=require("./check_graph.cjs");
const {chromium}=require("playwright");
const {execFileSync}=require("node:child_process");
const {join}=require("node:path");
const {writeFileSync,rmSync}=require("node:fs");
const assert=require("node:assert/strict");

async function check(){
  const {executable:exe,screenshot,graphOnly}=require("./native.cjs")({capture:true,fanout:true});
  const cwd=checkout("atlas-frontier-");
  const opts={cwd,env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1"}};
  const write=(file,content)=>writeFileSync(join(cwd,file),content);
  let browser,server;
  try {
    write("entry.ts","import { step } from './middle';\nexport function run(){step();}\n");
    write("middle.ts","import { work } from './end';\nexport function step(){work();}\n");
    write("end.ts","export function work(){}\n");
    write("fan.ts","export const anchor=1;\n");
    for(let i=0;i<201;i++) write("file"+i+".ts","import { anchor } from './fan';\nexport const v"+i+"=anchor;\n");
    // External and unresolved references must not fill the cross-file sample
    // before real imports are admitted.
    write("external.ts",Array.from({length:420},(_,i)=>"import {v"+i+"} from 'pkg-"+i+"';").join("\n"));
    execFileSync(exe,["init"],opts);
    server=startLocal(exe,graphOnly?["center","--graph-only"]:["center"],opts);
    const url=await server.link(10000);
    browser=await chromium.launch();
    const page=await browser.newPage({viewport:{width:1440,height:900}});
    page.setDefaultTimeout(7500);
    const errors=[];
    page.on("pageerror",error=>errors.push(error.message));
    await page.goto(url);
    const button=name=>page.getByRole("button",{name,exact:true});
    if(!graphOnly) {
      await button("Code & Docs Graph").click();
      await page.locator(".networkPlot").waitFor();
    }
    const choose=async path=>{
      await page.getByLabel("File or purpose").fill(path);
      await button("Find").click();
      await page.locator(".result").filter({hasText:path}).first().click();
    };
    await choose("entry.ts");
    await page.locator(".node[title='middle.ts']").waitFor();
    assert.equal(await page.locator(".node[title='end.ts']").count(),0);
    await page.getByLabel("Depth").selectOption("2");
    await button("Apply").click();
    await page.locator(".node[title='end.ts']").waitFor();
    assert.ok(await page.locator(".node[title='middle.ts']").isVisible());
    assert.ok(await button("Next page →").isHidden());
    await button("List view").click();
    await page.getByText(/Hop 2/).first().waitFor();
    await button("Graph view").click();
    await choose("fan.ts");
    await page.getByLabel("Direction").selectOption("inbound");
    await page.getByLabel("Relation").selectOption("imports");
    const graph=()=>page.waitForResponse(response=>response.url().endsWith("/api") &&
      response.request().postDataJSON().op==="graph");
    const first=graph();
    await button("Apply").click();
    const seen=new Set();
    let next=await first,pages=0;
    for(;;){
      const bytes=await next.body();
      assert.equal(next.status(),200,bytes.toString().slice(0,100));
      assert.ok(bytes.length<=262144);
      const data=JSON.parse(bytes).graph;
      assert.ok(data.rows.length<=24 && ++pages<=12);
      for(const row of data.rows){
        const file=row.source.entity.selector.path;
        assert.match(file,/^file[0-9]+\.ts$/);
        assert.ok(!seen.has(file));
        seen.add(file);
      }
      if(pages===2 && data.rows.length){
        // Replay the actual continuation copied from the second page.
        await page.locator(".edge").first().click();
        await page.getByText("CLI and MCP evidence").click();
        const evidence=page.getByRole("complementary").locator("details").last().locator("pre");
        const [forwarder,...args]=JSON.parse(await evidence.first().innerText());
        const params=JSON.parse(await evidence.nth(1).innerText());
        assert.equal(forwarder,"atlas");
        assert.ok(params.cursor && args.includes(params.cursor));
        const cli=JSON.parse(execFileSync(exe,["--format","json",...args],opts)).symbol_relations;
        const paths=rows=>rows.map(r=>r.source.entity.selector.path);
        assert.deepEqual(paths(cli.rows),paths(data.rows));
        assert.equal(cli.generation,data.generation);
        const wire=await mcpEvidence(exe,opts,params);
        const fields=wire.split("\n").map(line=>line.trim());
        assert.ok(fields.includes("generation: "+data.generation));
        const members=new Set(fields.filter(f=>/^path: file[0-9]+\.ts$/.test(f)).map(f=>f.slice(6)));
        assert.deepEqual(members,new Set(paths(data.rows)));
      }
      if(!data.continuation){
        assert.ok(seen.size===201 || (data.truncated && data.reached_limits.length));
        break;
      }
      await page.locator(".edge").first().waitFor();
      if(pages===1){
        assert.ok(data.truncated);
        await page.locator(".edge").first().focus();
        await page.locator(".map.previewing .edge.related").first().waitFor();
        assert.ok(await page.locator(".map.previewing .node:not(.related)").count()>1);
        if(screenshot) await page.screenshot({path:screenshot});
      }
      const pending=graph();
      await button("Next page →").click();
      next=await pending;
    }
    assert.ok(pages>1);
    await button("← Back").click();
    await page.locator(".edge").first().waitFor();
    await button("Next page →").waitFor();
    // Standalone Graph follows external publications. The Center owns its observer.
    const save=()=>write("fan.ts","export const anchor=2;\n");
    if(graphOnly) {
      save();
      execFileSync(exe,["watch","--once"],opts);
      await button("Refresh").click();
      await page.getByText(/Snapshot changed/).waitFor();
      assert.ok(await button("← Back").isDisabled());
      await button("Find current files").click();
      await page.locator(".result").first().waitFor();
      await button("Refresh").click();
      await page.locator(".result").first().waitFor();
      assert.ok(await button("← Back").isDisabled());
      await page.locator(".result").filter({hasText:"fan.ts"}).first().click();
      await page.locator("#options").waitFor();
      await button("← Back").click();
      await page.locator(".result").first().waitFor();
      assert.ok(await button("← Back").isDisabled());
    } else {
      const previous=(await next.json()).snapshot;
      const refreshed=page.waitForResponse(r=>r.url().endsWith("/api") && r.ok() &&
        r.request().postDataJSON().op==="graph" && r.request().postDataJSON().snapshot!==previous);
      save();
      const response=await refreshed;
      assert.notEqual((await response.json()).snapshot,previous);
      assert.equal(response.request().postDataJSON().cursor,undefined);
      await button("← Back").and(page.locator(":disabled")).waitFor();
      await button("Next page →").waitFor();
    }
    const overview=page.waitForResponse(response=>response.url().endsWith("/api") &&
      response.request().postDataJSON().op==="network");
    await button("Network").click();
    const response=await overview;
    assert.ok(response.ok());
    const {network}=await response.json();
    assert.ok(network.truncated);
    assert.ok(network.files.length<=96);
    const imports=network.links.filter(edge=>edge.kind.value==="imports");
    assert.ok(imports.length>=90 && imports.length<=96,imports.length+" imports in the bounded network");
    assert.ok(imports.every(link=>network.files[link.source].path!=="external.ts"));
    await page.locator("#summary").filter({hasText:"Partial results"}).waitFor();
    if(graphOnly) {
      // The first query against an externally replaced generation may have
      // to verify every source. Only an unpinned search can restart safely.
      const refs=Array.from({length:201},(_,i)=>"[file "+i+"](file"+i+".ts)\n");
      for(const size of [1,24,201]) write("guide-"+size+".md",refs.slice(0,size).join(""));
      execFileSync(exe,["scan"],opts);
      const search=page.getByLabel("File or purpose");
      await search.fill("guide-1.md");
      await button("Find").click();
      await page.locator(".result").filter({hasText:"guide-1.md"}).first().waitFor();
      write("guide-1.md","Changed again");
      await button("Refresh").click();
      await page.getByText(/Saved files changed/).waitFor();
      assert.equal(await page.locator(".result").count(),0);
      execFileSync(exe,["watch","--once"],opts);

      let attempts=0,stalled=true;
      await page.route("**/api",route=>{
        if(route.request().postDataJSON().op!=="find")return route.continue();
        attempts++;
        return stalled || attempts===1 ? route.fulfill({status:408,body:"Read deadline reached"}) : route.continue();
      });
      await button("Find current files").click();
      await page.locator("#status").filter({hasText:/verification.*try again/i}).waitFor();
      assert.equal(attempts,2);
      stalled=false;
      attempts=0;
      await button("Find current files").click();
      await page.locator(".result").filter({hasText:"guide-1.md"}).first().waitFor();
      assert.equal(attempts,2);
    }
    assert.deepEqual(errors,[]);
    console.log("Verified second hop, keyboard emphasis and",seen.size,"distinct admitted links over",pages,"pages from 201 candidates");
  } finally {
    await browser?.close();
    await server?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}
check().catch(error=>{console.error(error.message.replace(/#[a-f0-9]{64}/g,"#…").slice(0,480));process.exitCode=1;});
