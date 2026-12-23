// Matched before/after F3 equipment and clipping views from actual Studio meshes.
const fs=require('node:fs');
const {chromium}=require(process.env.PLAYWRIGHT_MODULE||'/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url=process.env.CHARACTER_STUDIO_URL||'http://127.0.0.1:8787';
const out='art/lab/character-studio/out/f3/review'; fs.mkdirSync(out,{recursive:true});
const recipes=process.env.F3_RECIPE_DIR||'art/preview/character-studio/f3';
const views=[
 ['front',[0,0.88,0],0,0,1.95],['three',[0,0.88,0],.8,.08,1.95],
 ['side',[0,0.88,0],Math.PI/2,0,1.95],['rear',[0,0.88,0],Math.PI,0,1.95],
 ['grip',['joint','mixamorig:RightHand',[0,0,0]],-.85,.25,.34],
 ['shield',['part','shield_proxy',[0,0,0]],.55,.1,.62],
 ['pouch',['part','belt_pouch',[0,0,0]],-.9,.15,.44],
];
async function setup(page){
 await page.evaluate(()=>{
  const renderer=new THREE.WebGLRenderer({antialias:true,preserveDrawingBuffer:true});
  renderer.setSize(560,560);
  const review=new THREE.Scene(); review.background=new THREE.Color(0x303947);
  review.add(new THREE.HemisphereLight(0xfffaff,0xa2a3ba,1.4));
  for(const [x,y,z,intensity] of [[3,4,3,2],[-2,2,-4,2.2],[-4,0,1,.7]]){const lamp=new THREE.DirectionalLight(0xffffff,intensity);lamp.position.set(x,y,z);review.add(lamp);}
  const clay=new THREE.MeshStandardMaterial({color:0xb9b4ad,roughness:.85});
  const cam=new THREE.OrthographicCamera(-1,1,1,-1,.01,10);
  const meshes=new Map(); window.__reviewScene=review;
  const origUpdate=THREE.Scene.prototype.updateMatrixWorld;
  THREE.Scene.prototype.updateMatrixWorld=function(force){
    if(this!==window.__reviewScene){ window.__appScene=this; }
    return origUpdate.call(this,force);
  };
  window.reviewDebug=()=>[...meshes.keys()];
  window.reviewShot=(focus,yaw,pitch,size,clayMode)=>{
   meshes.clear();
   if(window.__appScene)window.__appScene.traverse(o=>{if(o.isMesh&&o.userData.characterPart)meshes.set(o.userData.characterPart,o);});
   const group=new THREE.Group();
   const ids=['body'];
   for(const [id,m] of meshes) if(id!=='body') ids.push(id);
   const seen=new Set();
   for(const id of ids){ if(seen.has(id))continue; seen.add(id); const o=meshes.get(id); if(!o?.visible||!o.geometry)continue; const m=new THREE.Mesh(o.geometry,clayMode?clay:o.material); m.frustumCulled=false; group.add(m); }
   review.add(group);
   let center=new THREE.Vector3();
   if(Array.isArray(focus)&&focus[0]==='part') { const o=meshes.get(focus[1]); if(o){o.geometry.computeBoundingBox(); o.geometry.boundingBox.getCenter(center); center.add(new THREE.Vector3(...(focus[2]||[0,0,0])));} }
   else if(Array.isArray(focus)&&focus[0]==='joint') { const e=window.characterStudio?.getLastEvaluation?.(); const j=e?.rig?.joints?.find(q=>q.name===focus[1]); if(j){const p=j.posed_head; center.set(-p[0],p[2],p[1]); center.add(new THREE.Vector3(...(focus[2]||[0,0,0])));} }
   else center.set(focus[0],focus[1],focus[2]);
   cam.zoom=2/size; cam.updateProjectionMatrix(); cam.position.setFromSphericalCoords(3,Math.PI/2-pitch,yaw).add(center); cam.lookAt(center);
   renderer.render(review,cam); review.remove(group);
   return renderer.domElement.toDataURL().split(',')[1];
  };
 });
}
async function idle(page){ await page.evaluate(async()=>{if(window.characterStudio&&characterStudio.waitForIdle)await characterStudio.waitForIdle();await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));}); }
async function main(browser){
 const page=await browser.newPage({viewport:{width:1400,height:900}});
 const errors=[]; page.on('pageerror',e=>{errors.push(e.message);console.error('PAGEERROR',e.message);}); page.on('console',m=>{if(m.type()==='error')console.error('CONSOLE',m.text());});
 await page.goto(url); await page.waitForFunction(()=>window.characterStudio?.isReady());
 await setup(page);
 for(const label of ['before','after','hand_shield']){
  const path=`${recipes}/${label}.json`;
  await page.setInputFiles('#load-file-input',path);
  await page.waitForFunction(()=>window.characterStudio&&characterStudio.getState()?.parts?.belt_pouch?.visible===true,{timeout:15000});
  await page.waitForTimeout(350);
  await idle(page);
  console.log(label,'meshes',await page.evaluate(()=>reviewDebug()));
  for(const [name,focus,yaw,pitch,size] of views){
   for(const clayMode of [false,true]){
    const bytes=await page.evaluate(args=>reviewShot(...args),[focus,yaw,pitch,size,clayMode]);
    fs.writeFileSync(`${out}/${label}-${name}${clayMode?'-clay':''}.png`,Buffer.from(bytes,'base64'));
   }
  }
  console.log(label,'captured');
 }
 if(errors.length)throw Error(errors.join('; '));
}
(async()=>{const b=await chromium.launch({executablePath:process.env.CHROMIUM_PATH||'/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome',args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});try{await main(b);}finally{await b.close();}})().catch(e=>{console.error(e);process.exitCode=1;});
