"use strict";
// The Rust projection supplies counts, coverage and every transition. This view
// only formats those results and requests another scope on deliberate navigation.
function renderMonitor(panel,report,query,read,reviewLabel,showTarget,usage,openGraph) {
  const names={dry:"DRY",yagni:"YAGNI","dead-code":"Dead code",patterns:"Patterns",security:"Security",architecture:"Architecture"};
  const name=tag=>Object.hasOwn(names,tag)?names[tag]:tag[0].toUpperCase()+tag.slice(1).replaceAll("-"," ");
  const when=event=>new Date(event.recorded_at*1000).toLocaleString();
  const labels={reported:"Reported",reopened:"Reopened",failed:"Check failed",reassessed:"Reassessed",fixed:"Verified fix",dismissed:"Dismissed",exception:"Exception"};
  const control=(label,id,fn,cls)=>{
    const b=button(label,fn,cls);
    b.dataset.control=id;
    return b;
  };
  const active=Object.entries(query).filter(([key,v])=>v && !["topic","at","after"].includes(key));
  function assessments(rows,learn) {
    const list=element("section","","ledger opportunities");
    list.append(element("h2",learn?"Observed use":"Opportunities"));
    if(report.unclassified) list.append(element("small",report.unclassified+" older reports have no classification."));
    if(learn){
      list.append(element("small","Current agent observations across this checkout"));
      if(report.partial)list.append(element("p","Partial coverage · some subjects or sources are unavailable.","warn"));
      if(!rows.length)list.append(element("p",query.after?"No more observations.":"No current observations. Ask an agent to explain a design choice during its next review."));
    } else if(!rows.length) list.append(element("p",active.length?"No findings match these filters.":report.partial?"No open findings in the checked portion.":checked?"No open findings in this scope.":"An agent’s findings will appear here with evidence and trade-offs."));
    for(const row of rows) {
      const {assessment:a}=row;
      const item=element("details","");
      item.dataset.subject=row.subject;
      const summary=element("summary","");
      summary.dataset.control="finding-"+row.subject;
      summary.append(element("strong",row.title),element("span",a.finding),
        element("small",[learn?"Observed":a.outcome.impact+" impact",!learn && (row.state?reviewLabel(row.state):"Historical"),...a.tags.map(name)].filter(Boolean).join(" · ")));
      item.append(summary,element("strong",learn?"Why it fits":"Potential improvement"),element("p",a.recommendation),
        element("strong","Trade-offs"),element("p",a.alternatives),element("small",[row.agent,when(row),a.outcome.confidence].filter(Boolean).join(" · ")));
      if(!report.at) item.append(control("Show in architecture","show-"+row.subject,()=>showTarget(row)),
        control("Discuss","discuss-"+row.subject,()=>showTarget(row,"discuss")));
      if(row.can_apply){
        const review=control("Review proposal","review-"+row.subject,()=>showTarget(row,"review"));
        item.append(review);
        const actions=event=>{
          event.preventDefault();
          item.open=true;
          review.focus();
        };
        summary.oncontextmenu=actions;
        summary.onkeydown=e=>{if(e.key==="ContextMenu" || e.key==="F10" && e.shiftKey)actions(e);};
      }
      list.append(item);
    }
    const label=learn?"observations":"findings";
    if(query.after) list.append(control("First "+label,"first",()=>read({...query,after:undefined})));
    if(report.next_after) list.append(control("More "+label,"more",()=>read({...query,after:report.next_after})));
    return list;
  }
  if(query.status==="observed"){
    panel.append(assessments(report.observations || [],true),teachingExamples());
    return report.checked+" current "+(report.checked===1?"observation":"observations")+(report.partial?", partial coverage":"");
  }
  const chart=element("section","","ledger");
  const heading=element("div","","heading");
  const checked=report.checked || report.open;
  const filter=element("details","","monitorFilters");
  filter.dataset.subject="@filters";
  const summary=element("summary",active.length?"Filters · "+active.map(([k,v])=>k==="status"?reviewLabel(v):v).join(" · "):"Filters");
  summary.dataset.control="filters";
  filter.append(summary);
  const form=element("form","");
  for(const [key,text,options] of [
    ["impact","Impact",["high","medium","low"]],
    ["confidence","Confidence",["reproduced","supported","limited"]],
    ["status","Status",["awaiting_decision","in_review","needs_reassessment","awaiting_verification","failed","deferred"]],
    ["search","Search reports"],["agent","Reviewer ID"],["subject","Component or connection ID"]
  ]) {
    if(key==="status" && query.at) continue;
    const field=element(options?"select":"input","");
    field.name=key;
    field.dataset.control=key;
    if(options) {
      field.add(new Option("Any",""));
      for(const value of options) field.add(new Option(key==="status"?reviewLabel(value):value,value));
    } else {
      field.maxLength=128;
      if(key!=="search") field.pattern="[a-z0-9]+([._\\-][a-z0-9]+)*";
    }
    field.value=query[key] || "";
    const label=element("label",text);
    label.append(field);
    form.append(label);
  }
  form.onsubmit=event=>{
    event.preventDefault();
    const next={at:query.at,topic:query.topic};
    for(const [key,value] of new FormData(form)) if(value.trim()) next[key]=value.trim();
    read(next);
  };
  const submit=element("button","Apply filters","action");
  submit.dataset.control="apply";
  const clear=control("Reset","reset",()=>read({at:query.at}));
  clear.type="button";
  form.append(submit,clear);
  filter.append(form);
  panel.append(filter);
  const available=report.open || checked && !report.partial;
  const total=element("strong",available?String(report.open):"—","openCount");
  const titleText=report.open===1?"Open finding":"Open findings";
  const title=element("h2",titleText);
  if(query.topic) title.append(element("small",name(query.topic)));
  heading.append(total,title);
  chart.append(heading);
  if(report.partial) chart.append(element("p","Partial coverage · some subjects or sources are unavailable.","warn"));
  if(report.gap) chart.append(element("small","Earlier changes are unavailable for this scope."));
  const points=report.trend;
  if(points.length){
    const max=Math.max(1,...points.map(point=>point.open));
    const first=points[0],last=points.at(-1),span=last.recorded_at-first.recorded_at;
    const plot=element("div","","historyPlot");
    const svg=document.createElementNS("http://www.w3.org/2000/svg","svg");
    svg.setAttribute("viewBox","0 0 640 160");
    svg.setAttribute("preserveAspectRatio","none");
    svg.setAttribute("aria-hidden","true");
    const path=document.createElementNS(svg.namespaceURI,"path");
    let line="";
    const table=element("table","");
    table.append(element("caption","Open findings after each recorded change"));
    const header=table.createTHead().insertRow();
    for(const text of ["Revision","Recorded","Change","Open"]) header.append(element("th",text));
    const rows=table.createTBody();
    const label=point=>(labels[point.change] || "Retained baseline");
    const choose=point=>read({...query,after:undefined,at:point.revision});
    const byTime=span>0 && points.every((p,i)=>!i || (p.recorded_at-points[i-1].recorded_at)/span>=.1);
    plot.append(svg,element("span",max,"peak"),element("span","0","base"));
    for(const [index,point] of points.entries()) {
      // Commits in the same second have a known order but no finer timestamp.
      const x=byTime?(point.recorded_at-first.recorded_at)/span:points.length===1 ? .5 : index/(points.length-1);
      const y=1-point.open/max;
      line+=(index?" H"+640*x+" V":"M"+640*x+" ")+160*y;
      const row=rows.insertRow();
      const pick=control("r"+point.revision,"revision-"+point.revision,()=>choose(point),"choice");
      const description="r"+point.revision+", "+label(point)+", "+when(point)+", "+point.open+" open";
      pick.setAttribute("aria-label",description);
      pick.setAttribute("aria-pressed",String(query.at===point.revision));
      row.insertCell().append(pick);
      for(const value of [when(point),label(point),point.open]) row.insertCell().textContent=value;
      if(points.length<=12 || point===last || point.revision===query.at) {
        const dot=control("","point-"+point.revision,()=>choose(point),"point");
        dot.title=description;
        dot.setAttribute("aria-label",description);
        dot.setAttribute("aria-pressed",String(query.at===point.revision));
        dot.style.left=x*100+"%";
        dot.style.top=y*100+"%";
        plot.append(dot);
      }
    }
    path.setAttribute("d",line);
    svg.append(path);
    const axis=element("div","","plotAxis");
    for(const point of first===last?[first]:[first,last]) {
      const tick=element("span",first===last?when(point):byTime?new Date(point.recorded_at*1000).toLocaleString():"r"+point.revision);
      tick.title=when(point);
      if(first===last) axis.style.justifyContent="center";
      axis.append(tick);
    }
    chart.append(plot,axis,element("small",first===last?"One recorded observation":byTime?"Time of change":"Review order · closely spaced changes"));
    const changes=element("details","","changeTable");
    changes.dataset.subject="@history";
    const summary=element("summary","Change table");
    summary.dataset.control="table";
    changes.append(summary,table);
    chart.append(changes);
  } else chart.append(element("p",query.status?"Clear the live status filter to see history.":active.length?"No comparable changes match these filters.":checked?"No comparable changes in this scope.":"No classified assessments yet. Ask an agent to check a component or connection at its next review.","emptyTrend"));
  const health=element("section","","ledger");
  health.append(element("h2","Health checks"));
  const tags=[...new Set([...Object.keys(names),...Object.keys(report.topics)])];
  const coverage=element("details","","changeTable");
  coverage.dataset.subject="@coverage";
  const legend=element("summary","Check details");
  legend.dataset.control="coverage";
  const data=element("table","");
  data.append(element("caption","Coverage of this checkout"+(report.at?" at r"+report.at:"")+(report.partial?" · partial":"")));
  const head=data.createTHead().insertRow();
  for(const t of ["Topic","Open","Assessment"]) head.append(element("th",t));
  const entries=data.createTBody();
  const counts=map=>Object.entries(map).map(([label,n])=>n+" "+label).join(", ");
  coverage.append(legend,data);
  const high=Math.max(1,...Object.values(report.topics).map(row=>row.open));
  for(const tag of tags) {
    const row=Object.hasOwn(report.topics,tag)?report.topics[tag]:null;
    const pick=()=>read({...query,after:undefined,topic:query.topic===tag?undefined:tag});
    const b=control("","tag-"+tag,pick,"topicBar");
    b.disabled=!row && (tag!=="dead-code" || !!query.at);
    b.setAttribute("aria-pressed",String(query.topic===tag));
    b.append(element("span",name(tag)));
    const track=element("span","","track");
    if(row) {
      const bar=element("span","");
      bar.style.width=row.open/high*100+"%";
      track.append(bar);
    }
    const status=!row?(report.partial?"Partial":active.length?"No match":"Unchecked"):!row.checked?"Unclassified":row.stale?"Stale":row.failed?"Failed":row.pending?"Pending":report.partial?"Partial":"";
    const count=row?.checked && (row.open || !status)?String(row.open):"";
    const value=[count && count+" open",status].filter(Boolean).join(" · ");
    b.append(" ",track,element("span",value));
    const entry=entries.insertRow();
    const jump=control(name(tag),"breakdown-"+tag,pick,"choice");
    jump.setAttribute("aria-pressed",b.getAttribute("aria-pressed"));
    jump.disabled=b.disabled;
    entry.insertCell().append(jump);
    const checks=row?[row.checked+" assessed",row.pending && row.pending+" pending",row.failed && row.failed+" failed",
      row.stale && row.stale+" stale",row.unclassified && row.unclassified+" unclassified"].filter(Boolean).join(", "):status;
    const impact=row && counts(row.impact),confidence=row && counts(row.confidence);
    const latest=row && new Date(row.latest*1000).toLocaleString();
    const details=[checks,report.partial && row && "Partial coverage",impact && "Impact "+impact,
      confidence && "Confidence "+confidence,latest && "Last check "+latest].filter(Boolean);
    const description=[name(tag),value,...(row?details:[])].filter(Boolean).join(", ");
    b.title=description;
    for(const choice of [jump,b]) choice.setAttribute("aria-label",description);
    entry.insertCell().textContent=count || "—";
    const cell=entry.insertCell();
    cell.append(element("div",details[0]));
    if(details.length>1) cell.append(element("small",details.slice(1).join(" · ")));
    health.append(b);
  }
  health.append(element("small","Counts cover assessed subjects. Topics can overlap."));
  health.append(coverage);
  if(query.topic && (query.topic!=="dead-code" || query.at) && !Object.hasOwn(report.topics,query.topic)) health.append(control("All topics","clear",()=>read({...query,topic:undefined,after:undefined})));
  const list=assessments(report.opportunities,false);
  if(!query.at && query.topic==="dead-code") {
    const check=element("section","","ledger opportunities");
    const heading=element("div","","heading");
    const title=element("h2","Declaration usage");
    check.setAttribute("aria-live","polite");
    heading.append(title,control("Open graph","usage-graph",openGraph,"choice"));
    check.append(heading);
    if(usage) {
      const {anchor,result}=usage;
      title.textContent+=" · "+(result?name(result.status):"No candidate");
      const explanation=result?.status==="candidate"?"Atlas found no incoming references to this private declaration in the checked scope.":
        result?result.summary[0].toUpperCase()+result.summary.slice(1)+".":"The declaration is exported or has a known reference.";
      check.append(element("strong",anchor.file+" · "+anchor.signature),element("p",explanation));
      if(result) check.append(element("small","Ask an agent to verify external callers, registration and runtime uses before considering removal."));
    } else {
      check.append(element("p","Select a declaration in the graph and choose Check usage in Monitor."));
    }
    panel.append(check);
  }
  panel.append(chart,health,list);
  return [query.at?"History r"+query.at:"Live",query.topic && name(query.topic),
    active.length && summary.textContent,available?report.open+" "+titleText.toLowerCase():"Open count unavailable",
    report.partial && "Partial coverage"].filter(Boolean).join(", ");
}

