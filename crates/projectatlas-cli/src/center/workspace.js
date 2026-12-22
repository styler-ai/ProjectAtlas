"use strict";
if (token || embedded) {
  const nav = document.querySelector("nav"), picker = byId("worktrees");
  const surface = byId("surface"), details = byId("details"), tools = byId("tools");
  const pages = ["Overview","Architecture","Code & Docs Graph","Token Savings"];
  let page = 0, scopes = [], initialized = false, focus, agent, ticket = 0, change = 0;
  let following=false, expiry, pollController, detailController, stack = [], viewId, viewKey;
  let backoff=0, pollTimer, tokenTimer, resumeTokens, pendingAgent, lastRepositorySync;
  let sharedSelection, refreshDirection;
  const rail=element("section","","lanes");
  const positions = new Map();
  const here = () => scopes[slot];
  const live = () => here()?.status === "Current" && performance.now()<here().until;
  const put = (parent, title, text) => parent.append(element("h3",title),element("p",text));
  const short = s => s?.slice(0,10) || "—";
  const api = async (input, control, checkout = slot) => {
    if(embedded) throw Error("Local operation unavailable");
    const response = await fetch("/api", {method:"POST", cache:"no-store",
      headers:{"Content-Type":"application/json",Authorization:"Bearer "+token},
      body:JSON.stringify({...input,slot:checkout}),signal:control.signal});
    if (!response.ok) throw Object.assign(Error("Unavailable"),{status:response.status});
    return response.json();
  };
  // Resize the existing pane. Rebuilding the view would lose manual pan,
  // keyboard focus and the selected evidence during a live update.
  const toggle=byId("toggleDetails");
  function expandDetails(expanded) {
    const panel=page===2 ? inspector : details;
    panel.hidden=!expanded;
    if(page===0 && expanded) progress?.resume();
    toggle.setAttribute("aria-controls",panel.id);
    toggle.setAttribute("aria-expanded",String(expanded));
    toggle.textContent=expanded?"Hide details":"Show details";
  }
  toggle.onclick=()=>expandDetails(toggle.getAttribute("aria-expanded")!=="true");
  // Only deliberate selection reopens a collapsed panel. A passive refresh
  // can restore the same selection without a click.
  for(const container of [surface,canvas,rail]) container.addEventListener("click",event=>{
    if(event.target.closest("button:is(.agentRow,.lane,[data-key],.dependency,.node,.edge,.result,.metric)"))
      expandDetails(true);
  },true);
  let cameraObserver, finder, drag;
  // The surface outlives the viewport when a live report redraws the same view.
  function stopDrag() {
    if(!drag) return;
    if(surface.hasPointerCapture(drag.id)) surface.releasePointerCapture(drag.id);
    drag=null;
    byId("viewport")?.classList.remove("dragging");
  }
  surface.onlostpointercapture=e=>{if(e.pointerId===drag?.id) stopDrag();};
  function remember() {
    cameraObserver?.disconnect();
    surface.onpointermove=null;
    const pane = byId("viewport");
    if (pane && viewKey && pane.classList.contains("overview")) positions.set(viewKey,"overview");
    else if (pane && viewKey && !pane.classList.contains("manual")) positions.delete(viewKey);
    else if (pane && viewKey) {
      // Scroll offsets refer to the margins at the time of the last gesture.
      // A fresh pane may have different gutters or a different toolbar height.
      const {zoom,margin}=pane.firstChild.style;
      positions.set(viewKey,{left:pane.scrollLeft,top:pane.scrollTop,scale:Number(zoom || 1),margin});
    }
    if (positions.size>64) positions.delete(positions.keys().next().value);
  }
  function changeScope(next) {
    if (next===slot) return;
    sharedSelection?.stop();
    remember();
    change++;
    clearProjection();
    pollController?.abort();
    cancelRead();
    trail.length = 0;
    current = projectPath = renderedRevision = historyRevision = sourceRevision = graphRetry = null;
    reset();
    byId("source").close();
    byId("query").value = "";
    byId("checkout").textContent = "";
    slot = next;
    picker.selectedIndex = slot;
    health();
    viewId = agent = pendingAgent = focus = viewKey = null;
    following=false;
    stack = [];
  }
  // A slice belongs to one inspector, even within the same graph snapshot.
  let inspection, resumeInspection;
  // Only deliberate input supersedes a paused reading position. Replacing
  // the panel can itself fire scroll events.
  for(const event of ["pointerdown","wheel","keydown"]) {
    document.addEventListener(event,()=>{resumeInspection=null;},{capture:true,passive:true});
  }
  function changeInspection(key) {
    if(inspection===key) return;
    if(inspection) {
      cancelRead();
      byId("source").close();
    }
    inspection=key;
    details.scrollTop=0;
  }
  function rememberInspection() {
    if(!inspection || details.hidden) return;
    const key=inspection, width=details.clientWidth, offset=details.scrollTop;
    const field=details.contains(document.activeElement)?document.activeElement.cloneNode(true):null;
    const bounds=details.getBoundingClientRect();
    const readingPage=bounds.top<innerHeight && bounds.bottom>0 && details.scrollHeight===details.clientHeight;
    return ()=>{
      if(key!==inspection || details.hidden || details.clientWidth!==width) return;
      if(field && document.activeElement===document.body) {
        const matches=[...details.querySelectorAll("button,a,summary")].filter(el=>
          field.value ? el.value===field.value : el.isEqualNode(field));
        if(matches.length===1)matches[0].focus({preventScroll:true});
      }
      details.scrollTop=offset;
      if(readingPage)window.scrollBy(0,details.getBoundingClientRect().top-bounds.top);
    };
  }
  async function show(next,refresh=false) {
    remember();
    const changingPage=page!==next;
    page = next;
    // Pause on a source hint. The existing grant can resume only for the same
    // model and selection within its visibility lease. Never renew while paused.
    if(page!==1 || dependency || (!live() && here()?.status!=="Reconciling")) sharedSelection?.stop();
    if(changingPage) expandDetails(true);
    if(progress && (next!==0 || agent!==progress.agent || document.hidden)){progress.stop();progress=undefined;}
    if(next!==0 || agent!==handoffKey) handoffKey=undefined;
    if(!handoffKey || document.hidden) stopHandoff();
    else if(!live()) {
      if(here()?.status==="Reconciling") publication?.pause();
      else stopHandoff();
    }
    if(next!==1) clearProjection();
    if(finder && (next!==1 || dependency || finder.view!==viewId || finder.slot!==slot || finder.digest!==(here()?.extra?.catalog || here()?.catalog)?.digest)) finder.dialog.close();
    clearTimeout(tokenTimer);
    resumeTokens=undefined;
    // A passive agent update does not supersede a requested source slice.
    // User navigation and loss of the exact snapshot still cancel it.
    if(!refresh || !live() || pendingRevision!==here().revision) cancelRead();
    detailController?.abort();
    ticket++;
    byId("graphShell").hidden = page!==2;
    byId("desk").hidden = page===2;
    document.title = pages[page]+" · ProjectAtlas";
    byId("pageTitle").textContent = page ? pages[page] : "Agent overview";
    nav.querySelectorAll(".tab").forEach((b,i)=>b.setAttribute("aria-current",String(i===page)));
    const restore=refresh && page===1 ? resumeInspection ?? rememberInspection() : null;
    surface.replaceChildren();
    details.replaceChildren();
    tools.replaceChildren();
    rail.hidden=page!==1;
    if (page===0) overview();
    if (page===1) architecture();
    if(page!==1 || !byId("viewport"))changeInspection(null);
    // A heartbeat can briefly report Reconciling between two identical
    // publications. Keep only the reading position until verification returns.
    resumeInspection=here()?.status==="Reconciling" && !document.hidden ? restore : null;
    if(!resumeInspection)restore?.();
    if (page<2) updateActivityTimes();
    if (drag && (!refresh || viewKey!==drag.key || !byId("viewport"))) stopDrag();
    sharedSelection?.reconcile();
    if (page===2) {
      if (live()) await load(currentRequest(),false);
      else reconcileGraph();
    }
    if (page===3) tokens(false);
  }
  // Continuations are valid on one exact publication. Keep the anchor and
  // filters, never replay a cursor against a newer publication.
  function currentRequest() {
    if (!current) return find();
    if (current.op!=="graph" || !live() || current.snapshot===here().revision) return current;
    return {...current,snapshot:here().revision,cursor:undefined};
  }
  function reconcileGraph() {
    const revision = here().revision;
    if (byId("source").open && (!live() || sourceRevision!==revision)) byId("source").close();
    if (loadingGraph && (!live() || pendingRevision!==revision)) cancelRead();
    if (page!==2) return;
    if (!live()) {
      suspendGraph("Historical · waiting for checkout verification");
      renderedRevision = null;
    } else if (!loadingGraph && renderedRevision!==revision) {
      if (graphRetry?.revision===revision && performance.now()<graphRetry.after) return;
      trail.length = 0;
      load(currentRequest(),false,true);
    }
  }
  function setup() {
    initialized = true;
    openMap = mapSource;
    graphContext = () => live() ? here().revision : null;
    document.body.classList.add("center");
    nav.hidden = byId("bar").hidden = false;
    pages.forEach((name,i)=>{const b=button(name,()=>show(i),"tab");b.setAttribute("aria-label",name);nav.append(b);});
    nav.append(rail);
    scopes.forEach(s=>picker.append(element("option",s.alias)));
    picker.onchange = () => {changeScope(picker.selectedIndex); show(page);};
    show(0);
  }
  // Preserve the text node across unchanged heartbeats, especially for live regions.
  function updateLabel(field,text) {
    if(field.textContent!==text) field.textContent=text;
  }
  function updateActivityTimes() {
    const now=performance.now();
    for(const field of document.querySelectorAll("time[data-at]")) {
      const age=Math.max(0,Math.floor((now-Number(field.dataset.at))/1000));
      updateLabel(field,age<15 || !field.closest(".lane") ? age+"s ago" :
        age<60 ? "≥"+Math.floor(age/15)*15+"s ago" : Math.floor(age/60)+"m ago");
    }
  }
  function recoveryHint(s) {
    switch(s.status) {
      case "Refresh required": {
        const cause={policy_drift:"Index rules changed.",paths_changed:"The file list changed.",
          dependency_closure_limit:"The edit affects too many dependencies for a small update."};
        return (cause[s.reason] || "Saved files changed.")+" Run "+
          (s.scope==="full"?"atlas scan":"atlas watch --once")+" in this checkout.";
      }
      case "Checkout changed": return "Reopen the Center from the intended checkout.";
      case "Verification unavailable": return "Check atlas root verify and atlas watch-status in this checkout.";
      case "Disconnected": return "Reconnect to the local Center or run atlas center again.";
      default: return "Checking the latest files. If this continues, run atlas watch-status in this checkout.";
    }
  }
  function health() {
    const s=here(), current=live(), message=s.status+" · "+short(s.revision)+(!current && s.revision?" · Historical":"");
    const text=byId("healthText"), action=byId("recovery"), help=byId("recoveryHelp");
    text.hidden=!current;
    action.hidden=current;
    updateLabel(text,current?message:"");
    updateLabel(action,current?"":message);
    if(!current) updateLabel(help,recoveryHint(s));
    else if(help.matches(":popover-open")) help.hidePopover();
    byId("health").classList.toggle("warn",!current);
    refreshDirection?.();
  }
  function expire() {
    let expired = false;
    for (const s of scopes) {
      if (s.status==="Current" && performance.now()>=s.until) {
        s.status="Disconnected";
        expired=true;
      }
    }
    if (expired) {health(); reconcileGraph(); if (page<2) show(page,true);}
  }
  // Stage oversized deltas by checkout. Never attach a partial agent list
  // to a current diagram, even if a different tab advances the assignment.
  async function completeWorkspace(result,control) {
    for(const [i,row] of result.checkouts.entries()) {
      if(!row.pages) continue;
      const {id,activityId,pages,includeAssignments}=row;
      try {
        if(!Number.isInteger(pages) || pages<1 || pages>4) throw Error("Page limit");
        // Bound each checkout independently, retaining time for other
        // checkouts and the last verification under the outer deadline.
        const budget={signal:AbortSignal.any([control.signal,AbortSignal.timeout(320)])};
        for(let page=0;page<pages;page++) {
          const part=await api({op:"workspacePage",id,activityId,page,includeAssignments,diagram:row.diagram},budget,i);
          if(part.page!==page || part.id!==id || part.activityId!==activityId) throw Error("Workspace changed");
          if(!page) row.activity=part.activity;
          if(includeAssignments) {
            if(!page) row.assignments=part.assignments;
            else row.assignments.rows.push(...part.assignments.rows);
          }
        }
      } catch {
        result.checkouts[i]={alias:row.alias,status:"Reconciling"};
      }
    }
    // A later checkout may have delayed a fully staged earlier one. Require
    // the same tokens in one final immediate read before exposing any row.
    const known=result.checkouts.map(s=>({id:s.id,catalog:s.model,activityId:s.activityId}));
    const latest=await api({op:"workspace",known},control);
    for(const [i,row] of result.checkouts.entries()) {
      if(row.status!=="Current") continue;
      const verified=latest.checkouts[i];
      if(verified?.status!=="Current" || verified.id!==row.id || verified.activityId!==row.activityId) {
        result.checkouts[i]={alias:row.alias,status:"Reconciling"};
      }
    }
  }
  const nextBackoff=()=>Math.min(800,backoff?backoff*2:80);
  async function poll() {
    if(document.hidden || pollController) return;
    const started = performance.now(), generation = change, control = pollController = new AbortController();
    const timeout = setTimeout(()=>control.abort(),1850);
    let repeat = true, delay = 100;
    try {
      const known = scopes.map(s=>({status:s.status,id:s.id,catalog:s.catalogId,activityId:s.activityId,diagram:s.extra?.catalog?.digest}));
      // Reserve time for the response and expire independently of the connection.
      const untilCurrent=scopes.filter(s=>s.status==="Current").map(s=>s.until-started-300);
      const waitMs=scopes.length ? Math.max(0,Math.floor(Math.min(1600,...untilCurrent))) : 0;
      const result = await api({op:"workspace",known,waitMs},control);
      // Subtract only the server's measured wait, never transport or rendering time.
      const sampled=started+Math.min(result.heldMs||0,waitMs,performance.now()-started);
      if (generation!==change) return;
      if (result.graphOnly) {repeat=false; document.removeEventListener("visibilitychange",visibility); load(find(),false); return;}
      if(result.checkouts.some(row=>row.pages)) {
        let invalidated=false;
        for(const [i,row] of result.checkouts.entries()) {
          const old=scopes[i];
          if(old?.status==="Current" && (row.status!=="Current" || old.id!==row.id || old.activityId!==row.activityId)) {
            old.status="Reconciling";
            invalidated=true;
          }
        }
        if(invalidated) {health();reconcileGraph();if(page<2) show(page,true);}
        await completeWorkspace(result,control);
        if(generation!==change) return;
      }
      let redraw = false;
      scopes = result.checkouts.map((data,i)=>{
        const old = scopes[i] || {};
        const s = {...old,...data,reason:data.reason,scope:data.scope,diagram:data.diagram,until:sampled+2000-(data.age||0)};
        if (data.catalog) {
          s.catalogId = data.model;
          if(data.catalog.hasProposals && !old.catalog?.hasProposals && !old.extra) s.extra={trail:[null]};
        }
        if(data.status==="Current" && old.extra?.catalog && data.diagram!==old.extra.catalog.digest) {
          s.extra={trail:old.extra.trail};
          redraw=true;
        }
        if(data.activity) for(const event of s.activity) event.at=sampled-event.age*1000;
        if (s.status==="Current" && s.until<=performance.now()) s.status="Disconnected";
        if (s.status!==old.status || s.reason!==old.reason || s.scope!==old.scope ||
            s.id!==old.id || s.activityId!==old.activityId || data.catalog) redraw=true;
        return s;
      });
      // Two sockets can wait for a publication. Additional tabs or old hosts
      // may reply immediately even when nothing has changed.
      if(scopes.some(s=>s.status!=="Current")) {
        backoff=redraw || result.heldMs>=80 ? 0 : nextBackoff();
        delay=backoff || 20;
      } else {
        backoff=0;
        if(redraw) delay=10;
      }
      if (!initialized) setup();
      else if (redraw && page<2) show(page,true);
      else if (page<2) updateActivityTimes();
      health();
      reconcileGraph();
      clearTimeout(expiry);
      const until = Math.min(...scopes.filter(s=>s.status==="Current").map(s=>s.until));
      if (Number.isFinite(until)) expiry=setTimeout(expire,Math.max(1,Math.ceil(until-performance.now())));
    } catch {
      if(generation!==change) return;
      delay=backoff=nextBackoff();
      if (!initialized) state("Waiting for the local Center. Reopen the session link if it expired.",true);
      if (initialized) {
        for (const s of scopes) {s.until=0; delete s.id; delete s.catalogId;}
        expire();
      }
    } finally {
      clearTimeout(timeout);
      pollController=undefined;
      if (repeat && !document.hidden) pollTimer=setTimeout(poll,delay);
    }
  }
  async function detail(input, destination, render, retry=false) {
    detailController?.abort();
    const id=++ticket, control=detailController=new AbortController();
    destination.replaceChildren(element("p","Reading checkout…"));
    try {
      const result=await api(input,control);
      if (ticket===id) {destination.replaceChildren(); render(result);}
    } catch {
      if(ticket!==id) return;
      if(retry) {
        // An observer can briefly be reconciling. Never retry a write or retarget this read.
        await new Promise(resolve=>setTimeout(resolve,150));
        if(ticket!==id || !destination.isConnected) return;
        if(live() && here().model===input.model) return detail(input,destination,render);
      }
      destination.textContent="Detail unavailable. Check this checkout and revision.";
    }
  }
  function assignments(){
    const rows=[];
    scopes.forEach((s,i)=>{
      const activity=new Map(s.activity?.map(a=>[a.row,a]));
      for(const [index,row] of (s.assignments?.rows || []).entries()) {
        const a=activity.get(index);
        const status=s.status!=="Current"?"Historical":!a?"Unavailable":a.stale?"Stale":a.event.status;
        rows.push({row,i,a,status,key:JSON.stringify([i,row.target,row.revision,a?.session])});
      }
    });
    return rows;
  }
  function activityTargets(item) {
    const s=here();
    if(item?.i===slot && live() && s.catalogId===s.model && s.activityId!==undefined &&
        s.diagram===s.extra?.catalog?.digest) return item.a?.targets;
  }
  function matches(item,node) {
    return activityTargets(item)?.some(t=>t.view===viewId && t.node===node.id);
  }
  function locate(item) {
    const targets=activityTargets(item);
    return targets?.find(t=>t.view===viewId) ?? targets?.[0];
  }
  function githubLink(label,path) {
    const link=element("a",label);
    link.href="https://github.com/"+path;
    link.target="_blank";
    link.rel="noopener noreferrer";
    return link;
  }
  function reference(ref) {
    if(ref.kind==="issue") {
      const {repository,number}=ref.issue;
      if(!repository) return element("p","#"+number+" · Repository unavailable");
      const repo=repository.owner+"/"+repository.name;
      return githubLink(repo+"#"+number,repo+"/issues/"+number);
    }
    if(ref.kind==="open_spec_task" || ref.kind==="open_spec") {
      const entry=element("details","");
      entry.append(element("summary",ref.task?"OpenSpec task "+ref.task:"OpenSpec change"));
      put(entry,"Change",ref.change);
      put(entry,"Checkout",here().alias);
      put(entry,"Checklist","openspec/changes/"+ref.change+"/tasks.md");
      return entry;
    }
    return element("p",ref.path || JSON.stringify(ref));
  }
  function taskOrigin({a,status}) {
    const time=element("time","");
    time.dataset.at=a.at;
    const origin=element("small",(a.event.observed?"Host observation":"Self-report")+" · "+status+" · ");
    origin.append(time);
    return origin;
  }
  function taskDetail(task,selected,current) {
    const {row,a}=selected;
    const entry=element("details","");
    entry.append(element("summary",task),taskOrigin(selected));
    if(!current) entry.append(element("p","Pending · "+row.target.assignment));
    if(current && a.event.file)
      put(entry,"Reported location",a.event.file+(a.event.symbol?" · "+a.event.symbol:""));
    return entry;
  }
  function overview() {
    tools.append(element("p","Shared assignments · "+scopes.length+" checkout"+(scopes.length===1?"":"s")));
    const rows=assignments();
    const head=element("div","","agentRow labels");
    for (const text of ["Agent","Current task","Worktree","Open"]) head.append(element("span",text));
    surface.append(head);
    for (const {row,i,key,a,status} of rows) {
      const b=button("",()=>{changeScope(i);following=false;agent=key;show(0);},"agentRow");
      b.setAttribute("aria-pressed",String(key===agent));
      b.append(element("strong",(row.parent?"↳ ":"")+row.target.agent_instance),
        element("span",a?.event.current || (status==="idle"?"No active task":"No task reported")),element("span",scopes[i].alias),element("span",a?String(a.event.open.length):"—"));
      b.append(element("small",status));
      surface.append(b);
    }
    for (const s of scopes) {
      if (!s.assignments?.rows.length || s.assignments?.truncated || s.status!=="Current")
        surface.append(element("p",s.alias+" · "+(s.status!=="Current"?s.status:s.assignments?.truncated?"Additional agents omitted":"No shared assignments"),"notice"));
    }
    const selected=rows.find(x=>x.key===agent);
    if (!selected) {
      progress?.stop();progress=undefined;
      handoffKey=undefined;
      stopHandoff();
      details.append(element("h2",here().alias),element("p",agent?"Previous assignment is historical. Select its current revision.":"Select an assignment to inspect its scope and published handoff."));
      put(details,"Architecture",here().catalog?.status || here().status);
      details.append(button("Open architecture ↗",()=>show(1)));
      return;
    }
    const {row}=selected;
    details.append(element("h2",row.target.agent_instance));
    put(details,"Assignment",row.target.assignment+" · "+row.status+" · r"+row.revision);
    const parent=rows.find(r=>row.parent && r.row.target.project_instance===row.parent.project_instance && r.row.target.agent_instance===row.parent.agent_instance);
    if(parent) details.append(button("Parent · "+row.parent.agent_instance,()=>{changeScope(parent.i);agent=parent.key;show(0);}));
    else if(row.parent)put(details,"Parent",row.parent.agent_instance);
    const {a,status}=selected;
    if(a){
      details.append(element("h3","Current task"));
      if(a.event.current) details.append(taskDetail(a.event.current,selected,true));
      else details.append(element("p",status==="idle"?"No active task":"Unavailable"),taskOrigin(selected));
      const target=locate(selected);
      if(target) details.append(button("Show in architecture ↗",()=>{viewId=target.view;focus=target.node;show(1);}));
      else put(details,"Mapping",a.event.file?"No current exact mapping":"No location reported");
      details.append(element("h3","Open tasks · "+a.event.open.length));
      for(const task of a.event.open) details.append(taskDetail(task,selected,false));
    } else put(details,"Host activity","No current task or open task list reported.");
    if(live())showTasks(row);
    if(row.initiative) details.append(element("h3","Issue or task"),reference(row.initiative));
    details.append(element("h3","Shared scope"));
    if(row.scope.length) details.append(...row.scope.map(reference));
    else details.append(element("p","No explicit scope"));
    if(!live()) return;
    showHandoff(row);
  }
  // Bind one task panel to this window and assignment. Connected issues need
  // separate consent even if another tab already made the same request.
  let progress;
  function showTasks(row) {
    if(![row.initiative,...row.scope].some(ref=>["issue","open_spec","open_spec_task"].includes(ref?.kind))) return;
    if(progress){details.append(progress.panel);progress.resume();return;}
    const assignment={target:row.target,assignment_revision:row.revision};
    const panel=element("details",""), body=element("div","","taskProgress");
    panel.append(element("summary","Task progress"),body);
    details.append(panel);
    const checkout=slot;
    const watch=progress={agent,panel,stop};
    let subscription,timer,control,known,expiry,pausedGroups;
    const expandedGroups=()=>new Set([...body.querySelectorAll("details[open]")].map(node=>node.dataset.change));
    const selected=()=>progress===watch && page===0 && slot===checkout && watch.agent===agent && panel.open && !details.hidden && !document.hidden && live();
    const send=(action,fields,ctrl=new AbortController())=>api({op:"tasks",action,...fields},ctrl,checkout);
    const revoke=ref=>send("revoke",{window:ref.window,key:ref.key}).catch(()=>{});
    function stop(){
      clearTimeout(timer);timer=undefined;
      clearTimeout(expiry);
      control?.abort();
      control=known=pausedGroups=undefined;
      if(subscription) revoke(subscription);
      subscription=undefined;
      body.replaceChildren();
    }
    function render(data){
      const expanded=pausedGroups ?? expandedGroups();
      pausedGroups=undefined;
      body.replaceChildren();
      if(data.revoked)subscription=undefined;
      const count=group=>group.done+"/"+group.total;
      for(const list of data.board.changes){
        const group=element("div","","checklist");
        group.append(element("h3",list.change));
        if(list.rows.length){
          group.append(element("p","Assigned "+count(list.assigned)+" · Overall "+count(list.overall)));
          const others=element("details","");
          others.dataset.change=list.change;
          others.open=expanded.has(list.change);
          let extra=0;
          for(const row of list.rows) {
            const item=element("p",(row.done?"✓ ":"○ ")+row.id+" "+row.label);
            item.setAttribute("aria-label",(row.done?"Done":"Open")+(row.assigned?", assigned · ":" · ")+row.id+" "+row.label);
            if(row.assigned)item.className="assigned";
            if(row.assigned || !list.assigned.total)group.append(item);
            else {others.append(item);extra++;}
          }
          if(extra){
            others.prepend(element("summary",extra+(extra===1?" other task":" other tasks")));
            group.append(others);
          }
        }
        if(list.state!=="current")group.append(element("small",{
          unavailable:"Checklist unavailable",ambiguous:"Task identity unclear",unmapped:"No confirmed issue mapping"
        }[list.state],"warn"));
        group.append(element("small",list.path));
        body.append(group);
      }
      if(data.board.truncated)body.append(element("p","Some tasks are omitted. See the local checklists.","notice"));
      for(const issue of data.board.issues){
        const box=element("div","","tracker");
        const actions=element("div","","issueActions");
        box.append(reference({kind:"issue",issue}));
        const current=subscription?.issue, repo=issue.repository;
        if(!repo || !data.paired)box.append(element("small","Issue status unavailable"));
        else if(current?.number===issue.number && current.repository.owner===repo.owner && current.repository.name===repo.name){
          const status=data.status;
          if(!status)box.append(element("p","Awaiting host approval"));
          else {
            const parts=[{current:"GitHub",waiting:"Checking GitHub…",offline:"GitHub offline",denied:"Access denied"}[status.availability]];
            if(status.state)parts.push(status.state);
            if(status.checked_at)parts.push("Checked "+new Date(status.checked_at*1000).toLocaleTimeString());
            box.append(element("p",parts.join(" · ")));
            if(status.mirror==="conflict")box.append(element("p","GitHub checklist differs from OpenSpec.","warn"));
            if(status.mirror==="matches")box.append(element("small","Checklist matches OpenSpec"));
            if(status.availability!=="denied")actions.append(button("Refresh issue",()=>read(true)));
          }
          actions.append(button("Disconnect",()=>{stop();read();}));
        }else if(!subscription)actions.append(button("Connect #"+issue.number,async event=>{
          event.currentTarget.disabled=true;
          try{
            const ref=await send("share",{assignment,issue});
            if(!selected() || subscription){revoke(ref);return;}
            subscription={...ref,issue};
            read();
          }catch{if(selected())body.append(element("p","Connection unavailable. Reopen to retry.","warn"));}
        }));
        if(actions.childElementCount)box.append(actions);
        body.append(box);
      }
    }
    async function read(refresh=false){
      clearTimeout(timer);timer=undefined;
      control?.abort();
      if(!selected()){control=undefined;return;}
      const request=control=new AbortController();
      const model=here().model;
      const timeout=setTimeout(()=>request.abort(),1500);
      try{
        const data=await send("read",{assignment,model,known,key:subscription?.key,refresh},request);
        if(control!==request || !selected() || here().model!==model)return;
        if(data.stamp!==known){render(data);known=data.stamp;}
        clearTimeout(expiry);
        expiry=setTimeout(()=>{
          known=undefined;
          pausedGroups=expandedGroups();
          body.textContent="Task sources unconfirmed.";
        },2000);
      }catch{
        if(control===request && !known)body.textContent="Rechecking task sources…";
      }finally{
        clearTimeout(timeout);
        if(control===request && progress===watch && panel.open){control=undefined;timer=setTimeout(read,known?800:300);}
      }
    }
    panel.ontoggle=()=>panel.open?read():stop();
    watch.resume=()=>{if(!timer && !control && panel.open)read();};
  }
  // Only an explicitly opened lane renews its public handoff. Keep the
  // subscription through ordinary Overview repaints, independent of paging.
  let handoffKey, publication;
  function stopHandoff() {
    const old=publication;
    publication=undefined;
    if(!old) return;
    clearTimeout(old.timer);
    clearTimeout(old.expiry);
    old.control?.abort();
    old.node.replaceChildren();
  }
  function showHandoff(row) {
    const opened=handoffKey===agent;
    const toggle=button(opened?"Hide published handoff":"Show published handoff",()=>{
      handoffKey=opened?undefined:agent;
      show(0);
    });
    toggle.setAttribute("aria-expanded",String(opened));
    details.append(toggle);
    if(!opened) return;
    if(publication) {
      details.append(publication.node);
      if(publication.paused) publication.resume();
      return;
    }
    const watch=publication={node:element("pre","Checking publication…")};
    const request={op:"handoff",target:row.target,revision:row.revision};
    const selected=()=>publication===watch && page===0 && agent===handoffKey && !document.hidden && live();
    const clear=()=>{
      clearTimeout(watch.expiry);
      watch.stamp=watch.text=undefined;
      watch.node.textContent="Publication unconfirmed.";
    };
    // A source recheck can coincide with a private checkpoint write. Keep
    // the same detail and its original expiry, but hide the body until a new
    // exact assignment read confirms it. An old request cannot resume it.
    watch.pause=()=>{
      watch.paused=true;
      clearTimeout(watch.timer);
      watch.control?.abort();
      watch.control=undefined;
      watch.node.textContent="Checking publication…";
    };
    watch.resume=()=>{
      watch.paused=false;
      refresh();
    };
    async function refresh() {
      if(!selected()) {
        if(publication===watch) {clear();watch.timer=setTimeout(refresh,300);}
        return;
      }
      const started=performance.now();
      const control=watch.control=new AbortController();
      const owns=()=>publication===watch && watch.control===control;
      const timeout=setTimeout(()=>control.abort(),1500);
      try {
        const data=await api({...request,known:watch.stamp},control);
        if(!owns() || !selected()) return;
        if(!data.stamp) throw Error("Missing publication identity");
        if(data.stamp!==watch.stamp) {
          clear();
          if(!Object.hasOwn(data,"handoff")) throw Error("Missing publication");
          // A replacement or withdrawal may have overtaken the body in flight.
          const check=await api({...request,known:data.stamp},control);
          if(!owns() || !selected()) return;
          if(check.stamp!==data.stamp) throw Error("Publication changed");
          watch.text=data.handoff?JSON.stringify(data.handoff,null,2):"No current publication.";
          watch.stamp=data.stamp;
        }
        const remaining=started+2000-performance.now();
        if(control.signal.aborted || remaining<=0) throw Error("Confirmation expired");
        if(watch.node.textContent!==watch.text) watch.node.textContent=watch.text;
        clearTimeout(watch.expiry);
        watch.expiry=setTimeout(clear,remaining);
      } catch {
        if(owns()) clear();
      } finally {
        clearTimeout(timeout);
        if(owns()) watch.timer=setTimeout(refresh,watch.stamp?800:300);
      }
    }
    details.append(watch.node);
    refresh();
  }
  function tokens(repository,range="") {
    clearTimeout(tokenTimer);
    const id=++ticket;
    detailController?.abort();
    tools.replaceChildren();
    function scopeButton(label,combined) {
      const b=button(label,()=>tokens(combined,range));
      b.setAttribute("aria-pressed",String(combined===repository));
      tools.append(b);
    }
    scopeButton("Exact checkout",false);
    if (!slot) scopeButton("Repository",true);
    const select=element("select","");
    select.setAttribute("aria-label","Time range");
    for(const period of ["","day","week","month","year"]) {
      const option=element("option",period?"By "+period:"All time");
      option.value=period;
      select.append(option);
    }
    select.value=range;
    select.onchange=()=>tokens(repository,select.value);
    const stamp=element("small","Reading checkout…");
    tools.append(select,stamp);
    surface.replaceChildren();
    const policy=()=>details.replaceChildren(element("h2","Estimate policy"),element("p",
      "Offline payload estimates. Provider billing and per-agent attribution are unavailable."));
    policy();
    let previous;
    resumeTokens=read;
    async function read() {
      if(id!==ticket || document.hidden) return;
      const control=detailController=new AbortController();
      const timeout=setTimeout(()=>control.abort(),2000);
      try {
        const {synchronized_at,missing,...r}=await api({op:"tokens",repository,range:range||undefined},control);
        if(id!==ticket || control.signal.aborted) return;
        const fingerprint=JSON.stringify(r);
        if(synchronized_at) lastRepositorySync=new Date(synchronized_at*1000).toLocaleTimeString();
        stamp.textContent=!repository ? "Read "+new Date().toLocaleTimeString() :
          missing.length ? "Partial · "+missing.join(", ")+" unavailable · "+
            (lastRepositorySync?"Last full sync "+lastRepositorySync:"No full sync this session") :
          "Synced "+lastRepositorySync;
        if(previous===fingerprint) return;
        previous=fingerprint;
        policy();
        surface.replaceChildren();
        render(r);
      } catch {
        if(id===ticket && detailController===control) stamp.textContent="Unavailable · retained values are historical";
      } finally {
        clearTimeout(timeout);
        if(id===ticket && detailController===control && !document.hidden) tokenTimer=setTimeout(read,2500);
      }
    }
    read();
    const callCount=n=>n.toLocaleString()+(n===1?" call":" calls");
    function category(bucket) {
      const label=bucket.token_savings_bucket.replaceAll("_"," ");
      return label.charAt(0).toUpperCase()+label.slice(1);
    }
    function describeBucket(panel,bucket) {
      put(panel,"Estimated savings",bucket.estimated_saved.toLocaleString());
      if(bucket.estimated_saved<0) panel.append(element("p","The Atlas response used more tokens than the estimated baseline."));
      put(panel,"Baseline",bucket.baseline_kind.replaceAll("_"," "));
      put(panel,"Confidence",bucket.confidence);
      const raw=element("details","");
      raw.append(element("summary","Report fields"),element("pre",JSON.stringify(bucket,null,2)));
      panel.append(raw);
    }
    function render(r) {
      surface.append(element("h2",repository?"Retained repository totals":here().alias+" · local events"));
      if(r.trend) {
        const t=r.trend;
        surface.append(element("p","Estimated savings by "+range+" · "+t.estimator+" · "+t.detail_availability));
        if(!t.periods.length) surface.append(element("p","No retained periods for this scope."));
        if(r.omitted) surface.append(element("p",r.omitted+" older periods omitted."));
        for(const entry of t.periods.slice().reverse()) {
          const b=button(entry.period+" · "+callCount(entry.calls),()=>{
            details.replaceChildren(element("h2",entry.period));
            put(details,"Estimated baseline",entry.estimated_without_projectatlas.toLocaleString());
            put(details,"With ProjectAtlas",entry.estimated_with_projectatlas.toLocaleString());
            put(details,"Scope",t.estimate_scope);
            put(details,"Attribution","Unavailable by agent");
            if(!entry.buckets.length) details.append(element("p","No retained categories for this period."));
            for(const bucket of entry.buckets) {
              const panel=element("details","","category");
              panel.append(element("summary",category(bucket)+" · "+callCount(bucket.calls)));
              describeBucket(panel,bucket);
              details.append(panel);
            }
          },"metric");
          b.append(element("strong",entry.estimated_saved.toLocaleString(),entry.estimated_saved<0?"negative":""));
          surface.append(b);
        }
        return;
      }
      for(const [key,name,explain] of [
        ["average_tokens_avoided","Average tokens avoided","Combines observed compression with a share of deduplicated navigation savings."],
        ["measured_tokens_saved","Measured savings","Observed compression from replacing source reads."],
        ["average_modeled_tokens_avoided","Modeled savings","Estimated navigation narrowing."],
        ["maximum_tokens_avoided","Maximum avoided","Assumes reading all files in folder scope."],
        ["calls","Calls","Recorded operations in this scope."]]) {
        const b=button(name,()=>{
          details.replaceChildren(element("h2",name),element("p",explain));
          put(details,"Estimator",r.estimator);
          const policy=r.average_policy;
          put(details,"Policy",policy.directory_walk_baseline_percent+"% of folder baseline · "+
            policy.atlas_payload_percent+"% of Atlas payload");
          put(details,"Evidence",policy.evidence);
          put(details,"Retained detail",r.detail_availability);
          put(details,"Attribution","Unavailable by agent");
        },"metric");
        b.append(element("strong",r[key]?.toLocaleString()??"Unavailable",r[key]<0?"negative":""));
        surface.append(b);
      }
      for(const bucket of r.buckets) {
        const name=category(bucket);
        surface.append(button(name+" · "+callCount(bucket.calls),()=>{
          expandDetails(true);
          details.replaceChildren(element("h2",name));
          describeBucket(details,bucket);
        }));
      }
    }
  }
  function direction(selected,s,view,row){
    const modal=element("dialog","","direction");
    modal.setAttribute("aria-label","Architect direction");
    const who=selected.row.target;
    const destination=[s.alias,who.agent_instance,who.assignment+" r"+selected.row.revision,
      view.title,row.label,short(s.revision)].join(" · ");
    const note=element("textarea","");
    note.maxLength=1000;
    note.setAttribute("aria-label","Instruction");
    note.placeholder="Write a review instruction…";
    const permission=element("input","");
    permission.setAttribute("aria-label","Steering key");
    permission.type="password";
    permission.autocomplete="off";
    permission.placeholder="Steering key from your host";
    const state=element("p","Draft · session inbox · expires after five minutes");
    state.setAttribute("role","status");
    let id, draft, timer, pending=false;
    const notice=element("p","");
    notice.setAttribute("role","status");
    function refresh(){
      const reason=review.hidden && send.hidden ? "" :
        !live() ? "Waiting for current evidence." :
        s.model!==here().model || selected.i!==slot ||
        !assignments().some(item=>item.key===selected.key && ["active","idle"].includes(item.status)) ?
          "Target changed. Reopen the current assignment." : "";
      notice.hidden=!reason;
      updateLabel(notice,reason);
      review.disabled=send.disabled=pending || !!reason;
      return !reason;
    }
    const review=button("Review draft",()=>submit("preview"));
    const send=button("Send direction",()=>submit("send"));
    const check=button("Check receipt",()=>submit("status"));
    const copy=button("Copy handoff",async()=>{
      const text=destination+"\n"+note.value;
      try{await navigator.clipboard.writeText(text);copy.textContent="Copied";}
      catch{const manual=element("textarea","");manual.value=text;modal.append(manual);manual.select();}
    });
    check.hidden=send.hidden=true;
    async function submit(action){
      if(pending || !modal.open) return;
      if(action!=="status" && !refresh())return;
      if(action==="preview"){
        if (!note.value.trim() || !permission.value){state.textContent="Enter an instruction and steering key, or copy a handoff.";return;}
        draft={session:selected.a.session,revision:s.model,view:view.id,element:row.id,text:note.value};
      }
      pending=true;
      refresh();
      note.readOnly=true;
      const control=new AbortController();
      const timeout=setTimeout(()=>control.abort(),2000);
      try {
        const response=await api({op:"direction",key:permission.value,action,id,draft:action==="status"?undefined:draft},control);
        if(!modal.open)return;
        id=response.id;
        review.hidden=true;
        send.hidden=response.state!=="Drafted";
        check.hidden=false;
        state.textContent=response.state==="Claimed"?"Claimed · delivery unconfirmed":response.state;
        clearTimeout(timer);
        if(["Queued","Claimed","Delivered"].includes(response.state)) timer=setTimeout(()=>submit("status"),750);
      } catch(error) {
        if(action==="preview")note.readOnly=false;
        if(action==="send"){send.hidden=true;check.hidden=false;}
        state.textContent=action!=="preview"?"Delivery unknown. Check receipt before retrying.":
          error.status===409?"Draft retained. Verify the current target before reviewing again.":
          "Draft retained. Check permission and current target.";
      } finally {pending=false;clearTimeout(timeout);refresh();}
    }
    modal.append(element("h2","Architect direction"),element("p",destination),note,permission,state,notice,review,send,check,copy,
      button("Close",()=>modal.close()));
    refreshDirection=refresh;
    refresh();
    modal.onclose=()=>{refreshDirection=undefined;clearTimeout(timer);permission.value="";modal.remove();};
    document.body.append(modal);
    modal.showModal();
    note.focus();
  }
  function agentList() {
    const rows=assignments();
    const previous=rail.contains(document.activeElement)?document.activeElement.dataset.lane:null;
    const top=nav.scrollTop;
    rail.replaceChildren(element("h2","Agents · "+rows.length));
    for(const item of rows) {
      const {row,key,i,a,status}=item;
      const scope=scopes[i];
      const b=button("",()=>{
        changeScope(i);
        clearProjection();
        // Before the first proposal page loads the lane still points into the authored diagram.
        if(!here().diagram && locate(item)) here().extra=null;
        agent=pendingAgent=key;
        following=false;
        focus=null;
        show(1);
      },"lane");
      b.dataset.lane=key;
      b.setAttribute("aria-pressed",String(key===agent));
      const target=locate(item);
      const location=scope.status!=="Current"?"Historical":target?.view ||
        (a?.targets?.[0]?.view || (a?.ambiguous?"Ambiguous":a?.event.file?"Unmapped":"No focus"));
      b.append(element("b",row.target.agent_instance),element("span",a?.event.current || "No task reported"),
        element("small",scope.alias+" · "+scope.status+" · "+location));
      const activity=element("small",status+" ");
      if(a) {
        const time=element("time","");
        time.dataset.at=a.at;
        activity.append(time);
      }
      b.append(activity);
      rail.append(b);
      if(previous===key) b.focus({preventScroll:true});
    }
    nav.scrollTop=top;
  }
  // One bounded, checkout-local dependency map. A source publication
  // invalidates both the relation page and its exact source selectors.
  let dependency, projection, projectionRead, projectionRetry, selectedDependency;
  function clearProjection() {
    projectionRead?.abort();
    clearTimeout(projectionRetry);
    dependency=projection=projectionRead=selectedDependency=null;
  }
  function mapSource(anchor) {
    clearProjection();
    dependency=anchor;
    following=false;
    show(1);
  }
  function sourceMap() {
    const s=here(), revision=s.revision, anchor=dependency, index=slot;
    const valid=()=>page===1 && slot===index && dependency===anchor && live() && here().revision===revision;
    tools.append(button("← Architecture",()=>{clearProjection();show(1);}),
      element("p","Source dependencies · "+label(anchor)));
    if (!live() || projection?.snapshot!==revision) {
      surface.append(element("p",live()?"Verifying dependencies…":"Historical · waiting for checkout verification","notice"));
      if(projectionRead && (projectionRead.revision!==revision || !live())) {
        projectionRead.abort();
        projectionRead=null;
      }
      if (live() && !projectionRead) {
        const control=projectionRead=new AbortController();
        control.revision=revision;
        const timeout=setTimeout(()=>control.abort(),2000);
        api({...options(anchor,revision),selection:"both",map:true},control).then(data=>{
          if (projectionRead!==control) return;
          if (!valid() || data.snapshot!==revision) throw Error("Publication changed");
          projectionRead=null;
          projection=data;
          show(1);
        }).catch(()=>{
          if (projectionRead!==control) return;
          if (!valid()) {projectionRead=null;return;}
          surface.replaceChildren(element("p","Mapping unavailable. Check the current file or choose another anchor.","notice"));
          projectionRetry=setTimeout(()=>{
            if(valid() && projectionRead===control) {projectionRead=null;show(1);}
          },2500);
        }).finally(()=>clearTimeout(timeout));
      }
      return;
    }
    const graph=projection.graph;
    const list=element("section","","dependencies");
    const rows=assignments().filter(item=>item.i===slot && item.status==="active");
    const inspectTarget=(node,edge)=>{
      const selector=node && target(node.entity.selector);
      details.replaceChildren(element("h2",selector?label(selector):"Unresolved destination"));
      if (selector) {
        put(details,"Source",selector.file);
        put(details,"Purpose",node.purpose?.purpose || "No approved purpose");
        details.append(button("Inspect source",()=>{if(valid())load({op:"slice",snapshot:revision,anchor:selector,line:1});}));
        if (edge) details.append(button("Map dependencies",()=>{if(valid())mapSource(selector);}));
      }
      if (edge) {
        const r=edge.relation;
        put(details,"Evidence",[r.kind.value,r.resolution.status,r.confidence+" confidence"].join(" · "));
        for(const ref of [r.resolution.reference,r.resolution.external,edge.document_unresolved_reason])
          if(ref) put(details,"Reference",typeof ref==="string"?ref:JSON.stringify(ref));
        for(const o of edge.occurrences || []) details.append(button(o.file+" · L"+o.span.start_line,()=>{
          if(valid()) load({op:"slice",snapshot:revision,anchor:{kind:"file",file:o.file},line:o.span.start_line});
        }));
      }
      if(node) for(const c of node.coverage || []) put(details,"Coverage",[c.relation?.value,c.state,c.reason].filter(Boolean).join(" · "));
      put(details,"Graph",s.alias+" · "+short(revision));
      if (!selector) {
        put(details,"Navigation","No resolved local destination");
        return;
      }
      details.append(button("Open code and docs ↗",()=>{
        if(!valid())return;
        current={...options(selector,revision),selection:"both"};
        show(2);
      }));
    };
    const cards=[];
    const card=(node,edge)=>{
      const index=cards.length;
      const key=edge ? JSON.stringify([edge.relation.kind.value,node?.entity.selector,edge.relation.resolution.reference]) : null;
      const selection={node,edge,key};
      cards.push(selection);
      const a=node && target(node.entity.selector);
      const b=button("",()=>{
        selectedDependency=key;
        for(const candidate of list.querySelectorAll("button")) candidate.setAttribute("aria-pressed",String(candidate===b));
        inspectTarget(node,edge);
      },"dependency");
      selection.button=b;
      b.setAttribute("aria-pressed","false");
      if(edge) b.append(element("small",edge.relation.kind.value+" → "+edge.relation.resolution.status));
      b.append(element("b",a?label(a):node?.entity.selector.kind || "Unresolved"));
      if(a) {
        if(a.file!==label(a)) b.append(element("span",a.file));
        const candidates=rows.filter(({a:item})=>item.event.file===a.file && (item.event.symbol||null)===(a.name||null));
        const active=projection.focus?.[index]?candidates:[];
        if(!active.length && candidates.length) b.append(element("small","Agent focus not verified","warn"));
        if(active.length) b.append(element("small",active.map(item=>item.row.target.agent_instance).join(" · "),"activeAgents"));
      }
      return b;
    };
    list.append(card(graph.anchor));
    const links=element("div","","targets");
    for(const edge of graph.rows) links.append(card(edge.target,edge));
    if(!graph.rows.length) links.append(element("p","No outgoing dependencies returned."));
    list.append(links);
    surface.append(element("p",["Source-derived",graph.returned+(graph.returned===1?" link":" links"),graph.truncated?"Partial · continue in Code & Docs Graph":"End of traversal",
      ...graph.reached_limits].join(" · "),"notice"),list);
    const matching=cards.filter(c=>c.key===selectedDependency);
    if(matching.length===1) {
      matching[0].button.setAttribute("aria-pressed","true");
      inspectTarget(matching[0].node,matching[0].edge);
    } else {
      details.append(element("h2","Selection unavailable"),element("p","The previous destination is missing or ambiguous on this page. Choose a current link."));
    }
  }
  // Keep the canvas point under the cursor fixed. Extra space around a
  // manually positioned diagram lets even its outer nodes reach the center.
  function camera(pane,map,footer,width,height,saved) {
    const percent=element("span","","magnification");
    const scale=()=>Number(map.style.zoom || 1);
    const center=()=>[pane.clientWidth/2,pane.clientHeight/2];
    function setScale(z) {
      map.style.zoom=z;
      percent.textContent=Math.round(z*100)+"%";
    }
    function fit() {
      pane.classList.remove("manual","overview");
      map.style.margin="";
      const z=Math.min(1,(pane.clientWidth-4)/width,(pane.clientHeight-4)/height);
      if(z<.65){
        // Keep tall or wide maps readable. Re-evaluate on resize.
        const readable=Math.max(.85,Math.min(1,(pane.clientWidth-4)/width));
        setScale(readable);
        pane.scrollTo(0,0);
        return;
      }
      setScale(z);
      pane.scrollTo(0,0);
    }
    function place(z,x,y,margin) {
      // Use the same dimensions as zoom's anchor calculation. Switching to
      // manual scale can add non-overlay scrollbars on either axis.
      const [cx,cy]=center();
      pane.classList.remove("overview");
      pane.classList.add("manual");
      setScale(z);
      map.style.margin=margin ?? (cy/z+"px "+cx/z+"px");
      pane.scrollTo(x,y);
    }
    function zoom(value,point=center()) {
      const [cx,cy]=center(), [x,y]=point;
      const frame=pane.getBoundingClientRect(), box=map.getBoundingClientRect();
      const z=Math.min(3,Math.max(Math.min(.35,scale()),value));
      const ratio=z/scale();
      place(z,cx+(frame.left+x-box.left)*ratio-x,cy+(frame.top+y-box.top)*ratio-y);
    }
    function overview(){
      const z=Math.min(1,(pane.clientWidth-4)/width,(pane.clientHeight-4)/height);
      pane.classList.remove("manual");
      pane.classList.add("overview");
      map.style.margin="";
      setScale(z);
      pane.scrollTo(0,0);
    }
    footer.append(percent,button("−",()=>zoom(scale()/1.2)),button("+",()=>zoom(scale()*1.2)),button("Fit",overview));
    pane.setAttribute("aria-label","Diagram. Wheel to zoom, drag background to pan. Plus, minus, arrows and zero to fit.");
    pane.addEventListener("wheel",e=>{
      if(e.ctrlKey || e.metaKey || e.shiftKey || !e.deltaY) return;
      const card=e.target.closest(".entity");
      if(card && card.scrollHeight>card.clientHeight) return;
      e.preventDefault();
      const rect=pane.getBoundingClientRect();
      const delta=e.deltaY*(e.deltaMode===1?16:e.deltaMode===2?pane.clientHeight:1);
      zoom(scale()*Math.exp(-Math.max(-.4,Math.min(.4,delta*.002))),[e.clientX-rect.left,e.clientY-rect.top]);
    },{passive:false});
    pane.onkeydown=e=>{
      if(e.ctrlKey || e.altKey || e.metaKey) return;
      if(e.key==="0") overview();
      else if(["+","=","-"].includes(e.key)) zoom(scale()*(e.key==="-"?1/1.2:1.2));
      else return;
      e.preventDefault();
    };
    // A native scrollbar, touch pan or keyboard scroll is also a user position.
    pane.onscroll=()=>{
      if(!pane.classList.contains("manual") && (pane.scrollLeft || pane.scrollTop)) zoom(scale());
    };
    if(drag) pane.classList.add("dragging");
    pane.onpointerdown=e=>{
      if(!e.isPrimary || e.button!==0 || e.target.closest("button") || e.pointerType==="touch") return;
      surface.setPointerCapture(e.pointerId);
      drag={x:e.clientX,y:e.clientY,id:e.pointerId,key:viewKey};
      pane.classList.add("dragging");
    };
    surface.onpointermove=e=>{
      if(drag?.id!==e.pointerId) return;
      if(!pane.classList.contains("manual")) zoom(scale());
      pane.scrollBy(drag.x-e.clientX,drag.y-e.clientY);
      drag.x=e.clientX;
      drag.y=e.clientY;
    };
    if(saved==="overview") overview();
    else if(saved) place(saved.scale,saved.left,saved.top,saved.margin);
    else fit();
    const observer=new ResizeObserver(()=>{
      if(!pane.clientWidth || !pane.clientHeight || pane.classList.contains("manual")) return;
      if(pane.classList.contains("overview")) overview();
      else fit();
    });
    observer.observe(pane);
    return observer;
  }
  // Keep the search draft across live updates. Resolve a choice against the
  // currently displayed catalog, never the buttons that opened the dialog.
  function findInDiagram(view,digest,entries) {
    const dialog=element("dialog","","finder");
    const query=element("input",""), filter=element("select",""), results=element("div","","matches");
    dialog.setAttribute("aria-label","Find in diagram");
    query.type="search";
    query.placeholder="Component, connection or file";
    query.setAttribute("aria-label","Search diagram");
    filter.setAttribute("aria-label","Diagram items");
    for(const kind of ["All","Components","Connections"]) filter.append(element("option",kind));
    const state=finder={dialog,view:view.id,slot,digest};
    const choose=key=>{
      if(finder!==state || !dialog.open) return;
      const item=()=>Array.from(surface.querySelectorAll("[data-key]")).find(b=>b.dataset.key===key);
      if(!item()) return;
      dialog.close();
      expandDetails(true);
      following=false;
      focus=key;
      byId("viewport").classList.remove("manual","overview");
      show(1);
      const currentItem=item();
      currentItem?.focus({preventScroll:true});
      currentItem?.scrollIntoView({block:"center",inline:"center"});
    };
    function search(){
      const term=query.value.trim().toLowerCase();
      results.replaceChildren();
      for(const {title,file,key,kind} of entries){
        if(filter.selectedIndex && filter.value!==kind) continue;
        if(!(title+" "+file).toLowerCase().includes(term)) continue;
        const b=button(title,()=>choose(key));
        if(file) b.append(element("small",file));
        results.append(b);
      }
      if(!results.childElementCount) results.append(element("p","No matching diagram items."));
    }
    query.oninput=filter.onchange=search;
    query.onkeydown=e=>{
      if(e.key==="Escape"){e.preventDefault();dialog.close();}
      else if(e.key==="Enter" && !e.isComposing) results.querySelector("button")?.click();
    };
    const header=element("div","","finderTools");
    header.append(query,filter,button("Close",()=>dialog.close()));
    dialog.append(element("h2","Find in "+view.title),header,results);
    dialog.onclose=()=>{if(finder===state) finder=null;dialog.remove();};
    search();
    document.body.append(dialog);
    dialog.showModal();
    query.focus();
  }
  // A grant belongs to this dialog alone. Keep a refused draft editable and
  // never forward its contents until the operator explicitly confirms it.
  function shareReview({record,can_decide},s,title,guide=false) {
    sharedSelection?.stop();
    const index=slot, {subject,revision,project_instance,evidence_revision}=record;
    const modal=element("dialog","","direction");
    modal.setAttribute("aria-label","Share review");
    const state=element("p",guide?
      "Share this boundary, status and first source path for up to five minutes. The agent cannot edit the review. Access expires three seconds after the last check-in reaches the Center.":
      "Only this subject and its revision will be shared. The host can approve one action for five minutes.");
    state.setAttribute("role","status");
    const action=element("select","");
    action.setAttribute("aria-label","Decision");
    for(const [id,name] of Object.entries({redirect:"Request changes",accept:"Accept for verification",
        exception:"Record exception",defer:"Defer",dismiss:"Dismiss"})) action.add(new Option(name,id));
    const text=element("textarea","");
    text.placeholder="Explain your decision";
    text.setAttribute("aria-label","Reason");
    const form=element("div","");
    let binding,timer,request,pending=false,done=false,approved=false;
    const lifetime=new AbortController();
    const send=(action,fields)=>{
      const timeout=AbortSignal.timeout(3000);
      const signal=action==="status"?AbortSignal.any([lifetime.signal,timeout]):timeout;
      return api({op:"reviews",action,...fields},{signal},index);
    };
    const sameReview=()=>slot===index && here().model===s.model;
    const valid=()=>sameReview() && live();
    const sameDraft=()=>request && request.change.reason===text.value.trim() && request.change.disposition===action.value;
    // A lost reply can advance the model. Only the original request can recover its receipt.
    const canCheck=()=>sameReview() || (request && slot===index);
    const canSubmit=()=>canCheck() && live() && (sameReview() || sameDraft());
    const updateConfirm=()=>{
      confirm.disabled=!approved || pending || done || !canSubmit() || !text.value.trim();
      updateLabel(confirm,sameDraft()?"Retry decision":"Confirm decision");
    };
    const target=focus, diagram=viewKey;
    let highlighted=false;
    const consent=element("label","");
    const allow=element("input","");
    allow.type="checkbox";
    consent.append(allow,"Allow one highlight in this window");
    const connect=button(guide?"Share selection now":"Share this review",async()=>{
      if(!valid()){state.textContent="The model changed. Reopen the current review.";return;}
      connect.disabled=true;
      try{
        binding=await send("share",{model:s.model,subject,revision,highlight_allowed:guide?allow.checked:undefined});
        if(!modal.open){revoke();return;}
        connect.hidden=true;
        consent.hidden=true;
        close.textContent="Stop sharing";
        await check();
      }catch{connect.disabled=false;state.textContent="Could not share. Check the connection and current revision.";}
    });
    function revoke(){
      clearTimeout(timer);
      lifetime.abort();
      if(guide) surface.querySelectorAll(".guided").forEach(node=>node.classList.remove("guided"));
      if(binding) send("revoke",binding).catch(()=>{});
      binding=undefined;
    }
    function stop(){
      if(sharedSelection?.stop===stop) sharedSelection=undefined;
      revoke();
      modal.returnValue="";
      modal.close();
    }
    function reconcile(){
      if(!guide) return;
      if(document.hidden || page!==1 || focus!==target || viewKey!==diagram || !sameReview()) {stop();return;}
      // A new activity frame rebuilds the cards without changing this grant.
      if(highlighted && valid()) selectedNode()?.classList.add("guided");
    }
    const selectedNode=()=>surface.querySelector('[aria-pressed="true"][data-key]');
    const close=button("Close",stop);
    // Acknowledge the original element only after it has painted in the visible viewport.
    async function paint(id) {
      const node=selectedNode();
      const current=()=>modal.open && valid() && !document.hidden && page===1 && focus===target &&
        node?.isConnected && node.dataset.key===target;
      if(!current()) return;
      node.classList.add("guided");
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
      if(!current()) return;
      const box=node.getBoundingClientRect();
      if(!node.contains(document.elementFromPoint(box.x+box.width/2,box.y+box.height/2))) {
        state.textContent="The target is outside the visible map. Bring it into view to confirm.";
        return;
      }
      await send("rendered",{key:binding.key,request_id:id});
      if(sharedSelection?.stop===stop) {
        highlighted=true;
        reconcile();
      }
    }
    async function check(){
      if(!modal.open || done || pending) return;
      clearTimeout(timer);
      reconcile();
      if(!modal.open) return;
      if(!canCheck() || !live()){
        confirm.disabled=true;
        if(canCheck()) {
          state.textContent="Checking the latest evidence. Your draft stays here.";
          timer=setTimeout(check,500);
        } else {
          approved=false;
          state.textContent="Review changed. Your draft is still here. Compare it with the current evidence.";
        }
        return;
      }
      try {
        const {window,grant,highlight}=await send("status",{key:binding.key});
        if(!modal.open || done || pending) return;
        const permission={agent:"Assigned agent review",architect:"Architect decision",verifier:"Test verification",
          guide:grant?.navigate?"Selection and highlight":"Selection only"};
        updateLabel(state,request && !sameReview() ?
          "Review changed. Retry the original decision to check its receipt. Reopen this review to make changes." :
          "Window "+short(window)+" · "+(grant?permission[grant.role]:"Waiting for host approval"));
        if(guide && grant && !modal.classList.contains("paired")) {
          modal.close("dock");
          return;
        }
        if(guide && highlight) await paint(highlight);
        approved=grant?.role==="architect" && can_decide;
        if(approved) form.hidden=false;
        updateConfirm();
        timer=setTimeout(check,1200);
      }catch(error){
        if(!modal.open || done || pending) return;
        approved=false;
        updateConfirm();
        if(error.status===403) {
          binding=undefined;
          if(guide) {stop();return;}
          state.textContent="Sharing has ended. Your draft stays in this window.";
          close.textContent="Close";
        } else {
          state.textContent="Rechecking host access. Your draft stays here.";
          timer=setTimeout(check,1200);
        }
      }
    }
    // Permission checks update the window status independently of a failed submission.
    const notice=element("p","","warn");
    notice.setAttribute("role","alert");
    notice.hidden=true;
    const confirm=button("Confirm decision",async()=>{
      const reason=text.value.trim();
      if(!reason || !approved || pending || done)return;
      if(!canSubmit()){
        notice.textContent="Decision not sent. Check the latest evidence before confirming again.";
        notice.hidden=false;
        await check();
        return;
      }
      const change={action:"decide",disposition:action.value,reason};
      if(!sameDraft())
        request={subject,project_instance,evidence_revision,expected_revision:revision,request_id:crypto.randomUUID(),change};
      clearTimeout(timer);
      notice.hidden=true;
      pending=confirm.disabled=action.disabled=text.readOnly=true;
      try {
        const receipt=await send("submit",{...binding,request});
        done=true;
        state.textContent="Decision recorded · r"+receipt.revision;
        revoke();
        close.textContent="Close";
      } catch {
        action.disabled=text.readOnly=false;
        approved=false;
        notice.textContent="Decision unconfirmed. Your draft is here. Check the revision and access before retrying.";
        notice.hidden=false;
        timer=setTimeout(check,1200);
      }finally{pending=false;}
    });
    text.oninput=action.onchange=updateConfirm;
    confirm.disabled=true;
    form.hidden=true;
    form.append(action,text,notice,confirm);
    modal.append(element("h2",title),element("p",s.alias+" · "+subject+" · r"+revision),state);
    if(guide) modal.append(consent);
    modal.append(connect,form,close);
    modal.onclose=()=>{
      if(modal.returnValue==="dock") {
        modal.returnValue="";
        modal.classList.add("paired");
        byId("bar").append(modal);
        modal.show();
        check();
        return;
      }
      if(sharedSelection?.stop===stop) sharedSelection=undefined;
      revoke();
      modal.remove();
    };
    if(guide) sharedSelection={stop,reconcile};
    document.body.append(modal);
    modal.showModal();
  }
  function reviewLabel(state) {
    return {
      missing_evidence:"Evidence missing",pending:"Pending review",in_review:"In review",
      needs_reassessment:"Needs reassessment",awaiting_decision:"Awaiting decision",
      awaiting_verification:"Awaiting checks",verified:"Verified",failed:"Checks failed",
      exception:"Accepted exception",deferred:"Deferred",dismissed:"Dismissed"
    }[state] || "Review unavailable";
  }
  // Reuse only the open inspector. Activity-only redraws do not reread evidence.
  let inspected;
  function showReview(link,s) {
    const panel=element("div","");
    panel.setAttribute("role","region");
    panel.setAttribute("aria-label","Architecture review");
    details.append(panel);
    const {subject,revision}=link;
    function render(data) {
      const {record,pairing}=data;
      if(!panel.isConnected || !live() || here().model!==s.model) return;
      inspected={model:s.model,data};
      const events=record.events;
      const proposal=events.find(e=>e.request.change.action==="propose");
      const scope=proposal.request.change.scope;
      if(pairing) panel.append(button("Share selection",()=>shareReview(data,s,scope.title,true)),
        button("Review with host",()=>shareReview(data,s,scope.title)));
      else panel.append(element("small","No host connected · local review only"));
      const when=event=>new Date(event.recorded_at*1000).toLocaleString();
      const last=events.find(e=>e.request.change.action==="assess");
      if(last) {
        const {assessment}=last.request.change;
        put(panel,last.request.evidence_revision===record.evidence_revision?"Assessment":"Previous assessment",assessment.finding);
        panel.append(element("small",last.reviewer.target.agent_instance+" · "+when(last)));
        put(panel,"Recommendation",assessment.recommendation);
        put(panel,"Alternatives",assessment.alternatives);
        if(assessment.tags.length) panel.append(element("small",assessment.tags.join(" · ")));
      }
      for(const event of events) {
        const action=event.request.change;
        const prior=event.request.evidence_revision!==record.evidence_revision?"Previous ":"";
        if(action.action==="decide") put(panel,prior+"Decision · "+action.disposition,action.reason);
        else if(action.action==="verify") put(panel,prior+(action.passed?"Checks passed":"Checks failed"),action.summary);
        else continue;
        panel.append(element("small",when(event)+" · r"+event.revision));
      }
      const sources=element("details","");
      sources.append(element("summary","Evidence · "+scope.evidence.length+" files"));
      for(const item of scope.evidence) {
        const open=button(item.path,()=>{
          if(live() && here().model===s.model)
            load({op:"slice",snapshot:s.revision,anchor:{kind:"file",file:item.path},line:1});
        });
        sources.append(element("small",item.role),open);
      }
      panel.append(sources,element("small","Proposed by "+proposal.reviewer.target.agent_instance+" · "+when(proposal)));
      if(record.missing) panel.append(element("p",record.missing+" references unavailable","warn"));
    }
    if(inspected?.model===s.model && inspected.data.record.subject===subject && inspected.data.record.state===link.state) render(inspected.data);
    else detail({op:"review",subject,revision,model:s.model},panel,render,true);
  }
  // Only the active page lives in a window. An intervening publication invalidates its links.
  function browseProposals(trail) {
    here().extra=trail.length?{trail}:null;
    here().activityId=undefined;
    viewId=focus=null;
    following=false;
    stack=[];
    show(1);
  }
  function pageControls(s,catalog) {
    const trail=s.extra?.trail || [];
    if(s.catalog?.hasProposals) {
      tools.append(trail.length?button("Authored diagrams",()=>browseProposals([])):
        button("Agent proposals",()=>browseProposals([null])));
    }
    const first=s.catalog?.hasProposals?1:0;
    if(trail.length>first) tools.append(button("Previous subjects",()=>browseProposals(trail.slice(0,-1))));
    if(trail.length>first+1) tools.append(button("First subjects",()=>browseProposals(first?[null]:[])));
    if(catalog?.next_after) tools.append(button("Next subjects",()=>browseProposals([...trail.slice(-11),catalog.next_after])));
  }
  function architecture() {
    if(!embedded) agentList();
    if(dependency) {sourceMap();return;}
    const s=here(), catalog=s.extra?s.extra.catalog:s.catalog, model=catalog?.model;
    if(s.extra && !catalog) {
      pageControls(s);
      if(!live()) {surface.append(element("p",s.status,"notice"));return;}
      const extra=s.extra;
      const panel=element("section","");
      surface.append(panel);
      detail({op:"reviewPage",model:s.model,id:s.id,after:extra.trail.at(-1)},panel,result=>{
        if(!live() || here().extra!==extra || here().id!==s.id)return;
        extra.catalog=result;
        here().activityId=undefined;
        // A pending heartbeat describes the previous page. Ask for its replacement immediately.
        change++;
        clearTimeout(pollTimer);
        if(pollController)pollController.abort();
        else poll();
        show(1,true);
      },true);
      return;
    }
    if (!model || (live() && s.catalogId!==s.model)) {
      if(s.catalog?.hasProposals) pageControls(s);
      if(!live() || s.catalogId!==s.model) {
        surface.append(element("p",recoveryHint(s),"notice"));
        return;
      }
      surface.append(element("p",catalog?.status || s.status,"notice"));
      if(catalog?.status!=="No indexed catalog") {
        details.append(element("p","Check the format, size and references in atlas.architecture.json."));
        return;
      }
      tools.append(element("p","Choose a starting point for a source-derived map"));
      const list=element("section","");
      surface.append(list);
      detail({op:"find",query:"",selection:"source"},list,data=>{
        if (!live() || here().revision!==data.snapshot) return;
        for(const row of data.files) list.append(button(row.path,()=>mapSource({kind:"file",file:row.path}),"result"));
        if(!data.files.length) list.append(element("p","No indexed source files found.","notice"));
      });
      details.append(element("h2","Start an architecture review"),element("p","Ask your agent to propose components from code, contracts and tests. If you already have atlas.architecture.json, check that it is indexed."),
        button("Browse code and docs ↗",()=>show(2)));
      return;
    }
    const lookup=id=>model.views.find(v=>v.id===id);
    const people=assignments().filter(item=>item.i===slot);
    const selected=people.find(item=>item.key===agent);
    const target=locate(selected);
    if(following && target || pendingAgent && pendingAgent===agent && live() && s.activityId!==undefined) {
      if(target) {
        if(target.view!==viewId || target.node!==focus) cancelRead();
        viewId=target.view;
        focus=target.node;
      }
      pendingAgent=null;
    }
    const view=lookup(viewId || model.root_view);
    if(finder && finder.view!==view?.id) finder.dialog.close();
    if (!view) {
      pageControls(s,catalog);
      surface.append(element("p","This diagram is no longer available.","notice"),button("Return to root",()=>{viewId=null;stack=[];show(1);}));
      return;
    }
    viewId=view.id;
    viewKey=JSON.stringify([slot,view.id,s.extra?.trail.at(-1)]);
    const names={system:"System",landscape:"Landscape",flow:"Flow",sequence:"Sequence",class:"UML",platform:"Platform"};
    function equivalents(row,other) {
      if(!live() || row?.binding.identity==null || !other) return [];
      return other.elements.filter(e=>e.binding.identity===row.binding.identity);
    }
    function open(id,explicit){
      if(id===view.id) return;
      const linked=equivalents(view.elements.find(e=>e.id===focus),lookup(id));
      stack=[...stack.slice(-11),{id:view.id,focus}];
      following=false;
      viewId=id;
      focus=explicit ?? (linked.length===1 ? linked[0].id : null);
      show(1);
    }
    if(stack.length) tools.append(button("← Back",()=>{
      const previous=stack.pop();
      following=false; viewId=previous.id; focus=previous.focus; show(1);
    }));
    const route=element("p","","route"), locationLabel=element("strong","","location");
    const trailNames=stack.map(item=>lookup(item.id)?.title || "Historical");
    route.title=trailNames.concat(view.title).join(" / ");
    if(stack.length) route.append((stack.length>1?"… / ":"")+trailNames.at(-1)+" / ");
    route.append(element("b",view.title),locationLabel);
    tools.append(route);
    pageControls(s,catalog);
    const tabs=element("div","","switcher");
    for(const v of model.views){
      const b=button(model.views.filter(x=>x.kind===v.kind).length>1?v.title:names[v.kind],()=>open(v.id),"choice");
      b.setAttribute("aria-pressed",String(view.id===v.id));
      tabs.append(b);
    }
    tools.append(tabs);
    const inspect=key=>changeInspection(live()?JSON.stringify([viewKey,s.revision,s.model,catalog.digest,key]):null);
    function explain() {
      inspect(null);
      locationLabel.textContent="";
      trace(null);
      focus=null;
      for(const b of surface.querySelectorAll("[data-key]")) b.setAttribute("aria-pressed","false");
      const info=view.explanation;
      details.replaceChildren(element("h2",view.title),element("p",names[view.kind]+" · "+s.alias+" · "+s.status));
      if(info) {
        put(details,"Purpose",info.purpose);
        put(details,"Responsibility",info.responsibility);
        if(info.decision) put(details,"Design decision",info.decision);
        if(info.specification) {
          if(live() && info.binding.line) details.append(button("Open specification ↗",()=>{
            if(live() && here().revision===s.revision) load({op:"slice",snapshot:s.revision,anchor:{kind:"file",file:info.specification},line:1});
          }));
          else put(details,"Specification",live()?info.binding.status:"Historical");
        }
        if(info.github) {
          const {repository,commit}=info.github;
          details.append(githubLink("GitHub reference · "+repository+" @ "+short(commit),
            repository+"/commit/"+commit));
        }
      } else if(view.elements.some(row=>row.review)) {
        details.append(element("p","An agent proposed these boundaries from saved evidence. Select a component or connection to review its sources and decisions."));
        for(const row of [...view.elements,...view.edges]) {
          const key=row.id || "@"+row.review.subject;
          details.append(button(row.label+" · "+reviewLabel(row.review.state),()=>select(row,key)));
        }
      } else details.append(element("p","Select a component or relationship to inspect evidence."));
      put(details,"Catalog revision",short(catalog.digest));
      if(view.kind==="platform") put(details,"Runtime","Deployment observation unavailable");
    }
    if(!embedded) tools.append(button("About this view",()=>{expandDetails(true);explain();sharedSelection?.reconcile();}));
    if(selected){
      const follow=button(following?(target?"Following":"Follow paused"):"Follow agent",()=>{following=!following;show(1);});
      follow.disabled=!target&&!following;
      follow.setAttribute("aria-pressed",String(following));
      tools.append(element("p",selected.row.target.agent_instance+" · "+selected.status+" · "+(selected.a?.event.current || "No task reported")),follow);
    }
    const viewport=element("div",""), map=element("div","","diagram "+view.kind);
    viewport.id="viewport";
    viewport.tabIndex=0;
    viewport.append(map);
    surface.append(viewport);

    const cards=new Map(), links=[];
    function select(row,key) {
      inspect(key);
      focus=key;
      sharedSelection?.reconcile();
      locationLabel.textContent=" / "+(row.from?cards.get(row.from).row.label+" → "+cards.get(row.to).row.label:row.label);
      trace(key);
      for(const b of surface.querySelectorAll("[data-key]")) b.setAttribute("aria-pressed",String(b.dataset.key===key));
      details.replaceChildren(element("h2",row.label || row.kind || "Connection"),element("p",view.title));
      if(row.review) {
        const label=reviewLabel(row.review.state)+" · r"+row.review.revision;
        details.append(element("strong",live()?label:"Last known · "+label));
        if(live() && !embedded) showReview(row.review,s);
      }
      put(details,"Evidence",live()?row.binding.status:"Historical · pending verification");
      if (row.source) put(details,"Selector",row.source.path+((row.source.symbol||row.source.resource)?" · "+(row.source.symbol||row.source.resource):""));
      if(row.binding.namespace) put(details,"Namespace",row.binding.namespace);
      if(row.binding.line && live()) {
        const revision=s.revision;
        const anchor={kind:"file",file:row.source.path};
        details.append(button("Inspect source · L"+row.binding.line,()=>{
          if(live() && here().revision===revision) load({op:"slice",snapshot:revision,anchor,resource:row.source.resource,line:row.binding.line});
        }));
        if(!row.source.resource) details.append(button("Map dependencies",()=>{
          if(live() && here().revision===revision) mapSource(anchor);
        }),button("Open code and docs ↗",async()=>{
          if (!live() || here().revision!==revision) return;
          byId("selection").value="both";
          byId("query").value=row.source.path;
          const exact=row.source.symbol ? {kind:"symbol",file:anchor.file,name:row.source.symbol,symbol_kind:row.binding.kind}:anchor;
          current=options(exact,revision);
          await show(2);
        }));
      }
      if (live() && row.binding.line) {
        for (const other of model.views.filter(v=>v!==view)) {
          const linked=equivalents(row,other);
          for (const target of linked) details.append(button(names[other.kind]+" · "+target.label+" ↗",()=>{
            if(!live() || here().revision!==s.revision) return;
            open(other.id,target.id);
          }));
        }
      }
      if(row.opens_view) details.append(button("Open "+lookup(row.opens_view).title+" ↗",()=>open(row.opens_view)));
      if(row.from) put(details,"Relationship",cards.get(row.from).row.label+" → "+cards.get(row.to).row.label);
      if(view.kind==="platform") put(details,"Runtime","Deployment observation unavailable");
      const group=people.filter(item=>matches(item,row));
      if(group.length) details.append(element("h3","Agent focus · "+group.length));
      for(const item of group){
        const action=button(item.row.target.agent_instance+" · "+item.a.event.current,()=>{agent=item.key;following=false;show(0);});
        action.value=item.key;
        details.append(action);
        details.append(element("small",item.a.event.observed?"Host observation · active":"Self-report · active"));
      }
      if (live() && selected?.a && !selected.a.stale && row.id && row.binding.line) {
        details.append(button("Preview direction",()=>direction(selected,s,view,row)));
      }
      put(details,view.id==="review:model"?"Proposal / graph":"Catalog / graph",short(catalog.digest)+" / "+short(s.revision));
    }
    const sequence=view.kind==="sequence";
    const columns=sequence?view.elements.length:Math.min(3,view.elements.length);
    // Keep the arrowhead clear of the selected link's outline between proposal cards.
    const pitch=view.kind==="class"?364:view.id==="review:model"?(embedded?344:300):266;
    const width=columns*pitch+20;
    const height=sequence?146+view.edges.length*80:24+Math.ceil(view.elements.length/columns)*158;
    map.style.width=width+"px";
    map.style.height=height+"px";
    const svg=document.createElementNS("http://www.w3.org/2000/svg","svg");
    svg.setAttribute("viewBox","0 0 "+width+" "+height);
    map.append(svg);
    function path(d,cls=""){
      const p=document.createElementNS(svg.namespaceURI,"path");
      p.setAttribute("d",d);
      p.setAttribute("class",cls);
      svg.append(p);
      return p;
    }
    view.elements.forEach((row,i)=>{
      const col=i%columns, line=Math.floor(i/columns);
      const cx=10+pitch/2+pitch*(line%2?columns-col-1:col), cy=sequence?65:91+158*line;
      const b=button("",()=>select(row,row.id),"entity "+(row.kind==="decision"?"decision":""));
      b.dataset.key=row.id;
      b.append(element("small",row.review ? reviewLabel(row.review.state) : row.binding.namespace || row.kind || (row.source?.symbol?"Declaration":row.source?"File":"Authored")),
        element("strong",row.label+(row.opens_view?" ↗":"")));
      for(const member of [...row.fields,...row.methods]) b.append(element("span",member));
      b.style.left=cx+"px"; b.style.top=cy+"px";
      if(row.source&&!row.binding.line) b.classList.add("unresolved");
      const group=people.filter(item=>matches(item,row));
      if(group.length){
        b.classList.add("activity");
        b.append(element("small","● "+group.length+" active"+(group.includes(selected)?" · "+selected.row.target.agent_instance:"")));
      }
      cards.set(row.id,{row,b,cx,cy});
      map.append(b);
      if(sequence) path("M"+cx+" 100 V"+(height-24),"lifeline");
    });
    view.edges.forEach((row,i)=>{
      const a=cards.get(row.from), b=cards.get(row.to), key="@"+(row.review?.subject ?? i);
      const sy=sequence?158+i*80:a.cy, ey=sequence?sy:b.cy;
      const dx=b.cx-a.cx, dy=ey-sy;
      const bypass=!sequence && dy===0 && Math.abs(dx)>pitch;
      const angle=a===b?Math.PI:bypass?Math.PI/2:Math.atan2(dy,dx);
      const scale=sequence?0:Math.min(b.b.offsetWidth/2/Math.abs(dx||.01),Math.max(36,b.b.offsetHeight/2)/Math.abs(dy||.01));
      const ex=bypass?b.cx:b.cx-dx*scale, end=bypass?ey-b.b.offsetHeight/2:ey-dy*scale;
      const arrow=sign=>" l"+(-11*Math.cos(angle+sign*.5))+" "+(-11*Math.sin(angle+sign*.5));
      const line=bypass?"M"+a.cx+" "+sy+" V"+(sy-60)+" H"+ex+" V"+end:
        a===b?"M"+ex+" "+sy+" h45 v24 h-45":"M"+a.cx+" "+sy+" L"+ex+" "+end;
      const stroke=path(line,row.kind==="return"?"lifeline":"");
      const tip="M"+ex+" "+(end+(a===b?24:0));
      const head=path(tip+arrow(1)+" "+tip+arrow(-1),"arrowhead");
      const label=sequence?(i+1)+". "+row.label:row.label||(dy===0?(dx>0?"→":"←"):dy>0?"↓":"↑");
      const link=button(label,()=>select(row,key),row.review?"connector proposal":"connector");
      link.dataset.key=key;
      link.title=a.row.label+" → "+b.row.label+" · "+label;
      if(row.review) link.title+=" · "+reviewLabel(row.review.state);
      link.setAttribute("aria-label",link.title);
      link.style.left="0px";
      link.style.top="0px";
      map.append(link);
      // Leave the entire 45px self-call visible, including its return arrow.
      // The final participant has room for a label on its left.
      const selfOffset=sequence?(ex+pitch<width?158:-115):137;
      links.push({row,stroke,head,b:link,cx:(a.cx+b.cx)/2+(a===b?selfOffset:0),
        cy:(sy+ey)/2-(sequence?(a===b?12:26):bypass?60:0),dx,dy:sequence||bypass?0:dy});
    });
    function trace(key) {
      const neighbors=new Set();
      for(const {row,b,stroke,head} of links){
        const hit=key===b.dataset.key || key===row.from || key===row.to;
        for(const node of [stroke,head,b]) node.classList.toggle("traced",hit);
        if(hit) {neighbors.add(row.from);neighbors.add(row.to);}
      }
      for(const [id,{b}] of cards) b.classList.toggle("traced",neighbors.has(id) || id===key);
    }
    for(const {b} of [...cards.values(),...links]){
      b.onpointerenter=b.onfocus=()=>trace(b.dataset.key);
      b.onpointerleave=b.onblur=()=>trace(focus);
    }
    for(const {row,b} of cards.values()) if(row.opens_view) b.ondblclick=()=>open(row.opens_view);
    // Crossing edges can share a midpoint. Measure once, then try distinct
    // positions along each path. Dense diagrams retain an accessible list.
    const occupied=Array.from(cards.values(),({cx,cy,b})=>({cx,cy,w:b.offsetWidth,h:b.offsetHeight}));
    const overflow=element("div","","extraLinks");
    for (const {b,cx,cy,dx,dy,w,h} of links.map(link=>({...link,w:link.b.offsetWidth,h:link.b.offsetHeight}))) {
      const shifts=[0,.14,-.14,.24,-.24,.34,-.34];
      const position=shifts.map(t=>({x:cx+dx*t,y:cy+dy*t})).find(({x,y})=>
        x>=w/2 && y>=h/2 && x+w/2<=width && y+h/2<=height &&
        occupied.every(rect=>Math.abs(rect.cx-x)>=(rect.w+w)/2+4 || Math.abs(rect.cy-y)>=(rect.h+h)/2+4));
      if(position){
        b.style.left=position.x+"px";
        b.style.top=position.y+"px";
        occupied.push({cx:position.x,cy:position.y,w,h});
      } else {
        b.textContent=b.title;
        b.className="action";
        b.removeAttribute("style");
        overflow.append(b);
      }
    }
    if(overflow.childElementCount) surface.append(overflow);
    if(!embedded) tools.append(button("Find in diagram",()=>findInDiagram(view,catalog.digest,
      [...cards.values(),...links].map(({row,b})=>({
        title:row.from?b.title:row.label, file:row.source?.path || "",
        key:b.dataset.key,kind:row.from?"Connections":"Components"
      })))));

    const footer=element("footer","");
    footer.append(element("span",live()?"Saved source · "+short(s.revision):"Historical · "+s.status));
    surface.append(footer);
    cameraObserver=camera(viewport,map,footer,width,height,positions.get(viewKey));
    const chosen=cards.get(focus) || links.find(l=>l.b.dataset.key===focus);
    if(chosen){
      select(chosen.row,focus);
      if(following && target) chosen.b.scrollIntoView({block:"nearest",inline:"nearest"});
    }
    else {
      const missing=focus;
      explain();
      if(missing) details.prepend(element("p","Selected element no longer present.","warn"));
    }
  }
  // Timers can be suspended while a tab is hidden. Invalidate before
  // displaying cached overlays and require a new confirmation on return.
  function visibility(){
    stopDrag();
    sharedSelection?.stop();
    progress?.stop();progress=undefined;
    stopHandoff();
    change++;
    clearTimeout(pollTimer);
    clearTimeout(tokenTimer);
    pollController?.abort();
    if(page===3) detailController?.abort();
    for(const s of scopes) s.until=0;
    expire();
    if(!document.hidden) {
      // An aborted request still owns the loop until its finally block runs.
      if(!pollController) poll();
      resumeTokens?.();
    }
  }
  if(embedded) {
    document.body.classList.add("center");
    byId("graphShell").hidden=picker.parentElement.hidden=true;
    byId("bar").hidden=false;
    byId("healthText").textContent="Checking sharing…";
    connectSelection((data,diagram)=>{
      const {model,generation,selection}=data;
      const until=performance.now()+4900;
      if(here()?.model===model) { here().until=until; return; }
      scopes=[{model,catalogId:model,revision:String(generation),status:"Current",alias:"Paired window",until,
        catalog:{model:diagram,digest:model}}];
      focus=(selection.boundary.kind==="relationship"?"@":"")+selection.subject;
      show(1);
    },()=>{
      stopDrag();
      remember();
      finder?.dialog.close();
      scopes=[];
      tools.replaceChildren();
      surface.replaceChildren();
      details.replaceChildren();
      byId("desk").hidden=true;
    });
  } else {
    document.addEventListener("visibilitychange",visibility);
    poll();
  }
}
