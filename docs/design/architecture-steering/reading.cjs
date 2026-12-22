"use strict";

const assert=require("node:assert/strict");

// Each window has its own reading position. Observe real activity changes so a
// renderer that simply stops updating cannot satisfy this check.
async function checkReading(browser,url,report){
  const pages=[],errors=[];
  const button=(page,name)=>page.getByRole("button",{name,exact:true});
  const inspector=page=>page.locator("#details");
  const receiver=page=>page.locator('.entity[data-key="receiver"]');
  const source=page=>page.locator("#source[open]");
  const position=page=>inspector(page).evaluate(el=>({
    title:el.querySelector("h2")?.textContent,
    offset:el.scrollTop, page:scrollY,
    focus:el.contains(document.activeElement)?document.activeElement.textContent.split(" · ")[0]:null
  }));
  const observe=async task=>{
    await report(task);
    await Promise.all(pages.map(page=>page.locator(".lane").filter({hasText:task}).waitFor({state:"attached"})));
  };
  try {
    for(const width of [1280,1280,420]){
      const page=await browser.newPage({locale:"en-US",viewport:{width:1280,height:720},reducedMotion:"reduce"});
      pages.push(page);
      page.on("pageerror",error=>errors.push(error.message));
      page.setDefaultTimeout(7500);
      await page.goto(url);
      await button(page,"Architecture").click();
      await button(page,"Sequence").click();
      if(width===420)await page.setViewportSize({width,height:720});
    }
    const [pointer,keyboard,narrow]=pages;
    await observe("Start reading");
    await button(pointer,"About this view").click();
    await inspector(pointer).hover();
    await pointer.mouse.wheel(0,2000);
    await pointer.waitForFunction(()=>document.querySelector("#details").scrollTop>0);
    await receiver(keyboard).click();
    const fields=inspector(keyboard).getByRole("button");
    await fields.nth(-2).focus();
    await keyboard.keyboard.press("Tab");
    assert.ok(await fields.last().evaluate(el=>el===document.activeElement));
    await button(narrow,"About this view").click();
    await inspector(narrow).getByRole("link").focus();
    const before=await Promise.all(pages.map(position));
    assert.ok(before[0].offset>0 && before[1].focus && before[2].focus && before[2].page>0);
    // Keep reports spaced to cover the real 15 s activity lifetime.
    for(let i=1;i<=5;i++){
      await pointer.waitForTimeout(3000);
      await observe("Reading step "+i);
      assert.deepEqual(await Promise.all(pages.map(position)),before);
    }
    // Hold verification briefly, without changing the saved evidence. Only
    // the reader who has not moved on should return to the original place.
    for(const page of [keyboard,narrow])await page.evaluate(()=>{
      const read=Response.prototype.json;
      window.rechecking=true;
      Response.prototype.json=async function(){
        const data=await read.call(this);
        if(!window.rechecking) Response.prototype.json=read;
        else if(data.checkouts)data.checkouts[0]={alias:data.checkouts[0].alias,status:"Reconciling"};
        return data;
      };
    });
    await report("Verify evidence");
    for(const page of [keyboard,narrow])await page.locator("#recovery").filter({hasText:"Reconciling"}).waitFor();
    assert.equal(await inspector(keyboard).getByText(/^Inspect source/).count(),0);
    await narrow.mouse.move(150,480);
    await narrow.mouse.wheel(0,-2000);
    await narrow.waitForFunction(()=>scrollY===0);
    for(const page of [keyboard,narrow])await page.evaluate(()=>{window.rechecking=false;});
    await observe("Confirm the same evidence");
    assert.deepEqual(await position(keyboard),before[1]);
    assert.equal((await position(narrow)).page,0);
    assert.equal((await position(narrow)).focus,null);
    await receiver(pointer).click();
    assert.equal((await position(pointer)).offset,0);
    assert.ok(await receiver(pointer).evaluate(el=>el===document.activeElement));
    await button(narrow,"Hide details").click();
    await observe("Hidden inspector");
    assert.ok(await inspector(narrow).isHidden());
    for(const dest of ["other","about","same"]){
      await receiver(keyboard).click();
      await holdSource(keyboard);
      if(dest==="other")await keyboard.locator('.entity[data-key="type"]').click();
      if(dest==="about")await button(keyboard,"About this view").click();
      if(dest==="same")await observe("Read same source");
      await releaseSource(keyboard);
      if(dest!=="same")assert.equal(await source(keyboard).count(),0);
    }
    await source(keyboard).getByText(/function read/).waitFor();
    await observe("Keep same preview");
    assert.ok(await source(keyboard).isVisible());
    await keyboard.keyboard.press("Escape");
    assert.deepEqual(errors,[]);
  } finally {
    await Promise.all(pages.map(page=>page.close()));
  }
}

// Delay a real, already decoded reply beyond a selection change.
async function holdSource(page,action=page.getByText(/^Inspect source/)){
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
  await action.click();
  await page.waitForFunction(()=>typeof window.releaseSlice==="function");
}

const releaseSource=page=>page.evaluate(async()=>{
  window.releaseSlice();
  delete window.releaseSlice;
  await new Promise(requestAnimationFrame);
});

module.exports={checkReading,holdSource,releaseSource};
