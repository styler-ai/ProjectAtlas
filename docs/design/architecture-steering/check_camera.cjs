const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
// Exercise the packaged diagrams against ProjectAtlas's catalog in an isolated checkout.
const {chromium}=require("playwright");
const {execFileSync}=require("node:child_process");
const {copyFileSync,mkdtempSync,rmSync}=require("node:fs");
const {tmpdir}=require("node:os");
const {join,resolve}=require("node:path");
const assert=require("node:assert/strict");

async function check(){
  const exe=resolve(process.argv[2]);
  const cwd=mkdtempSync(join(tmpdir(),"atlas-camera-"));
  const opts={cwd,env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1"}};
  let server,browser;
  try {
    copyFileSync(join(__dirname,"../../../atlas.architecture.json"),join(cwd,"atlas.architecture.json"));
    execFileSync(exe,["init"],opts);
    server=startLocal(exe,["center"],opts);
    const url=await server.link(6000);
    browser=await chromium.launch();
    const page=await browser.newPage({reducedMotion:"reduce",viewport:{width:1280,height:800}});
    page.setDefaultTimeout(5000);
    const errors=[];
    page.on("pageerror",e=>errors.push(e.message));
    await page.goto(url);
    const btn=name=>page.getByRole("button",{name,exact:true});
    await btn("Architecture").click();
    const pane=page.locator("#viewport"), node=page.locator(".entity").first();
    for(const name of ["System","Flow","Sequence","UML","Platform"]) {
      await btn(name).click();
      if(name==="Sequence"){
        const selfCall=await pane.locator("path").evaluateAll(paths=>paths.find(path=>{
          const a=path.getPointAtLength(0), b=path.getPointAtLength(path.getTotalLength());
          return a.x===b.x && a.y!==b.y && path.getBBox().width>0;
        })?.getBoundingClientRect().toJSON());
        const message=await pane.locator(".connector").filter({hasText:"Resolve the target"}).boundingBox();
        assert.ok(selfCall && message && message.x>selfCall.right,"self-call label covers the return path");
      }
      await page.setViewportSize({width:420,height:800});
      await page.waitForFunction(()=>parseInt(document.querySelector(".magnification").textContent,10)>=65 && document.documentElement.scrollWidth<=innerWidth);
      await page.evaluate(()=>window.scrollTo(0,0));
      assert.ok((await btn("Fit").boundingBox()).y<760,name);
      await page.setViewportSize({width:1280,height:800});
      await page.waitForFunction(()=>document.querySelector("#viewport").scrollWidth<=document.querySelector("#viewport").clientWidth+1);
      await page.setViewportSize({width:420,height:800});
      await btn("Fit").click();
      await page.waitForFunction(()=>{
        const pane=document.querySelector("#viewport");
        return pane.scrollWidth<=pane.clientWidth+1 && document.documentElement.scrollWidth<=innerWidth;
      });
      await page.setViewportSize({width:1280,height:800});
      await page.waitForFunction(()=>parseInt(document.querySelector(".magnification").textContent,10)>=65);
      await node.click();
      const label=await node.locator("strong").innerText();
      assert.ok((await page.locator(".location").innerText()).includes(label.replace(" ↗","")));
      const before=await node.boundingBox();
      const x=before.x+before.width/2,y=before.y+before.height/2;
      await page.mouse.move(x,y);
      await page.mouse.wheel(0,-230);
      await page.locator("#viewport.manual").waitFor();
      const after=await node.boundingBox(), rect=await pane.boundingBox();
      assert.ok(after.width>before.width*1.3,name);
      assert.ok(Math.abs(after.x+after.width/2-x)<3 && Math.abs(after.y+after.height/2-y)<3,name);
      await page.mouse.move(rect.x+12,rect.y+12);
      await page.mouse.down();
      await page.mouse.move(rect.x+67,rect.y+38,{steps:5});
      await page.mouse.up();
      const moved=await node.boundingBox();
      assert.ok(Math.abs(moved.x-after.x-55)<3 && Math.abs(moved.y-after.y-26)<3,name);
      assert.equal(await node.getAttribute("aria-pressed"),"true");
      assert.ok(await pane.locator("path.traced").count());
      await pane.press("0");
      for(const [width,height] of [[640,400],[1920,1080],[960,540],[1280,800]]){
        await page.setViewportSize({width,height});
        await page.waitForFunction(()=>{
          const pane=document.querySelector("#viewport");
          return pane.scrollWidth<=pane.clientWidth+1 && pane.scrollHeight<=pane.clientHeight+1 &&
            document.documentElement.scrollWidth<=innerWidth;
        });
      }
      await pane.press("Equal");
      await page.locator("#viewport.manual").waitFor();
      await btn("Fit").click();
    }
    await btn("System").click();
    const reader=pane.locator(".entity").filter({hasText:"Local MCP reader"});
    await reader.dblclick();
    await page.locator(".diagram.flow").waitFor();
    await btn("← Back").click();
    assert.equal(await reader.getAttribute("aria-pressed"),"true");
    assert.deepEqual(errors,[]);
    console.log("Five diagrams passed pointer zoom, pan, persistent selection, resize, keyboard, drill-down and Back");
  } finally {
    await browser?.close();
    await server?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}
check().catch(error=>{console.error(error.message.slice(0,600));process.exitCode=1;});
