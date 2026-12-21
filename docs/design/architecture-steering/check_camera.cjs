const checkout=require("./checkout.cjs");
const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
// Exercise the packaged diagrams against ProjectAtlas's catalog in an isolated checkout.
const {chromium}=require("playwright");
const {execFileSync}=require("node:child_process");
const {copyFileSync,rmSync,writeFileSync}=require("node:fs");
const {join}=require("node:path");
const assert=require("node:assert/strict");

// Selecting a node can wrap the toolbar. ResizeObserver fits the changed
// pane after layout, so a synchronous box can still describe the previous
// scale. Require the actual node geometry to settle before aiming the wheel.
async function settledBox(node) {
  return node.evaluate(async item=>{
    const key=item.dataset.key;
    let last,stable=0;
    for(let i=0;i<20;i++){
      await new Promise(requestAnimationFrame);
      // A live refresh can replace the selected card without changing its identity.
      const current=document.querySelector('#viewport .entity[aria-pressed="true"]');
      if(!key || current?.dataset.key!==key) throw Error("Diagram selection changed");
      if(current!==item) {item=current;last=null;}
      const {x,y,width,height}=item.getBoundingClientRect();
      if(last && last.x===x && last.y===y && last.width===width && last.height===height) {
        if(++stable===2 && width>0 && height>0) return last;
      } else stable=0;
      last={x,y,width,height};
    }
    throw Error("Diagram did not settle before wheel input");
  });
}

