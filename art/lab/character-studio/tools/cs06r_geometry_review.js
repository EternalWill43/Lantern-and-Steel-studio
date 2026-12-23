// CS-06R stage 3: actual Geometry optimization panel workflow, viewport
// replacement, A/B, wireframe, animation, stale/error states and export parity.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url = process.env.CHARACTER_STUDIO_URL || 'http://127.0.0.1:8787';
const outDir = process.env.CS06R_GEOMETRY_OUT || 'art/lab/character-studio/out/cs06r/geometry_review';
const previewJson = process.env.CS06R_GEOMETRY_JSON || 'art/preview/character-studio/cs06r/geometry_browser_verification.json';
fs.mkdirSync(outDir, { recursive: true });
fs.mkdirSync(path.dirname(previewJson), { recursive: true });
const recipe = 'art/preview/character-studio/cs06r/dark_elf_corrected.json';
const recipeName = 'CS-06R corrected dark elf engineering proof';

async function waitIdle(page) {
  await page.evaluate(async () => {
    if (characterStudio.waitForIdle) await characterStudio.waitForIdle();
    if (characterStudio.waitForSimulationIdle) await characterStudio.waitForSimulationIdle(15000);
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  });
}
async function ensureLeft(page, collapsed) {
  const isCol = await page.evaluate(() => document.querySelector('#left-panel')?.classList.contains('collapsed'));
  if (!!isCol !== collapsed) {
    await page.click('#toggle-left');
    await page.waitForTimeout(240);
  }
}
async function ensureRight(page, collapsed) {
  const isCol = await page.evaluate(() => document.querySelector('#right-panel')?.classList.contains('collapsed'));
  if (!!isCol !== collapsed) {
    await page.click('#toggle-right');
    await page.waitForTimeout(240);
  }
}
async function main(browser) {
  const context = await browser.newContext({ viewport: { width: 1500, height: 1000 }, acceptDownloads: true });
  const page = await context.newPage();
  const errors = [];
  let allowSynthetic500 = false;
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error' && !allowSynthetic500) errors.push('CONSOLE: ' + m.text()); });
  await page.goto(url);
  await page.waitForFunction(() => window.characterStudio?.isReady());
  await page.setInputFiles('#load-file-input', recipe);
  await page.waitForFunction((name) => characterStudio.getState()?.name === name, recipeName, { timeout: 10000 });
  await waitIdle(page);
  const initial = await page.evaluate(() => ({
    geo: characterStudio.getGeometryState(),
    counts: document.querySelector('#geometry-counts')?.textContent || '',
    status: document.querySelector('#geometry-status')?.textContent || '',
    quality: document.querySelector('#geometry-quality')?.textContent || '',
  }));
  assert.equal(initial.geo.active, false);
  assert.equal(initial.geo.status, 'canonical');
  assert.match(initial.counts, /body 27596 body render tris/);
  assert.match(initial.counts, /Visible parts 6384 tris/);
  assert.match(initial.counts, /hair 768, clothing 3848, armor\/worn 704, weapon 232, shield 832/);
  assert.match(initial.counts, /Canonical visible submitted: 29964 tris/);
  assert.match(initial.counts, /4016 of 27596 source body tris masked/);
  assert.match(initial.counts, /Old HUD label "27,596 visible tris"/);
  await page.locator('#geometry-section').screenshot({ path: path.join(outDir, 'ui-panel-canonical.png') });
  await page.click('[data-view="threeq"]');
  await waitIdle(page);
  await ensureRight(page, true);
  await ensureLeft(page, true);
  await page.locator('#viewport').screenshot({ path: path.join(outDir, 'ui-canonical-viewport.png') });

  // Generate default constrained QEM 5000 candidate.
  await ensureLeft(page, false);
  const tGen = Date.now();
  await page.click('#geometry-generate-btn');
  const sawGenerating = await page.waitForFunction(() => characterStudio.getGeometryState().status === 'generating', { timeout: 3000 }).then(() => true).catch(() => false);
  const generatingLabel = await page.textContent('#geometry-progress-val');
  await page.evaluate(() => characterStudio.waitForGeometryIdle(20000));
  const genMs = Date.now() - tGen;
  let q5000 = await page.evaluate(() => ({
    geo: characterStudio.getGeometryState(),
    status: document.querySelector('#geometry-status')?.textContent || '',
    quality: document.querySelector('#geometry-quality')?.textContent || '',
    counts: document.querySelector('#geometry-counts')?.textContent || '',
    diagnostics: document.querySelector('#geometry-diagnostics')?.textContent || '',
    progress: document.querySelector('#geometry-progress-val')?.textContent || '',
    exportDisabled: document.querySelector('#geometry-export-btn')?.disabled,
    abDisabled: document.querySelector('#geometry-ab-btn')?.disabled,
    displayedBody: characterStudio.getDisplayedReducedPositions('body'),
  }));
  assert.equal(sawGenerating, true, 'generating state must be visible');
  assert.equal(q5000.geo.status, 'ready');
  assert.equal(q5000.geo.algorithm, 'qem');
  assert.equal(q5000.geo.tier, 5000);
  assert.equal(q5000.geo.reducedGroupVisible, true);
  assert.equal(q5000.geo.canonicalMeshVisible, false);
  assert.equal(q5000.geo.displayedTriangleCount, 6064);
  assert.equal(q5000.geo.meshes.length, 11);
  assert.equal(q5000.exportDisabled, false);
  assert.equal(q5000.abDisabled, false);
  assert.equal(q5000.displayedBody.length, q5000.geo.counts.reduced.body_render_vertices * 3);
  assert.ok(q5000.displayedBody.every(Number.isFinite));
  assert.equal(q5000.geo.counts.reduced.humanoid_triangles_excl_weapons, 5000);
  assert.equal(q5000.geo.counts.reduced.body_triangles, 2784);
  assert.equal(q5000.geo.counts.reduced.visible_submitted_triangles, 6064);
  assert.deepEqual(q5000.geo.counts.reduced.untouched_parts.slice().sort(), ['shield_proxy', 'sword_proxy']);
  assert.match(q5000.counts, /Selected derivative qem@5000: humanoid 5000 tris/);
  assert.match(q5000.quality, /nonmanifold edges 0/);
  assert.match(q5000.quality, /weights normalized yes/);
  assert.match(q5000.quality, /UV degenerate 466\/1768/);
  assert.match(q5000.status, /READY — REDUCED \(B\)/);
  await page.locator('#geometry-section').screenshot({ path: path.join(outDir, 'ui-panel-qem5000.png') });
  await ensureLeft(page, true);
  await page.locator('#viewport').screenshot({ path: path.join(outDir, 'ui-reduced-qem5000-viewport.png') });

  // Wireframe actual reduced mesh.
  await ensureLeft(page, false);
  await page.check('#geometry-wireframe');
  const wire = await page.evaluate(() => ({
    wire: characterStudio.getGeometryState().wireframe,
    topActive: document.querySelector('#toggle-wireframe')?.classList.contains('active'),
    allMaterialsWire: [...(window.__reducedWireCheck || [])],
  }));
  assert.equal(wire.wire, true);
  assert.equal(wire.topActive, true);
  const wireState = await page.evaluate(() => ({
    geo: characterStudio.getGeometryState(),
    // Access viewer materials through rendered meshes in DOM scene not exposed; validated below by screenshot and state.
  }));
  await page.locator('#geometry-section').screenshot({ path: path.join(outDir, 'ui-panel-wireframe.png') });
  await ensureLeft(page, true);
  await page.locator('#viewport').screenshot({ path: path.join(outDir, 'ui-reduced-wireframe-viewport.png') });
  await ensureLeft(page, false);
  await page.uncheck('#geometry-wireframe');

  // Matched A/B toggle (same camera, no regeneration).
  await page.click('#geometry-ab-btn');
  let ab = await page.evaluate(() => ({
    geo: characterStudio.getGeometryState(),
    status: document.querySelector('#geometry-status')?.textContent || '',
    quality: document.querySelector('#geometry-quality')?.textContent || '',
  }));
  assert.equal(ab.geo.showCanonicalSide, true);
  assert.equal(ab.geo.reducedGroupVisible, false);
  assert.equal(ab.geo.canonicalMeshVisible, true);
  assert.match(ab.status, /A\/B CANONICAL \(A\)/);
  await ensureLeft(page, true);
  await page.locator('#viewport').screenshot({ path: path.join(outDir, 'ui-ab-canonical-viewport.png') });
  await ensureLeft(page, false);
  await page.click('#geometry-ab-btn');
  ab = await page.evaluate(() => characterStudio.getGeometryState());
  assert.equal(ab.showCanonicalSide, false);
  assert.equal(ab.reducedGroupVisible, true);
  assert.equal(ab.canonicalMeshVisible, false);
  await ensureLeft(page, true);

  // Reduced animation playback: Rust-derived topology/weights skinned by the
  // same synchronized local pose/skin matrices as the canonical playback.
  const beforeAnim = await page.evaluate(() => characterStudio.getDisplayedReducedPositions('body').slice(0, 900));
  await page.evaluate(() => document.querySelector('#anim-play-btn').click());
  await page.waitForFunction(() => characterStudio.getAnimationState().playing && characterStudio.getGeometryState().status === 'ready', { timeout: 15000 });
  await page.waitForTimeout(650);
  const anim1 = await page.evaluate(() => ({
    t: characterStudio.getAnimationState().time,
    geo: characterStudio.getGeometryState(),
    status: document.querySelector('#geometry-status')?.textContent || '',
    pos: characterStudio.getDisplayedReducedPositions('body').slice(0, 900),
  }));
  await page.waitForTimeout(320);
  const anim2 = await page.evaluate(() => ({ t: characterStudio.getAnimationState().time, pos: characterStudio.getDisplayedReducedPositions('body').slice(0, 900) }));
  let animDelta = 0;
  for (let i = 0; i < anim1.pos.length; i++) animDelta = Math.max(animDelta, Math.abs(anim1.pos[i] - anim2.pos[i]));
  assert.equal(anim1.geo.status, 'ready');
  assert.equal(anim1.geo.reducedGroupVisible, true);
  assert.ok(animDelta > 0.001, `reduced preview should animate (${animDelta})`);
  assert.ok(anim1.pos.every(Number.isFinite));
  assert.match(anim1.status, /animation synced/);
  await page.locator('#viewport').screenshot({ path: path.join(outDir, 'ui-reduced-animation-viewport.png') });
  await page.evaluate(() => document.querySelector('#anim-stop-btn').click());
  await waitIdle(page);
  await page.evaluate(() => { characterStudio.setRigViewOption?.('skeletonVisible', false); characterStudio.setRigViewOption?.('axesVisible', false); });

  // Selection change -> explicit stale state then automatic regeneration to the
  // rejected clustering baseline, proving candidate labeling and comparison.
  await ensureLeft(page, false);
  await page.selectOption('#geometry-algorithm', 'clustering');
  const sawStale = await page.waitForFunction(() => characterStudio.getGeometryState().status === 'stale', { timeout: 1500 }).then(() => true).catch(() => false);
  const staleLabel = await page.locator('#geometry-status').textContent();
  await page.waitForFunction(() => {
    const s = characterStudio.getGeometryState();
    return s.status === 'ready' && s.algorithm === 'clustering' && !s.stale;
  }, { timeout: 20000 });
  const clus = await page.evaluate(() => ({
    geo: characterStudio.getGeometryState(),
    quality: document.querySelector('#geometry-quality')?.textContent || '',
    counts: document.querySelector('#geometry-counts')?.textContent || '',
  }));
  assert.equal(sawStale, true, 'selection change must show stale before regeneration');
  assert.equal(clus.geo.algorithm, 'clustering');
  assert.match(clus.quality, /REJECTED F6 spatial-clustering comparison baseline/);
  assert.ok(clus.geo.measurement.nonmanifold_edges > 0);
  assert.ok(clus.geo.measurement.reduced_triangles_excl_weapons < 5000);
  await page.locator('#geometry-section').screenshot({ path: path.join(outDir, 'ui-panel-clustering5000.png') });
  await ensureLeft(page, true);
  await page.locator('#viewport').screenshot({ path: path.join(outDir, 'ui-reduced-clustering5000-viewport.png') });

  // QEM 7500 closeup quality candidate + selected export.
  await ensureLeft(page, false);
  await page.selectOption('#geometry-algorithm', 'qem');
  await page.selectOption('#geometry-tier', '7500');
  await page.waitForFunction(() => {
    const s = characterStudio.getGeometryState();
    return s.status === 'ready' && s.algorithm === 'qem' && s.tier === 7500 && !s.stale;
  }, { timeout: 25000 });
  const q7500 = await page.evaluate(() => ({
    geo: characterStudio.getGeometryState(),
    status: document.querySelector('#geometry-status')?.textContent || '',
    quality: document.querySelector('#geometry-quality')?.textContent || '',
    counts: document.querySelector('#geometry-counts')?.textContent || '',
  }));
  assert.equal(q7500.geo.counts.reduced.humanoid_triangles_excl_weapons, 7500);
  assert.equal(q7500.geo.counts.reduced.visible_submitted_triangles, 8564);
  assert.equal(q7500.geo.displayedTriangleCount, 8564);
  assert.match(q7500.quality, /closeup quality candidate/);
  await page.locator('#geometry-section').screenshot({ path: path.join(outDir, 'ui-panel-qem7500.png') });
  await ensureLeft(page, true);
  await page.locator('#viewport').screenshot({ path: path.join(outDir, 'ui-reduced-qem7500-viewport.png') });
  await ensureLeft(page, false);

  const exportStarted = Date.now();
  const downloadPromise = page.waitForEvent('download', { timeout: 30000 });
  await page.click('#geometry-export-btn');
  const dl = await downloadPromise;
  const dlPath = await dl.path();
  const dlName = dl.suggestedFilename();
  const glbBytes = fs.readFileSync(dlPath);
  const exportMs = Date.now() - exportStarted;
  const outGlb = path.join(outDir, 'selected_qem_7500.glb');
  fs.writeFileSync(outGlb, glbBytes);
  const gltfJsonLen = glbBytes.readUInt32LE(12);
  const gltf = JSON.parse(glbBytes.subarray(20, 20 + gltfJsonLen).toString('utf8'));
  const acc = gltf.accessors || [];
  let glbHumanoidTris = 0;
  let glbSubmittedTris = 0;
  const extras = gltf.asset?.extras || {};
  for (const node of gltf.nodes || []) {
    if (node.mesh == null) continue;
    const mesh = gltf.meshes[node.mesh];
    for (const prim of mesh.primitives || []) {
      const tris = acc[prim.indices].count / 3;
      glbSubmittedTris += tris;
      if (!String(mesh.name || '').includes('untouched_')) glbHumanoidTris += tris;
    }
  }
  assert.match(dlName, /_reduced_7500_qem\.glb$/);
  assert.equal(glbBytes.subarray(0, 4).toString(), 'glTF');
  assert.equal(extras.reduction_algorithm, 'qem');
  assert.equal(extras.reduced_triangles_humanoid, 7500);
  assert.equal(extras.visible_submitted_triangles, 8564);
  assert.deepEqual((extras.untouched_parts || []).slice().sort(), ['shield_proxy', 'sword_proxy']);
  assert.equal(glbSubmittedTris, 8564);
  const exportInfo = {
    filename: dlName, bytes: glbBytes.length, elapsed_ms: exportMs,
    sha256: crypto.createHash('sha256').update(glbBytes).digest('hex'),
    gltf_humanoid_triangles: glbHumanoidTris, gltf_submitted_triangles: glbSubmittedTris,
    extras: { algorithm: extras.reduction_algorithm, target: extras.reduction_target, humanoid: extras.reduced_triangles_humanoid, submitted: extras.visible_submitted_triangles, untouched_parts: extras.untouched_parts, untouched_triangles: extras.untouched_triangles },
    local_path: outGlb,
  };

  // Error/no-silent-fallback state: synthetic failed API response.
  await page.click('#geometry-reset-btn');
  const reset = await page.evaluate(() => ({
    geo: characterStudio.getGeometryState(),
    status: document.querySelector('#geometry-status')?.textContent || '',
    exportDisabled: document.querySelector('#geometry-export-btn')?.disabled,
  }));
  assert.equal(reset.geo.active, false);
  assert.equal(reset.geo.status, 'canonical');
  assert.equal(reset.geo.reducedGroupVisible, false);
  assert.equal(reset.geo.canonicalMeshVisible, true);
  assert.equal(reset.exportDisabled, true);
  let injectedFailure = false;
  allowSynthetic500 = true;
  await page.route('**/api/phase-f/reduction', async (route) => {
    if (!injectedFailure) {
      injectedFailure = true;
      await route.fulfill({ status: 500, contentType: 'application/json', body: JSON.stringify({ error: { message: 'synthetic preview failure' } }) });
    } else {
      await route.continue();
    }
  });
  await page.click('#geometry-generate-btn');
  await page.waitForFunction(() => characterStudio.getGeometryState().status === 'error', { timeout: 5000 });
  const errState = await page.evaluate(() => ({
    geo: characterStudio.getGeometryState(),
    status: document.querySelector('#geometry-status')?.textContent || '',
    quality: document.querySelector('#geometry-quality')?.textContent || '',
    exportDisabled: document.querySelector('#geometry-export-btn')?.disabled,
  }));
  assert.match(errState.geo.error, /synthetic preview failure/);
  assert.match(errState.status, /ERROR/);
  assert.match(errState.status, /canonical shown \(no reduced fallback\)/);
  assert.equal(errState.geo.reducedGroupVisible, false);
  assert.equal(errState.geo.canonicalMeshVisible, true);
  assert.equal(errState.exportDisabled, true);
  await page.locator('#geometry-section').screenshot({ path: path.join(outDir, 'ui-panel-error.png') });
  await page.unroute('**/api/phase-f/reduction');
  allowSynthetic500 = false;
  await page.click('#geometry-generate-btn');
  await page.waitForFunction(() => {
    const s = characterStudio.getGeometryState();
    return s.status === 'ready' && s.algorithm === 'qem' && s.tier === 7500;
  }, { timeout: 25000 });
  await page.click('#geometry-reset-btn');

  assert.deepEqual(errors, []);
  const verdict = {
    recipe,
    generated_ms: genMs,
    saw_generating: sawGenerating,
    generating_label: generatingLabel,
    qem_5000: {
      status: q5000.status, progress: q5000.progress,
      state: { status: q5000.geo.status, algorithm: q5000.geo.algorithm, tier: q5000.geo.tier, previewTotalMs: q5000.geo.previewTotalMs, counts: q5000.geo.counts, measurement: q5000.geo.measurement },
      displayed_triangle_count: q5000.geo.displayedTriangleCount,
      displayed_body_vertices: q5000.displayedBody.length / 3,
      quality: q5000.quality, counts_text: q5000.counts, diagnostics: q5000.diagnostics,
      panel_screenshot: path.join(outDir, 'ui-panel-qem5000.png'),
      viewport_screenshot: path.join(outDir, 'ui-reduced-qem5000-viewport.png'),
    },
    wireframe_checked: wire,
    ab_toggle: { show_canonical: true, status: ab.status, canonical_viewport: path.join(outDir, 'ui-ab-canonical-viewport.png') },
    reduced_animation: { delta_m: animDelta, t1: anim1.t, t2: anim2.t, status: anim1.status, viewport: path.join(outDir, 'ui-reduced-animation-viewport.png') },
    stale_state: { saw_stale: sawStale, label: staleLabel },
    clustering_5000: {
      state: { status: clus.geo.status, algorithm: clus.geo.algorithm, counts: clus.geo.counts, measurement: clus.geo.measurement },
      quality: clus.quality, viewport: path.join(outDir, 'ui-reduced-clustering5000-viewport.png'),
    },
    qem_7500: {
      status: q7500.status, quality: q7500.quality, counts_text: q7500.counts,
      state: { status: q7500.geo.status, algorithm: q7500.geo.algorithm, tier: q7500.geo.tier, previewTotalMs: q7500.geo.previewTotalMs, counts: q7500.geo.counts, measurement: q7500.geo.measurement },
      displayed_triangle_count: q7500.geo.displayedTriangleCount,
      panel_screenshot: path.join(outDir, 'ui-panel-qem7500.png'),
      viewport_screenshot: path.join(outDir, 'ui-reduced-qem7500-viewport.png'),
    },
    export: exportInfo,
    reset: { state: reset.geo, status: reset.status },
    error_state: { status: errState.status, error: errState.geo.error, quality: errState.quality, canonical_visible: errState.geo.canonicalMeshVisible, export_disabled: errState.exportDisabled, panel_screenshot: path.join(outDir, 'ui-panel-error.png') },
    screenshots: {
      canonical_viewport: path.join(outDir, 'ui-canonical-viewport.png'),
      canonical_panel: path.join(outDir, 'ui-panel-canonical.png'),
      qem5000_viewport: path.join(outDir, 'ui-reduced-qem5000-viewport.png'),
      qem5000_panel: path.join(outDir, 'ui-panel-qem5000.png'),
      wireframe_viewport: path.join(outDir, 'ui-reduced-wireframe-viewport.png'),
      wireframe_panel: path.join(outDir, 'ui-panel-wireframe.png'),
      ab_canonical_viewport: path.join(outDir, 'ui-ab-canonical-viewport.png'),
      reduced_animation_viewport: path.join(outDir, 'ui-reduced-animation-viewport.png'),
      clustering_viewport: path.join(outDir, 'ui-reduced-clustering5000-viewport.png'),
      clustering_panel: path.join(outDir, 'ui-panel-clustering5000.png'),
      qem7500_viewport: path.join(outDir, 'ui-reduced-qem7500-viewport.png'),
      qem7500_panel: path.join(outDir, 'ui-panel-qem7500.png'),
      error_panel: path.join(outDir, 'ui-panel-error.png'),
    },
    errors,
  };
  fs.writeFileSync(previewJson, JSON.stringify(verdict, null, 2) + '\n');
  await context.close();
  console.log('CS06R_GEOMETRY_REVIEW_OK', JSON.stringify({
    generated_ms: genMs, qem5000_preview_ms: q5000.geo.previewTotalMs, qem7500_preview_ms: q7500.geo.previewTotalMs,
    animDelta, exportBytes: glbBytes.length, exportMs, clips: glbSubmittedTris,
  }));
}
(async () => {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM_PATH || '/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome',
    args: ['--no-sandbox', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'],
  });
  try { await main(browser); } finally { await browser.close(); }
})().catch((e) => { console.error(e); process.exitCode = 1; });
