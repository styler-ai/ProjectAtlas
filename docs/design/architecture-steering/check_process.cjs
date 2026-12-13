"use strict";
const assert=require("node:assert/strict");
const {once}=require("node:events");
const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
const fake="http://127.0.0.1:1234/#"+"a".repeat(64);

async function check() {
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
