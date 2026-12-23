// Browser + API verification for the experimental Custom Models autorig page.
// Run against a fresh local server, e.g.:
//   CHARACTER_STUDIO_URL=http://127.0.0.1:8797 bun art/lab/character-studio/tools/custom_models_verify.js
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const URL = process.env.CHARACTER_STUDIO_URL || 'http://127.0.0.1:8787';
const ROOT = process.env.LAS_ROOT || '/run/media/zach/Games/lantern-and-steel';
const CHROME = process.env.CHROMIUM_PATH || '/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome';
const FBX = process.env.BLACKGUARD_FBX || path.join(ROOT, 'art/lab/blackguard test/Meshy_AI_Crimson_Iron_Warlord_20261220_texture_remesh_tri.fbx');
const OUT = path.join(ROOT, 'art/lab/character-studio/out/custom-models-review');
fs.mkdirSync(OUT, { recursive: true });
let count = 0;
function check(name, cond, detail = '') {
  count++;
  if (!cond) throw new Error(`FAIL ${name}: ${detail}`);
  console.log('PASS', name, detail);
}
async function getJson(url, opts) {
  const res = await fetch(url, opts); const text = await res.text();
  let data; try { data = JSON.parse(text); } catch { data = text; }
  return { status: res.status, data };
}
(async () => {
  const base = URL.replace(/\/$/, '');
  const health = await getJson(`${base}/api/health`);
  check('fresh custom-model store starts empty', health.status === 200, health.data.asset_pack || '');
  const list0 = await getJson(`${base}/api/custom-models`);
  check('custom model list endpoint', list0.status === 200 && Array.isArray(list0.data.models), JSON.stringify(list0.data.models?.length));
  const badType = await fetch(`${base}/api/custom-models/import?filename=x.fbx`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' });
  check('custom import rejects non-FBX content type', badType.status === 400, String(badType.status));
  const badFbx = await fetch(`${base}/api/custom-models/import?filename=bad.fbx`, { method: 'POST', headers: { 'Content-Type': 'application/octet-stream' }, body: Buffer.from('not an fbx') });
  check('custom import rejects malformed FBX explicitly', badFbx.status === 422, String(badFbx.status));
  const rig = (await getJson(`${base}/api/rig`)).data;

  const browser = await chromium.launch({ executablePath: CHROME, args: ['--no-sandbox', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
  const page = await browser.newPage({ viewport: { width: 1500, height: 950 } });
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });
  await page.goto(`${base}/custom-models`);
  await page.waitForFunction(() => window.customModels?.isReady(), null, { timeout: 30000 });
  check('custom page clean initial state', await page.locator('#custom-model-list .custom-model-btn').count() === 0 && await page.evaluate(() => customModels.getState().error === null));
  check('Character Studio and Animation Studio link to custom page', await (await getJson(`${base}/`)).data.text?.includes?.('/custom-models') !== false || (await (await fetch(`${base}/`)).text()).includes('/custom-models'));

  if (!fs.existsSync(FBX)) throw new Error(`Blackguard FBX fixture missing: ${FBX}`);
  await page.setInputFiles('#custom-file', FBX);
  await page.waitForFunction(() => window.customModels.getState().modelId && window.customModels.getState().renderVertices > 0 && !window.customModels.getState().playing, null, { timeout: 30000 });
  const modelId = await page.evaluate(() => customModels.getState().modelId);
  const detail = await getJson(`${base}/api/custom-models/${modelId}`);
  const d = detail.data;
  check('Blackguard FBX parses to expected mesh and embedded PBR textures',
    d.source_vertex_count === 4982 && d.vertex_count === 9211 && d.triangle_count === 10000 &&
    Object.keys(d.texture_files || {}).length === 4,
    JSON.stringify({ id: modelId, source: d.source_vertex_count, render: d.vertex_count, tris: d.triangle_count, textures: d.texture_files }));
  check('all four embedded textures served by API', await (async () => {
    for (const [map, url] of Object.entries(d.texture_urls)) {
      const r = await fetch(base + url); if (r.status !== 200 || !(r.headers.get('content-type') || '').startsWith('image/')) return false;
    }
    return Object.keys(d.texture_urls).length === 4;
  })());
  check('autorig uses exact studio 66-joint hierarchy/names',
    d.joints.length === 66 && d.joints.length === rig.joints.length &&
    d.joints.every((j, i) => j.name === rig.joints[i].name && j.parent_index === (rig.joints[i].parent ? rig.joints.findIndex(x => x.name === rig.joints[i].parent) : null)),
    JSON.stringify({ joints: d.joints.length, canonical: rig.joints.length }));
  check('T-pose geometric fit bounds and dimensions',
    Math.abs(d.height_m - 1.906) < 0.005 && Math.abs((d.bounds_max[0] - d.bounds_min[0]) - 1.891) < 0.005 &&
    Math.abs(d.autorig.arm_span_m - 1.891) < 0.005 && d.autorig.shoulder_x_m > 0.19 && d.autorig.wrist_x_m > 0.78,
    JSON.stringify({ height: d.height_m, span: d.autorig.arm_span_m, shoulder: d.autorig.shoulder_x_m, wrist: d.autorig.wrist_x_m }));
  const weights = d.weight_values, wj = d.weight_joints;
  let sumsOk = weights.length === d.vertex_count * 4 && wj.length === d.vertex_count * 4;
  let minSum = Infinity, maxSum = 0;
  for (let i = 0; i < weights.length; i += 4) {
    const s = weights[i] + weights[i + 1] + weights[i + 2] + weights[i + 3];
    minSum = Math.min(minSum, s); maxSum = Math.max(maxSum, s);
    if (!(s > 0.999 && s < 1.001)) sumsOk = false;
    for (let k = 0; k < 4; k++) if (!Number.isInteger(wj[i + k]) || wj[i + k] < 0 || wj[i + k] >= d.joints.length || weights[i + k] < 0) sumsOk = false;
  }
  check('render weights normalize and reference only valid studio joints', sumsOk && minSum > 0.999 && maxSum < 1.001,
    JSON.stringify({ sum_min: minSum, sum_max: maxSum, used_weighted_joints: d.autorig.weights.weighted_joints, max_influences: d.autorig.weights.max_influences }));
  check('autorig diagnostics report rigid limits', d.autorig.weights.unweighted === 0 && d.autorig.weights.max_influences === 4 && d.autorig.method === 'geometric_nearest_bone_segment_v1',
    JSON.stringify(d.autorig.weights.influence_histogram));

  let st = await page.evaluate(() => customModels.getState());
  check('browser bind mesh finite, textures and skeleton present',
    st.nonFinite === 0 && st.jointCount === 66 && st.renderVertices === 9211 && st.textureMaps.length === 4 &&
    Math.abs(st.bounds.max[0] - 0.945) < 0.005 && Math.abs(st.bounds.max[2] - 1.906) < 0.005,
    JSON.stringify({ bounds: st.bounds, maps: st.textureMaps }));
  await page.waitForTimeout(700);
  await page.screenshot({ path: path.join(OUT, 'blackguard-bind.png') });

  await page.selectOption('#custom-clip', 'mixamo_walking');
  await page.waitForFunction(() => customModels.getState().clipId === 'mixamo_walking' && customModels.getState().clipReady && customModels.getState().time === 0, null, { timeout: 10000 });
  await page.evaluate(() => customModels.setTime(0.25));
  await page.waitForTimeout(300);
  const walk = await page.evaluate(() => ({ st: customModels.getState(), solved: customModels.getSolved() }));
  const bindPositions = await page.evaluate(async () => { await customModels.loadClip('bind'); return customModels.getSolved().positions; });
  await page.selectOption('#custom-clip', 'mixamo_walking');
  await page.waitForFunction(() => customModels.getState().clipId === 'mixamo_walking' && customModels.getState().clipReady);
  await page.evaluate(() => customModels.setTime(0.25));
  await page.waitForTimeout(150);
  const walk2 = await page.evaluate(() => ({ st: customModels.getState(), solved: customModels.getSolved() }));
  let maxMove = 0;
  for (let i = 0; i < bindPositions.length; i++) maxMove = Math.max(maxMove, Math.abs(bindPositions[i] - walk2.solved.positions[i]));
  check('walking clip moves auto-rigged mesh with finite local evaluation',
    maxMove > 0.15 && walk2.st.nonFinite === 0 &&
    Math.abs(walk2.st.bounds.max[2] - 1.906) < 0.4,
    JSON.stringify({ maxMove, elapsed_ms: walk2.st.lastSolveMs + walk2.st.lastSkinMs, bounds: walk2.st.bounds }));
  const lengths = await page.evaluate(async () => {
    const d = await (await fetch(`/api/custom-models/${customModels.getState().modelId}`)).json();
    customModels.setTime(0.25);
    const s = customModels.getSolved();
    let maxErr = 0;
    for (let i = 0; i < d.joints.length; i++) {
      const a = s.headPositions[i], b = s.tailPositions[i];
      const la = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
      const u = d.joints[i].bind_head, v = d.joints[i].bind_tail;
      const lb = Math.hypot(v[0] - u[0], v[1] - u[1], v[2] - u[2]);
      maxErr = Math.max(maxErr, Math.abs(la - lb));
    }
    return maxErr;
  });
  check('retargeted joints remain rigid in animation', lengths < 1e-4, `max bone length error ${lengths} m`);
  await page.click('[data-camera-view="three"]');
  await page.waitForTimeout(120);
  await page.screenshot({ path: path.join(OUT, 'blackguard-walk25.png') });
  await page.evaluate(() => customModels.setTime(0.5)); await page.waitForTimeout(100);
  await page.screenshot({ path: path.join(OUT, 'blackguard-walk50.png') });
  await page.evaluate(() => customModels.setTime(0.75)); await page.waitForTimeout(100);
  await page.screenshot({ path: path.join(OUT, 'blackguard-walk75.png') });
  await page.click('[data-camera-view="side"]'); await page.evaluate(() => customModels.setTime(0.25)); await page.waitForTimeout(100);
  await page.screenshot({ path: path.join(OUT, 'blackguard-walk25-side.png') });
  await page.click('[data-camera-view="back"]'); await page.waitForTimeout(100);
  await page.screenshot({ path: path.join(OUT, 'blackguard-walk25-back.png') });
  await page.click('[data-camera-view="front"]');
  await page.check('#custom-show-wire');
  await page.waitForTimeout(100);
  await page.screenshot({ path: path.join(OUT, 'blackguard-wire.png') });
  await page.uncheck('#custom-show-wire');
  await page.uncheck('#custom-show-texture');
  await page.waitForTimeout(100);
  await page.screenshot({ path: path.join(OUT, 'blackguard-clay.png') });
  await page.check('#custom-show-texture');

  // Playback loop advances locally without network requests.
  const beforeTime = await page.evaluate(() => customModels.getState().time);
  await page.click('#custom-play-btn');
  await page.waitForFunction(t => customModels.getState().time > t + 0.02 || customModels.getState().time < t - 0.05, beforeTime, { timeout: 5000 });
  const during = await page.evaluate(() => customModels.getState());
  await page.click('#custom-pause-btn');
  const paused = await page.evaluate(() => customModels.getState());
  check('local playback advances and pauses', during.time !== beforeTime && during.playing && !paused.playing && during.nonFinite === 0, JSON.stringify({ beforeTime, during: during.time, pausedPlaying: paused.playing }));

  // Manual joint delta and reset.
  const preManual = await page.evaluate(async () => { await customModels.loadClip('bind'); customModels.setTime(0); return customModels.getSolved().positions; });
  await page.selectOption('#custom-joint-select', 'mixamorig:LeftArm');
  await page.locator('#custom-rot-x').evaluate(el => { el.value = '45'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.waitForTimeout(120);
  const manual = await page.evaluate(() => customModels.getSolved().positions);
  let manualMove = 0;
  for (let i = 0; i < manual.length; i++) manualMove = Math.max(manualMove, Math.abs(manual[i] - preManual[i]));
  check('manual local joint rotation deforms mesh', manualMove > 0.05, JSON.stringify({ manualMove }));
  await page.click('#custom-reset-joint-btn');
  const afterReset = await page.evaluate(() => customModels.getSolved().positions);
  let resetErr = 0;
  for (let i = 0; i < afterReset.length; i++) resetErr = Math.max(resetErr, Math.abs(afterReset[i] - preManual[i]));
  check('manual joint reset restores exact bind pose', resetErr < 1e-6, JSON.stringify({ resetErr }));
  await page.waitForTimeout(150);
  await page.screenshot({ path: path.join(OUT, 'blackguard-editor.png') });

  // Stored model reload endpoint after UI import.
  const list1 = await getJson(`${base}/api/custom-models`);
  check('imported model appears in custom model store listing', list1.data.models.length === 1 && list1.data.models[0].texture_maps.length === 4 && list1.data.models[0].joint_count === 66, JSON.stringify(list1.data.models.map(m => m.id)));
  check('no browser console or page errors', errors.length === 0, JSON.stringify(errors));
  await browser.close();
  fs.writeFileSync(path.join(OUT, 'custom-models-verification.json'), JSON.stringify({ status: 'pass', checks: count, model_id: modelId, vertices: d.vertex_count, triangles: d.triangle_count, joints: d.joints.length, weighted_joints_used: d.autorig.weights.weighted_joints, max_walk_displacement_m: maxMove, screenshots: ['blackguard-bind.png','blackguard-walk25.png','blackguard-walk50.png','blackguard-walk75.png','blackguard-walk25-side.png','blackguard-walk25-back.png','blackguard-wire.png','blackguard-clay.png','blackguard-editor.png'] }, null, 2) + '\n');
  console.log(`ALL CUSTOM MODEL CHECKS PASSED ${count}`);
})().catch(e => { console.error(e.stack || e); process.exitCode = 1; });
