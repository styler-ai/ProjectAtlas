"use strict";
// Real installed stdio handler and sandboxed resource. This host fixture cannot certify ChatGPT.
const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
const connect=require("./mcp-client.cjs");
const assert=require("node:assert/strict");

module.exports=async function checkEmbedded({browser,exe,cwd,binding,window,expected,receipt,revoke}) {
  const child=startLocal(exe,["center","embed","--session",window],
    {cwd,env:{...process.env,PROJECTATLAS_CENTER_BINDING:JSON.stringify(binding)},windowsHide:true});
  const page=await browser.newPage({viewport:{width:720,height:920}});
  page.setDefaultTimeout(7500);
  const errors=[];
  page.on("pageerror",error=>errors.push(error.message));
  page.on("request",()=>errors.push("unexpected network request"));
  try{
    const call=await connect(child);
    const {tools}=await call("tools/list");
    assert.deepEqual(tools.map(t=>t.name),["atlas_center_show","atlas_center_context","atlas_center_navigate"]);
    assert.deepEqual(tools[1]._meta.ui.visibility,["app"]);
    assert.equal(tools.filter(t=>t._meta?.ui.resourceUri).length,1);
    const uri=tools[0]._meta.ui.resourceUri;
    const {resources}=await call("resources/list");
    assert.deepEqual(resources.map(r=>r.uri),[uri]);
    const [resource]=(await call("resources/read",{uri})).contents;
    assert.equal(resource.mimeType,"text/html;profile=mcp-app");
    assert.ok(!resource.text.includes(binding.key));
    const tool=(name,args={})=>call("tools/call",{name,arguments:args});
    await assert.rejects(call("resources/read",{uri:"file:///unknown"}));
    await assert.rejects(tool("atlas_memory"));
    await assert.rejects(tool("atlas_center_show",{project_path:"."}));
    const data=await tool("atlas_center_show");
    assert.deepEqual(data.structuredContent,expected);
    assert.deepEqual((await tool("atlas_center_navigate",receipt.navigation)).structuredContent,receipt);
    assert.ok(!["private-assignment","private-judgment",binding.key,"inventory","exports.accepts"].some(s=>JSON.stringify(data).includes(s)));
    const methods=[];
    await page.exposeFunction("dispatch",async(method,params)=>{
      methods.push(method);
      if(method==="ui/initialize")return {protocolVersion:"2026-01-26",hostInfo:{name:"Test",version:"1"},
        hostCapabilities:{serverTools:{}},hostContext:{theme:"dark",displayMode:"inline",availableDisplayModes:["inline","fullscreen"]}};
      if(method==="ui/request-display-mode")return {mode:params.mode};
      if(method==="tools/call" && params.name==="atlas_center_context")return call(method,params);
      throw Error("Unexpected bridge call");
    });
    await page.evaluate(({html,data})=>{
      const frame=document.createElement("iframe");
      frame.setAttribute("sandbox","allow-scripts");
      frame.style.cssText="border:0;width:100%;height:880px";
      const post=message=>frame.contentWindow.postMessage({jsonrpc:"2.0",...message},"*");
      window.addEventListener("message",async event=>{
        if(event.source!==frame.contentWindow || !event.data?.method)return;
        const {id,method,params}=event.data;
        if(method==="ui/notifications/initialized")post({method:"ui/notifications/tool-result",params:data});
        else if(id!=null){
          post({id,result:await window.dispatch(method,params)});
          if(method==="tools/call") window.contextReplies=(window.contextReplies || 0)+1;
        }
      });
      frame.srcdoc=html;
      document.body.append(frame);
    },{html:resource.text,data});
    const frame=page.frameLocator("iframe");
    await frame.locator('[data-key="@reference"]').waitFor();
    assert.equal(await frame.locator(".entity").count(),2);
    assert.equal(await frame.locator(".connector").count(),1);
    if(expected.connection) {
      assert.equal(await frame.locator('[data-key="orders"][aria-pressed=true]').count(),1);
      assert.equal(await frame.locator('[data-key="payments"]').count(),1);
    }
    assert.equal(await frame.locator("nav:visible").count(),0);
    assert.equal(await frame.getByRole("button",{name:"Architecture Monitor",includeHidden:true}).count(),0);
    assert.equal(await frame.locator("#bar .brand img").evaluate(img=>img.naturalWidth),96);
    assert.ok(!resource.text.includes(require("node:path").basename(cwd)));
    assert.ok(!(await frame.locator("body").innerText()).includes("Inventory"));
    // A repeated permission check must not announce the same selection again.
    const shared=frame.locator("#healthText");
    await shared.filter({hasText:"Shared · r"}).waitFor();
    const label=await shared.evaluateHandle(node=>node.firstChild);
    const before=await page.evaluate(()=>window.contextReplies);
    await page.evaluate(()=>document.querySelector("iframe").contentWindow.postMessage({
      jsonrpc:"2.0",method:"ui/notifications/tool-result",params:{}},"*"));
    await page.waitForFunction(n=>window.contextReplies>n,before);
    await frame.getByRole("button",{name:"Full screen"}).click();
    await frame.getByRole("button",{name:"Return to chat"}).waitFor();
    assert.ok(await shared.evaluate((node,initial)=>node.firstChild===initial,label));
    await revoke();
    await frame.getByText(/Selection unavailable/).waitFor();
    assert.equal(await frame.locator(".entity").count(),0);
    assert.ok((await tool("atlas_center_show")).isError);
    assert.ok(methods.includes("tools/call"));
    assert.deepEqual(errors,[]);
    console.log("Verified restricted MCP resource, selection parity, display mode and visible revocation");
  }finally{
    await page.close();
    await child.close();
  }
};
