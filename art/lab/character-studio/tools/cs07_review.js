// Drive the normal Load JSON path. Reuse the F2 camera and studio materials.
const {setup,kit}=require('./f2_review.js');
const fs=require('node:fs');
const {chromium}=require(process.env.PLAYWRIGHT_MODULE||'/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url=process.env.CHARACTER_STUDIO_URL||'http://127.0.0.1:8797';
const out='art/lab/character-studio/out/cs07';
fs.mkdirSync(out,{recursive:true});
async function review(browser,name) {
  const page=await browser.newPage({viewport:{width:1600,height:1000}});
  page.on('pageerror',console.error);
  page.on('dialog',async d=>{console.log(d.message());await d.accept()});
  await page.goto(url);
  await page.waitForFunction(()=>window.characterStudio?.isReady());
  const file=`art/preview/character-studio/cs07/recipes/${name}.json`;
  const state=JSON.parse(fs.readFileSync(file));
  kit.splice(0,kit.length,...Object.keys(state.parts).filter(k=>state.parts[k].visible));
  await setup(page);
  await page.setInputFiles('#load-file-input',file);
  await page.waitForFunction(n=>characterStudio.getState().name===n,state.name);
  await page.evaluate(()=>characterStudio.waitForIdle());
  await page.waitForLoadState('networkidle');
  const {head,items}=await page.evaluate(()=>{
    const e=characterStudio.getLastEvaluation();
    const p=e.positions;
    const v=i=>[-p[3*i],p[3*i+2],p[3*i+1]];
    return {head:v(881).map((x,i)=>(x+v(5266)[i])/2),items:e.equipment_reports};
  });
  console.log(name,head,items?.length);
  let shots=[['face',head,0,.01,.34],['three',head,.76,.1,.34],
    ['ear',head,-1.57,.06,.34],['nape',head,Math.PI,.25,.34],['clay',head,.76,.1,.34,true]];
  if(name.startsWith('blackguard')||name.startsWith('fitting')){
    const center=[0,head[1]*.51,.16];
    shots=[['front',center,0,0,2.08],['rear',center,Math.PI,0,2.08],['profile',center,1.57,0,2.08],
      ['three',center,-.75,.06,2.08],['clay',center,-.75,.06,2.08,true],
      ['belt',[0,head[1]-.66,.1],-.45,.05,.74],['collar',[0,head[1]-.25,.1],-.46,.29,.79]];
  }
  if(name==='arms'||name==='blackguard'){
    if(name==='arms')shots=[];
    for(const item of items) {
      const [x,y,z]=item.handle_center_world_m;
      const sword=item.semantic==='weapon_grip';
        for(const [i,yaw] of (sword?[-2.2,-1.1,.2,1.8]:[-1.2,1.1,2.8,-2.1]).entries())
          shots.push([`${item.part_id}-${i}`,[-x,z,y],yaw,sword?.38:i===3?1.04:-.14,sword?.26:.53]);
    }
  }
  if(name==='blackguard'){
    shots.push(['dark',[0,.88,.16],-.75,.06,2.08,false,false,true]);
    if(process.env.CS07_PRESETS){
      for(const id of ['watch_sword','watch_shield']){
        await page.selectOption('#authoring-item-select',id);
        await page.evaluate(id=>{
          document.querySelector('#equipment-preset-name').value='Ash Watch '+id.split('_')[1];
          document.querySelector('#equipment-preset-save-btn').click();
        },id);
        await page.waitForFunction(id=>characterStudio.getEquipmentAuthoringState().presets.some(p=>p.equipment_id===id),id);
      }
    }
  }
  for(const [label,...args] of shots) {
    const bytes=await page.evaluate(args=>reviewShot(...args),args);
    fs.writeFileSync(`${out}/${name}-${label}.png`,Buffer.from(bytes,'base64'));
  }
  if(name==='blackguard'){
    for(const [clip,frames] of Object.entries({idle:[0,20],march:[4,16],advance:[4,16],block:[0,11,24,39,48],cut:[0,10,15,19,26,33]})){
      await page.selectOption('#anim-clip','watch_'+clip);
      await page.waitForFunction(id=>characterStudio.getAnimationState().clipId===id,'watch_'+clip);
      for(const frame of frames){
        await page.evaluate(async f=>{
          characterStudio.setAnimationLoop(false);
          characterStudio.setAnimationTime(f/30);
          await characterStudio.waitForIdle();
        },frame);
        const bytes=await page.evaluate(()=>reviewShot([0,1.08,.3],-1.02,.09,2.37,false));
        fs.writeFileSync(`${out}/motion-${clip}-${frame}.png`,Buffer.from(bytes,'base64'));
      }
    }
    await page.selectOption('#anim-clip','watch_idle');
    await page.evaluate(()=>characterStudio.waitForIdle());
    await page.evaluate(()=>{
      document.querySelector('#geometry-tier').value='7500';
      document.querySelector('#geometry-generate-btn').click();
    });
    await page.waitForFunction(()=>characterStudio.getGeometryState().ready);
    await page.waitForLoadState('networkidle');
    const geom=await page.evaluate(()=>characterStudio.getGeometryState());
    console.log(geom.tier,geom.displayedTriangleCount);
    if(geom.tier!==7500||geom.canonicalMeshVisible)throw Error('wrong tier');
    for(const [label,focus,yaw,pitch,size,neutral] of shots.slice(0,7)){
      const bytes=await page.evaluate(args=>reviewShot(...args),[focus,yaw,pitch,size,neutral,true]);
      fs.writeFileSync(`${out}/qem-${label}.png`,Buffer.from(bytes,'base64'));
    }
    await page.goto(url+'/animation-studio#character='+encodeURIComponent(JSON.stringify(state)));
    await page.waitForFunction(()=>window.animationStudio?.isReady());
    console.log('AS',await page.evaluate(()=>{
      const a=animationStudio;
      const result=[];
      for(const name of ['idle','march','advance','block','cut']){
        a.enterAuthoringPreview('authored_watch_'+name);
        a.setAuthoringFrame(12);
        const ev=a.getComposedSummary();
        if(ev.partPositions.length!==16||ev.partPositions.some(p=>!p.positions.every(Number.isFinite)))throw Error('Missing or invalid assembly');
        result.push(a.getTimeline().authoringClipId);
        a.exitAuthoringPreview();
      }
      const def=a.getPayload().attack_definitions.attack_watch_cut;
      if(def){
        const errors=a.validateAttackDefinition(def);
        if(errors.length)throw Error(JSON.stringify(errors));
        a.enterAttackPreview(def.attack_id);
        a.setAttackTime(.57);
        result.push(a.getAttackDraft().attack_id);
      }
      return result;
    }));
    await page.screenshot({path:`${out}/combat.png`});
  }
  await page.close();
}
const browser=await chromium.launch({executablePath:'/usr/bin/chromium',args:['--no-sandbox','--enable-unsafe-swiftshader']});
try{for(const name of process.argv.slice(2))await review(browser,name)}finally{await browser.close()}