async function check(gutters){
  const {executable:exe}=require("./native.cjs")();
  const cwd=checkout("atlas-camera-");
  const home=checkout("atlas-appearance-");
  const opts={cwd,env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1",LOCALAPPDATA:home,HOME:home,XDG_CONFIG_HOME:home}};
  let server,browser;
  try {
    copyFileSync(join(__dirname,"../../../atlas.architecture.json"),join(cwd,"atlas.architecture.json"));
    if(!gutters)writeFileSync(join(cwd,"entry.ts"),"export const sample = 1;\n");
    execFileSync(exe,["init"],opts);
    server=startLocal(exe,["center"],opts);
    const url=await server.link(6000);
    browser=await chromium.launch(gutters?{ignoreDefaultArgs:["--hide-scrollbars"]}:{});
    const page=await browser.newPage({reducedMotion:"reduce",viewport:{width:1280,height:800}});
    page.setDefaultTimeout(5000);
    const errors=[];
    page.on("pageerror",e=>errors.push(e.message));
    await page.goto(url);
    if(gutters) await page.evaluate(()=>{
      document.styleSheets[0].insertRule("#viewport::-webkit-scrollbar{width:17px;height:17px}");
    });
    const btn=name=>page.getByRole("button",{name,exact:true});
    await btn("Architecture").click();
    const pane=page.locator("#viewport"), node=page.locator(".entity").first();
    for(const name of ["System","Flow","Sequence","Types","Platform"]) {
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
      // matchMedia collapses the desktop outline after the viewport changes.
      await page.waitForFunction(()=>!document.querySelector(".outline").open &&
        parseInt(document.querySelector(".magnification").textContent,10)>=65 && document.documentElement.scrollWidth<=innerWidth);
      await page.evaluate(()=>window.scrollTo(0,0));
      const menu=page.getByRole("combobox",{name:"Diagram type"});
      assert.equal(await menu.locator("option:checked").textContent(),name);
      const [picker,disclosure]=await page.evaluate(()=>["#worktrees","#toggleDetails"].map(selector=>
        document.querySelector(selector).getBoundingClientRect().toJSON()));
      assert.ok(Math.abs(picker.y-disclosure.y)<2 && picker.width>50,name+" worktree and inspector split rows");
      // Measure the live footer in one browser turn, before another redraw can detach it.
      const fit=await page.evaluate(()=>Array.from(document.querySelectorAll("#desk footer button"))
        .find(b=>b.textContent==="Fit")?.getBoundingClientRect().toJSON());
      assert.ok(fit && fit.width>0 && fit.height>0 && fit.y<760 && fit.bottom<=800,name+" Fit outside narrow screen at "+fit?.y);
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
      const entries=page.locator(".outline .leaf");
      const filter=page.getByRole("searchbox",{name:"Filter outline"});
      assert.equal(await entries.count(),await pane.locator(".entity").count(),name+" outline scope");
      const label=await node.locator("strong").innerText();
      const text=label.replace(" ↗","");
      const locate=page.getByRole("button",{name:"Locate "+text,exact:true});
      await filter.fill(text);
      await locate.press("Enter");
      assert.equal(await filter.inputValue(),"");
      assert.equal(await locate.getAttribute("aria-current"),"true");
      assert.equal(await node.getAttribute("aria-pressed"),"true");
      await node.click();
      assert.ok((await page.locator(".location").innerText()).includes(label.replace(" ↗","")));
      const before=await settledBox(node);
      const x=before.x+before.width/2,y=before.y+before.height/2;
      await page.mouse.move(x,y);
      await page.mouse.wheel(0,-230);
      await page.locator("#viewport.manual").waitFor();
      const after=await settledBox(node);
      assert.ok(after.width>before.width*1.3,name+" wheel did not enlarge node");
      const dx=after.x+after.width/2-x,dy=after.y+after.height/2-y;
      assert.ok(Math.abs(dx)<3 && Math.abs(dy)<3,name+" zoom drift "+dx+","+dy);
      // A fixed corner can land on a participant after zoom. Only the
      // background accepts a drag. Keep the entire gesture inside the pane.
      const start=await pane.evaluate((p,classic)=>{
        if(classic && p.offsetWidth-p.clientWidth!==17) return null;
        const rect=p.getBoundingClientRect();
        for(let top=12;top<p.clientHeight-40;top+=24){
          for(let left=12;left<p.clientWidth-70;left+=24){
            const x=rect.x+left,y=rect.y+top;
            const target=document.elementFromPoint(x,y);
            if(target && p.contains(target) && !target.closest("button")) return {x,y};
          }
        }
        return null;
      },gutters);
      assert.ok(start,name+" missing background or scrollbar geometry");
      await page.mouse.move(start.x,start.y);
      await page.mouse.down();
      await page.mouse.move(start.x+55,start.y+26,{steps:5});
      await page.mouse.up();
      const moved=await settledBox(node);
      assert.ok(Math.abs(moved.x-after.x-55)<3 && Math.abs(moved.y-after.y-26)<3,name+" pan "+(moved.x-after.x)+","+(moved.y-after.y));
      assert.equal(await node.getAttribute("aria-pressed"),"true");
      assert.ok(await pane.locator("path.traced").count());
      // A second zoom starts with scrollbars already present. Returning
      // starts from a newly mounted pane with no manual margins yet.
      await btn("+").click();
      const position=()=>node.evaluate(item=>{
        const box=item.getBoundingClientRect(),frame=item.closest("#viewport").getBoundingClientRect();
        return [box.x-frame.x,box.y-frame.y,box.width];
      });
      const saved=await position();
      assert.ok(saved[2]>after.width*1.15,name+" second zoom");
      const toggle=page.locator("#toggleDetails"), details=page.locator("#details");
      const width=(await pane.boundingBox()).width;
      const title=await details.locator("h2").innerText();
      await toggle.press("Enter");
      assert.equal(await toggle.getAttribute("aria-expanded"),"false");
      assert.ok(await details.isHidden() && (await pane.boundingBox()).width>width);
      assert.equal(await node.getAttribute("aria-pressed"),"true");
      await toggle.press("Space");
      assert.equal(await toggle.getAttribute("aria-expanded"),"true");
      assert.ok(await details.isVisible());
      assert.equal(await details.locator("h2").innerText(),title);
      const reopened=await position();
      assert.ok(saved.every((v,i)=>Math.abs(v-reopened[i])<2),name+" inspector moved camera "+saved+" to "+reopened);
      await btn(name==="Flow"?"System":"Flow").click();
      await btn("← Back").click();
      const restored=await position();
      assert.ok(saved.every((v,i)=>Math.abs(v-restored[i])<2),name+" Back moved node "+saved+" to "+restored);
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
    await page.setViewportSize({width:420,height:800});
    await page.getByRole("combobox",{name:"Diagram type"}).selectOption({label:"System"});
    await page.locator(".diagram.system").waitFor();
    await page.setViewportSize({width:1280,height:800});
    const reader=pane.locator(".entity").filter({hasText:"MCP stdio adapter"});
    await reader.dblclick();
    await page.locator(".diagram.flow").waitFor();
    await btn("← Back").click();
    assert.equal(await reader.getAttribute("aria-pressed"),"true");
    if(!gutters) await require("./appearance.cjs")(exe,opts,browser,page,reader);
    assert.deepEqual(errors,[]);
    console.log("Five diagrams passed pointer zoom, pan, persistent selection, resize, keyboard, drill-down and Back");
  } finally {
    await browser?.close();
    await server?.close();
    rmSync(cwd,{recursive:true,force:true});
    rmSync(home,{recursive:true,force:true});
  }
}
check(false).then(()=>check(true)).catch(error=>{console.error(error.message.slice(0,600));process.exitCode=1;});
