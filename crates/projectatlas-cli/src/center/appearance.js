"use strict";
// Codex files are data. Only a normalized gallery is sent to the local settings store.
const themePrefix="codex-theme-v1:";
const classicName="ProjectAtlas Classic";
const builtInThemes=[
  ["Dark","dark","#102321","#f1f8f6","#8beac4"],
  ["Light","light","#f8fafb","#172e31","#00674d"],
  [classicName,"dark","#132223","#f2f7f6","#a2e8cf"]
].map(([name,variant,surface,ink,accent])=>({
  name,payload:{variant,codeThemeId:variant==="dark"?"one-dark":"github-light",theme:{
    surface,ink,accent,contrast:50,fonts:{ui:null,code:null},opaqueWindows:true,
    semanticColors:variant==="dark"?{diffAdded:"#8beac4",diffRemoved:"#ff9a94",skill:"#92d9ff"}:
      {diffAdded:"#00674d",diffRemoved:"#ac2428",skill:"#235da7"}
  }}
}));
const validName=value=>typeof value==="string" && value.trim()===value &&
  /^[\p{L}\p{N} _+.-]+$/u.test(value) && new TextEncoder().encode(value).length<=96;
const validColor=value=>typeof value==="string" && /^#[\da-f]{6}$/i.test(value);

function parseTheme(text) {
  const size=new TextEncoder().encode(text).length;
  if(size>16384) throw Error("Choose a theme smaller than 16 KiB.");
  const raw=text.trim();
  if(!raw.startsWith(themePrefix) && !raw.startsWith("{")) throw Error("Use a codex-theme-v1: string or a JSON theme.");
  const body=raw.startsWith(themePrefix)?raw.slice(themePrefix.length):raw;
  let value;
  try { value=JSON.parse(body); } catch {throw Error("The theme contains invalid JSON.");}
  const extra=[];
  let fields=0;
  function object(data,keys) {
    if(!data || typeof data!=="object" || Array.isArray(data)) throw Error("Missing theme details.");
    for(const key of Object.keys(data)) {
      fields++;
      if(!keys.includes(key)) {
        const v=data[key];
        if(!validName(key) || !(v===null || ["number","boolean"].includes(typeof v) || validName(v) || validColor(v)))
          throw Error("The theme contains unsupported data.");
        extra.push(key);
      }
    }
  }
  object(value,["variant","codeThemeId","theme"]);
  const {variant,codeThemeId,theme}=value;
  object(theme,["accent","contrast","fonts","ink","opaqueWindows","semanticColors","surface"]);
  const {accent,contrast,fonts,ink,opaqueWindows,semanticColors,surface}=theme;
  object(fonts,["ui","code"]);
  object(semanticColors,["diffAdded","diffRemoved","skill"]);
  // A repeated JSON key would otherwise silently replace the first value.
  const keys=Array.from(body.matchAll(/"(?:\\.|[^"\\])*"\s*(:)?/g)).filter(m=>m[1]);
  if(keys.length!==fields) throw Error("Use each theme field only once.");
  const {diffAdded,diffRemoved,skill}=semanticColors;
  if(![surface,ink,accent,diffAdded,diffRemoved,skill].every(validColor))
    throw Error("Colors must contain a # and six hex digits.");
  if(!["light","dark"].includes(variant) || !validName(codeThemeId) || typeof opaqueWindows!=="boolean" ||
    !Number.isInteger(contrast) || contrast<0 || contrast>100 || ![fonts.ui,fonts.code].every(v=>v===null || validName(v)))
    throw Error("Check the theme variant, contrast, fonts and opacity.");
  return {extra,payload:{variant,codeThemeId,theme:{accent,contrast,fonts:{ui:fonts.ui,code:fonts.code},
    ink,opaqueWindows,semanticColors:{diffAdded,diffRemoved,skill},surface}}};
}

