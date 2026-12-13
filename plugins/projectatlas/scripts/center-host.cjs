"use strict";
// Local host adapter. Keep launch, steering and per-lane capabilities separate.
// The caller owns actor admission, supervisor lifetime and private IPC.
const {randomBytes}=require("node:crypto");
const {startLocal}=require("./center-process.cjs");
const {request}=require("node:http");
const {isAbsolute}=require("node:path");

function client(port,key) {
  if(!Number.isInteger(port) || port<1 || port>65535 || !/^[0-9a-f]{64}$/.test(key))
    throw Error("Invalid local Center binding");
  return data=>new Promise((resolve,reject)=>{
    const body=JSON.stringify(data);
    if(Buffer.byteLength(body)>8192) return reject(Error("Center input limit"));
    const fail=()=>reject(Error("Center request unavailable"));
    const req=request({
      host:"127.0.0.1",port,path:"/host",agent:false,method:"POST",
      headers:{Authorization:"Bearer "+key,"Content-Type":"application/json","Content-Length":Buffer.byteLength(body)},
      signal:AbortSignal.timeout(2500)
    },response=>{
      let text="";
      response.setEncoding("utf8");
      response.on("error",fail);
      response.on("data",chunk=>{
        text+=chunk;
        if(text.length>16384) response.destroy(Error("Center reply limit"));
      });
      response.on("end",()=>{
        if(response.statusCode!==200) return fail();
        try {resolve(JSON.parse(text));} catch {fail();}
      });
    });
    req.on("error",fail);
    req.end(body);
  });
}

// Bind one cooperating child to only its own admission. The recipient
// explicitly confirms delivery and chooses when to acknowledge a note.
function recipient({port,slot,session,key}) {
  const post=client(port,key);
  const inbox=(action,id)=>post({op:"inbox",slot,session,action,id});
  return {
    report:event=>post({op:"activity",slot,session,event}),
    claim:id=>inbox("claim",id),
    receipt:id=>inbox("receipt",id),
    acknowledge:id=>inbox("ack",id)
  };
}

// The executable and checkout must come from the trusted operator.
async function startCenter({executable,cwd,worktrees=[]}) {
  if(!isAbsolute(executable) || !isAbsolute(cwd)) throw Error("Select an absolute runtime and checkout");
  const secret=randomBytes(32);
  const server=startLocal(executable,["center","--host-stdin",...worktrees.flatMap(alias=>["--worktree",alias])],
    {cwd,stdio:["pipe","pipe","inherit"],windowsHide:true});
  const {close}=server;
  try {
    const ready=server.link();
    server.stdin.end(secret);
    const url=await ready;
    const port=Number(new URL(url).port || 80);
    const post=client(port,secret.toString("hex"));
    return {
      url,close,
      steering:async()=> (await post({op:"steering"})).key,
      async admit(target,revision,slot=0) {
        const {session,recipient:key}=await post({op:"admit",slot,target,revision});
        return {
          binding:{port,slot,session,key},
          observe:event=>post({op:"activity",slot,session,event})
        };
      }
    };
  } catch(error) {
    await close();
    throw error;
  }
}
module.exports={startCenter,recipient};
