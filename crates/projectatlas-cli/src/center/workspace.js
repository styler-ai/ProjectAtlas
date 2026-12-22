"use strict";
// Preserve the text node across unchanged heartbeats, especially for live regions.
function updateLabel(field,text) {
  if(field.textContent!==text) field.textContent=text;
}

function reviewTime(event) {
  return new Date(event.recorded_at*1000).toLocaleString();
}

const reviewTopics={dry:"DRY",yagni:"YAGNI","dead-code":"Dead code",patterns:"Patterns",security:"Security",architecture:"Architecture"};
function reviewTerm(tag) {
  return Object.hasOwn(reviewTopics,tag)?reviewTopics[tag]:tag[0].toUpperCase()+tag.slice(1).replaceAll("-"," ");
}

if (token || embedded) {
  // Update the live region once per change, including the switch to a recovery action.
  const healthText=byId("healthText"), healthStatus=healthText.parentElement;
  const recovery=byId("recovery");
  recovery.remove();
  recovery.hidden=false;
  const nav = document.querySelector("nav"), picker = byId("worktrees");
  const surface = byId("surface"), details = byId("details"), tools = byId("tools");
  const pages = [
    ["Agents & Tasks","Tasks"], ["Architecture"], ["Code & Docs Graph","Graph"],
    ["Token Savings","Savings"], ["Architecture Monitor","Monitor"]
  ];
  let monitorQuery={},findingReturn,monitorPosition,findings,usage,requestedProposal;
  let page = 0, scopes = [], initialized = false, focus, agent, ticket = 0, change = 0;
  let following=false, previousCamera, expiry, pollController, detailController, stack = [], viewId, viewKey;
  let backoff=0, pollTimer, tokenTimer, resumeTokens, pendingAgent, lastRepositorySync;
  let sharedSelection,openQuestion,openApproval,refreshDirection;
  const questions=new Map();
  const rail=element("details","","lanes"), roster=element("summary","Agents");
  rail.append(roster);
  const outline=element("details","","outline");
  const wide=matchMedia("(min-width:1181px)");
  outline.open=wide.matches;
  wide.onchange=()=>{
    outline.open=wide.matches;
    if(!wide.matches) rail.open=false;
  };
  const filterTree=element("input","");
  filterTree.type="search";
  filterTree.placeholder="Filter by name or path";
  filterTree.setAttribute("aria-label","Filter outline");
  const tree=element("ul","");
  outline.append(element("summary","Outline"),filterTree,tree);
  const openBranches=new Set();
  let outlineKey,level,levelOffset=0,selectedComponent,restoreCard,layerGesture;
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
    if(page===0) {
      if(expanded) {
        progress?.resume();
        if(publication?.paused && live()) publication.resume();
      } else publication?.pause();
    }
    toggle.setAttribute("aria-controls",panel.id);
    toggle.setAttribute("aria-expanded",String(expanded));
    toggle.textContent=expanded?"Hide details":"Show details";
  }
  toggle.onclick=()=>expandDetails(toggle.getAttribute("aria-expanded")!=="true");
  // Only deliberate selection reopens a collapsed panel. A passive refresh
  // can restore the same selection without a click.
  for(const container of [surface,canvas,rail]) container.addEventListener("click",event=>{
    // Resizing the diagram between the two clicks would move the branch
    // out from under the pointer. The inspector remains available on demand.
    if(container===rail && page===2 || event.detail && event.target.closest("button")?.ondblclick) return;
    if(event.target.closest("button:is(.agentRow,.lane,[data-key],.dependency,.node,.edge,.result,.metric,.networkFile,.networkEdge)"))
      expandDetails(true);
  },container!==surface);
  let cameraObserver, finder, drag, timeline, toolbarState;
  function toolKey(control) {
    return JSON.stringify([control.tagName,control.className,
      control.dataset.diagram || control.getAttribute("aria-label") || control.textContent]);
  }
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
    timeline?.close();
    sharedSelection?.stop();
    remember();
    change++;
    clearProjection();
    pollController?.abort();
    cancelRead();
    trail.length = 0;
    current = projectPath = renderedRevision = historyRevision = sourceRevision = graphRetry = networkCamera = null;
    reset();
    byId("source").close();
    byId("query").value = "";
    byId("checkout").textContent = "";
    level=undefined;
    levelOffset=0;
    selectedComponent=restoreCard=layerGesture=null;
    monitorQuery={};
    requestedProposal=findingReturn=monitorPosition=findings=usage=null;
    slot = next;
    picker.selectedIndex = slot;
    questions.clear();
    openQuestion=null;
    health();
    viewId = agent = pendingAgent = focus = viewKey = null;
    following=false;
    stack = [];
  }
  async function show(next,refresh=false) {
    remember();
    const changingPage=page!==next;
    if(changingPage || !refresh) restoreCard=null;
    else if(page===1 && surface.contains(document.activeElement))
      restoreCard={key:document.activeElement.dataset.key};
    if(next!==1)requestedProposal=null;
    if(next!==4)updateLabel(byId("monitorStatus"),"");
    if(next!==1 && next!==4) findingReturn=null;
    toggle.hidden=next===4;
    page = next;
    // Pause on a source hint. The existing grant can resume only for the same
    // model and selection within its visibility lease. Never renew while paused.
    if(page!==1 || dependency || (!live() && here()?.status!=="Reconciling")) sharedSelection?.stop();
    if(changingPage) expandDetails(page===1 ? !!(focus || dependency) : page===2 && current?.op==="graph");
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
    if(!refresh || !live() || pendingRead?.revision!==here().revision) cancelRead();
    if(page!==2) graphRetry=null;
    detailController?.abort();
    ticket++;
    byId("graphShell").hidden = page!==2;
    byId("desk").hidden = page===2;
    const [pageName]=pages[page];
    document.title=pageName+" · ProjectAtlas";
    byId("pageTitle").textContent=pageName;
    nav.querySelectorAll(".tab").forEach((b,i)=>b.setAttribute("aria-current",String(i===page)));
    const editing=refresh && page===1 && details.contains(document.activeElement) &&
      document.activeElement.closest(".question")?document.activeElement:null;
    const editingKey=openQuestion;
    const preview=refresh && page===1 && live() && !document.hidden &&
      "showPopover" in surface && surface.querySelector(".architecturePreview:popover-open")?.preview;
    surface.replaceChildren();
    details.replaceChildren();
    const menu=tools.querySelector(".viewOptions");
    const active=tools.contains(document.activeElement)?document.activeElement:null;
    if(!refresh || page!==1) toolbarState=null;
    else if(menu || active) toolbarState={key:viewKey,open:menu?.matches(":popover-open"),focus:active && toolKey(active)};
    tools.replaceChildren();
    rail.hidden=page!==1;
    outline.hidden=true;
    filterTree.oninput=null;
    if (page===0) overview();
    if (page===1) architecture(preview);
    if(editing && editingKey===openQuestion && document.activeElement===document.body){
      const control=[...details.querySelectorAll(".question [aria-label]")].find(el=>
        el.getAttribute("aria-label")===editing.getAttribute("aria-label"));
      if(control && !control.disabled) {
        control.focus({preventScroll:true});
        if(control.setSelectionRange)control.setSelectionRange(editing.selectionStart,editing.selectionEnd);
      }
    }
    if(outline.hidden) tree.replaceChildren();
    if(restoreCard && byId("viewport")) {
      const {key,outlineModel}=restoreCard;
      if(key && document.activeElement===document.body) {
        const card=surface.querySelector('[data-key="'+CSS.escape(key)+'"]');
        if(!outlineModel) card?.focus({preventScroll:true});
        else if(outlineModel===here().model && focus===key) {
          revealItem(card,!wide.matches);
          if(wide.matches) tree.querySelector('.leaf[aria-current="true"]')?.focus({preventScroll:true});
        }
      }
      restoreCard=null;
    }
    if (page<2) updateActivityTimes();
    if (drag && (!refresh || viewKey!==drag.key || !byId("viewport"))) stopDrag();
    sharedSelection?.reconcile();
    if (page===2) {
      graphPeople=agentList();
      updateActivityTimes();
      if (live()) await load(currentRequest(),false);
      else reconcileGraph();
    }
    if (page===3) tokens(false);
    if (page===4) monitor();
  }
  // Continuations are valid on one exact publication. Keep the anchor and
  // filters, never replay a cursor against a newer publication.
  const graphView=request=>["network","graph"].includes(request.op);
  function currentRequest() {
    if (!current) return networkRequest();
    if (!graphView(current) || !live() || current.snapshot===here().revision) return current;
    return {...current,snapshot:here().revision,cursor:undefined};
  }
  function reconcileGraph(redraw=false) {
    const revision = here().revision;
    if (byId("source").open && (!live() || sourceRevision!==revision)) byId("source").close();
    if (pendingRead && (!live() || pendingRead.revision!==revision)) {
      // Preserve a deliberate graph choice across a verification hint. Never
      // reopen a source dialog or replay the interrupted response.
      if(page===2 && !pendingRead.automatic && graphView(pendingRead.request) && pendingRead.request.snapshot===revision)
        graphRetry=pendingRead;
      cancelRead();
    }
    if (page!==2) return;
    if(redraw || !live()) graphPeople=agentList();
    updateActivityTimes();
    if (!live()) {
      if(document.hidden || here().status!=="Reconciling") graphRetry=null;
      suspendGraph("Historical · waiting for checkout verification");
      renderedRevision = null;
    } else if (!pendingRead && renderedRevision!==revision) {
      if (graphRetry?.revision===revision) {
        if(graphRetry.request) return load(graphRetry.request,graphRetry.remember);
        if(performance.now()<graphRetry.after) return;
      }
      trail.length = 0;
      load(currentRequest(),false,true);
    } else if(redraw) graphActivity();
  }
  function setup() {
    initialized = true;
    openMap = mapSource;
    openUsage=(anchor,snapshot,status)=>{
      const selected=()=>page===2 && !pendingRead && status.isConnected && graphContext()===snapshot;
      if(!selected()) return;
      detail({op:"usage",anchor,snapshot},status,result=>{
        if(!selected()) return;
        usage={anchor,snapshot,result};
        findings=null;
        monitorQuery={topic:"dead-code"};
        monitorPosition=null;
        show(4);
      });
    };
    graphContext = () => live() ? here().revision : null;
    graphActivity=markGraph;
    pauseGraph=()=>{if(page===2 && following)stopFollowing();};
    byId("refresh").after(graphFollow);
    canvas.addEventListener("pointerdown",e=>{if(!e.target.closest("button,path"))pauseGraph();});
    canvas.addEventListener("wheel",e=>{if(!e.ctrlKey && !e.metaKey)pauseGraph();},{passive:true});
    canvas.addEventListener("keydown",e=>{
      if([" ","PageUp","PageDown","Home","End","ArrowUp","ArrowDown","ArrowLeft","ArrowRight"].includes(e.key))pauseGraph();
    });
    document.body.classList.add("center");
    nav.hidden = byId("bar").hidden = false;
    // Standalone Graph owns its banner. Inside the Center it describes the graph.
    const graph=byId("graphShell");
    graph.querySelector("main").prepend(graph.querySelector("header"));
    pages.forEach(([name,compact=name],i)=>{
      const b=button("",()=>show(i),"tab");
      b.setAttribute("aria-label",name);
      b.append(element("span",name,"full"),element("span",compact,"short"));
      nav.append(b);
    });
    nav.append(outline,rail);
    picker.disabled=scopes.length===1;
    picker.setAttribute("aria-label","Worktree");
    expandDetails(false);
    scopes.forEach(s=>picker.append(new Option(scopeLabel(s),s.alias)));
    picker.onchange = () => {agentFilter=null; changeScope(picker.selectedIndex); show(page);};
    show(0);
  }
  function scopeLabel(s) {
    if(scopes.length===1) return s.checkout || "Local checkout";
    return s.checkout && s.checkout!==s.alias ? s.alias+" · "+s.checkout : s.alias;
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
    const s=here(),current=live(),message=s.status+(!current && s.revision?" · Historical":"");
    if(!current && timeline?.open) {
      if(s.status==="Reconciling") timeline.suspend();
      else timeline.close();
    }
    const label=current?healthText:recovery;
    updateLabel(label,message);
    if(label.parentElement!==healthStatus) healthStatus.replaceChildren(label);
    const help=byId("recoveryHelp");
    if(!current) updateLabel(help,recoveryHint(s));
    else if(help.matches(":popover-open")) help.hidePopover();
    const health=byId("health");
    health.classList.toggle("warn",!current);
    refreshDirection?.();
    if(health.title!==(s.revision || "")) health.title=s.revision || "";
    openApproval?.refresh();
  }
  function expire() {
    let expired = false;
    for (const s of scopes) {
      if (s.status==="Current" && performance.now()>=s.until) {
        s.status="Disconnected";
        expired=true;
      }
    }
    if (expired) {health(); reconcileGraph(); if (page===4) monitor(); else if(page<2) show(page,true);}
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
        result.checkouts[i]={alias:row.alias,checkout:row.checkout,status:"Reconciling"};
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
        result.checkouts[i]={alias:row.alias,checkout:row.checkout,status:"Reconciling"};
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
      if (result.graphOnly) {
        repeat=false;
        document.removeEventListener("visibilitychange",visibility);
        byId("graphShell").querySelector("header").append(byId("bar").querySelector(".appearanceTrigger"));
        load(find(),false);
        return;
      }
      if(result.checkouts.some(row=>row.pages)) {
        let invalidated=false;
        for(const [i,row] of result.checkouts.entries()) {
          const old=scopes[i];
          if(old?.status==="Current" && (row.status!=="Current" || old.id!==row.id || old.activityId!==row.activityId)) {
            old.status="Reconciling";
            invalidated=true;
          }
        }
        if(invalidated) {health();reconcileGraph();if(page===4) monitor(); else if(page<2) show(page,true);}
        await completeWorkspace(result,control);
        if(generation!==change) return;
      }
      const prior=here();
      let redraw = false;
      scopes = result.checkouts.map((data,i)=>{
        const old = scopes[i] || {};
        const s = {...old,...data,reason:data.reason,scope:data.scope,diagram:data.diagram,until:sampled+2000-(data.age||0)};
        if(initialized && s.checkout!==old.checkout) updateLabel(picker.options[i],scopeLabel(s));
        if (data.catalog) {
          s.catalogId = data.model;
          if(data.catalog.hasProposals && !old.catalog?.hasProposals && !old.extra) s.extra={trail:[null]};
        }
        if(data.catalog && old.model!==data.model && old.extra) {
          // A cursor or list of subjects from the previous publication cannot select a new page.
          s.extra=data.catalog.hasProposals?{trail:[null]}:null;
        } else if(data.status==="Current" && old.extra?.catalog && data.diagram!==old.extra.catalog.digest) {
          s.extra={trail:old.extra.trail,subjects:old.extra.subjects};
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
      else if(page===4 && (here().revision!==prior?.revision || here().model!==prior?.model || here().status!==prior?.status || here().compacted!==prior?.compacted)) monitor();
      else if (page<2) updateActivityTimes();
      if(timeline?.open && live() && (here().status!==prior?.status ||
         here().compacted!==prior?.compacted || here().model!==prior?.model))
        timeline.refresh();
      health();
      reconcileGraph(redraw);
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
        const status=s.status!=="Current"?"Historical":a?.state??"Unavailable";
        rows.push({row,i,a,status,key:JSON.stringify([i,row.target,row.revision,a?.session])});
      }
    });
    return rows;
  }
  function activityTargets(item) {
    const s=here();
    if(item?.i===slot && item.status==="active" && live() && s.catalogId===s.model && s.activityId!==undefined &&
        s.diagram===s.extra?.catalog?.digest) return item.a?.targets;
  }
  // Project confirmed targets onto this view. Ancestor counts are display-only,
  // never evidence that a worker edited a parent or a similarly named checkout.
  function activityMap(people,view,hierarchy) {
    const visible=new Set(view.elements.map(row=>row.id));
    const groups=new Map(), locations=new Map();
    for(const person of people) {
      const match=activityTargets(person)?.find(t=>t.view===view.id);
      if(!match) continue;
      const seen=new Set();
      for(let id=match.node;id && !seen.has(id);id=hierarchy?.items.get(id)?.review?.parent) {
        seen.add(id);
        if(!groups.has(id)) groups.set(id,[]);
        groups.get(id).push(person);
        if(visible.has(id) && !locations.has(person)) locations.set(person,id);
      }
    }
    return {groups,locations};
  }
  // Manual exploration stops camera motion without invalidating the reader's inspector.
  function stopFollowing() {
    if(!following) return;
    following=false;
    for(const item of document.querySelectorAll(".followed")) {
      item.classList.remove("followed");
      item.removeAttribute("aria-description");
    }
    if(page===2){savedGraph=null;markGraph();return;}
    const follow=tools.querySelector(".followAgent");
    if(follow) {
      follow.textContent="Follow agent";
      follow.removeAttribute("title");
      follow.setAttribute("aria-pressed","false");
      follow.disabled=!surface.querySelector(".entity.tracked");
    }
  }
  function locate(item) {
    const targets=activityTargets(item);
    return targets?.find(t=>t.view===viewId) ?? targets?.[0];
  }
  const reference=ref=>agentReference(ref,scopeLabel(here()));
  let agentFilter=null,byWorktree=false;
  const rosterModel=()=>agentRoster(assignments(),scopes.map(scopeLabel),agentFilter,byWorktree);
  function openAssignment(item) {
    changeScope(item.i);
    agent=item.key;
    following=false;
    show(0);
    expandDetails(true);
  }
  function controls(model) {
    function apply(filter) {
      agentFilter=filter;
      if(filter?.slot!==undefined) changeScope(filter.slot);
      const next=rosterModel();
      if(next.root) {changeScope(next.root.i);agent=next.root.key;}
      else if(!next.visible.some(item=>item.key===agent)) agent=null;
      following=false;
      show(page);
      if(page===0 && next.root) expandDetails(true);
      byId("desk").querySelector(".rosterControls select")?.focus({preventScroll:true});
      if(page===1 || page===2) rail.querySelector(".rosterControls select")?.focus({preventScroll:true});
    }
    return rosterControls(model,apply,group=>{byWorktree=group;apply(null);});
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
    const model=rosterModel();
    const rows=model.visible;
    tools.append(controls(model));
    renderAgentRows(surface,model,agent,openAssignment);
    if(agentFilter && !rows.length) surface.append(element("p","No current assignment matches this filter.","notice"));
    for (const s of scopes) {
      if (!s.assignments?.rows.length || s.assignments?.truncated || s.status!=="Current")
        surface.append(element("p",scopeLabel(s)+" · "+(s.status!=="Current"?s.status:s.assignments?.truncated?"Additional agents omitted":"No shared assignments"),"notice"));
    }
    const selected=rows.find(x=>x.key===agent);
    if (!selected) {
      progress?.stop();progress=undefined;
      handoffKey=undefined;
      stopHandoff();
      details.append(element("h2",scopeLabel(here())),element("p",agent?"Previous assignment is historical. Select its current revision.":"Select an assignment to inspect its scope and published handoff."));
      put(details,"Architecture",here().catalog?.status || here().status);
      details.append(button("Open architecture ↗",()=>show(1)));
      return;
    }
    const {row}=selected;
    details.append(element("h2",row.target.agent_instance));
    details.append(element("small",row.target.assignment+" · "+row.status+" · r"+row.revision));
    const parent=selected.parent;
    if(parent) details.append(button("Parent · "+row.parent.agent_instance,()=>{agentFilter=null;openAssignment(parent);}));
    else if(row.parent)put(details,"Parent",row.parent.agent_instance);
    const {a,status}=selected;
    if(a){
      const {branch,check,blocker}=a.event;
      const recent=status==="active" || status==="idle";
      details.append(element("h3",recent?(status==="active"?"Active":"Idle"):"Last report"));
      if(a.event.current) details.append(taskDetail(a.event.current,selected,true));
      else details.append(element("p",status==="idle"?"No active task":"Unavailable"),taskOrigin(selected));
      const target=locate(selected);
      if(target) details.append(button("Show in architecture ↗",()=>{viewId=target.view;focus=target.node;show(1);}));
      else details.append(element("small",a.event.file?"No current exact mapping":"No location reported"));
      if(branch || check || blocker) {
        const report=element("div","","agentReport");
        if(a.event.current) report.append(taskOrigin(selected));
        if(branch) report.append(element("p","Reported branch · "+branch));
        if(check) report.append(element("p","Last check · "+check.name+" · "+(check.passed?"Passed":"Failed"),check.passed?"":"warn"));
        if(blocker) report.append(element("p","Blocked · "+blocker,"warn"));
        details.append(report);
      }
      if(a.event.open.length) details.append(element("h3",(recent?"Next":"Previously open")+" · "+a.event.open.length));
      for(const task of a.event.open) details.append(taskDetail(task,selected,false));
    } else put(details,"Host activity","No current task or open task list reported.");
    if(live())showTasks(row);
    if(row.initiative) details.append(element("h3","Issue or task"),reference(row.initiative));
    if(row.scope.length) details.append(element("h3","Shared scope"),...row.scope.map(reference));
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
    const feedback=element("p","","warn");
    feedback.setAttribute("role","status");
    feedback.hidden=true;
    panel.append(element("summary","Task progress"),body,feedback);
    details.append(panel);
    const checkout=slot;
    const watch=progress={agent,panel,stop};
    let subscription,timer,control,known,expiry;
    const selected=()=>progress===watch && page===0 && slot===checkout && watch.agent===agent && panel.open && !details.hidden && !document.hidden && live();
    const send=(action,fields,ctrl=new AbortController())=>api({op:"tasks",action,...fields},ctrl,checkout);
    const revoke=ref=>send("revoke",{window:ref.window,key:ref.key}).catch(()=>{});
    function stop(){
      clearTimeout(timer);timer=undefined;
      clearTimeout(expiry);
      control?.abort();
      control=known=undefined;
      if(subscription) revoke(subscription);
      subscription=undefined;
      feedback.hidden=true;
      body.replaceChildren();
    }
    function render(data){
      const expanded=new Set([...body.querySelectorAll("details[open]")].map(node=>node.dataset.change));
      body.replaceChildren();
      if(data.revoked){subscription=undefined;feedback.hidden=true;}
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
        if(list.rows.length) {
          const snapshot=here().revision;
          group.append(button("Open checklist",()=>{
            if(selected() && here().revision===snapshot)
              load({op:"slice",snapshot,anchor:{kind:"file",file:list.path},line:1});
          }));
        }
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
      const current=()=>control===request && selected() && here().model===model;
      const loadTasks=()=>send("read",{assignment,model,known,key:subscription?.key,refresh},request);
      if(refresh){
        feedback.hidden=false;
        feedback.textContent="Requesting issue refresh…";
      }
      try{
        const data=await loadTasks().catch(async error=>{
          if(!refresh || error.status!==409 || !current()) throw error;
          await new Promise(resolve=>setTimeout(resolve,300));
          if(!current()) throw error;
          return loadTasks();
        });
        if(!current())return;
        if(refresh) feedback.hidden=true;
        if(data.stamp!==known){render(data);known=data.stamp;}
        clearTimeout(expiry);
        expiry=setTimeout(()=>{known=undefined;body.textContent="Task sources unconfirmed.";},2000);
      }catch{
        if(control===request && !known)body.textContent="Rechecking task sources…";
      }finally{
        clearTimeout(timeout);
        if(refresh && control===request && !feedback.hidden)
          feedback.textContent="Issue refresh unconfirmed. Try again.";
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
      if(publication.paused && !details.hidden) publication.resume();
      return;
    }
    const watch=publication={node:element("div","Checking publication…","handoff")};
    watch.node.setAttribute("role","region");
    watch.node.setAttribute("aria-label","Published handoff");
    const request={op:"handoff",target:row.target,revision:row.revision};
    const selected=()=>publication===watch && page===0 && agent===handoffKey && !details.hidden && !document.hidden && live();
    const clear=()=>{
      clearTimeout(watch.expiry);
      watch.stamp=watch.content=undefined;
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
          watch.content=handoffContent(data.handoff,scopeLabel(here()));
          watch.stamp=data.stamp;
        }
        const remaining=started+2000-performance.now();
        if(control.signal.aborted || remaining<=0) throw Error("Confirmation expired");
        if(watch.node.firstChild!==watch.content) watch.node.replaceChildren(watch.content);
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
    if(details.hidden) watch.pause();
    else refresh();
  }
  // Activity heartbeats never trigger an assessment or a Monitor read.
  function monitor(next=monitorQuery) {
    const {model,status}=here();
    // A save can produce several pending frames. Only a rendered report owns reading position.
    const learn=next.status==="observed";
    const switching=learn!==(monitorQuery.status==="observed");
    function rememberReport(keepDraft=true) {
      const filters=surface.querySelector(".monitorFilters form");
      return {
        selected:surface.contains(document.activeElement)?document.activeElement.dataset.control:null,
        expanded:new Set([...surface.querySelectorAll("details[open]")].map(node=>node.dataset.subject)),
        draft:filters && keepDraft?new FormData(filters):null,
        top:window.scrollY
      };
    }
    if(surface.querySelector(".monitor .ledger")) monitorPosition=rememberReport(next===monitorQuery || switching);
    if(switching){
      if(learn)findings={query:monitorQuery,position:monitorPosition};
      monitorPosition=learn?null:findings?.position;
      if(!learn)findings=null;
    }
    const {selected,expanded=new Set(),top=0,draft}=monitorPosition || {};
    findingReturn=null;
    const announcement=byId("monitorStatus");
    tools.replaceChildren();
    if(!live()) {
      detailController?.abort();
      ticket++;
      const notice=status+" · waiting for verified evidence";
      surface.replaceChildren(element("p",notice,"notice"));
      updateLabel(announcement,scopeLabel(here())+", "+notice);
      return;
    }
    updateLabel(announcement,"");
    if(usage && usage.snapshot!==here().revision) usage=null;
    monitorQuery=next;
    if(next.at) tools.append(element("strong","History · r"+next.at),button("Return to Live",()=>monitor({...next,at:undefined,after:undefined})));
    else tools.append(learn?button("Back to findings",()=>monitor(findings?.query ?? {})):
      button("Learn",()=>monitor({status:"observed"})));
    const panel=element("div","","monitor");
    surface.replaceChildren(panel);
    detail({op:"monitor",model,query:next},panel,report=>{
      if(!live() || here().model!==model) return;
      const summary=renderMonitor(panel,report,next,monitor,reviewLabel,(row,action)=>{
        requestedProposal=action==="review"?{index:slot,subject:row.subject,model}:null;
        findingReturn={model,subject:row.subject,discuss:action==="discuss",revision:row.revision,context:row.assessment.finding,locate:true};
        openQuestion=null;
        monitorPosition=rememberReport();
        dependency=null;
        focus=(row.relationship?"@":"")+row.subject;
        viewId="review:model";
        selectedComponent=null;
        level=null;
        levelOffset=0;
        stack=[];
        following=false;
        if(here().catalog?.hasProposals) here().extra={trail:[null]};
        window.scrollTo(0,0);
        show(1);
      },usage,()=>show(2));
      for(const row of panel.querySelectorAll("details")) row.open=expanded.has(row.dataset.subject);
      if(draft) for(const field of panel.querySelectorAll(".monitorFilters [name]")) {
        if(draft.has(field.name)) field.value=draft.get(field.name);
      }
      if(selected && document.activeElement===document.body)
        panel.querySelector('[data-control="'+CSS.escape(selected)+'"]')?.focus({preventScroll:true});
      if(switching || selected || expanded.size) window.scrollTo(0,top);
      // A focused row can sit below the fold of its rebuilt, scrollable table.
      if(panel.contains(document.activeElement))
        document.activeElement.closest(".changeTable tr")?.scrollIntoView({block:"nearest",inline:"nearest"});
      updateLabel(announcement,scopeLabel(here())+", "+summary);
    },true);
  }
  function tokens(repository,range="7d") {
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
    for(const period of ["7d","30d","","day","week","month","year"]) {
      const option=element("option",period.endsWith("d")?period.slice(0,-1)+" days":period?"By "+period:"All time");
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
        const interval=range.endsWith("d")?{days:parseInt(range,10)}:{range:range||undefined};
        const {synchronized_at,missing,...r}=await api({op:"tokens",repository,...interval},control);
        if(id!==ticket || control.signal.aborted) return;
        const fingerprint=JSON.stringify(r);
        if(synchronized_at) lastRepositorySync=new Date(synchronized_at*1000).toLocaleTimeString();
        stamp.textContent=!repository ? "Read "+new Date().toLocaleTimeString() :
          missing.length ? "Partial · "+missing.join(", ")+" unavailable · "+
            (lastRepositorySync?"Last full sync "+lastRepositorySync:"No full sync this session") :
          "Synced "+lastRepositorySync;
        if(previous===fingerprint) return;
        const focused=surface.contains(document.activeElement)?document.activeElement:null;
        const open=surface.querySelector(".dayInfo details[open]");
        if(!r.days || previous===undefined) policy();
        surface.replaceChildren();
        if(r.days) {
          calendar(r);
          if(!details.hidden) surface.querySelector(".metric").onclick();
        } else render(r);
        previous=fingerprint;
        if(open) surface.querySelector(".dayInfo details")?.setAttribute("open","");
        if(focused) {
          const key=["period","source","metric"].find(k=>focused.dataset[k]);
          const restore=key?surface.querySelector("[data-"+key+"='"+CSS.escape(focused.dataset[key])+"']"):
            surface.querySelector(focused.matches("summary")?".dayInfo summary":focused.closest(".trend")?".heading>button":".metric");
          restore?.focus({preventScroll:true});
        }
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
    function explainMetric(r,name,explain) {
      details.replaceChildren(element("h2",name),element("p",explain));
      put(details,"Estimator",r.estimator);
      const policy=r.average_policy;
      put(details,"Policy",policy.directory_walk_baseline_percent+"% of folder baseline · "+
        policy.atlas_payload_percent+"% of Atlas payload");
      put(details,"Evidence",policy.evidence);
      put(details,"Retained detail",r.detail_availability);
      put(details,"Attribution","Unavailable by agent");
    }
    const fmt=n=>n.toLocaleString();
    const pct=n=>n==null?"—":n.toLocaleString(undefined,{style:"percent",maximumFractionDigits:1});
    const date=(iso,options={day:"numeric",month:"short"})=>new Date(iso).toLocaleDateString(undefined,{...options,timeZone:"UTC"});
    let mode="saved",table=false,selectedDay,selectedSource;
    function calendar({overview:r,days,start,through,baseline,sources}) {
      const root=element("div","","savings");
      surface.append(root);
      const heading=element("div","","savingsHead");
      const scope=repository?"Repository":scopeLabel(here());
      heading.append(element("p",scope+" · "+date(start*1000)+" – "+date(through*1000)+" UTC · Local estimates, separate from provider billing"));
      root.append(heading);
      const card=(title,cls="")=>{
        const box=element("div","","ledger "+cls);
        if(title) box.append(element("h2",title));
        root.append(box);
        return box;
      };
      const total=card("","total");
      const headline=button("Estimated tokens avoided · deduplicated",()=>{
        explainMetric(r,"Average tokens avoided","Uses the running baseline. Earlier calls can affect adjustments recorded in these days.");
      },"metric");
      headline.append(element("strong",r.calls?fmt(r.average_tokens_avoided):"—",r.average_tokens_avoided<0?"negative":""));
      if(r.calls) headline.append(element("span",fmt(r.measured_tokens_saved)+" measured · "+
        fmt(r.average_modeled_tokens_avoided)+" modeled"));
      total.append(headline);
      if(!r.calls) {
        total.append(element("p","No retained activity in this range. Try 30 days or All time to check earlier records."));
        return;
      }
      if(baseline>0) {
        const rate=r.average_tokens_avoided/baseline;
        total.append(element("b",pct(Math.abs(rate))+(rate<0?" estimated increase":" estimated reduction"),rate<0?"warn":""));
      }
      const stats=element("div","","ledgerStats");
      for(const [name,n] of [["Without Atlas",baseline],["With Atlas",r.estimated_with_projectatlas],
        ["Maximum estimate",r.maximum_tokens_avoided],["Calls",r.calls]]) {
        const stat=element("div",name,"stat");
        stat.append(element("strong",fmt(n)));
        stats.append(stat);
      }
      total.append(stats);
      const trend=card("","trend");
      const controls=element("div","","heading");
      const tabs=element("div","","switcher");
      const swap=button(table?"Chart":"Table",()=>{table=!table;draw();},"choice");
      controls.append(element("h2","Daily trend"),tabs,swap);
      for(const key of ["saved","rate","calls"]) {
        const tab=button(key[0].toUpperCase()+key.slice(1),()=>{mode=key;draw();},"choice");
        tab.dataset.metric=key;
        tabs.append(tab);
      }
      const plot=element("div","","plot"),info=element("div","","dayInfo");
      info.setAttribute("aria-live","polite");
      trend.append(controls,element("small","Daily estimates are gross. The total above adjusts for overlap. Gaps mean no retained data."),plot,info);
      const history=new Map(days.map(day=>[day.period,day]));
      const dates=[];
      for(let t=start;t<=through;t+=86400) dates.push(new Date(t*1000).toISOString().slice(0,10));
      const gross=day=>"Gross estimate · "+fmt(Math.abs(day.saved))+(day.saved<0?" extra tokens":" tokens saved");
      function select(day) {
        selectedDay=day.period;
        for(const b of plot.querySelectorAll("button[data-period]"))
          b.setAttribute("aria-pressed",String(b.dataset.period===selectedDay));
        const label=date(day.period)+" · "+gross(day);
        info.replaceChildren(element("b",label,day.saved<0?"warn":""),
          element("p",fmt(day.baseline)+" baseline − "+fmt(day.emitted)+" emitted = "+fmt(day.saved)+" · "+pct(day.rate)+" · "+callCount(day.calls)),
          element("p",fmt(day.measured)+" measured · "+fmt(day.modeled)+" modeled"));
        const extra=element("details","");
        extra.append(element("summary","Categories and confidence"));
        for(const bucket of day.categories)
          extra.append(element("p",category(bucket)+" · "+callCount(bucket.calls)+" · "+fmt(bucket.estimated_saved)+" tokens · "+
            bucket.baseline_kind.replaceAll("_"," ")+" · "+bucket.confidence));
        info.append(extra);
      }
      function dayButton(day,text,cls,label=text) {
        const b=button(text,()=>select(day),cls);
        b.dataset.period=day.period;
        b.title=day.period+" · "+gross(day)+" · "+pct(day.rate)+" · "+callCount(day.calls);
        b.setAttribute("aria-label",[label,b.title].filter(Boolean).join(" · "));
        return b;
      }
      function draw() {
        for(const tab of tabs.children) tab.setAttribute("aria-pressed",String(tab.dataset.metric===mode));
        swap.textContent=table?"Chart":"Table";
        tabs.hidden=table;
        plot.replaceChildren();
        if(table) {
          const grid=element("table","");
          const row=grid.createTHead().insertRow();
          for(const label of ["Day (UTC)","Measured","Modeled","Saved","Rate","Calls"]) row.append(element("th",label));
          const body=grid.createTBody();
          for(const key of dates) {
            const day=history.get(key),line=body.insertRow(),cell=line.insertCell();
            if(day) cell.append(dayButton(day,date(key),"choice"));
            else cell.textContent=date(key);
            for(const column of ["measured","modeled","saved","rate","calls"])
              line.insertCell().textContent=!day?"—":column==="rate"?pct(day.rate):fmt(day[column]);
          }
          plot.append(grid);
        } else drawChart(plot,dates,history,dayButton);
        select(history.get(selectedDay)||days.at(-1));
      }
      draw();
      function composition(title,a,b,first,second,foot) {
        const box=card(title,"composition");
        if(a>=0 && b>=0 && a+b>0) {
          const bar=element("div","","mix");
          const measured=element("span","");
          measured.style.width=100*a/(a+b)+"%";
          bar.append(measured);
          box.append(bar);
        }
        box.append(element("p",fmt(a)+" "+first,"observed"),element("p",fmt(b)+" "+second,"modeled"),element("small",foot));
      }
      composition("Savings composition",r.measured_tokens_saved,r.average_modeled_tokens_avoided,
        "measured","modeled after adjustments",fmt(r.legacy_gross_estimated_saved)+" gross · "+fmt(r.repeated_baselines_deduped)+" repeated baselines · "+
        r.average_policy.directory_walk_baseline_percent+"% of folder baseline");
      composition(fmt(r.likely_file_reads_avoided)+" likely reads avoided",r.observed_file_read_replacements,r.modeled_file_reads_avoided,
        "observed replacements","modeled reads","Confidence · "+r.read_avoidance_confidence.replaceAll("_"," "));
      if(sources.length) {
        const box=card("Where savings came from"),note=element("p","","dayInfo");
        const peak=Math.max(1,...sources.map(row=>Math.abs(row.tokens)));
        const choose=row=>{
          selectedSource=row.label;
          for(const b of box.querySelectorAll("button")) b.setAttribute("aria-pressed",String(b.dataset.source===row.label));
          note.textContent=row.meaning+" · "+callCount(row.steps);
        };
        box.append(element("small","Estimated allocation across the selected range."));
        for(const row of sources) {
          const b=button(row.label,()=>choose(row),"sourceBar");
          b.dataset.source=row.label;
          const bar=element("span","",row.tokens<0?"overhead":"");
          bar.style.width=100*Math.abs(row.tokens)/peak+"%";
          b.append(bar,element("b",fmt(row.tokens)));
          box.append(b);
        }
        box.append(note);
        choose(sources.find(r=>r.label===selectedSource)||sources[0]);
      }
      root.append(element("small","Retained activity · "+(r.calibration?"Tokenizer audit available":"No tokenizer audit in this report")+
        ". The maximum is an alternative estimate."));
    }
    function drawChart(plot,dates,history,dayButton) {
      const rate=mode==="rate",week=dates.length===7;
      const compact=n=>rate?pct(n):n.toLocaleString("en",{notation:"compact",maximumFractionDigits:1});
      const value=day=>day?.[mode];
      const values=Array.from(history.values(),value).filter(n=>n!=null);
      if(!values.length) {
        plot.append(element("p","No rate is available without a baseline."));
        return;
      }
      const top=Math.max(0,...values),bottom=Math.min(0,...values);
      const step=Math.pow(10,Math.floor(Math.log10((top-bottom||1)/4)));
      // A reduction stops at 100%. Overhead can exceed the entire baseline.
      const tick=rate?Math.max(1,Math.ceil(-bottom))/4:Math.max(1,Math.ceil((top-bottom||1)/4/step)*step);
      const high=rate?1/tick:Math.ceil(top/tick)||1,low=Math.floor(bottom/tick);
      const y=n=>100*(high-n/tick)/(high-low);
      const chart=element("div","","daily"+(week?" week":""));
      for(let mark=low;mark<=high;mark++) {
        const rule=element("div","","rule"+(mark?"":" zero"));
        rule.append(element("span",compact(mark*tick)));
        rule.style.top=y(mark*tick)+"%";
        chart.append(rule);
      }
      let path="",connect=false,split=false,net=false;
      for(const [index,key] of dates.entries()) {
        const day=history.get(key),n=value(day);
        const caption=week || index%7===0?date(key,week?{weekday:"short"}:{month:"numeric",day:"numeric"}):"";
        const label=week && n!=null?caption+" "+compact(n):caption;
        const b=day?dayButton(day,"","day",label):element("div","","day gap");
        chart.append(b);
        if(caption) b.append(element("span",caption+" ","dayLabel"));
        if(n==null) {
          connect=false;
          continue;
        }
        const add=(cls,from,to)=>{
          if(from===to) return;
          const part=element("span","",cls);
          part.style.top=y(Math.max(from,to))+"%";
          part.style.height=Math.abs(y(to)-y(from))+"%";
          b.append(part);
        };
        if(rate) {
          path+=(connect?"L":"M")+100*(index+.5)/dates.length+" "+y(n)+" ";
          connect=true;
          const dot=element("span","","dot");
          dot.style.top=y(n)+"%";
          b.append(dot);
        } else if(mode==="saved" && day.measured>=0 && day.modeled>=0 && day.measured+day.modeled===n) {
          split=true;
          add("bar",0,day.measured);
          add("bar model",day.measured,n);
        } else {
          if(n>=0 && mode==="saved") net=true;
          add("bar "+(n<0?"overhead":"net"),0,n);
        }
        if(week) {
          const label=element("b",compact(n),n<0?"warn":"");
          label.style.top=y(n)+"%";
          b.append(label);
        }
      }
      if(rate) {
        const svg=document.createElementNS("http://www.w3.org/2000/svg","svg");
        svg.setAttribute("viewBox","0 0 100 100");
        svg.setAttribute("preserveAspectRatio","none");
        svg.setAttribute("aria-hidden","true");
        const line=document.createElementNS(svg.namespaceURI,"path");
        line.setAttribute("d",path);
        svg.append(line);
        chart.append(svg);
      }
      plot.append(chart);
      const legend=element("div","","chartKey");
      if(split) legend.append(element("span","Measured compression","observed"),element("span","Modeled navigation","modeled"));
      if(net) legend.append(element("span","Net total · mixed contributions","net"));
      if(mode==="saved" && bottom<0) legend.append(element("span","Net overhead","warn"));
      if(mode!=="saved") legend.append(element("span",rate?"Gross savings rate":"Calls","observed"));
      plot.append(legend);
    }
    function render(r) {
      if(repository || scopes.length>1) surface.append(element("h2",
        repository?"Retained repository totals":scopeLabel(here())+" · local events"));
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
          explainMetric(r,name,explain);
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
    const destination=[scopeLabel(s),who.agent_instance,who.assignment+" r"+selected.row.revision,
      view.title,row.label,short(s.revision)].join(" · ");
    const note=element("textarea","");
    note.maxLength=1000;
    note.setAttribute("aria-label","Instruction");
    note.placeholder="Write a review instruction…";
    const permission=steeringKey();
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
    const copy=button("Copy handoff",()=>copyHandoff(copy,destination+"\n"+note.value,modal));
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
  let graphPeople=[],savedGraph;
  const graphFollow=button("Follow agent",()=>{
    if(following){
      const prior=savedGraph;
      stopFollowing();
      if(prior?.camera && (prior.camera===networkCamera || prior.camera===current?.view)){
        Object.assign(prior.camera,{x:prior.x,y:prior.y});
        if(prior.camera===drawing?.camera) drawing.paint();
      }
      if(prior?.view===current && prior.layout===current?.view?.layout && !canvas.querySelector(".networkPlot"))
        canvas.scrollTo(prior.left,prior.top);
      return;
    }
    if(!live())return;
    if(!wide.matches)rail.open=false;
    following=true;
    markGraph();
  },"followAgent");
  graphFollow.hidden=true;

  // Join only the current, visible roster to exact indexed file identities.
  // A symbol needs the same verified declaration as the architecture overlay.
  function markGraph(){
    if(page!==2)return;
    const verified=live() && renderedRevision===here().revision && !canvas.inert && here().activityId!==undefined;
    const selected=graphPeople.find(item=>item.key===agent);
    if(verified && (!selected || selected.status==="idle"))following=false;
    const workers=new Map();
    if(verified)for(const item of graphPeople){
      const event=item.a?.event;
      if(item.status!=="active" || !event?.file || event.symbol && !activityTargets(item)?.length)continue;
      if(!workers.has(event.file))workers.set(event.file,[]);
      workers.get(event.file).push(item);
    }
    let marker;
    for(const node of canvas.querySelectorAll("[data-graph-file]")){
      const {graphFile,graphSymbol}=node.dataset;
      const active=node.hidden?[]:(workers.get(graphFile)||[]).filter(item=>!graphSymbol || item.a.event.symbol===graphSymbol);
      const tracked=active.includes(selected);
      if(tracked)marker??=node;
      node.classList.toggle("activity",active.length>0);
      node.classList.toggle("followed",following && tracked);
      if(active.length){
        node.dataset.workers=active.length;
        node.setAttribute("aria-description",(following && tracked?"Following "+selected.row.target.agent_instance+" · ":"")+"Active · "+active.map(item=>item.row.target.agent_instance).join(", "));
      } else {
        delete node.dataset.workers;
        node.removeAttribute("aria-description");
      }
    }
    const lane=rail.querySelector('.lane[aria-pressed=true]');
    lane?.classList.toggle("followed",following && !!marker);
    graphFollow.hidden=!selected || !current || !graphView(current);
    graphFollow.disabled=!marker && !following;
    graphFollow.setAttribute("aria-pressed",String(following));
    updateLabel(graphFollow,following?(marker?"Following":"Follow paused"):"Follow agent");
    graphFollow.title=selected?selected.row.target.agent_instance:"";
    graphFollow.setAttribute("aria-description",graphFollow.title);
    if(!following){savedGraph=null;return;}
    if(!marker)return;
    const camera=marker.closest(".networkPlot") && drawing?.camera;
    if(camera){
      if(savedGraph?.camera!==camera)savedGraph={...savedGraph,camera,x:camera.x,y:camera.y};
      drawing.center();
    } else {
      const layout=current.view?.layout;
      if(savedGraph?.view!==current || savedGraph.layout!==layout)
        savedGraph={...savedGraph,view:current,layout,left:canvas.scrollLeft,top:canvas.scrollTop};
      const frame=canvas.getBoundingClientRect(),box=marker.getBoundingClientRect();
      canvas.scrollBy(box.left-frame.left+(box.width-canvas.clientWidth)/2,box.top-frame.top+(box.height-canvas.clientHeight)/2);
    }
  }

  function agentList() {
    const model=rosterModel();
    const rows=model.visible;
    const previous=rail.contains(document.activeElement)?document.activeElement.dataset.lane:null;
    const top=nav.scrollTop;
    rail.hidden=!rows.length && !agentFilter;
    const activeCount=rows.filter(item=>item.status==="active").length;
    const title=agentFilter?"Filtered agents":"Agents";
    updateLabel(roster,activeCount?title+" · "+activeCount+" active":title);
    for(const lane of rail.querySelectorAll(".lane,.rosterControls")) lane.remove();
    rail.append(controls(model));
    for(const item of rows) {
      const {row,key,i,a,status}=item;
      const scope=scopes[i];
      const b=button("",()=>{
        const same=i===slot;
        changeScope(i);
        if(page===2){
          agent=key;
          following=false;
          savedGraph=null;
          if(!same)show(2);
          else {graphPeople=agentList();markGraph();updateActivityTimes();}
          return;
        }
        clearProjection();
        // Before the first proposal page loads the lane still points into the authored diagram.
        if(!here().diagram && locate(item)) here().extra=null;
        agent=key;
        pendingAgent=focus?null:key;
        following=false;
        show(1);
      },"lane");
      b.dataset.lane=key;
      b.setAttribute("aria-pressed",String(key===agent));
      const target=locate(item) ?? a?.targets?.[0];
      const model=scope.extra?.catalog?.model || scope.catalog?.model;
      const view=target && model?.views?.find(v=>v.id===target.view);
      const label=view?.elements.find(el=>el.id===target.node)?.label;
      const location=scope.status!=="Current"?"Historical":page===2?(a?.event.file || "No focus"):
        label || (target?"Mapped":a?.ambiguous?"Ambiguous":a?.event.file?"Unmapped":"No focus");
      b.append(element("b",row.target.agent_instance),element("span",a?.event.current || "No task reported"),
        element("small",scopeLabel(scope)+" · "+scope.status+" · "+location));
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
    return rows.filter(item=>item.i===slot);
  }
  // One bounded, checkout-local dependency map. A source publication
  // invalidates both the relation page and its exact source selectors.
  let dependency, projection, projectionRead, projectionRetry, selectedDependency;
  function clearProjection() {
    projectionRead?.abort();
    clearTimeout(projectionRetry);
    dependency=projection=projectionRead=selectedDependency=null;
  }
  async function copyHandoff(copy,text,parent) {
    try{await navigator.clipboard.writeText(text);copy.textContent="Copied";}
    catch{
      const manual=parent.querySelector(".manualCopy") || element("textarea","","manualCopy");
      manual.readOnly=true;
      manual.setAttribute("aria-label","Copy manually");
      manual.value=text;
      parent.append(manual);
      manual.select();
    }
  }
  function mapSource(anchor) {
    clearProjection();
    dependency=anchor;
    following=false;
    show(1);
  }
  function sourceMap(people) {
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
    const rows=people.filter(item=>item.status==="active");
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
      put(details,"Graph",scopeLabel(s)+" · "+short(revision));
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
  function camera(pane,map,footer,width,height,saved,entry,marker,step) {
    let restingLeft,restingTop,frameWidth,frameHeight;
    const percent=element("span","","magnification");
    const scale=()=>Number(map.style.zoom || 1);
    const center=()=>[pane.clientWidth/2,pane.clientHeight/2];
    function setScale(z) {
      map.style.zoom=z;
      percent.textContent=Math.round(z*100)+"%";
    }
    // Browser scroll events are asynchronous, including those from scrollTo.
    function move(x,y) {
      pane.scrollTo(x,y);
      restingLeft=pane.scrollLeft;
      restingTop=pane.scrollTop;
      frameWidth=pane.clientWidth;
      frameHeight=pane.clientHeight;
    }
    function fit(all=false) {
      pane.classList.remove("manual");
      pane.classList.toggle("overview",all);
      map.style.margin="";
      const z=Math.min(1,(pane.clientWidth-4)/width,(pane.clientHeight-4)/height);
      // Only an explicit overview trades readable labels for the entire extent.
      const readable=!all && z<.8;
      setScale(readable?Math.max(.85,Math.min(1,(pane.clientWidth-4)/width)):z);
      move(0,0);
      if(readable)reveal(entry);
    }
    function reveal(node) {
      if(!node) return;
      const frame=pane.getBoundingClientRect(),box=node.getBoundingClientRect();
      const x=box.left-frame.left, y=box.top-frame.top;
      // Leave space for the selection and Follow rings.
      const inset=9*scale();
      if(x<inset || x+box.width>pane.clientWidth-inset || y<inset || y+box.height>pane.clientHeight-inset)
        move(pane.scrollLeft+x+(box.width-pane.clientWidth)/2,pane.scrollTop+y+(box.height-pane.clientHeight)/2);
    }
    function place(z,x,y,margin) {
      // Use the same dimensions as zoom's anchor calculation. Switching to
      // manual scale can add non-overlay scrollbars on either axis.
      const [cx,cy]=center();
      pane.classList.remove("overview");
      pane.classList.add("manual");
      setScale(z);
      map.style.margin=margin ?? (cy/z+"px "+cx/z+"px");
      move(x,y);
    }
    function zoom(value,point=center()) {
      const [cx,cy]=center(), [x,y]=point;
      const frame=pane.getBoundingClientRect(), box=map.getBoundingClientRect();
      const z=Math.min(3,Math.max(Math.min(.35,scale()),value));
      const ratio=z/scale();
      place(z,cx+(frame.left+x-box.left)*ratio-x,cy+(frame.top+y-box.top)*ratio-y);
    }
    const overview=()=>fit(true);
    footer.addEventListener("click",event=>{if(!event.target.closest(".ask"))stopFollowing();},true);
    pane.addEventListener("click",stopFollowing);
    footer.append(percent,button("−",()=>zoom(scale()/1.2)),button("+",()=>zoom(scale()*1.2)),button("Fit",overview));
    pane.setAttribute("role","region");
    pane.setAttribute("aria-label",(step?"Components. Scroll up over a component to open it and down to return.":"Diagram. Wheel over an item to zoom.")+
      " Drag the background to pan. Plus and minus zoom, arrows scroll and zero fits.");
    pane.addEventListener("wheel",e=>{
      if(e.ctrlKey || e.metaKey || e.shiftKey || !e.deltaY) return;
      const card=e.target.closest(".branchCard")?.firstElementChild || e.target.closest(".entity");
      if(card && card.scrollHeight>card.clientHeight) return;
      e.preventDefault();
      if(!card) return;
      const delta=e.deltaY*(e.deltaMode===1?16:e.deltaMode===2?pane.clientHeight:1);
      if(step) return step(card.dataset.key,delta,e.timeStamp);
      stopFollowing();
      const rect=pane.getBoundingClientRect();
      zoom(scale()*Math.exp(-Math.max(-.4,Math.min(.4,delta*.002))),[e.clientX-rect.left,e.clientY-rect.top]);
    },{passive:false});
    pane.onkeydown=e=>{
      if(e.ctrlKey || e.altKey || e.metaKey) return;
      if(e.key.startsWith("Arrow") || [" ","PageUp","PageDown","Home","End","0","+","=","-"].includes(e.key)) stopFollowing();
      if(e.key==="0") overview();
      else if(["+","=","-"].includes(e.key)) zoom(scale()*(e.key==="-"?1/1.2:1.2));
      else return;
      e.preventDefault();
    };
    // A native scrollbar, touch pan or keyboard scroll is also a user position.
    pane.onscroll=()=>{
      // Resizing can clamp scroll offsets before ResizeObserver runs.
      if(!pane.isConnected || pane.clientWidth!==frameWidth || pane.clientHeight!==frameHeight ||
         (pane.scrollLeft===restingLeft && pane.scrollTop===restingTop)) return;
      stopFollowing();
      if(!pane.classList.contains("manual")) zoom(scale());
    };
    if(drag) pane.classList.add("dragging");
    pane.onpointerdown=e=>{
      if(e.isPrimary && !e.target.closest("button")) stopFollowing();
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
    function layout() {
      if(!pane.clientWidth || !pane.clientHeight) return;
      const manual=pane.classList.contains("manual");
      if(!manual) fit(pane.classList.contains("overview"));
      else move(pane.scrollLeft,pane.scrollTop);
      if(following) reveal(marker);
      else if(!manual) reveal(map.querySelector('[aria-pressed=true]'));
    }
    if(saved==="overview") pane.classList.add("overview");
    else if(saved) place(saved.scale,saved.left,saved.top,saved.margin);
    layout();
    const observer=new ResizeObserver(layout);
    observer.observe(pane);
    return {reveal,disconnect:()=>observer.disconnect()};
  }
  // Keep the search draft across live updates. Resolve a choice against the
  // currently displayed catalog, never the buttons that opened the dialog.
  // Styles describe the author's intent. Evidence, activity and selection have separate cues.
  const linkStyles={
    directed:{name:"Directed link",tip:"filled"},
    call:{name:"Call",tip:"filled"},
    dependency:{name:"Contract dependency",line:"dashed",tip:"open"},
    association:{name:"Association",line:"dotted"},
    request:{name:"Request",tip:"filled"},
    return:{name:"Return",line:"dashed",tip:"open"},
    async:{name:"Async message",tip:"open"},
    implements:{name:"Implementation",line:"dashed",tip:"triangle"},
    generalization:{name:"Generalization",tip:"triangle"}
  };
  function linkStyle(view,edge) {
    const kind=edge.kind;
    if(view.kind==="sequence") {
      if(!kind || kind==="request") return linkStyles.request;
      if(kind==="return" || kind==="async") return linkStyles[kind];
    } else if(view.kind==="class" || ["system","flow","landscape"].includes(view.kind)) {
      if(kind==="dependency" || kind==="association") return linkStyles[kind];
      if(view.kind==="class" && (kind==="implements" || kind==="generalization")) return linkStyles[kind];
      if(kind==="call") return linkStyles.call;
    }
    return linkStyles.directed;
  }
  function diagramPath(svg,d,cls) {
    const p=document.createElementNS(svg.namespaceURI,"path");
    p.setAttribute("d",d);
    p.setAttribute("class",cls);
    svg.append(p);
    return p;
  }
  function drawConnection(svg,d,x,y,angle,style) {
    const stroke=diagramPath(svg,d,"connection "+(style.line || "solid"));
    if(!style.tip) return {stroke};
    const wing=sign=>[x-11*Math.cos(angle+sign*.5),y-11*Math.sin(angle+sign*.5)].join(" ");
    const shape="M"+wing(1)+" L"+x+" "+y+" L"+wing(-1)+(style.tip==="open"?"":" Z");
    const head=diagramPath(svg,shape,"arrowhead");
    head.dataset.tip=style.tip;
    return {stroke,head};
  }
  function diagramKey(view) {
    const key=element("details","","diagramKey");
    key.append(element("summary","Diagram key"));
    for(const style of new Set(view.edges.map(edge=>linkStyle(view,edge)))) {
      const row=element("div","");
      const sample=document.createElementNS("http://www.w3.org/2000/svg","svg");
      sample.setAttribute("viewBox","0 0 56 18");
      sample.setAttribute("aria-hidden","true");
      drawConnection(sample,"M2 9 H52",52,9,0,style);
      row.append(sample,element("span",style.name));
      key.append(row);
    }
    return key;
  }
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
      revealItem(currentItem,true);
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
    dialog.append(element("h2","Find in "+view.title),header);
    if(view.edges.length) dialog.append(diagramKey(view));
    dialog.append(results);
    dialog.onclose=()=>{if(finder===state) finder=null;dialog.remove();};
    search();
    document.body.append(dialog);
    dialog.showModal();
    query.focus();
  }
  // A grant belongs to this dialog alone. Keep a refused draft editable and
  // never forward its contents until the operator explicitly confirms it.
  function shareReview({record,can_decide},s,title,guide) {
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
    let highlightKey=target;
    let highlighted=false;
    const consent=element("label","");
    const allow=element("input","");
    allow.type="checkbox";
    consent.append(allow,"Allow one highlight in this window");
    const connections=guide?.edges.filter(edge=>edge.review && (edge.from===subject || edge.to===subject)) || [];
    const pathLabel=element("label","Highlight target");
    pathLabel.hidden=true;
    const path=element("select","");
    if(connections.length) {
      const name=id=>guide.elements.find(row=>row.id===id).label;
      path.add(new Option(title,""));
      for(const edge of connections) {
        path.add(new Option(name(edge.from)+" → "+name(edge.to)+" · "+edge.label,edge.review.subject));
      }
      pathLabel.append(path,element("small","Choosing a connection also shares its endpoints, status and first source path."));
      allow.onchange=()=>{pathLabel.hidden=!allow.checked;};
    }
    const connect=button(guide?"Share selection now":"Share this review",async()=>{
      if(!valid()){state.textContent="The model changed. Reopen the current review.";return;}
      connect.disabled=true;
      try{
        const edge=allow.checked && connections.find(row=>row.review.subject===path.value)?.review;
        highlightKey=edge?"@"+edge.subject:target;
        allow.disabled=path.disabled=true;
        binding=await send("share",{model:s.model,subject,revision,highlight_allowed:guide?allow.checked:undefined,
          connection:edge?{subject:edge.subject,revision:edge.revision}:undefined});
        if(!modal.open){revoke();return;}
        connect.hidden=true;
        consent.hidden=true;
        pathLabel.hidden=true;
        close.textContent="Stop sharing";
        await check();
      }catch{connect.disabled=allow.disabled=path.disabled=false;state.textContent="Could not share. Check the connection and current revision.";}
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
      if(highlighted && valid()) highlightNode()?.classList.add("guided");
    }
    const highlightNode=()=>surface.querySelector('[data-key="'+CSS.escape(highlightKey)+'"]');
    const close=button("Close",stop);
    // Acknowledge the original element only after it has painted in the visible viewport.
    async function paint(id) {
      const node=highlightNode();
      const current=()=>modal.open && valid() && !document.hidden && page===1 && focus===target &&
        node?.isConnected && node.dataset.key===highlightKey;
      if(!current()) return;
      node.classList.add("guided");
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
      if(!current()) return;
      const box=node.getBoundingClientRect();
      if(!node.contains(document.elementFromPoint(box.x+box.width/2,box.y+box.height/2))) {
        state.textContent="The target is outside the visible diagram. Bring it into view to confirm.";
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
    modal.append(element("h2",title),element("p",scopeLabel(s)+" · "+subject+" · r"+revision),state);
    if(guide) modal.append(consent,pathLabel);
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
      missing_evidence:"Evidence missing",pending:"Pending review",in_review:"In review",observed:"Observed",
      needs_reassessment:"Needs reassessment",awaiting_decision:"Awaiting decision",
      awaiting_verification:"Awaiting checks",verified:"Verified",failed:"Checks failed",
      exception:"Accepted exception",deferred:"Deferred",dismissed:"Dismissed"
    }[state] || "Review unavailable";
  }
  // Reuse only the open inspector. Activity-only redraws do not reread evidence.
  let inspected;
  function openProposal(data,s,scope,assessment){
    const index=slot,model=s.model;
    const people=assignments().filter(p=>p.i===index && p.a?.apply && ["active","idle"].includes(p.status));
    const availability=()=>slot!==index || (live() && here().model!==model)?
      "Evidence changed. Reopen the proposal to review it.":live()?"":"Waiting for current evidence.";
    const request=(action,key,fields)=>{
      if(slot!==index || (["preview","confirm"].includes(action) && availability()))
        throw Error("Scope unavailable");
      return api({op:"apply",action,key,...fields,...(action==="preview"?{model}:{})},
        {signal:AbortSignal.timeout(3000)},index);
    };
    const opened=reviewProposal(data,{scope,assessment,people,preferred:people.find(p=>p.key===agent)?.a.session,
      availability,request,copy:copyHandoff,destination:[scopeLabel(s),"r"+data.record.revision].filter(Boolean).join(" · ")});
    openApproval=opened;
    opened.modal.addEventListener("close",()=>{if(openApproval===opened)openApproval=undefined;},{once:true});
  }
  function showReview(link,s,view) {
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
      if(pairing) panel.append(button("Share selection",()=>shareReview(data,s,scope.title,view)),
        button("Review with host",()=>shareReview(data,s,scope.title)));
      else panel.append(element("small","No host connected · local review only"));
      const last=events.findLast(e=>e.request.change.action==="assess");
      if(last) {
        const {assessment}=last.request.change;
        put(panel,last.request.evidence_revision===record.evidence_revision?"Assessment":"Previous assessment",assessment.finding);
        panel.append(element("small",last.reviewer.target.agent_instance+" · "+reviewTime(last)));
        put(panel,"Recommendation",assessment.recommendation);
        put(panel,"Alternatives",assessment.alternatives);
        if(assessment.outcome?.kind==="finding")
          put(panel,"Impact and confidence",assessment.outcome.impact+" · "+assessment.outcome.confidence);
        if(assessment.tags.length) panel.append(element("small",assessment.tags.map(reviewTerm).join(" · ")));
      }
      for(const event of events) {
        const action=event.request.change;
        const prior=event.request.evidence_revision!==record.evidence_revision?"Previous ":"";
        if(action.action==="decide") put(panel,prior+"Decision · "+action.disposition,action.reason);
        else if(action.action==="verify") put(panel,prior+(action.passed?"Checks passed":"Checks failed"),action.summary);
        else continue;
        panel.append(element("small",reviewTime(event)+" · r"+event.revision));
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
      panel.append(sources,element("small","Proposed by "+proposal.reviewer.target.agent_instance+" · "+reviewTime(proposal)));
      if(record.missing) panel.append(element("p",record.missing+" references unavailable","warn"));
      if(data.can_apply || data.has_delivery) {
        const open=()=>openProposal(data,s,scope,last?.request.change.assessment);
        panel.prepend(button(data.can_apply?"Review proposal":"Approved work",open));
        if(requestedProposal?.subject===subject && requestedProposal.model===s.model && requestedProposal.index===slot){
          requestedProposal=null;
          open();
        }
      }
    }
    if(inspected?.model===s.model && inspected.data.record.subject===subject && inspected.data.record.state===link.state) render(inspected.data);
    else detail({op:"review",subject,revision,model:s.model},panel,render,true);
  }
  function refreshTargets() {
    // A pending heartbeat describes the previous page. Ask for its replacement immediately.
    here().activityId=undefined;
    change++;
    clearTimeout(pollTimer);
    if(pollController) pollController.abort();
    else poll();
  }
  // Only the active page lives in a window. An intervening publication invalidates its links.
  function browseProposals(trail) {
    here().extra=trail.length?{trail}:null;
    here().activityId=undefined;
    viewId=focus=null;
    level=undefined;
    levelOffset=0;
    following=false;
    stack=[];
    show(1);
  }
  // Page titles and explicit boundaries separately. Only the visible diagram
  // is hydrated with verified evidence and eligible for sharing.
  function readOutline(s) {
    const panel=element("section","");
    surface.append(panel);
    const entries=[];
    function read(after) {
      detail({op:"reviewOutline",model:s.model,id:s.id,after},panel,result=>{
        if(!live() || here().model!==s.model || here().id!==s.id) return;
        entries.push(...result.entries);
        if(result.next_after && entries.length<result.outline_limit) {read(result.next_after);return;}
        here().directory={model:s.model,entries,limit:result.diagram_limit,partial:!!result.next_after};
        show(1,true);
      },true);
    }
    read(null);
  }
  function pageControls(s,catalog,hierarchy) {
    const trail=s.extra?.trail || [];
    if(!hierarchy && !catalog?.model && s.catalog?.hasProposals) {
      tools.append(trail.length?button("Authored diagrams",()=>browseProposals([])):
        button("Agent proposals",()=>browseProposals([null])));
    }
    if(hierarchy?.subjects) {
      const {offset,limit,total}=hierarchy;
      if(offset) tools.append(button("Previous subjects",()=>changeLevel(level,null,offset-limit)));
      if(offset+limit<total) tools.append(button("Next subjects",()=>changeLevel(level,null,offset+limit)));
      if(total>limit) tools.append(element("small",`${offset+1}–${Math.min(offset+limit,total)} of ${total}`));
      return;
    }
    const first=s.catalog?.hasProposals?1:0;
    if(trail.length>first) tools.append(button("Previous subjects",()=>browseProposals(trail.slice(0,-1))));
    if(trail.length>first+1) tools.append(button("First subjects",()=>browseProposals(first?[null]:[])));
    if(catalog?.next_after) tools.append(button("Next subjects",()=>browseProposals([...trail.slice(-11),catalog.next_after])));
  }
  // A level filters the published diagram. It never rewires connections through ancestors.
  function componentLevel(model,directory) {
    const items=new Map();
    for(const entry of directory?.entries || []) if(entry.boundary.kind==="component")
      items.set(entry.subject,{id:entry.subject,label:entry.title,review:entry.boundary,source:{path:entry.source}});
    for(const row of model.elements) items.set(row.id,row);
    const branches=new Map();
    for(const row of items.values()) {
      const parent=items.get(row.review?.parent);
      if(!parent && row.review?.parent) continue;
      if(!branches.has(parent)) branches.set(parent,[]);
      branches.get(parent).push(row);
    }
    const roots=branches.get(undefined) || [];
    const top=roots.length===1 && branches.has(roots[0]) ? roots[0] : undefined;
    const path=row=>{
      const labels=[];
      while(row && labels.length<items.size) {
        labels.unshift(row.label);
        const parent=row.review?.parent;
        row=items.get(parent);
        if(parent && !row) labels.unshift("Parent unavailable");
      }
      return labels.join(" / ");
    };
    // A link inside a collapsed branch belongs at the deeper endpoint's level.
    function contains(ancestor,id) {
      for(let depth=0;id && depth<items.size;depth++) {
        id=items.get(id)?.review?.parent;
        if(id===ancestor) return true;
      }
      return false;
    }
    const selected=items.get(focus);
    if(findingReturn?.locate && !directory?.partial){
      // Prefer the caller unless it contains the other endpoint.
      const id=findingReturn.subject;
      const link=directory?.entries.find(row=>row.subject===id)?.boundary ||
        model.edges.find(row=>row.review?.subject===id);
      const anchor=selected || (link && items.get(contains(link.from,link.to)?link.to:link.from));
      if(anchor)level=anchor.review.parent ?? (anchor===top?null:undefined);
      findingReturn.locate=false;
    }
    // Follow an explicit reparenting of the selected component, never a matching label.
    if(!directory?.partial && level!==null && selected && selectedComponent?.id===focus &&
       selected.review.parent!==selectedComponent.parent) {
      level=selected.review.parent ?? (selected===top?null:undefined);
      levelOffset=0;
    }
    // A retired last child closes this branch. Stay with its parent instead of
    // flattening every remaining layer into a misleading view of that branch.
    if(!directory?.partial && level && (!items.has(level) || !branches.has(items.get(level)))) {
      const parent=items.get(level);
      level=parent?.review.parent ?? (parent===top?null:undefined);
      levelOffset=0;
    }
    const owner=directory?.partial?undefined:level===undefined?top:items.get(level);
    const members=branches.get(owner);
    const direct=level!==null && members && branches.size>1 ? new Set(members.map(r=>r.id)) : null;
    const connected=({from,to})=>direct.has(from) && !contains(from,to) || direct.has(to) && !contains(to,from);
    const related=row=>direct && !direct.has(row.id);
    const children=row=>row && !directory?.partial && !related(row) && branches.get(row);
    const result={view:model,branches,owner,top,path,items,related,children};
    if(directory && !directory.partial) {
      const keys=directory.entries.filter(({subject,boundary})=>!direct || direct.has(subject) ||
        boundary.kind==="relationship" && connected(boundary)).map(row=>row.subject);
      const limit=directory.limit;
      const chosen=focus?keys.indexOf(focus.replace(/^@/,"")):-1;
      const offset=chosen>=0?Math.floor(chosen/limit)*limit:levelOffset<keys.length?levelOffset:0;
      return {...result,subjects:keys.slice(offset,offset+limit),limit,offset,total:keys.length};
    }
    if(direct && !directory) {
      const edges=model.edges.filter(connected);
      const visible=new Set(direct);
      for(const edge of edges) {visible.add(edge.from);visible.add(edge.to);}
      result.view={...model,elements:model.elements.filter(row=>visible.has(row.id)),edges};
    }
    return result;
  }
  function changeLevel(id,selection=null,offset=0) {
    sharedSelection?.stop();
    following=false;
    level=id;
    levelOffset=offset;
    focus=selection;
    if(!selection) expandDetails(false);
    show(1);
  }
  function revealItem(card,transferFocus) {
    if(!card) return;
    const pane=card.closest("#viewport");
    if(pane) cameraObserver.reveal(card);
    if(transferFocus) card.focus({preventScroll:true});
    (pane || card).scrollIntoView({block:"nearest",inline:"nearest"});
  }
  function bindOutline(view,hierarchy,key,select,groups,tracked) {
    if(outlineKey!==key) {
      openBranches.clear();
      if(hierarchy?.top) openBranches.add(hierarchy.top.id);
      filterTree.value="";
      outlineKey=key;
    }
    outline.hidden=false;
    // A published diagram has an ordered list, not inferred containment.
    const {branches,path,items}=hierarchy || {
      branches:new Map([[undefined,view.elements]]),path:row=>row.label,items:new Map()
    };
    function reveal(row) {
      const visited=new Set();
      while(row && !visited.has(row)) {
        visited.add(row);
        openBranches.add(row.id);
        row=items.get(row.review?.parent);
      }
    }
    if(hierarchy?.owner && hierarchy.owner!==hierarchy.top) reveal(hierarchy.owner);
    function render() {
      const term=filterTree.value.trim().toLowerCase();
      const active=tree.contains(document.activeElement)?document.activeElement:null;
      const id=active?.dataset.subject;
      const key=active?.className;
      const fragment=document.createDocumentFragment();
      function append(parent,list) {
        for(const row of branches.get(parent) || []) {
          const item=element("li","");
          const children=element("ul","");
          if(branches.has(row) && (term || openBranches.has(row.id))) append(row,children);
          if(term && !children.childElementCount && ![path(row),row.source?.path].some(v=>v?.toLowerCase().includes(term))) continue;
          if(branches.has(row) && (!term || children.childElementCount)) {
            children.hidden=!term && !openBranches.has(row.id);
            const toggle=button(children.hidden?"›":"⌄",()=>{
              if(children.hidden) openBranches.add(row.id); else openBranches.delete(row.id);
              render();
            },"branch");
            toggle.setAttribute("aria-label",(children.hidden?"Expand ":"Collapse ")+row.label);
            toggle.setAttribute("aria-expanded",String(!children.hidden));
            toggle.disabled=!!term;
            toggle.dataset.subject=row.id;
            item.append(toggle);
          }
          const pick=button(row.label,()=>{
            reveal(items.get(row.review?.parent));
            stopFollowing();
            filterTree.value="";
            if(hierarchy && (hierarchy.related(row) || !view.elements.includes(row))) changeLevel(row.review?.parent ?? (hierarchy.top===row?null:undefined),row.id);
            else {select(row,row.id);render();}
            if(!wide.matches) outline.open=false;
            const card=surface.querySelector('[data-key="'+CSS.escape(row.id)+'"]');
            if(card) revealItem(card,!wide.matches);
            else restoreCard={key:row.id,outlineModel:here().model};
          },"leaf");
          pick.dataset.subject=row.id;
          pick.title=path(row);
          const active=groups.get(row.id);
          if(active) {
            pick.append(element("span","● "+active.length,"workerCount"));
            pick.title+=" · "+active.length+" active";
          }
          if(following && row.id===tracked) {
            pick.classList.add("followed");
            pick.setAttribute("aria-description","Following agent");
          }
          pick.setAttribute("aria-label",hierarchy?path(row):"Locate "+row.label);
          pick.setAttribute("aria-current",String(row.id===focus));
          item.append(pick);
          if(children.childElementCount) item.append(children);
          list.append(item);
        }
      }
      append(undefined,fragment);
      if(!fragment.childElementCount) fragment.append(element("li","No matches in this view"));
      tree.replaceChildren(fragment);
      if(id) (Array.from(tree.querySelectorAll("button")).find(b=>b.dataset.subject===id && b.className===key) || filterTree).focus({preventScroll:true});
    }
    filterTree.oninput=render;
    render();
  }
  // Historical boundaries are read-only. Keep the live map, focus and camera underneath.
  function openHistory() {
    if(!live() || embedded || timeline) return;
    sharedSelection?.stop();
    following=false;
    const index=slot, modal=timeline=element("dialog","","timeline");
    modal.setAttribute("aria-label","Architecture history");
    const header=element("div","","historyTools");
    const title=element("h2","Architecture history");
    const list=element("div","","revisions");
    const report=element("div","","recorded");
    const change=element("h3","");
    change.setAttribute("role","status");
    change.tabIndex=-1;
    const detail=element("div","");
    const body=element("div","","historyBody");
    body.append(list,report);
    const exit=button("Return to Live",()=>modal.close());
    header.append(title,exit);
    report.append(change,detail);
    const playback=element("div","","playback");
    const seek=element("input","");
    seek.type="range";
    seek.min="0";
    seek.setAttribute("aria-label","Revision on this page");
    const stamp=element("span","");
    let revisions=[],playing=false,gapInPage=false,timer;
    function pause() {
      clearTimeout(timer);
      playing=false;
      play.textContent="Play page";
    }
    const play=button("Play page",()=>{
      if(playing)return pause();
      playing=true;
      play.textContent="Pause";
      const index=revisions.indexOf(selectedAt);
      showModel(revisions[index+1] ?? revisions[0],null,true);
    },"");
    function preview(index) {
      seek.value=String(index);
      stamp.textContent="r"+revisions[index];
      seek.setAttribute("aria-valuetext","Revision "+revisions[index]);
    }
    seek.onpointerdown=pause;
    seek.oninput=()=>{pause();preview(seek.valueAsNumber);};
    seek.onchange=()=>showModel(revisions[seek.valueAsNumber]);
    playback.append(play,seek,stamp);
    playback.hidden=true;
    modal.append(header,playback,body);
    document.body.append(modal);
    let read;
    const resize=new ResizeObserver(()=>{
      list.querySelector('[aria-pressed="true"]')?.scrollIntoView({block:"nearest"});
    });
    resize.observe(list);
    modal.onclose=()=>{
      pause();
      resize.disconnect();
      read?.abort();
      modal.remove();
      timeline=null;
      tools.querySelector(".historyButton")?.focus({preventScroll:true});
    };
    modal.showModal();
    const names={added:"Added",revised:"Revised",retired:"Retired",claimed:"Review started",assessed:"Assessed",decided:"Decision",checked:"Checks"};
    async function fetchHistory(input,render,retry=true) {
      read?.abort();
      const request=read=new AbortController();
      const valid=()=>modal.open && !request.signal.aborted && index===slot;
      try {
        const response=await api({op:"reviewHistory",model:here().model,...input},
          {signal:AbortSignal.any([request.signal,AbortSignal.timeout(6000)])},index);
        if(valid() && live()) render(response);
        else if(valid()) health();
      } catch(error) {
        if(!valid()) return;
        if(retry && error.status===409) {
          // A live publication may have changed between the workspace and this read.
          await new Promise(resolve=>setTimeout(resolve,150));
          if(valid() && live()) return fetchHistory(input,render,false);
        }
        if(!valid()) return;
        pause();
        play.disabled=true;
        change.textContent="History unavailable";
        detail.replaceChildren(element("p","Check this checkout and revision."),
          button("Try again",()=>fetchHistory(input,render)));
      }
    }
    const label=row=>names[row.change.action]+" · "+row.title;
    const evidence={indexed:"Evidence matches this index",changed:"Evidence changed",missing:"Evidence missing",pruned:"Source metadata removed",recorded:"Recorded only",unknown:"Original index unknown"};
    let selectedAt,selectedPage;
    function showModel(at,after=null,automatic=false) {
      if(!automatic)pause();
      const position=revisions.indexOf(at);
      playback.hidden=revisions.length<2 || position<0;
      if(!playback.hidden)preview(position);
      selectedAt=at;
      selectedPage=after;
      for(const row of list.querySelectorAll("[data-revision]")) row.setAttribute("aria-pressed",String(row.dataset.revision===at));
      if(!list.contains(document.activeElement))
        list.querySelector('[aria-pressed=true]')?.scrollIntoView({block:"nearest"});
      if(detail.contains(document.activeElement)) change.focus({preventScroll:true});
      change.textContent="Reading revision "+at+"…";
      detail.replaceChildren();
      fetchHistory({at,after},({event,previous,entries,next_after,names:namesById})=>{
        const placement=where=>where.kind==="relationship"?namesById[where.from]+" → "+namesById[where.to]:
          where.parent?"In "+namesById[where.parent]:"";
        change.textContent="r"+at+" · "+label(event);
        const actor=event.agent?"Agent "+event.agent:
          event.change.action==="checked"?"Verifier":
          ["decided","retired"].includes(event.change.action)?"Architect":"";
        const source=event.origin?.checkout;
        const publication=event.origin?"Index "+event.origin.generation:"";
        detail.append(element("p",[actor,reviewTime(event),publication,evidence[event.evidence] || "Recorded only"].filter(Boolean).join(" · ")));
        if(source) detail.append(element("p",[source.branch || "Detached",source.commit?.slice(0,10) || "No commit",source.dirty?"Local changes":"No reported changes"].join(" · "),"checkoutStamp"));
        if(event.change.reason) detail.append(element("p",(event.change.disposition?event.change.disposition+" · ":"")+event.change.reason));
        if(event.change.action==="checked") detail.append(element("p",event.change.passed?"Checks passed":"Checks failed"));
        if(previous) {
          detail.append(element("p","Before · "+previous.title+" · "+(placement(previous.boundary)||"Top level")));
          const prior=previous.decision;
          if(prior) detail.append(element("p","Earlier decision · r"+prior.revision+" · "+prior.disposition+" · "+prior.reason));
        }
        detail.append(element("small","Recorded boundaries only"));
        const rows=element("ul","");
        for(const item of entries) {
          const line=element("li","");
          const where=placement(item.boundary);
          line.title=item.subject;
          if(item.subject===event.subject) line.dataset.changed="";
          line.append(element("strong",item.title));
          if(item.evidence!=="indexed" && evidence[item.evidence] && item.evidence!==event.evidence) line.append(element("small",evidence[item.evidence]));
          if(where) line.append(element("span",where));
          rows.append(line);
        }
        if(!entries.length) detail.append(element("p","No components remained."));
        detail.append(rows);
        if(after) detail.append(button("First components",()=>showModel(at)));
        if(next_after) detail.append(button("More components",()=>showModel(at,next_after)));
        report.scrollTop=0;
        play.disabled=gapInPage;
        // Only a completed read schedules another frame. Never cross a gap,
        // silently fetch another page or skip a revision on a slow checkout.
        if(playing) {
          const next=revisions[position+1];
          if(!next)pause();
          else timer=setTimeout(()=>{
            if(!modal.open || !live() || index!==slot)return pause();
            showModel(next,null,true);
          },1800);
        }
      });
    }
    const cursors=[null];
    modal.suspend=()=>{
      pause();
      playback.hidden=true;
      read?.abort();
      updateLabel(change,"Verifying checkout…");
      detail.replaceChildren();
    };
    modal.refresh=()=>changes(selectedAt,selectedPage);
    function changes(at,after) {
      pause();
      playback.hidden=true;
      const paging=list.contains(document.activeElement);
      if(paging) change.focus({preventScroll:true});
      list.replaceChildren(element("p","Reading changes…"));
      detail.replaceChildren();
      change.textContent="";
      fetchHistory({before:cursors.at(-1)},({entries,next_before,gap,incomplete,segments,compacted_through})=>{
        list.replaceChildren();
        revisions=entries.map(row=>row.revision).reverse();
        seek.max=String(Math.max(0,revisions.length-1));
        gapInPage=gap;
        play.disabled=gap;
        if(gap) list.append(element("p",incomplete.length?"Missing context for r"+incomplete.join(", r"):"Some revisions are unavailable.","warn"));
        if(compacted_through!=="0") list.append(element("p","Source metadata removed through r"+compacted_through+"."));
        if(cursors.length>1) list.append(button("Newer changes",()=>{cursors.pop();changes();}));
        for(const row of entries) {
          const pick=button(label(row),()=>showModel(row.revision));
          pick.dataset.revision=row.revision;
          pick.prepend(element("small","r"+row.revision));
          list.append(pick);
          if(segments.includes(row.revision)) list.append(element("small","Checkout context changed"));
        }
        if(next_before) list.append(button("Older changes",()=>{cursors.push(next_before);changes();}));
        list.scrollTop=0;
        if(entries.length) showModel(at || entries[0].revision,after);
        if(paging && document.activeElement===change)
          list.querySelector("button")?.focus({preventScroll:true});
      });
    }
    changes();
  }
  function startArchitecture(s,catalog) {
    const panel=element("div","","firstMap");
    surface.append(panel);
    if(!live() || s.catalogId!==s.model || embedded) {
      panel.append(element("p",embedded?"Checking the architecture…":recoveryHint(s)));
      return;
    }
    const reason=catalog?.status;
    const missing=reason==="No indexed catalog";
    if(!missing) {
      panel.append(element("h2",reason || "Diagram unavailable","warn"),
        element("p",reason==="Catalog size limit" ? "Keep atlas.architecture.json between 1 byte and 128 KiB." :
        "Check the format and references in atlas.architecture.json, then save it again."));
    }
    const evidence=element("div","");
    panel.append(evidence);
    details.append(element("h2","How the diagram is built"),
      element("p","An agent proposes responsibilities and connections. ProjectAtlas checks the cited files. A repository can also publish diagrams in atlas.architecture.json."));
    const revision=s.revision;
    function draw(data) {
      if(!live() || here().revision!==revision || data.snapshot!==revision) return;
      here().startingPoints=data;
      if(!data.source.length && !data.documents.length) {
        evidence.append(element("h2","No indexed code or documents"),
          element("p","Check the project root and ignore rules. Add source or documentation, then run atlas watch --once in this checkout."));
        return;
      }
      const ask=element("details","");
      const request=element("p","Propose the architecture of this checkout in ProjectAtlas. Start with atlas architecture overview and atlas architecture pending. Check the code, contracts, tests and documented intent. Use the project’s own names. Show the system, its main components and one real flow down to the implementation. Cite files for each component and connection. Flag gaps and assess improvements separately. Use atlas architecture inspect and atlas architecture update with your assignment, or tell me what access is missing. Preserve files and prior decisions.");
      const copy=button("Copy request",()=>copyHandoff(copy,request.textContent,ask),"");
      ask.append(element("summary","Ask your agent for a diagram"),request,copy);
      if(missing) evidence.append(element("h2",s.hasHistory?"No active diagrams":"No architecture diagram yet"));
      evidence.append(element("p","Your agent proposes the architecture. ProjectAtlas checks the cited files."),ask);
      const groups=element("div","","startingPoints");
      for(const [title,rows] of [["Code",data.source],["Documentation",data.documents]]) {
        const group=element("div","");
        group.append(element("h3",title));
        if(!rows.length) group.append(element("p","None indexed"));
        for(const row of rows) {
          const item=button(row.path,()=>{
            if(live() && here().revision===revision) mapSource({kind:"file",file:row.path});
          },"result");
          if(row.purpose) item.append(element("small",row.purpose));
          if(row.links.length) item.append(element("small",row.links.map(link=>
            link.count+(link.truncated?"+":"")+" "+link.kind+(link.count===1 && !link.truncated?"":"s")).join(" · "),"counts"));
          group.append(item);
        }
        groups.append(group);
      }
      evidence.append(groups,element("small","Sample of indexed files and connections. Coverage may be incomplete."),
        button("Browse code and docs ↗",()=>show(2),""));
    }
    if(s.startingPoints?.snapshot===revision) draw(s.startingPoints);
    else detail({op:"starting_points",snapshot:revision},evidence,draw);
  }
  function architecture(preview) {
    if(findingReturn) tools.append(button(findings?"Back to Learn":"Back to finding",()=>show(4)));
    const people=embedded?[]:agentList();
    if(dependency) {sourceMap(people);return;}
    const s=here(), catalog=s.extra?s.extra.catalog:s.catalog, model=catalog?.model;
    const history=()=>{if(!embedded && s.hasHistory && live()) tools.append(button("History",openHistory,"action historyButton"));};
    if(s.extra && !catalog) {
      outline.hidden=true;
      pageControls(s);
      if(!live()) {surface.append(element("p",s.status,"notice"));return;}
      const extra=s.extra;
      const panel=element("section","");
      surface.append(panel);
      detail({op:"reviewPage",model:s.model,id:s.id,after:extra.trail.at(-1),subjects:extra.subjects},panel,result=>{
        if(!live() || here().extra!==extra || here().id!==s.id)return;
        extra.catalog=result;
        refreshTargets();
        show(1,true);
      },true);
      return;
    }
    if (!model || (live() && s.catalogId!==s.model)) {
      outline.hidden=true;
      if(s.catalog?.hasProposals) pageControls(s);
      history();
      startArchitecture(s,catalog);
      return;
    }
    const lookup=id=>model.views.find(v=>v.id===id);
    const selected=people.find(item=>item.key===agent);
    const target=locate(selected);
    if(pendingAgent && pendingAgent===agent && live() && s.activityId!==undefined) {
      if(target) {
        if(target.view!==viewId || target.node!==focus) cancelRead();
        viewId=target.view;
        focus=target.node;
      }
      pendingAgent=null;
    }
    const published=lookup(viewId || model.root_view);
    const components=!embedded && published?.kind==="components";
    const directory=s.directory?.model===s.model?s.directory:null;
    if(components && live() && !directory && (catalog.next_after || s.extra?.trail.at(-1))) {
      readOutline(s);
      return;
    }
    const hierarchy=components ? componentLevel(published,directory) : null;
    if(hierarchy?.subjects?.length && live()) {
      const keys=hierarchy.subjects;
      if(!s.extra?.subjects || keys.length!==s.extra.subjects.length || keys.some((key,i)=>s.extra.subjects[i]!==key)) {
        s.extra={trail:s.catalog?.hasProposals?[null]:[],subjects:keys};
        s.activityId=undefined;
        show(1,true);
        return;
      }
    }
    if(components && directory?.partial) tools.append(element("p","Large model · showing one page of proposals","warn"));
    const view=hierarchy?.view || published;
    if(finder && finder.view!==view?.id) finder.dialog.close();
    if (!view) {
      outline.hidden=true;
      pageControls(s,catalog);
      surface.append(element("p","This diagram is no longer available.","notice"),button("Return to root",()=>{viewId=null;stack=[];show(1);}));
      return;
    }
    viewId=view.id;
    const key=JSON.stringify([slot,view.id]);
    viewKey=hierarchy ? JSON.stringify([key,level===null?null:hierarchy.owner?.id || "",hierarchy.offset || s.extra?.trail.at(-1)]) : key;
    const names={components:"Components",system:"System",landscape:"Landscape",flow:"Flow",sequence:"Sequence",class:"Types",platform:"Platform"};
    function equivalents(row,other) {
      if(!live() || row?.binding.identity==null || !other) return [];
      return other.elements.filter(e=>e.binding.identity===row.binding.identity);
    }
    // Keep the authored catalog and the live component page independently bound.
    // Navigation stores identifiers, never an old page or an evidence grant.
    function switchView(id,key) {
      const proposed=id==="review:model";
      // An unchanged heartbeat replaces the checkout object without redrawing controls.
      const currentScope=here();
      if(currentScope.catalog?.hasProposals && proposed!==!!currentScope.extra) {
        currentScope.extra=proposed?{trail:[null]}:null;
        refreshTargets();
      }
      following=false;
      viewId=id;
      focus=key;
      show(1);
    }
    const diagrams=s.catalog?.model?.views || model.views;
    function open(id,explicit){
      if(id===view.id) return;
      const linked=equivalents(view.elements.find(e=>e.id===focus),diagrams.find(v=>v.id===id));
      stack=[...stack.slice(-11),{id:view.id,focus}];
      switchView(id,explicit ?? (linked.length===1 ? linked[0].id : null));
    }
    const heading=element("div","","diagramHeading");
    if(stack.length && !(hierarchy?.owner && hierarchy.owner!==hierarchy.top)) heading.append(button("← Back",()=>{
      const previous=stack.pop();
      switchView(previous.id,previous.focus);
    }));
    const route=element("p","","route"), locationLabel=element("strong","","location");
    const trailNames=stack.map(item=>item.id==="review:model"?names.components:diagrams.find(v=>v.id===item.id)?.title || "Historical");
    route.title=trailNames.concat(view.title).join(" / ");
    // Diagram history is not containment. Only the current parent path is a breadcrumb.
    const viewActions=element("div","","viewOptions");
    const owner=hierarchy?.owner;
    const back=owner && owner!==hierarchy.top ? ()=>changeLevel(owner.review.parent ?? undefined,owner.id) : null;
    // Keep a consumed gesture across redraws. Trackpad momentum can land
    // on a different child after the first level has already opened.
    function step(key,delta,at) {
      if(!live() || directory?.partial) return;
      if(!layerGesture || at-layerGesture.at>220) layerGesture={key,delta:0,used:false};
      const gesture=layerGesture;
      gesture.at=at;
      if(gesture.used) return;
      if(key!==gesture.key || delta*gesture.delta<0) gesture.delta=0;
      gesture.key=key;
      gesture.delta+=delta;
      if(Math.abs(gesture.delta)<64) return;
      if(delta<0 && hierarchy.children(hierarchy.items.get(key))) {
        gesture.used=true;
        changeLevel(key);
      } else if(delta>0 && back) {
        gesture.used=true;
        back();
      }
    }
    route.append(element("b",owner?hierarchy.path(owner):view.title));
    if(!hierarchy) route.append(locationLabel);
    if(hierarchy?.branches.size>1 && !directory?.partial) {
      if(back) heading.append(button("← Back",back));
      viewActions.append(button(level===null?"Top level":"All levels",()=>changeLevel(level===null?undefined:null)));
    }
    heading.append(route);
    tools.append(heading);
    if(s.catalog?.catalogWarning) tools.append(element("small",s.catalog.catalogWarning+" · Check atlas.architecture.json","warn"));
    pageControls(s,catalog,hierarchy);
    const tabs=element("div","","switcher");
    tabs.setAttribute("role","group");
    tabs.setAttribute("aria-label","Diagram type");
    const menu=element("select","","diagramMenu");
    menu.setAttribute("aria-label","Diagram type");
    menu.onchange=()=>open(menu.value);
    function choice(id,label,title) {
      menu.add(new Option(label,id,false,id===view.id));
      const b=button(label,()=>open(id),"choice");
      b.dataset.diagram=id;
      b.title=title;
      b.setAttribute("aria-pressed",String(view.id===id));
      tabs.append(b);
    }
    if(s.catalog?.hasProposals) choice("review:model",names.components,"Proposed components");
    for(const v of diagrams) {
      const repeated=diagrams.some(other=>other!==v && other.kind===v.kind);
      choice(v.id,repeated?v.title:names[v.kind],v.title);
    }
    if(!embedded && (menu.length>1 || view.kind!=="components")) {
      if(menu.length<=6 && [...menu.options].every(option=>option.text.length<=20)) tools.append(tabs);
      tools.append(menu);
    }
    function endpoints(row) {
      const name=id=>cards.get(id)?.row.label || id;
      return name(row.from)+(linkStyle(view,row).tip?" → ":" — ")+name(row.to);
    }
    function savedContext(row) {
      if(!row)return {title:view.title,context:view.explanation?.responsibility ||
        view.explanation?.purpose || view.elements.length+" visible components · "+view.edges.length+" connections"};
      const name=id=>cards.get(id)?.row.label || id;
      if(row.from)return {title:row.label || linkStyle(view,row).name,context:endpoints(row)};
      const link=view.edges.find(edge=>edge.from===row.id || edge.to===row.id);
      const parent=row.review?.parent;
      const context=link?[endpoints(link),link.label].filter(Boolean).join(" · "):
        parent?"Part of "+(hierarchy?.items.get(parent)?.label || name(parent)):
        row.source?.path || view.explanation?.responsibility || view.title;
      return {title:row.label,context};
    }
    function offerQuestion(row,key) {
      if(embedded)return;
      const {title,context}=savedContext(row);
      const assessment=findingReturn && findingReturn.model===s.model && row?.review?.subject===findingReturn.subject?findingReturn:null;
      const source=row ? (row.binding.line?row.source?.path:null) :
        (view.explanation?.binding?.line?view.explanation.specification:null);
      const target=!row?{kind:"view"}:row.from?
        {kind:"relationship",from:row.from,to:row.to}:{kind:"component"};
      const elementId=row?.from?key.slice(1):row?.id ?? view.id;
      const identity=JSON.stringify([slot,view.id,target,elementId]);
      const index=slot;
      const destination=[scopeLabel(s),view.id==="review:model"?names.components:view.title,short(s.model)].join(" · ");
      const active=()=>index===slot && live() && here().model===s.model;
      const people=active()?assignments().filter(p=>p.i===index && p.a && ["active","idle"].includes(p.status)):[];
      function ask(text) {
        openQuestion=identity;
        let entry=questions.get(identity);
        const changed=entry && entry.model!==s.model;
        if(!entry || changed || text!==undefined) {
          entry={model:s.model,text:text ?? entry?.text ?? "Explain "+title+". What evidence supports this design and what alternatives matter?"};
          questions.set(identity,entry);
          if(questions.size>16)questions.delete(questions.keys().next().value);
        }
        const panel=element("div","","question");
        panel.setAttribute("role","region");
        panel.setAttribute("aria-label","Explain "+title);
        details.replaceChildren(element("h2",title),panel);
        if(changed)details.insertBefore(element("p","Evidence changed. Review the current source before asking again.","warn"),panel);
        const back=()=>{
          openQuestion=null;
          if(row)select(row,key);else explain();
          details.querySelector(".ask")?.focus({preventScroll:true});
        };
        async function request(action) {
          if(!active() || questions.get(identity)!==entry) throw Error("Scope unavailable");
          const draft=["send","preview"].includes(action)?{
            session:entry.session,revision:s.model,view:view.id,element:elementId,text:entry.text,question:{target,source}
          }:undefined;
          const response=await api({op:"direction",key:entry.key,id:entry.id,action,draft},
            {signal:AbortSignal.timeout(2000)},index);
          if(!active())throw Error("Evidence changed");
          return response;
        }
        renderQuestion(panel,entry,{people,preferred:selected?.a?.session,context:assessment?.context || context,destination,source,
          request,copy:copyHandoff,back,refresh:ask});
      }
      function open(text){
        expandDetails(true);
        ask(text);
        if(details.getBoundingClientRect().top>=surface.getBoundingClientRect().bottom)
          details.scrollIntoView({block:"nearest"});
      }
      const action=button("Explain",()=>open(),"action ask");
      details.insertBefore(action,details.children[2] || null);
      if(assessment?.discuss && active()){
        assessment.discuss=false;
        const prompt="Discuss the assessment of "+title+" (r"+assessment.revision+"). What supports it? Compare a simpler option and how to test it.";
        open(questions.has(identity)?undefined:prompt);
      } else if(openQuestion===identity)ask();
      else openQuestion=null;
    }
    function explain(clearSelection=true) {
      locationLabel.textContent=locationLabel.title="";
      for(const entry of tree.querySelectorAll(".leaf")) entry.setAttribute("aria-current","false");
      trace(null);
      if(clearSelection) focus=null;
      for(const b of surface.querySelectorAll("[data-key]")) b.setAttribute("aria-pressed","false");
      const info=view.explanation;
      details.replaceChildren(element("h2",view.title),element("p",names[view.kind]+" · "+scopeLabel(s)+" · "+s.status));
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
      } else details.append(element("p","Select a component or relationship to inspect evidence."));
      put(details,"Catalog revision",short(catalog.digest));
      if(view.kind==="platform") put(details,"Runtime","Deployment observation unavailable");
      offerQuestion(null,null);
    }
    if(!embedded) viewActions.append(button("About this view",()=>{expandDetails(true);explain();sharedSelection?.reconcile();}));
    const {groups,locations}=activityMap(people,view,hierarchy);
    const tracked=locations.get(selected);
    if(!selected || selected.status==="idle") following=false;
    if(selected) {
      const name=selected.row.target.agent_instance;
      const follow=button(following?(tracked?"Following":"Follow paused"):"Follow agent",()=>{
        if(following) {
          stopFollowing();
          if(previousCamera?.key===viewKey) {
            positions.set(viewKey,previousCamera.saved);
            viewKey=null;
            show(1,true);
            tools.querySelector(".followAgent")?.focus({preventScroll:true});
          }
          return;
        }
        remember();
        previousCamera={key:viewKey,saved:positions.get(viewKey)};
        if(!wide.matches) rail.open=false;
        following=true;
        show(1,true);
        tools.querySelector(".followAgent")?.focus({preventScroll:true});
      },"action followAgent");
      if(following) follow.title="Stop following and return to the previous view";
      follow.disabled=!tracked&&!following;
      follow.setAttribute("aria-pressed",String(following));
      const task=button(name+" · "+(selected.a?.event.current || "No task reported"),()=>openAssignment(selected),"agentTask");
      task.title="Tasks & Memory · "+task.textContent;
      task.setAttribute("aria-label",task.title);
      if(selected.a) task.append(taskOrigin(selected));
      else task.append(element("small",selected.status));
      tools.append(task,follow);
      if(following && tracked) {
        const lane=rail.querySelector('.lane[aria-pressed=true]');
        lane?.classList.add("followed");
        lane?.setAttribute("aria-description","Following "+name);
      }
    }
    const viewport=element("div",""), map=element("div","","diagram "+view.kind);
    viewport.id="viewport";
    viewport.tabIndex=0;
    viewport.append(map);
    surface.append(viewport);

    const cards=new Map(), links=[];
    if(!embedded && !(components && directory?.partial)) bindOutline(view,hierarchy,key,select,groups,tracked);
    function select(row,key) {
      if(requestedProposal && (requestedProposal.subject!==row.review?.subject ||
        requestedProposal.model!==s.model || requestedProposal.index!==slot))requestedProposal=null;
      focus=key;
      selectedComponent=hierarchy && !row.from ? {id:key,parent:row.review.parent} : null;
      sharedSelection?.reconcile();
      const description=savedContext(row);
      const name=row.from?description.context:description.title;
      locationLabel.textContent=hierarchy?name:" / "+name;
      locationLabel.title=name;
      if(!outline.hidden) for(const entry of tree.querySelectorAll(".leaf")) {
        const selected=entry.dataset.subject===key;
        entry.setAttribute("aria-current",String(selected));
      }
      trace(key);
      for(const b of surface.querySelectorAll("[data-key]")) b.setAttribute("aria-pressed",String(b.dataset.key===key));
      details.replaceChildren(element("h2",description.title),element("p",view.title));
      if(row.review) {
        const label=reviewLabel(row.review.state)+" · r"+row.review.revision;
        details.append(element("strong",live()?label:"Last known · "+label));
        if(live() && !embedded) showReview(row.review,s,view);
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
        for (const other of model.views.filter(v=>v.id!==view.id)) {
          const linked=equivalents(row,other);
          for (const target of linked) details.append(button(names[other.kind]+" · "+target.label+" ↗",()=>{
            if(!live() || here().revision!==s.revision) return;
            open(other.id,target.id);
          }));
        }
      }
      if(hierarchy?.children(row)) details.append(button("Open "+row.label,()=>changeLevel(row.id)));
      if(row.opens_view) details.append(button("Open "+lookup(row.opens_view).title+" ↗",()=>open(row.opens_view)));
      if(row.from) {
        put(details,"Relationship",description.context);
        if(!row.review && row.label) put(details,"Notation",linkStyle(view,row).name);
      }
      if(view.kind==="platform") put(details,"Runtime","Deployment observation unavailable");
      const group=groups.get(row.id) || [];
      if(group.length) details.append(element("h3","Agent focus · "+group.length));
      for(const item of group){
        details.append(button(item.row.target.agent_instance+" · "+item.a.event.current,()=>openAssignment(item)));
        details.append(taskOrigin(item));
      }
      if (live() && selected?.a && ["active","idle"].includes(selected.status) && row.id && row.binding.line) {
        details.append(button("Preview direction",()=>direction(selected,s,view,row)));
      }
      put(details,view.id==="review:model"?"Proposal / graph":"Catalog / graph",short(catalog.digest)+" / "+short(s.revision));
      offerQuestion(row,key);
    }
    const sequence=view.kind==="sequence";
    // Keep sibling order stable within each Rust-computed layer. Pixel geometry
    // stays local to the visible subset and the user's font and viewport.
    const layers=new Map();
    for(const row of view.elements) {
      const layer=row.review?.layer;
      if(!layers.has(layer)) layers.set(layer,[]);
      layers.get(layer).push(row);
    }
    const rows=[...layers.keys()].sort((a,b)=>a-b).map(k=>layers.get(k));
    const directed=rows.length>1 && rows.every(group=>group.length<=4);
    // Place callers near their first target in the next row. Ties keep their stable order.
    if(directed) for(let i=rows.length-2;i>=0;i--) {
      const next=rows[i+1];
      const position=row=>next.findIndex(target=>view.edges.some(e=>e.from===row.id && e.to===target.id));
      rows[i].sort((a,b)=>position(a)-position(b));
    }
    const columns=directed ? Math.max(...rows.map(group=>group.length)) :
      sequence?view.elements.length:Math.min(3,view.elements.length);
    const single=owner && view.elements.length===1 && !view.edges.length &&
      (!hierarchy.total || hierarchy.total===1) && level!==null;
    // Rust layers have no horizontal arrows. A 32px gap between 182px
    // cards keeps two siblings visible at readable zoom in a narrow window.
    const proposalPitch=embedded?344:directed?214:300;
    const pitch=single?396:view.kind==="class"?364:view.id==="review:model"?proposalPitch:266;
    const width=columns*pitch+20;
    const height=sequence?146+view.edges.length*80:24+(directed?rows.length:Math.ceil(view.elements.length/columns))*158;
    map.style.width=width+"px";
    map.style.height=height+"px";
    const svg=document.createElementNS("http://www.w3.org/2000/svg","svg");
    svg.setAttribute("viewBox","0 0 "+width+" "+height);
    map.append(svg);
    view.elements.forEach((row,i)=>{
      const siblings=layers.get(row.review?.layer);
      const line=directed?rows.indexOf(siblings):Math.floor(i/columns);
      const col=directed?(columns-siblings.length)/2+siblings.indexOf(row):line%2?columns-i%columns-1:i%columns;
      const cx=10+pitch/2+pitch*col, cy=sequence?65:91+158*line;
      const b=button("",()=>select(row,row.id),"entity "+(row.kind==="decision"?"decision":""));
      b.dataset.key=row.id;
      if(!row.review) b.append(element("small",row.binding.namespace || row.kind || (row.source?.symbol?"Declaration":row.source?"File":"Authored")));
      b.append(element("strong",row.label+(row.opens_view?" ↗":"")));
      if(single) {
        b.classList.add("singleChild");
        if(row.source) b.append(element("code",row.source.path));
        b.append(element("small",live()?row.binding.status:"Historical · pending verification"));
      }
      let node=b;
      if(hierarchy?.related(row)) {
        const parent=hierarchy.items.get(row.review?.parent);
        b.classList.add("related");
        b.append(element("small",row===owner?"Parent":parent?"In "+parent.label:"Related component"));
      }
      const children=hierarchy?.children(row);
      if(children) {
        node=element("div","","branchCard");
        const enter=button("›",()=>changeLevel(row.id),"openBranch");
        enter.setAttribute("aria-label","Open "+row.label+" layer");
        node.append(b,enter);
        b.append(element("small",children.length+(children.length===1?" component":" components")));
        b.ondblclick=()=>changeLevel(row.id);
        // First activation selects just like Space or a click. A second Enter
        // opens the selected branch, as does the inspector's Open action.
        b.onkeydown=event=>{
          if(event.key!=="Enter" || event.altKey || event.ctrlKey || event.metaKey) return;
          if(event.repeat || focus===row.id) event.preventDefault();
          if(!event.repeat && focus===row.id) changeLevel(row.id);
        };
      }
      for(const member of [...row.fields,...row.methods]) b.append(element("span",member));
      node.style.left=cx+"px"; node.style.top=cy+"px";
      if(row.source&&!row.binding.line) b.classList.add("unresolved");
      const group=groups.get(row.id);
      if(group?.length && group.some(item=>locations.get(item)===row.id)){
        b.classList.add("activity");
        const trackedHere=row.id===tracked;
        const name=trackedHere?selected.row.target.agent_instance:"";
        const mark=element("small","● "+group.length+" active"+(trackedHere?" · "+name:""),"workerCount");
        if(trackedHere) {
          b.classList.add("tracked");
          if(following) {
            b.classList.add("followed");
            b.setAttribute("aria-description","Following "+name+" · "+(target.node===row.id?"reported location":"inside this component"));
          }
        }
        b.append(mark);
      }
      cards.set(row.id,{row,b,cx,cy});
      map.append(node);
      if(sequence) diagramPath(svg,"M"+cx+" 100 V"+(height-24),"lifeline");
    });
    view.edges.forEach((row,i)=>{
      const a=cards.get(row.from), b=cards.get(row.to), key="@"+(row.review?.subject ?? i);
      const sy=sequence?158+i*80:a.cy, ey=sequence?sy:b.cy;
      const dx=b.cx-a.cx, dy=ey-sy;
      // Route the reverse relationship above the pair so its stroke remains distinct.
      const bypass=!sequence && dy===0 && (Math.abs(dx)>pitch ||
        dx<0 && view.edges.some(edge=>edge.from===row.to && edge.to===row.from));
      const angle=a===b?Math.PI:bypass?Math.PI/2:Math.atan2(dy,dx);
      const scale=sequence?0:Math.min(b.b.offsetWidth/2/Math.abs(dx||.01),Math.max(36,b.b.offsetHeight/2)/Math.abs(dy||.01));
      const ex=bypass?b.cx:b.cx-dx*scale, end=bypass?ey-b.b.offsetHeight/2:ey-dy*scale;
      const style=linkStyle(view,row);
      const line=bypass?"M"+a.cx+" "+sy+" V"+(sy-60)+" H"+ex+" V"+end:
        a===b?"M"+ex+" "+sy+" h45 v24 h-45":"M"+a.cx+" "+sy+" L"+ex+" "+end;
      const {stroke,head}=drawConnection(svg,line,ex,end+(a===b?24:0),angle,style);
      const label=sequence?(i+1)+". "+(row.label || style.name):row.label ||
        (!style.tip?"—":dy===0?(dx>0?"→":"←"):dy>0?"↓":"↑");
      const link=button(label,()=>select(row,key),row.review?"connector proposal":"connector");
      // Only links between adjacent cards share the narrow horizontal gap.
      if(row.review && (dy || bypass)) link.style.maxWidth=a.b.offsetWidth+"px";
      link.dataset.key=key;
      const unresolved=(row.source && !row.binding.line) || row.binding.status==="Unresolved relationship";
      link.title=[endpoints(row),sequence?label:row.label,row.review?"":style.name,
        unresolved?row.binding.status:""].filter(Boolean).join(" · ");
      if(unresolved) link.classList.add("unresolved");
      link.setAttribute("aria-label",link.title);
      link.style.left="0px";
      link.style.top="0px";
      map.append(link);
      // Leave the entire 45px self-call visible, including its return arrow.
      // The final participant has room for a label on its left.
      const selfOffset=sequence?(ex+pitch<width?158:-115):137;
      links.push({row,stroke,head,b:link,cx:(a.cx+b.cx)/2+(a===b?selfOffset:0),
        cy:(sy+ey)/2-(sequence?(a===b?12:26):bypass?60:0),dx,dy:sequence||bypass?0:dy,
        adjacent:!sequence && !bypass && !dy && dx!==0});
    });
    function trace(key) {
      const neighbors=new Set();
      for(const {row,b,stroke,head} of links){
        const hit=key===b.dataset.key || key===row.from || key===row.to;
        for(const node of [stroke,head,b]) node?.classList.toggle("traced",hit);
        if(hit) {neighbors.add(row.from);neighbors.add(row.to);}
      }
      for(const [id,{b}] of cards) b.classList.toggle("traced",neighbors.has(id) || id===key);
    }
    const targets=[...cards.values(),...links];
    for(const {b} of targets){
      // Reframing under a stationary pointer must not override a keyboard selection.
      b.onpointermove=b.onfocus=()=>trace(b.dataset.key);
      b.onpointerleave=b.onblur=()=>trace(focus);
    }
    for(const {row,b} of cards.values()) if(row.opens_view) b.ondblclick=()=>open(row.opens_view);
    // Crossing edges can share a midpoint. Measure once, then try distinct
    // positions along each path. Dense diagrams retain an accessible list.
    const occupied=Array.from(cards.values(),({cx,cy,b})=>({cx,cy,w:b.offsetWidth,h:b.offsetHeight}));
    for(const {head} of links) if(head) {
      const {x,y,width:w,height:h}=head.getBBox();
      occupied.push({cx:x+w/2,cy:y+h/2,w,h});
    }
    const overflow=element("div","","extraLinks");
    for (const {b,cx,cy,dx,dy,adjacent,w,h} of links.map(link=>({...link,w:link.b.offsetWidth,h:link.b.offsetHeight}))) {
      const shifts=[0,-.04,.04,.14,-.14,.24,-.24,.34,-.34];
      // Keep short horizontal arrows visible without widening the diagram.
      const candidates=adjacent?[0,h/2+10,-h/2-10].map(offset=>({x:cx,y:cy+offset})):
        shifts.map(t=>({x:cx+dx*t,y:cy+dy*t}));
      const position=candidates.find(({x,y})=>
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
    if(!embedded) {
      history();
      const findButton=button("Find",()=>findInDiagram(view,catalog.digest,
        [...cards.values(),...links].map(({row,b})=>({
          title:row.from?b.title:row.label, file:row.source?.path || "",
          key:b.dataset.key,kind:row.from?"Connections":"Components"
        }))));
      findButton.setAttribute("aria-label","Find in diagram");
      tools.append(findButton);
    }
    if(viewActions.childElementCount>1 && "popover" in viewActions) {
      const more=button("…",null,"moreViews");
      more.title="More view options";
      more.setAttribute("aria-label",more.title);
      viewActions.popover="auto";
      more.popoverTargetElement=viewActions;
      viewActions.addEventListener("click",event=>{
        if(event.target.closest("button")) viewActions.hidePopover();
      },true);
      tools.append(more,viewActions);
    } else tools.append(...viewActions.children);
    if(toolbarState?.key===viewKey && !document.hidden) {
      const restore=toolbarState.focus && document.activeElement===document.body &&
        [...tools.querySelectorAll("button,select")].find(item=>toolKey(item)===toolbarState.focus);
      if(toolbarState.open && viewActions.isConnected) {
        const more=tools.querySelector(".moreViews");
        // Escape returns to the element focused when the popover opened.
        if(restore && viewActions.contains(restore)) more.focus({preventScroll:true});
        viewActions.showPopover({source:more});
      }
      if(restore) restore.focus({preventScroll:true});
    }
    toolbarState=null;

    const footer=element("footer","");
    if(hierarchy) footer.append(locationLabel);
    // Keep parent cards stationary between clicks. When details are hidden,
    // offer the same question action here without shrinking the diagram.
    if(!embedded)footer.append(button("Explain",()=>{
      const action=details.querySelector(".ask");
      if(action)action.click();
      else expandDetails(true);
    },"action ask"));
    if(!live()) footer.append(element("span","Historical · "+s.status));
    surface.append(footer);
    const chosen=cards.get(focus) || links.find(l=>l.b.dataset.key===focus);
    cameraObserver=camera(viewport,map,footer,width,height,positions.get(viewKey),
      directed && rows[0].length===1 ? cards.get(rows[0][0].id).b : null,cards.get(tracked)?.b,hierarchy?step:null);
    if(!embedded)architecturePreview(surface,targets,savedContext,({row,b})=>{
      openQuestion=null;
      select(row,b.dataset.key);
      details.querySelector(".ask")?.click();
    },JSON.stringify([viewKey,s.model]),preview,({row,b})=>{
      requestedProposal={index:slot,model:s.model,subject:row.review.subject};
      openQuestion=null;
      select(row,b.dataset.key);
    });
    if(chosen) select(chosen.row,focus);
    else {
      const missing=focus;
      // Preserve the missing ID through passive redraws until the reader navigates.
      explain(!hierarchy);
      if(missing) {
        sharedSelection?.stop();
        const message=directory?.partial?"Selection outside this page.":"Selection no longer in this view.";
        locationLabel.setAttribute("role","status");
        locationLabel.textContent=message;
        details.prepend(element("p",message,"warn"));
      }
    }
  }
  // Timers can be suspended while a tab is hidden. Invalidate before
  // displaying cached overlays and require a new confirmation on return.
  function visibility(){
    graphRetry=null;
    toolbarState=null;
    tools.querySelector(".viewOptions")?.hidePopover();
    timeline?.close();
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
    byId("bar").prepend(nav.querySelector(".brand"));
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
    openGraphPresets=setupAppearance(data=>api({op:"appearance",save:data},new AbortController()));
    document.addEventListener("visibilitychange",visibility);
    poll();
  }
}
