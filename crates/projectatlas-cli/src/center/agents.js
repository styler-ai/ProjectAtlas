"use strict";
// Render only the scoped references the checkout explicitly shared.
function agentReference(ref,alias) {
  if(ref.kind==="issue") {
    const {repository,number}=ref.issue;
    if(!repository) return element("p","#"+number+" · Repository unavailable");
    const repo=repository.owner+"/"+repository.name;
    return githubLink(repo+"#"+number,repo+"/issues/"+number);
  }
  if(ref.kind==="open_spec_task" || ref.kind==="open_spec") {
    const entry=element("details","");
    entry.append(element("summary",ref.task?"OpenSpec task "+ref.task:"OpenSpec change"),
      element("p",ref.change),element("small",alias+" · openspec/changes/"+ref.change+"/tasks.md"));
    return entry;
  }
  if(ref.selector) return element("p",(ref.kind==="skill"?"Skill · ":"Plugin · ")+ref.selector);
  if(ref.url) return element("p",ref.url);
  const line=ref.span?" · L"+ref.span.start_line+(ref.span.end_line!==ref.span.start_line?"–"+ref.span.end_line:""):"";
  return element("p",ref.path+line+(ref.name?" · "+ref.name:""));
}

function handoffContent(data,alias) {
  if(!data) return element("p","No current publication.");
  const note=element("div","");
  const author=data.attribution.source==="verified_agent" ? data.attribution.actor.agent_instance : "Local operator";
  const time=element("time",new Date(data.published_at*1000).toLocaleString());
  time.dateTime=new Date(data.published_at*1000).toISOString();
  const by=element("small",author+" · ");
  by.append(time);
  note.append(element("p",data.handoff.summary),by);
  if(data.handoff.references.length) {
    note.append(element("h3","Shared references"));
    for(const ref of data.handoff.references) note.append(agentReference(ref,alias));
  }
  return note;
}

// The same assignment may appear under several ancestors. Identity comes from
// the admitted lifecycle and checkout. Ambiguous parents never absorb workers.
function groupAgents(rows) {
  const identity=actor=>JSON.stringify([actor.project_instance,actor.agent_instance]);
  const actors=new Map();
  for(const item of rows) {
    const key=identity(item.row.target);
    actors.set(key,actors.has(key)?null:item);
  }
  const children=new Map();
  for(const item of rows) {
    const parent=item.row.parent && actors.get(identity(item.row.parent));
    if(!parent || parent===item) continue;
    if(!children.has(parent)) children.set(parent,[]);
    children.get(parent).push(item);
    item.parent=parent;
  }
  const ordered=[];
  const seen=new Set();
  function visit(item,depth) {
    if(seen.has(item)) return;
    seen.add(item);
    ordered.push({...item,depth});
    for(const child of children.get(item) || []) visit(child,depth+1);
  }
  for(const item of rows) if(!item.parent) visit(item,0);
  for(const item of rows) visit(item,0);
  return {ordered,children};
}

// Filtering only changes the local presentation. Selection never grants access.
function agentRoster(rows,checkouts,filter,byWorktree) {
  const {ordered,children}=groupAgents(rows);
  const root=rows.find(item=>item.key===filter?.key);
  let visible=byWorktree?rows:ordered;
  if(filter?.key) {
    const members=new Set(root?[root]:[]);
    if(filter.team) for(const owner of members) {
      for(const child of children.get(owner) || []) members.add(child);
    }
    const keys=new Set([...members].map(item=>item.key));
    visible=visible.filter(item=>keys.has(item.key));
  } else if(filter) visible=visible.filter(item=>item.i===filter.slot);
  return {rows,visible,checkouts,children,filter,byWorktree,root};
}