function mixColor(from,to,amount) {
  const byte=(hex,i)=>parseInt(hex.slice(i,i+2),16);
  return "#"+[1,3,5].map(i=>Math.round(byte(from,i)*(1-amount)+byte(to,i)*amount).toString(16).padStart(2,"0")).join("");
}
function luminance(hex) {
  return [1,3,5].reduce((n,i,index)=>{
    const c=parseInt(hex.slice(i,i+2),16)/255;
    return n+[.2126,.7152,.0722][index]*(c<=.04045?c/12.92:((c+.055)/1.055)**2.4);
  },0);
}
function hasFont(family) {
  const ctx=document.createElement("canvas").getContext("2d");
  if(!ctx) return false;
  const width=base=>{
    ctx.font='25px "' + family + '",'+base;
    return ctx.measureText("WwmMiii 0123456789").width;
  };
  return width("serif")===width("monospace");
}

// Contrast corrections affect rendering only. Export always uses the user's colors.
function paintTheme(entry) {
  const {variant,codeThemeId,theme:p}=entry.payload;
  const root=document.documentElement;
  const warnings=[];
  const base=p.surface;
  const end=luminance(base)>.179?"#000000":"#ffffff";
  const ratio=(a,b)=>{
    const x=luminance(a)+.05,y=luminance(b)+.05;
    return Math.max(x,y)/Math.min(x,y);
  };
  const panel=mixColor(base,end,.025+.00062*p.contrast);
  const target=ratio(panel,end)>=4.5?panel:base;
  const readable=(color,label)=>{
    let adjusted=color;
    for(let i=1;i<=20 && Math.min(ratio(adjusted,base),ratio(adjusted,target))<4.5;i++) adjusted=mixColor(color,end,i/20);
    if(adjusted!==color && label) warnings.push(label+" contrast adjusted");
    return adjusted;
  };
  const ink=readable(p.ink,"Text"),accent=readable(p.accent,"Accent");
  const extra=p.semanticColors;
  const font=(family,fallback)=>{
    if(!family) return fallback;
    if(hasFont(family)) return '"'+family+'",'+fallback;
    warnings.push(family+" unavailable");
    return fallback;
  };
  const styles={
    "color-scheme":variant,"font-family":font(p.fonts.ui,"system-ui,sans-serif"),
    "--code-font":font(p.fonts.code,"ui-monospace"),"--base":base,"--panel":target,"--ink":ink,
    "--sub":readable(mixColor(ink,base,.23)),"--line":mixColor(base,ink,.14+p.contrast*.0018),
    "--mint":accent,"--gold":readable(variant==="dark"?"#ffd191":"#805500"),
    "--theme-follow":readable(extra.skill,"Activity"),"--added":readable(extra.diffAdded,"Added code"),
    "--removed":readable(extra.diffRemoved,"Removed code")
  };
  const classic=entry.name===classicName && entry.imported===undefined;
  root.toggleAttribute("data-appearance",!classic);
  for(const [key,value] of Object.entries(styles)) {
    if(classic) root.style.removeProperty(key);
    else root.style.setProperty(key,value);
  }
  if(!p.opaqueWindows) warnings.push("Browser windows stay opaque");
  if(entry.imported!==undefined) warnings.push("Plain text preview. "+codeThemeId+" stays in the export.");
  return warnings;
}

