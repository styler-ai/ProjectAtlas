const checkout=require("./checkout.cjs");
const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
// Exercise the full element, connection and shared binding limits.
const {chromium}=require("playwright"),{execFileSync}=require("node:child_process"),{join}=require("node:path"),fs=require("node:fs"),assert=require("node:assert/strict");
const {executable:exe,screenshot}=require("./native.cjs")({capture:true}), cwd=checkout("center-scale-");
let server,browser;
async function run(){
 const source={path:"entry.ts",symbol:"run"};
 const elements=Array.from({length:50},(_,i)=>({id:"n"+i,label:"Component "+(i+1),source}));
 const edges=Array.from({length:100},(_,i)=>({from:"n"+(i%50),to:"n"+((i+(i<50?1:2))%50),label:"link "+i}));
 const model={version:1,root_view:"root",views:[{id:"root",kind:"system",title:"Architecture",elements,edges},{id:"flow",kind:"flow",title:"Flow",elements,edges:[]}]};
 fs.writeFileSync(join(cwd,"entry.ts"),"export function run(){}\n");
 fs.writeFileSync(join(cwd,"atlas.architecture.json"),JSON.stringify(model));
 execFileSync(exe,["init"],{cwd,env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1"}});
 server=startLocal(exe,["center"],{cwd});
 const url=await server.link(6000);
 browser=await chromium.launch();
 const page=await browser.newPage({viewport:{width:1280,height:800}});
 page.setDefaultTimeout(6000);
 const cdp=await page.context().newCDPSession(page);
 await cdp.send("Performance.enable");
 const layout=async()=>(await cdp.send("Performance.getMetrics")).metrics.find(e=>e.name==='LayoutDuration').value;
 const btn=name=>page.getByRole("button",{name,exact:true});
 const issues=[];
 page.on("pageerror",e=>issues.push(e.message));
 await page.goto(url);
 await btn("Architecture").click();await page.locator(".entity").first().waitFor();
 for(const name of ["Flow","System"]){
  const before=await layout();
  await btn(name).click();
  const after=await layout();
  const links=await page.locator("[data-key^='@']").count();
  const nodes=page.locator(".entity");
  const count=await nodes.count();
  const zoom=await page.locator(".magnification").innerText();
  const font=await nodes.first().evaluate(b=>b.getBoundingClientRect().width/b.offsetWidth*parseFloat(getComputedStyle(b).fontSize));
  console.log(name,{count,links,zoom,font,layout:(after-before)*1000});
  assert.equal(count,50);
  assert.equal(links,name==="Flow"?0:100);
  if(screenshot) await page.screenshot({path:join(screenshot,"dense-"+name+".png")});
  assert.ok(font>=12);
  await btn("Fit").click();
  assert.ok(parseInt(await page.locator(".magnification").innerText(),10)<50);
  await btn("Find in diagram").click();
  const search=page.getByLabel("Search diagram"), filter=page.getByLabel("Diagram items");
  const results=page.locator(".matches button");
  assert.equal(await results.count(),count+links);
  await filter.selectOption("Components");
  assert.equal(await results.count(),50);
  await search.fill("missing");
  await page.getByText("No matching diagram items.").waitFor();
  await search.fill("entry.ts");
  assert.equal(await results.count(),50);
  await search.fill("Component 50");
  await search.press("Enter");
  await page.locator(".location").filter({hasText:"Component 50"}).waitFor();
  assert.ok(await nodes.last().evaluate(b=>{
    const rect=b.getBoundingClientRect(),frame=b.closest("#viewport").getBoundingClientRect();
    return rect.top>=frame.top && rect.bottom<=frame.bottom && rect.left>=frame.left && rect.right<=frame.right;
  }));
  assert.ok(parseInt(await page.locator(".magnification").innerText(),10)>=85);
  if(links){
    await btn("Find in diagram").click();
    await filter.selectOption("Connections");
    assert.equal(await results.count(),100);
    await search.fill("link 99");
    await results.click();
    await page.locator("#details h2").filter({hasText:"link 99"}).waitFor();
    assert.equal(await page.locator("path.traced").count(),2);
  }
  await nodes.last().click();
  await page.getByText("Verified declaration",{exact:true}).waitFor();
 }
 assert.deepEqual(issues,[]);
}
run().catch(e=>{console.error(e.message.replace(/#[a-f0-9]{64}/g,"#private").slice(0,320));process.exitCode=1;}).finally(async()=>{await browser?.close();await server?.close();fs.rmSync(cwd,{recursive:true,force:true});});