function rosterControls(model,onSelect,onGroup) {
  const {rows,checkouts,filter,children,root,byWorktree}=model;
  const panel=element("div","","rosterControls");
  if(!filter && rows.length<2 && checkouts.length<2) return panel;
  const choose=element("select","");
  choose.setAttribute("aria-label","Filter agents");
  const values=[];
  function option(group,label,value,active) {
    const key=values.push(value)-1;
    group.append(new Option(label,String(key),false,!!active));
  }
  option(choose,"All agents",null,!filter);
  if(checkouts.length>1) {
    const group=element("optgroup","");
    group.label="Worktree";
    checkouts.forEach((name,slot)=>option(group,name,{slot},filter?.slot===slot));
    choose.append(group);
  }
  const group=element("optgroup","");
  group.label="Agent";
  for(const item of rows) {
    const label=item.row.target.agent_instance+(checkouts.length>1?" · "+checkouts[item.i]:"");
    option(group,label,{key:item.key},root===item);
  }
  choose.append(group);
  if(filter?.key && !root) option(choose,"Assignment ended",filter,true);
  choose.onchange=()=>onSelect(values[choose.selectedIndex]);
  panel.append(choose);
  if(filter?.key && (children.has(root) || filter.team)) {
    const label=element("label","");
    const team=element("input","");
    team.type="checkbox";
    team.checked=!!filter.team;
    team.onchange=()=>onSelect({...filter,team:team.checked});
    label.append(team,"Include subtasks");
    panel.append(label);
  } else if(!filter && rows.length>1 && checkouts.length>1) {
    const groupBy=element("select","");
    groupBy.setAttribute("aria-label","Group agents");
    groupBy.append(new Option("By assignment","assignment"),new Option("By worktree","worktree"));
    groupBy.value=byWorktree?"worktree":"assignment";
    groupBy.onchange=()=>onGroup(groupBy.value==="worktree");
    panel.append(groupBy);
  }
  if(filter) panel.append(button("Reset",()=>onSelect(null),"resetRoster"));
  return panel;
}

function renderAgentRows(surface,model,selected,select) {
  const {visible,checkouts,byWorktree}=model;
  const head=element("div","","agentRow labels");
  surface.classList.toggle("singleScope",checkouts.length===1 || byWorktree);
  for (const text of ["Agent","Reported task","Worktree","Open"]) head.append(element("span",text));
  if(!visible.length) return;
  surface.append(head);
  let last;
  for(const item of visible) {
    const {row,i,key,a,status,depth}=item;
    if(byWorktree && checkouts.length>1 && last!==i) {
      surface.append(element("h3",checkouts[i],"rosterGroup"));
      last=i;
    }
    const b=button("",()=>select(item),"agentRow");
    b.dataset.agent=key;
    b.setAttribute("aria-pressed",String(key===selected));
    const name=element("strong",(row.parent?"↳ ":"")+row.target.agent_instance);
    if(depth) name.style.paddingInlineStart=Math.min(depth-1,3)*10+"px";
    b.append(name,element("span",a?.event.current || (status==="idle"?"No active task":"No task reported")),
      element("span",checkouts[i]),element("span",a?String(a.event.open.length):"—"));
    b.append(element("small",status));
    surface.append(b);
  }
}

