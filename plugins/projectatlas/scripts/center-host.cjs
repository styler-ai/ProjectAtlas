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
    if(Buffer.byteLength(body)>(data.op==="tasks" && data.action==="deliver"?256*1024:8192)) return reject(Error("Center input limit"));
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
        // Report only the local adapter operation and status, never a request or response body.
        if(response.statusCode!==200) return reject(Object.assign(Error("Center request unavailable"),{
          operation:data.op,action:data.action,status:response.statusCode
        }));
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
  const apply=(action,{apply_id:id,digest}={})=>post({op:"apply",slot,session,action,id,digest});
  return {
    report:event=>post({op:"activity",slot,session,event}),
    // Only a new start with permit === true can authorize one attempt.
    apply:{
      claim:()=>apply("claim"),
      receipt:approval=>apply("receipt",approval),
      acknowledge:approval=>apply("ack",approval),
      start:approval=>apply("start",approval),
      report:approval=>apply("report",approval),
      fail:approval=>apply("fail",approval)
    },
    claim:id=>inbox("claim",id),
    receipt:id=>inbox("receipt",id),
    acknowledge:id=>inbox("ack",id),
    answer:(id,answer)=>post({op:"inbox",slot,session,action:"answer",id,answer}),
    fail:id=>inbox("fail",id),
    review:(window,request)=>post({op:"reviews",slot,action:"submit",window,request})
  };
}

// The operator supplies one credential for this Center. Never accept an API
// URL, credential or arbitrary request headers from a browser or repository.
function githubIssues(token) {
  return async ({repository,number},etag,signal)=>{
    const part=value=>encodeURIComponent(value);
    const url="https://api.github.com/repos/"+part(repository.owner)+"/"+part(repository.name)+"/issues/"+number;
    const headers={Accept:"application/vnd.github+json"};
    if(token) headers.Authorization="Bearer "+token;
    if(etag) headers["If-None-Match"]=etag;
    const response=await fetch(url,{headers,signal,redirect:"error",cache:"no-store"});
    const get=key=>response.headers.get(key);
    const wait=Number(get("retry-after")) || 0;
    const reset=get("x-ratelimit-remaining")==="0"?Number(get("x-ratelimit-reset"))-Date.now()/1000:0;
    const retry_after=Math.ceil(Math.max(0,wait,reset||0)) || undefined;
    if(response.status===304) return {result:"unchanged",retry_after};
    if(response.status!==200 && (response.status!==403 || retry_after)) {
      await response.body?.cancel();
      if(retry_after || response.status===429) return {result:"unavailable",retry_after};
      return {result:[401,404,410].includes(response.status)?"denied":"unavailable"};
    }
    const chunks=[];
    let size=0;
    for await(const chunk of response.body) {
      size+=chunk.length;
      if(size>512*1024) return {result:"unavailable",retry_after};
      chunks.push(chunk);
    }
    const issue=JSON.parse(Buffer.concat(chunks).toString("utf8"));
    if(response.status===403) {
      // GitHub can report a secondary limit without a Retry-After header.
      return {result:/secondary rate limit/i.test(issue.message)?"unavailable":"denied"};
    }
    if(issue.pull_request || issue.number!==number || issue.url?.toLowerCase()!==url.toLowerCase() ||
      !["open","closed"].includes(issue.state)) return {result:"denied"};
    return {result:"issue",state:issue.state,etag:get("etag"),body:issue.body || "",retry_after};
  };
}

// A local tick only asks Rust whether there is an authorized visible reader
// and a due request. HTTP waits never occupy a Center worker or database lock.
function trackerHost(post,readIssue) {
  const running=new Map();
  const send=(action,slot,fields)=>post({op:"tasks",action,slot,...fields});
  function stop(window) {
    const work=running.get(window);
    running.delete(window);
    if(work){clearTimeout(work.timer);work.control?.abort();}
  }
  return {
    stopAll(){for(const window of running.keys()) stop(window);},
    windows:(slot=0)=>send("list",slot,{}),
    async grant(window,slot=0){
      if(!readIssue) throw Error("No tracker connection");
      const {issue}=await send("grant",slot,{window});
      if(running.has(window)) return;
      const work={until:performance.now()+300000};
      running.set(window,work);
      const active=()=>running.get(window)===work;
      async function read({etag,attempt}){
        const control=work.control=new AbortController();
        const signal=AbortSignal.any([control.signal,AbortSignal.timeout(10000)]);
        let reply;
        try {
          reply=await readIssue(issue,etag,signal);
          signal.throwIfAborted();
        } catch {reply={result:"unavailable"};}
        if(!active() || control.signal.aborted)return;
        try {
          await send("deliver",slot,{window,attempt,reply});
        } catch {
          // A lost or oversized reply must not leave the feed looking current.
          if(active() && !control.signal.aborted)
            await send("deliver",slot,{window,attempt,reply:{result:"unavailable",retry_after:reply?.retry_after}}).catch(()=>{});
        } finally {if(work.control===control)work.control=undefined;}
      }
      async function tick(){
        if(performance.now()>=work.until)return stop(window);
        let delay=1000;
        try {
          const {fetch,retired,hidden}=await send("fetch",slot,{window});
          if(!active())return;
          if(retired)return stop(window);
          if(hidden || fetch)work.control?.abort();
          if(fetch)void read(fetch);
        } catch {
          // Stop the pending HTTP read while local consent is unverifiable.
          work.control?.abort();
          delay=2000;
        }
        if(active())work.timer=setTimeout(tick,delay);
      }
      await tick();
    },
    async revoke(window,slot=0){
      stop(window);
      await send("revoke",slot,{window});
    }
  };
}

// The executable and checkout must come from the trusted operator.
async function startCenter({executable,cwd,worktrees=[],readIssue}) {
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
    const tracker=trackerHost(post,readIssue);
    return {
      url,tracker,close:async()=>{tracker.stopAll();await close();},
      reviews:(slot=0)=>post({op:"reviews",slot,action:"list"}),
      grant:(window,grant,slot=0)=>post({op:"reviews",slot,action:"grant",window,grant}),
      revoke:(window,slot=0)=>post({op:"reviews",slot,action:"revoke",window}),
      verify:(window,request,slot=0)=>post({op:"reviews",slot,action:"submit",window,request}),
      steering:async()=> (await post({op:"steering"})).key,
      verifyApply:({apply_id:id,digest},revision,slot=0)=>post({op:"apply",slot,id,digest,revision}),
      async admit(target,revision,slot=0,{apply=false}={}) {
        const {session,recipient:key}=await post({op:"admit",slot,target,revision,...(apply?{apply:true}:{})});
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
module.exports={startCenter,recipient,githubIssues};
