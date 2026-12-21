"use strict";
const assert=require("node:assert/strict");
const {once}=require("node:events");
const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
const fake="http://127.0.0.1:1234/#"+"a".repeat(64);

const {PassThrough}=require("node:stream");
const connect=require("./mcp-client.cjs");

async function checkReplies(){
  const stdin=new PassThrough(),stdout=new PassThrough();
  const reply=payload=>stdout.write(JSON.stringify({jsonrpc:"2.0",...payload})+"\n");
  const requests=[];
  stdin.on("data",line=>{
    const {id,method}=JSON.parse(line);
    if(method==="initialize")reply({id,result:{}});
    else if(id)requests.push(id);
  });
  const call=await connect({stdin,stdout});
  const first=call("tools/list"),second=call("resources/list");
  const [a,b]=requests;
  reply({id:"constructor",result:"unknown"});
  reply({id:a,method:"server/request",params:{}});
  reply({id:b,result:"resources"});
  reply({id:b,result:"duplicate"});
  reply({id:a,result:"tools"});
  assert.deepEqual(await Promise.all([first,second]),["tools","resources"]);
  const denied=call("tools/call");
  reply({id:requests.at(-1),error:{code:-32602,message:"no"}});
  await assert.rejects(denied,/MCP refused tools\/call/);
  stdin.end();
  stdout.end();
}

function checkRuntimeSelection(){
  const browserCheck=require("./native.cjs");
  const prior=process.env.PROJECTATLAS_NATIVE;
  try {
    delete process.env.PROJECTATLAS_NATIVE;
    assert.throws(()=>browserCheck(),/PROJECTATLAS_NATIVE/);
    const other=require("node:path").join(__dirname,"elsewhere",process.platform==="win32"?"projectatlas.exe":"projectatlas");
    for(const invalid of ["projectatlas",process.execPath,other]){
      process.env.PROJECTATLAS_NATIVE=invalid;
      assert.throws(()=>browserCheck(),/PROJECTATLAS_NATIVE/);
    }
    process.argv.push("--config","other");
    try {assert.throws(()=>browserCheck({fanout:true}),{code:"ERR_PARSE_ARGS_UNKNOWN_OPTION"});}
    finally {process.argv.splice(-2);}
  } finally {
    if(prior===undefined)delete process.env.PROJECTATLAS_NATIVE;
    else process.env.PROJECTATLAS_NATIVE=prior;
  }
}

async function check() {
  checkRuntimeSelection();
  await checkReplies();
  // A pipe chunk is not a protocol line. Force separate writes before finishing it.
  const split=startLocal(process.execPath,["-e",`
    process.stdout.write("http://127.0.");
    process.stdin.once("data",()=>console.log("0.1:1234/#"+"a".repeat(64)));
  `]);
  try {
    const first=once(split.stdout,"data");
    const ready=split.link();
    await first;
    split.stdin.end("continue");
    assert.equal(await ready,fake);
  } finally {await split.close();}

  // Cleanup can start after a signal already closed both pipes.
  const early=startLocal(process.execPath,["-e",'process.kill(process.pid,"SIGKILL")']);
  await assert.rejects(early.link(),/complete local link/);
  await early.close();
  await early.close();

  const malformed=startLocal(process.execPath,["-e",'console.log("incomplete")']);
  try {await assert.rejects(malformed.link(),/complete local link/);}
  finally {await malformed.close();}

  if(process.platform!=="win32") {
    const stuck=startLocal(process.execPath,["-e",`
      process.on("SIGTERM",()=>{});
      console.log("${fake}");
      setInterval(()=>{},1000);
    `]);
    try {assert.equal(await stuck.link(),fake);}
    finally {await stuck.close();}
  }
  console.log("Verified split startup, early signal, invalid link and bounded local cleanup");
}
const deadline=setTimeout(()=>{console.error("Local child check timed out");process.exit(1);},15000);
check().catch(error=>{console.error(error.message);process.exitCode=1;}).finally(()=>clearTimeout(deadline));