// Keep the thumbnail local. The popover has no access to the request channel.
function architecturePreview(surface,items,describe,open,key,restore) {
  const box=element("section","","architecturePreview");
  if(!("showPopover" in box))return;
  box.popover="auto";
  box.setAttribute("aria-label","Saved context");
  surface.append(box);
  let target,hover,dismiss;
  const close=()=>{clearTimeout(hover);clearTimeout(dismiss);box.hidePopover();};
  function show(item,menu,touch=false){
    clearTimeout(hover);clearTimeout(dismiss);
    if(!item.b.isConnected)return;
    target=item;
    box.preview={key,id:item.b.dataset.key,menu,touch};
    const {title,context}=describe(item.row);
    const action=button("Explain",()=>{close();open(item);});
    action.setAttribute("aria-label","Explain "+title);
    box.replaceChildren(element("strong",title),element("p",context),action);
    if(touch)box.append(button("Select",()=>item.b.click()));
    box.showPopover({source:item.b});
    const r=item.b.getBoundingClientRect();
    const left=r.left>innerWidth/2?r.left:r.right-box.offsetWidth;
    box.style.left=Math.max(8,Math.min(innerWidth-box.offsetWidth-8,left))+"px";
    box.style.top=Math.max(8,r.bottom+box.offsetHeight<=innerHeight-8?r.bottom:r.top-box.offsetHeight)+"px";
    if(menu)action.focus({preventScroll:true});
  }
  function leave(){
    clearTimeout(hover);clearTimeout(dismiss);
    dismiss=setTimeout(()=>{
      if(!box.matches(":hover,:focus-within") && !target?.b.matches(":focus-visible,:hover"))close();
    },140);
  }
  box.onpointerenter=()=>clearTimeout(dismiss);
  box.onpointerleave=box.onfocusout=leave;
  for(const item of items) {
    const {b}=item;
    function preview(event) {
      if(event.pointerType==="touch")return;
      clearTimeout(hover);
      clearTimeout(dismiss);
      hover=setTimeout(()=>show(item,false),420);
    }
    b.addEventListener("pointerenter",preview);
    b.addEventListener("focus",()=>{if(b.matches(":focus-visible"))preview({});});
    b.addEventListener("pointerleave",leave);
    b.addEventListener("blur",leave);
    // Older WebKit sends a MouseEvent for a tap. Keyboard and Select use detail 0.
    let touched=false,secondary=false,menuOnRelease=false;
    b.addEventListener("pointerdown",event=>{
      touched=event.pointerType==="touch";
      secondary=event.button===2;
      if(secondary)close();
      menuOnRelease=false;
    });
    b.addEventListener("pointercancel",()=>{secondary=menuOnRelease=false;});
    b.addEventListener("pointerup",()=>{
      secondary=false;
      if(menuOnRelease){menuOnRelease=false;show(item,true);}
    });
    b.addEventListener("click",event=>{
      if(!touched || !event.detail)return close();
      event.stopImmediatePropagation();
      show(item,false,true);
    },true);
    b.addEventListener("dblclick",event=>{if(touched)event.stopImmediatePropagation();},true);
    b.addEventListener("contextmenu",event=>{
      event.preventDefault();
      // Some platforms fire contextmenu on press. The release would light-dismiss a new popover.
      if(secondary){clearTimeout(hover);menuOnRelease=true;}
      else show(item,true);
    });
    b.addEventListener("keydown",event=>{
      if(event.key==="Escape")close();
      if(event.key==="ContextMenu" || event.key==="F10" && event.shiftKey) {
        event.preventDefault();
        show(item,true);
      }
    });
  }
  if(restore?.key===key) {
    const item=items.find(({b})=>b.dataset.key===restore.id);
    if(item)show(item,restore.menu,restore.touch);
  }
}

