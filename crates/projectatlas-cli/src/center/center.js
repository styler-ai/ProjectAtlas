"use strict";
const byId = id => document.getElementById(id);
const canvas = byId("canvas"), inspector = byId("inspector");
const embedded=document.documentElement.hasAttribute("data-embedded");
const token = embedded?"":location.hash.slice(1);
if(!embedded)history.replaceState(null, "", "/");
const trail = [];
let slot = 0, renderedRevision, sourceRevision;
let openMap, graphContext, graphRetry, pendingRead, networkCamera;
function networkRequest(){
  return {op:"network",snapshot:graphContext?.() || historyRevision,selection:byId("selection").value};
}
let historyRevision, projectPath, current, active, asList = false, drawing;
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
  for (const item of [canvas,inspector,byId("options"),byId("more"),byId("list")]) item.inert = true;
  byId("back").disabled = true;
  byId("networkTools").inert=true;
  byId("network").hidden=true;
  state(reason,true);
}
function cancelRead() {
  active?.abort();
  pendingRead = null;
}
function reset() {
  for (const item of [canvas,inspector,byId("options"),byId("more"),byId("list")]) item.inert = false;
  drawing?.disconnect();
  const bar=byId("networkTools");
  bar.inert=false;
  bar.replaceChildren();
  bar.hidden=byId("network").hidden=true;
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
    const response = await fetch("/api", {
      method:"POST", headers:{"Content-Type":"application/json", Authorization:"Bearer "+token},
      body:JSON.stringify({...request,slot}), signal:controller.signal, cache:"no-store"
    });
    if (!response.ok) {
      const error = new Error(await response.text());
      if (!automatic && response.status===409 && controller===active && !controller.signal.aborted && valid()) {
        trail.length = 0;
        historyRevision = current = null;
      }
      throw error;
    }
    const data = await response.json();
    if (controller !== active || controller.signal.aborted) return;
    if (!valid() || graphContext && data.snapshot!==revision) {
      renderedRevision = null;
      suspendGraph("Historical · publication changed during the read");
      return;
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
    if (data.network) {
      showCheckout(data);
      networkCamera ??= {};
      drawing=drawNetwork(data.network,networkCamera,{
        open:file=>{
          if(inspector.hidden)byId("toggleDetails").click();
          load(options({kind:"file",file},data.snapshot));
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
  const coverage = element("details","");
  coverage.append(element("summary","Coverage and provenance"));
  for (const c of node.coverage || []) {
    coverage.append(element("p",[c.relation?.value || "General",c.state,c.reason,c.reached_limit].filter(Boolean).join(" · ")));
  }
  if (!node.coverage?.length) coverage.append(element("p","Coverage unavailable"));
  inspector.append(coverage);
}
function nodeCard(node, focus) {
  if (!node) return element("p","Unresolved target","warn");
  const anchor = target(node.entity.selector);
  if (!anchor) return button(node.entity.selector.kind+" · outside file navigation", () => inspect(node),"node");
  const card = button(label(anchor), () => inspect(node),
    "node"+(node.classification === "documentation" ? " doc" : "")+(focus ? " focus" : ""));
  card.title = anchor.file;
  card.prepend(element("small",node.classification+" · "+(anchor.symbol_kind || anchor.kind)));
  return card;
}
function inspectEdge(row) {
  const r = row.relation;
  inspector.replaceChildren(element("h2",r.kind.value),
    element("p",r.resolution.status+" · "+r.confidence+" confidence"),
    element("p","Hop "+row.depth+" · "+row.direction));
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
  const a = current.anchor;
  const args = {file:a.file,symbol:a.name,symbol_kind:a.symbol_kind,symbol_parent:a.parent,
    symbol_signature:a.signature,direction:current.direction,content_selection:current.selection,
    relation:current.relation,depth:current.depth,limit:24,occurrence_limit:4,edge_limit:24,
    node_limit:50,visited_limit:50,deadline_ms:2000,output_bytes:262144,include_occurrences:true, cursor:current.cursor};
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
  byId("options").hidden = false;
  byId("direction").value = current.direction;
  byId("depth").value = current.depth;
  byId("relation").value = current.relation || "";
  byId("symbol").value = current.anchor.name || "";
  byId("scope").textContent = "Generation "+page.generation+" · Purpose revision "+page.authored_purpose_revision;
  state(current.anchor.file+" · "+(current.anchor.name || "File")+" · Verified snapshot");
  inspect(page.anchor);
  byId("list").hidden = !page.rows.length;
  byId("list").textContent = asList ? "Graph view" : "List view";
  byId("list").onclick = () => {
    asList = !asList;
    drawing?.disconnect();
    canvas.replaceChildren();
    graph(page);
    canvas.focus();
  };
  const legend = page.rows.length && !asList ? neighborhood(page) : null;
  if (asList) for (const row of page.rows) {
    const connection = element("div","","row");
    const isDoc = row.relation.kind.value === "documents";
    const link = button(row.relation.kind.value+" →", () => inspectEdge(row), isDoc ? "edge bridge" : "edge");
    link.append(element("small","Hop "+row.depth+" · "+row.relation.resolution.status));
    connection.append(nodeCard(row.source,row.depth===1 && current.direction==="outbound"),
      link,nodeCard(row.target,row.depth===1 && current.direction==="inbound"));
    canvas.append(connection);
  }
  if (!page.rows.length) {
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
byId("network").onclick = () => load(networkRequest());
byId("options").onsubmit = e => {
  e.preventDefault();
  const name = byId("symbol").value.trim(), file = current.anchor.file;
  const anchor = name ? (name === current.anchor.name ? current.anchor : {kind:"symbol",file,name}) : {kind:"file",file};
  load({...options(anchor,current.snapshot,byId("direction").value,byId("relation").value || null),depth:Number(byId("depth").value)});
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
      nodes.set(id,{id,card,level});
    }
    return nodes.get(id);
  }
  add(page.anchor,0);
  const inbound = page.direction==="inbound";
  for (const row of page.rows) {
    const from = add(row.source,inbound ? row.depth : 1,row);
    const to = add(row.target,inbound ? 1 : row.depth,row);
    const type = row.relation.kind.value;
    const edge = button(type+" →",()=>inspectEdge(row),type==="documents" ? "edge bridge" : "edge");
    edge.append(element("small",row.relation.resolution.status));
    links.push({from,to,edge,resolution:row.relation.resolution.status});
  }
  const maxLevel = Math.max(...Array.from(nodes.values(),n=>n.level));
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
    if(compact) {
      const title=card=>card.lastChild.textContent;
      link.edge.title=title(link.from.card)+" "+kind+" "+title(link.to.card);
      if(link.resolution!=="resolved") {
        link.edge.title+=" · "+link.resolution;
        (inbound?link.from:link.to).card.prepend(element("small",link.resolution,"warn"));
      }
      link.edge.setAttribute("aria-label",link.edge.title);
      link.edge.textContent="→";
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
      const start=a.right-base.left, end=b.left-base.left;
      const sy=a.top+a.height/2-base.top, ey=b.top+b.height/2-base.top;
      if (compact) {
        const stem=inbound ? (x+end)/2 : (start+x)/2;
        path.setAttribute("d",`M${start} ${sy} H${stem} V${ey} H${end}`);
      } else {
        path.setAttribute("d","M"+start+" "+sy+" C"+(start+32)+" "+sy+" "+(x-40)+" "+y+" "+x+" "+y+
          " S"+(end-32)+" "+ey+" "+end+" "+ey+" m-7 -4 l7 4 -7 4");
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
