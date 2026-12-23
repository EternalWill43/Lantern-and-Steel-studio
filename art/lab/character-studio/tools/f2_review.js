// Review actual browser meshes under fixed orthographic cameras and lights.
// Run from repo root: bun art/lab/character-studio/tools/f2_review.js
const fs = require('node:fs');
const assert = require('node:assert/strict');
const {chromium} = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url = process.env.CHARACTER_STUDIO_URL || 'http://127.0.0.1:8787';
const out = process.env.F2_REVIEW_OUT || (process.env.F2B_REVIEW ? 'art/lab/character-studio/out/f2b/kit' : 'art/preview/character-studio/f2');
const kit = [process.env.F2B_REVIEW?'short_swept':'swept_ponytail','wrist_bracer','belt_pouch','sword_proxy','shield_proxy','cc0_elegant_blouse'];
fs.mkdirSync(out,{recursive:true});

async function setup(page) {
  await page.evaluate(async kit => {
    const renderer = new THREE.WebGLRenderer({antialias:true,preserveDrawingBuffer:true});
    renderer.setSize(520,520);
    const review = new THREE.Scene();
    review.background = new THREE.Color(0x303947);
    review.add(new THREE.HemisphereLight(0xfffaff,0xa2a3ba,1.4));
    for (const [x,y,z,intensity] of [[3,4,3,2],[-2,2,-4,2.2],[-4,0,1,0.7]]) {
      const lamp = new THREE.DirectionalLight(0xffffff,intensity);
      lamp.position.set(x,y,z); review.add(lamp);
    }
    const clay = new THREE.MeshStandardMaterial({color:0xb9b4ad,roughness:0.85});
    const cam = new THREE.OrthographicCamera(-1,1,1,-1,0.01,10);
    const meshes = new Map();
    THREE.Scene.prototype.onBeforeRender = function() {
      if (this===review) return;
      this.traverse(o => {
        if (!o.isMesh || !o.visible) return;
        const id = o.userData.characterPart;
        if (id && (id==='body'||kit.includes(id))) meshes.set(id,o);
        if (o.userData.geometryPreview) meshes.set(o.uuid,o);
      });
    };
    window.reviewShot = (focus,yaw,pitch,size,neutral,reduced=false,dark=false) => {
      const group = new THREE.Group();
      const ids = reduced ? [...meshes.keys()].filter(k=>meshes.get(k).userData.geometryPreview) : ['body',...kit];
      if (!ids.length) throw Error('Missing review geometry');
      for (const id of ids) {
        const o=meshes.get(id);
        if (!o?.visible) throw Error(`Missing mesh: ${id} (${[...meshes.keys()]})`);
        let material = neutral===true?clay:o.material;
        if (id==='short_swept') {
          if(!o.material.map?.image)throw Error('Missing pigment tile');
          if(neutral==='solid' || neutral==='flow') {
            material=o.material.clone();
            material.map=neutral==='flow'?window.flowTile:null;
            if(neutral==='flow') material.color.set(0xffffff);
          }
          if(neutral==='clay') material=clay;
        }
        const m=new THREE.Mesh(o.geometry,material);
        m.frustumCulled=false; group.add(m);
      }
      review.add(group);
      const center = new THREE.Vector3();
      if (Array.isArray(focus)) center.fromArray(focus);
      else {
        const geo=meshes.get(focus).geometry;
        geo.computeBoundingBox();
        geo.boundingBox.getCenter(center);
        if (focus==='swept_ponytail') center.y += .014;
      }
      cam.zoom=2/size; cam.updateProjectionMatrix();
      cam.position.setFromSphericalCoords(3,Math.PI/2-pitch,yaw).add(center);
      cam.lookAt(center);
      const lights=review.children.filter(o=>o.isLight);
      const levels=lights.map(o=>o.intensity);
      if(dark)lights.forEach((o,i)=>o.intensity=[.09,.72,.31,.05][i]);
      renderer.render(review,cam);
      lights.forEach((o,i)=>o.intensity=levels[i]);
      window.reviewInfo={...renderer.info.render};
      if(window.measureReview && !neutral) {
        const stats={};
        const gl=renderer.getContext(), pixel=new Uint8Array(4);
        for(const pass of ['equipped','hair']) {
          if(pass==='hair')group.children.forEach((m,i)=>m.visible=i===1);
          const times=[];
          for(let i=0;i<28;i++) {
            const start=performance.now();
            renderer.render(review,cam);
            gl.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,pixel);
            if(i>=4) times.push(performance.now()-start);
          }
          times.sort((a,b)=>a-b);
          stats[pass]={...renderer.info.render,median_ms:(times[11]+times[12])/2,p95_ms:times[22],samples:times};
        }
        group.children.forEach(m=>m.visible=true);
        renderer.render(review,cam);
        window.measureReview=false;
        window.reviewTimings=stats;
      }
      review.remove(group);
      const bytes=renderer.domElement.toDataURL().split(',')[1];
      if(['flow','solid'].includes(neutral))group.children[1].material.dispose();
      return bytes;
    };
  },kit);
}

