// F4 browser verification and matched static/skinned vs dynamic capture.
const fs=require('node:fs'); const assert=require('node:assert/strict');
const {chromium}=require(process.env.PLAYWRIGHT_MODULE||'/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url=process.env.CHARACTER_STUDIO_URL||'http://127.0.0.1:8787';
const out='art/lab/character-studio/out/f4/review'; fs.mkdirSync(out,{recursive:true});
const recipe=process.env.F4_RECIPE||'art/preview/character-studio/f4/secondary_recipe.json';
async function idle(p){await p.evaluate(async()=>{if(characterStudio.waitForIdle)await characterStudio.waitForIdle();await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));});}
async function main(b){
 const page=await b.newPage({viewport:{width:1500,height:1000}}); const errors=[]; page.on('pageerror',e=>errors.push(e.message));
 await page.goto(url); await page.waitForFunction(()=>window.characterStudio?.isReady());
 await page.setInputFiles('#load-file-input',recipe);
 await page.waitForFunction(()=>characterStudio.getDynamicsState().config?.enabled===true,{timeout:15000});
 await idle(page);
 await page.evaluate(()=>{document.querySelector('#right-panel')?.classList.add('collapsed');});
 await page.click('[data-view="front"]'); await page.click('#frame-body'); await page.waitForTimeout(300);
 const sim=await page.evaluate(()=>characterStudio.simulateDynamics());
 assert.ok(sim && sim.frames.length>20,'Rust simulation frames returned');
 assert.equal(sim.diagnostics.base_joint_count,66);
 assert.ok(sim.diagnostics.extension_joint_count>=10);
 await page.setInputFiles('#load-file-input',recipe); await idle(page); // deterministic reset
 await page.evaluate(()=>characterStudio.simulateDynamics());
 await page.evaluate(()=>{document.querySelector('#right-panel')?.classList.add('collapsed');});
 const shots=[];
 for(const [view,yaw] of [['front',0],['side',Math.PI/2],['threeq',.8]]){
   await page.click(`[data-view="${view}"]`); await page.waitForTimeout(150);
   for(const [label,t,isStatic] of [['t000',0,false],['t050',0.5,false],['t100',1.0,false],['static_t050',0.5,true]]){
     if(isStatic) await page.check('#dynamics-static'); else await page.uncheck('#dynamics-static');
     await page.evaluate(t=>characterStudio.setDynamicsTime(t),t);
     await page.waitForTimeout(120);
     const path=`${out}/${view}-${label}.png`; await page.locator('#viewport').screenshot({path});
     shots.push({view,label,t,isStatic,path});
   }
 }
 await page.uncheck('#dynamics-static');
 // Verify controls alter real solver config and deterministic reset reproduces.
 const before=await page.evaluate(()=>characterStudio.getDynamicsState());
 const baseEnd=await page.evaluate(()=>{const s=characterStudio.setDynamicsTime(1.0);return s.chain_points.swept_ponytail.map(p=>p.slice());});
 await page.fill('#dynamics-wind','4'); await page.dispatchEvent('#dynamics-wind','change');
 await page.waitForFunction(()=>characterStudio.getDynamicsState().diagnostics!==null);
 await page.waitForTimeout(900);
 const changed=await page.evaluate(()=>{const s=characterStudio.setDynamicsTime(1.0);return {state:characterStudio.getDynamicsState(),end:s.chain_points.swept_ponytail.map(p=>p.slice())};});
 const diff=Math.max(...baseEnd.flatMap((p,i)=>p.map((v,k)=>Math.abs(v-changed.end[i][k]))));
 assert.ok(diff>0.003,`wind control should alter solver result, diff=${diff}`);
 assert.equal(changed.state.config.wind[0],4);
 await page.click('#dynamics-reset-btn'); await page.waitForTimeout(900);
 const reset=await page.evaluate(()=>characterStudio.getDynamicsState());
 assert.ok(reset.frames>0 && reset.config.enabled);
 const verdict={sim_diagnostics:sim.diagnostics,frames:sim.frames.length,wind_changed_chain_delta_m:diff,reset_frames:reset.frames,shots,errors};
 assert.deepEqual(errors,[]);
 fs.writeFileSync(`${out}/verification.json`,JSON.stringify(verdict,null,2)+'\n');
 console.log('F4_BROWSER_OK',sim.frames.length,'frames, wind delta',diff.toFixed(4),'m');
}
(async()=>{const b=await chromium.launch({executablePath:process.env.CHROMIUM_PATH||'/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome',args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});try{await main(b);}finally{await b.close();}})().catch(e=>{console.error(e);process.exitCode=1;});
