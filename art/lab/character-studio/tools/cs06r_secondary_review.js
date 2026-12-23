// CS-06R stage 2: actual browser secondary playback on the F4 ponytail+pouch recipe
// and explicit missing-chain error on the F6 baseline recipe.
const fs = require('node:fs');
const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url = process.env.CHARACTER_STUDIO_URL || 'http://127.0.0.1:8787';
const out = process.env.CS06R_SECONDARY_OUT || 'art/preview/character-studio/cs06r/secondary_browser_verification.json';
async function post(path, body) {
  const r = await fetch(url + '/api/' + path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
  return await r.json();
}
(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || '/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome', args: ['--no-sandbox', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
  const p = await b.newPage({ viewport: { width: 1400, height: 950 } });
  const errs = []; p.on('pageerror', e => errs.push(e.message));
  await p.goto(url); await p.waitForFunction(() => window.characterStudio?.isReady());
  const recipe = 'art/preview/character-studio/f4/secondary_recipe.json';
  const st = JSON.parse(fs.readFileSync(recipe, 'utf8'));
  await p.setInputFiles('#load-file-input', recipe);
  await p.waitForFunction((name) => characterStudio.getState()?.name === name, st.name, { timeout: 10000 });
  await p.evaluate(async () => { await characterStudio.waitForIdle(); await characterStudio.waitForSimulationIdle(15000); });
  const loaded = await p.evaluate(() => ({ dyn: characterStudio.getDynamicsState(), status: document.querySelector('#dynamics-status')?.textContent, diag: document.querySelector('#dynamics-diagnostics')?.textContent }));
  assert.equal(loaded.dyn.status, 'ready'); assert.ok(loaded.dyn.frames > 20);
  await p.click('#anim-play-btn'); await p.waitForTimeout(1800);
  const d1 = await p.evaluate(() => ({ t: characterStudio.getAnimationState().time, playing: characterStudio.getAnimationState().playing, dyn: characterStudio.getDynamicsState(), hair: characterStudio.getDisplayedPartPositions('swept_ponytail'), pouch: characterStudio.getDisplayedPartPositions('belt_pouch'), status: document.querySelector('#dynamics-status')?.textContent }));
  assert.equal(d1.playing, true); assert.equal(d1.dyn.status, 'ready');
  await p.waitForTimeout(250);
  const d2 = await p.evaluate(() => ({ t: characterStudio.getAnimationState().time, hair: characterStudio.getDisplayedPartPositions('swept_ponytail'), pouch: characterStudio.getDisplayedPartPositions('belt_pouch') }));
  let dh = 0, dp = 0;
  for (let i = 0; i < d1.hair.length; i++) dh = Math.max(dh, Math.abs(d1.hair[i] - d2.hair[i]));
  for (let i = 0; i < d1.pouch.length; i++) dp = Math.max(dp, Math.abs(d1.pouch[i] - d2.pouch[i]));
  assert.ok(dh > 0.001, `ponytail motion ${dh}`); assert.ok(dp > 0.001, `pouch motion ${dp}`);
  await p.click('#anim-stop-btn'); await p.evaluate(async () => { await characterStudio.waitForIdle(); });
  const paused = await p.evaluate(() => ({ t: characterStudio.getAnimationState().time, dyn: characterStudio.getDynamicsState(), hair: characterStudio.getDisplayedPartPositions('swept_ponytail'), pouch: characterStudio.getDisplayedPartPositions('belt_pouch') }));
  const sim = await post('phase-f/simulate', { state: { ...st, rig: null }, clip_id: 'mixamo_walking', variant: 'in_place', duration_s: 0.9667, fps: 30, dynamics_override: st.dynamics });
  const frames = sim.frames;
  let i0 = 0; while (i0 + 1 < frames.length && frames[i0 + 1].time_s <= paused.t) i0++;
  const i1 = Math.min(frames.length - 1, i0 + 1);
  const a = i1 === i0 ? 0 : (paused.t - frames[i0].time_s) / (frames[i1].time_s - frames[i0].time_s);
  let maxH = 0, maxP = 0;
  for (const [part, key, target] of [['swept_ponytail', 'hair', 'h'], ['belt_pouch', 'pouch', 'p']]) {
    const f0 = frames[i0].dynamic_part_positions[part], f1 = frames[i1].dynamic_part_positions[part], arr = paused[key];
    for (let i = 0; i < arr.length; i++) {
      const exp = f0[i] + (f1[i] - f0[i]) * a;
      const d = Math.abs(arr[i] - exp);
      if (target === 'h') maxH = Math.max(maxH, d); else maxP = Math.max(maxP, d);
    }
  }
  assert.ok(maxH < 1e-4 && maxP < 1e-4, `displayed secondary differs from interpolated Rust frame: hair=${maxH} pouch=${maxP}`);
  await p.check('#dynamics-static');
  const stc = await p.evaluate(() => ({ hair: characterStudio.getDisplayedPartPositions('swept_ponytail'), pouch: characterStudio.getDisplayedPartPositions('belt_pouch'), status: document.querySelector('#dynamics-status')?.textContent }));
  let dsH = 0, dsP = 0;
  for (let i = 0; i < stc.hair.length; i++) dsH = Math.max(dsH, Math.abs(stc.hair[i] - paused.hair[i]));
  for (let i = 0; i < stc.pouch.length; i++) dsP = Math.max(dsP, Math.abs(stc.pouch[i] - paused.pouch[i]));
  assert.ok(dsH > 0.0005 && dsP > 0.0005, `static compare deltas hair=${dsH} pouch=${dsP}`);
  await p.uncheck('#dynamics-static');
  await p.setInputFiles('#load-file-input', 'art/preview/character-studio/f6/dark_elf_complete.json');
  await p.waitForFunction(() => characterStudio.getState()?.name === 'F6C complete dark elf engineering proof', null, { timeout: 10000 });
  await p.evaluate(async () => { await characterStudio.waitForIdle(); await characterStudio.waitForSimulationIdle(8000); });
  const bad = await p.evaluate(() => ({ dyn: characterStudio.getDynamicsState(), status: document.querySelector('#dynamics-status')?.textContent, diag: document.querySelector('#dynamics-diagnostics')?.textContent }));
  assert.equal(bad.dyn.status, 'error');
  assert.match(bad.status, /swept_ponytail/);
  assert.deepEqual(errs, []);
  const verdict = {
    recipe, loaded_status: loaded.status, loaded_frames: loaded.dyn.frames, loaded_diagnostics: loaded.diag,
    playing_time_s: d1.t, playing_status: d1.status,
    motion_delta_ponytail_m: dh, motion_delta_pouch_m: dp,
    paused_time_s: paused.t, displayed_vs_interpolated_rust_max_m: { ponytail: maxH, pouch: maxP },
    static_compare_delta_m: { ponytail: dsH, pouch: dsP }, static_compare_status: stc.status,
    f6_missing_chain_error: { status: bad.dyn.status, label: bad.status, diagnostics: bad.diag },
    errors: errs,
  };
  fs.writeFileSync(out, JSON.stringify(verdict, null, 2) + '\n');
  await b.close();
  console.log('CS06R_SECONDARY_REVIEW_OK', JSON.stringify({ frames: loaded.dyn.frames, hairDelta: dh, pouchDelta: dp, maxH, maxP, dsH, dsP }));
})().catch(e => { console.error(e); process.exit(1); });
