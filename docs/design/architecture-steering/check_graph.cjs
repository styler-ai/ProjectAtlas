const checkout=require("./checkout.cjs");
const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
// Exercise the packaged browser with a private checkout and real graph publication.
const { chromium } = require("playwright");
const { execFileSync } = require("node:child_process");
const { writeFileSync, rmSync } = require("node:fs");
const { join } = require("node:path");
const { once } = require("node:events");
const assert = require("node:assert/strict");

// Start the MCP process on a different indexed root to verify per-call selection.
async function mcpEvidence(executable, options, args) {
  const other = checkout("atlas-control-");
  const control = {...options, cwd:other};
  let host;
  try {
    writeFileSync(join(other,"control.ts"),"export const control = true;\n");
    execFileSync(executable,["init"],control);
    host = startLocal(executable,["mcp"],control);
    const lines = require("node:readline").createInterface({input:host.stdout});
    const send = request => host.stdin.write(JSON.stringify({jsonrpc:"2.0",...request})+"\n");
    async function call(id,method,params) {
      const response = once(lines,"line",{signal:AbortSignal.timeout(10000)});
      send({id,method,params});
      const [line] = await response;
      const frame = JSON.parse(line);
      assert.equal(frame.id,id);
      assert.ok(frame.result && !frame.result.isError);
      return frame.result;
    }
    await call(1,"initialize",{protocolVersion:"2024-11-05",capabilities:{},clientInfo:{name:"center-check",version:"1"}});
    send({method:"notifications/initialized"});
    const report = await call(2,"tools/call",{name:"atlas_symbol_relations",arguments:args});
    const evidence = report.content.map(c=>c.text).join("\n");
    return evidence;
  } finally {
    await host?.close();
    rmSync(other,{recursive:true,force:true});
  }
}

module.exports = {mcpEvidence};

async function verifyMcp(executable, options, args, expected) {
    const evidence = await mcpEvidence(executable, options, args);
    if (expected) {
      // The fixture has one relation. Check whole TOON fields so canonical
      // identities containing the same words cannot satisfy the assertion.
      const fields = evidence.split("\n").map(line=>line.trim());
      for (const [key,value] of Object.entries(expected)) {
        assert.ok(fields.includes(key+": "+value), "Missing MCP field "+key);
      }
    } else {
      assert.ok(evidence.includes("design.md") && evidence.includes("documented_by"));
    }
}

