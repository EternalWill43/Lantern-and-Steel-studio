// CS-06R stage 2: actual browser workflow verification + matched static/dynamic captures.
const fs = require('node:fs');
const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url = process.env.CHARACTER_STUDIO_URL || 'http://127.0.0.1:8787';
const recipe = process.env.CS06R_RECIPE || 'art/preview/character-studio/cs06r/dark_elf_corrected.json';
const out = process.env.CS06R_CLOTH_OUT || 'art/lab/character-studio/out/cs06r/cloth_review';
fs.mkdirSync(out, { recursive: true });
async function idle(page) { await page.evaluate(async () => { if (characterStudio.waitForIdle) await characterStudio.waitForIdle(); if (characterStudio.waitForSimulationIdle) await characterStudio.waitForSimulationIdle(15000); await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))); }); }
async function shotViews(page, prefix, views) {
  for (const view of views) {
    await page.click(`[data-view="${view}"]`);
    await page.waitForTimeout(160);
    await page.locator('#viewport').screenshot({ path: `${out}/${prefix}-${view}.png` });
  }
}
async function main(browser) {
  const page = await browser.newPage({ viewport: { width: 1500, height: 1000 } });
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  await page.goto(url);
  await page.waitForFunction(() => window.characterStudio?.isReady());
  await page.setInputFiles('#load-file-input', recipe);
  await page.waitForFunction(() => characterStudio.getState()?.name === 'CS-06R corrected dark elf engineering proof', null, { timeout: 10000 });
  await idle(page);
  const loaded = await page.evaluate(() => ({
    cloth: characterStudio.getClothState(), dyn: characterStudio.getDynamicsState(),
    status: document.querySelector('#cloth-status')?.textContent,
    dynStatus: document.querySelector('#dynamics-status')?.textContent,
    diag: document.querySelector('#cloth-diagnostics')?.textContent,
    dynDiag: document.querySelector('#dynamics-diagnostics')?.textContent,
  }));
  assert.equal(loaded.cloth.status, 'ready');
  assert.equal(loaded.cloth.mode, 'static');
  assert.equal(loaded.cloth.settled, true);
  assert.equal(loaded.dyn.status, 'ready');
  assert.ok(loaded.cloth.diagnostics.particle_count === 221 && loaded.cloth.diagnostics.triangle_count === 384);
  // Verify displayed vertices match Rust solver exactly (no double skinning).
  const restDynamic = await page.evaluate(() => characterStudio.getDisplayedPartPositions('knee_cloak'));
  const apiStatic = await page.evaluate(async (recipeUrl) => {
    const res = await fetch('/api/phase-f/cloth', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ state: characterStudio.getState(), pose_mode: 'static', duration_s: 0.9, fps: 30, cloth_override: characterStudio.getState().cloth }) });
    return await res.json();
  });
  const settled = apiStatic.frames[apiStatic.frames.length - 1];
  let maxRestSolver = 0;
  for (let i = 0; i < restDynamic.length; i++) maxRestSolver = Math.max(maxRestSolver, Math.abs(restDynamic[i] - settled.positions[i]));
  assert.ok(maxRestSolver < 1e-5, `displayed rest cloak differs from solver: ${maxRestSolver}`);
  await page.evaluate(() => document.querySelector('#right-panel')?.classList.add('collapsed'));
  await page.uncheck('#dynamics-overlay').catch(()=>{});
  const views = ['back', 'side', 'threeq', 'front'];
  await shotViews(page, 'rest-dynamic', views);
  await page.check('#cloth-static');
  const restStatic = await page.evaluate(() => characterStudio.getDisplayedPartPositions('knee_cloak'));
  await shotViews(page, 'rest-static', views);
  await page.uncheck('#cloth-static');
  let restStaticDelta = 0;
  for (let i = 0; i < restStatic.length; i++) restStaticDelta = Math.max(restStaticDelta, Math.abs(restStatic[i] - settled.static_positions[i]));
  assert.ok(restStaticDelta < 1e-5, `static compare differs from solver static positions: ${restStaticDelta}`);
  let restDynStaticDelta = 0;
  for (let i = 0; i < restDynamic.length; i++) restDynStaticDelta = Math.max(restDynStaticDelta, Math.abs(restDynamic[i] - restStatic[i]));
  assert.ok(restDynStaticDelta > 0.02, `settled cloak should differ visibly from static skinned mesh: ${restDynStaticDelta}`);
  // Normal animation playback: prepare clip-synced frames, play, pause at a fixed scrub time.
  await page.click('#anim-play-btn');
  await page.waitForFunction(() => characterStudio.getAnimationState().playing && characterStudio.getClothState().mode === 'clip' && characterStudio.getClothState().status === 'ready', { timeout: 15000 });
  await page.waitForTimeout(1100);
  const playing = await page.evaluate(() => ({ t: characterStudio.getAnimationState().time, playing: characterStudio.getAnimationState().playing, cloth: characterStudio.getClothState(), dyn: characterStudio.getDynamicsState(), status: document.querySelector('#cloth-status')?.textContent, dynStatus: document.querySelector('#dynamics-status')?.textContent, cloak: characterStudio.getDisplayedPartPositions('knee_cloak') }));
  assert.equal(playing.playing, true);
  assert.equal(playing.cloth.status, 'ready'); assert.equal(playing.cloth.mode, 'clip');
  assert.equal(playing.dyn.status, 'ready');
  await page.waitForTimeout(260);
  const playing2 = await page.evaluate(() => ({ t: characterStudio.getAnimationState().time, cloak: characterStudio.getDisplayedPartPositions('knee_cloak'), pouch: characterStudio.getDisplayedPartPositions('belt_pouch') }));
  let motionCloak = 0, motionPouch = 0;
  for (let i = 0; i < playing.cloak.length; i++) motionCloak = Math.max(motionCloak, Math.abs(playing.cloak[i] - playing2.cloak[i]));
  for (let i = 0; i < playing.cloak.length; i++) { const a = playing.cloak[i], b = playing2.cloak[i]; if (!Number.isFinite(b)) throw Error('non-finite cloak'); }
  await page.click('#anim-stop-btn');
  await idle(page);
  // Scrub to a fixed clip time for matched captures.
  await page.evaluate(() => {
    const el = document.querySelector('#anim-timeline'); el.value = '0.5'; el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await idle(page);
  const scrub = await page.evaluate(() => ({
    t: characterStudio.getAnimationState().time, cloth: characterStudio.getClothState(), dyn: characterStudio.getDynamicsState(),
    status: document.querySelector('#cloth-status')?.textContent,
    cloak: characterStudio.getDisplayedPartPositions('knee_cloak'),
    pouch: characterStudio.getDisplayedPartPositions('belt_pouch'),
  }));
  assert.ok(Math.abs(scrub.t - 0.5) < 0.02);
  assert.equal(scrub.cloth.status, 'ready'); assert.ok(Math.abs(scrub.cloth.frameIndex - scrub.dyn.frameIndex) <= 1);
  await shotViews(page, 'walk050-dynamic', views);
  await page.check('#cloth-static');
  await shotViews(page, 'walk050-static', views);
  await page.uncheck('#cloth-static');
  // Validate displayed clip frame against independent API reconstruction at the scrubbed time.
  const apiClip = await page.evaluate(async () => {
    const st = characterStudio.getState();
    const res = await fetch('/api/phase-f/cloth', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ state: { ...st, rig: null }, clip_id: 'mixamo_walking', variant: 'in_place', duration_s: 0.9667, fps: 30, preroll_cycles: 2, cloth_override: st.cloth }) });
    return await res.json();
  });
  const frames = apiClip.frames;
  let i0 = 0; while (i0 + 1 < frames.length && frames[i0 + 1].time_s <= scrub.t) i0++;
  const i1 = Math.min(frames.length - 1, i0 + 1);
  const alpha = i1 === i0 ? 0 : Math.max(0, Math.min(1, (scrub.t - frames[i0].time_s) / (frames[i1].time_s - frames[i0].time_s)));
  let maxClipSolver = 0;
  for (let i = 0; i < scrub.cloak.length; i++) {
    const exp = frames[i0].positions[i] + (frames[i1].positions[i] - frames[i0].positions[i]) * alpha;
    maxClipSolver = Math.max(maxClipSolver, Math.abs(scrub.cloak[i] - exp));
  }
  assert.ok(maxClipSolver < 1e-4, `displayed clip cloak differs from interpolated Rust frame: ${maxClipSolver}`);
  // Dynamic pouch differs from static comparison when toggled.
  await page.check('#dynamics-static');
  const dynStatic = await page.evaluate(() => ({ pouch: characterStudio.getDisplayedPartPositions('belt_pouch'), status: document.querySelector('#dynamics-status')?.textContent }));
  await page.uncheck('#dynamics-static');
  let dynStaticDelta = 0;
  for (let i = 0; i < scrub.pouch.length; i++) dynStaticDelta = Math.max(dynStaticDelta, Math.abs(scrub.pouch[i] - dynStatic.pouch[i]));
  assert.ok(dynStaticDelta > 0.0005, `secondary pouch static comparison delta ${dynStaticDelta}`);
  // Wind edit invalidates automatically, regenerates and changes the settled drape.
  const beforeWind = await page.evaluate(() => characterStudio.getDisplayedPartPositions('knee_cloak'));
  await page.evaluate(() => { const el = document.querySelector('#cloth-wind'); el.value = '4'; el.dispatchEvent(new Event('change', { bubbles: true })); });
  await page.waitForFunction(() => characterStudio.getClothState().config?.wind?.[0] === 4, { timeout: 5000 });
  await idle(page);
  const afterWind = await page.evaluate(() => ({ cloak: characterStudio.getDisplayedPartPositions('knee_cloak'), cloth: characterStudio.getClothState(), status: document.querySelector('#cloth-status')?.textContent }));
  assert.equal(afterWind.cloth.status, 'ready');
  const stateChangedDuringRegen = await page.evaluate(() => characterStudio.getClothState().key !== null);
  assert.equal(stateChangedDuringRegen, true);
  // Compare wind effect at same clip time: scrub again to 0.5.
  await page.evaluate(() => { const el = document.querySelector('#anim-timeline'); el.value = '0.5'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await idle(page);
  const windScrub = await page.evaluate(() => characterStudio.getDisplayedPartPositions('knee_cloak'));
  let windDelta = 0;
  for (let i = 0; i < scrub.cloak.length; i++) windDelta = Math.max(windDelta, Math.abs(windScrub[i] - scrub.cloak[i]));
  assert.ok(windDelta > 0.002, `wind edit should alter dynamic cloak: ${windDelta}`);
  // Crouch static settle through rig preset (no animation playing).
  await page.evaluate(() => { document.querySelector('#anim-bind-btn')?.click(); });
  await idle(page);
  await page.evaluate(() => characterStudio.setRigEnabled(true));
  await page.evaluate(() => characterStudio.applyRigPreset('deep_crouch'));
  await page.evaluate(() => { characterStudio.setRigViewOption('skeletonVisible', false); characterStudio.setRigViewOption('axesVisible', false); });
  await idle(page);
  const crouch = await page.evaluate(() => ({ cloth: characterStudio.getClothState(), status: document.querySelector('#cloth-status')?.textContent, cloak: characterStudio.getDisplayedPartPositions('knee_cloak') }));
  assert.equal(crouch.cloth.status, 'ready'); assert.equal(crouch.cloth.mode, 'static');
  await shotViews(page, 'crouch-dynamic', ['side', 'back', 'threeq']);
  await page.check('#cloth-static');
  await shotViews(page, 'crouch-static', ['side', 'back', 'threeq']);
  await page.uncheck('#cloth-static');
  const verdict = {
    recipe, particle_count: loaded.cloth.diagnostics.particle_count, triangle_count: loaded.cloth.diagnostics.triangle_count,
    loaded_status: loaded.status, loaded_dyn_status: loaded.dynStatus,
    rest_solver_max_diff_m: maxRestSolver, rest_static_compare_max_diff_m: restStaticDelta, rest_dynamic_vs_static_m: restDynStaticDelta,
    playing_status: playing.status, playing_dyn_status: playing.dynStatus, playing_time_s: playing.t,
    scrub_time_s: scrub.t, scrub_status: scrub.status, clip_solver_interpolation_max_diff_m: maxClipSolver, dyn_static_compare_delta_m: dynStaticDelta,
    wind_delta_at_t050_m: windDelta, crouch_status: crouch.status, crouch_cloth_ms: crouch.cloth.diagnostics.cost_ms,
    motion_delta_cloak_m: motionCloak, views, shots_prefix: out, errors,
  };
  assert.deepEqual(errors, []);
  fs.writeFileSync(`${out}/verification.json`, JSON.stringify(verdict, null, 2) + '\n');
  console.log('CS06R_CLOTH_REVIEW_OK', JSON.stringify({ restDynStaticDelta, maxClipSolver, windDelta, crouchMs: crouch.cloth.diagnostics.cost_ms }));
}
(async () => { const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || '/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome', args: ['--no-sandbox', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] }); try { await main(b); } finally { await b.close(); } })().catch(e => { console.error(e); process.exitCode = 1; });
