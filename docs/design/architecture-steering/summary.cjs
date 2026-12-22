"use strict";
// Prove that the authored file-summary route follows the actual caller.
// A valid declaration in the right file is insufficient.
const assert=require("node:assert/strict");
const {execFileSync}=require("node:child_process");
const {copyFileSync,mkdirSync,readFileSync,rmSync,writeFileSync}=require("node:fs");
const {dirname,join}=require("node:path");
const checkout=require("./checkout.cjs");
const {startCenter}=require("../../../plugins/projectatlas/scripts/center-host.cjs");

const root=join(__dirname,"../../..");
const mcp="crates/projectatlas-cli/src/mcp.rs", service="crates/projectatlas-service/src/lib.rs";
const handler="atlas_file_summary_response", resolve="state_and_file_key";
const selected="build_file_summary_from_source_with_selection", legacy="build_file_summary";

function declaration(source,name){
  const at=source.findIndex(line=>line.trimStart().startsWith("fn "+name+"(") ||
    line.startsWith("pub fn "+name+"("));
  assert.ok(at>=0,"Missing declaration: "+name);
  return at+1;
}

module.exports=async function checkSummary(browser,exe){
  const cwd=checkout("atlas-summary-");
  const opts={cwd,env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1"}};
  const cli=(args,data)=>JSON.parse(execFileSync(exe,["--format","json",...args],
    {...opts,input:JSON.stringify(data),timeout:30000}));
  const read=file=>readFileSync(join(cwd,file),"utf8").split(/\r?\n/);
  const catalog="atlas.architecture.json";
  try{
    for(const file of [catalog,mcp,service]){
      mkdirSync(dirname(join(cwd,file)),{recursive:true});
      copyFileSync(join(root,file),join(cwd,file));
    }
    const reader=read(mcp), source=read(service);
    const start=declaration(reader,handler);
    const end=reader.indexOf("    }",start);
    assert.ok(end>start,"Missing end of the file summary handler");
    const body=reader.slice(start,end).join("\n");
    assert.match(body,/self\.state_and_file_key\(/);
    const call=body.match(/let report\s*=\s*(\w+)\([^;]*&content,\s*content_selection,/);
    assert.equal(call?.[1],selected,"Check the handler and both diagram links together");
    const model=JSON.parse(read(catalog).join("\n"));
    cli(["init"]);
    const target={project_instance:cli(["memory","status"]).project_instance,
      agent_instance:"summary-reader",assignment:"1-file-summary"};
    const {revision}=cli(["memory","update","--input","-"],{scope:"assignment",target,expected_revision:"0",
      change:{action:"admit",terms:{outcome:"Review the file summary",completion:"Checked",
        constraints:"Read only",scope:[{kind:"file",path:service}]}}});
    assert.ok(revision,"Missing summary assignment revision");
    async function verify(symbol) {
      const page=await browser.newPage({locale:"en-US",reducedMotion:"reduce",viewport:{width:1440,height:900}});
      const button=name=>page.getByRole("button",{name,exact:true});
      const details=page.locator("#details");
      const errors=[];
      page.on("pageerror",error=>errors.push(error.message));
      page.setDefaultTimeout(7500);
      let server;
      async function inspect(file,name) {
        const lines=file===mcp?reader:source;
        const line=declaration(lines,name);
        await details.getByText(file+" · "+name,{exact:true}).waitFor();
        await button("Inspect source · L"+line).press("Enter");
        const dialog=page.locator("#source[open]");
        await dialog.waitFor();
        assert.ok((await dialog.locator("#filename").innerText()).startsWith(file+" · "));
        assert.ok((await dialog.locator("pre").textContent()).includes(lines[line-1].trim()),name);
        await page.keyboard.press("Escape");
        await dialog.waitFor({state:"hidden"});
        return line;
      }
      try {
        server=await startCenter({executable:exe,cwd});
        await page.goto(server.url);
        await button("Architecture").click();
        await button("Flow").click();
        if(symbol===selected){
          await page.locator('.entity[data-key="request"]').click();
          await inspect(mcp,handler);
          await page.locator('.entity[data-key="resolve"]').click();
          await inspect(mcp,resolve);
        }
        const lane=await server.admit(target,revision);
        await lane.observe({sequence:1,status:"active",file:service,symbol:selected,current:"Inspect summary",open:[]});
        const agent=page.locator(".lane").filter({hasText:target.agent_instance}).filter({hasText:"Inspect summary"});
        await agent.waitFor({state:"attached"});
        if(!await agent.isVisible())await page.locator(".lanes > summary").click();
        await agent.click();
        if(symbol===selected){
          await button("Follow agent").click();
          await button("Following").waitFor();
        } else assert.ok(await button("Follow agent").isDisabled());
        for(const [view,key] of [["Flow","build"],["Sequence","summary"]]){
          if(view==="Sequence")await button(view).click();
          const node=page.locator('.entity[data-key="'+key+'"]');
          // Following a worker may keep a different selection open for reading.
          if(symbol===selected)await node.and(page.locator(".activity")).filter({hasText:target.agent_instance}).waitFor();
          await node.click();
          const line=await inspect(service,symbol);
          assert.equal(line===declaration(source,selected),symbol===selected,view+" selected-source target");
          assert.equal(await node.evaluate(el=>el.classList.contains("activity")),symbol===selected,view+" activity");
        }
        assert.deepEqual(errors,[]);
      } finally {
        await page.close();
        await server?.close();
      }
    }
    await verify(selected);
    // Keep the reported activity fixed and replace only the two authored links.
    for(const view of model.views.filter(v=>v.kind==="flow" || v.kind==="sequence")){
      const row=view.elements.find(e=>e.source?.symbol===selected);
      assert.ok(row,view.id+" must point to the selected-source entry");
      row.source.symbol=legacy;
    }
    writeFileSync(join(cwd,catalog),JSON.stringify(model));
    cli(["watch","--once"]);
    await verify(legacy);
    console.log("Verified file summary handler, resolver, both service links, Follow and unrelated wrapper");
  } finally {
    rmSync(cwd,{recursive:true,force:true});
  }
};
