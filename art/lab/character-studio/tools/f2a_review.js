// Run once per release (before / after); only canonical BODY vertices
// determine framing. Camera transforms must agree across the two renders.
const {setup,kit}=require('./f2_review.js');
const fs=require('node:fs');
const assert=require('node:assert/strict');
const {chromium}=require(process.env.PLAYWRIGHT_MODULE||'/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url=process.env.CHARACTER_STUDIO_URL||'http://127.0.0.1:8787';
const phase=process.argv[2];
const swept=!!process.env.F2B_REVIEW;
assert.ok(['before','after'].includes(phase));
const root=process.env.F2A_REVIEW_ROOT||(swept?'art/lab/character-studio/out/f2b':'art/lab/character-studio/out/f2a');
const out=`${root}/${phase}`;
fs.mkdirSync(out,{recursive:true});
const cameras={};
const metrics={};
async function loadFlow(page){
  if(!swept)return;
  await page.evaluate(async data=>{
    window.flowTile=await new THREE.TextureLoader().loadAsync(data);
    flowTile.colorSpace=THREE.SRGBColorSpace;
  },'data:image/png;base64,'+fs.readFileSync('art/preview/character-studio/f2b/flow.png').toString('base64'));
}
const wait=async page=>page.evaluate(async()=>{
  if(window.characterStudio && !await characterStudio.waitForIdle()) throw Error('editor not idle');
  await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
});
const views=[
  ['front',0,0],['left',Math.PI/2,0],['right',-Math.PI/2,0],
  ['rear',Math.PI,0],['three',.8,.08],['crown',2.45,1.14],
  ['left-ear',1.50,.07,12364],['right-ear',-1.50,.07,5767],
];
async function shots(page,name,angles=views) {
  await wait(page);
  const coords=await page.evaluate(()=>{
    const e=window.characterStudio?characterStudio.getLastEvaluation():animationStudio.getEvaluation();
    const p=e.positions;
    const v=i=>[-p[3*i],p[3*i+2],p[3*i+1]];
    return {12364:v(12364),5767:v(5767),head:v(881).map((x,i)=>(x+v(5266)[i])/2)};
  });
  for(const [view,yaw,pitch,ear] of angles) {
    const camera=[coords[ear||'head'],yaw,pitch,ear ? .146 : .36];
    cameras[`${name}-${view}`]=camera;
    for(const mode of swept?['flow','clay','solid','textured']:[false,true]) {
      const bytes=await page.evaluate(args=>reviewShot(...args),[...camera,mode]);
      const suffix=swept?`-${mode}`:mode?'-clay':'';
      fs.writeFileSync(`${out}/${name}-${view}${suffix}.png`,Buffer.from(bytes,'base64'));
      if(swept)metrics[`${name}-${view}-${mode}`]=await page.evaluate(()=>reviewInfo);
    }
  }
}
async function main(b) {
  const page=await b.newPage({viewport:{width:1600,height:1000}});
  const errors=[];
  page.on('pageerror',e=>errors.push(e.message));
  await page.goto(url);
  await page.waitForFunction(()=>window.characterStudio?.isReady());
  await setup(page);
  await loadFlow(page);
  let recipe='art/preview/character-studio/f2/review.json';
  if(swept){
    const state=JSON.parse(fs.readFileSync(recipe));
    state.parts.short_swept={version:1,visible:true,tint:'#A96743',apply_body_mask:false};
    delete state.parts.swept_ponytail;
    recipe=`${out}/kit.json`;
    fs.writeFileSync(recipe,JSON.stringify(state));
  }
  await page.setInputFiles('#load-file-input',recipe);
  await page.waitForFunction(h=>characterStudio.getState().parts[h]?.visible,kit[0]);
  await wait(page);
  const parts=await page.evaluate(()=>characterStudio.getState().parts);
  if(swept)assert.equal(parts.short_swept.fit_profile,'short_swept.exposed.v1');
  else if(process.env.F2A_REVIEW_ROOT) assert.equal(parts.swept_ponytail.fit_profile,'swept_ponytail.exposed.v2');
  else assert.equal(!!parts.swept_ponytail.fit_profile,phase==='after');
  const extra={
    'wing-min':['human_male','ears/ear-wing-decr-incr:right',-1],
    'double-point':['dark_elf_female','ears/ear-shape-pointed-triangle:right',-1],
    'diamond':['human_male','head/head-diamond',1],
  };
  for(const id of ['human_female','human_male','dark_elf_female','dark_elf_male','opposed','tall-head','wide-head',...Object.keys(extra)]) {
    await page.evaluate(({id,kit,override})=>{
      const a=characterStudio;
      a.applyPresetDirect(override?override[0]:id==='opposed'||id.endsWith('-head')?'dark_elf_female':id);
      if(document.getElementById('link-sides').checked) document.getElementById('link-sides').click();
      if(override) a.setDetail(override[1],override[2]);
      if(id==='opposed') {
        for(const [side,k] of [['left',1],['right',-1]]) {
          for(const key of ['trans-down-up','trans-backward-forward','scale-decr-incr'])
            a.setDetail(`ears/ear-${key}:${side}`,k);
          a.setDetail(`custom/elf-ear-point:${side}`,(k+1)/2);
        }
      }
      if(id.endsWith('-head')) a.setDetail(`head/head-scale-${id==='tall-head'?'vert':'horiz'}-decr-incr`,1);
      for(const part of kit) {
        const cb=document.getElementById(`modular-part-${part}-equip`);
        if(!cb.checked)cb.click();
      }
      a.setRigEnabled(true);
      a.setRigViewOption('skeletonVisible',false);
    },{id,kit,override:extra[id]});
    await shots(page,id);
    if(id==='opposed'||extra[id]) {
      const saved=await page.evaluate(()=>characterStudio.getState());
      if(extra[id]) assert.equal(saved.detail[extra[id][1]],extra[id][2]);
      else assert.equal(saved.detail['ears/ear-trans-down-up:right'],-1);
      fs.writeFileSync(`${out}/${id}.json`,JSON.stringify(saved,null,2));
    }
    console.log(phase,id);
  }
  await page.setInputFiles('#load-file-input',recipe);
  await page.waitForFunction(()=>characterStudio.getState().parts.wrist_bracer.adjustment?.scale===1.04);
  await wait(page);
  await page.evaluate(()=>characterStudio.setRigJointRotation('mixamorig:Head',[10,42,0]));
  await shots(page,'turn',[views[0],views[1],views[2]]);
  await page.evaluate(()=>characterStudio.resetRigPose());
  await wait(page);
  const opened=page.waitForEvent('popup');
  await page.click('#open-animation');
  const anim=await opened;
  anim.on('pageerror',e=>errors.push(e.message));
  await anim.waitForFunction(()=>window.animationStudio?.isReady());
  await setup(anim);
  await loadFlow(anim);
  for(const [label,t,x] of [['walk25',.25,0],['walk75',.75,0],['gaze',.62,-1]]) {
    await anim.evaluate(({t,x})=>{
      const a=animationStudio;
      a.setPlaying(false);
      a.setEventMuted('gesture',true);
      a.setEventMuted('shield_guard',true);
      a.setAttention({enabled:!!x,profile:'head_neck',target:[x,.65,1.45],auto_orbit:false});
      a.setTimelineTime(t);
    },{t,x});
    await shots(anim,label,[views[4],views[1],views[2]]);
    if(x) assert.ok(await anim.evaluate(()=>animationStudio.getEvaluation().attention.applied_joints.includes('mixamorig:Head')));
  }
  assert.deepEqual(errors,[]);
  fs.writeFileSync(`${out}/cameras.json`,JSON.stringify(cameras));
  if(swept)fs.writeFileSync(`${out}/draws.json`,JSON.stringify(metrics));
  if(phase==='after')assert.deepEqual(cameras,JSON.parse(fs.readFileSync(swept?'art/preview/character-studio/clearance/cameras.json':`${root}/before/cameras.json`)));
  console.log(Object.keys(cameras).length,'cameras x',swept?4:2,'materials');
}
(async()=>{
  const b=await chromium.launch({executablePath:process.env.CHROMIUM_PATH||'/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome',
    args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  try{await main(b);}finally{await b.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
