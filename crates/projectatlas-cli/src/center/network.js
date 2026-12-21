"use strict";

// Layout is local presentation. File IDs, direction, grouping, metrics and
// evidence all come from one verified service response.
function networkPositions(files,links,orbit){
  const golden=Math.PI*(3-Math.sqrt(5));
  const points=files.map((file,i)=>{
    const angle=i*golden, radius=65*Math.sqrt(i+1);
    return {x:Math.cos(angle)*radius,y:Math.sin(angle)*radius,z:orbit?radius*Math.sin(angle*2):0};
  });
  if(files.length<8) return points.map((p,i)=>{
    const angle=Math.PI*2*i/files.length;
    return {...p,x:240*Math.sin(angle),y:-185*Math.cos(angle)};
  });
  // Small deterministic spring layout. The service caps this at 96 files.
  for(let step=0;step<68;step++){
    const force=points.map(p=>({x:-p.x*.023,y:-p.y*.038,z:-p.z*.023}));
    function push(i,j,k){
      const dx=points[j].x-points[i].x,dy=points[j].y-points[i].y,dz=points[j].z-points[i].z;
      force[i].x+=k*dx;force[i].y+=k*dy;force[i].z+=k*dz;
      force[j].x-=k*dx;force[j].y-=k*dy;force[j].z-=k*dz;
    }
    for(let i=0;i<points.length;i++)for(let j=0;j<i;j++){
      const a=points[i],b=points[j];
      push(i,j,-480/Math.max(1,(a.x-b.x)**2+(a.y-b.y)**2+(a.z-b.z)**2));
    }
    for(const edge of links)push(edge.source,edge.target,.065);
    points.forEach((p,i)=>{
      const factor=Math.min(1,24/Math.max(1,Math.hypot(force[i].x,force[i].y,force[i].z)))*(1-step/68);
      p.x+=factor*force[i].x;p.y+=factor*force[i].y;p.z+=factor*force[i].z;
    });
  }
  return points;
}

