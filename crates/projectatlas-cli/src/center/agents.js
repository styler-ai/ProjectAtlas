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
