const checkout=require("./checkout.cjs");
const {startLocal}=require("../../../plugins/projectatlas/scripts/center-process.cjs");
// Exercise declared infrastructure and negative variants without any provider or cluster.
const {chromium}=require("playwright");
const {execFileSync}=require("node:child_process");
const {join,dirname}=require("node:path");
const {mkdirSync,writeFileSync,rmSync}=require("node:fs");
const fixture=require("./browser-fixture.json");
const assert=require("node:assert/strict");

async function check(){
  const {executable:exe}=require("./native.cjs")();
  const cwd=checkout("atlas-platform-");
  const options={cwd,env:{...process.env,PROJECTATLAS_NO_TELEMETRY:"1"}};
  const write=(file,content)=>{
    mkdirSync(dirname(join(cwd,file)),{recursive:true});
    writeFileSync(join(cwd,file),content);
  };
  let browser,server;
  try {
    const {source_files:files}=fixture.platform_fixture;
    for(const [path,text] of Object.entries(files))write(path,text);
    const platform=fixture.views.find(v=>v.kind==="platform");
    const catalog={version:1,root_view:"root",views:[
      {id:"root",kind:"system",title:"System",elements:[{id:"app",label:"Reader",opens_view:platform.id}],edges:[]},
      {id:platform.id,kind:"platform",title:platform.title,edges:platform.edges,
        elements:platform.elements.map(({id,label,evidence})=>({id,label,source:{
          path:evidence.includes("/")?"deploy/atlas.yaml":"infra/main.tf",resource:evidence}}))}]};
    const service=`apiVersion: v1
kind: Service
metadata:
  name: reader
  namespace: architecture-demo
spec:
  selector: {app: atlas, app.kubernetes.io/part-of: atlas}
`;
    write("deploy/service.yaml",service);
    catalog.views[1].elements.push({id:"service",label:"Reader Service",
      source:{path:"deploy/service.yaml",resource:"Service/architecture-demo/reader"}});
    catalog.views[1].edges.push({from:"service",to:"deployment",kind:"selects"});
    write("atlas.architecture.json",JSON.stringify(catalog));
    execFileSync(exe,["init"],options);
    server=startLocal(exe,["center"],options);
    const url=await server.link(10000);
    browser=await chromium.launch();
    const page=await browser.newPage({viewport:{width:1440,height:960}});
    page.setDefaultTimeout(7500);
    const errors=[];
    page.on("pageerror",error=>errors.push(error.message));
    await page.goto(url);
    await page.getByRole("button",{name:"Architecture",exact:true}).click();
    await page.locator(".entity").click();
    await page.getByRole("button",{name:"Show details",exact:true}).click();
    await page.getByText("Open Deployment platform ↗").click();
    const detail=text=>page.locator("#details").getByText(text,{exact:true}).waitFor();
    await page.locator(".entity").filter({hasText:"Cluster module"}).click();
    await detail("Declared local module · not expanded");
    const inspect=async (name,first,last)=>{
      await detail("Declared relationship");
      await page.getByText(/^Inspect source/).click();
      await page.getByRole("dialog").getByText(name).waitFor();
      const body=await page.getByRole("dialog").locator("pre").textContent();
      assert.ok((await page.locator("#filename").textContent()).includes("lines "+first+"–"+last+" of "));
      assert.doesNotMatch(body,/---|other document/);
      assert.doesNotMatch(body,name.source.includes("Deployment")?/kind: PersistentVolumeClaim/:/kind: Deployment/);
      await page.keyboard.press("Escape");
    };
    await page.locator(".connector").first().click();
    await inspect(/kind: Deployment/,1,20);
    await page.locator(".connector").nth(1).click();
    await inspect(/kind: PersistentVolumeClaim/,22,31);
    await detail("Deployment observation unavailable");
    write("deploy/atlas.yaml",files["deploy/atlas.yaml"].replace("atlas-storage","missing-storage"));
    await detail("Unresolved relationship");
    write("deploy/atlas.yaml",files["deploy/atlas.yaml"]);
    await detail("Declared relationship");
    const [deployment,claim]=files["deploy/atlas.yaml"].split("---\n");
    const reordered=claim+"\n# other document\n---\n# other document\n\n"+deployment;
    write("deploy/atlas.yaml",reordered);
    await page.getByText("Inspect source · L1",{exact:true}).waitFor();
    await inspect(/kind: PersistentVolumeClaim/,1,10);
    await page.locator(".connector").first().click();
    await inspect(/kind: Deployment/,16,35);
    await page.locator(".connector").last().click();
    await detail("Unresolved relationship");
    const qualified=reordered.replace("labels: {app: atlas}","labels: {app: atlas, app.kubernetes.io/part-of: atlas}");
    write("deploy/atlas.yaml",qualified);
    await detail("Declared relationship");
    write("deploy/service.yaml",service.replace("part-of: atlas","part-of: another"));
    await detail("Unresolved relationship");
    write("deploy/service.yaml",service);
    await detail("Declared relationship");
    write("deploy/service.yaml",service.replace("architecture-demo","another"));
    catalog.views[1].elements.at(-1).source.resource="Service/another/reader";
    write("atlas.architecture.json",JSON.stringify(catalog));
    await detail("Unresolved relationship");
    await page.locator(".entity").filter({hasText:"Reader Service"}).click();
    await detail("Declared resource");
    await detail("another");
    write("infra/main.tf",files["infra/main.tf"].replace("./modules/cluster","external.invalid/provider/cluster"));
    await page.locator(".entity").filter({hasText:"Cluster module"}).click();
    await detail("External or unevaluated module");
    write("infra/main.tf",'module "cluster" {\n  source = <<SOURCE\n./local\nSOURCE\n}\n');
    await detail("Unsupported or over limit");
    assert.deepEqual(errors,[]);
    console.log("Verified declared mount, storage, exact document spans, missing class, recovery and external module");
  } finally {
    await browser?.close();
    await server?.close();
    rmSync(cwd,{recursive:true,force:true});
  }
}
check().catch(error=>{console.error(error.message.slice(0,480));process.exitCode=1;});
