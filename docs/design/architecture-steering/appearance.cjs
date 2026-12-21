"use strict";
const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
const {readFileSync}=require("node:fs");
const assert=require("node:assert/strict");

// A new listener gets a different origin. Exercise the saved gallery across a real restart.
module.exports=async function checkAppearance(exe,opts,browser,page,reader){
  const prefix="codex-theme-v1:";
  const sample={codeThemeId:"tokyo-night",variant:"dark",theme:{
    surface:"#24283b",ink:"#c0caf5",accent:"#7aa2f7",contrast:52,opaqueWindows:false,
    fonts:{ui:"SF Pro Text",code:"SF Mono"},semanticColors:{diffAdded:"#9ece6a",diffRemoved:"#f7768e",skill:"#bb9af7"}
  }};
  const text=prefix+JSON.stringify(sample);
  const btn=name=>page.getByRole("button",{name,exact:true});
  const field=name=>page.getByLabel(name,{exact:true});
  const modal=page.getByRole("dialog",{name:"Appearance"});
  const color=key=>page.evaluate(k=>getComputedStyle(document.documentElement).getPropertyValue(k).trim(),key);
  await btn("Appearance").click();
  const original=await color("--base");
  assert.equal(original,"#102321");
  // Exercise the copy payload without replacing a user's system clipboard.
  const copied=await page.evaluateHandle(()=>{
    const messages=[];
    Object.defineProperty(navigator.clipboard,"writeText",{value:async s=>messages.push(s),configurable:true});
    return messages;
  });
  const expectedCodes=["one-dark","github-light","one-dark"];
  const choices=modal.locator(".palette");
  for(const [index,code] of expectedCodes.entries()){
    await choices.nth(index).click();
    await btn("Copy theme").click();
    const raw=await copied.evaluate(messages=>messages.at(-1));
    assert.ok(raw.startsWith(prefix));
    const data=JSON.parse(raw.slice(prefix.length));
    assert.equal(data.codeThemeId,code);
    const download=page.waitForEvent("download");
    await btn("Export file").click();
    assert.deepEqual(JSON.parse(readFileSync(await (await download).path(),"utf8")),data);
  }
  await choices.first().click();
  await copied.dispose();
  await btn("Import theme").click();
  await field("Upload theme").setInputFiles({name:"night.txt",mimeType:"text/plain",buffer:Buffer.from(text)});
  await field("Accent").waitFor();
  assert.equal(await color("--base"),sample.theme.surface);
  assert.equal(await field("Accent").inputValue(),sample.theme.accent);
  await btn("Cancel").click();
  await modal.waitFor({state:"detached"});
  assert.equal(await color("--base"),original);
  assert.equal(await reader.getAttribute("aria-pressed"),"true");
  await btn("Appearance").click();
  await btn("Import theme").click();
  for(const invalid of ["codex-theme-v5:{}","{",text.replace("#7aa2f7","url(https://example.invalid)"),
    text.replace('"contrast":52','"contrast":51,"contrast":52')]){
    await field("Codex theme").fill(invalid);
    await btn("Preview theme").click();
    assert.ok(await modal.getByRole("status").textContent());
    assert.ok(await btn("Apply").isDisabled());
    assert.equal(await color("--base"),original);
  }
  await field("Codex theme").fill(text);
  await btn("Preview theme").click();
  await field("Theme name").fill("Tokyo Night Sky");
  await field("Code font").fill("Cascadia Mono");
  await field("Accent").fill("#a5c4ff");
  assert.equal(await color("--mint"),"#a5c4ff");
  const file=page.waitForEvent("download");
  await btn("Export file").click();
  const exported=JSON.parse(readFileSync(await (await file).path(),"utf8"));
  const expected=structuredClone(sample);
  expected.theme.fonts.code="Cascadia Mono";
  expected.theme.accent="#a5c4ff";
  assert.deepEqual(exported,expected);
  await btn("Apply").click();
  await modal.waitFor({state:"detached"});
  assert.equal(await color("--base"),sample.theme.surface);
  assert.equal(await reader.getAttribute("aria-pressed"),"true");
  await btn("Code & Docs Graph").click();
  await page.locator(".networkPlot").waitFor();
  await field("Content").selectOption("source");
  await field("Size by").selectOption("rank");
  await field("Arrows").selectOption("off");
  await btn("3D").click();
  const presets=page.getByRole("dialog",{name:"Graph presets"});
  async function savePreset(name){
    await btn("Presets").click();
    await field("Preset name").fill(name);
    await btn("Save preset").click();
    await presets.waitFor({state:"detached"});
  }
  await savePreset("Code orbit");
  await page.locator(".networkFile[title='entry.ts']").dblclick();
  await btn("Filters · Outbound · Code · All relations · 1 hop").click();
  await field("Direction").selectOption("inbound");
  await field("Depth").selectOption("3");
  await btn("Apply").click();
  await page.locator(".focusPlot").waitFor();
  await btn("Filters · Backlinks · Code · All relations · 3 hops").waitFor();
  await savePreset("Inspect callers");
  await btn("Presets").click();
  await field("Preset name").fill("code orbit");
  assert.ok(await btn("Save preset").isDisabled());
  await presets.getByRole("button",{name:"Close"}).click();
  const next=startLocal(exe,["center"],opts);
  try{
    const url=await next.link();
    const restarted=await browser.newPage({viewport:{width:420,height:880},reducedMotion:"reduce"});
    restarted.setDefaultTimeout(7500);
    const action=name=>restarted.getByRole("button",{name,exact:true});
    await restarted.goto(url);
    await action("Appearance").click();
    await restarted.getByRole("button",{name:/Tokyo Night Sky.*Active/}).waitFor();
    assert.equal(await restarted.getByLabel("Theme name",{exact:true}).inputValue(),"Tokyo Night Sky");
    assert.ok(await restarted.evaluate(()=>document.querySelector("dialog").scrollWidth<=document.querySelector("dialog").clientWidth));
    const drop=await restarted.evaluateHandle(data=>{
      const transfer=new DataTransfer();
      transfer.items.add(new File([JSON.stringify(data)],"night.json",{type:"application/json"}));
      return transfer;
    },exported);
    await restarted.getByRole("dialog").dispatchEvent("drop",{dataTransfer:drop});
    await drop.dispose();
    await restarted.getByLabel("Code font",{exact:true}).waitFor();
    assert.equal(await restarted.getByLabel("Code font",{exact:true}).inputValue(),"Cascadia Mono");
    await restarted.getByLabel("Theme name",{exact:true}).fill("Dark");
    assert.ok(await action("Apply").isDisabled());
    await restarted.getByLabel("Theme name",{exact:true}).fill("Sky copy");
    await restarted.getByLabel("UI font",{exact:true}).fill("Missing test family");
    await restarted.getByLabel("Text",{exact:true}).fill(sample.theme.surface);
    await restarted.getByText(/Text contrast adjusted/).waitFor();
    await restarted.getByText(/Missing test family unavailable/).waitFor();
    await action("Cancel").click();
    await action("Appearance").click();
    await btn("Appearance").click();
    await restarted.getByRole("button",{name:/^Light.*Built-in/}).click();
    await action("Apply").click();
    await restarted.getByRole("dialog").waitFor({state:"detached"});
    assert.equal(await restarted.evaluate(()=>getComputedStyle(document.documentElement).colorScheme),"light");
    await btn("Reset to Classic").click();
    await modal.getByRole("button",{name:"Apply",exact:true}).click();
    await page.getByText(/Appearance changed in another window/).waitFor();
    await btn("Cancel").click();
    await action("Appearance").click();
    await action("Duplicate").click();
    await restarted.getByLabel("Theme name",{exact:true}).fill("Paper");
    await action("Apply").click();
    await restarted.getByRole("dialog").waitFor({state:"detached"});
    await action("Appearance").click();
    await restarted.getByLabel("Theme name",{exact:true}).fill("Page");
    await action("Apply").click();
    await restarted.getByRole("dialog").waitFor({state:"detached"});
    await action("Appearance").click();
    await restarted.getByRole("button",{name:/^Page.*Active/}).waitFor();
    await action("Remove").click();
    await action("Confirm removal").click();
    await restarted.getByRole("dialog").waitFor({state:"detached"});
    await action("Appearance").click();
    await restarted.getByRole("button",{name:/^ProjectAtlas Classic.*Active/}).waitFor();
    assert.equal(await restarted.getByRole("button",{name:/^Page/}).count(),0);
    await action("Cancel").click();
    await restarted.getByRole("button",{name:"Code & Docs Graph",exact:true}).click();
    await action("Presets").click();
    await action("Inspect callers").click();
    await restarted.getByText(/Open a file before applying/).waitFor();
    await action("Code orbit").click();
    await action("2D").waitFor();
    const setting=key=>restarted.getByLabel(key,{exact:true}).inputValue();
    assert.equal(await setting("Size by"),"rank");
    assert.equal(await setting("Content"),"source");
    assert.equal(await setting("Arrows"),"off");
    await restarted.locator(".networkFile[title='entry.ts']").press("Shift+Enter");
    await restarted.locator(".focusPlot").waitFor();
    await action("Presets").click();
    await action("Inspect callers").click();
    await restarted.locator(".focusPlot").waitFor();
    assert.equal(await setting("Depth"),"3");
    assert.equal(await setting("Direction"),"inbound");
    await action("Presets").click();
    await action("Remove").first().click();
    await action("Confirm removal").click();
    await action("Presets").click();
    await action("Inspect callers").waitFor();
    assert.equal(await action("Code orbit").count(),0);
    await restarted.close();
  }finally{await next.close();}
  console.log("Verified theme file, paste, drop, export, cancel, restart, contrast and concurrent edits");
};