async function checkUsage(executable,browser) {
  const cwd=checkout("atlas-usage-");
  const options={cwd,env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1"}};
  const page=await browser.newPage({viewport:{width:1440,height:900}});
  page.setDefaultTimeout(10000);
  const button=name=>page.getByRole("button",{name,exact:true});
  const result=text=>page.getByRole("heading",{name:"Declaration usage · "+text,exact:true});
  let service;
  try {
    writeFileSync(join(cwd,"helpers.rs"),"fn unused() {}\npub fn exported() {}\nfn used() {}\npub fn start() { used(); }\n");
    execFileSync(executable,["init"],options);
    service=startLocal(executable,["center"],options);
    await page.goto(await service.link(10000));
    await button("Architecture Monitor").click();
    await page.locator('[data-control="tag-dead-code"]').click();
    await button("Open graph").click();
    const file=async path=>{
      await page.locator('.networkFile[title="'+path+'"]').dblclick();
      await page.getByLabel("Layout",{exact:true}).selectOption("dependencies");
    };
    const check=async (name,status)=>{
      await page.getByLabel("Exact symbol").fill(name);
      await button("Apply").click();
      await page.locator("#inspector h2").filter({hasText:name}).waitFor();
      await button("Check usage in Monitor").press("Enter");
      await result(status).waitFor();
      await page.locator(".monitor strong").filter({hasText:"fn "+name}).waitFor();
      assert.match(await page.locator('[data-control="tag-dead-code"]').innerText(),/Unchecked/);
    };
    await file("helpers.rs");
    for(const name of ["used","exported"]) {
      await check(name,"No candidate");
      await button("Open graph").click();
    }
    await check("unused","Candidate");
    writeFileSync(join(cwd,"handler.rs"),'fn receive() {}\npub fn configure() { install_callback("receive"); }\n');
    await page.getByText(/Select a declaration in the graph/).waitFor();
    assert.equal(await result("Candidate").count(),0);
    await button("Open graph").click();
    await button("Check usage in Monitor").click();
    await result("Inconclusive").waitFor();
    await page.getByText(/unresolved usage/).waitFor();
    await button("Open graph").click();
    await button("Network").click();
    await file("handler.rs");
    await check("receive","Inconclusive");
    await button("Open graph").click();
    await button("Network").click();
    await button("List view").click();
    const search=page.getByRole("searchbox",{name:"Filter list"});
    await search.fill("helper");
    await search.press("ArrowLeft");
    const updated=page.locator(".networkFileRow").filter({hasText:"helper-new.rs"});
    writeFileSync(join(cwd,"helper-new.rs"),"pub fn new_helper() {}\n");
    await updated.waitFor();
    assert.ok(await search.evaluate(el=>document.activeElement===el && el.selectionStart===5),
      "live publication stole keyboard focus or moved the insertion point");
    assert.equal(await search.inputValue(),"helper");
    await service.close();
    service=null;
    // Fill one network page with a connected ring and the three source files above.
    for(let i=0;i<93;i++) writeFileSync(join(cwd,"note-"+i+".md"),"[Next](note-"+((i+1)%93)+".md)\n");
    execFileSync(executable,["scan"],options);
    service=startLocal(executable,["center"],options);
    await page.setViewportSize({width:420,height:800});
    await page.goto(await service.link(10000));
    await button("Code & Docs Graph").click();
    const files=page.locator(".networkPlot .networkFile");
    await files.nth(95).waitFor();
    await button("Fit").click();
    const hitTargets=async()=>files.evaluateAll(nodes=>{
      const plot=nodes[0].parentElement.getBoundingClientRect();
      const boxes=nodes.map(node=>node.getBoundingClientRect());
      const inside=boxes.every(b=>b.left>=plot.left && b.top>=plot.top && b.right<=plot.right && b.bottom<=plot.bottom);
      let closest=Infinity,pair=[];
      boxes.forEach((b,i)=>boxes.slice(0,i).forEach((a,j)=>{
        const gap=Math.max(a.left-b.right,b.left-a.right,a.top-b.bottom,b.top-a.bottom);
        if(gap<closest){closest=gap;pair=[i,j];}
      }));
      return {inside,closest,pair};
    });
    const fit=await hitTargets();
    assert.ok(fit.inside && fit.closest>=0,JSON.stringify(fit));
    const plot=page.locator(".networkPlot");
    for(let i=0;i<4;i++)await plot.dispatchEvent("wheel",{deltaY:100});
    assert.deepEqual(await hitTargets(),fit);
    for(const i of fit.pair){
      const target=files.nth(i);
      await target.click();
      assert.equal(await target.getAttribute("aria-pressed"),"true");
    }
    await button("3D").click();
    await button("Zoom out").click();
    await button("List view").click();
    await search.fill("note-91.md");
    await page.locator(".networkFileRow").filter({hasText:"note-91.md"}).press("Enter");
    await button("Graph view").click();
    await page.locator('.networkFile[title="note-91.md"][aria-pressed=true]').waitFor();
    await button("2D").click();
    assert.deepEqual(await hitTargets(),fit);
    assert.equal(await page.getByRole("banner").count(),1);
    for(const tab of await page.locator("nav .tab").all())
      assert.ok((await tab.getAttribute("aria-label")).includes(await tab.innerText()));
  } finally {
    await page.close();
    await service?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}

async function check() {
  const {executable,screenshot}=require("./native.cjs")({capture:true});
  const cwd = checkout("atlas-browser-");
  const options = { cwd, env: {...process.env, PROJECTATLAS_NO_TELEMETRY:"1"} };
  const cli = (...args) => JSON.parse(execFileSync(executable, ["--format","json",...args], options));
  let browser, service, page;
  try {
    writeFileSync(join(cwd,"index.ts"),"import { work } from './read';\nexport function run() { work(); }\n");
    writeFileSync(join(cwd,"read.ts"),"export function work() { return 'ready'; }\n");
    writeFileSync(join(cwd,"design.md"),"# Reader\n\n[Entry point](index.ts)\n");
    writeFileSync(join(cwd,"missing.md"),"# Links\n[a](absent.rs)\n[b](../out.rs)\n[c](ignored.rs)\n");
    writeFileSync(join(cwd,".gitignore"),"ignored.rs\n");
    writeFileSync(join(cwd,"ignored.rs"),"");
    writeFileSync(join(cwd,"external.ts"),'import { readFile } from "node:fs";\nimport { work } from "./read";\n');
    // Two providers match an explicit non-intrinsic import. The consumer's
    // expression also prevents complete coverage. Preserve both facts.
    writeFileSync(join(cwd,"consumer.F90"),"program Consumer\n  use, NON_INTRINSIC :: ISO_C_BINDING, only: fixture_value\n  print *, abs(-1)\nend program Consumer\n");
    writeFileSync(join(cwd,"repository.f90"),"module iso_c_binding\n  integer, parameter :: fixture_value = abs(-1)\nend module iso_c_binding\n");
    writeFileSync(join(cwd,"duplicate.f90"),"MODULE ISO_C_BINDING\n  INTEGER, PARAMETER :: FIXTURE_VALUE = 1\nEND MODULE ISO_C_BINDING\n");
    cli("init");
    const purpose = "Start the reader for <em>drafts</em> & notes";
    cli("purpose","set","index.ts",purpose);
    service = startLocal(executable, ["center", "--graph-only"], options);
    service.stderr.pipe(process.stderr);
    const url=await service.link(10000);
    browser = await chromium.launch();
    page = await browser.newPage({viewport:{width:1440,height:900}});
    page.setDefaultTimeout(5000);
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    await page.goto(url);
    assert.equal(new URL(page.url()).hash,"");
    assert.equal(await page.getByRole("banner").count(),1);
    const button = name => page.getByRole("button",{name});
    const search = page.getByLabel("File or purpose");
    await button(/index.ts.*Start the reader/).waitFor();
    await search.fill("Start the reader");
    const ranking = page.waitForResponse(r=>r.url().endsWith("/api") &&
      r.request().postDataJSON().query==="Start the reader");
    await button(/^Find$/).click();
    assert.equal((await (await ranking).json()).files[0].path,"index.ts");
    await page.locator(".result").first().filter({hasText:"index.ts"}).waitFor();
    await button(/index.ts.*Start the reader/).click();
    const purposeText = page.getByRole("complementary").getByText(purpose,{exact:true});
    await purposeText.waitFor();
    assert.equal(await purposeText.locator("em").count(),0);
    await button("Find communities").click();
    await page.getByText("Community 1",{exact:true}).waitFor();
    await page.getByText(/complete · converged/).waitFor();
    if (screenshot) await page.screenshot({path:screenshot+".community.png"});
    await page.locator(".result").filter({hasText:"read.ts"}).click();
    await page.getByRole("complementary").getByRole("heading",{name:"read.ts"}).waitFor();
    await button("← Back").first().click();
    await page.getByText("Community 1",{exact:true}).waitFor();
    await button("← Back").first().click();
    await button("Find communities").waitFor();
    await search.fill("");
    await button(/^Find$/).click();
    await button(/index.ts.*Start the reader/).click();
    await button(/read.ts/).first().waitFor();
    await page.getByLabel("Exact symbol").fill("run");
    await button("Apply").click();
    await button(/function.*work/).first().waitFor();
    assert.equal(await button("Check usage in Monitor").count(),0);
    await button("Open declaration").click();
    await page.getByRole("dialog").getByText(/function run/).waitFor();
    await page.keyboard.press("Escape");
    await button("Documentation backlinks").click();
    await button(/design.md/).first().waitFor();
    await button(/documents →/).click();
    await page.getByText("CLI and MCP evidence").click();
    const evidence = page.getByRole("complementary").locator("details").last().locator("pre");
    const args = JSON.parse(await evidence.first().innerText());
    assert.equal(args.shift(),"atlas");
    const relation = cli(...args).symbol_relations;
    assert.equal(relation.rows[0].source.entity.selector.path,"design.md");
    assert.equal(relation.rows[0].inbound_view,"documented_by");
    const mcp = JSON.parse(await evidence.nth(1).innerText());
    assert.equal(mcp.direction,"inbound");
    await verifyMcp(executable,options,mcp);
    await page.getByText("CLI and MCP evidence").click();
    await button(/design.md · 3/).click();
    await page.getByRole("dialog").getByText(/Entry point/).waitFor();
    await button("Close").click();
    // The graph can scroll horizontally. The form, inspector and page must
    // still fit a narrow window, including at a reduced CSS viewport on zoom.
    const original=page.viewportSize();
    for(const width of [420,768]){
      await page.setViewportSize({width,height:800});
      const edge=page.locator(".map .bridge").first();
      await edge.focus();
      await page.keyboard.press("Tab");
      await page.keyboard.press("Shift+Tab");
      const bounds=await edge.evaluate(node=>{
        const text=document.createRange();
        text.setStart(node.firstChild,0);
        text.setEnd(node.firstChild,"documents".length);
        const box=node.getBoundingClientRect();
        const canvas=document.querySelector("#canvas").getBoundingClientRect();
        return {overflow:document.documentElement.scrollWidth-innerWidth,
          visible:box.left>=canvas.left && box.right<=canvas.right,lines:text.getClientRects().length,
          keyboard:node.matches(":focus-visible") && getComputedStyle(node).outlineStyle==="solid"};
      });
      assert.deepEqual(bounds,{overflow:0,visible:true,lines:1,keyboard:true});
    }
    await page.setViewportSize(original);
    if (screenshot) await page.screenshot({path:screenshot});
    writeFileSync(join(cwd,"design.md"),"# Reader\n");
    await button("Refresh").click();
    await page.getByRole("status").getByText(/Saved files changed/).waitFor();
    cli("watch","--once");
    await button("Refresh").click();
    assert.equal(await button("← Back").first().isDisabled(),true);
    await button(/index.ts.*Start the reader/).waitFor();
    await button(/consumer.F90/).click();
    await page.getByLabel("Exact symbol").fill("Consumer");
    await button("Apply").click();
    const ambiguous = button(/imports →.*ambiguous/);
    await ambiguous.waitFor();
    await page.getByText("Coverage and provenance").click();
    await page.getByRole("complementary").getByText(/partial.*parser does not prove/).waitFor();
    await button("Find communities").click();
    await page.getByText(/Membership unavailable/).waitFor();
    assert.equal(await page.locator("#canvas .result").count(),0);
    await button("← Back").first().click();
    await ambiguous.click();
    await page.getByText("2 candidates",{exact:true}).waitFor();
    await page.getByText("Relation evidence",{exact:true}).click();
    const shown = JSON.parse(await page.getByRole("complementary").locator("details").first().locator("pre").innerText());
    assert.deepEqual(shown.resolution,{status:"ambiguous",reference:"ISO_C_BINDING",candidates:2});
    await page.getByText("CLI and MCP evidence").click();
    const [forwarder,...command] = JSON.parse(await evidence.first().innerText());
    assert.equal(forwarder,"atlas");
    const result = cli(...command).symbol_relations;
    assert.equal(result.anchor.entity.selector.symbol.name,"Consumer");
    assert.equal(result.anchor.coverage[0].state,"partial");
    assert.equal(result.rows.length,1);
    assert.deepEqual(result.rows[0].relation.resolution,shown.resolution);
    const requested = JSON.parse(await evidence.nth(1).innerText());
    assert.equal(requested.symbol,"Consumer");
    await verifyMcp(executable,options,requested,{...shown.resolution,state:"partial"});
    await button(/^Find$/).click();
    await button(/missing.md/).waitFor();
    await page.emulateMedia({reducedMotion:"reduce"});
    await page.setViewportSize({width:640,height:540});
    await button(/missing.md/).focus();
    await page.keyboard.press("Enter");
    await button(/absent.rs/).waitFor();
    assert.equal(await page.locator(".map .focus").count(),1);
    assert.equal(await page.locator("body").evaluate(node=>node.scrollWidth<=node.clientWidth),true);
    for (const [file,reason] of [["absent.rs","missing"],["ignored.rs","ignored"],["../out.rs","outside_root"]]) {
      await button(file).focus();
      await page.keyboard.press("Enter");
      await page.getByRole("complementary").getByText(reason,{exact:true}).waitFor();
    }
    await button("List view").click();
    await button("Graph view").click();
    await button("← Back").first().click();
    await button(/missing.md/).waitFor();
    await button(/external.ts/).click();
    const external = button(/external · outside file navigation/);
    await external.focus();
    await page.locator(".map.previewing .related:focus").waitFor();
    assert.equal(await page.locator(".map.previewing .node:not(.related)").count(),1);
    await external.click();
    await page.getByText("No local source selector").waitFor();
    await button(/read.ts/).first().click();
    await button("Open file").click();
    await page.getByRole("dialog").getByText(/ready/).waitFor();
    await page.keyboard.press("Escape");
    // Open a bounded page in a real index. Counts above the page size must
    // not push the selected file or every linked result out of the viewport.
    const counts=[1,24,201];
    const parts=Array.from({length:201},(_,i)=>"part"+i);
    const declarations=parts.map(name=>"function "+name+"() { return 1; }");
    for(const n of counts) declarations.push("export function caller"+n+"() { "+
      parts.slice(0,n).map(name=>name+"();").join(" ")+" }");
    writeFileSync(join(cwd,"fanout.ts"),declarations.join("\n"));
    writeFileSync(join(cwd,"left.ts"),"import {right} from './right';\nexport function left(){right();}\n");
    writeFileSync(join(cwd,"right.ts"),"import {left} from './left';\nexport function right(){left();}\n");
    writeFileSync(join(cwd,"chain.ts"),"export function first(){second();}\nfunction second(){first();third();}\n"+
      "function third(){fourth();}\nfunction fourth(){fifth();}\nfunction fifth(){first();}\n");
    writeFileSync(join(cwd,"alone.ts"),"export const pending=0;\n");
    writeFileSync(join(cwd,"guide.md"),"[a](absent.rs)\n[b](../out.rs)\n[c](ignored.rs)\n[d](fanout.ts)\n");
    // Cross the display page boundary without altering the four guide backlinks.
    for(let i=0;i<24;i++) writeFileSync(join(cwd,"notes-"+i+".md"),"# Independent note\n");
    for(let i=0;i<4;i++) writeFileSync(join(cwd,"link-"+i+".md"),"[guide](guide.md)\n");
    cli("scan");
    const verifyRead=async (op,name)=>{
      const [response]=await Promise.all([
        page.waitForResponse(r=>r.url().endsWith("/api") && r.request().postDataJSON().op===op),
        button(name).click()
      ]);
      if(!response.ok()) assert.fail(op+" after scan: "+response.status()+" "+await response.text());
      return response;
    };
    await verifyRead("find",/^Find$/);
    const payload=await verifyRead("network","Network");
    assert.ok((await payload.body()).length<=262144);
    const {network}=await payload.json();
    const id=path=>network.files.findIndex(file=>file.path===path);
    const left=id("left.ts"),right=id("right.ts"),alone=id("alone.ts");
    assert.ok([left,right,alone].every(i=>i>=0));
    assert.equal(network.files[alone].degree,0);
    assert.equal(network.files[alone].group,null);
    assert.equal(network.files[left].group,network.files[right].group);
    assert.equal(network.files[left].degree,1);
    assert.ok(network.files[left].rank>network.files[alone].rank);
    const link=(source,target,kind)=>network.links.find(row=>row.source===source && row.target===target && row.kind.value===kind);
    assert.equal(link(left,right,"calls").occurrences[0].start_line,2);
    assert.ok(link(right,left,"calls") && link(left,right,"imports"));
    assert.ok(link(id("guide.md"),id("fanout.ts"),"documents"));
    assert.equal(id("absent.rs"),-1);
    await page.locator(".networkPlot").waitFor();
    assert.equal(await page.locator(".networkFile").count(),network.files.length);
    const node=page.locator(".networkFile[title='left.ts']");
    await node.focus();
    await page.keyboard.press("Enter");
    await page.getByLabel("Arrows",{exact:true}).selectOption("always");
    assert.equal(await page.locator(".networkPlot path.directed").count(),network.links.length);
    await page.getByLabel("Arrows",{exact:true}).selectOption("off");
    assert.equal(await page.locator(".networkPlot path.directed").count(),0);
    await page.getByLabel("Arrows",{exact:true}).selectOption("auto");
    await page.getByLabel("Size by").selectOption("rank");
    await button("3D").click();
    const position=async()=>node.evaluate(item=>item.getBoundingClientRect().x);
    const before=await position();
    await node.press("ArrowRight");
    assert.notEqual(await position(),before);
    await button("Fit").click();
    assert.equal(await position(),before);
    await button("2D").click();
    await button("List view").click();
    const filter=page.getByRole("searchbox",{name:"Filter list"});
    const sortList=page.getByLabel("Sort list");
    const count=network.files.length+network.links.length;
    const items=page.locator("#canvas .networkFileRow,#canvas .networkEdge");
    assert.ok(count>48);
    const firstPage=await items.allTextContents();
    assert.equal(firstPage.length,48);
    await button("Next results").click();
    assert.equal(await items.count(),count-48);
    await button("Previous results").click();
    assert.deepEqual(await items.allTextContents(),firstPage);
    await filter.fill("not-in-sample");
    await page.getByText("No matches in this view.").waitFor();
    await filter.fill("left.ts RIGHT.ts");
    await sortList.selectOption("kind");
    const types=(await items.locator("small").allTextContents()).map(text=>text.split(" ")[0]);
    assert.deepEqual(types,["calls","calls","imports","imports"]);
    await button(/^left.ts calls right.ts$/).click();
    await button(/left.ts · 2/).click();
    await page.getByRole("dialog").getByText(/function left/).waitFor();
    await page.keyboard.press("Escape");
    await button("Graph view").click();
    // The resized plot may briefly hover a different node under the pointer.
    await page.mouse.move(0,0);
    await page.locator("#preview").filter({hasText:"left.ts calls right.ts"}).waitFor();
    assert.equal(await page.locator(".networkPlot path.lit").count(),1);
    await button("List view").click();
    assert.equal(await filter.inputValue(),"left.ts RIGHT.ts");
    assert.equal(await sortList.inputValue(),"kind");
    await filter.clear();
    await button("Graph view").click();
    await page.getByLabel("Group",{exact:true}).selectOption("-");
    assert.ok(await page.locator(".networkFile[title='alone.ts']").isVisible());
    assert.ok(await node.isHidden());
    await page.getByLabel("Group",{exact:true}).selectOption("");
    await node.press("Shift+Enter");
    await page.locator(".focusPlot .node.focus[title='left.ts']").waitFor();
    await button("← Back").click();
    await node.waitFor();
    assert.equal(await page.getByLabel("Size by").inputValue(),"rank");

    const chain=page.locator(".networkFile[title='chain.ts']");
    await chain.dblclick();
    const layout=page.getByLabel("Layout",{exact:true});
    await page.locator(".focusPlot .node.focus[title='chain.ts']").waitFor();
    assert.equal(await layout.inputValue(),"focus");
    await button("Filters · Outbound · Code + docs · All relations · 1 hop").click();
    await page.getByLabel("Exact symbol").fill("first");
    await page.getByLabel("Relation").selectOption("calls");
    await page.getByLabel("Depth").selectOption("4");
    const steps=[];
    const requests=r=>{
      if(!r.url().endsWith("/api"))return;
      const body=r.postDataJSON();
      if(body.op==="graph" && body.depth===4)steps.push(body);
    };
    page.on("request",requests);
    await button("Apply").click();
    const last=page.locator(".focusPlot .node").filter({hasText:"fifth"});
    await last.waitFor();
    page.off("request",requests);
    assert.ok(await page.locator("#options").isHidden());
    assert.ok(await button("Filters · Outbound · Code + docs · Calls · 4 hops").isVisible());
    assert.deepEqual(steps.map(s=>!!s.cursor),[false,true,true,true]);
    assert.ok(steps.every(s=>s.snapshot===steps[0].snapshot && !("view" in s)));
    const shape=page.locator(".focusPlot");
    const centered=()=>page.waitForFunction(()=>{
      const plot=document.querySelector(".focusPlot");
      if(!plot?.querySelector(".focus"))return false;
      const a=plot.querySelector(".focus").getBoundingClientRect(),b=plot.getBoundingClientRect();
      return Math.abs(a.x+a.width/2-b.x-b.width/2)<1 && Math.abs(a.y+a.height/2-b.y-b.height/2)<1;
    });
    await centered();
    assert.deepEqual(await shape.locator(".node span").allTextContents(),["first","second","third","fourth","fifth"]);
    const returning=shape.getByRole("button",{name:/second calls.*first/});
    const forward=shape.getByRole("button",{name:/first calls.*second/});
    assert.equal(await returning.count(),1,"lost the link back to the first declaration");
    assert.equal(await shape.locator("path.directed").count(),2);
    assert.notEqual(await forward.getAttribute("d"),await returning.getAttribute("d"));
    for(const [edge,line] of [[forward,1],[returning,2]]){
      await edge.press("Enter");
      await page.locator("#inspector button").filter({hasText:"chain.ts · "+line+":"}).click();
      await page.getByRole("dialog").getByText(/second\(\).*first\(\)/).waitFor();
      await page.keyboard.press("Escape");
    }
    const arrows=page.getByLabel("Arrows",{exact:true});
    await arrows.selectOption("always");
    assert.equal(await shape.locator("path.directed").count(),5);
    await arrows.selectOption("off");
    assert.equal(await shape.locator("path.directed").count(),0);
    await shape.getByRole("button",{name:/fourth calls.*fifth/}).press("Enter");
    await page.getByText("Hop 4 · outbound",{exact:true}).waitFor();
    await button("List view").click();
    assert.equal(await page.locator("#canvas .row").count(),5);
    await filter.fill("fifth");
    await sortList.selectOption("to");
    assert.equal(await page.locator("#canvas .row").count(),1);
    await page.locator("#canvas .row .edge").press("Enter");
    await page.getByText("Hop 4 · outbound",{exact:true}).waitFor();
    await button("Graph view").click();
    await layout.selectOption("dependencies");
    assert.equal(await page.locator(".map .node").count(),5);
    assert.equal(await page.locator(".map .edge").filter({hasText:"→"}).count(),0);
    await page.getByText("CLI and MCP evidence").click();
    const selectedArgs=JSON.parse(await evidence.first().innerText());
    const fourth=cli(...selectedArgs.slice(1)).symbol_relations;
    assert.equal(fourth.rows[0].depth,4);
    assert.equal(fourth.rows[0].target.entity.selector.symbol.name,"fifth");
    await arrows.selectOption("auto");
    assert.equal(await page.locator(".map .edge").filter({hasText:"→"}).count(),4);
    assert.equal(await page.locator(".map .edge").filter({hasText:"←"}).count(),1);
    await page.locator(".map .node").filter({hasText:"third"}).dblclick();
    await page.locator(".focusPlot .node.focus").filter({hasText:"third"}).waitFor();
    await button("← Back").click();
    await page.locator(".map .node.focus").filter({hasText:"first"}).waitFor();
    assert.equal(await layout.inputValue(),"dependencies");
    await layout.selectOption("focus");
    await page.setViewportSize({width:420,height:820});
    await centered();
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));

    // Supersede a later hop while its response is in flight.
    let release,held;
    const pending=new Promise(resolve=>held=resolve);
    await page.route("**/api",async route=>{
      const row=route.request().postDataJSON();
      if(row.depth!==3 || !row.cursor)return route.continue();
      const reply=await route.fetch();
      const gate=new Promise(resolve=>release=resolve);
      held();
      await gate;
      await route.fulfill({response:reply}).catch(()=>{});
    });
    await button("Filters · Outbound · Code + docs · Calls · 4 hops").click();
    await page.getByLabel("Depth").selectOption("3");
    await button("Apply").click();
    await Promise.race([pending,page.waitForTimeout(5000).then(()=>{throw Error("No held hop");})]);
    await search.fill("chain.ts");
    await button(/^Find$/).click();
    await page.locator(".result").filter({hasText:"chain.ts"}).waitFor();
    release();
    await page.unrouteAll({behavior:"wait"});
    assert.equal(await shape.count(),0);
    await search.fill("guide.md");
    await button(/^Find$/).click();
    await page.locator(".result").filter({hasText:"guide.md"}).click();
    await layout.selectOption("focus");
    const references=shape.locator(".node.isolated");
    assert.equal(await references.count(),3);
    await references.filter({hasText:"absent.rs"}).press("Enter");
    await page.locator("#inspector").getByText("missing",{exact:true}).waitFor();
    const content=page.getByLabel("Content",{exact:true});
    await content.selectOption("documentation");
    await page.locator(".result").filter({hasText:"guide.md"}).click();
    await layout.selectOption("focus");
    await button(/^Filters · Outbound · Docs/).click();
    await page.getByLabel("Direction").selectOption("inbound");
    await page.getByLabel("Relation").selectOption("documents");
    await page.getByLabel("Depth").selectOption("4");
    await button("Apply").click();
    await button("Filters · Backlinks · Docs · Documentation links · 4 hops").waitFor();
    assert.ok(await page.locator("#options").isHidden());
    await content.selectOption("both");
    await page.locator(".result").filter({hasText:"guide.md"}).waitFor();
    for(const width of [1440,420]){
      await page.setViewportSize({width,height:820});
      await search.fill("guide.md");
      await search.press("Enter");
      await page.locator("#canvas .result").filter({hasText:"guide.md"}).click();
      await page.locator("#summary").filter({hasText:"1 of 4 resolved"}).waitFor();
      assert.equal(await page.locator(".fan .node.warn small").count(),3);
      assert.equal(await page.locator(".fan .edge[aria-label*='documents']").count(),4);
      const missing=page.getByRole("button",{name:"guide.md documents absent.rs · unresolved",exact:true});
      await missing.click();
      await page.getByRole("complementary").getByText("missing",{exact:true}).waitFor();
      await page.locator(".fan .focus").click();
      await button("Documentation backlinks").click();
      await page.locator("#summary").filter({hasText:"4 of 4 resolved"}).waitFor();
      const inbound=page.locator(".fan .edge").first();
      assert.match(await inbound.getAttribute("aria-label"),/^link-[0-3]\.md documents guide\.md$/);
      await inbound.focus();
      const left=await page.locator(".fan .related.node:not(.focus)").boundingBox();
      const right=await page.locator(".fan .node.focus").boundingBox();
      assert.ok(left.x+left.width<right.x);
      for(const count of counts){
        const file="fanout.ts";
        await search.fill(file);
        await search.press("Enter");
        await page.locator("#canvas .result").filter({hasText:file}).click();
        await page.getByLabel("Exact symbol").fill("caller"+count);
        await page.getByLabel("Relation").selectOption("calls");
        await button("Apply").click();
        await page.locator(".map .node.focus").filter({hasText:"caller"+count}).waitFor();
        const layout=await page.locator("#canvas").evaluate(canvas=>{
          const frame=canvas.getBoundingClientRect();
          const visible=node=>{
            const b=node.getBoundingClientRect();
            return b.top>=frame.top && b.bottom<=frame.bottom && b.left>=frame.left && b.right<=frame.right;
          };
          return {anchor:visible(canvas.querySelector(".node.focus")),
            neighbor:[...canvas.querySelectorAll(".node:not(.focus)")].some(visible),
            edges:canvas.querySelectorAll(".edge").length,overflow:document.documentElement.scrollWidth>innerWidth};
        });
        assert.deepEqual(layout,{anchor:true,neighbor:true,edges:Math.min(count,24),overflow:false},count+" links at "+width+" "+JSON.stringify(layout));
        if(count===24){
          const edge=page.locator(".map .edge").nth(11);
          const title=await edge.getAttribute("aria-label");
          assert.match(title,/^caller24 calls part[0-9]+$/);
          await edge.hover();
          assert.equal(await page.locator("#preview").innerText(),title);
          await edge.focus();
          await page.keyboard.press("Tab");
          await page.keyboard.press("Shift+Tab");
          assert.equal(await page.locator(".map .related.node").count(),2);
          const target=page.locator(".map .related.node:not(.focus)");
          const center=async item=>item.evaluate(node=>node.getBoundingClientRect().top+node.offsetHeight/2);
          assert.ok(Math.abs(await center(edge)-await center(target))<2);
          await page.keyboard.press("Enter");
          await page.getByRole("heading",{name:"calls",exact:true}).waitFor();
          await button("List view").click();
          assert.equal(await page.locator(".row .edge").count(),24);
          await button("Graph view").click();
        }
        if(count===201) {
          await page.locator("#summary").filter({hasText:/Partial results.*Limit reached on .*edges/}).waitFor();
          const canvas=page.locator("#canvas");
          await canvas.evaluate(node=>node.scrollTo(0,132));
          const refreshed=page.waitForResponse(r=>r.url().endsWith("/api") && r.request().postDataJSON().op==="graph");
          await button("Refresh").click();
          assert.ok((await refreshed).ok());
          await page.locator(".map .node.focus").waitFor();
          assert.equal(await canvas.evaluate(node=>node.scrollTop),132);
          const titles=()=>page.locator(".map .edge").evaluateAll(edges=>edges.map(edge=>edge.title));
          const first=new Set(await titles());
          await button("Next page").click();
          await page.locator(".map .node.focus[title='"+file+"']").waitFor();
          const next=await titles();
          assert.ok(next.length>0 && next.length<=24 && next.every(title=>!first.has(title)));
        }
      }
    }
    await checkUsage(executable,browser);
    assert.deepEqual(errors,[]);
    console.log("Verified declaration checks, local and external edges, symbols, backlinks, ambiguous imports, partial coverage, CLI and MCP evidence, stale revisions, keyboard and unresolved references");
  } catch (error) {
    if (page) console.error((await page.locator("body").innerText()).slice(0,800));
    throw error;
  } finally {
    await browser?.close();
    await service?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}
if (require.main === module) check().catch(error => {console.error(error.message.replace(/#[a-f0-9]{64}/g,"#…")); process.exitCode = 1;});