function drawNetwork({files,links,truncated},camera,actions) {
  const toolbar=byId("networkTools"),summary=byId("summary"),preview=byId("preview");
  const groups=[...new Set(files.flatMap(f=>f.group==null?[]:[f.group]))];
  const basename=path=>path.split("/").pop();
  const colors=["var(--mint)","var(--gold)","var(--sub)","var(--ink)"];
  const names=files.map(file=>basename(file.path));
  const fileLabel=i=>{
    const name=names[i];
    if(names.indexOf(name)===names.lastIndexOf(name))return name;
    const parts=files[i].path.split("/");
    return parts.slice(parts.at(-2)==="src"?-3:-2).join("/");
  };
  const title=edge=>files[edge.source].path+" "+edge.kind.value+" "+files[edge.target].path;
  const byPath=path=>files.findIndex(file=>file.path===path);
  if(byPath(camera.path)<0) camera.path=null;
  const defaults={x:0,y:0,yaw:0,pitch:0,zoom:1};
  if(!camera.zoom) Object.assign(camera,defaults);
  const flat=networkPositions(files,links,false);
  let space;
  const stage=element("div","","networkPlot");
  const vector=tag=>document.createElementNS("http://www.w3.org/2000/svg",tag);
  const svg=vector("svg");
  svg.setAttribute("aria-hidden","true");
  stage.append(svg);
  toolbar.hidden=false;
  state("Network · "+(truncated?"Partial index sample":"Indexed file links")+" · Metrics for this view");
  function chooser(name,values,value,change){
    const select=element("select","");
    select.setAttribute("aria-label",name);
    for(const [key,text] of values)select.add(new Option(text,key));
    select.value=value;
    select.onchange=()=>change(select.value);
    return select;
  }
  const groupOptions=[["","All groups"],...groups.map((id,i)=>[files[id].path,"Group "+(i+1)+" · "+fileLabel(id)])];
  if(files.some(file=>file.group==null)) groupOptions.push(["-","Unconnected in view"]);
  if(!groupOptions.some(([key])=>key===camera.group)) camera.group="";
  const group=chooser("Group",groupOptions,camera.group,value=>{
    camera.group=value;camera.path=null;Object.assign(camera,defaults);render();describe();
  });
  const metric=chooser("Size by",[["degree","Neighbors"],["rank","PageRank"]],camera.metric||"degree",value=>{
    camera.metric=value;paint();
  });
  const arrows=chooser("Arrows",[["auto","Auto arrows"],["always","Always show arrows"],["off","Hide arrows"]],camera.arrows||"auto",value=>{
    camera.arrows=value;highlight();
  });
  const mode=button("3D",()=>{camera.orbit=!camera.orbit;render();},"");
  const fit=button("Fit",()=>{Object.assign(camera,defaults);paint();},"");
  function zoom(factor){camera.zoom=Math.max(.35,Math.min(8,camera.zoom*factor));paint();}
  const minus=button("−",()=>zoom(1/1.3),""),plus=button("+",()=>zoom(1.3),"");
  minus.setAttribute("aria-label","Zoom out");plus.setAttribute("aria-label","Zoom in");
  toolbar.append(group,metric,arrows,mode,minus,plus,fit);
  const swap=byId("list");
  swap.hidden=false;
  swap.onclick=()=>{camera.list=!camera.list;render();};
  let hovered,selectedEdge,visible,shown;
  const active=i=>!camera.group || (files[i].group==null?"-":files[files[i].group].path)===camera.group;
  function describe(){
    const i=byPath(camera.path);
    if(i<0){
      inspector.replaceChildren(element("h2","File connections"),
        element("p","Select a file for its neighbors or open it to explore individual declarations."),
        element("p","Lines show indexed links between files. Dashed lines link documentation. Groups connect files in either direction."),
        element("p","PageRank follows directed links. Both metrics describe this sample. An isolated file can still have other callers."));
      return;
    }
    const file=files[i];
    inspector.replaceChildren(element("h2",fileLabel(i)),element("p",file.path),
      element("p",file.degree+(file.degree===1?" neighbor":" neighbors")+" · PageRank "+file.rank.toFixed(4)),
      button("Explore connections",()=>actions.open(file.path)),
      button("Open file",()=>actions.source(file.path,1)));
    const adjacent=links.filter(link=>link.source===i || link.target===i);
    for(const link of adjacent){
      const other=link.source===i?link.target:link.source;
      const item=button((link.source===i?"→ ":"← ")+link.kind.value+" · "+fileLabel(other),()=>inspectLink(link));
      item.title=title(link);
      inspector.append(item);
    }
    if(!adjacent.length)inspector.append(element("p","No cross-file links in this sample."));
  }
  function inspectLink(link){
    selectedEdge=link;
    inspector.replaceChildren(element("h2",link.kind.value),element("p",files[link.source].path+" → "+files[link.target].path),
      element("p",link.count+(link.count===1?" indexed relation":" indexed relations")));
    for(const span of link.occurrences){
      const path=files[link.source].path;
      inspector.append(button(basename(path)+" · "+span.start_line+":"+span.start_column,
        ()=>actions.source(path,span.start_line)));
    }
    if(!link.occurrences.length || link.truncated) inspector.append(element("p","Source locations incomplete.","warn"));
    for(const i of [link.source,link.target])inspector.append(button("Show "+fileLabel(i),()=>select(i)));
    highlight();
  }
  function select(i){
    selectedEdge=null;camera.path=files[i].path;describe();highlight();
  }
  const nodes=files.map((file,i)=>{
    const node=button("",()=>select(i),"networkFile");
    node.title=file.path;
    node.setAttribute("aria-label",file.path);
    node.append(element("span",fileLabel(i)));
    node.style.setProperty("--group",file.group==null?"var(--sub)":colors[groups.indexOf(file.group)%colors.length]);
    node.classList.toggle("isolated",file.group==null);
    node.ondblclick=()=>actions.open(file.path);
    node.onfocus=node.onpointerenter=()=>{hovered=i;highlight();};
    node.onblur=node.onpointerleave=()=>{hovered=undefined;highlight();};
    node.onkeydown=e=>{
      if(e.key==="Enter" && e.shiftKey){e.preventDefault();actions.open(file.path);}
    };
    stage.append(node);
    return node;
  });
  // Spread parallel families and reverse links around the same file pair.
  const pairs=new Map(),bends=[];
  links.forEach(({source,target},index)=>{
    const key=Math.min(source,target)+"/"+Math.max(source,target);
    if(!pairs.has(key))pairs.set(key,[]);
    pairs.get(key).push(index);
  });
  for(const rows of pairs.values())rows.forEach((index,i)=>{
    const {source,target}=links[index];
    bends[index]=(i-(rows.length-1)/2)*(source<target?1:-1);
  });
  const strokes=links.map(link=>{
    const path=vector("path");
    path.classList.toggle("document",link.kind.value==="documents");
    path.onclick=()=>{inspectLink(link);if(inspector.hidden)byId("toggleDetails").click();};
    const hint=vector("title");hint.textContent=title(link);path.append(hint);
    svg.append(path);
    return path;
  });
  function highlight(){
    const i=hovered??byPath(camera.path);
    const edge=hovered==null && selectedEdge;
    const near=new Set();
    if(!edge && i>=0)near.add(i);
    links.forEach((link,n)=>{
      const active=edge ? link===edge : link.source===i || link.target===i;
      if(active){near.add(link.source);near.add(link.target);}
      strokes[n].classList.toggle("lit",active);
      strokes[n].classList.toggle("directed",arrows.value==="always" || arrows.value==="auto" && active);
    });
    stage.classList.toggle("highlight",near.size>0);
    nodes.forEach((node,n)=>{
      node.classList.toggle("near",near.has(n));
      node.setAttribute("aria-pressed",String(files[n].path===camera.path));
    });
    preview.textContent=edge ? title(edge) : i>=0 ? files[i].path :
      "Dashed lines link documentation · "+(camera.orbit?"Drag to orbit":"Drag to pan")+" · Scroll to zoom";
    if(!edge && i>=0 && files[i].path===camera.path && inspector.hidden)
      preview.append(" · Double-click to explore or choose Show details");
  }
  function paint(){
    if(camera.list || !visible?.length || !stage.clientWidth)return;
    const w=stage.clientWidth,h=stage.clientHeight;
    const points=camera.orbit ? (space??=networkPositions(files,links,true)) : flat;
    const projected=points.map(point=>{
      if(!camera.orbit)return point;
      const {x,y,z}=point,a=camera.yaw,b=camera.pitch;
      const depth=z*Math.cos(a)-x*Math.sin(a);
      const k=2400/Math.max(1200,2400-depth*Math.cos(b)-y*Math.sin(b));
      return {x:(x*Math.cos(a)+z*Math.sin(a))*k,y:(y*Math.cos(b)-depth*Math.sin(b))*k,z:k};
    });
    const xs=visible.map(i=>projected[i].x),ys=visible.map(i=>projected[i].y);
    const left=Math.min(...xs),top=Math.min(...ys),width=Math.max(...xs)-left,height=Math.max(...ys)-top;
    const sx=(w-84)/Math.max(width,1),sy=(h-86)/Math.max(height,1);
    const scale=Math.min(sx,sy);
    const stretch=camera.orbit || visible.length<8 ? 1 : 2;
    const density=Math.min(1,Math.sqrt(w*h/(visible.length*4800)));
    const max=Math.max(...visible.map(i=>files[i][metric.value]),.001);
    const positions=projected.map(({x,y,z},i)=>{
      const r=(4+9*Math.sqrt(files[i][metric.value]/max))*(camera.orbit?z:1)*density;
      const cx=(x-left-width/2)*Math.min(sx,scale*stretch),cy=(y-top-height/2)*Math.min(sy,scale*stretch);
      return {cx,cy,r};
    });
    // Resolve collisions before applying the 2D camera. Keep the 3D projection
    // intact so that users can orbit around objects at different depths.
    if(!camera.orbit)for(let pass=0;pass<14;pass++){
      for(const i of visible)for(const j of visible){
        if(j>=i)break;
        const a=positions[i],b=positions[j],dx=b.cx-a.cx,dy=b.cy-a.cy;
        const gap=Math.max(26,a.r+b.r+18)*density+7;
        if(Math.abs(dx)>=gap || Math.abs(dy)>=gap)continue;
        const distance=Math.hypot(dx,dy);
        if(distance>=gap || distance===0)continue;
        const k=.5*(gap-distance)/distance;
        a.cx-=dx*k;a.cy-=dy*k;b.cx+=dx*k;b.cy+=dy*k;
      }
    }
    positions.forEach((point,i)=>{
      const {r}=point;
      const cx=point.cx=point.cx*camera.zoom+w/2+camera.x,cy=point.cy=point.cy*camera.zoom+h/2+camera.y;
      const node=nodes[i];
      node.style.left=cx+"px";node.style.top=cy+"px";
      node.style.setProperty("--diameter",2*r+"px");
      node.style.zIndex=camera.orbit?String(Math.round(projected[i].z*10)):"";
    });
    // Prefer readable hub names. Pointer and keyboard focus reveal the rest.
    const labels=[];
    for(const i of [...visible].sort((a,b)=>files[b][metric.value]-files[a][metric.value])){
      const {cx,cy,r}=positions[i];
      const width=Math.min(145,fileLabel(i).length*7+8);
      const x=Math.max(width/2,Math.min(cx,w-width/2));
      const y=[cy+r+13,cy-r-13].find(y=>y>10 && y<h-10 &&
        !labels.some(box=>Math.abs(box.x-x)<(width+box.width)/2+8 && Math.abs(box.y-y)<24) &&
        !visible.some(j=>j!==i && Math.abs(positions[j].cx-x)<width/2+positions[j].r && Math.abs(positions[j].cy-y)<positions[j].r+9));
      const show=labels.length<Math.max(5,Math.round(w*h/48000)*camera.zoom) && y!==undefined && cx>0 && cx<w;
      if(show)labels.push({x,y,width});
      nodes[i].classList.toggle("named",show);
      nodes[i].style.setProperty("--shift",x-cx+"px");
      nodes[i].style.setProperty("--rise",((y??cy+r+13)-cy-9)+"px");
    }
    for(const n of shown){
      const link=links[n],a=positions[link.source],b=positions[link.target];
      const dx=b.cx-a.cx,dy=b.cy-a.cy,len=Math.max(1,Math.hypot(dx,dy));
      const bend=bends[n]*Math.min(32,len/3);
      const qx=(a.cx+b.cx)/2-dy*bend/len,qy=(a.cy+b.cy)/2+dx*bend/len;
      const trim=(b.r+3)/Math.max(1,Math.hypot(b.cx-qx,b.cy-qy));
      const x=b.cx-(b.cx-qx)*trim,y=b.cy-(b.cy-qy)*trim;
      strokes[n].setAttribute("d","M"+a.cx+" "+a.cy+" Q"+qx+" "+qy+" "+x+" "+y);
    }
    highlight();
  }
  const defs=vector("defs"),marker=vector("marker"),tip=vector("path");
  for(const [k,v] of Object.entries({id:"networkArrow",markerWidth:8,markerHeight:8,refX:7,refY:4,orient:"auto",markerUnits:"userSpaceOnUse"}))marker.setAttribute(k,v);
  tip.setAttribute("d","M0 0 L8 4 L0 8 Z");marker.append(tip);defs.append(marker);svg.prepend(defs);
  stage.onwheel=event=>{
    if(event.ctrlKey || event.metaKey)return;
    event.preventDefault();zoom(Math.exp(-Math.max(-100,Math.min(100,event.deltaY))*.0025));
  };
  let drag;
  stage.onpointerdown=e=>{
    if(e.button!==0 || e.target.closest("button,path"))return;
    drag={x:e.clientX,y:e.clientY};stage.setPointerCapture(e.pointerId);
  };
  stage.onpointermove=e=>{
    if(!drag)return;
    const x=e.clientX-drag.x,y=e.clientY-drag.y;drag={x:e.clientX,y:e.clientY};
    if(camera.orbit){camera.yaw+=x*.008;camera.pitch+=y*.008;}
    else {camera.x+=x;camera.y+=y;}
    paint();
  };
  stage.onlostpointercapture=()=>{drag=null;};
  stage.onkeydown=e=>{
    if(e.ctrlKey||e.metaKey||e.altKey)return;
    const step={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];
    if(!step)return;
    e.preventDefault();
    if(camera.orbit){camera.yaw+=step[0]*.15;camera.pitch+=step[1]*.15;}
    else{camera.x+=step[0]*30;camera.y+=step[1]*30;}
    paint();
  };
  function render(){
    visible=files.map((_,i)=>i).filter(active);
    shown=links.map((_,n)=>n).filter(n=>active(links[n].source)&&active(links[n].target));
    selectedEdge=hovered=undefined;
    preview.textContent="";
    swap.textContent=camera.list?"Graph view":"List view";
    mode.textContent=camera.orbit?"2D":"3D";
    for(const item of [mode,arrows,metric,fit,minus,plus])item.hidden=!!camera.list;
    summary.textContent=visible.length+" files · "+shown.length+" links"+(truncated?" · Partial results":"");
    canvas.replaceChildren();
    if(!visible.length){
      canvas.append(element("p","No indexed files in this selection. Change the content filter or find a file."));
      return;
    }
    if(camera.list){
      for(const i of visible)canvas.append(button(files[i].path,()=>select(i),"result networkFileRow"));
      for(const n of shown)canvas.append(button(title(links[n]),()=>inspectLink(links[n]),"result networkEdge"));
      return;
    }
    nodes.forEach((node,i)=>node.hidden=!active(i));
    strokes.forEach((path,n)=>path.style.display=shown.includes(n)?"":"none");
    canvas.append(stage);
    paint();
  }
  render();describe();
  const observer=new ResizeObserver(paint);
  observer.observe(stage);
  return observer;
}
