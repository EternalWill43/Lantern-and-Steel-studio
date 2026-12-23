// F6B matched canonical/reduced rendering and F6C complete-character capture.
const fs=require('node:fs'); const assert=require('node:assert/strict');
const {chromium}=require(process.env.PLAYWRIGHT_MODULE||'/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url=process.env.CHARACTER_STUDIO_URL||'http://127.0.0.1:8787';
const out='art/lab/character-studio/out/f6/review'; fs.mkdirSync(out,{recursive:true});
const recipe='art/preview/character-studio/f6/dark_elf_complete.json';
const views=[['front',0,0,0,0.92,0,2.05],['three',.8,.08,0,0.92,0,2.05],['side',Math.PI/2,0,0,0.92,0,2.05],['rear',Math.PI,0,0,0.92,0,2.05],['face',.5,.05,0,1.56,.04,.58],['hands',-.7,.2,-.42,1.08,.15,.52]];
async function idle(p){await p.evaluate(async()=>{if(characterStudio.waitForIdle)await characterStudio.waitForIdle();await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));});}
async function main(b){
 const page=await b.newPage({viewport:{width:1500,height:1000}}); const errors=[]; page.on('pageerror',e=>errors.push(e.message));
 await page.goto(url); await page.waitForFunction(()=>window.characterStudio?.isReady());
 await page.setInputFiles('#load-file-input',recipe); await idle(page);
 const state=await page.evaluate(()=>characterStudio.getState());
 await page.evaluate(()=>{const renderer=new THREE.WebGLRenderer({antialias:true,preserveDrawingBuffer:true});renderer.setSize(520,520);renderer.outputColorSpace=THREE.SRGBColorSpace;renderer.toneMapping=THREE.ACESFilmicToneMapping;renderer.toneMappingExposure=.95;
  const clay=new THREE.MeshStandardMaterial({color:0xb9b4ad,roughness:.85});
  async function render(entries,view,clayMode){
   const [name,yaw,pitch,fx,fy,fz,size]=view;
   const scene=new THREE.Scene(); scene.background=new THREE.Color(0x303947);
   scene.add(new THREE.HemisphereLight(0xfffaff,0xa2a3ba,1.4));
   for(const [x,y,z,i] of [[3,4,3,2],[-2,2,-4,2.2],[-4,0,1,.7]]){const l=new THREE.DirectionalLight(0xffffff,i);l.position.set(x,y,z);scene.add(l);}
   for(const m of entries){
    const flat=a=>Array.isArray(a?.[0])?a.flat():a;
    const mp=flat(m.positions), mnr=flat(m.normals);
    const n=mp.length/3; const pos=new Float32Array(n*3), nrm=new Float32Array(n*3);
    for(let i=0;i<n;i++){pos[i*3]=-mp[i*3];pos[i*3+1]=mp[i*3+2];pos[i*3+2]=mp[i*3+1];nrm[i*3]=-mnr[i*3];nrm[i*3+1]=mnr[i*3+2];nrm[i*3+2]=mnr[i*3+1];}
    const geo=new THREE.BufferGeometry(); geo.setAttribute('position',new THREE.BufferAttribute(pos,3));geo.setAttribute('normal',new THREE.BufferAttribute(nrm,3));geo.setAttribute('uv',new THREE.BufferAttribute(new Float32Array(flat(m.uvs)||[]),2));geo.setIndex(new THREE.BufferAttribute(new Uint32Array(m.indices),1));
    let mat=clayMode?clay:new THREE.MeshStandardMaterial({color:m.color||'#cccccc',roughness:m.roughness??.75,metalness:m.metallic??0,side:THREE.DoubleSide});
    if(!clayMode && m.texture){const tex=await new THREE.TextureLoader().loadAsync(m.texture);tex.colorSpace=THREE.SRGBColorSpace;mat.map=tex;mat.needsUpdate=true;}
    scene.add(new THREE.Mesh(geo,mat));
   }
   const cam=new THREE.OrthographicCamera(-1,1,1,-1,.01,10); cam.zoom=2/size;cam.updateProjectionMatrix();
   const center=new THREE.Vector3(fx,fy,fz); cam.position.setFromSphericalCoords(3,Math.PI/2-pitch,yaw).add(center); cam.lookAt(center);
   renderer.render(scene,cam); return renderer;
  }
  window.f6Render=async(entries,view,clayMode)=>(await render(entries,view,clayMode)).domElement.toDataURL('image/png').split(',')[1];
 });
 for(const tier of [5000,2500,1000,400]){
  const payload=await page.evaluate(async({state,target})=>{const r=await fetch('/api/phase-f/reduction',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({state,target,preview:true})});if(!r.ok)throw Error(await r.text());return await r.json();},{state,target:tier});
  assert.ok(payload.reduced.length>0 && payload.canonical.length>0);
  for(const view of views){
   for(const [mode,entries,clay] of [['canonical',payload.canonical,false],['canonical-clay',payload.canonical,true],['reduced',payload.reduced,false],['reduced-clay',payload.reduced,true]]){
    const bytes=await page.evaluate(async({entries,view,clay})=>await f6Render(entries,view,clay),{entries,view,clay});
    fs.writeFileSync(`${out}/t${tier}-${view[0]}-${mode}.png`,Buffer.from(bytes,'base64'));
   }
  }
  console.log('rendered tier',tier);
 }
 // Complete character app captures (all equipment incl. cloak).
 await page.evaluate(()=>{document.querySelector('#right-panel')?.classList.add('collapsed');});
 for(const view of ['front','side','back','threeq']){
  await page.click(`[data-view="${view}"]`); await page.waitForTimeout(200);
  await page.locator('#viewport').screenshot({path:`${out}/complete-${view}.png`});
 }
 assert.deepEqual(errors,[]);
 fs.writeFileSync(`${out}/review.json`,JSON.stringify({recipe,views:views.map(v=>v[0]),tiers:[5000,2500,1000,400],complete_views:['front','side','back','threeq'],errors},null,2)+'\n');
 console.log('F6_REVIEW_OK');
}
(async()=>{const b=await chromium.launch({executablePath:process.env.CHROMIUM_PATH||'/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome',args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});try{await main(b);}finally{await b.close();}})().catch(e=>{console.error(e);process.exitCode=1;});
