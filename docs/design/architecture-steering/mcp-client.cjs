"use strict";
// Correlate requests even when UI refresh and user actions overlap.
const {createInterface}=require("node:readline");

module.exports=async function connect(child) {
  const lines=createInterface({input:child.stdout}),pending=new Map();
  let id=0;
  const send=message=>child.stdin.write(JSON.stringify({jsonrpc:"2.0",...message})+"\n");
  lines.on("line",line=>{
    const reply=JSON.parse(line);
    if(reply.id!=null)pending.get(reply.id)?.(reply);
  });
  const call=(method,params={})=>new Promise((resolve,reject)=>{
    const key=++id;
    const timeout=setTimeout(()=>{pending.delete(key);reject(Error("No MCP reply to "+method));},20000);
    pending.set(key,reply=>{
      clearTimeout(timeout);
      pending.delete(key);
      if(reply.error)reject(Error("MCP refused "+method));
      else resolve(reply.result);
    });
    send({id:key,method,params});
  });
  await call("initialize",{protocolVersion:"2025-11-25",capabilities:{},clientInfo:{name:"live",version:"1"}});
  send({method:"notifications/initialized"});
  return call;
};