// Render a single reader's conversation. The controller supplies an immutable
// target and the Rust inbox owns all transitions. Nothing runs on hover.
function renderQuestion(panel,entry,{people,preferred,context,destination,source,request,copy,back,refresh}) {
  const close=button("Back to details",back);
  panel.append(close,element("p",context),element("small",destination));
  if(source)panel.append(element("p",source,"questionSource"));
  const state=element("p","","questionState");
  state.setAttribute("role","status");
  const content=element("div","");
  panel.append(content,state);
  const choices=element("select","");
  choices.setAttribute("aria-label","Recipient");
  for(const item of people){
    const who=item.row.target;
    choices.add(new Option(who.agent_instance+" · "+who.assignment+" · r"+item.row.revision,item.a.session));
  }
  choices.onchange=()=>{entry.session=choices.value;};
  const picked=entry.session || preferred;
  if(picked && people.some(p=>p.a.session===picked))choices.value=picked;
  if(entry.session && choices.value!==entry.session)
    choices.add(new Option("Previous recipient unavailable",entry.session,true,true));
  const note=element("textarea","");
  note.setAttribute("aria-label","Question");
  note.value=entry.text;
  note.maxLength=900;
  note.oninput=()=>{entry.text=note.value;};
  const permission=entry.permission ??= element("input","");
  permission.type="password";
  permission.autocomplete="off";
  permission.maxLength=64;
  permission.setAttribute("aria-label","Steering key");
  permission.placeholder="Steering key from your host";
  const send=button("Send question",()=>submit("send"));
  const review=button("Review question",()=>submit("preview"));
  const cancel=button("Cancel question",()=>submit("cancel"));
  const retry=button("Check reply",()=>submit("status"));
  const handoff=button("Copy question",()=>copy(handoff,[destination,context,source,note.value].filter(Boolean).join("\n"),panel));
  function compose() {
    content.replaceChildren();
    if(people.length)content.append(element("h3","Local host"),choices);
    content.append(note);
    if(people.length)content.append(permission,review);
    content.append(handoff);
    if(!people.length)state.textContent="No connected agent. Ask in your host chat.";
  }
  function show(reply) {
    const {state:stage,answer}=reply;
    if(entry.stage===stage && cancel.isConnected && stage!=="Drafted"){
      poll();
      return;
    }
    entry.stage=stage;
    const pending=["Queued","Claimed","Delivered","Acknowledged"].includes(stage);
    if(["Expired","Failed","Canceled"].includes(stage)) {
      entry.key=null;
      entry.terminal=stage;
      clearTimeout(entry.timer);
    } else if(entry.id) {
      clearTimeout(entry.timer);
      entry.timer=setTimeout(()=>{
        entry.key=null;
        if(panel.isConnected)show({state:"Expired"});
      },Math.max(0,entry.expires-performance.now()));
    }
    const recipient=choices.selectedOptions[0]?.textContent || "Unavailable";
    content.replaceChildren(element("h3",recipient),element("p",entry.text));
    state.textContent=stage==="Drafted"?"Review the recipient, source and question before sending.":stage;
    if(stage==="Drafted")content.append(send);
    if(pending || stage==="Drafted")content.append(cancel);
    if(stage==="Unavailable") {
      state.textContent="Check the assignment and current source. No answer is available.";
      content.append(retry);
    }
    if(answer){
      for(const [name,key] of [["Observed","observations"],["Documented intent","intent"],["Interpretation","interpretation"],["Unknowns","unknowns"]])
        content.append(element("h3",name),element("p",answer[key]));
      state.textContent="Agent explanation · no project decision recorded";
    }
    if(pending) {
      state.textContent=stage==="Acknowledged"?"Acknowledged · waiting for an answer":stage+" · awaiting agent";
      poll();
    } else if(stage!=="Drafted") {
      content.append(button(answer?"Ask a follow-up":"New question",()=>refresh(answer?"":entry.text)));
    }
    content.append(handoff);
  }
  function poll(){
    setTimeout(()=>{
      if(!panel.isConnected || entry.terminal)return;
      if(panel.closest("[hidden]") || document.hidden)poll();
      else submit("status");
    },1000);
  }
  async function submit(action) {
    if(!panel.isConnected)return;
    if(entry.pending){
      if(action==="cancel")entry.resume=()=>submit("cancel");
      return;
    }
    if(action==="preview"){
      if(!permission.value || !note.value.trim() || !people.some(p=>p.a.session===choices.value)){
        state.textContent="Choose a connected agent and enter your question and steering key.";
        return;
      }
      entry.session=choices.value;
      entry.key=permission.value;
      permission.value="";
    }
    try{
      entry.pending=true;
      if(action!=="status")for(const el of [note,permission,choices,review,send,cancel,retry])el.disabled=true;
      const response=await request(action);
      if(!response.id && response.state!=="Expired")throw Error("Unavailable");
      if(response.id)entry.id=response.id;
      if(action==="preview")entry.expires=performance.now()+300000;
      if(panel.isConnected)show(response);
    } catch {
      if(!panel.isConnected)return;
      if(!entry.id){
        state.textContent="Draft retained. Check the steering key, assignment and source.";
      } else {
        content.replaceChildren(retry,handoff);
        state.textContent="Could not confirm delivery. Check the reply before retrying.";
      }
    } finally {
      entry.pending=false;
      const resume=entry.resume;
      entry.resume=null;
      resume?.();
      for(const el of [note,permission,choices,review,send,cancel,retry])el.disabled=false;
    }
  }
  const start=()=>{
    if(!entry.id)return compose();
    if(!entry.key || entry.expires<=performance.now())return show({state:entry.terminal || "Expired"});
    submit("status");
  };
  if(entry.pending)entry.resume=start;
  else start();
}
