"use strict";
// This bridge is bundled only into the embedded resource. No loopback URLs or keys.
async function connectSelection(render,clear){
  const host=window.parent, pending=new Map(), root=document.documentElement;
  const version="2026-01-26";
  let id=0, origin, context={}, capabilities, timer, epoch=0, busy=false, closed=false;
  const send=message=>host.postMessage({jsonrpc:"2.0",...message},origin && origin!=="null"?origin:"*");
  const notify=(method,params={})=>send({method,params});
  function request(method,params){
    const key=++id;
    return new Promise((resolve,reject)=>{
      const timeout=setTimeout(()=>{pending.delete(key);reject(Error("Host timed out"));},3000);
      pending.set(key,message=>{
        clearTimeout(timeout);
        if(message.error) reject(Error("Request refused"));
        else resolve(message.result);
      });
      send({id:key,method,params});
    });
  }
  const health=byId("healthText");
  const size=()=>{
    if(!context.containerDimensions?.height && !closed && !document.hidden) {
      const height=Math.min(document.body.scrollHeight,context.containerDimensions?.maxHeight || 1200);
      notify("ui/notifications/size-changed",{height});
    }
  };
  function configure(change){
    context={...context,...change};
    root.dataset.theme=context.theme==="light"?"light":"dark";
    root.dataset.mode=context.displayMode==="fullscreen"?"fullscreen":"inline";
    expand.hidden=!context.availableDisplayModes?.includes("fullscreen");
    expand.textContent=root.dataset.mode==="fullscreen"?"Return to chat":"Full screen";
    size();
  }
  const expand=button("Full screen",async()=>{
    try{
      const mode=root.dataset.mode==="fullscreen"?"inline":"fullscreen";
      const result=await request("ui/request-display-mode",{mode});
      configure({displayMode:result.mode});
    }catch{health.textContent="Display mode unavailable";}
  });
  expand.hidden=true;
  byId("bar").append(expand);
  function invalidate(){
    epoch++;
    clearTimeout(timer);
    clear();
    updateLabel(health,"Selection unavailable. Check sharing in the original window.");
  }
  // Tool results are hints. Always confirm current permission, including after suspension.
  async function refresh(){
    if(!capabilities || closed || document.hidden || busy)return;
    const start=epoch;
    busy=true;
    clearTimeout(timer);
    try{
      const reply=await request("tools/call",{name:"atlas_center_context",arguments:{}});
      if(start!==epoch || document.hidden || closed)return;
      if(reply?.isError || !reply?._meta?.diagram || !reply?.structuredContent?.selection) throw Error();
      const data=reply.structuredContent;
      render(data,reply._meta.diagram);
      updateLabel(health,"Shared · r"+data.selection.revision);
      size();
    }catch{if(start===epoch)invalidate();}
    finally{
      busy=false;
      if(!closed && !document.hidden) timer=setTimeout(refresh,start===epoch?1800:3500);
    }
  }
  window.addEventListener("message",event=>{
    const msg=event.data;
    if(closed || event.source!==host || (origin && event.origin!==origin) || msg?.jsonrpc!=="2.0")return;
    if(!msg.method && pending.has(msg.id)){
      origin??=event.origin;
      pending.get(msg.id)(msg);
      pending.delete(msg.id);
    }else if(capabilities){
      if(msg.method==="ui/notifications/host-context-changed")configure(msg.params);
      if(msg.method==="ui/notifications/tool-result")refresh();
      if(msg.method==="ui/resource-teardown"){
        closed=true;
        invalidate();
        send({id:msg.id,result:{}});
      }
    }
  });
  document.addEventListener("visibilitychange",()=>{
    if(document.hidden)invalidate();
    else refresh();
  });
  try{
    if(host===window)throw Error();
    const init=await request("ui/initialize",{protocolVersion:version,
      appInfo:{name:"AtlasArchitect",version:"1.0.0"},appCapabilities:{availableDisplayModes:["inline","fullscreen"]}});
    if(init.protocolVersion!==version || !init.hostCapabilities?.serverTools)throw Error();
    capabilities=init.hostCapabilities;
    notify("ui/notifications/initialized");
    configure(init.hostContext || {});
    new ResizeObserver(size).observe(document.body);
    refresh();
  }catch{invalidate();}
}