function setupAppearance(store) {
  let gallery,dialog;
  const builtIn=name=>builtInThemes.some(item=>item.name===name);
  const items=()=>[...builtInThemes,...gallery.saved];
  const active=()=>items().find(item=>item.name===gallery.active);
  const trigger=()=>{
    const b=button("",open,"appearanceTrigger");
    b.append(element("span","Appearance"));
    b.title="Settings · Appearance";
    b.setAttribute("aria-label","Appearance");
    b.setAttribute("aria-haspopup","dialog");
    return b;
  };
  byId("bar").append(trigger());

  // Only an invalidation crosses windows. Read the authoritative gallery under this session.
  const changes=new BroadcastChannel("center-appearance");
  let reload=false;
  async function refresh(){
    if(dialog?.open){reload=true;return;}
    try {
      const current=await store();
      if(dialog?.open){reload=true;return;}
      if(gallery && current.revision<=gallery.revision) return;
      gallery=current;
      paintTheme(active());
    } catch { /* Leave the last confirmed appearance in place. */ }
  }
  changes.onmessage=refresh;
  window.addEventListener("focus",refresh);
  const ready=refresh();

  async function publish(fields){
    gallery=await store({...gallery,...fields});
    changes.postMessage(gallery.revision);
  }
  async function presets(settings,apply) {
    await ready;
    if(dialog?.open)return;
    await refresh();
    if(dialog?.open)return;
    dialog=element("dialog","","appearance presets");
    dialog.setAttribute("aria-label","Graph presets");
    const box=dialog;
    document.body.append(box);
    const close=()=>{
      if(box.inert)return;
      box.close();box.remove();
      if(reload){reload=false;refresh();}
    };
    box.oncancel=e=>{e.preventDefault();close();};
    const heading=element("div","","heading");
    heading.append(element("h2","Graph presets"),button("Close",close,""));
    box.append(heading);
    const note=element("p","");
    note.setAttribute("role","status");
    if(!gallery){
      note.textContent="Preferences unavailable. Reopen to retry.";
      box.append(note);box.showModal();
      return;
    }
    const items=gallery.presets||[];
    const rows=element("div","");
    const form=element("form","");
    const name=element("input","");
    name.setAttribute("aria-label","Preset name");
    name.placeholder="Name this view";
    name.maxLength=96;
    const save=element("button","Save preset","primary");
    form.append(name,save);
    async function commit(presets){
      if(box.inert)return;
      box.inert=true;
      try{
        await publish({presets});
        box.inert=false;
        close();
      }catch(error){
        box.inert=false;
        reload=true;
        form.inert=rows.inert=true;
        note.textContent=error.status===409?"Preferences changed in another window. Reopen to reload.":"Save failed. Reopen to retry.";
      }
    }
    for(const entry of items){
      const row=element("div","","heading");
      const use=button(entry.name,()=>{
        const reason=apply(entry);
        if(reason)note.textContent=reason;
        else close();
      },"");
      const remove=button("Remove",()=>{
        remove.textContent="Confirm removal";
        remove.onclick=()=>commit(items.filter(item=>item!==entry));
      },"");
      remove.setAttribute("aria-description",entry.name);
      const view=entry.view;
      const layout=view.kind==="network"?(view.orbit?"3D network":"Network"):(view.focus?"Focus":"Dependencies");
      row.append(use,element("small",layout+(entry.list?" · List":"")+" · "+entry.selection),remove);
      rows.append(row);
    }
    name.oninput=()=>{
      const value=name.value;
      const duplicate=items.some(item=>item.name.toLowerCase()===value.toLowerCase());
      note.textContent=items.length>=32?"Remove a preset to make room.":duplicate?"Choose another name.":
        value && !validName(value)?"Use a short name with letters, numbers, spaces or - _ + .":"";
      save.disabled=!value || !!note.textContent;
    };
    name.oninput();
    form.onsubmit=e=>{
      e.preventDefault();
      if(!save.disabled)commit([...items,{name:name.value,...settings}]);
    };
    box.append(rows,form,note,element("small","Only the layout, filters and display settings are saved. Open a file to use a local preset."));
    box.showModal();
  }

  async function open() {
    await ready;
    if(dialog?.open) return;
    if(!gallery) await refresh();
    dialog=element("dialog","","appearance");
    dialog.setAttribute("aria-label","Appearance");
    document.body.append(dialog);
    let source,draft,extra=[],pending=false,request=0;
    const heading=element("div","","heading");
    const close=()=>{
      if(pending) return;
      request++;
      if(gallery) paintTheme(active());
      dialog.close();
      dialog.remove();
      if(reload){reload=false;refresh();}
    };
    const galleryView=element("div","","gallery");
    const preview=element("div","","themePreview");
    preview.setAttribute("aria-label","Color samples");
    const editor=element("div","");
    const note=element("p","");
    note.setAttribute("role","status");
    const notice=element("small","");
    const actions=element("footer","");
    const apply=button("Apply",save,"primary");
    const reset=button("Reset to Classic",()=>select(builtInThemes.find(t=>t.name===classicName)),"resetTheme");
    const cancel=button("Cancel",close,"cancelTheme");
    actions.append(reset,cancel,apply);
    const importBox=element("section","","themeImport");
    const paste=element("textarea","");
    paste.setAttribute("aria-label","Codex theme");
    paste.placeholder="Paste a codex-theme-v1: string or JSON";
    paste.maxLength=16384;
    const file=element("input","");
    file.type="file";
    file.accept=".txt,.json,text/plain,application/json";
    file.setAttribute("aria-label","Upload theme");
    importBox.append(element("h3","Choose or drop a local theme file"),file,paste,
      button("Preview theme",()=>importText(paste.value),"previewImport"));
    importBox.hidden=true;
    const showImport=()=>{apply.disabled=true;importBox.hidden=false;paste.focus();};
    heading.append(element("h2","Appearance"),button("Import theme",showImport,"themeImportButton"));
    dialog.append(heading,galleryView,importBox,note,preview,editor,notice,actions);
    dialog.oncancel=e=>{e.preventDefault();close();};
    dialog.showModal();
    if(!gallery) {
      note.textContent="Saved appearance is unavailable. No settings have been changed.";
      apply.disabled=reset.disabled=true;
      heading.lastChild.disabled=true;
      return;
    }
    file.onchange=()=>readFile(file.files[0]);
    dialog.ondragover=e=>{e.preventDefault();};
    dialog.ondrop=e=>{e.preventDefault();readFile(e.dataTransfer.files[0]);};
    async function readFile(f) {
      if(!f || pending || galleryView.inert) return;
      showImport();
      const id=++request;
      file.value="";
      try {
        if(f.size>16384) throw Error();
        const text=await f.text();
        if(id===request && !pending && dialog.open) importText(text);
      } catch {
        if(id===request) note.textContent="Choose a readable text or JSON theme up to 16 KiB.";
      }
    }
    function importText(text) {
      request++;
      try {
        const parsed=parseTheme(text);
        const title=parsed.payload.codeThemeId.split(/[-_]+/).map(s=>s.charAt(0).toUpperCase()+s.slice(1)).join(" ");
        select({name:title,imported:true,payload:parsed.payload},true,parsed.extra);
        editor.querySelector("input").select();
      } catch(error) {
        note.textContent=error.message;
        showImport();
      }
    }
    function select(item,create=false,dropped=[]) {
      request++;
      importBox.hidden=true;
      paste.value="";
      source=create?null:item;
      draft=structuredClone(item);
      extra=dropped;
      galleryView.replaceChildren();
      for(const row of items()) {
        const b=button("",()=>select(row),"palette");
        b.setAttribute("aria-pressed",String(source===row));
        const swatch=element("span","","swatch");
        swatch.style.backgroundColor=row.payload.theme.accent;
        b.append(swatch,document.createTextNode(row.name),element("small",
          [row.payload.variant,builtIn(row.name)?"Built-in":row.imported?"Imported":"Custom",row.name===gallery.active?"Active":""].filter(Boolean).join(" · ")));
        galleryView.append(b);
      }
      note.textContent="";
      const editable=!source || !builtIn(source.name);
      const name=element("input","");
      name.value=draft.name;
      name.maxLength=96;
      name.disabled=!editable;
      name.setAttribute("aria-label","Theme name");
      name.oninput=()=>{draft.name=name.value;validate();};
      const controls=element("div","","themeActions");
      name.placeholder="Theme name";
      const copy=button("Duplicate",()=>select({...draft,name:draft.name+" copy",imported:false},true),"duplicateTheme");
      const transfer=button("Copy theme",async()=>{
        try {
          await navigator.clipboard.writeText(themePrefix+JSON.stringify(draft.payload));
          note.textContent="Copied Codex theme.";
        } catch {note.textContent="Clipboard unavailable. Use Export file.";}
      },"copyTheme");
      const download=button("Export file",()=>{
        const a=element("a","");
        a.href=URL.createObjectURL(new Blob([JSON.stringify(draft.payload,null,2)],{type:"application/json"}));
        a.download=draft.name+".json";
        a.click();
        setTimeout(()=>URL.revokeObjectURL(a.href),1000);
      },"exportTheme");
      controls.append(name,copy,transfer,download);
      if(source && editable) controls.append(button("Remove",()=>{
        const confirm=button("Confirm removal",()=>persist(gallery.saved.filter(r=>r!==source),source===active()?classicName:gallery.active),"confirmRemove");
        note.replaceChildren(document.createTextNode("Remove "+source.name+"? "),confirm);
        confirm.focus();
      },"removeTheme"));
      const details=element("details","");
      details.open=create;
      details.append(element("summary",editable?"Customize":"Duplicate to customize"));
      const fields=element("div","","themeFields");
      const p=draft.payload.theme;
      const add=(text,container,key,type="text")=>{
        const label=element("label",text);
        const input=element(type==="variant"?"select":"input","");
        if(type==="variant") for(const v of ["dark","light"])input.add(new Option(v,v));
        else input.type=type==="color"?"text":type;
        input.disabled=!editable;
        input.setAttribute("aria-label",text);
        if(type==="checkbox") input.checked=container[key];
        else input.value=container[key]??"";
        if(type==="number"){input.min=0;input.max=100;}
        input.oninput=()=>{
          container[key]=type==="number"?input.valueAsNumber:type==="checkbox"?input.checked:input.value || null;
          validate();
        };
        if(type==="color"){
          const pair=element("div","","colorField");
          const picker=element("input","");
          picker.type="color";
          picker.disabled=!editable;
          picker.value=container[key];
          picker.setAttribute("aria-label",text+" picker");
          picker.oninput=()=>{input.value=picker.value;input.oninput();};
          input.addEventListener("input",()=>{if(validColor(input.value)) picker.value=input.value;});
          pair.append(picker,input);
          label.append(pair);
        } else label.append(input);
        fields.append(label);
      };
      add("Surface",p,"surface","color");
      add("Text",p,"ink","color");
      add("Accent",p,"accent","color");
      add("Contrast",p,"contrast","number");
      add("Added",p.semanticColors,"diffAdded","color");
      add("Removed",p.semanticColors,"diffRemoved","color");
      add("Activity",p.semanticColors,"skill","color");
      add("Variant",draft.payload,"variant","variant");
      add("UI font",p.fonts,"ui");
      add("Code font",p.fonts,"code");
      add("Code theme ID",draft.payload,"codeThemeId");
      add("Opaque windows",p,"opaqueWindows","checkbox");
      details.append(fields);
      editor.replaceChildren(controls,details);
      function validate(){
        let error="";
        try {parseTheme(JSON.stringify(draft.payload));} catch(e){error=e.message;}
        copy.disabled=download.disabled=transfer.disabled=!!error;
        if(!error) {
          const info=paintTheme(draft);
          if(extra.length) info.unshift("Unsupported fields omitted — "+extra.join(", "));
          notice.textContent=info.join(" · ");
          drawPreview();
          if(!validName(draft.name)) error="Choose a short name using letters, numbers, spaces or - _ + .";
          else if(items().some(r=>r!==source && r.name.toLowerCase()===draft.name.toLowerCase())) error="This name is taken. Choose a new name to keep both themes.";
          else if(!source && gallery.saved.length>=32) error="Remove a saved theme before adding another.";
        }
        note.textContent=error;
        apply.disabled=!!error || !importBox.hidden;
      }
      validate();
    }
    function drawPreview() {
      const flow=element("div","");
      flow.append(element("b","Caller"),document.createTextNode(" → "),element("b","Handler"));
      const diff=element("div","");
      for(const [sample,color] of [["− old()", "var(--removed,#ff9a94)"],["+ new()", "var(--added,#8beac4)"]]){
        const line=element("code",sample);
        line.style.color=color;
        diff.append(line);
      }
      const bars=element("div","","samples");
      for(const h of [38,67,48,100,80]){
        const mark=element("i","");
        mark.style.height=h+"%";
        bars.append(mark);
      }
      preview.replaceChildren(flow,diff,bars);
    }
    function save(){
      const saved=gallery.saved.filter(row=>row!==source);
      if(!source || !builtIn(source.name)) saved.push(draft);
      return persist(saved,draft.name);
    }
    async function persist(saved,selected) {
      if(pending) return;
      request++;
      pending=dialog.inert=true;
      try {
        await publish({active:selected,saved});
        pending=false;
        close();
      } catch(error) {
        note.textContent=error.status===409?"Appearance changed in another window. Reopen Appearance to reload it.":"Could not save. Your previous appearance is unchanged.";
        if(error.status===409) {
          reload=true;
          editor.inert=galleryView.inert=importBox.inert=apply.disabled=reset.disabled=heading.lastChild.disabled=true;
        }
      } finally {pending=dialog.inert=false;}
    }
    select(active());
  }
  return presets;
}