// These comparisons are teaching material, never assessments or project facts.
function teachingExamples(){
  const examples=element("section","","ledger opportunities");
  examples.append(element("h2","Teaching examples"),element("small","Independent of this checkout"));
  for(const [id,title,problem,tradeoff,test] of [
    ["construction","Shared function or Factory?",
      "Several callers construct the same client. If the rule changes for all of them together, put it in one function.",
      "A Factory helps when the choice of implementation also changes setup. With one simple constructor it adds a detour. Keep lookalike code separate when the rules change independently.",
      "Change one setup rule. Check that every caller receives the right implementation and that unrelated callers stay unchanged."],
    ["validation","Should both services validate the same input?",
      "A caller can reject an invalid request early. A service still needs to check input from every caller.",
      "Share the contract and its examples. Removing an independent check can leave another entry point unprotected.",
      "Send the same valid, blank and malformed values through the caller and directly to the service. Compare the outcomes."],
    ["readiness","When is a deployment ready for traffic?",
      "A Kubernetes readiness probe asks whether an instance can serve requests. A running process may still be loading data.",
      "Compare the probe path in the manifest with the handler. A check that depends on every upstream can remove healthy instances during a partial outage.",
      "Delay startup in a test deployment. Observe when traffic reaches the instance. The manifest alone only shows the intended behavior."]
  ]) {
    const item=element("details","");
    item.dataset.subject="@"+id;
    const summary=element("summary",title);
    summary.dataset.control=id;
    item.append(summary,element("p",problem),element("p",tradeoff),element("strong","How to check"),element("p",test));
    examples.append(item);
  }
  return examples;
}
