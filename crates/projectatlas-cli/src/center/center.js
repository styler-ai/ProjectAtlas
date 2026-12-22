"use strict";
const byId = id => document.getElementById(id);
const canvas = byId("canvas"), inspector = byId("inspector");
const embedded=document.documentElement.hasAttribute("data-embedded");
const token = embedded?"":location.hash.slice(1);
if(!embedded)history.replaceState(null, "", "/");
const trail = [];
let slot = 0, renderedRevision, sourceRevision;
let openGraphPresets, openMap, openUsage, graphContext, graphRetry, pendingRead, networkCamera, graphActivity, pauseGraph;

// View settings stay local. Apply them to a fresh read of the active checkout.
function graphPresets(){
  if(!openGraphPresets || !current || canvas.inert)return;
  const camera=networkCamera||{};
  const selected=current;
  const network=selected.op==="network";
  const settings={selection:selected.selection,arrows:arrowMode,
    list:network?!!camera.list:!!selected.view.list,
    view:network?{kind:"network",orbit:!!camera.orbit,metric:camera.metric||"degree",isolated:camera.group==="-"}:
      {kind:"local",focus:selected.view.layout==="focus",direction:selected.direction,relation:selected.relation,depth:selected.depth}};
  openGraphPresets(settings,({selection,arrows,list,view})=>{
    if(current!==selected || canvas.inert || pendingRead || graphContext && graphContext()!==selected.snapshot)
      return "The checkout changed. Reopen presets on the current view.";
    if(view.kind==="local" && network)return "Open a file before applying a local preset.";
    arrowMode=arrows;
    if(view.kind==="network"){
      networkCamera={orbit:view.orbit,metric:view.metric,list,group:view.isolated?"-":""};
      load({...networkRequest(),selection});
    }else{
      load({...selected,selection,direction:view.direction,relation:view.relation,depth:view.depth,
        cursor:undefined,view:{layout:view.focus?"focus":"dependencies",list}});
    }
  });
}
function networkRequest(){
  return {op:"network",snapshot:graphContext?.() || historyRevision,selection:byId("selection").value};
}
let historyRevision, projectPath, current, active, drawing, listFocus, arrowMode="auto";
function element(tag, text, cls) {
  const item = document.createElement(tag);
  item.textContent = text;
  if (cls) item.className = cls;
  return item;
}
function button(text, fn, cls = "action") {
  const item = element("button", text, cls);
  item.onclick = fn;
  return item;
}
function githubLink(label,path) {
  const link=element("a",label);
  link.href="https://github.com/"+path;
  link.target="_blank";
  link.rel="noopener noreferrer";
  return link;
}
function state(text, warning = false) {
  byId("status").textContent = text;
  byId("status").classList.toggle("warn", warning);
}
function target(selector) {
  if (!["symbol","file"].includes(selector.kind)) return null;
  const s = selector.symbol;
  return s ? {kind:"symbol", file:s.file, name:s.name, parent:s.parent, symbol_kind:s.kind, signature:s.signature}
           : {kind:"file", file:selector.path};
}
function options(anchor, snapshot, direction = "outbound", relation = null) {
  return {op:"graph", snapshot, anchor, direction, relation, depth:1, selection:byId("selection").value};
}
function find() {
  return {op:"find", query:byId("query").value.trim(), selection:byId("selection").value};
}
function suspendGraph(reason) {
  // Making the controls inert blurs the filter before the verified read starts.
  if(!byId("networkTools").inert)
    listFocus=document.querySelector(".listTools input:focus");
  for (const item of [canvas,inspector,byId("options"),byId("more"),byId("list")]) item.inert = true;
  byId("back").disabled = true;
  byId("networkTools").inert=true;
  byId("presets").hidden=true;
  byId("network").hidden=true;
  graphActivity?.();
  state(reason,true);
}
function cancelRead() {
  active?.abort();
  pendingRead = null;
}
function reset() {
  for (const item of [canvas,inspector,byId("options"),byId("more"),byId("list")]) item.inert = false;
  drawing?.disconnect();
  drawing=null;
  const bar=byId("networkTools");
  listFocus=null;
  bar.inert=false;
  bar.replaceChildren();
  bar.hidden=byId("presets").hidden=byId("network").hidden=true;
  byId("preview").textContent = "";
  byId("list").hidden = true;
  canvas.replaceChildren();
  inspector.replaceChildren();
  byId("options").hidden = byId("more").hidden = true;
  byId("summary").textContent = "";
  byId("scope").textContent = "Local checkout";
  byId("more").onclick = null;
}
async function load(request, remember = true, automatic = false) {
  const checkout = slot, revision = graphContext?.();
  const valid = () => checkout===slot && (!graphContext || revision && graphContext()===revision);
  if (!valid()) {
    suspendGraph("Historical · waiting for checkout verification");
    return;
  }
  if (!automatic) graphRetry = null;
  pendingRead = {revision,request,remember,automatic};
  const keepPosition=!remember && request===current && request.op==="graph";
  const x = canvas.scrollLeft, y = canvas.scrollTop;
  const draft = byId("query").value;
  active?.abort();
  const controller = active = new AbortController();
  const reading = request.op === "slice";
  if (automatic) suspendGraph("Historical · checking the new publication…");
  else {
    if (!reading) reset();
    state("Checking saved files and index…");
  }
  try {
    // The Rust cursor owns the frontier and visited nodes. Compose only a
    // short path. Broad pages, work limits and empty pages stay explicit.
    const {view,...query}=request;
    const rows=[],revisits=[];
    let data,partial=false;
    for(let reads=1;;reads++){
      const read = () => fetch("/api", {
        method:"POST", headers:{"Content-Type":"application/json", Authorization:"Bearer "+token},
        body:JSON.stringify({...query,slot}), signal:controller.signal, cache:"no-store"
      });
      let response = await read();
      // A cold graph-only search may spend its budget admitting a new index.
      // Retry once only for a search without a pinned snapshot or cursor.
      if(response.status===408 && !graphContext && query.op==="find" && !query.snapshot && !query.cursor) {
        await response.text();
        if(controller!==active || controller.signal.aborted || !valid()) return;
        state("Verification is still in progress. Checking once more…");
        response=await read();
      }
      if (!response.ok) {
        const detail=await response.text();
        const error = new Error(response.status===408 ?
          "Verification took too long. Try again with Find current files." : detail);
        if (!automatic && response.status===409 && controller===active && !controller.signal.aborted && valid()) {
          trail.length = 0;
          historyRevision = current = null;
        }
        throw error;
      }
      data = await response.json();
      if (controller !== active || controller.signal.aborted) return;
      if (!valid() || graphContext && data.snapshot!==revision || query.snapshot && data.snapshot!==query.snapshot) {
        renderedRevision = null;
        suspendGraph("Historical · publication changed during the read");
        return;
      }
      const page=data.graph;
      if(!page)break;
      for(const row of page.rows) rows.push({...row,pageCursor:query.cursor});
      for(const row of data.links.rows)revisits.push({...row,pageCursor:query.cursor});
      partial ||= data.links.truncated;
      if(reads>=query.depth || !page.continuation || data.links.more_siblings ||
         page.reached_limits.length || !page.rows.length || rows.length+revisits.length>=24) {
        // Only connect exact identities already present in this bounded view.
        const nodes=new Map([[page.anchor.entity.key.stable.digest,page.anchor]]);
        for(const row of rows)for(const node of [row.source,row.target]){
          if(node)nodes.set(node.entity.key.stable.digest,node);
        }
        for(const item of revisits){
          const source=nodes.get(item.relation.source.stable.digest);
          const target=nodes.get(item.relation.resolution.target?.stable.digest);
          if(source && target)rows.push({...item,source,target,revisited:true,direction:page.direction});
          else partial=true;
        }
        data.graph={...page,rows,returned:rows.length,truncated:partial||page.truncated};
        break;
      }
      query.cursor=page.continuation;
    }
    if (reading) {
      sourceRevision = data.snapshot;
      const slice = data.slice;
      byId("filename").textContent = request.anchor.file+" · lines "+slice.start_line+"–"+slice.end_line+" of "+slice.line_count;
      byId("source").querySelector("pre").textContent = slice.content;
      byId("source").showModal();
      state("Verified source · snapshot "+data.snapshot.slice(0,8));
      return;
    }
    const filter=listFocus;
    if (automatic) reset();
    graphRetry = null;
    if (historyRevision && historyRevision!==data.snapshot) {
      trail.length = 0;
      current = null;
    }
    historyRevision = data.snapshot;
    if (current && remember) {
      trail.push(current);
      if (trail.length > 12) trail.shift();
    }
    current = request;
    renderedRevision = data.snapshot;
    byId("selection").value = request.selection;
    byId("network").hidden=!!data.network;
    byId("presets").hidden=!openGraphPresets || !(data.network || data.graph);
    if (data.network) {
      showCheckout(data);
      networkCamera ??= {};
      drawing=drawNetwork(data.network,networkCamera,{
        open:file=>{
          if(inspector.hidden)byId("toggleDetails").click();
          openFocus({kind:"file",file},data.snapshot);
        },
        source:(file,line)=>openSlice({kind:"file",file},line),
      });
    }
    else if (data.analysis) { showCheckout(data); communities(data.analysis); }
    else if (data.graph) { showCheckout(data); graph(data.graph); }
    else files(data);
    if (automatic) {
      canvas.scrollTo(x, y);
      byId("query").value = draft;
      if(filter && document.activeElement===document.body) {
        const input=document.querySelector(".listTools input");
        input?.focus({preventScroll:true});
        input?.setSelectionRange(filter.selectionStart,filter.selectionEnd);
      }
      return;
    }
    if(keepPosition && request.snapshot===data.snapshot) canvas.scrollTo(x,y);
    else if(!canvas.querySelector(".map")) canvas.scrollTo(0,0);
    if (remember || trail.length || request.op === "graph") canvas.focus({preventScroll:true});
  } catch (error) {
    if (controller !== active || controller.signal.aborted) return;
    if (automatic || !valid()) {
      const delay = Math.min(8000, (graphRetry?.delay || 200) * 2);
      graphRetry = {revision,delay,after:performance.now()+delay};
      renderedRevision = null;
      suspendGraph("Historical · retrying verification. Find a file to change the selection.");
      return;
    }
    reset();
    state(error instanceof TypeError ? "Connection lost. Reopen the local Center session." : error.message, true);
    canvas.append(button("Find current files", () => load(find(), false)));
    canvas.firstChild.focus();
  } finally {
    if (controller === active) {
      pendingRead = null;
      byId("back").disabled = canvas.inert || !trail.length;
      graphActivity?.();
    }
  }
}
function files(data) {
  showCheckout(data);
  byId("query").value = current.query;
  state("Choose a file to explore its local connections.");
  inspector.append(element("h2","Start with a file"),
    element("p","Search by path or purpose. Choose a result to inspect its evidence, or enter a symbol after opening the file."),
    element("h3","Documentation"),
    element("p","Choose Code + docs and follow documentation backlinks to see which specifications reference a source file."),
    element("h3","Communities"),element("p","Open a file or symbol to find connected groups within two hops."));
  for (const file of data.files) {
    const item = button(file.path, () => load(options({kind:"file",file:file.path},data.snapshot)), "result");
    item.append(element("small",[file.classification, file.language,
      file.status === "approved" ? file.file_purpose : ""].filter(Boolean).join(" · ")));
    canvas.append(item);
  }
  if (!data.files.length) canvas.append(element("p","No matching files. Try a shorter query or change the content filter."));
  byId("summary").textContent = data.truncated ? "First 12 results · Narrow the search for more" : data.files.length+(data.files.length===1?" file":" files");
}
function openSlice(anchor, line = 1) {
  load({op:"slice", snapshot:current.snapshot, anchor, line});
}
function label(anchor) {
  return anchor.name || anchor.file.split("/").pop();
}
function inspect(node) {
  current.view.selected=node.entity.key.stable.digest;
  current.view.edge=null;
  const anchor = target(node.entity.selector);
  if (!anchor) {
    inspector.replaceChildren(element("h2",node.entity.selector.kind),element("p","No local source selector"),
      element("pre",JSON.stringify(node.entity.selector,null,2)));
    return;
  }
  inspector.replaceChildren(element("h2",label(anchor)),element("p",anchor.file),
    element("h3","Purpose"),element("p",node.purpose?.purpose || "No approved purpose"),
    button(anchor.name ? "Open declaration" : "Open file", () => openSlice(anchor)),
    button("Explore connections", () => load({...options(anchor,current.snapshot),selection:"both"})),
    button("Find communities", () => load({...options(anchor,current.snapshot),depth:2,communities:true})),
    button("Documentation backlinks", () => load({...options({kind:"file",file:anchor.file},current.snapshot,"inbound","documents"),selection:"both"})));
  if(openMap) inspector.append(button("Map dependencies",()=>openMap(anchor)));
  if(openUsage && anchor.symbol_kind && anchor.signature) {
    const snapshot=current.snapshot, status=element("div","");
    status.setAttribute("role","status");
    inspector.append(button("Check usage in Monitor",()=>openUsage(anchor,snapshot,status)),status);
  }
  const coverage = element("details","");
  coverage.append(element("summary","Coverage and provenance"));
  for (const c of node.coverage || []) {
    coverage.append(element("p",[c.relation?.value || "General",c.state,c.reason,c.reached_limit].filter(Boolean).join(" · ")));
  }
  if (!node.coverage?.length) coverage.append(element("p","Coverage unavailable"));
  inspector.append(coverage);
}
function openFocus(anchor,snapshot){
  load({...options(anchor,snapshot),view:{layout:"focus"}});
}
function focusAction(card,open) {
  card.ondblclick=open;
  card.onkeydown=e=>{
    if(e.key==="Enter" && e.shiftKey){e.preventDefault();card.ondblclick();}
  };
}
function nodeCard(node, focus) {
  if (!node) return element("p","Unresolved target","warn");
  const anchor = target(node.entity.selector);
  if (!anchor) return button(node.entity.selector.kind+" · outside file navigation", () => inspect(node),"node");
  const card = button(label(anchor), () => inspect(node),
    "node"+(node.classification === "documentation" ? " doc" : "")+(focus ? " focus" : ""));
  card.title = anchor.file;
  card.dataset.graphFile=anchor.file;
  if(anchor.name)card.dataset.graphSymbol=anchor.name;
  focusAction(card,()=>openFocus(anchor,current.snapshot));
  card.prepend(element("small",node.classification+" · "+(anchor.symbol_kind || anchor.kind)));
  return card;
}
const stepLabel=row=>row.revisited?"Revisited target":"Hop "+row.depth;
function inspectEdge(row) {
  const r = row.relation;
  current.view.edge=r.key.stable.digest;
  current.view.selected=null;
  inspector.replaceChildren(element("h2",r.kind.value),
    element("p",r.resolution.status+" · "+r.confidence+" confidence"),
    element("p",stepLabel(row)+" · "+row.direction));
  for (const value of [r.resolution.reference, row.document_unresolved_reason, r.resolution.external]) {
    if (value) inspector.append(element("p",typeof value==="string" ? value : JSON.stringify(value),"warn"));
  }
  if (r.resolution.candidates) inspector.append(element("p",r.resolution.candidates+" candidates"));
  for (const o of row.occurrences || []) {
    inspector.append(button(o.file+" · "+o.span.start_line+":"+o.span.start_column, () => openSlice({kind:"file",file:o.file},o.span.start_line)));
  }
  if (row.occurrences_truncated) inspector.append(element("p","More occurrences omitted","warn"));
  const details = element("details","");
  details.append(element("summary","Relation evidence"),element("pre",JSON.stringify(r,null,2)));
  inspector.append(details);
  const evidence = element("details","");
  evidence.append(element("summary","CLI and MCP evidence"));
  if(row.revisited)evidence.append(element("p","The traversal counts repeated paths without expanding them again. The locations above support this link."));
  const a = current.anchor;
  const args = {file:a.file,symbol:a.name,symbol_kind:a.symbol_kind,symbol_parent:a.parent,
    symbol_signature:a.signature,direction:current.direction,content_selection:current.selection,
    relation:current.relation,depth:current.depth,limit:24,occurrence_limit:4,edge_limit:24,
    node_limit:50,visited_limit:50,deadline_ms:2000,output_bytes:262144,include_occurrences:true, cursor:row.pageCursor};
  const entries = Object.entries(args).filter(([,v])=>v!=null);
  const cli = ["atlas","symbols","relations"];
  for (const [k,v] of entries) {
    cli.push("--"+k.replaceAll("_","-"));
    if (v !== true) cli.push(String(v));
  }
  evidence.append(element("p","Use the selected checkout. CLI argument list and atlas_symbol_relations input"),
    element("pre",JSON.stringify(cli,null,2)),element("pre",JSON.stringify({project_path:projectPath,...Object.fromEntries(entries)},null,2)));
  if (row.next_call) evidence.append(element("p","Service next call"),element("pre",JSON.stringify(row.next_call,null,2)));
  inspector.append(evidence);
}
// The service owns membership, convergence and coverage. Keep the same
// checkout and revision when following a member to a detailed graph.
function communities(page) {
  const findings = page.findings.filter(f=>f.community);
  const groups = findings.filter(f=>f.status==="candidate" && f.community.coverage==="complete" &&
    f.community.convergence==="converged" && !f.community.truncated).map(f=>f.community);
  const uncertain = findings.filter(f=>!groups.includes(f.community));
  byId("scope").textContent = "Generation "+page.generation+" · Purpose revision "+page.authored_purpose_revision;
  byId("summary").textContent = groups.length+(groups.length===1?" candidate group":" candidate groups")+" on this page";
  inspector.append(element("h2","Communities"),
    element("p","Candidate groups computed from this two-hop neighborhood. Choose a member to inspect its connections."),
    element("p","Starting point · "+(current.anchor.name || current.anchor.file)));
  state(page.truncated ? "Partial analysis · "+(page.reached_limits.join(", ") || "More evidence available") :
    "Verified neighborhood · "+current.anchor.file,page.truncated);
  for (const finding of uncertain) {
    canvas.append(element("p","Membership unavailable · "+finding.summary,"warn"));
  }
  if (!findings.length) canvas.append(element("p","No community evidence on this page. Try another starting point."));
  for (const [i,group] of groups.entries()) {
    canvas.append(element("h3","Community "+(i+1)),
      element("p",[group.coverage,group.convergence,group.truncated?"truncated":"",group.evidence.length+(group.evidence.length===1?" link":" links")].filter(Boolean).join(" · ")));
    for (const {node} of group.members) {
      const a = target(node.entity.selector);
      if (!a) {
        canvas.append(element("p","No local selector for "+node.entity.selector.kind));
        continue;
      }
      const member = button(a.file+(a.name?" · "+a.name:""),()=>load(options(a,current.snapshot)),"result");
      member.append(element("small",node.purpose?.purpose || a.symbol_kind || node.classification));
      canvas.append(member);
    }
  }
  if (page.continuation) {
    byId("more").hidden = false;
    byId("more").onclick = () => load({...current,cursor:page.continuation});
  }
}
function graph(page) {
  byId("direction").value = current.direction;
  byId("depth").value = current.depth;
  byId("relation").value = current.relation || "";
  byId("symbol").value = current.anchor.name || "";
  byId("scope").textContent = "Generation "+page.generation+" · Purpose revision "+page.authored_purpose_revision;
  state(current.anchor.file+" · "+(current.anchor.name || "File")+" · Verified snapshot");
  const view=current.view??={};
  const toolbar=byId("networkTools");
  const asList=!!view.list && page.rows.length>0;
  function redraw(){
    drawing?.disconnect();
    drawing=null;
    canvas.replaceChildren();
    byId("preview").textContent="";
    graph(page);
    graphActivity?.();
    canvas.focus({preventScroll:true});
  }
  toolbar.replaceChildren();
  toolbar.hidden=false;
  if(!asList)toolbar.append(chooser("Layout",[["dependencies","Dependencies"],["focus","Focus"]],view.layout||"dependencies",value=>{
    view.layout=value;
    redraw();
  }));
  const selected=page.rows.find(row=>row.relation.key.stable.digest===view.edge);
  if(selected)inspectEdge(selected);
  else inspect(page.rows.flatMap(row=>[row.source,row.target]).find(node=>node?.entity.key.stable.digest===view.selected)||page.anchor);
  byId("list").hidden = !page.rows.length;
  byId("list").textContent = asList ? "Graph view" : "List view";
  byId("list").onclick = () => { view.list=!asList;redraw(); };
  const radial=view.layout==="focus";
  byId("options").hidden=radial && !asList && !view.filters;
  if(radial && !asList){
    const scope=["direction","selection","relation","depth"].map(id=>byId(id).selectedOptions[0].text);
    const filters=button("Filters · "+scope.join(" · "),()=>{
      view.filters=byId("options").hidden;
      byId("options").hidden=!view.filters;
      filters.setAttribute("aria-expanded",String(view.filters));
    },"");
    filters.setAttribute("aria-expanded",String(!!view.filters));
    filters.setAttribute("aria-controls","options");
    toolbar.append(filters);
  }
  if(!asList && !radial)toolbar.append(arrowChooser(redraw));
  const legend = !asList && (page.rows.length||radial) ? neighborhood(page) : null;
  if(asList) {
    const endpoint=node=>{
      const a=node && target(node.entity.selector);
      return a?[a.file,a.name].join(" ").trim():node?.entity.selector.kind || "";
    };
    drawList(toolbar,view,page.rows.map(row=>{
      const {kind,resolution}=row.relation;
      return {from:endpoint(row.source),to:endpoint(row.target) || String(resolution.reference || ""),
        kind:kind.value,status:resolution.status,draw:()=>{
          const connection=element("div","","row");
          const link=button(kind.value+" →",()=>inspectEdge(row),kind.value==="documents"?"edge bridge":"edge");
          link.append(element("small",stepLabel(row)+" · "+resolution.status));
          connection.append(nodeCard(row.source,row.depth===1 && current.direction==="outbound"),
            link,nodeCard(row.target,row.depth===1 && current.direction==="inbound"));
          return connection;
        }};
    }));
  }
  if (!page.rows.length && !radial) {
    canvas.append(nodeCard(page.anchor,true),element("p",page.truncated ? "No matches on this page. The search is incomplete." :
      "No matching edges returned. Check coverage in the inspector."));
  }
  const count=legend || page.returned+(page.returned===1 ? " edge" : " edges");
  const limits=page.reached_limits || [];
  byId("summary").textContent = [count,page.truncated ? "Partial results" : "End of traversal",
    ...(limits.length ? ["Limit reached on "+limits.join(", ").replaceAll("_"," ")] : [])].join(" · ");
  if (page.continuation) {
    byId("more").hidden = false;
    byId("more").onclick = () => load({...current,cursor:page.continuation});
  }
}
byId("search").onsubmit = e => { e.preventDefault(); load(find()); };
byId("selection").onchange = () => load(current?.op==="network" ? networkRequest() : find());
byId("presets").onclick=graphPresets;
byId("network").onclick = () => load(networkRequest());
byId("options").onsubmit = e => {
  e.preventDefault();
  const name = byId("symbol").value.trim(), file = current.anchor.file;
  const anchor = name ? (name === current.anchor.name ? current.anchor : {kind:"symbol",file,name}) : {kind:"file",file};
  load({...options(anchor,current.snapshot,byId("direction").value,byId("relation").value || null),depth:Number(byId("depth").value),
    view:{layout:current.view.layout,list:current.view.list}});
};
byId("back").onclick = () => { if (trail.length) load(trail.pop(),false); };
byId("refresh").onclick = () => load(graphContext && current?.op==="graph" && graphContext()!==current.snapshot ? {...current,snapshot:graphContext(),cursor:undefined} : current || find(),false);
if (!token) state("Open the full session link printed by atlas center.",true);

