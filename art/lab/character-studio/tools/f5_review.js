// F5 browser verification and static-vs-dynamic cloak captures.
const fs=require('node:fs'); const assert=require('node:assert/strict');
const {chromium}=require(process.env.PLAYWRIGHT_MODULE||'/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url=process.env.CHARACTER_STUDIO_URL||'http://127.0.0.1:8787';
const out='art/lab/character-studio/out/f5/review'; fs.mkdirSync(out,{recursive:true});
const recipe=process.env.F5_RECIPE||'art/preview/character-studio/f5/cloak_recipe.json';
async function idle(p){await p.evaluate(async()=>{if(characterStudio.waitForIdle)await characterStudio.waitForIdle();await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));});}
async function main(b){
 const page=await b.newPage({viewport:{width:1500,height:1000}}); const errors=[]; page.on('pageerror',e=>errors.push(e.message));
 await page.goto(url); await page.waitForFunction(()=>window.characterStudio?.isReady());
 await page.setInputFiles('#load-file-input',recipe);
 await page.waitForFunction(()=>characterStudio.getClothState().config?.enabled===true,{timeout:15000});
 await idle(page);
 const sim=await page.evaluate(()=>characterStudio.simulateCloth());
 assert.ok(sim && sim.frames.length>20,'Rust cloth frames returned');
 assert.equal(sim.diagnostics.particle_count,221); assert.equal(sim.diagnostics.triangle_count,384); assert.equal(sim.diagnostics.pinned_count,15);
 await page.setInputFiles('#load-file-input',recipe); await idle(page); await page.evaluate(()=>characterStudio.simulateCloth());
 await page.evaluate(()=>{document.querySelector('#right-panel')?.classList.add('collapsed'); });
 const shots=[];
 for(const view of ['side','back','threeq']){
   await page.click(`[data-view="${view}"]`); await page.waitForTimeout(150);
   for(const [label,t,isStatic] of [['t000',0,false],['t050',0.5,false],['t100',1.0,false],['static_t050',0.5,true]]){
     if(isStatic) await page.check('#cloth-static'); else await page.uncheck('#cloth-static');
     await page.evaluate(t=>characterStudio.setClothTime(t),t); await page.waitForTimeout(120);
     const path=`${out}/${view}-${label}.png`; await page.locator('#viewport').screenshot({path});
     shots.push({view,label,t,isStatic,path});
   }
 }
 await page.uncheck('#cloth-static');
 const base=await page.evaluate(()=>{const f=characterStudio.setClothTime(1.0);return {pos:f.positions.slice(), cost:characterStudio.getClothState().diagnostics.cost_ms};});
 await page.fill('#cloth-wind','4'); await page.dispatchEvent('#cloth-wind','change'); await page.waitForFunction(c=>{const s=characterStudio.getClothState();return s.config?.wind?.[0]===4&&s.frames>0&&s.diagnostics.cost_ms!==c;},base.cost,{timeout:20000});
 const changed=await page.evaluate(()=>{const f=characterStudio.setClothTime(1.0);return {st:characterStudio.getClothState(),pos:f.positions.slice()};});
 const diff=Math.max(...base.pos.map((v,i)=>Math.abs(v-changed.pos[i])));
 assert.ok(diff>0.003,`wind slider should alter cloth solver result: ${diff}`);
 assert.equal(changed.st.config.wind[0],4);
 const prevCost=changed.st.diagnostics.cost_ms; await page.selectOption('#cloth-profile','silk'); await page.waitForFunction(c=>{const s=characterStudio.getClothState();return s.config?.profile==='silk'&&s.frames>0&&s.diagnostics.cost_ms!==c;},prevCost,{timeout:20000});
 const silk=await page.evaluate(()=>characterStudio.getClothState());
 assert.equal(silk.config.profile,'silk'); assert.ok(silk.diagnostics.max_stretch_ratio>1);
 const silkCost=(await page.evaluate(()=>characterStudio.getClothState())).diagnostics.cost_ms; await page.click('#cloth-reset-btn'); await page.waitForFunction(c=>{const s=characterStudio.getClothState();return s.frames>0&&s.diagnostics.cost_ms!==c;},silkCost,{timeout:20000});
 const reset=await page.evaluate(()=>characterStudio.getClothState()); assert.ok(reset.frames>0);
 const verdict={sim_diagnostics:sim.diagnostics,frames:sim.frames.length,wind_changed_position_delta_m:diff,profile_after_silk:silk.config.profile,reset_frames:reset.frames,shots,errors};
 assert.deepEqual(errors,[]); fs.writeFileSync(`${out}/verification.json`,JSON.stringify(verdict,null,2)+'\n');
 console.log('F5_BROWSER_OK',sim.frames.length,'frames, wind delta',diff.toFixed(4),'m');
}
(async()=>{const b=await chromium.launch({executablePath:process.env.CHROMIUM_PATH||'/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome',args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});try{await main(b);}finally{await b.close();}})().catch(e=>{console.error(e);process.exitCode=1;});
