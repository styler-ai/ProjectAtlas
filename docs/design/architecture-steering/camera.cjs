const assert=require("node:assert/strict");

// Selecting a node can wrap the toolbar. ResizeObserver fits the changed
// pane after layout, so a synchronous box can still describe the previous
// scale. Require the actual node geometry to settle before aiming the wheel.
async function settledBox(node) {
  return node.evaluate(async item=>{
    const key=item.dataset.key;
    let last,stable=0;
    for(let i=0;i<20;i++){
      await new Promise(requestAnimationFrame);
      // A live refresh can replace the selected card without changing its identity.
      const current=document.querySelector('#viewport .entity[aria-pressed="true"]');
      if(!key || current?.dataset.key!==key) throw Error("Diagram selection changed");
      if(current!==item) {item=current;last=null;}
      const {x,y,width,height}=item.getBoundingClientRect();
      if(last && last.x===x && last.y===y && last.width===width && last.height===height) {
        if(++stable===2 && width>0 && height>0) return last;
      } else stable=0;
      last={x,y,width,height};
    }
    throw Error("Diagram did not settle before wheel input");
  });
}

async function assertOutlineFocus(node,manual=false) {
  await settledBox(node);
  const state=await node.evaluate(item=>{
    const pane=item.closest("#viewport"), frame=pane.getBoundingClientRect(), box=item.getBoundingClientRect();
    const inset=5*Number(item.closest(".diagram").style.zoom);
    return {
      selected:item.getAttribute("aria-pressed")==="true",
      focused:document.activeElement===item,
      open:document.querySelector(".outline").open,
      manual:pane.classList.contains("manual"),
      visible:box.left>=frame.left+inset && box.right<=frame.left+pane.clientWidth-inset &&
        box.top>=frame.top+inset && box.bottom<=frame.top+pane.clientHeight-inset
    };
  });
  assert.deepEqual(state,{selected:true,focused:true,open:false,manual,visible:true});
}

module.exports={settledBox,assertOutlineFocus};