// Keep a single card for each stable graph identity. Draw connectors after layout
// so long paths, font scaling and narrower windows cannot displace their ends.
function neighborhood(page) {
  const panel = element("div","","map");
  const svg = document.createElementNS("http://www.w3.org/2000/svg","svg");
  svg.setAttribute("aria-hidden","true");
  panel.append(svg);
  const nodes = new Map(), links = [];
  const key = node => node.entity.key.stable.digest;
  function add(node, level, row) {
    const id = node ? key(node) : row.relation.key.stable.digest;
    if (!nodes.has(id)) {
      const card = node ? nodeCard(node,level===0) :
        button(row.relation.resolution.reference || row.relation.resolution.status,()=>inspectEdge(row),"node warn");
      nodes.set(id,{id,card,level,status:node?null:row.relation.resolution.status});
    }
    return nodes.get(id);
  }
  add(page.anchor,0);
  const inbound = page.direction==="inbound";
  for (const row of page.rows) {
    const from = add(row.source,inbound ? row.depth : Math.max(1,row.depth-1),row);
    const to = add(row.target,inbound ? Math.max(1,row.depth-1) : row.depth,row);
    const type = row.relation.kind.value;
    if(row.relation.resolution.status==="external")to.status="external";
    const reverse=inbound?from.level<to.level:from.level>to.level;
    const edge = button(type+(reverse?" ←":" →"),()=>inspectEdge(row),type==="documents" ? "edge bridge" : "edge");
    edge.append(element("small",row.relation.resolution.status));
    links.push({from,to,edge,reverse,id:row.relation.key.stable.digest,resolution:row.relation.resolution.status});
  }
  if(current.view.layout==="focus"){
    drawing=drawFocus([...nodes.values()],links,current.view,byId("networkTools"));
    return null;
  }
  const maxLevel = Math.max(1,...Array.from(nodes.values(),n=>n.level));
  const anchor=nodes.get(key(page.anchor));
  const kind=page.rows[0].relation.kind.value;
  // Share the verb only for direct, distinct connections. Each unresolved
  // reference keeps its identity, status and individual evidence.
  const compact=links.length>=4 && maxLevel===1 && nodes.size===links.length+1 &&
    page.rows.every(row=>row.relation.kind.value===kind) &&
    links.every(link=>(inbound?link.to:link.from)===anchor);
  const caption=compact ? "" : "Select a node or connection for evidence. Dashed links reference documentation.";
  panel.classList.toggle("fan",compact);
  const columns = [];
  for (let i=0;i<=maxLevel*2;i++) {
    const col = element("div","",i%2 ? "links" : "nodes");
    columns.push(col);
    if (inbound) panel.insertBefore(col, panel.firstElementChild.nextSibling);
    else panel.append(col);
  }
  function preview(item, related) {
    const show = () => {
      byId("preview").textContent = item.classList.contains("edge") ? item.title || item.innerText :
        (item.title || item.innerText)+" · "+related.length+" visible "+(related.length===1 ? "connection" : "connections");
      panel.classList.add("previewing");
      const highlighted = new Set(related.flatMap(l=>[l.from.card,l.to.card,l.edge]));
      for (const card of panel.querySelectorAll("button")) card.classList.toggle("related",highlighted.has(card));
      for (const link of links) link.path?.classList.toggle("selected",related.includes(link));
    };
    item.onfocus = item.onmouseenter = show;
  }
  for (const node of nodes.values()) {
    columns[node.level*2].append(node.card);
    preview(node.card,links.filter(l=>l.from===node || l.to===node));
  }
  for (const link of links) {
    const level = Math.max(link.from.level,link.to.level,1);
    (columns[level*2-1] || columns[0]).append(link.edge);
    if(arrowMode==="off")link.edge.firstChild.textContent=link.edge.firstChild.textContent.slice(0,-2);
    if(compact) {
      const title=card=>card.lastChild.textContent;
      link.edge.title=title(link.from.card)+" "+kind+" "+title(link.to.card);
      if(link.resolution!=="resolved") {
        link.edge.title+=" · "+link.resolution;
        (inbound?link.from:link.to).card.prepend(element("small",link.resolution,"warn"));
      }
      link.edge.setAttribute("aria-label",link.edge.title);
      link.edge.textContent=arrowMode==="off"?"•":"→";
    }
    preview(link.edge,[link]);
  }
  function clearPreview() {
    panel.classList.remove("previewing");
    for (const card of panel.querySelectorAll(".related")) card.classList.remove("related");
    for (const link of links) link.path?.classList.remove("selected");
    byId("preview").textContent = caption;
  }
  panel.onmouseleave = () => {
    if (panel.contains(document.activeElement)) document.activeElement.onfocus?.();
    else clearPreview();
  };
  panel.onfocusout = clearPreview;
  canvas.append(panel);
  function draw() {
    const base=panel.getBoundingClientRect();
    svg.replaceChildren();
    if(compact) {
      const centers=links.map(link=>{
        const card=inbound?link.from.card:link.to.card;
        return card.offsetTop+card.offsetHeight/2;
      });
      links.forEach((link,i)=>{link.edge.style.top=centers[i]+"px";});
    }
    for (const link of links) {
      const a=link.from.card.getBoundingClientRect(), b=link.to.card.getBoundingClientRect();
      const mid=link.edge.getBoundingClientRect();
      const path=document.createElementNS(svg.namespaceURI,"path");
      const x=mid.left+mid.width/2-base.left, y=mid.top+mid.height/2-base.top;
      const sign=link.reverse?-1:1;
      const start=(link.reverse?a.left:a.right)-base.left, end=(link.reverse?b.right:b.left)-base.left;
      const sy=a.top+a.height/2-base.top, ey=b.top+b.height/2-base.top;
      if (compact) {
        const stem=inbound ? (x+end)/2 : (start+x)/2;
        path.setAttribute("d",`M${start} ${sy} H${stem} V${ey} H${end}`);
      } else {
        path.setAttribute("d","M"+start+" "+sy+" C"+(start+sign*32)+" "+sy+" "+(x-sign*40)+" "+y+" "+x+" "+y+
          " S"+(end-sign*32)+" "+ey+" "+end+" "+ey+(arrowMode==="off"?"":link.reverse?" m7 -4 l-7 4 7 4":" m-7 -4 l7 4 -7 4"));
      }
      if (link.edge.classList.contains("bridge")) path.classList.add("document");
      svg.append(path);
      link.path=path;
    }
  }
  drawing = new ResizeObserver(draw);
  drawing.observe(panel);
  draw();
  // Scroll the result viewport only. Automatic refresh restores the reader's
  // position, and subsequent redraws just reconnect the edges.
  const frame=canvas.getBoundingClientRect(), selected=anchor.card.getBoundingClientRect();
  canvas.scrollBy(selected.left-frame.left+(selected.width-canvas.clientWidth)/2,
    selected.top-frame.top+(selected.height-canvas.clientHeight)/2);
  byId("preview").textContent=caption;
  if (!compact) return null;
  const resolved=links.filter(link=>link.resolution==="resolved").length;
  return kind[0].toUpperCase()+kind.slice(1)+" · "+resolved+" of "+links.length+" resolved";
}

function showCheckout(data) {
  projectPath = data.project_path;
  byId("checkout").textContent = (data.checkout || "Checkout")+" · "+data.project.slice(0,12);
  byId("checkout").title = data.project;
}
