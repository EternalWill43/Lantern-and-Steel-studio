const fs = require('fs');
const path = require('path');
const pw = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const BASE = process.env.CHARACTER_STUDIO_URL || 'http://127.0.0.1:8787';
const ROOT = process.env.LAS_ROOT || '/run/media/zach/Games/lantern-and-steel';
const CHROMIUM_PATH = process.env.CHROMIUM_PATH || '/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome';
const REVIEW = path.join(ROOT, 'art/lab/character-studio/out/review');
const PREVIEW = path.join(ROOT, 'art/preview/character-studio');
fs.mkdirSync(REVIEW, { recursive: true });
fs.mkdirSync(PREVIEW, { recursive: true });
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const results = { checks: [], metrics: {} };
function check(name, cond, detail = '') {
  results.checks.push({ name, ok: !!cond, detail });
  if (!cond) throw new Error(`CHECK FAILED: ${name} ${detail}`);
  console.log('PASS', name, detail);
}
async function waitIdle(page) {
  await page.evaluate(() => window.characterStudio.waitForIdle());
}
async function waitForRigWeights(page, bone) {
  for (let i = 0; i < 120; i++) {
    const ok = await page.evaluate((bone) => {
      const v = window.characterStudio.getRigViewState();
      return v.weightCacheKeys.includes(bone);
    }, bone);
    if (ok) return;
    await sleep(50);
  }
  throw new Error(`timed out waiting for rig weights ${bone}`);
}
async function setSlider(page, id, value, host = '#featured-controls') {
  const row = page.locator(`${host} .control-row[data-control-id="${id}"]`).first();
  const input = row.locator('input[type=range]');
  await input.evaluate((el, v) => {
    el.value = String(v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
  }, value);
}
async function setMacroSlider(page, id, value) {
  const input = page.locator(`#macro-controls .control-row[data-macro-id="${id}"] input[type=range]`).first();
  await input.evaluate((el, v) => {
    el.value = String(v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
  }, value);
}
async function setRangeValue(page, selector, value) {
  await page.locator(selector).evaluate((el, v) => {
    el.value = String(v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
  }, value);
}
function maxPosDiff(a, b) {
  let max = 0;
  for (let i = 0; i < a.length; i++) max = Math.max(max, Math.abs(a[i] - b[i]));
  return max;
}
function parseGlbJson(buffer) {
  if (buffer.length < 20 || buffer.subarray(0, 4).toString('ascii') !== 'glTF') {
    throw new Error('not a GLB file');
  }
  const version = buffer.readUInt32LE(4);
  const total = buffer.readUInt32LE(8);
  const jsonLen = buffer.readUInt32LE(12);
  const jsonType = buffer.readUInt32LE(16);
  if (version !== 2 || total !== buffer.length || jsonType !== 0x4e4f534a) {
    throw new Error('invalid GLB header/chunks');
  }
  return { json: JSON.parse(buffer.subarray(20, 20 + jsonLen).toString('utf8')), total };
}
function partObjObjCheck(text, faces, groups, expectedFaces, expectedGroups) {
  return text.includes('canonical basis: metres') && faces === expectedFaces &&
    groups.length === expectedGroups && groups.includes('g basic_undergarment_preview') &&
    text.includes('usemtl undergarment') && !groups.includes('g helper-tights');
}
(async () => {
  const browser = await pw.chromium.launch({
    headless: true,
    executablePath: CHROMIUM_PATH,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--use-gl=angle', '--use-angle=swiftshader', '--enable-webgl', '--ignore-gpu-blocklist'],
  });
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  const requests = [];
  const consoleErrors = [];
  page.on('request', r => requests.push(r.url()));
  page.on('dialog', async d => { await d.accept(); });
  page.on('console', m => { if (m.type() === 'error') consoleErrors.push(m.text()); });
  page.on('pageerror', e => consoleErrors.push(`PAGEERROR: ${e.message}`));
  const t0 = Date.now();
  await page.goto(BASE + '/', { waitUntil: 'load' });
  await page.waitForFunction(() => window.characterStudio && window.characterStudio.isReady(), null, { timeout: 20000 });
  await waitIdle(page);
  results.metrics.cold_load_ms = Date.now() - t0;
  check('fresh load same-origin only', requests.every(u => u.startsWith(BASE)), `${requests.length} requests`);
  check('no console/page errors on load', consoleErrors.length === 0, consoleErrors.join('; '));
  const health = await page.evaluate(() => window.characterStudio.getHealth());
  const catalog = await page.evaluate(() => window.characterStudio.getCatalog());
  const initial = await page.evaluate(() => window.characterStudio.getState());
  check('asset pack pinned', health.asset_pack === 'hm08-mpfb2.0.18-8e761e6624b8' && health.topology_sha256.length === 64);
  check('catalog controls and coverage', catalog.controls.length === 302 && catalog.sections.length === 24 && catalog.coverage.resolved_targets === 592 && catalog.coverage.missing_targets.length === 0);
  check('human preset initial', initial.preset === 'human_female' && Object.keys(initial.detail).length === 0 && initial.materials.skin_srgb === '#C8A590');
  const humanEval = await page.evaluate(() => window.characterStudio.getLastEvaluation());
  check('initial evaluation mesh/targets', humanEval.active_target_count === 4 && humanEval.positions.length === 19158 * 3 && humanEval.evaluation_ms < 20, `eval ${humanEval.evaluation_ms.toFixed(2)} ms`);
  await page.screenshot({ path: path.join(REVIEW, 'human_full.png') });
  fs.copyFileSync(path.join(REVIEW, 'human_full.png'), path.join(PREVIEW, 'human_full.png'));

  // Apply dark elf via real UI controls (dialog requires confirm reset).
  await page.selectOption('#preset-select', 'dark_elf_female');
  await page.click('#apply-preset');
  await waitIdle(page);
  await page.waitForTimeout(200);
  const darkState = await page.evaluate(() => window.characterStudio.getState());
  const darkEval = await page.evaluate(() => window.characterStudio.getLastEvaluation());
  check('dark elf preset state', darkState.preset === 'dark_elf_female' && darkState.materials.skin_srgb === '#566478' && darkState.detail['custom/elf-ear-point:left'] === 1 && darkState.detail['custom/elf-ear-point:right'] === 1);
  check('dark elf retains topology/vertex count', darkState.topology_sha256 === initial.topology_sha256 && darkEval.positions.length === humanEval.positions.length && darkEval.active_target_count === 6);
  const diffStats = await page.evaluate((humanPos) => {
    const pos = window.characterStudio.getLastEvaluation().positions;
    let changed = 0, max = 0;
    for (let i = 0; i < pos.length / 3; i++) {
      const dx = pos[i*3]-humanPos[i*3], dy = pos[i*3+1]-humanPos[i*3+1], dz = pos[i*3+2]-humanPos[i*3+2];
      const d = Math.sqrt(dx*dx+dy*dy+dz*dz);
      if (d > 1e-6) changed++;
      if (d > max) max = d;
    }
    return { changed, max };
  }, humanEval.positions);
  check('custom ear morph changes local vertices only', diffStats.changed === 254 && diffStats.max > 0.03, JSON.stringify(diffStats));
  const colorsElf = await page.evaluate(() => window.characterStudio.getViewerMaterialColors());
  const skinColor = colorsElf.find(m => m.key === 'skin');
  const eyesColor = colorsElf.find(m => m.key === 'eyes');
  const underwearColor = colorsElf.find(m => m.key === 'undergarment');
  check('dark elf skin material tinted only', colorsElf.length === 5 && underwearColor.hex === '#8A909A' && skinColor.hex === '#566478' && eyesColor.hex === '#D9D3C7' && colorsElf.filter(m => m.key !== 'skin').every(m => m.hex !== '#566478'), JSON.stringify(colorsElf));
  await page.screenshot({ path: path.join(REVIEW, 'dark_elf_full.png') });
  fs.copyFileSync(path.join(REVIEW, 'dark_elf_full.png'), path.join(PREVIEW, 'dark_elf_full.png'));
  await page.click('[data-view="threeq"]');
  await page.click('#frame-face');
  await waitIdle(page);
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(REVIEW, 'dark_elf_face_threeq.png') });
  fs.copyFileSync(path.join(REVIEW, 'dark_elf_face_threeq.png'), path.join(PREVIEW, 'dark_elf_face_threeq.png'));
  await page.click('[data-view="side"]');
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(REVIEW, 'dark_elf_face_side.png') });
  fs.copyFileSync(path.join(REVIEW, 'dark_elf_face_side.png'), path.join(PREVIEW, 'dark_elf_face_side.png'));

  // Ear morph 0 / 0.5 / 1 from the same camera.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.evaluate(() => { window.__humanPos = window.characterStudio.getLastEvaluation().positions; });
  await page.click('[data-view="side"]');
  await page.click('#frame-face');
  await page.waitForTimeout(200);
  const earMetrics = [];
  for (const v of [0, 0.5, 1]) {
    await page.evaluate((val) => {
      window.characterStudio.setDetail('custom/elf-ear-point:left', val);
      window.characterStudio.setDetail('custom/elf-ear-point:right', val);
    }, v);
    await waitIdle(page);
    await page.waitForTimeout(150);
    const stats = await page.evaluate(() => {
      const pos = window.characterStudio.getLastEvaluation().positions;
      const ref = window.__humanPos;
      let changed = 0, max = 0;
      for (let i = 0; i < pos.length / 3; i++) {
        const dx=pos[i*3]-ref[i*3], dy=pos[i*3+1]-ref[i*3+1], dz=pos[i*3+2]-ref[i*3+2];
        const d=Math.sqrt(dx*dx+dy*dy+dz*dz);
        if (d > 1e-6) changed++;
        if (d > max) max = d;
      }
      return { changed, max };
    });
    earMetrics.push({ value: v, ...stats });
    const fname = `ear_point_${String(v).replace('.', '')}.png`;
    await page.screenshot({ path: path.join(REVIEW, fname), clip: { x: 320, y: 60, width: 780, height: 780 } });
    fs.copyFileSync(path.join(REVIEW, fname), path.join(PREVIEW, fname));
  }
  check('ear slider 0/0.5/1 is monotonic and same patch', earMetrics[0].max < 1e-8 && earMetrics[1].max > 0.018 && earMetrics[1].max < 0.021 && earMetrics[2].max > 0.038 && earMetrics[1].changed === earMetrics[2].changed, JSON.stringify(earMetrics));

  // ---------- Phase C: adjustable macros, materials, lighting, preview part, landmarks ----------
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.click('#frame-body');
  await page.click('[data-view="front"]');
  await page.waitForTimeout(250);
  check('Phase C catalog exposes macros/materials/parts/landmarks',
    catalog.macro_controls.adjustable === true &&
    catalog.macro_controls.controls.length === 11 &&
    catalog.macro_controls.adult_age_bounds[0] === 0.5 &&
    catalog.macro_controls.adult_age_bounds[1] === 1.0 &&
    catalog.material_controls.modes.map(m=>m.id).join(',') === 'skin,deep,clay' &&
    catalog.material_controls.hair_available === false &&
    catalog.material_controls.hair_note.toLowerCase().includes('hair') &&
    catalog.preview_parts.length === 1 && catalog.preview_parts[0].default_visible === false &&
    catalog.presets.length === 4 && catalog.landmarks.schema_version === 1,
    `macro=${catalog.macro_controls.controls.length} presets=${catalog.presets.length}`);
  check('macro UI has 11 adult-bounded sliders', await page.locator('#macro-controls .macro-row').count() === 11);
  const previewPartId = catalog.preview_parts[0].id;
  const initialViewerParts = await page.evaluate(() => window.characterStudio.getViewerParts());
  const initialPartState = await page.evaluate(() => window.characterStudio.getState());
  check('basic undergarment preview off by default',
    initialViewerParts.length === 1 && initialViewerParts[0].id === previewPartId && initialViewerParts[0].visible === false &&
    !(await page.locator('#part-basic_undergarment_preview').isChecked()) &&
    !initialPartState.parts[previewPartId] && initialViewerParts[0].triangle_count > 50,
    JSON.stringify(initialViewerParts));
  await page.evaluate(() => { window.__phaseCBasePos = window.characterStudio.getLastEvaluation().positions; });

  // Male preset on identical canonical topology.
  await page.selectOption('#preset-select', 'human_male');
  await page.click('#apply-preset');
  await waitIdle(page);
  await page.click('#frame-body');
  await page.waitForTimeout(250);
  const maleState = await page.evaluate(() => window.characterStudio.getState());
  const maleEval = await page.evaluate(() => window.characterStudio.getLastEvaluation());
  const maleDiff = await page.evaluate(() => {
    const pos = window.characterStudio.getLastEvaluation().positions;
    const ref = window.__phaseCBasePos;
    let changed = 0, max = 0;
    for (let i = 0; i < pos.length / 3; i++) {
      const dx = pos[i*3]-ref[i*3], dy = pos[i*3+1]-ref[i*3+1], dz = pos[i*3+2]-ref[i*3+2];
      const d = Math.sqrt(dx*dx+dy*dy+dz*dz);
      if (d > 0.002) changed++; if (d > max) max = d;
    }
    return { changed, max };
  });
  check('human male preset morphs same canonical topology',
    maleState.preset === 'human_male' && maleState.macro.gender === 1 &&
    maleState.topology_sha256 === initial.topology_sha256 &&
    maleEval.positions.length === 19158 * 3 && maleEval.active_target_count === 4 && maleDiff.changed > 2000,
    JSON.stringify(maleDiff));
  await page.screenshot({ path: path.join(REVIEW, 'human_male_full.png') });
  fs.copyFileSync(path.join(REVIEW, 'human_male_full.png'), path.join(PREVIEW, 'human_male_full.png'));

  // Real macro sliders: tall/slender and short/stocky extremes.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await setMacroSlider(page, 'height', 1);
  await setMacroSlider(page, 'weight', 0);
  await setMacroSlider(page, 'muscle', 0);
  await waitIdle(page);
  await page.click('#frame-body');
  await page.waitForTimeout(250);
  const tallState = await page.evaluate(() => window.characterStudio.getState());
  const tallEval = await page.evaluate(() => window.characterStudio.getLastEvaluation());
  check('macro sliders resolve tall/slender live',
    tallState.preset === null && tallState.macro.height === 1 && tallState.macro.weight === 0 && tallState.macro.muscle === 0 &&
    tallState.topology_sha256 === initial.topology_sha256 &&
    tallEval.active_target_count === 9 && tallEval.bounds.max[2] > 2.1 &&
    tallEval.positions.length === 19158 * 3 && tallEval.positions.every(v => Number.isFinite(v)),
    `targets=${tallEval.active_target_count} top=${tallEval.bounds.max[2].toFixed(3)}`);
  await page.screenshot({ path: path.join(REVIEW, 'macro_tall_slender.png') });
  fs.copyFileSync(path.join(REVIEW, 'macro_tall_slender.png'), path.join(PREVIEW, 'macro_tall_slender.png'));
  const tallLandmarkReport = await page.evaluate(() => window.characterStudio.getLandmarks());
  const tallHeadPos = tallLandmarkReport.primary_landmarks.find(p => p.id === 'head_base').position;
  await setMacroSlider(page, 'height', 0);
  await setMacroSlider(page, 'weight', 1);
  await setMacroSlider(page, 'muscle', 0.5);
  await waitIdle(page);
  await page.click('#frame-body');
  await page.waitForTimeout(250);
  const shortState = await page.evaluate(() => window.characterStudio.getState());
  const shortEval = await page.evaluate(() => window.characterStudio.getLastEvaluation());
  const shortLandmarks = await page.evaluate(() => window.characterStudio.getLandmarks());
  const shortHead = shortLandmarks.primary_landmarks.find(p => p.id === 'head_base').position;
  check('macro sliders resolve short/stocky live without drift',
    shortState.macro.height === 0 && shortState.macro.weight === 1 && shortState.macro.muscle === 0.5 &&
    shortEval.active_target_count === 7 && shortEval.bounds.max[2] < tallEval.bounds.max[2] - 0.5 &&
    shortHead[2] < tallHeadPos[2] - 0.5,
    `targets=${shortEval.active_target_count} top=${shortEval.bounds.max[2].toFixed(3)}`);
  await page.screenshot({ path: path.join(REVIEW, 'macro_short_stocky.png') });
  fs.copyFileSync(path.join(REVIEW, 'macro_short_stocky.png'), path.join(PREVIEW, 'macro_short_stocky.png'));

  // Unsupported child age rejected by UI loader without substituting state.
  const invalidAge = JSON.parse(JSON.stringify(shortState));
  invalidAge.macro.age = 0.25;
  const invalidAgePath = path.join(REVIEW, 'invalid_child_age_state.json');
  fs.writeFileSync(invalidAgePath, JSON.stringify(invalidAge, null, 2));
  await page.setInputFiles('#load-file-input', invalidAgePath);
  await page.waitForFunction(() => document.getElementById('toast').textContent.includes('Load rejected'), null, { timeout: 5000 });
  const ageRejectToast = await page.locator('#toast').textContent();
  const afterAgeReject = await page.evaluate(() => window.characterStudio.getState());
  check('child/baby macro age rejected with explanation',
    ageRejectToast.includes('outside supported range') && afterAgeReject.macro.age === 0.5 && afterAgeReject.macro.height === 0,
    ageRejectToast);

  // Neutral clay material mode overrides all visible materials, not geometry.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.click('#frame-body');
  await page.waitForTimeout(200);
  await page.evaluate(() => { window.__clayRefPos = window.characterStudio.getLastEvaluation().positions; });
  await page.selectOption('#material-look', 'clay');
  await waitIdle(page);
  await page.waitForTimeout(200);
  const clayState = await page.evaluate(() => window.characterStudio.getState());
  const clayEval = await page.evaluate(() => window.characterStudio.getLastEvaluation());
  const clayColors = await page.evaluate(() => window.characterStudio.getViewerMaterialColors());
  const clayDiff = maxPosDiff(await page.evaluate(() => window.characterStudio.getLastEvaluation().positions), await page.evaluate(() => window.__clayRefPos));
  check('clay material mode is uniform and geometry-preserving',
    clayState.materials.look === 'clay' && clayColors.length === 5 && clayColors.every(m => m.hex === '#B8B3A8') &&
    clayDiff < 1e-6 && await page.locator('#skin-color').isDisabled() && await page.locator('#eye-color').isDisabled(),
    JSON.stringify({ clayColors, clayDiff }));
  await page.screenshot({ path: path.join(REVIEW, 'clay_body.png') });
  fs.copyFileSync(path.join(REVIEW, 'clay_body.png'), path.join(PREVIEW, 'clay_body.png'));
  await page.selectOption('#material-look', 'skin');
  await waitIdle(page);
  await page.waitForTimeout(150);
  const restoredColors = await page.evaluate(() => window.characterStudio.getViewerMaterialColors());
  check('skin material mode restores separate material colours',
    restoredColors.find(m => m.key === 'skin').hex === '#C8A590' &&
    restoredColors.find(m => m.key === 'eyes').hex === '#D9D3C7' &&
    restoredColors.find(m => m.key === 'teeth').hex === '#D8CEC0' &&
    restoredColors.find(m => m.key === 'lashes').hex === '#23252A' &&
    !(await page.locator('#skin-color').isDisabled()),
    JSON.stringify(restoredColors));

  // Eye tint separate from skin/teeth/lashes; reset materials restores defaults.
  await page.fill('#eye-hex', '#5D7D99');
  await waitIdle(page);
  await page.waitForTimeout(150);
  const eyeState = await page.evaluate(() => window.characterStudio.getState());
  const eyeColors = await page.evaluate(() => window.characterStudio.getViewerMaterialColors());
  check('eye tint changes eyes material only',
    eyeState.materials.eyes_srgb === '#5D7D99' && eyeColors.find(m => m.key === 'eyes').hex === '#5D7D99' &&
    eyeColors.find(m => m.key === 'skin').hex === '#C8A590' && eyeColors.find(m => m.key === 'teeth').hex === '#D8CEC0' &&
    eyeColors.find(m => m.key === 'lashes').hex === '#23252A',
    JSON.stringify(eyeColors));
  await page.click('#frame-face');
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(REVIEW, 'eye_tint_face.png') });
  fs.copyFileSync(path.join(REVIEW, 'eye_tint_face.png'), path.join(PREVIEW, 'eye_tint_face.png'));
  await page.click('#reset-materials-btn');
  await waitIdle(page);
  const resetMatState = await page.evaluate(() => window.characterStudio.getState());
  check('reset materials restores defaults',
    resetMatState.materials.skin_srgb === '#C8A590' && resetMatState.materials.eyes_srgb === '#D9D3C7' && resetMatState.materials.look === 'skin');

  // Adjustable studio lighting and reset.
  await page.click('#frame-body');
  await page.click('[data-view="front"]');
  await waitIdle(page);
  await setRangeValue(page, '#light-key', 2.5);
  await setRangeValue(page, '#light-fill', 0.8);
  await setRangeValue(page, '#light-rim', 1.1);
  await setRangeValue(page, '#light-exposure', 1.25);
  const studioSet = await page.evaluate(() => window.characterStudio.getStudio());
  const keyLabel = await page.locator('#light-key-value').textContent();
  check('studio lighting sliders adjust key/fill/rim/exposure',
    studioSet.key === 2.5 && studioSet.fill === 0.8 && studioSet.rim === 1.1 && studioSet.exposure === 1.25 && keyLabel === '2.50',
    JSON.stringify(studioSet));
  await page.screenshot({ path: path.join(REVIEW, 'studio_lighting_adjusted.png') });
  await page.click('#reset-lighting-btn');
  const studioReset = await page.evaluate(() => window.characterStudio.getStudio());
  check('studio lighting reset restores defaults',
    studioReset.key === 1.55 && studioReset.fill === 0.32 && studioReset.rim === 0.55 && studioReset.exposure === 0.95,
    JSON.stringify(studioReset));

  // Removable opaque basic undergarment preview keeps anatomical mesh intact.
  await page.evaluate(() => { window.__partRefPos = window.characterStudio.getLastEvaluation().positions; });
  await page.check('#part-basic_undergarment_preview');
  await waitIdle(page);
  await page.waitForTimeout(250);
  const partState = await page.evaluate(() => window.characterStudio.getState());
  const partEval = await page.evaluate(() => window.characterStudio.getLastEvaluation());
  const partViewer = await page.evaluate(() => window.characterStudio.getViewerParts());
  const partDiff = maxPosDiff(partEval.positions, await page.evaluate(() => window.__partRefPos));
  check('undergarment preview toggles on without touching anatomical geometry',
    partState.parts[previewPartId] === true && partViewer[0].visible === true &&
    partEval.parts_visible.includes(previewPartId) && partDiff < 1e-6 &&
    partState.topology_sha256 === initial.topology_sha256,
    JSON.stringify({ partViewer, partDiff }));
  await page.screenshot({ path: path.join(REVIEW, 'undergarment_preview_full.png') });
  fs.copyFileSync(path.join(REVIEW, 'undergarment_preview_full.png'), path.join(PREVIEW, 'undergarment_preview_full.png'));
  await page.click('[data-view="threeq"]');
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(REVIEW, 'undergarment_preview_threeq.png') });
  fs.copyFileSync(path.join(REVIEW, 'undergarment_preview_threeq.png'), path.join(PREVIEW, 'undergarment_preview_threeq.png'));
  await page.click('[data-view="front"]');
  await page.waitForTimeout(150);
  const [partObjDl] = await Promise.all([page.waitForEvent('download'), page.click('#export-obj-btn')]);
  const partObjPath = path.join(REVIEW, 'undergarment_export.obj');
  await partObjDl.saveAs(partObjPath);
  const partObjText = fs.readFileSync(partObjPath, 'utf8');
  const partObjFaces = (partObjText.match(/^f /gm) || []).length;
  const partObjGroups = [...new Set((partObjText.match(/^g .*/gm) || []))];
  check('OBJ export includes preview part only when enabled',
    partObjObjCheck(partObjText, partObjFaces, partObjGroups, 27596 + partViewer[0].triangle_count, 10),
    JSON.stringify({ faces: partObjFaces, groups: partObjGroups.length, partTris: partViewer[0].triangle_count }));
  await page.uncheck('#part-basic_undergarment_preview');
  await waitIdle(page);
  await page.waitForTimeout(150);
  const offState = await page.evaluate(() => window.characterStudio.getState());
  const offViewer = await page.evaluate(() => window.characterStudio.getViewerParts());
  check('undergarment preview removes cleanly to default off state',
    !offState.parts[previewPartId] && offViewer[0].visible === false);

  // Versioned landmark diagnostics endpoint and download.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  const lmNeutral = await page.evaluate(() => window.characterStudio.getLandmarks());
  const lmIds = new Set(lmNeutral.primary_landmarks.map(p => p.id));
  check('landmark diagnostics expose joint cubes and helper metadata',
    lmNeutral.landmark_schema_version === 1 && lmNeutral.helper_group_count === 125 &&
    lmNeutral.helper_vertex_count === 1000 && lmNeutral.joint_groups.length === 125 &&
    lmNeutral.joint_groups.every(p => p.vertex_count === 8) &&
    lmNeutral.helper_joint_metadata.length === 125 &&
    lmNeutral.helper_joint_metadata.every(m => m.vertex_ranges_match_metadata === true) &&
    lmNeutral.helper_metadata_summary.upstream_rig_files.length === 8 &&
    lmNeutral.helper_metadata_summary.upstream_rig_reference_count > 500 &&
    ['hip_L','hip_R','knee_L','knee_R','ankle_L','ankle_R','shoulder_L','shoulder_R','elbow_L','elbow_R','wrist_L','wrist_R','finger_1_1_L','finger_3_2_R','toe_1_1_L','toe_5_4_R'].every(id => lmIds.has(id)),
    `groups=${lmNeutral.joint_groups.length} refs=${lmNeutral.helper_metadata_summary.upstream_rig_reference_count}`);
  const [lmDl] = await Promise.all([page.waitForEvent('download'), page.click('#export-landmarks-btn')]);
  const lmPath = path.join(REVIEW, 'landmarks_neutral.json');
  await lmDl.saveAs(lmPath);
  const lmFile = JSON.parse(fs.readFileSync(lmPath, 'utf8'));
  check('landmarks JSON download is versioned and complete',
    lmDl.suggestedFilename().endsWith('_landmarks.json') && lmFile.landmark_schema_version === 1 &&
    lmFile.joint_groups.length === 125 && lmFile.primary_landmarks.length > 100 &&
    lmFile.helper_joint_metadata.length === 125,
    lmDl.suggestedFilename());
  await setMacroSlider(page, 'height', 1);
  await setMacroSlider(page, 'weight', 0);
  await setMacroSlider(page, 'muscle', 0);
  await waitIdle(page);
  const lmTall = await page.evaluate(() => window.characterStudio.getLandmarks());
  const neutralHead = lmNeutral.primary_landmarks.find(p => p.id === 'head_base').position;
  const tallHead = lmTall.primary_landmarks.find(p => p.id === 'head_base').position;
  const neutralKnee = lmNeutral.primary_landmarks.find(p => p.id === 'knee_L').position;
  const tallKnee = lmTall.primary_landmarks.find(p => p.id === 'knee_L').position;
  check('evaluated landmarks track changed proportions',
    lmTall.landmark_schema_version === 1 && lmTall.helper_group_count === 125 &&
    tallHead[2] > neutralHead[2] + 0.05 && tallKnee[2] > neutralKnee[2] + 0.02 &&
    lmTall.joint_groups.every(p => p.position.every(Number.isFinite)),
    `head dz=${(tallHead[2]-neutralHead[2]).toFixed(3)} knee dz=${(tallKnee[2]-neutralKnee[2]).toFixed(3)}`);
  await page.screenshot({ path: path.join(REVIEW, 'macro_tall_with_landmarks.png') });
  fs.copyFileSync(path.join(REVIEW, 'macro_tall_with_landmarks.png'), path.join(PREVIEW, 'macro_tall_with_landmarks.png'));

  // Dark elf male preset bonus sanity.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('dark_elf_male', false));
  await waitIdle(page);
  const elfMaleState = await page.evaluate(() => window.characterStudio.getState());
  const elfMaleEval = await page.evaluate(() => window.characterStudio.getLastEvaluation());
  check('dark elf male preset combines male macro, pointed ears and skin tint',
    elfMaleState.preset === 'dark_elf_male' && elfMaleState.macro.gender === 1 &&
    elfMaleState.materials.skin_srgb === '#566478' &&
    elfMaleState.detail['custom/elf-ear-point:left'] === 1 && elfMaleState.detail['custom/elf-ear-point:right'] === 1 &&
    elfMaleEval.active_target_count === 6 && elfMaleState.topology_sha256 === initial.topology_sha256);

  // Legacy Phase A/B save file (materials without eyes/look fields) loads.
  const legacySave = {
    schema_version: 1,
    asset_pack: initial.asset_pack,
    topology_sha256: initial.topology_sha256,
    name: 'Legacy A/B save',
    preset: 'human_female',
    macro: initial.macro,
    detail: {},
    materials: { skin_srgb: '#566478' },
    parts: {},
    rig: null,
  };
  const legacyPath = path.join(REVIEW, 'legacy_ab_save.json');
  fs.writeFileSync(legacyPath, JSON.stringify(legacySave, null, 2));
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.setInputFiles('#load-file-input', legacyPath);
  await page.waitForFunction(() => window.characterStudio.getState().name === 'Legacy A/B save', null, { timeout: 5000 });
  await waitIdle(page);
  await page.waitForTimeout(150);
  const legacyLoaded = await page.evaluate(() => window.characterStudio.getState());
  const legacyColors = await page.evaluate(() => window.characterStudio.getViewerMaterialColors());
  check('legacy A/B save loads with default eyes/look fields',
    legacyLoaded.materials.skin_srgb === '#566478' && legacyLoaded.materials.eyes_srgb === '#D9D3C7' &&
    legacyLoaded.materials.look === 'skin' && Object.keys(legacyLoaded.parts).length === 0 &&
    legacyColors.find(m => m.key === 'skin').hex === '#566478' && legacyColors.find(m => m.key === 'eyes').hex === '#D9D3C7',
    JSON.stringify(legacyLoaded.materials));

  // Reset all to human and test bilateral link + UI slider changes.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.evaluate(() => { window.__humanPos = window.characterStudio.getLastEvaluation().positions; });
  await page.click('#frame-body');
  await page.click('[data-view="front"]');
  await page.waitForTimeout(150);
  check('link sides initially on', await page.locator('#link-sides').isChecked());
  for (const [id, val] of [['nose/nose-width1-decr-incr', 0.8], ['nose/nose-scale-vert-decr-incr', -0.6], ['torso/measure-shoulder-dist-decr-incr', 0.7]]) {
    await setSlider(page, id, val);
    await waitIdle(page);
  }
  const edited = await page.evaluate(() => window.characterStudio.getState());
  const editedStats = await page.evaluate(() => {
    const pos = window.characterStudio.getLastEvaluation().positions;
    const ref = window.__humanPos;
    let changed=0, max=0;
    for (let i=0;i<pos.length/3;i++) {
      const dx=pos[i*3]-ref[i*3], dy=pos[i*3+1]-ref[i*3+1], dz=pos[i*3+2]-ref[i*3+2];
      const d=Math.sqrt(dx*dx+dy*dy+dz*dz);
      if(d>1e-6) changed++; if(d>max) max=d;
    }
    return {changed,max};
  });
  check('multiple detail sliders deform same mesh', edited.detail['nose/nose-width1-decr-incr'] === 0.8 && edited.detail['nose/nose-scale-vert-decr-incr'] === -0.6 && edited.detail['torso/measure-shoulder-dist-decr-incr'] === 0.7 && edited.topology_sha256 === initial.topology_sha256 && editedStats.changed > 100 && editedStats.max > 0.002, JSON.stringify(editedStats));
  await page.screenshot({ path: path.join(REVIEW, 'human_edited.png') });

  // Linked L/R then unlinked independent sides.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await setSlider(page, 'eyes/eye-trans-in-out:left', 0.4);
  await waitIdle(page);
  let linked = await page.evaluate(() => window.characterStudio.getState());
  check('linked L/R mirrors value', linked.detail['eyes/eye-trans-in-out:left'] === 0.4 && linked.detail['eyes/eye-trans-in-out:right'] === 0.4);
  await page.uncheck('#link-sides');
  await setSlider(page, 'eyes/eye-trans-in-out:right', 0.7);
  await waitIdle(page);
  const unlinked = await page.evaluate(() => window.characterStudio.getState());
  check('unlinked L/R moves independently', unlinked.detail['eyes/eye-trans-in-out:left'] === 0.4 && unlinked.detail['eyes/eye-trans-in-out:right'] === 0.7);
  await page.check('#link-sides');

  // Undo / redo.
  await page.click('#undo-btn');
  await waitIdle(page);
  const undone = await page.evaluate(() => window.characterStudio.getState());
  check('undo restores previous state', undone.detail['eyes/eye-trans-in-out:right'] === 0.4);
  await page.click('#redo-btn');
  await waitIdle(page);
  const redone = await page.evaluate(() => window.characterStudio.getState());
  check('redo restores edited state', redone.detail['eyes/eye-trans-in-out:right'] === 0.7);

  // Search and changed-only filter.
  await page.fill('#search-controls', 'nose width');
  await page.waitForTimeout(50);
  const visibleSearch = await page.evaluate(() => [...document.querySelectorAll('#catalog-controls details.morph-section:not(.hidden) .control-row:not(.hidden)')].map(e => e.dataset.controlId));
  check('search filters to real nose width controls', visibleSearch.length >= 3 && visibleSearch.every(id => id.includes('nose') && id.includes('width')), visibleSearch.join(','));
  await page.fill('#search-controls', '');
  await page.check('#changed-only');
  await page.waitForTimeout(50);
  const changedOnlyIds = await page.evaluate(() => [...document.querySelectorAll('#catalog-controls details.morph-section:not(.hidden) .control-row:not(.hidden)')].map(e => e.dataset.controlId));
  check('changed-only filter shows only edited controls', changedOnlyIds.length === 2 && changedOnlyIds.includes('eyes/eye-trans-in-out:left') && changedOnlyIds.includes('eyes/eye-trans-in-out:right'), changedOnlyIds.join(','));
  await page.uncheck('#changed-only');

  // Reset sliders returns exact base positions (no drift).
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.evaluate(() => { window.__cleanPos = window.characterStudio.getLastEvaluation().positions; });
  for (let i = 0; i < 12; i++) {
    const v = (Math.sin(i * 1.7) * 0.8).toFixed(2);
    await setSlider(page, 'nose/nose-width1-decr-incr', parseFloat(v));
  }
  await waitIdle(page);
  await page.click('#reset-details-btn');
  await waitIdle(page);
  const drift = await page.evaluate(() => {
    const pos = window.characterStudio.getLastEvaluation().positions;
    const ref = window.__cleanPos;
    let max = 0;
    for (let i=0;i<pos.length;i++) max = Math.max(max, Math.abs(pos[i]-ref[i]));
    return { max, detailKeys: Object.keys(window.characterStudio.getState().detail).length };
  });
  check('rapid edits then reset has no cumulative drift', drift.max < 1e-6 && drift.detailKeys === 0, JSON.stringify(drift));

  // Rapid slider motion / coalescing / latest state matches direct evaluation.
  const rapid = [];
  await page.locator('#featured-controls .control-row[data-control-id="nose/nose-width1-decr-incr"] input').evaluate((el) => {
    for (let i = 1; i <= 24; i++) {
      el.value = String((i % 2 === 0 ? 1 : -1) * (i / 24));
      el.dispatchEvent(new Event('input', { bubbles: true }));
    }
  });
  await waitIdle(page);
  const rapidState = await page.evaluate(() => window.characterStudio.getState());
  const directMatch = await page.evaluate(async (st) => {
    const res = await fetch('/api/evaluate', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ revision: 9999, state: st }) });
    const data = await res.json();
    const cur = window.characterStudio.getLastEvaluation();
    let max = 0;
    for (let i = 0; i < data.positions.length; i++) max = Math.max(max, Math.abs(data.positions[i] - cur.positions[i]));
    return { max, revision: cur.revision, expected: window.characterStudio.getAppliedRevision(), keys: Object.keys(st.detail).length };
  }, rapidState);
  check('rapid input coalesces to latest state', rapidState.detail['nose/nose-width1-decr-incr'] !== undefined && directMatch.max < 1e-6 && directMatch.revision === directMatch.expected, JSON.stringify(directMatch));

  // Skin colour changes only skin material.
  await page.fill('#skin-hex', '#123456');
  await waitIdle(page);
  const colorsAfter = await page.evaluate(() => window.characterStudio.getViewerMaterialColors());
  const stColor = await page.evaluate(() => window.characterStudio.getState());
  check('skin colour updates skin material only', stColor.materials.skin_srgb === '#123456' && colorsAfter.find(m => m.key === 'skin').hex === '#123456' && colorsAfter.find(m => m.key === 'eyes').hex === '#D9D3C7' && colorsAfter.length === 5);

  // Wireframe & projection toggles.
  await page.click('#toggle-wireframe');
  const wire = await page.evaluate(() => window.characterStudio.getViewerMaterialColors().every(m => m.wireframe));
  await page.click('#toggle-wireframe');
  await page.click('#toggle-projection');
  const projLabel = await page.locator('#toggle-projection').textContent();
  check('wireframe and projection toggles work', wire && projLabel === 'Perspective', projLabel);
  await page.click('#toggle-projection');

  // Save JSON download, inspect, modify, load back, reject incompatible file.
  const [download] = await Promise.all([page.waitForEvent('download'), page.click('#save-json-btn')]);
  const savePath = path.join(REVIEW, 'saved_dark_elf_state.json');
  await download.saveAs(savePath);
  const saved = JSON.parse(fs.readFileSync(savePath, 'utf8'));
  check('Save JSON export contains schema/topology/detail', saved.schema_version === 1 && saved.topology_sha256 === initial.topology_sha256 && saved.detail['nose/nose-width1-decr-incr'] !== undefined && saved.materials.skin_srgb === '#123456');
  const modified = JSON.parse(JSON.stringify(saved));
  modified.name = 'Reloaded test';
  modified.preset = null;
  modified.detail = { 'chin/chin-height-decr-incr': 0.55, 'custom/elf-ear-point:left': 1, 'custom/elf-ear-point:right': 1 };
  modified.materials.skin_srgb = '#78818A';
  const modifiedPath = path.join(REVIEW, 'load_test_state.json');
  fs.writeFileSync(modifiedPath, JSON.stringify(modified, null, 2));
  await page.setInputFiles('#load-file-input', modifiedPath);
  await page.waitForFunction(() => window.characterStudio.getState().name === 'Reloaded test', null, { timeout: 5000 });
  await waitIdle(page);
  const loaded = await page.evaluate(() => window.characterStudio.getState());
  check('Load JSON restores exact state', loaded.name === 'Reloaded test' && loaded.materials.skin_srgb === '#78818A' && loaded.detail['chin/chin-height-decr-incr'] === 0.55 && loaded.detail['custom/elf-ear-point:left'] === 1);
  const bad = JSON.parse(JSON.stringify(saved));
  bad.topology_sha256 = '0'.repeat(64);
  const badPath = path.join(REVIEW, 'bad_topology_state.json');
  fs.writeFileSync(badPath, JSON.stringify(bad));
  await page.setInputFiles('#load-file-input', badPath);
  await page.waitForFunction(() => document.getElementById('toast').textContent.includes('Load rejected'), null, { timeout: 5000 });
  const badToast = await page.locator('#toast').textContent();
  const stateAfterBad = await page.evaluate(() => window.characterStudio.getState());
  check('incompatible JSON rejected without substitution', badToast.includes('Load rejected') && stateAfterBad.topology_sha256 === initial.topology_sha256 && stateAfterBad.name === 'Reloaded test', badToast);

  // Export OBJ and JSON through server downloads.
  const [objDl] = await Promise.all([page.waitForEvent('download'), page.click('#export-obj-btn')]);
  const objPath = path.join(REVIEW, 'export_character.obj');
  await objDl.saveAs(objPath);
  const objText = fs.readFileSync(objPath, 'utf8');
  const objVerts = (objText.match(/^v /gm) || []).length;
  const objFaces = (objText.match(/^f /gm) || []).length;
  const objGroups = [...new Set((objText.match(/^g .*/gm) || []))];
  check('Export OBJ download valid', objDl.suggestedFilename().endsWith('.obj') && objText.includes('canonical basis: metres') && objVerts > 13000 && objFaces === 27596 && objGroups.length === 9 && !objGroups.includes('g helper-tights') && !objText.includes('undergarment'), JSON.stringify({objVerts, objFaces, groups: objGroups.length}));
  const [jsonDl] = await Promise.all([page.waitForEvent('download'), page.click('#export-json-btn')]);
  const jsonPath = path.join(REVIEW, 'export_character.json');
  await jsonDl.saveAs(jsonPath);
  const exportedJson = JSON.parse(fs.readFileSync(jsonPath, 'utf8'));
  check('Export JSON download valid', jsonDl.suggestedFilename().endsWith('.json') && exportedJson.name === 'Reloaded test' && exportedJson.materials.skin_srgb === '#78818A');

  // Two tabs independent.
  const page2 = await browser.newPage({ viewport: { width: 1200, height: 800 } });
  await page2.goto(BASE + '/', { waitUntil: 'load' });
  await page2.waitForFunction(() => window.characterStudio && window.characterStudio.isReady(), null, { timeout: 20000 });
  await page2.evaluate(() => window.characterStudio.waitForIdle());
  const tab2Initial = await page2.evaluate(() => window.characterStudio.getState());
  await page2.evaluate(() => { window.characterStudio.setDetail('nose/nose-width1-decr-incr', -0.9); window.characterStudio.setSkin('#394655'); });
  await page2.evaluate(() => window.characterStudio.waitForIdle());
  const tab1After = await page.evaluate(() => window.characterStudio.getState());
  const tab2After = await page2.evaluate(() => window.characterStudio.getState());
  check('two tabs keep independent sessions', tab2Initial.name === 'Human female' && tab1After.name === 'Reloaded test' && tab1After.materials.skin_srgb === '#78818A' && tab2After.materials.skin_srgb === '#394655' && tab2After.detail['nose/nose-width1-decr-incr'] === -0.9);
  await page2.close();


  // ---------- Phase D: Mixamo reference rig, FK inspection, weights, GLB ----------
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.click('#frame-body');
  await page.click('[data-view="front"]');
  await page.waitForTimeout(250);
  const rigSummary = await page.evaluate(() => window.characterStudio.getRig());
  const rigInitialView = await page.evaluate(() => window.characterStudio.getRigViewState());
  check('Phase D rig summary exposes owner Mixamo reference schema',
    rigSummary.rig_id === 'las_mixamo_female_v1' &&
    rigSummary.joint_count === 66 && rigSummary.weighted_joint_count === 52 &&
    rigSummary.leaf_marker_joint_count === 13 && rigSummary.sockets.length === 11 &&
    Object.keys(rigSummary.semantic_aliases).length === 66 &&
    rigSummary.weights_diagnostics.unweighted_vertices === 0 &&
    rigSummary.weights_diagnostics.max_influences === 7 &&
    rigSummary.provenance.topology_proof.body_faces_matched === 13378 &&
    rigSummary.source_fbx_sha256 === 'db50d764660bc810dfe34d73ee57e916d55aa4ba694bfee4ca41b72bc2aac607',
    JSON.stringify({ joints: rigSummary.joint_count, weighted: rigSummary.weighted_joint_count, leaf: rigSummary.leaf_marker_joint_count, sockets: rigSummary.sockets.length }));
  check('rig mode starts disabled with hidden skeleton and 66 tree rows',
    rigInitialView.active === false && rigInitialView.skeletonVisible === false &&
    rigInitialView.skeletonJointCount === 0 && rigInitialView.labelCount === 66 &&
    await page.locator('#rig-joint-tree .rig-joint-btn').count() === 66,
    JSON.stringify(rigInitialView));
  await page.evaluate(() => { window.__rigBasePos = window.characterStudio.getLastEvaluation().positions; });
  await page.check('#rig-enabled');
  await waitIdle(page);
  await waitForRigWeights(page, 'mixamorig:Hips');
  await page.waitForTimeout(350);
  const rigOn = await page.evaluate(() => window.characterStudio.getRigViewState());
  const rigOnState = await page.evaluate(() => window.characterStudio.getState());
  const rigOnEval = await page.evaluate(() => window.characterStudio.getLastEvaluation());
  check('enabling rig fits 66 joints and shows skeleton without changing bind geometry',
    rigOn.active === true && rigOn.skeletonVisible === true && rigOn.skeletonJointCount === 66 &&
    rigOn.socketCount === 11 && rigOnState.rig.rig_id === 'las_mixamo_female_v1' &&
    rigOnEval.rig.joints.length === 66 && rigOnEval.rig.sockets.length === 11 &&
    rigOnEval.rig.skinned_vertex_count === 19158 && rigOnEval.rig.skin_ms >= 0 &&
    rigOnEval.positions.length === 19158 * 3 && rigOnEval.rig.weights_diagnostics.unweighted_vertices === 0,
    JSON.stringify({ skeletonVisible: rigOn.skeletonVisible, skin_ms: rigOnEval.rig.skin_ms, joints: rigOnEval.rig.joints.length }));
  await page.screenshot({ path: path.join(REVIEW, 'rig_bind_front.png') });
  fs.copyFileSync(path.join(REVIEW, 'rig_bind_front.png'), path.join(PREVIEW, 'rig_bind_front.png'));
  await page.check('#rig-names-visible');
  await page.check('#rig-axes-visible');
  await page.waitForTimeout(350);
  const rigLabelsAxes = await page.evaluate(() => window.characterStudio.getRigViewState());
  check('joint names and local axes overlay toggles work',
    rigLabelsAxes.namesOption === true && rigLabelsAxes.labelsHidden === false &&
    rigLabelsAxes.axesOption === true && rigLabelsAxes.axesVisible === true &&
    rigLabelsAxes.labelCount === 66,
    JSON.stringify(rigLabelsAxes));
  await page.screenshot({ path: path.join(REVIEW, 'rig_skeleton_names_axes.png') });
  fs.copyFileSync(path.join(REVIEW, 'rig_skeleton_names_axes.png'), path.join(PREVIEW, 'rig_skeleton_names_axes.png'));
  await page.uncheck('#rig-names-visible');
  await page.uncheck('#rig-axes-visible');

  // Select LeftArm from hierarchy, rotate with local X slider via real UI.
  await page.click('#rig-joint-tree .rig-joint-btn[data-joint-name="mixamorig:LeftArm"]');
  await waitForRigWeights(page, 'mixamorig:LeftArm');
  await setRangeValue(page, '#rig-rot-x', -60);
  await waitIdle(page);
  await page.waitForTimeout(350);
  const armUiState = await page.evaluate(() => window.characterStudio.getState());
  const armUiEval = await page.evaluate(() => window.characterStudio.getLastEvaluation());
  const armUiView = await page.evaluate(() => window.characterStudio.getRigViewState());
  const armMove = await page.evaluate(() => {
    const pos = window.characterStudio.getLastEvaluation().positions;
    const ref = window.__rigBasePos;
    let changed = 0, max = 0;
    for (let i = 0; i < pos.length / 3; i++) {
      const dx=pos[i*3]-ref[i*3], dy=pos[i*3+1]-ref[i*3+1], dz=pos[i*3+2]-ref[i*3+2];
      const d=Math.sqrt(dx*dx+dy*dy+dz*dz);
      if (d>0.002) changed++; if (d>max) max=d;
    }
    return { changed, max };
  });
  const leftArmJoint = armUiEval.rig.joints.find(j => j.name === 'mixamorig:LeftForeArm');
  const bindLeftArmJoint = rigOnEval.rig.joints.find(j => j.name === 'mixamorig:LeftForeArm');
  check('selected joint hierarchy + local X slider poses live skinned mesh',
    armUiView.selectedJoint === 'mixamorig:LeftArm' &&
    Math.abs(armUiState.rig.pose['mixamorig:LeftArm'].rotation[0] + 0.5) < 1e-6 &&
    Math.abs(armUiState.rig.pose['mixamorig:LeftArm'].rotation[3] - 0.8660254) < 1e-6 &&
    armUiEval.rig.pose_rotation_count === 1 &&
    leftArmJoint.posed_head[2] > bindLeftArmJoint.posed_head[2] + 0.08 &&
    armMove.changed > 500 && armMove.max > 0.1 &&
    armUiView.selectedWeightsLabel.includes('weights:'),
    JSON.stringify({ armMove, posed: leftArmJoint.posed_head }));
  await page.screenshot({ path: path.join(REVIEW, 'rig_shoulder_lift_ui.png') });
  fs.copyFileSync(path.join(REVIEW, 'rig_shoulder_lift_ui.png'), path.join(PREVIEW, 'rig_shoulder_lift_ui.png'));
  await page.click('#rig-reset-joint-btn');
  await waitIdle(page);
  const armReset = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const pos = window.characterStudio.getLastEvaluation().positions;
    const ref = window.__rigBasePos;
    let max = 0;
    for (let i = 0; i < pos.length; i++) max = Math.max(max, Math.abs(pos[i] - ref[i]));
    return { poseKeys: Object.keys(st.rig.pose).length, max };
  });
  check('reset selected joint returns exact bind pose', armReset.poseKeys === 0 && armReset.max < 1e-5, JSON.stringify(armReset));

  // Nondeforming markers and root have no weights.
  await page.click('#rig-joint-tree .rig-joint-btn[data-joint-name="mixamorig:LeftHandIndex4"]');
  await waitForRigWeights(page, 'mixamorig:LeftHandIndex4');
  const leafView = await page.evaluate(() => window.characterStudio.getRigViewState());
  await page.click('#rig-joint-tree .rig-joint-btn[data-joint-name="las_motion_root"]');
  await waitForRigWeights(page, 'las_motion_root');
  await page.waitForTimeout(150);
  const rootView = await page.evaluate(() => window.characterStudio.getRigViewState());
  check('unweighted leaf markers and nondeforming root report zero weights',
    leafView.selectedWeightsLabel.includes('none') && leafView.selectedWeightsLabel.includes('nondeforming') &&
    rootView.selectedWeightsLabel.includes('none') && rootView.selectedJointLabel.includes('root'),
    JSON.stringify({ leaf: leafView.selectedWeightsLabel, root: rootView.selectedWeightsLabel }));

  // FK motion test presets through real UI buttons.
  const phaseDPresets = ['shoulder_lift_L','elbow_bend_L','wrist_twist_L','finger_curl_L','thumb_opposition_L','hip_flex_L','knee_bend_L','ankle_bend_L','toe_roll_L','deep_crouch','head_turn'];
  await page.click('[data-view="threeq"]');
  const presetEvidence = {};
  for (const pid of phaseDPresets) {
    await page.click(`#rig-presets button[data-rig-preset="${pid}"]`);
    await waitIdle(page);
    await page.waitForTimeout(220);
    const data = await page.evaluate(() => {
      const st = window.characterStudio.getState();
      const ev = window.characterStudio.getLastEvaluation();
      const pos = ev.positions;
      const ref = window.__rigBasePos;
      let changed = 0, max = 0;
      for (let i = 0; i < pos.length / 3; i++) {
        const dx=pos[i*3]-ref[i*3], dy=pos[i*3+1]-ref[i*3+1], dz=pos[i*3+2]-ref[i*3+2];
        const d=Math.sqrt(dx*dx+dy*dy+dz*dz);
        if (d > 0.002) changed++; if (d > max) max = d;
      }
      const finite = pos.every(v => Number.isFinite(v)) && ev.rig.joints.every(j =>
        j.posed_head.every(Number.isFinite) && j.posed_tail.every(Number.isFinite));
      return { poseKeys: Object.keys(st.rig.pose).length, changed, max, finite, bounds: ev.bounds, joints: ev.rig.joints };
    });
    presetEvidence[pid] = data;
    check(`FK preset ${pid} poses skinned mesh without NaN`,
      data.poseKeys > 0 && data.changed > 20 && data.max > 0.005 && data.finite,
      JSON.stringify({ poseKeys: data.poseKeys, changed: data.changed, max: data.max }));
    await page.screenshot({ path: path.join(REVIEW, `rig_${pid}.png`) });
    fs.copyFileSync(path.join(REVIEW, `rig_${pid}.png`), path.join(PREVIEW, `rig_${pid}.png`));
  }
  const jointOf = (ev, name) => ev.joints.find(j => j.name === name);
  check('shoulder/elbow/hip/knee/ankle/toe/head axes match expected motion directions',
    jointOf(presetEvidence.shoulder_lift_L, 'mixamorig:LeftForeArm').posed_head[2] > jointOf(presetEvidence.shoulder_lift_L, 'mixamorig:LeftForeArm').bind_head[2] + 0.08 &&
    Math.abs(jointOf(presetEvidence.elbow_bend_L, 'mixamorig:LeftHand').posed_head[2] - jointOf(presetEvidence.elbow_bend_L, 'mixamorig:LeftHand').bind_head[2]) > 0.05 &&
    jointOf(presetEvidence.hip_flex_L, 'mixamorig:LeftLeg').posed_head[1] > jointOf(presetEvidence.hip_flex_L, 'mixamorig:LeftLeg').bind_head[1] + 0.1 &&
    jointOf(presetEvidence.knee_bend_L, 'mixamorig:LeftFoot').posed_head[1] < jointOf(presetEvidence.knee_bend_L, 'mixamorig:LeftFoot').bind_head[1] - 0.1 &&
    jointOf(presetEvidence.ankle_bend_L, 'mixamorig:LeftToeBase').posed_head[2] > jointOf(presetEvidence.ankle_bend_L, 'mixamorig:LeftToeBase').bind_head[2] + 0.02 &&
    Math.abs(jointOf(presetEvidence.toe_roll_L, 'mixamorig:LeftToe_End').posed_tail[2] - jointOf(presetEvidence.toe_roll_L, 'mixamorig:LeftToe_End').bind_tail[2]) > 0.005 &&
    presetEvidence.deep_crouch.bounds.max[2] < 1.40 &&
    jointOf(presetEvidence.deep_crouch, 'mixamorig:Hips').posed_head[2] < jointOf(presetEvidence.deep_crouch, 'mixamorig:Hips').bind_head[2] - 0.25,
    JSON.stringify({ crouchTop: presetEvidence.deep_crouch.bounds.max[2], crouchHips: jointOf(presetEvidence.deep_crouch, 'mixamorig:Hips').posed_head[2] }));
  await page.click('#rig-reset-pose-btn');
  await waitIdle(page);
  const afterResetPose = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const pos = window.characterStudio.getLastEvaluation().positions;
    const ref = window.__rigBasePos;
    let max = 0;
    for (let i = 0; i < pos.length; i++) max = Math.max(max, Math.abs(pos[i] - ref[i]));
    return { keys: Object.keys(st.rig.pose).length, max };
  });
  check('reset to bind pose clears all FK rotations with zero drift',
    afterResetPose.keys === 0 && afterResetPose.max < 1e-5, JSON.stringify(afterResetPose));

  // Weight heatmap + opacity + visibility controls.
  await page.click('#rig-joint-tree .rig-joint-btn[data-joint-name="mixamorig:Head"]');
  await waitForRigWeights(page, 'mixamorig:Head');
  await page.check('#rig-heatmap-visible');
  await page.waitForTimeout(350);
  const heatView = await page.evaluate(() => window.characterStudio.getRigViewState());
  const heatStats = await page.evaluate(() => window.characterStudio.getRigHeatmapStats());
  const heatCols = await page.evaluate(() => window.characterStudio.getViewerMaterialColors());
  check('selected-bone weight heatmap recolours mesh by canonical weights',
    heatView.heatmapVisible === true && heatView.heatmapBone !== undefined &&
    heatStats.max > 0.9 && heatStats.min < 0.2 && heatStats.distinctSample > 5 &&
    heatCols.every(m => m.hex === '#FFFFFF') &&
    heatView.selectedWeightsLabel.includes('5610 nonzero canonical verts'),
    JSON.stringify({ heatStats, label: heatView.selectedWeightsLabel }));
  await page.click('[data-view="front"]');
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(REVIEW, 'rig_heatmap_head.png') });
  fs.copyFileSync(path.join(REVIEW, 'rig_heatmap_head.png'), path.join(PREVIEW, 'rig_heatmap_head.png'));
  await setRangeValue(page, '#rig-mesh-opacity', 0.36);
  await page.waitForTimeout(250);
  const opacityView = await page.evaluate(() => window.characterStudio.getRigViewState());
  check('rig mesh opacity slider updates transparent materials',
    Math.abs(opacityView.materialOpacity - opacityView.meshOpacity) < 1e-6 &&
    opacityView.meshOpacity < 0.5 && opacityView.materialTransparent === true,
    JSON.stringify({ meshOpacity: opacityView.meshOpacity, materialOpacity: opacityView.materialOpacity }));
  await page.screenshot({ path: path.join(REVIEW, 'rig_heatmap_opacity.png') });
  fs.copyFileSync(path.join(REVIEW, 'rig_heatmap_opacity.png'), path.join(PREVIEW, 'rig_heatmap_opacity.png'));
  await page.uncheck('#rig-mesh-visible');
  await page.waitForTimeout(100);
  const hiddenView = await page.evaluate(() => window.characterStudio.getRigViewState());
  await page.check('#rig-mesh-visible');
  await setRangeValue(page, '#rig-mesh-opacity', 1);
  await page.uncheck('#rig-skeleton-visible');
  await page.waitForTimeout(100);
  const noSkelView = await page.evaluate(() => window.characterStudio.getRigViewState());
  await page.check('#rig-skeleton-visible');
  await page.uncheck('#rig-heatmap-visible');
  await page.waitForTimeout(200);
  const normalCols = await page.evaluate(() => window.characterStudio.getViewerMaterialColors());
  check('rig mesh/skeleton visibility + heatmap off restore normal materials',
    hiddenView.meshObjectVisible === false && noSkelView.skeletonVisible === false &&
    normalCols.find(m => m.key === 'skin').hex === '#C8A590' &&
    normalCols.find(m => m.key === 'eyes').hex === '#D9D3C7',
    JSON.stringify({ hiddenView: hiddenView.meshObjectVisible, noSkel: noSkelView.skeletonVisible, skin: normalCols.find(m => m.key === 'skin').hex }));

  // Equipment socket attached-proxy verification (rig contract).
  await page.check('#rig-socket-proxies');
  await page.waitForTimeout(250);
  const proxyView = await page.evaluate(() => window.characterStudio.getRigViewState());
  const proxyPos = await page.evaluate(() => window.characterStudio.getSocketProxyPositions());
  const socketRest = await page.evaluate(() => {
    const ev = window.characterStudio.getLastEvaluation();
    const sockets = ev.rig.sockets;
    const joints = ev.rig.joints;
    return { sockets, joints };
  });
  const viewerPos = (p) => [-p[0], p[2], p[1]];
  const proxyMatch = proxyPos.every((proxy) => {
    const sock = socketRest.sockets.find(s => s.name === proxy.name);
    if (!sock) return false;
    const exp = viewerPos(sock.position);
    return proxy.visible && Math.hypot(proxy.position[0]-exp[0], proxy.position[1]-exp[1], proxy.position[2]-exp[2]) < 1e-3;
  });
  const gripRest = socketRest.sockets.find(s => s.name === 'socket_grip.L');
  const handRest = socketRest.joints.find(j => j.name === 'mixamorig:LeftHand');
  const dist3 = (a, b) => Math.hypot(a[0]-b[0], a[1]-b[1], a[2]-b[2]);
  const gripDistRest = dist3(gripRest.position, handRest.posed_head);
  await page.evaluate(() => window.characterStudio.applyRigPreset('elbow_bend_L'));
  await waitIdle(page);
  await page.waitForTimeout(250);
  const socketPosed = await page.evaluate(() => {
    const ev = window.characterStudio.getLastEvaluation();
    const proxy = window.characterStudio.getSocketProxyPositions();
    return { sockets: ev.rig.sockets, joints: ev.rig.joints, proxy };
  });
  const gripPosed = socketPosed.sockets.find(s => s.name === 'socket_grip.L');
  const shieldRest = socketRest.sockets.find(s => s.name === 'socket_shield.L');
  const shieldPosed = socketPosed.sockets.find(s => s.name === 'socket_shield.L');
  const handPosed = socketPosed.joints.find(j => j.name === 'mixamorig:LeftHand');
  const proxyMatchPosed = socketPosed.proxy.every((proxy) => {
    const sock = socketPosed.sockets.find(s => s.name === proxy.name);
    if (!sock) return false;
    const exp = viewerPos(sock.position);
    return proxy.visible && Math.hypot(proxy.position[0]-exp[0], proxy.position[1]-exp[1], proxy.position[2]-exp[2]) < 1e-3;
  });
  check('equipment sockets carry attached proxy objects that follow parent joints',
    proxyView.socketProxiesOption === true && proxyView.socketProxiesVisible === true &&
    proxyView.socketProxyMeshCount === 11 && proxyPos.length === 11 && proxyMatch && proxyMatchPosed &&
    dist3(gripPosed.position, handPosed.posed_head) - gripDistRest < 1e-4 &&
    dist3(gripPosed.position, gripRest.position) > 0.05 &&
    dist3(shieldPosed.position, shieldRest.position) > 0.05,
    JSON.stringify({ count: proxyPos.length, gripRelErr: dist3(gripPosed.position, handPosed.posed_head) - gripDistRest, gripMove: dist3(gripPosed.position, gripRest.position), shieldMove: dist3(shieldPosed.position, shieldRest.position) }));
  await page.screenshot({ path: path.join(REVIEW, 'rig_socket_proxies.png') });
  fs.copyFileSync(path.join(REVIEW, 'rig_socket_proxies.png'), path.join(PREVIEW, 'rig_socket_proxies.png'));
  await page.uncheck('#rig-socket-proxies');
  await page.click('#rig-reset-pose-btn');
  await waitIdle(page);

  // Pose + morph refit on extreme proportions and dark elf preset.
  await page.evaluate(() => window.characterStudio.applyRigPreset('elbow_bend_L'));
  await waitIdle(page);
  const refitBefore = await page.evaluate(() => {
    const ev = window.characterStudio.getLastEvaluation();
    const j = ev.rig.joints.find(x => x.name === 'mixamorig:Head');
    return { headZ: j.posed_head[2], elbow: ev.rig.joints.find(x => x.name === 'mixamorig:LeftForeArm').posed_head };
  });
  await page.evaluate(() => {
    window.characterStudio.setMacro('height', 1);
    window.characterStudio.setMacro('weight', 0);
    window.characterStudio.setMacro('muscle', 0);
  });
  await waitIdle(page);
  await page.evaluate(() => window.characterStudio.frameBody());
  await page.waitForTimeout(350);
  const refitAfter = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const ev = window.characterStudio.getLastEvaluation();
    return {
      headZ: ev.rig.joints.find(x => x.name === 'mixamorig:Head').posed_head[2],
      joints: ev.rig.joints.length, finite: ev.positions.every(Number.isFinite),
      topology: st.topology_sha256, poseKeys: Object.keys(st.rig.pose).length,
      head2: ev.rig.joints.find(x => x.name === 'mixamorig:Head').posed_head,
    };
  });
  check('rig refits fitted joints when proportions change while posed',
    refitAfter.headZ > refitBefore.headZ + 0.1 && refitAfter.joints === 66 &&
    refitAfter.finite && refitAfter.poseKeys === 1 &&
    refitAfter.topology === initial.topology_sha256,
    JSON.stringify({ before: refitBefore.headZ, after: refitAfter.headZ }));
  await page.screenshot({ path: path.join(REVIEW, 'rig_tall_slender_posed.png') });
  fs.copyFileSync(path.join(REVIEW, 'rig_tall_slender_posed.png'), path.join(PREVIEW, 'rig_tall_slender_posed.png'));

  // Save / load rigged state + reject bad rig JSON + export skinned GLB.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.check('#rig-enabled');
  await waitIdle(page);
  await page.evaluate(() => window.characterStudio.applyRigPreset('shoulder_lift_L'));
  await waitIdle(page);
  await page.click('[data-view="threeq"]');
  await page.waitForTimeout(250);
  const [rigSaveDl] = await Promise.all([page.waitForEvent('download'), page.click('#save-json-btn')]);
  const rigSavePath = path.join(REVIEW, 'saved_rig_state.json');
  await rigSaveDl.saveAs(rigSavePath);
  const rigSaved = JSON.parse(fs.readFileSync(rigSavePath, 'utf8'));
  check('saved Character JSON includes rig_id + local pose quaternion',
    rigSaved.rig && rigSaved.rig.rig_id === rigSummary.rig_id &&
    Object.keys(rigSaved.rig.pose).includes('mixamorig:LeftArm') &&
    Math.abs(rigSaved.rig.pose['mixamorig:LeftArm'].rotation[0] + 0.5) < 1e-6,
    JSON.stringify(rigSaved.rig));
  const badRig = JSON.parse(JSON.stringify(rigSaved));
  badRig.name = 'Bad rig load';
  badRig.rig.pose['mixamorig:NoSuchBone'] = { rotation: [0, 0, 0, 1] };
  const badRigPath = path.join(REVIEW, 'bad_rig_state.json');
  fs.writeFileSync(badRigPath, JSON.stringify(badRig));
  await page.setInputFiles('#load-file-input', badRigPath);
  await page.waitForFunction(() => document.getElementById('toast').textContent.includes('Load rejected'), null, { timeout: 5000 });
  const badRigToast = await page.locator('#toast').textContent();
  const stateAfterBadRig = await page.evaluate(() => window.characterStudio.getState());
  check('invalid rig JSON rejected without substituting state',
    badRigToast.includes('Load rejected') && badRigToast.includes('unknown joint') &&
    stateAfterBadRig.rig && stateAfterBadRig.rig.pose['mixamorig:LeftArm'] &&
    stateAfterBadRig.name !== 'Bad rig load',
    badRigToast);
  const modifiedRig = JSON.parse(JSON.stringify(rigSaved));
  modifiedRig.name = 'Rig reload test';
  modifiedRig.preset = null;
  const rigModifiedPath = path.join(REVIEW, 'load_rig_test_state.json');
  fs.writeFileSync(rigModifiedPath, JSON.stringify(modifiedRig));
  await page.setInputFiles('#load-file-input', rigModifiedPath);
  await page.waitForFunction(() => window.characterStudio.getState().name === 'Rig reload test', null, { timeout: 5000 });
  await waitIdle(page);
  const rigLoaded = await page.evaluate(() => ({ st: window.characterStudio.getState(), view: window.characterStudio.getRigViewState() }));
  check('rigged save/load round-trips pose and enables rig inspection',
    rigLoaded.st.name === 'Rig reload test' && rigLoaded.view.active === true &&
    rigLoaded.st.rig.rig_id === rigSummary.rig_id && rigLoaded.st.rig.pose['mixamorig:LeftArm'] &&
    rigLoaded.view.skeletonVisible === true,
    JSON.stringify({ rig: rigLoaded.st.rig, active: rigLoaded.view.active }));

  const [rigGlbDl] = await Promise.all([page.waitForEvent('download'), page.click('#export-glb-btn')]);
  const rigGlbPath = path.join(REVIEW, 'rig_test_pose.glb');
  await rigGlbDl.saveAs(rigGlbPath);
  const rigGlbBuf = fs.readFileSync(rigGlbPath);
  const parsedGlb = parseGlbJson(rigGlbBuf);
  check('skinned GLB download has 66 joints, 4 materials, weights and four-influence error metadata',
    rigGlbDl.suggestedFilename().endsWith('.glb') && rigGlbBuf.length > 500000 &&
    parsedGlb.json.skins.length === 1 && parsedGlb.json.skins[0].joints.length === 66 &&
    parsedGlb.json.nodes.length === 67 && parsedGlb.json.materials.length === 4 &&
    parsedGlb.json.meshes[0].primitives.length === 4 &&
    parsedGlb.json.asset.extras.rig_id === rigSummary.rig_id &&
    parsedGlb.json.asset.extras.pose_active === true &&
    parsedGlb.json.asset.extras.four_influence_max_error_m < 0.005,
    JSON.stringify({ bytes: rigGlbBuf.length, joints: parsedGlb.json.skins[0].joints.length, four: parsedGlb.json.asset.extras.four_influence_max_error_m }));

  // Dark elf male + ear morph + pose together on same topology.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('dark_elf_male', false));
  await waitIdle(page);
  await page.check('#rig-enabled');
  await waitIdle(page);
  await page.evaluate(() => window.characterStudio.applyRigPreset('head_turn'));
  await waitIdle(page);
  await page.click('[data-view="front"]');
  await page.waitForTimeout(300);
  const elfRig = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const ev = window.characterStudio.getLastEvaluation();
    return {
      preset: st.preset, gender: st.macro.gender, ears: st.detail['custom/elf-ear-point:left'],
      skin: st.materials.skin_srgb, rigId: st.rig && st.rig.rig_id,
      joints: ev.rig && ev.rig.joints.length, finite: ev.positions.every(Number.isFinite),
      topology: st.topology_sha256,
    };
  });
  check('dark elf male preset poses under rig with ear morph and skin tint',
    elfRig.preset === null && elfRig.gender === 1 && elfRig.ears === 1 &&
    elfRig.skin === '#566478' && elfRig.rigId === rigSummary.rig_id &&
    elfRig.joints === 66 && elfRig.finite && elfRig.topology === initial.topology_sha256,
    JSON.stringify(elfRig));
  await page.screenshot({ path: path.join(REVIEW, 'rig_dark_elf_male_head_turn.png') });
  fs.copyFileSync(path.join(REVIEW, 'rig_dark_elf_male_head_turn.png'), path.join(PREVIEW, 'rig_dark_elf_male_head_turn.png'));
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.click('#frame-body');
  await page.click('[data-view="front"]');
  await page.waitForTimeout(200);
  // ---------- Phase E1-E3: Mixamo Walking clip, playback, root/in-place, body previews ----------
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  const animList = await page.evaluate(() => window.characterStudio.getAnimations());
  const animInit = await page.evaluate(() => window.characterStudio.getAnimationState());
  const animClipMeta = animList.animations[0];
  const previewBodies = ['human_female','human_male','dark_elf_female','dark_elf_male','tall_slender','short_stocky'];
  check('Phase E animation library exposes extracted Mixamo Walking clip metadata',
    animList.animations.length === 1 && animList.persistent_store === true &&
    animClipMeta.animation_id === 'mixamo_walking' &&
    animClipMeta.frame_count === 30 && animClipMeta.fps === 30 &&
    Math.abs(animClipMeta.duration_s - 0.966666667) < 1e-6 &&
    animClipMeta.variants.length === 2 &&
    animClipMeta.variants.some(v => v.id === 'root_motion') &&
    animClipMeta.variants.some(v => v.id === 'in_place') &&
    animClipMeta.rest_space_mapping.mode === 'local_pose_delta_relative_to_source_rest' &&
    Math.abs(animClipMeta.metrics.root_stride_horizontal_m - 1.46370554) < 1e-5 &&
    animInit.hasClip === true && animInit.playing === false && animInit.frameCount === 30 &&
    await page.locator('#anim-clip option').count() === 1 &&
    await page.locator('#anim-variant option').count() === 2 &&
    await page.locator('#anim-body-presets button').count() === previewBodies.length,
    JSON.stringify({ clip: animClipMeta.animation_id, frames: animClipMeta.frame_count, variants: animClipMeta.variants.length }));

  // Scrub timeline via real UI control to 0.25 s in-place.
  await page.locator('#anim-timeline').evaluate((el) => {
    el.value = '0.25';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await waitIdle(page);
  await page.waitForTimeout(300);
  const animScrub = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const ev = window.characterStudio.getLastEvaluation();
    const base = window.__phaseCBasePos;
    let changed = 0, max = 0;
    for (let i = 0; i < ev.positions.length / 3; i++) {
      const dx = ev.positions[i*3]-base[i*3], dy = ev.positions[i*3+1]-base[i*3+1], dz = ev.positions[i*3+2]-base[i*3+2];
      const d = Math.sqrt(dx*dx+dy*dy+dz*dz);
      if (d > 0.002) changed++; if (d > max) max = d;
    }
    return { anim: window.characterStudio.getAnimationState(), rigActive: !!st.rig, poseKeys: Object.keys(st.rig.pose).length, changed, max, finite: ev.positions.every(Number.isFinite) };
  });
  check('timeline scrub applies in-place walking pose through Rust skinning',
    Math.abs(animScrub.anim.time - 0.25) < 1e-6 && animScrub.anim.poseKeys === 52 &&
    animScrub.rigActive && animScrub.poseKeys === 52 && animScrub.finite &&
    animScrub.changed > 500 && animScrub.max > 0.02 &&
    Math.hypot(...animScrub.anim.rootTranslation) < 1e-9,
    JSON.stringify({ time: animScrub.anim.time, poseKeys: animScrub.poseKeys, changed: animScrub.changed, max: animScrub.max, label: animScrub.anim.timeLabel }));
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(REVIEW, 'anim_in_place_phase.png') });
  fs.copyFileSync(path.join(REVIEW, 'anim_in_place_phase.png'), path.join(PREVIEW, 'anim_in_place_phase.png'));

  // Play/pause, speed, loop, non-loop stop, and bind reset.
  const playRequestStart = requests.length;
  await page.click('#anim-play-btn');
  await page.waitForTimeout(350);
  const animPlay = await page.evaluate(() => window.characterStudio.getAnimationState());
  check('Play starts live playback and advances time/pose',
    animPlay.playing === true && animPlay.time > 0.05 && animPlay.poseKeys === 52 &&
    animPlay.timeLabel.includes('frame') && await page.locator('#anim-stop-btn').isEnabled(),
    JSON.stringify({ time: animPlay.time, label: animPlay.timeLabel }));
  // Smooth display-rate local LBS playback: after one bind + weights fetch,
  // rAF frames are skinned in-browser with zero per-frame API requests and
  // match Rust evaluation bit-for-bit at the same pose/time.
  const raf = await page.evaluate(() => new Promise((resolve) => {
    let frames = 0;
    const start = performance.now();
    function tick() {
      frames++;
      const elapsed = performance.now() - start;
      if (elapsed >= 1200) resolve({ frames, elapsed, hz: frames * 1000 / elapsed });
      else requestAnimationFrame(tick);
    }
    requestAnimationFrame(tick);
  }));
  const playbackStats = await page.evaluate(() => ({
    stats: window.characterStudio.getPlaybackStats(),
    lastMeta: window.characterStudio.getLastPlaybackMeta(),
    focused: document.hasFocus(),
  }));
  const playRequests = requests.slice(playRequestStart);
  playbackStats.raf = raf;
  playbackStats.apiRequestsDuringPlay = playRequests.filter(u => u.includes('/api/'));
  results.metrics.playback = playbackStats;
  check('Play uses display-rate local LBS with no per-frame HTTP requests',
    playbackStats.stats.endpoint === 'local-lbs' &&
    playbackStats.stats.mode === 'local-lbs' &&
    playbackStats.stats.bindReady === true && playbackStats.stats.bindKeyMatches === true &&
    playbackStats.stats.appliedFrames >= Math.max(20, Math.floor(raf.frames * 0.8)) &&
    playbackStats.stats.applied_hz >= raf.hz * 0.8 &&
    playbackStats.stats.local_p50_ms < 8 && playbackStats.stats.local_p95_ms < 16 &&
    playbackStats.stats.p95_ms < 80 &&
    playbackStats.stats.lastError === null &&
    playRequests.filter(u => u.includes('/api/rig/skin-weights')).length === 1 &&
    playRequests.filter(u => u.includes('/api/rig/playback-bind')).length === 1 &&
    playRequests.every(u => !u.includes('/api/evaluate') && !u.includes('/api/playback/evaluate')) &&
    playbackStats.lastMeta && playbackStats.lastMeta.mode === 'local-lbs' &&
    playbackStats.lastMeta.animation_id === 'mixamo_walking' &&
    playbackStats.lastMeta.variant === 'in_place',
    JSON.stringify(playbackStats));

  const localParity = await page.evaluate(async () => {
    const local = window.characterStudio.getLastEvaluation();
    const st = window.characterStudio.getState();
    const lpos = Array.from(local.positions);
    const lnrm = Array.from(local.normals);
    const lj = local.rig.joints.map(j => ({
      posed_head: [...j.posed_head], posed_tail: [...j.posed_tail],
      axes: j.axes.map(a => [...a]), local_rotation: [...j.local_rotation],
    }));
    const lsk = local.rig.sockets.map(s => ({ position: [...s.position], axes: s.axes.map(a => [...a]) }));
    const resp = await fetch('/api/evaluate', {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ revision: 99991, state: st }),
    });
    const rust = await resp.json();
    let maxPos = 0, maxNormal = 0;
    for (let i = 0; i < lpos.length; i++) {
      maxPos = Math.max(maxPos, Math.abs(lpos[i] - rust.positions[i]));
      maxNormal = Math.max(maxNormal, Math.abs(lnrm[i] - rust.normals[i]));
    }
    let maxJoint = 0, maxAxis = 0, maxRot = 0, maxSocket = 0;
    for (let i = 0; i < lj.length; i++) {
      const b = rust.rig.joints[i];
      for (const key of ['posed_head', 'posed_tail']) {
        maxJoint = Math.max(maxJoint, Math.hypot(
          lj[i][key][0] - b[key][0], lj[i][key][1] - b[key][1], lj[i][key][2] - b[key][2]));
      }
      for (let k = 0; k < 4; k++) maxRot = Math.max(maxRot, Math.abs(lj[i].local_rotation[k] - b.local_rotation[k]));
      for (let a = 0; a < 3; a++) for (let k = 0; k < 3; k++) maxAxis = Math.max(maxAxis, Math.abs(lj[i].axes[a][k] - b.axes[a][k]));
    }
    for (let i = 0; i < lsk.length; i++) {
      const b = rust.rig.sockets[i];
      maxSocket = Math.max(maxSocket, Math.hypot(
        lsk[i].position[0] - b.position[0], lsk[i].position[1] - b.position[1], lsk[i].position[2] - b.position[2]));
      for (let a = 0; a < 3; a++) for (let k = 0; k < 3; k++) maxAxis = Math.max(maxAxis, Math.abs(lsk[i].axes[a][k] - b.axes[a][k]));
    }
    return { maxPos, maxNormal, maxJoint, maxAxis, maxRot, maxSocket, time: window.characterStudio.getAnimationState().time };
  });
  results.metrics.local_parity = localParity;
  check('local browser skinning matches Rust evaluation at the same pose',
    localParity.maxPos < 1e-5 && localParity.maxNormal < 1e-5 && localParity.maxJoint < 1e-5 &&
    localParity.maxAxis < 1e-5 && localParity.maxRot < 1e-6 && localParity.maxSocket < 1e-5,
    JSON.stringify(localParity));

  // Appearance slider still works mid-animation without stopping playback.
  const macroBefore = await page.evaluate(() => window.characterStudio.getState().macro.height);
  const macroTarget = Math.abs(macroBefore - 0.85) > 0.05 ? 0.85 : 0.65;
  const animBeforeSlider = await page.evaluate(() => ({
    time: window.characterStudio.getAnimationState().time,
    rev: window.characterStudio.getPlaybackStats().appliedFrames,
    bindFetches: window.characterStudio.getPlaybackStats().bindFetchCount,
  }));
  await setMacroSlider(page, 'height', macroTarget);
  await page.waitForTimeout(350);
  const midAnim = await page.evaluate(() => ({
    height: window.characterStudio.getState().macro.height,
    anim: window.characterStudio.getAnimationState(),
    stats: window.characterStudio.getPlaybackStats(),
    rigActive: window.characterStudio.getRigViewState().active,
    finite: window.characterStudio.getLastEvaluation().positions.every(Number.isFinite),
  }));
  check('appearance sliders change the body mid-animation while playback continues',
    Math.abs(midAnim.height - macroTarget) < 1e-6 &&
    midAnim.anim.playing === true && midAnim.anim.time !== animBeforeSlider.time &&
    midAnim.stats.appliedFrames > animBeforeSlider.rev &&
    midAnim.stats.bindFetchCount > animBeforeSlider.bindFetches &&
    midAnim.stats.bindKeyMatches === true &&
    midAnim.anim.poseKeys === 52 && midAnim.rigActive && midAnim.finite,
    JSON.stringify(midAnim));
  await setMacroSlider(page, 'height', macroBefore);
  await waitIdle(page);
  await setRangeValue(page, '#anim-speed', 0.5);
  await page.uncheck('#anim-loop');
  const animSpeed = await page.evaluate(() => window.characterStudio.getAnimationState());
  check('playback speed and loop controls update state', animSpeed.speed === 0.5 && animSpeed.loop === false, JSON.stringify({ speed: animSpeed.speed, loop: animSpeed.loop }));
  // With loop off, advance near end and verify playback stops at duration.
  await page.click('#anim-stop-btn');
  await page.waitForTimeout(100);
  await page.evaluate(() => window.characterStudio.setAnimationTime(0.94));
  await page.click('#anim-play-btn');
  await page.waitForTimeout(350);
  const animStopped = await page.evaluate(() => window.characterStudio.getAnimationState());
  check('non-loop playback stops at clip end', animStopped.playing === false && Math.abs(animStopped.time - animStopped.duration) < 1e-4,
    JSON.stringify({ playing: animStopped.playing, time: animStopped.time, duration: animStopped.duration }));
  await page.check('#anim-loop');
  await setRangeValue(page, '#anim-speed', 1.0);
  // Loop wrap test: start near end, play, verify wrap and still playing.
  await page.evaluate(() => window.characterStudio.setAnimationTime(0.93));
  await page.click('#anim-play-btn');
  await page.waitForTimeout(300);
  const animWrapped = await page.evaluate(() => window.characterStudio.getAnimationState());
  check('looping playback wraps to start continuously', animWrapped.playing === true && animWrapped.time < 0.5,
    JSON.stringify({ time: animWrapped.time, playing: animWrapped.playing }));
  await page.click('#anim-stop-btn');
  await page.waitForTimeout(100);
  const pausedA = await page.evaluate(() => window.characterStudio.getAnimationState());
  await page.waitForTimeout(160);
  const pausedB = await page.evaluate(() => window.characterStudio.getAnimationState());
  check('pause holds animation time steady', pausedA.playing === false && Math.abs(pausedB.time - pausedA.time) < 1e-6,
    JSON.stringify({ t1: pausedA.time, t2: pausedB.time }));
  await page.locator('#anim-timeline').evaluate((el) => { el.value = String(window.characterStudio.getAnimationState().duration); el.dispatchEvent(new Event('input', { bubbles: true })); });
  await waitIdle(page);
  await page.click('#anim-bind-btn');
  await waitIdle(page);
  const animBind = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const ev = window.characterStudio.getLastEvaluation();
    const ref = window.__phaseCBasePos;
    let max = 0;
    for (let i = 0; i < ev.positions.length; i++) max = Math.max(max, Math.abs(ev.positions[i]-ref[i]));
    return { poseKeys: Object.keys(st.rig.pose).length, max, anim: window.characterStudio.getAnimationState() };
  });
  check('Reset bind clears animation pose without removing rig mode',
    animBind.poseKeys === 0 && animBind.max < 1e-4 && animBind.anim.poseKeys === 0 && animBind.anim.time === 0 && animBind.anim.playing === false,
    JSON.stringify({ poseKeys: animBind.poseKeys, max: animBind.max }));

  // Root-motion vs in-place variants.
  await page.evaluate(() => window.characterStudio.setAnimationTime(0));
  await page.selectOption('#anim-variant', 'root_motion');
  await waitIdle(page);
  const rm0 = await page.evaluate(() => window.characterStudio.getAnimationState());
  await page.locator('#anim-timeline').evaluate((el) => { el.value = String(window.characterStudio.getAnimationState().duration); el.dispatchEvent(new Event('input', { bubbles: true })); });
  await waitIdle(page);
  await page.waitForTimeout(300);
  const rmEnd = await page.evaluate(() => {
    const anim = window.characterStudio.getAnimationState();
    const ev = window.characterStudio.getLastEvaluation();
    const rootJoint = ev.rig.joints.find(j => j.name === 'las_motion_root');
    return { anim, rootHead: rootJoint.posed_head, poseKeys: Object.keys(window.characterStudio.getState().rig.pose).length };
  });
  const strideLocal = Math.hypot(
    rmEnd.anim.rootTranslation[0] - rm0.rootTranslation[0],
    rmEnd.anim.rootTranslation[1] - rm0.rootTranslation[1],
    rmEnd.anim.rootTranslation[2] - rm0.rootTranslation[2]
  );
  check('root-motion variant preserves original Mixamo stride on motion root',
    rm0.variant === 'root_motion' && rmEnd.anim.poseKeys === 53 && rmEnd.poseKeys === 53 &&
    strideLocal > 1.4 && Math.abs(strideLocal - 1.46370554) < 0.002 &&
    Math.abs(rmEnd.rootHead[1]) > 1.3,
    JSON.stringify({ strideLocal, rootHead: rmEnd.rootHead }));
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(REVIEW, 'anim_root_motion_phase.png') });
  fs.copyFileSync(path.join(REVIEW, 'anim_root_motion_phase.png'), path.join(PREVIEW, 'anim_root_motion_phase.png'));
  await page.selectOption('#anim-variant', 'in_place');
  await waitIdle(page);
  const ipRoot = await page.evaluate(() => {
    const ev = window.characterStudio.getLastEvaluation();
    return { root: ev.rig.joints.find(j => j.name === 'las_motion_root').posed_head, anim: window.characterStudio.getAnimationState() };
  });
  check('in-place variant keeps motion root at origin', ipRoot.anim.variant === 'in_place' && Math.hypot(...ipRoot.root) < 1e-6,
    JSON.stringify(ipRoot.root));

  // Animated GLB download: both variants, named channels, source timing.
  const [animGlbDl] = await Promise.all([page.waitForEvent('download'), page.click('#anim-export-glb-btn')]);
  const animGlbPath = path.join(REVIEW, 'animated_walk_browser.glb');
  await animGlbDl.saveAs(animGlbPath);
  const animGlbBuf = fs.readFileSync(animGlbPath);
  const animGlbParsed = parseGlbJson(animGlbBuf);
  const animGlbJson = animGlbParsed.json;
  const animNames = (animGlbJson.animations || []).map(a => a.name);
  const animTimeAcc = animGlbJson.accessors[animGlbJson.animations?.[0]?.samplers?.[0]?.input];
  const matrixNodes = animGlbJson.nodes.filter(n => n.matrix).length;
  const trsNodes = animGlbJson.nodes.filter(n => n.rotation && n.translation && n.scale).length;
  check('animated GLB export contains root-motion and in-place animations with source timing and TRS joints',
    animGlbParsed.total > 100000 && JSON.stringify(animNames) === JSON.stringify(['mixamo_walking__root_motion', 'mixamo_walking__in_place']) &&
    matrixNodes === 0 && trsNodes >= 66 && animTimeAcc && animTimeAcc.count === 30 &&
    Math.abs(animTimeAcc.max[0] - 0.9666667) < 1e-5,
    JSON.stringify({ names: animNames, matrixNodes, trsNodes, timeAcc: animTimeAcc && [animTimeAcc.count, animTimeAcc.max] }));

  // Same clip previewed on four body configurations at the same phase/time.
  await page.locator('#anim-timeline').evaluate((el) => { el.value = '0.25'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await waitIdle(page);
  const bodyPreviews = {};
  for (const bodyId of previewBodies) {
    await page.click(`#anim-body-presets button[data-anim-body-preset="${bodyId}"]`);
    await waitIdle(page);
    await page.click('#frame-body');
    await page.click('[data-view="threeq"]');
    await page.waitForTimeout(300);
    const info = await page.evaluate(() => {
      const st = window.characterStudio.getState();
      const ev = window.characterStudio.getLastEvaluation();
      const anim = window.characterStudio.getAnimationState();
      return {
        name: st.name, macro: st.macro, preset: st.preset,
        animTime: anim.time, poseKeys: anim.poseKeys, playing: anim.playing,
        leftLegRot: st.rig.pose['mixamorig:LeftUpLeg']?.rotation,
        joints: ev.rig?.joints?.length, finite: ev.positions.every(Number.isFinite),
        bounds: ev.bounds, topology: st.topology_sha256,
        rigWeightError: ev.rig?.weights_diagnostics?.unweighted_vertices,
      };
    });
    bodyPreviews[bodyId] = info;
    check(`walking clip preview on ${bodyId} stays finite and topologically stable`,
      info.joints === 66 && info.finite && info.animTime === 0.25 && info.poseKeys === 52 &&
      info.topology === initial.topology_sha256 && info.rigWeightError === 0 && info.bounds.max[2] > 1.0,
      JSON.stringify({ name: info.name, top: info.bounds.max[2], poseKeys: info.poseKeys }));
    await page.screenshot({ path: path.join(REVIEW, `anim_walk_${bodyId}.png`) });
    fs.copyFileSync(path.join(REVIEW, `anim_walk_${bodyId}.png`), path.join(PREVIEW, `anim_walk_${bodyId}.png`));
  }
  const samePose = previewBodies.every((id) => {
    const a = bodyPreviews[id].leftLegRot;
    const b = bodyPreviews.human_female.leftLegRot;
    return a && b && a.every((v, i) => Math.abs(v - b[i]) < 1e-9);
  });
  check('animation data is independent of body appearance/proportions',
    samePose &&
    Math.abs(bodyPreviews.human_male.macro.gender - 1.0) < 1e-9 &&
    bodyPreviews.tall_slender.macro.height === 1 && bodyPreviews.short_stocky.macro.height === 0 &&
    bodyPreviews.tall_slender.bounds.max[2] > bodyPreviews.human_female.bounds.max[2] + 0.3 &&
    bodyPreviews.short_stocky.bounds.max[2] < bodyPreviews.human_female.bounds.max[2] - 0.2,
    JSON.stringify({
      heights: {
        male: bodyPreviews.human_male.bounds.max[2],
        tall: bodyPreviews.tall_slender.bounds.max[2],
        short: bodyPreviews.short_stocky.bounds.max[2],
      }
    }));
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.click('#frame-body');
  await page.locator('#anim-timeline').evaluate((el) => { el.value = '0'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await waitIdle(page);

  // ---------- Automatic standard Mixamo FBX import + retarget workflow ----------
  const mixamoDownloads = process.env.MIXAMO_DOWNLOAD_DIR || '/home/zach/Downloads';
  const stockMixamoFbx = path.join(mixamoDownloads, 'Walking.fbx');
  if (fs.existsSync(stockMixamoFbx)) {
    const stockBuffer = fs.readFileSync(stockMixamoFbx);
    await page.locator('#anim-import-file').setInputFiles({
      name: 'Walking.fbx',
      mimeType: 'application/octet-stream',
      buffer: stockBuffer,
    });
    await page.waitForFunction(() => {
      const list = window.characterStudio.getAnimations();
      const st = window.characterStudio.getAnimationState();
      return list && list.animations.length === 2 && list.animations.some(a => a.imported) &&
        st.clipId && st.clipId.startsWith('mixamo_import_walking_');
    }, null, { timeout: 30000 });
    await waitIdle(page);
    const imported = await page.evaluate(() => {
      const list = window.characterStudio.getAnimations();
      const entry = list.animations.find(a => a.imported);
      const st = window.characterStudio.getAnimationState();
      const state = window.characterStudio.getState();
      const ev = window.characterStudio.getLastEvaluation();
      return {
        count: list.animations.length,
        entry,
        anim: st,
        stateHasRig: !!state.rig,
        rigJointCount: ev.rig ? ev.rig.joints.length : 0,
        finite: ev.positions.every(Number.isFinite),
        topology: state.topology_sha256,
        selectValue: document.querySelector('#anim-clip').value,
        options: [...document.querySelectorAll('#anim-clip option')].map(o => ({ value: o.value, text: o.textContent })),
        mappingNote: document.querySelector('#anim-mapping-note').textContent,
        importStatus: document.querySelector('#anim-import-status').textContent,
      };
    });
    results.metrics.mixamo_import = {
      animation_id: imported.entry.animation_id,
      frame_count: imported.entry.frame_count,
      fps: imported.entry.fps,
      stride: imported.entry.metrics.root_stride_horizontal_m,
      translation_scale_factor: imported.entry.metrics.translation_scale_factor,
    };
    check('UI imports stock Mixamo FBX and retargets onto canonical skeleton',
      imported.count === 2 && imported.entry.imported === true &&
      imported.entry.persisted === true &&
      imported.entry.animation_id.startsWith('mixamo_import_walking_') &&
      imported.entry.frame_count === 30 && imported.entry.fps === 30 &&
      Math.abs(imported.entry.duration_s - 0.966666667) < 1e-6 &&
      imported.entry.rest_space_mapping.mode === 'world_pose_retarget_from_source_rest' &&
      Math.abs(imported.entry.metrics.translation_scale_factor - 0.99583641) < 1e-5 &&
      imported.entry.metrics.root_stride_horizontal_m > 1.4 &&
      imported.anim.clipId === imported.entry.animation_id &&
      imported.anim.variant === 'in_place' && imported.anim.poseKeys === 52 &&
      imported.rigJointCount === 66 && imported.stateHasRig && imported.finite &&
      imported.topology === initial.topology_sha256 &&
      imported.selectValue === imported.entry.animation_id &&
      imported.options.some(o => o.value === imported.entry.animation_id && o.text.includes('(imported)')) &&
      imported.mappingNote.includes('IMPORTED Mixamo FBX Walking.fbx') &&
      imported.mappingNote.includes('persisted locally') &&
      imported.importStatus.includes('Imported Walking:') &&
      imported.importStatus.includes('persists across restart'),
      JSON.stringify(imported));

    // Imported clip plays through local display-rate playback, and switches to
    // another supported anatomy without manual rigging.
    await page.locator('#anim-timeline').evaluate((el) => {
      el.value = '0.25';
      el.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await waitIdle(page);
    await page.click('#anim-play-btn');
    await page.waitForTimeout(500);
    const importedPlay = await page.evaluate(() => ({
      anim: window.characterStudio.getAnimationState(),
      stats: window.characterStudio.getPlaybackStats(),
      finite: window.characterStudio.getLastEvaluation().positions.every(Number.isFinite),
    }));
    check('imported Mixamo clip plays at display-rate local LBS',
      importedPlay.anim.playing === true &&
      importedPlay.anim.clipId.startsWith('mixamo_import_walking_') &&
      importedPlay.anim.time > 0.2 && importedPlay.anim.poseKeys === 52 &&
      importedPlay.stats.endpoint === 'local-lbs' && importedPlay.stats.appliedFrames > 3 &&
      importedPlay.finite,
      JSON.stringify({ time: importedPlay.anim.time, stats: importedPlay.stats }));
    await page.click('#anim-stop-btn');
    await waitIdle(page);
    await page.locator('#anim-timeline').evaluate((el) => {
      el.value = '0.25';
      el.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await waitIdle(page);
    await page.click('#anim-body-presets button[data-anim-body-preset="tall_slender"]');
    await waitIdle(page);
    const importedTall = await page.evaluate(() => {
      const st = window.characterStudio.getState();
      const ev = window.characterStudio.getLastEvaluation();
      const anim = window.characterStudio.getAnimationState();
      return {
        name: st.name, height: st.macro.height, clipId: anim.clipId,
        time: anim.time, poseKeys: anim.poseKeys, joints: ev.rig?.joints?.length,
        finite: ev.positions.every(Number.isFinite), top: ev.bounds.max[2],
        topology: st.topology_sha256, leftLeg: st.rig.pose['mixamorig:LeftUpLeg']?.rotation,
      };
    });
    check('imported Mixamo clip plays on a different supported body shape',
      importedTall.clipId.startsWith('mixamo_import_walking_') &&
      importedTall.height === 1 && importedTall.time === 0.25 && importedTall.poseKeys === 52 &&
      importedTall.joints === 66 && importedTall.finite && importedTall.top > 2.0 &&
      importedTall.topology === initial.topology_sha256,
      JSON.stringify(importedTall));
    await page.screenshot({ path: path.join(REVIEW, 'anim_imported_mixamo_stock_tall.png') });
    fs.copyFileSync(path.join(REVIEW, 'anim_imported_mixamo_stock_tall.png'), path.join(PREVIEW, 'anim_imported_mixamo_stock_tall.png'));

    // Invalid upload reports a useful error and does not add/replace clips.
    await page.locator('#anim-import-file').setInputFiles({
      name: 'not-a-mixamo.fbx',
      mimeType: 'application/octet-stream',
      buffer: Buffer.from('not an fbx'),
    });
    await page.waitForFunction(() => document.querySelector('#anim-import-status').textContent.startsWith('Import failed:'), null, { timeout: 15000 });
    const badImport = await page.evaluate(() => ({
      status: document.querySelector('#anim-import-status').textContent,
      count: window.characterStudio.getAnimations().animations.length,
      toast: document.querySelector('#toast').textContent,
    }));
    check('invalid FBX upload rejected without changing animation library',
      badImport.count === 2 && badImport.status.includes('Import failed:') &&
      badImport.toast.includes('Mixamo FBX import failed'),
      JSON.stringify(badImport));
    // A deliberate HTTP 422 is expected to log one browser resource error.
    const expected422 = consoleErrors.findIndex(e => e.includes('status of 422'));
    if (expected422 >= 0) consoleErrors.splice(expected422, 1);

    // Restore the tracked clip and base body for subsequent checks.
    await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
    await waitIdle(page);
    await page.selectOption('#anim-clip', 'mixamo_walking');
    await waitIdle(page);
    await page.locator('#anim-timeline').evaluate((el) => {
      el.value = '0';
      el.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await waitIdle(page);
    await page.click('#frame-body');
  } else {
    console.log('SKIP UI Mixamo FBX import check (no local stock Walking.fbx)');
  }

  // ---------- Phase F1 modular clothing: MHCLO fit, mask, tint, poses, bodies, playback, save/load ----------
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  const f1Init = await page.evaluate(() => ({
    parts: window.characterStudio.getParts(),
    view: window.characterStudio.getPartViewState(),
  }));
  const f1Asset = f1Init.parts.parts.find(p => p.part_id === 'cc0_elegant_blouse');
  check('Phase F1 MHCLO part library exposes CC0 long-sleeved blouse/tunic metadata',
    f1Init.parts.parts.length >= 1 && f1Asset && f1Asset.revision === 1 &&
    f1Asset.license === 'CC0' && f1Asset.basemesh === 'hm08' &&
    f1Asset.mesh.vertex_count === 1810 && f1Asset.mesh.triangle_count === 3464 &&
    f1Asset.mesh.render_vertex_count === 2026 && f1Asset.mesh.indices.length === 3464 * 3 &&
    f1Asset.fit.mapping_count === 1810 && f1Asset.fit.weighted_bindings === 1810 &&
    f1Asset.weight_diagnostics.unweighted_vertices === 0 &&
    f1Asset.weight_diagnostics.max_influences <= 7 &&
    Math.abs(f1Asset.weight_diagnostics.weight_sum_min - 1) < 1e-4 &&
    f1Asset.mask.masked_triangle_count === 4016 &&
    f1Asset.mask.masked_source_face_count === 2006 &&
    f1Asset.material.textures.diffuse && f1Asset.material.textures.normal && f1Asset.material.textures.ao &&
    f1Init.view.parts.length === f1Init.parts.parts.length &&
    f1Init.view.parts.every(p => p.visible === false) &&
    f1Init.view.bodyMaskedTriangles === 0 && f1Init.view.bodyIndexTriangles === 27596,
    JSON.stringify({ asset: f1Asset.part_id, weights: f1Asset.weight_diagnostics, mask: f1Asset.mask.masked_triangle_count }));

  const blouseEquip = '#modular-part-cc0_elegant_blouse-equip';
  const blouseTint = '#modular-part-cc0_elegant_blouse-tint';
  const blouseWire = '#modular-part-cc0_elegant_blouse-wire';
  const blouseMask = '#modular-part-cc0_elegant_blouse-mask';
  await page.check(blouseEquip);
  await waitIdle(page);
  await page.waitForFunction(() => {
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'cc0_elegant_blouse');
    return p && p.visible && p.textureLoaded;
  }, null, { timeout: 20000 });
  const f1NeutralPartPositions = await page.evaluate(() => Array.from(
    window.characterStudio.getLastEvaluation().modular_parts.find(p => p.id === 'cc0_elegant_blouse').positions));
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');
  await page.waitForTimeout(350);
  const f1Equipped = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const ev = window.characterStudio.getLastEvaluation();
    const view = window.characterStudio.getPartViewState();
    const mesh = window.characterStudio.getMesh();
    const mp = ev.modular_parts.find(p => p.id === 'cc0_elegant_blouse');
    let hiddenMinZ = Infinity;
    for (const t of ev.body_mask.masked_triangles) {
      for (let k = 0; k < 3; k++) {
        const rv = mesh.indices[t * 3 + k];
        const cv = mesh.render_to_canonical[rv];
        hiddenMinZ = Math.min(hiddenMinZ, ev.positions[cv * 3 + 2]);
      }
    }
    return {
      statePart: st.parts['cc0_elegant_blouse'],
      topology: st.topology_sha256,
      mp: { visible: mp.visible, count: mp.positions.length, finite: mp.positions.every(Number.isFinite), bounds: mp.bounds, skin_ms: mp.skin_ms },
      view,
      blouseView: view.parts.find(p => p.id === 'cc0_elegant_blouse'),
      bodyMask: ev.body_mask,
      bodyCount: ev.positions.length,
      bodyTopology: ev.modular_parts.length,
      hiddenMinZ,
    };
  });
  check('equipping CC0 blouse fits real MHCLO garment, transfers weights, loads texture and hides covered body',
    f1Equipped.statePart && f1Equipped.statePart.version === 1 && f1Equipped.statePart.visible === true &&
    f1Equipped.topology === initial.topology_sha256 &&
    f1Equipped.bodyCount === 19158 * 3 &&
    f1Equipped.mp.visible && f1Equipped.mp.count === 2026 * 3 && f1Equipped.mp.finite &&
    Math.abs(f1Equipped.mp.bounds.min[2] - 0.864542) < 2e-3 &&
    Math.abs(f1Equipped.mp.bounds.max[2] - 1.366687) < 2e-3 &&
    f1Equipped.blouseView.visible && f1Equipped.blouseView.textureLoaded &&
    f1Equipped.blouseView.tint === '#FFFFFF' &&
    f1Equipped.blouseView.bounds &&
    Math.abs(f1Equipped.blouseView.bounds.min[0] - (-0.4420197)) < 1e-3 &&
    Math.abs(f1Equipped.blouseView.bounds.max[0] - 0.4401955) < 1e-3 &&
    Math.abs(f1Equipped.blouseView.bounds.min[1] - 0.8645416) < 1e-3 &&
    Math.abs(f1Equipped.blouseView.bounds.max[1] - 1.3666865) < 1e-3 &&
    Math.abs(f1Equipped.blouseView.bounds.min[2] - (-0.0870005)) < 1e-3 &&
    Math.abs(f1Equipped.blouseView.bounds.max[2] - 0.1919775) < 1e-3 &&
    Math.abs(f1Equipped.blouseView.samplePosition[1] - 1.3167226) < 1e-3 &&
    f1Equipped.view.bodyMaskedTriangles === 4016 &&
    f1Equipped.view.bodyIndexTriangles === 27596 - 4016 &&
    f1Equipped.bodyMask.apply === true && f1Equipped.bodyMask.masked_triangle_count === 4016 &&
    f1Equipped.view.diagnostics.includes('cc0_elegant_blouse [equipped]') &&
    f1Equipped.view.diagnostics.includes('mask 4016/27596') &&
    f1Equipped.hiddenMinZ > f1Equipped.mp.bounds.min[2] + 0.01,
    JSON.stringify({ mp: f1Equipped.mp, mask: f1Equipped.view.bodyMaskedTriangles, hiddenMinZ: f1Equipped.hiddenMinZ, view: f1Equipped.blouseView }));
  await page.screenshot({ path: path.join(REVIEW, 'f1_blouse_equipped.png') });
  fs.copyFileSync(path.join(REVIEW, 'f1_blouse_equipped.png'), path.join(PREVIEW, 'f1_blouse_equipped.png'));

  // Tint and wireframe, mask toggle, overlay.
  await page.locator(blouseTint).evaluate((el) => {
    el.value = '#aabbcc';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await waitIdle(page);
  await page.check(blouseWire);
  await waitIdle(page);
  const f1Style = await page.evaluate(() => {
    const v = window.characterStudio.getPartViewState();
    const st = window.characterStudio.getState();
    return { part: v.parts.find(p => p.id === 'cc0_elegant_blouse'), statePart: st.parts['cc0_elegant_blouse'] };
  });
  check('blouse tint and wireframe controls update state and material',
    f1Style.part.tint === '#AABBCC' && f1Style.part.wireframe === true &&
    f1Style.statePart.tint === '#AABBCC' && f1Style.statePart.wireframe === true,
    JSON.stringify(f1Style));
  await page.uncheck(blouseWire);
  await page.locator(blouseTint).evaluate((el) => {
    el.value = '#ffffff';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await waitIdle(page);
  const neutralSample = f1Equipped.blouseView.samplePosition;

  await page.uncheck(blouseMask);
  await waitIdle(page);
  const f1MaskOff = await page.evaluate(() => {
    const view = window.characterStudio.getPartViewState();
    const ev = window.characterStudio.getLastEvaluation();
    return {
      view,
      ev,
      blouseView: view.parts.find(p => p.id === 'cc0_elegant_blouse'),
      blouseEval: ev.modular_parts.find(p => p.id === 'cc0_elegant_blouse'),
    };
  });
  check('blouse body-mask toggle restores full body and keeps fit diagnostics working',
    f1MaskOff.view.bodyMaskedTriangles === 0 &&
    f1MaskOff.view.bodyIndexTriangles === 27596 &&
    f1MaskOff.blouseView.visible === true &&
    f1MaskOff.ev.body_mask.apply === false &&
    f1MaskOff.ev.body_mask.masked_triangle_count === 0 &&
    f1MaskOff.blouseEval.visible === true &&
    f1MaskOff.view.diagnostics.includes('mask apply=false'),
    JSON.stringify(f1MaskOff.view));
  await page.check(blouseMask);
  await waitIdle(page);
  await page.check('#part-mask-overlay');
  await page.waitForTimeout(200);
  const f1Overlay = await page.evaluate(() => window.characterStudio.getPartViewState());
  check('mask coverage diagnostic overlay toggles with hidden body triangles',
    f1Overlay.maskOverlayVisible === true && f1Overlay.bodyMaskedTriangles === 4016,
    JSON.stringify(f1Overlay));
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');
  await page.waitForTimeout(200);
  await page.screenshot({ path: path.join(REVIEW, 'f1_blouse_mask_overlay.png') });
  fs.copyFileSync(path.join(REVIEW, 'f1_blouse_mask_overlay.png'), path.join(PREVIEW, 'f1_blouse_mask_overlay.png'));
  await page.uncheck('#part-mask-overlay');

  // Rig pose deformation: shoulder lift / elbow bend / crouch / walk.
  await page.evaluate(() => window.characterStudio.applyRigPreset('shoulder_lift_L'));
  await waitIdle(page);
  const f1Pose = await page.evaluate((neutral) => {
    const v = window.characterStudio.getPartViewState();
    const ev = window.characterStudio.getLastEvaluation();
    const mp = ev.modular_parts.find(p => p.id === 'cc0_elegant_blouse');
    let moved = 0;
    for (let i = 0; i < mp.positions.length; i++) moved = Math.max(moved, Math.abs(mp.positions[i] - neutral[i]));
    return { part: v.parts.find(p => p.id === 'cc0_elegant_blouse'), finite: mp.positions.every(Number.isFinite), rigJoints: ev.rig?.joints?.length, mask: v.bodyMaskedTriangles, moved };
  }, f1NeutralPartPositions);
  const moved = f1Pose.moved;
  check('fitted blouse deforms with shoulder pose and preserves single skeleton',
    f1Pose.finite && f1Pose.rigJoints === 66 && f1Pose.mask === 4016 && moved > 0.02,
    JSON.stringify({ moved, part: f1Pose.part }));
  await page.click('[data-view="front"]');
  await page.click('#frame-body');
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(REVIEW, 'f1_blouse_shoulder_pose.png') });
  fs.copyFileSync(path.join(REVIEW, 'f1_blouse_shoulder_pose.png'), path.join(PREVIEW, 'f1_blouse_shoulder_pose.png'));
  await page.evaluate(() => window.characterStudio.resetRigPose());
  await waitIdle(page);

  // Body shape/race previews keep the same part fitted separately per anatomy.
  await page.click('#anim-body-presets button[data-anim-body-preset="tall_slender"]');
  await waitIdle(page);
  const f1Tall = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const ev = window.characterStudio.getLastEvaluation();
    const mp = ev.modular_parts.find(p => p.id === 'cc0_elegant_blouse');
    return {
      height: st.macro.height, partState: st.parts['cc0_elegant_blouse'],
      finite: mp.positions.every(Number.isFinite), zmin: mp.bounds.min[2], zmax: mp.bounds.max[2],
      mask: ev.body_mask.masked_triangle_count,
      view: window.characterStudio.getPartViewState().parts.find(p => p.id === 'cc0_elegant_blouse').visible,
    };
  });
  check('blouse refits to tall/slender body and remains equipped through body preview',
    f1Tall.height === 1 && f1Tall.partState && f1Tall.partState.visible === true &&
    f1Tall.finite && f1Tall.view === true && f1Tall.mask === 4016 &&
    f1Tall.zmin > 1.2 && f1Tall.zmax > 1.85 && (f1Tall.zmax - f1Tall.zmin) > 0.7,
    JSON.stringify(f1Tall));
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(REVIEW, 'f1_blouse_tall_slender.png') });
  fs.copyFileSync(path.join(REVIEW, 'f1_blouse_tall_slender.png'), path.join(PREVIEW, 'f1_blouse_tall_slender.png'));

  // Dark elf appearance preset resets parts; equip again for the dark elf check.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('dark_elf_female', false));
  await waitIdle(page);
  const f1PresetReset = await page.evaluate(() => window.characterStudio.getPartViewState());
  await page.check(blouseEquip);
  await waitIdle(page);
  const f1Elf = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const ev = window.characterStudio.getLastEvaluation();
    return {
      preset: st.preset, skin: st.materials.skin_srgb,
      partVisible: window.characterStudio.getPartViewState().parts.find(p => p.id === 'cc0_elegant_blouse').visible,
      finite: ev.modular_parts.find(p => p.id === 'cc0_elegant_blouse').positions.every(Number.isFinite),
      topology: st.topology_sha256, mask: ev.body_mask.masked_triangle_count,
      rigJoints: ev.rig?.joints?.length,
    };
  });
  check('blouse fits and previews on dark elf female with preserved body topology',
    f1PresetReset.parts.every(p => p.visible === false) && f1PresetReset.bodyMaskedTriangles === 0 &&
    f1Elf.skin === '#566478' && f1Elf.partVisible === true &&
    f1Elf.finite && f1Elf.topology === initial.topology_sha256 &&
    f1Elf.mask === 4016,
    JSON.stringify(f1Elf));
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(REVIEW, 'f1_blouse_dark_elf.png') });
  fs.copyFileSync(path.join(REVIEW, 'f1_blouse_dark_elf.png'), path.join(PREVIEW, 'f1_blouse_dark_elf.png'));

  // Walk playback with local display-rate skinning of body + part.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.check(blouseEquip);
  await waitIdle(page);
  await page.evaluate(() => window.characterStudio.setAnimationTime(0.25));
  await waitIdle(page);
  await page.waitForFunction(() => {
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'cc0_elegant_blouse');
    return p && p.textureLoaded;
  }, null, { timeout: 20000 });
  await page.click('#anim-play-btn');
  await page.waitForTimeout(450);
  const f1WalkParity = await page.evaluate(async (neutral) => {
    const local = window.characterStudio.getLastEvaluation();
    const localPart = local.modular_parts.find(p => p.id === 'cc0_elegant_blouse');
    const localPos = Array.from(localPart.positions);
    const localNrm = Array.from(localPart.normals);
    const st = window.characterStudio.getState();
    const view = window.characterStudio.getPartViewState();
    let walkMoved = 0;
    for (let i = 0; i < localPos.length; i++) walkMoved = Math.max(walkMoved, Math.abs(localPos[i] - neutral[i]));
    const res = await fetch('/api/evaluate', {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ revision: 99995, state: st }),
    });
    const rust = await res.json();
    const rustPart = rust.modular_parts.find(p => p.id === 'cc0_elegant_blouse');
    let maxPos = 0, maxNrm = 0;
    for (let i = 0; i < localPos.length; i++) {
      maxPos = Math.max(maxPos, Math.abs(localPos[i] - rustPart.positions[i]));
      maxNrm = Math.max(maxNrm, Math.abs(localNrm[i] - rustPart.normals[i]));
    }
    const blouseView = view.parts.find(p => p.id === 'cc0_elegant_blouse');
    return {
      playing: window.characterStudio.getAnimationState().playing,
      partVisible: blouseView.visible, finite: localPos.every(Number.isFinite),
      maxPos, maxNrm, maskRust: rust.body_mask.masked_triangle_count, walkMoved,
      viewBounds: blouseView.bounds,
    };
  }, f1NeutralPartPositions);
  const walkMoved = f1WalkParity.walkMoved;
  check('walk playback skins fitted blouse locally with parity to Rust evaluation',
    f1WalkParity.playing === true && f1WalkParity.partVisible === true &&
    f1WalkParity.finite && f1WalkParity.maxPos < 1e-4 && f1WalkParity.maxNrm < 1e-4 &&
    f1WalkParity.maskRust === 4016 && walkMoved > 0.02 &&
    f1WalkParity.viewBounds && f1WalkParity.viewBounds.min[1] > 0.7 &&
    f1WalkParity.viewBounds.max[1] > 1.2,
    JSON.stringify({ playing: f1WalkParity.playing, maxPos: f1WalkParity.maxPos, maxNrm: f1WalkParity.maxNrm, mask: f1WalkParity.maskRust, walkMoved }));
  await page.click('#anim-stop-btn');
  await waitIdle(page);
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(REVIEW, 'f1_blouse_walk.png') });
  fs.copyFileSync(path.join(REVIEW, 'f1_blouse_walk.png'), path.join(PREVIEW, 'f1_blouse_walk.png'));

  // Save/load persists part configuration; reset/unequip restores body.
  await page.locator(blouseTint).evaluate((el) => {
    el.value = '#cc8844';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await waitIdle(page);
  const f1Saved = await page.evaluate(() => window.characterStudio.getState());
  await page.click('#parts-reset-btn');
  await waitIdle(page);
  const f1Reset = await page.evaluate(() => ({
    stateParts: window.characterStudio.getState().parts,
    view: window.characterStudio.getPartViewState(),
  }));
  check('unequip restores full body and clears modular part state',
    !f1Reset.stateParts['cc0_elegant_blouse'] &&
    f1Reset.view.parts.every(p => p.visible === false) &&
    f1Reset.view.bodyMaskedTriangles === 0 && f1Reset.view.bodyIndexTriangles === 27596 &&
    f1Reset.view.diagnostics.includes('[unequipped]'),
    JSON.stringify(f1Reset.view));
  const f1LoadPath = path.join(REVIEW, 'f1_blouse_saved_state.json');
  fs.writeFileSync(f1LoadPath, JSON.stringify(f1Saved));
  await page.locator('#load-file-input').setInputFiles(f1LoadPath);
  await waitIdle(page);
  await page.waitForFunction(() => {
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'cc0_elegant_blouse');
    return p && p.visible === true;
  }, null, { timeout: 15000 });
  const f1Loaded = await page.evaluate(() => {
    const view = window.characterStudio.getPartViewState();
    return {
      part: window.characterStudio.getState().parts['cc0_elegant_blouse'],
      view,
      blouseView: view.parts.find(p => p.id === 'cc0_elegant_blouse'),
    };
  });
  check('save/load round-trips fitted blouse configuration and mask',
    f1Loaded.part && f1Loaded.part.visible === true && f1Loaded.part.tint === '#CC8844' &&
    f1Loaded.part.apply_body_mask === true && f1Loaded.blouseView.visible === true &&
    f1Loaded.blouseView.tint === '#CC8844' && f1Loaded.view.bodyMaskedTriangles === 4016,
    JSON.stringify({ part: f1Loaded.part, view: f1Loaded.blouseView }));
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');
  await page.waitForTimeout(200);
  await page.screenshot({ path: path.join(REVIEW, 'f1_blouse_loaded_saved.png') });
  fs.copyFileSync(path.join(REVIEW, 'f1_blouse_loaded_saved.png'), path.join(PREVIEW, 'f1_blouse_loaded_saved.png'));

  // GLB download while the fitted blouse is equipped: separate skinned garment
  // mesh sharing the single skeleton + masked body triangles + tinted material.
  const [f1GlbDl] = await Promise.all([page.waitForEvent('download'), page.click('#export-glb-btn')]);
  const f1GlbPath = path.join(REVIEW, 'f1_blouse.glb');
  await f1GlbDl.saveAs(f1GlbPath);
  const f1GlbBuf = fs.readFileSync(f1GlbPath);
  const f1Glb = parseGlbJson(f1GlbBuf);
  const f1PartNode = f1Glb.json.nodes.find(n => n.name === 'Part:cc0_elegant_blouse');
  const f1BodyNode = f1Glb.json.nodes.find(n => n.name === 'CharacterMesh');
  const f1PartMat = f1Glb.json.materials.find(m => m.name === 'part_cc0_elegant_blouse');
  const f1GlbCheck = page.evaluate(() => window.characterStudio.getPartViewState());
  check('equipped blouse GLB download has separate skinned garment mesh sharing 66-joint skeleton, masked body and tint',
    f1GlbDl.suggestedFilename().endsWith('.glb') && f1GlbBuf.length > 1000000 &&
    f1Glb.json.skins.length === 1 && f1Glb.json.skins[0].joints.length === 66 &&
    f1Glb.json.meshes.length === 2 && f1Glb.json.materials.length === 5 &&
    f1Glb.json.nodes.length === 68 && f1PartNode && f1PartNode.skin === 0 && f1PartNode.mesh === 1 &&
    f1PartNode.extras.part_id === 'cc0_elegant_blouse' && f1PartNode.extras.license === 'CC0' &&
    f1PartNode.extras.apply_body_mask === true &&
    f1BodyNode && f1BodyNode.extras.body_mask_applied === true &&
    f1BodyNode.extras.masked_body_triangles === 4016 &&
    f1PartMat && f1PartMat.pbrMetallicRoughness.baseColorFactor[0] >
      f1PartMat.pbrMetallicRoughness.baseColorFactor[2] &&
    f1Glb.json.meshes[1].primitives.length === 1 &&
    f1Glb.json.meshes[1].primitives[0].attributes.JOINTS_0 !== undefined &&
    f1Glb.json.meshes[1].primitives[0].attributes.WEIGHTS_0 !== undefined,
    JSON.stringify({ bytes: f1GlbBuf.length, nodes: f1Glb.json.nodes.length, materials: f1Glb.json.materials.length, partNode: f1PartNode && f1PartNode.extras }));
  await f1GlbCheck;

  // Restore clean baseline for final diagnostics/performance checks.
  await page.click('#parts-reset-btn');
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.locator('#anim-timeline').evaluate((el) => {
    el.value = '0';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await waitIdle(page);
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');

  // ---------- Generated-asset harvesting pilot: fitted donor hairstyle + independent colour ----------
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  const hairInit = await page.evaluate(() => ({
    parts: window.characterStudio.getParts(),
    view: window.characterStudio.getPartViewState(),
  }));
  const hairAsset = hairInit.parts.parts.find(p => p.part_id === 'harvested_platinum_bob');
  check('harvested generated-donor hairstyle loads as experimental hair part with canonical topology fingerprint and rigid Head binding',
    hairAsset && hairAsset.category === 'hair' && hairAsset.slots.length === 1 && hairAsset.slots[0] === 'hair' &&
    hairAsset.commercial_status === 'experimental' && hairAsset.license === 'LOCAL-EVALUATION-ONLY' &&
    hairAsset.asset_pack === 'hm08-mpfb2.0.18-8e761e6624b8' &&
    hairAsset.topology_sha256 === initial.topology_sha256 &&
    hairAsset.rigid_joint === 'mixamorig:Head' &&
    hairAsset.mesh.vertex_count === 11007 && hairAsset.mesh.triangle_count === 9000 &&
    hairAsset.fit.mapping_count === 11007 && hairAsset.fit.direct_bindings === 11007 &&
    hairAsset.weight_diagnostics.weighted_vertices === 11007 &&
    hairAsset.weight_diagnostics.unweighted_vertices === 0 &&
    hairAsset.weight_diagnostics.max_influences === 1 &&
    hairAsset.mask.masked_triangle_count === 0 &&
    hairAsset.material.textures.diffuse && hairAsset.material.double_sided === true &&
    hairInit.view.parts.find(p => p.id === 'harvested_platinum_bob').visible === false,
    JSON.stringify({ asset: hairAsset && hairAsset.part_id, weights: hairAsset && hairAsset.weight_diagnostics, slots: hairAsset && hairAsset.slots }));

  const hairEquip = '#modular-part-harvested_platinum_bob-equip';
  const hairTint = '#modular-part-harvested_platinum_bob-tint';
  const hairHue = '#modular-part-harvested_platinum_bob-hue';
  const hairSat = '#modular-part-harvested_platinum_bob-sat';
  const hairBright = '#modular-part-harvested_platinum_bob-bright';
  await page.check(hairEquip);
  await waitIdle(page);
  await page.waitForFunction(() => {
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'harvested_platinum_bob');
    return p && p.visible && p.textureLoaded;
  }, null, { timeout: 20000 });
  const hairHuman = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const ev = window.characterStudio.getLastEvaluation();
    const view = window.characterStudio.getPartViewState();
    const p = view.parts.find(x => x.id === 'harvested_platinum_bob');
    const pe = ev.modular_parts.find(x => x.id === 'harvested_platinum_bob');
    return {
      topology: st.topology_sha256, bodyCount: ev.positions.length,
      finite: pe.positions.every(Number.isFinite) && pe.normals.every(Number.isFinite),
      bounds: pe.bounds, view: p, bodyMask: ev.body_mask,
      diag: view.diagnostics,
    };
  });
  check('harvested hairstyle fits canonical human female scalp, follows rigid Head binding and preserves body identity',
    hairHuman.topology === initial.topology_sha256 && hairHuman.bodyCount === 19158 * 3 &&
    hairHuman.finite && hairHuman.view.visible && hairHuman.view.textureLoaded &&
    Math.abs(hairHuman.bounds.min[2] - 1.36995) < 0.01 &&
    Math.abs(hairHuman.bounds.max[2] - 1.63) < 0.01 &&
    Math.abs(hairHuman.bounds.min[0] - (-0.1025)) < 0.005 &&
    Math.abs(hairHuman.bounds.max[0] - 0.1025) < 0.005 &&
    hairHuman.bodyMask.masked_triangle_count === 0 &&
    hairHuman.diag.includes('harvested_platinum_bob [equipped]') &&
    hairHuman.diag.includes('rigid mixamorig:Head') &&
    hairHuman.diag.includes('experimental'),
    JSON.stringify({ bounds: hairHuman.bounds, view: hairHuman.view }));
  await page.click('[data-view="front"]');
  await page.click('#frame-face');
  await page.waitForTimeout(350);
  await page.screenshot({ path: path.join(REVIEW, 'hair_pilot_human_female.png') });
  fs.copyFileSync(path.join(REVIEW, 'hair_pilot_human_female.png'), path.join(PREVIEW, 'hair_pilot_human_female.png'));

  // Independent hair colour: absolute sRGB tint from black to white + H/S/V sliders.
  const hairColors = [
    ['black', '#151311'],
    ['brown', '#5A3A22'],
    ['red', '#8E3B24'],
    ['blonde', '#D9C48A'],
    ['silver', '#C8CDD2'],
    ['white', '#F2F0EA'],
  ];
  const hairColorResults = [];
  for (const [name, hex] of hairColors) {
    await page.locator(hairHue).evaluate((el) => { el.value = '0'; el.dispatchEvent(new Event('input', { bubbles: true })); });
    await page.locator(hairSat).evaluate((el) => { el.value = '1'; el.dispatchEvent(new Event('input', { bubbles: true })); });
    await page.locator(hairBright).evaluate((el) => { el.value = '1'; el.dispatchEvent(new Event('input', { bubbles: true })); });
    await page.locator(hairTint).evaluate((el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); }, hex);
    await waitIdle(page);
    const got = await page.evaluate(() => {
      const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'harvested_platinum_bob');
      return { tint: p.tint, baseTint: p.baseTint, hue: p.hueShift, sat: p.saturation, bright: p.brightness };
    });
    hairColorResults.push({ name, hex, got });
  }
  check('harvested hairstyle supports independent absolute hair colour variants (black/brown/red/blonde/silver/white)',
    hairColorResults.every(r => r.got.tint === r.hex && r.got.baseTint === r.hex && r.got.hue === 0 && r.got.sat === 1 && r.got.bright === 1),
    JSON.stringify(hairColorResults));
  await page.locator(hairTint).evaluate((el) => { el.value = '#D9C48A'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await waitIdle(page);
  await page.click('[data-view="threeq"]');
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(REVIEW, 'hair_pilot_blonde.png') });
  fs.copyFileSync(path.join(REVIEW, 'hair_pilot_blonde.png'), path.join(PREVIEW, 'hair_pilot_blonde.png'));
  // HSV slider check: hue shift + saturation/brightness affect effective material colour.
  await page.locator(hairHue).evaluate((el) => { el.value = '90'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator(hairSat).evaluate((el) => { el.value = '1.2'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator(hairBright).evaluate((el) => { el.value = '0.8'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await waitIdle(page);
  const hairHsv = await page.evaluate(() => {
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'harvested_platinum_bob');
    return { state: window.characterStudio.getState().parts['harvested_platinum_bob'], view: p };
  });
  check('hair hue/saturation/brightness controls update persisted state and effective material colour',
    hairHsv.state.hue_shift === 90 && hairHsv.state.saturation === 1.2 && hairHsv.state.brightness === 0.8 &&
    hairHsv.view.hueShift === 90 && hairHsv.view.saturation === 1.2 && hairHsv.view.brightness === 0.8 &&
    hairHsv.view.baseTint === '#D9C48A' && hairHsv.view.tint !== '#D9C48A',
    JSON.stringify(hairHsv));

  // Rig head turn + walk playback local skinning parity for rigid hair.
  const hairNeutralPos = await page.evaluate(() => Array.from(window.characterStudio.getLastEvaluation().modular_parts.find(p => p.id === 'harvested_platinum_bob').positions));
  await page.evaluate(() => window.characterStudio.applyRigPreset('head_turn'));
  await waitIdle(page);
  const hairPose = await page.evaluate((neutral) => {
    const ev = window.characterStudio.getLastEvaluation();
    const pe = ev.modular_parts.find(p => p.id === 'harvested_platinum_bob');
    let moved = 0;
    for (let i = 0; i < pe.positions.length; i++) moved = Math.max(moved, Math.abs(pe.positions[i] - neutral[i]));
    const weight = window.characterStudio.getParts().parts.find(p => p.part_id === 'harvested_platinum_bob').weight_diagnostics.max_influences;
    return { moved, finite: pe.positions.every(Number.isFinite), joints: ev.rig?.joints?.length, weight };
  }, hairNeutralPos);
  check('harvested bob follows head-turn pose with rigid single-influence Head binding and finite geometry',
    hairPose.finite && hairPose.joints === 66 && hairPose.moved > 0.03 && hairPose.weight === 1,
    JSON.stringify(hairPose));
  await page.evaluate(() => window.characterStudio.resetRigPose());
  await waitIdle(page);
  await page.evaluate(() => window.characterStudio.setAnimationTime(0.25));
  await waitIdle(page);
  await page.click('#anim-play-btn');
  await page.waitForTimeout(400);
  const hairWalk = await page.evaluate(async () => {
    const local = window.characterStudio.getLastEvaluation().modular_parts.find(p => p.id === 'harvested_platinum_bob');
    const localPos = Array.from(local.positions), localNrm = Array.from(local.normals);
    const st = window.characterStudio.getState();
    const res = await fetch('/api/evaluate', {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ revision: 99996, state: st }),
    });
    const rust = await res.json();
    const rp = rust.modular_parts.find(p => p.id === 'harvested_platinum_bob');
    let maxPos = 0, maxNrm = 0;
    for (let i = 0; i < localPos.length; i++) {
      maxPos = Math.max(maxPos, Math.abs(localPos[i] - rp.positions[i]));
      maxNrm = Math.max(maxNrm, Math.abs(localNrm[i] - rp.normals[i]));
    }
    return { maxPos, maxNrm, playing: window.characterStudio.getAnimationState().playing, finite: localPos.every(Number.isFinite) };
  });
  check('walk playback skins rigid harvested hair locally with parity to Rust evaluation',
    hairWalk.playing && hairWalk.finite && hairWalk.maxPos < 1e-4 && hairWalk.maxNrm < 1e-4,
    JSON.stringify(hairWalk));
  await page.click('#anim-stop-btn');
  await waitIdle(page);
  await page.locator('#anim-timeline').evaluate((el) => { el.value = '0'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await waitIdle(page);

  // Dark elf human compatibility + independent skin/hair controls.
  await page.evaluate(() => window.characterStudio.applyPresetDirect('dark_elf_female', false));
  await waitIdle(page);
  await page.check(hairEquip);
  await waitIdle(page);
  await page.waitForFunction(() => {
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'harvested_platinum_bob');
    return p && p.visible && p.textureLoaded;
  }, null, { timeout: 20000 });
  const hairElf = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const ev = window.characterStudio.getLastEvaluation();
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'harvested_platinum_bob');
    return {
      preset: st.preset, skin: st.materials.skin_srgb, visible: p.visible, finite: p.finite,
      topology: st.topology_sha256, bounds: p.bounds, ears: st.detail['custom/elf-ear-point:left'],
      bodyMasked: ev.body_mask.masked_triangle_count, diag: window.characterStudio.getPartViewState().diagnostics,
    };
  });
  check('harvested hairstyle fits and previews on dark elf female with independent hair/skin materials',
    hairElf.skin === '#566478' && hairElf.visible && hairElf.finite &&
    hairElf.topology === initial.topology_sha256 && hairElf.ears === 1 &&
    hairElf.bodyMasked === 0 && hairElf.bounds.max[1] > 1.5 &&
    hairElf.diag.includes('harvested_platinum_bob [equipped]'),
    JSON.stringify(hairElf));
  await page.click('[data-view="threeq"]');
  await page.click('#frame-face');
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(REVIEW, 'hair_pilot_dark_elf.png') });
  fs.copyFileSync(path.join(REVIEW, 'hair_pilot_dark_elf.png'), path.join(PREVIEW, 'hair_pilot_dark_elf.png'));

  // Save/load + GLB export for hair part.
  await page.locator(hairTint).evaluate((el) => { el.value = '#8E3B24'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await waitIdle(page);
  const hairSaved = await page.evaluate(() => window.characterStudio.getState());
  await page.click('#parts-reset-btn');
  await waitIdle(page);
  const hairSavePath = path.join(REVIEW, 'hair_pilot_saved_state.json');
  fs.writeFileSync(hairSavePath, JSON.stringify(hairSaved));
  await page.locator('#load-file-input').setInputFiles(hairSavePath);
  await waitIdle(page);
  await page.waitForFunction(() => {
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'harvested_platinum_bob');
    return p && p.visible === true;
  }, null, { timeout: 15000 });
  const hairLoaded = await page.evaluate(() => {
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'harvested_platinum_bob');
    return { part: window.characterStudio.getState().parts['harvested_platinum_bob'], view: p };
  });
  check('save/load round-trips harvested hair configuration including experimental status and colour',
    hairLoaded.part && hairLoaded.part.visible === true && hairLoaded.part.tint === '#8E3B24' &&
    hairLoaded.view.visible && hairLoaded.view.textureLoaded &&
    hairLoaded.view.commercialStatus === 'experimental' && hairLoaded.view.rigidJoint === 'mixamorig:Head',
    JSON.stringify({ part: hairLoaded.part, view: hairLoaded.view }));
  const [hairGlbDl] = await Promise.all([page.waitForEvent('download'), page.click('#export-glb-btn')]);
  const hairGlbPath = path.join(REVIEW, 'hair_pilot.glb');
  await hairGlbDl.saveAs(hairGlbPath);
  const hairGlbBuf = fs.readFileSync(hairGlbPath);
  const hairGlb = parseGlbJson(hairGlbBuf);
  const hairPartNode = hairGlb.json.nodes.find(n => n.name === 'Part:harvested_platinum_bob');
  const hairPartMat = hairGlb.json.materials.find(m => m.name === 'part_harvested_platinum_bob');
  check('equipped harvested hair GLB export has separate skinned Head-bound mesh, embedded diffuse texture and tinted material',
    hairGlbDl.suggestedFilename().endsWith('.glb') && hairGlbBuf.length > 1000000 &&
    hairGlb.json.skins.length === 1 && hairGlb.json.skins[0].joints.length === 66 &&
    hairGlb.json.meshes.length === 2 && hairGlb.json.materials.length === 5 &&
    hairPartNode && hairPartNode.skin === 0 && hairPartNode.mesh === 1 &&
    hairPartNode.extras.part_id === 'harvested_platinum_bob' &&
    hairPartNode.extras.license === 'LOCAL-EVALUATION-ONLY' &&
    hairPartMat && hairPartMat.pbrMetallicRoughness.baseColorTexture &&
    hairPartMat.pbrMetallicRoughness.baseColorFactor[0] > hairPartMat.pbrMetallicRoughness.baseColorFactor[1] &&
    hairGlb.json.images && hairGlb.json.images.length === 1 && hairGlb.json.textures.length === 1 &&
    hairGlb.json.meshes[1].primitives.length === 1 &&
    hairGlb.json.meshes[1].primitives[0].attributes.JOINTS_0 !== undefined &&
    hairGlb.json.meshes[1].primitives[0].attributes.WEIGHTS_0 !== undefined,
    JSON.stringify({ bytes: hairGlbBuf.length, nodes: hairGlb.json.nodes.length, materials: hairGlb.json.materials.length, images: hairGlb.json.images && hairGlb.json.images.length, partNode: hairPartNode && hairPartNode.extras }));
  await page.click('#parts-reset-btn');
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');

  // ---------- Gemini four-view image-to-3D-to-hair pilot (flaw-isolation experiment) ----------
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  const geminiInit = await page.evaluate(() => window.characterStudio.getParts());
  const geminiAsset = geminiInit.parts.find(p => p.part_id === 'harvested_gemini_bob');
  check('Gemini four-view harvested bob loads as welded experimental hair part with tuned classification and rigid Head binding',
    geminiAsset && geminiAsset.category === 'hair' && geminiAsset.slots[0] === 'hair' &&
    geminiAsset.commercial_status === 'experimental' && geminiAsset.license === 'LOCAL-EVALUATION-ONLY' &&
    geminiAsset.topology_sha256 === initial.topology_sha256 &&
    geminiAsset.rigid_joint === 'mixamorig:Head' &&
    geminiAsset.mesh.vertex_count === 5046 && geminiAsset.mesh.triangle_count === 9000 &&
    geminiAsset.mesh.render_vertex_count === 10508 &&
    geminiAsset.fit.mapping_count === 5046 && geminiAsset.fit.direct_bindings === 5046 &&
    geminiAsset.weight_diagnostics.weighted_vertices === 5046 &&
    geminiAsset.weight_diagnostics.unweighted_vertices === 0 &&
    geminiAsset.weight_diagnostics.max_influences === 1 &&
    geminiAsset.mask.masked_triangle_count === 0 &&
    geminiAsset.material.textures.diffuse && geminiAsset.material.double_sided === true,
    JSON.stringify({ asset: geminiAsset && geminiAsset.part_id, mesh: geminiAsset && geminiAsset.mesh && { v: geminiAsset.mesh.vertex_count, r: geminiAsset.mesh.render_vertex_count } }));
  const geminiEquip = '#modular-part-harvested_gemini_bob-equip';
  await page.check(geminiEquip);
  await waitIdle(page);
  await page.waitForFunction(() => {
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'harvested_gemini_bob');
    return p && p.visible && p.textureLoaded;
  }, null, { timeout: 20000 });
  const geminiHuman = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const ev = window.characterStudio.getLastEvaluation();
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'harvested_gemini_bob');
    const pe = ev.modular_parts.find(x => x.id === 'harvested_gemini_bob');
    return {
      topology: st.topology_sha256, finite: pe.positions.every(Number.isFinite),
      bounds: pe.bounds, view: p, mask: ev.body_mask.masked_triangle_count,
      bodyCount: ev.positions.length,
    };
  });
  check('Gemini harvested bob fits canonical human female scalp with welded 5046-vert shell and unchanged body identity',
    geminiHuman.topology === initial.topology_sha256 && geminiHuman.bodyCount === 19158 * 3 &&
    geminiHuman.finite && geminiHuman.view.visible && geminiHuman.view.textureLoaded &&
    Math.abs(geminiHuman.bounds.min[0] - (-0.1025)) < 0.005 &&
    Math.abs(geminiHuman.bounds.max[0] - 0.1025) < 0.005 &&
    Math.abs(geminiHuman.bounds.min[2] - 1.40497) < 0.005 &&
    Math.abs(geminiHuman.bounds.max[2] - 1.63) < 0.01 &&
    geminiHuman.mask === 0,
    JSON.stringify({ bounds: geminiHuman.bounds, view: geminiHuman.view }));
  await page.click('[data-view="front"]');
  await page.click('#frame-face');
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(REVIEW, 'hair_gemini_human.png') });
  fs.copyFileSync(path.join(REVIEW, 'hair_gemini_human.png'), path.join(PREVIEW, 'hair_gemini_human.png'));
  await page.evaluate(() => window.characterStudio.applyPresetDirect('dark_elf_female', false));
  await waitIdle(page);
  await page.check(geminiEquip);
  await waitIdle(page);
  await page.waitForFunction(() => {
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'harvested_gemini_bob');
    return p && p.visible && p.textureLoaded;
  }, null, { timeout: 20000 });
  const geminiElf = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    const ev = window.characterStudio.getLastEvaluation();
    const p = window.characterStudio.getPartViewState().parts.find(x => x.id === 'harvested_gemini_bob');
    return { skin: st.materials.skin_srgb, ears: st.detail['custom/elf-ear-point:left'],
      topology: st.topology_sha256, finite: p.finite, visible: p.visible, bounds: p.bounds,
      bodyMasked: ev.body_mask.masked_triangle_count };
  });
  check('Gemini harvested bob fits dark elf female with pointed-ear head morph and unchanged canonical topology',
    geminiElf.skin === '#566478' && geminiElf.ears === 1 && geminiElf.visible &&
    geminiElf.finite && geminiElf.topology === initial.topology_sha256 &&
    geminiElf.bodyMasked === 0 && geminiElf.bounds.max[1] > 1.6,
    JSON.stringify(geminiElf));
  await page.click('[data-view="threeq"]');
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(REVIEW, 'hair_gemini_dark_elf.png') });
  fs.copyFileSync(path.join(REVIEW, 'hair_gemini_dark_elf.png'), path.join(PREVIEW, 'hair_gemini_dark_elf.png'));
  await page.click('#parts-reset-btn');
  await page.evaluate(() => window.characterStudio.applyPresetDirect('human_female', false));
  await waitIdle(page);
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');

  // WebGL unavailable diagnostic (block vendor script).
  const page3 = await browser.newPage({ viewport: { width: 1000, height: 700 } });
  await page3.route('**/vendor/three.min.js', route => route.abort());
  await page3.goto(BASE + '/', { waitUntil: 'load' });
  await page3.waitForTimeout(800);
  const webglError = await page3.locator('#webgl-error').textContent();
  check('WebGL unavailable diagnostic shown', webglError.includes('Three.js failed to load') || webglError.includes('WebGL unavailable'), webglError.slice(0, 120));
  await page3.close();

  // Performance measurement (browser -> localhost Rust evaluate round trips).
  const perf = await page.evaluate(async (catalogState) => {
    const state = JSON.parse(JSON.stringify(catalogState));
    state.name = 'Perf measure';
    state.detail = {
      'nose/nose-width1-decr-incr': 0.4,
      'nose/nose-scale-vert-decr-incr': -0.3,
      'eyes/eye-scale-decr-incr:left': 0.4,
      'eyes/eye-scale-decr-incr:right': 0.4,
      'custom/elf-ear-point:left': 0.8,
      'custom/elf-ear-point:right': 0.8,
    };
    state.materials.skin_srgb = '#566478';
    const rustMs = [], totalMs = [];
    for (let i = 0; i < 40; i++) {
      state.detail['nose/nose-width1-decr-incr'] = (i % 10) / 10;
      const t0 = performance.now();
      const res = await fetch('/api/evaluate', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ revision: i, state }) });
      const data = await res.json();
      const total = performance.now() - t0;
      if (!res.ok) throw new Error(JSON.stringify(data));
      rustMs.push(data.evaluation_ms);
      totalMs.push(total);
    }
    const pct = (arr, p) => { const s = [...arr].sort((a,b)=>a-b); return s[Math.floor((s.length - 1) * p)]; };
    return {
      rust_p50: pct(rustMs, 0.5), rust_p95: pct(rustMs, 0.95),
      total_p50: pct(totalMs, 0.5), total_p95: pct(totalMs, 0.95),
      active_targets: state.detail ? 4 + 6 : 0,
      samples: totalMs.length,
    };
  }, await page.evaluate(() => window.characterStudio.getCatalog().presets.find(p => p.id === 'dark_elf_female').state));
  results.metrics.performance = perf;
  check('evaluation performance targets', perf.rust_p95 <= 20 && perf.total_p95 <= 100, JSON.stringify(perf));
  const fpsText = await page.locator('#status-fps').textContent();
  results.metrics.headless_swiftshader_fps_text = fpsText;
  check('no console errors during full interaction', consoleErrors.length === 0, consoleErrors.join('; '));

  fs.writeFileSync(path.join(REVIEW, 'browser_verification.json'), JSON.stringify(results, null, 2) + '\n');
  console.log('ALL CHECKS PASSED', results.checks.length);
  await browser.close();
})().catch(async (err) => {
  console.error(err);
  try {
    fs.writeFileSync('/run/media/zach/Games/lantern-and-steel/art/lab/character-studio/out/review/browser_verification_failure.json', JSON.stringify({ error: String(err), checks: results.checks, metrics: results.metrics }, null, 2));
  } catch (_) {}
  process.exit(1);
});