async function main(browser) {
  const page=await browser.newPage({viewport:{width:1600,height:1000}});
  const errors=[];
  page.on('pageerror',e=>{ console.error(e.message); errors.push(e.message); });
  const idle=async()=>page.evaluate(async()=>{
    if (window.characterStudio) await characterStudio.waitForIdle();
    await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
  });
  async function shot(name,focus,yaw,pitch,size,clay=false) {
    const bytes=await page.evaluate(args=>reviewShot(...args),[focus,yaw,pitch,size,clay]);
    fs.writeFileSync(`${out}/${name}.png`,Buffer.from(bytes,'base64'));
  }
  await page.goto(url);
  await page.waitForFunction(()=>window.characterStudio?.isReady());
  await setup(page);
  const equip=()=>page.evaluate(kit=>{
    for (const id of kit) {
      const cb=document.getElementById(`modular-part-${id}-equip`);
      if (!cb.checked) cb.click();
    }
    characterStudio.setRigEnabled(true);
    characterStudio.setRigViewOption('skeletonVisible',false);
  },kit);
  const hair=kit[0];
  for (const id of ['human_female','dark_elf_male','human_male','dark_elf_female','broad','narrow']) {
    await page.evaluate(id=>{
      const api=characterStudio;
      api.applyPresetDirect(id==='broad'?'dark_elf_male':id==='narrow'?'human_female':id);
      if (id==='broad'||id==='narrow') {
        const k=id==='broad'?1:-1;
        api.setMacro('height',k>0?0:1); api.setMacro('weight',k>0?1:0);
        api.setMacro('muscle',k>0?1:0);
        for (const axis of ['horiz','depth','vert']) api.setDetail(`head/head-scale-${axis}-decr-incr`,k);
      }
    },id);
    await equip(); await idle();
    if(id==='dark_elf_male' && process.env.F2_MEASURE){
      await page.evaluate(()=>{window.measureReview=true;reviewShot([0,1.68,.035],.8,.08,.42,false);});
      fs.writeFileSync(`${out}/render.json`,JSON.stringify(await page.evaluate(()=>reviewTimings),null,2));
    }
    const info=await page.evaluate(()=>characterStudio.getLastEvaluation().modular_parts.filter(p=>p.visible).map(p=>[p.id,p.skin_ms]));
    assert.equal(info.length,kit.length); console.log(id,JSON.stringify(info));
    for (const [view,yaw,pitch] of [['front',0,0],['three',.8,.08],['side',Math.PI/2,0],['rear',Math.PI,0],['top',2.45,.95]]) {
      await shot(`${id}-${view}`,hair,yaw,pitch,.39);
      if (id==='human_female'||id==='dark_elf_male') await shot(`${id}-${view}-clay`,hair,yaw,pitch,.39,true);
    }
    await shot(`${id}-kit`,[0,1.05,0],-.55,.12,1.9);
    await shot(`${id}-wrist`,'wrist_bracer',-1,.35,.48);
    await shot(`${id}-belt`,'belt_pouch',-2,.1,.46);
  }
  await page.evaluate(()=>characterStudio.applyPresetDirect('human_female'));
  await equip(); await idle();
  const toggle=id=>page.locator(`#modular-part-${id}-equip`).click();
  await toggle('harvested_platinum_bob'); await idle();
  assert.equal(await page.evaluate(h=>characterStudio.getState().parts[h].visible,hair),false);
  await toggle(hair); await idle();
  assert.equal(await page.evaluate(()=>characterStudio.getState().parts.harvested_platinum_bob.visible),false);
  await toggle('wrist_bracer'); await idle();
  assert.equal(await page.evaluate(()=>characterStudio.getLastEvaluation().modular_parts.some(p=>p.id==='wrist_bracer')),false);
  await toggle('wrist_bracer'); await idle();
  await page.evaluate(()=>characterStudio.applyPresetDirect('human_female'));
  await equip(); await idle();
  for (const preset of ['shoulder_lift_L','deep_crouch','twist']) {
    await page.evaluate(id=>{
      characterStudio.resetRigPose();
      if (id==='twist') characterStudio.setRigJointRotation('mixamorig:RightHand',[30,55,0]);
      else characterStudio.applyRigPreset(id);
    },preset);
    await idle();
    await shot(preset,[0,1,0],-.4,.05,1.75);
    await shot(preset+'-wrist','wrist_bracer',-1,.35,.48);
    if (preset==='shoulder_lift_L') await shot('neckline',[.04,1.31,.02],.12,.4,.51);
  }
  await page.evaluate(()=>characterStudio.resetRigPose());
  const settings=async entries=>page.evaluate(entries=>{
    const set=(id,value)=>{
      const el=document.getElementById(`modular-part-${id}`);
      el.value=value;el.dispatchEvent(new Event('input'));
    };
    for(const [key,value] of Object.entries(entries)) set(key,value);
  },entries);
  for(const [name,opacity,cutoff] of [['opaque',1,0],['blend',.48,0],['cut',.48,.6]]) {
    await settings({[`${hair}-opacity`]:opacity,[`${hair}-alpha_cutoff`]:cutoff}); await idle();
    await shot(`${name}-side`,hair,Math.PI/2,0,.39);
    await shot(`${name}-rear`,hair,Math.PI,0,.39);
  }
  await settings({'wrist_bracer-offset_m1':-4,'wrist_bracer-scale':1.04,'belt_pouch-rotation_deg1':7,
    [`${hair}-tint`]:'#713421',[`${hair}-alpha_cutoff`]:.4,[`${hair}-opacity`]:1,'shield_proxy-metallic':.55});
  await idle();
  const saved=await page.evaluate(()=>characterStudio.getState());
  assert.equal(saved.parts.wrist_bracer.adjustment.offset_m[1],-.004);
  assert.equal(saved.parts.wrist_bracer.adjustment.scale,1.04);
  assert.equal(saved.parts.belt_pouch.adjustment.rotation_deg[1],7);
  assert.equal(saved.parts.shield_proxy.metallic,.55);
  assert.equal(saved.parts[hair].alpha_cutoff,.4);
  const download=page.waitForEvent('download'); await page.click('#save-json-btn');
  await (await download).saveAs(`${out}/review.json`);
  await page.locator('[data-part-id="wrist_bracer"] summary').click();
  await page.locator('[data-part-id="wrist_bracer"] details button').click(); await idle();
  assert.equal(await page.evaluate(()=>characterStudio.getState().parts.wrist_bracer.adjustment.scale),1);
  await page.click('#parts-reset-btn'); await idle();
  await page.setInputFiles('#load-file-input',`${out}/review.json`);
  await page.waitForFunction(()=>characterStudio.getState().parts.wrist_bracer?.visible);
  await idle();
  assert.deepEqual(await page.evaluate(()=>characterStudio.getState().parts),saved.parts);
  await page.evaluate(()=>{characterStudio.frameFace();document.querySelector('#parts-section').scrollIntoView();});
  await idle(); await page.screenshot({path:`${out}/editor.png`});
  await page.click('#anim-play-btn');
  const playing=async frames=>page.waitForFunction(frames=>{
    const stats=characterStudio.getPlaybackStats();
    return stats.bindKeyMatches && stats.appliedFrames>=frames;
  },frames);
  await playing(4);
  const before=await page.evaluate(()=>characterStudio.getPlaybackStats());
  await settings({'wrist_bracer-scale':1.09});
  await playing(before.appliedFrames+8);
  const playback=await page.evaluate(async()=>{
    const a=characterStudio,stats=a.getPlaybackStats();
    const state=a.getState();
    const parts=a.getLastEvaluation().modular_parts.filter(p=>p.visible).map(p=>[p.id,Array.from(p.positions)]);
    const r=await fetch('/api/evaluate',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({state,revision:5})});
    const remote=await r.json();
    const errors=parts.map(([id,pos])=>{
      const rust=remote.modular_parts.find(p=>p.id===id).positions;
      if(pos.length!==rust.length || !pos.length) throw Error(id);
      return pos.reduce((d,v,i)=>Math.max(d,Math.abs(v-rust[i])),0);
    });
    return {stats,errors};
  });
  console.log('local walk with bracer adjusted',playback);
  assert.ok(playback.stats.bindFetchCount>before.bindFetchCount);
  assert.equal(playback.errors.length,kit.length);
  assert.ok(playback.errors.every(err=>err<1e-5));
  for (const id of ['dark_elf_male','dark_elf_female']) {
    await page.click(`[data-anim-body-preset="${id}"]`);
    await page.waitForFunction(()=>characterStudio.getPlaybackStats().bindKeyMatches);
    const body=await page.evaluate(()=>characterStudio.getState());
    // Playing a clip marks the recipe edited and clears its preset label.
    const expected=await page.evaluate(async id=>(await (await fetch('/api/catalog')).json()).presets.find(p=>p.id===id).state,id);
    assert.deepEqual(body.macro,expected.macro);
    assert.deepEqual(body.detail,expected.detail);
    assert.equal(body.parts.wrist_bracer.adjustment.scale,1.09);
  }
  await page.evaluate(()=>characterStudio.pauseAnimation()); await idle();
  await page.setInputFiles('#load-file-input',`${out}/review.json`); await idle();
  await page.waitForFunction(()=>characterStudio.getState().parts.wrist_bracer.adjustment.scale===1.04);
  const opened=page.waitForEvent('popup'); await page.click('#open-animation');
  const anim=await opened;
  anim.on('pageerror',e=>{console.error(e.message); errors.push(e.message);});
  await anim.waitForFunction(()=>window.animationStudio?.isReady());
  assert.deepEqual(await anim.evaluate(()=>animationStudio.getState().parts),saved.parts);
  await setup(anim);
  const parity = await anim.evaluate(async()=>{
    const a=animationStudio,t=.62,ex=a.getParityExtras(),actor={...a.getActorFacingConfig(),enabled:true,body_facing_target:[.3,1,1.2]};
    const shield={...a.getShieldTargetConfig(),enabled:true,target_mode:'world',world_target:[-.24,.38,1.25],facing_target:[.12,.68,1.27]};
    const local=a.evaluateAtForParity(t,null,null,null,shield,{authoredClips:ex.authored_clips,contactCorrection:ex.contact_correction,
      equipment:ex.equipment,equipmentOverride:ex.equipment_override,actorFacing:actor,attack:ex.attack});
    const r=await fetch('/api/studio/evaluate',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({
      state:a.getState(),timeline_time:t,config_override:a.getConfig(),timeline_duration_s:4,timeline_looped:true,
      authored_clips_override:ex.authored_clips,contact_correction_override:ex.contact_correction,equipment_override:ex.equipment_override,
      attack_override:ex.attack,shield_target_override:shield,actor_facing_override:actor})});
    if (!r.ok) throw Error(await r.text());
    const rust=await r.json();
    return local.part_render_positions.map(p=>{
      const other=rust.modular_parts.find(v=>v.id===p.id).positions;
      if(other.length!==p.positions.length) throw Error(p.id);
      return [p.id,p.positions.reduce((d,v,i)=>Math.max(d,Math.abs(v-other[i])),0)];
    });
  });
  console.log('posed maximum coordinate errors (m)',parity);
  assert.equal(parity.length,kit.length);
  assert.ok(parity.every(([,err])=>err<1e-5));
  console.log('equipped browser solve (ms)',await anim.evaluate(()=>{
    const times=[];
    for(let i=0;i<24;i++){
      const e=animationStudio.evaluateAtForParity(i/30);
      if(i>=4) times.push(e.timings_ms.total);
    }
    times.sort((a,b)=>a-b);
    return {samples:times.length,median:(times[9]+times[10])/2,p95:times[18]};
  }));
  async function frame(name,t) {
    await anim.evaluate(t=>{animationStudio.setTimelineTime(t);},t);
    await anim.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
    const info=await anim.evaluate(()=>{const e=animationStudio.getEvaluation();return [e.attack?.segment_role,e.attack?.in_strike,e.actor_facing.movement_local_velocity,e.active_layers.map(l=>l.id)]});
    console.log(name,info);
    if (name==='strike') assert.ok(info[1] && info[2][0]>.5);
    if (name==='recover') assert.equal(info[0],'recovery');
    for (const [suffix,focus,yaw,pitch,size] of [['',[0,1.04,.06],-.5,.1,1.75],['-head',hair,1.85,.3,.46],['-hand','wrist_bracer',-1,.4,.55]]) {
      const bytes=await anim.evaluate(args=>reviewShot(...args),[focus,yaw,pitch,size,false]);
      fs.writeFileSync(`${out}/${name}${suffix}.png`,Buffer.from(bytes,'base64'));
    }
  }
  await anim.evaluate(()=>{
    const a=animationStudio;
    a.setPlaying(false);
    a.setAttention({enabled:true,target:[1,.6,1.6],auto_orbit:false});
  });
  await frame('walk',.25);
  await anim.evaluate(()=>animationStudio.setAttention({target:[-1,.65,1.45]}));
  await frame('gaze',.62);
  await anim.evaluate(()=>{
    const a=animationStudio;
    a.enterInteractivePreview(); a.setPlaying(false); a.setTimelineTime(0);
  });
  await anim.keyboard.down('d');
  await anim.evaluate(()=>{animationStudio.setTimelineTime(.2); animationStudio.triggerInteractiveAttack();});
  await frame('windup',.38); await frame('contact',.61); await frame('recover',.93); await frame('strike',1.1);
  await anim.evaluate(()=>{animationStudio.setTimelineTime(1.5);animationStudio.triggerInteractiveShield();});
  await frame('shield',1.85);
  await anim.screenshot({path:`${out}/animation.png`});
  console.log(await anim.evaluate(()=>animationStudio.getProfileStats().current));
  assert.deepEqual(errors,[]);
}
module.exports={setup,kit};
if (require.main===module) (async()=>{const b=await chromium.launch({executablePath:process.env.CHROMIUM_PATH||'/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome',
  args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  try {await main(b);} finally {await b.close();}})().catch(e=>{console.error(e);process.exitCode=1;});
