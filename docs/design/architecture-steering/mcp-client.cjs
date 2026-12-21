"use strict";
// Correlate requests even when UI refresh and user actions overlap.
const {createInterface}=require("node:readline");

module.exports=async function connect(child) {
  const lines=createInterface({input:child.stdout}),pending=new Map();
  let id=0;
  const send=message=>child.stdin.write(JSON.stringify({jsonrpc:"2.0",...message})+"\n");
  lines.on("line",line=>{
    const reply=JSON.parse(line);
    // A server request may use the same numeric ID as an outbound request.
    if(reply?.jsonrpc!=="2.0" || !Number.isSafeInteger(reply.id) || "method" in reply)return;
    const slot=pending.get(reply.id);
    if(!slot)return;
    pending.delete(reply.id);
    clearTimeout(slot.timeout);
    if("error" in reply || !("result" in reply))slot.reject(Error("MCP refused "+slot.method));
    else slot.resolve(reply.result);
  });
  const call=(method,params={})=>new Promise((resolve,reject)=>{
    const key=++id;
    const timeout=setTimeout(()=>{pending.delete(key);reject(Error("No MCP reply to "+method));},20000);
    pending.set(key,{method,timeout,resolve,reject});
    send({id:key,method,params});
  });
  await call("initialize",{protocolVersion:"2025-11-25",capabilities:{},clientInfo:{name:"live",version:"1"}});
  send({method:"notifications/initialized"});
  return call;
};
