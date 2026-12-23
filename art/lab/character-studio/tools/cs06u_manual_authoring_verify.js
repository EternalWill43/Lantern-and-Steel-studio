#!/usr/bin/env bun
/* CS-06U manual equipment/hand authoring functional browser verification.
 *
 * Exercises the real Character Studio UI on the review recipe: viewport/item
 * selection, numeric + gizmo parity, undo/reset, manual wrist/finger/thumb
 * authoring, ownership/constraint reporting, shield support anchors/modes,
 * shared versioned presets, reload/apply on a compatible character, Walking
 * playback retention, legacy cloak/cloth preservation and GLB export inputs.
 */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const pw = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');

const ROOT = process.env.LAS_ROOT || '/run/media/zach/Games/lantern-and-steel';
const BASE = process.env.CHARACTER_STUDIO_URL || 'http://127.0.0.1:8787';
const HEADED = process.env.CS06U_HEADED === '1';
const CHROMIUM = process.env.CHROMIUM_PATH || (HEADED ? '/usr/lib/chromium/chromium' : '/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome');
const OUT_ROOT = path.join(ROOT, 'art/lab/character-studio/out/cs06u/authoring');
const EVIDENCE_DIR = path.join(ROOT, 'art/preview/character-studio/cs06u/evidence');
const PRESET_DIR = path.join(ROOT, 'art/preview/character-studio/cs06u/presets');
const RECIPE_DARK = process.env.CS06U_RECIPE || path.join(ROOT, 'art/preview/character-studio/cs06u/recipes/dark_elf_equipment_review.json');
const RECIPE_HUMAN = path.join(ROOT, 'art/preview/character-studio/cs06u/recipes/human_female_equipment_review.json');
const RECIPE_OLD = path.join(ROOT, 'art/preview/character-studio/cs06r/dark_elf_corrected.json');
fs.mkdirSync(OUT_ROOT, { recursive: true });
fs.mkdirSync(EVIDENCE_DIR, { recursive: true });
fs.mkdirSync(PRESET_DIR, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const results = { schema: 'cs06u-manual-authoring-verification-v1', headed: HEADED, checks: [], metrics: {}, artifacts: {} };
function check(name, cond, detail = '') {
  results.checks.push({ name, ok: !!cond, detail });
  if (!cond) throw new Error(`CHECK FAILED: ${name} ${detail}`);
  console.log('PASS', name, detail);
}
function sha256(buf) { return crypto.createHash('sha256').update(buf).digest('hex'); }
function parseGlb(buffer) {
  if (buffer.subarray(0, 4).toString('ascii') !== 'glTF') throw new Error('not GLB');
  const version = buffer.readUInt32LE(4);
  const total = buffer.readUInt32LE(8);
  const jsonLen = buffer.readUInt32LE(12);
  const jsonType = buffer.readUInt32LE(16);
  if (version !== 2 || total !== buffer.length || jsonType !== 0x4e4f534a) throw new Error('invalid GLB header');
  return { json: JSON.parse(buffer.subarray(20, 20 + jsonLen).toString('utf8')), total };
}
const quat = (v, deg) => {
  const r = Math.abs(deg) < 1e-9 ? 0 : 1;
  const n = Math.hypot(...v) || 1;
  return [v[0] / n, v[1] / n, v[2] / n, v[3] / n];
};
async function waitIdle(page) {
  await page.evaluate(async () => {
    await window.characterStudio.waitForIdle();
    if (window.characterStudio.waitForSimulationIdle) await window.characterStudio.waitForSimulationIdle(20000);
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  });
  await sleep(120);
}
async function setNum(page, sel, value) {
  await page.fill(sel, String(value));
  await page.press(sel, 'Enter');
  await sleep(40);
  await waitIdle(page);
}
async function loadRecipe(page, file) {
  await page.locator('#load-file-input').setInputFiles(file);
  const name = JSON.parse(fs.readFileSync(file, 'utf8')).name;
  await page.waitForFunction((n) => window.characterStudio.getState()?.name === n, name, { timeout: 15000 });
  await waitIdle(page);
  await page.evaluate(() => window.characterStudio.refreshEquipmentAuthoring());
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}
async function authState(page) { return await page.evaluate(() => window.characterStudio.getEquipmentAuthoringState()); }
async function partState(page, id) { return await page.evaluate((id) => window.characterStudio.getState().parts[id] || null, id); }
async function ensureLeft(page, expanded = true) {
  const col = await page.evaluate(() => document.querySelector('#left-panel')?.classList.contains('collapsed'));
  if (!!col === !!expanded) { await page.click('#toggle-left'); await sleep(240); }
}
async function ensureRight(page, expanded = true) {
  const col = await page.evaluate(() => document.querySelector('#right-panel')?.classList.contains('collapsed'));
  if (!!col === !!expanded) { await page.click('#toggle-right'); await sleep(240); }
}

async function main() {
  const launchOpts = {
    headless: !HEADED,
    executablePath: CHROMIUM,
    args: [
      '--no-sandbox', '--disable-dev-shm-usage', '--enable-webgl', '--ignore-gpu-blocklist',
      ...(HEADED ? ['--window-size=1920,1080', '--window-position=0,0'] : ['--use-gl=angle', '--use-angle=swiftshader']),
    ],
    env: { ...process.env, ...(HEADED ? { DISPLAY: process.env.CS06U_DISPLAY || ':0' } : {}) },
  };
  const browser = await pw.chromium.launch(launchOpts);
  const context = await browser.newContext({ viewport: { width: HEADED ? 1880 : 1500, height: HEADED ? 980 : 1000 }, acceptDownloads: true });
  const page = await context.newPage();
  const consoleErrors = [];
  const expected422 = [];
  let allowExpected422 = false;
  const networkRequests = [];
  page.on('console', (m) => { if (m.type() === 'error') { if (allowExpected422 && /status of 422/.test(m.text())) expected422.push(m.text()); else consoleErrors.push(m.text()); } });
  page.on('pageerror', (e) => consoleErrors.push('PAGEERROR: ' + e.message));
  page.on('request', (r) => networkRequests.push({ url: r.url(), method: r.method() }));
  await page.goto(BASE + '/', { waitUntil: 'load' });
  await page.waitForFunction(() => window.characterStudio?.isReady(), null, { timeout: 30000 });
  await loadRecipe(page, RECIPE_DARK);

  const health = await page.evaluate(() => window.characterStudio.getHealth());
  const browserInfo = await page.evaluate(() => {
    const c = document.createElement('canvas');
    const gl = c.getContext('webgl2') || c.getContext('webgl');
    let gpu = null;
    if (gl) { const e = gl.getExtension('WEBGL_debug_renderer_info'); gpu = e ? gl.getParameter(e.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER); }
    return { ua: navigator.userAgent, screen: [screen.width, screen.height], dpr: devicePixelRatio, gpu };
  });
  Object.assign(results.metrics, {
    served: {
      base: BASE,
      health: { status: health.status, asset_pack: health.asset_pack, topology_sha256: health.topology_sha256 },
      recipe_dark_sha256: sha256(fs.readFileSync(RECIPE_DARK)),
      recipe_human_sha256: sha256(fs.readFileSync(RECIPE_HUMAN)),
    },
    browser: browserInfo,
  });
  check('headed/hardware environment reported (not a visual acceptance claim)', !!browserInfo.gpu, JSON.stringify(browserInfo));

  // 1. Cloak-free review recipe and preserved opt-in cloak.
  const initial = await page.evaluate(() => {
    const st = window.characterStudio.getState();
    return {
      parts: Object.entries(st.parts).filter(([, v]) => v?.visible).map(([k]) => k),
      cloth: st.cloth, dynamics: st.dynamics,
      clothEnabledChecked: !!document.querySelector('#cloth-enabled')?.checked,
      cloakEquipChecked: !!document.querySelector('#modular-part-knee_cloak-equip')?.checked,
    };
  });
  check('cloak-free review recipe omits knee_cloak and disables cloth while preserving explicit pouch dynamics',
    !initial.parts.includes('knee_cloak') && !initial.cloakEquipChecked && initial.clothEnabledChecked === false &&
    initial.cloth && initial.cloth.enabled === false && initial.dynamics?.enabled === true &&
    JSON.stringify(initial.dynamics.chains) === JSON.stringify(['belt_pouch']),
    JSON.stringify({ parts: initial.parts, cloth: initial.cloth?.enabled, dynamics: initial.dynamics?.enabled }));
  check('authoring section, viewport selection default and gizmo visible on sword',
    await page.locator('#equipment-authoring-section').isVisible() &&
    (await page.locator('#authoring-item-select').inputValue()) === 'sword_proxy' &&
    (await authState(page)).gizmoVisible === true,
    JSON.stringify((await authState(page)).gizmoScreen?.origin));

  // 2. Numeric item transform + undo/redo/reset + validation.
  await fillTransform(page, [12, -8, 5], [10, 0, 0]);
  let ps = await partState(page, 'sword_proxy');
  let auth = await authState(page);
  check('numeric item translation (mm) and rotation (deg) apply in item local frame',
    Math.abs(ps.adjustment.offset_m[0] - 0.012) < 1e-6 && Math.abs(ps.adjustment.offset_m[1] + 0.008) < 1e-6 &&
    Math.abs(ps.adjustment.offset_m[2] - 0.005) < 1e-6 && Math.abs(ps.adjustment.rotation_deg[0] - 10) < 1e-6 &&
    Math.abs(Number(await page.locator('#authoring-tx').inputValue()) - 12) < 0.1 &&
    Math.abs(Number(await page.locator('#authoring-rx').inputValue()) - 10) < 0.1,
    JSON.stringify(ps.adjustment));
  await page.click('#undo-btn'); await waitIdle(page);
  let undone = await partState(page, 'sword_proxy');
  check('undo reverses the last transform field edit', Math.abs(undone.adjustment.rotation_deg[0]) < 1e-9 && Math.abs(undone.adjustment.offset_m[0] - 0.012) < 1e-6,
    JSON.stringify(undone.adjustment));
  await page.click('#redo-btn'); await waitIdle(page);
  let redone = await partState(page, 'sword_proxy');
  check('redo restores transform edit', Math.abs(redone.adjustment.offset_m[0] - 0.012) < 1e-6 && Math.abs(redone.adjustment.rotation_deg[0] - 10) < 1e-6);
  const beforeBad = JSON.stringify(redone.adjustment);
  await setNum(page, '#authoring-tx', 150);
  const badStatus = await page.locator('#equipment-preset-status').textContent();
  const afterBad = await partState(page, 'sword_proxy');
  check('out-of-range numeric transform is rejected explicitly, not silently clamped',
    JSON.stringify(afterBad.adjustment) === beforeBad && /outside ±100 mm/.test(badStatus || ''),
    badStatus);
  await page.click('#authoring-reset-placement-btn'); await waitIdle(page);
  let resetPs = await partState(page, 'sword_proxy');
  check('reset item transform preserves placement defaults', resetPs.adjustment.offset_m.every(v => v === 0) && resetPs.adjustment.rotation_deg.every(v => v === 0));
  await page.click('#authoring-reset-item-btn'); await waitIdle(page);
  const resetAll = await partState(page, 'sword_proxy');
  check('reset item defaults returns procedural mode and clears support/manual overrides',
    resetAll.grip_mode === 'procedural' && Object.keys(resetAll.grip_manual_pose?.joint_rotations_deg || {}).length === 0 &&
    Object.keys(resetAll.attachment_params?.mode_offsets || {}).length === 0);

  // 3. Viewport gizmo translate + rotate parity with numeric fields.
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  auth = await authState(page);
  const box = await page.locator('#viewport canvas').boundingBox();
  const gs = auth.gizmoScreen;
  check('gizmo projects local XYZ axes and screen handles',
    gs && gs.visible && gs.ends.length === 3 && gs.rings.length === 3 && gs.ends[0][0] !== gs.ends[1][0],
    JSON.stringify(gs?.origin));
  const axis0 = [gs.ends[0][0] - gs.origin[0], gs.ends[0][1] - gs.origin[1]];
  const al0 = Math.hypot(...axis0) || 1;
  const ux = axis0[0] / al0, uy = axis0[1] / al0;
  const dragStart = [gs.origin[0] + ux * al0 * 0.72, gs.origin[1] + uy * al0 * 0.72];
  await page.mouse.move(box.x + dragStart[0], box.y + dragStart[1]);
  await page.mouse.down();
  await page.mouse.move(box.x + dragStart[0] + ux * 42, box.y + dragStart[1] + uy * 42, { steps: 6 });
  await page.mouse.up();
  await waitIdle(page);
  ps = await partState(page, 'sword_proxy');
  const txAfter = Number(await page.locator('#authoring-tx').inputValue());
  check('translation gizmo drag changes item local X and numeric fields in parity',
    Math.abs(ps.adjustment.offset_m[0]) > 0.003 && ps.adjustment.offset_m[0] > 0 &&
    Math.abs(txAfter - ps.adjustment.offset_m[0] * 1000) < 0.15,
    JSON.stringify({ offset: ps.adjustment.offset_m, txAfter }));
  await page.selectOption('#authoring-gizmo-mode', 'rotate');
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  auth = await authState(page);
  const rgs = auth.gizmoScreen;
  const rStart = rgs.rings[0][0], rEnd = rgs.rings[0][8] || rgs.rings[0][4];
  await page.mouse.move(box.x + rStart[0], box.y + rStart[1]);
  await page.mouse.down();
  await page.mouse.move(box.x + rEnd[0], box.y + rEnd[1], { steps: 8 });
  await page.mouse.up();
  await waitIdle(page);
  ps = await partState(page, 'sword_proxy');
  const rfields = [await page.locator('#authoring-rx').inputValue(), await page.locator('#authoring-ry').inputValue(), await page.locator('#authoring-rz').inputValue()].map(Number);
  const rotParity = ps.adjustment.rotation_deg.every((v, i) => Math.abs(v - rfields[i]) < 0.3);
  check('rotation gizmo drag changes item local rotation and numeric fields in parity',
    ps.adjustment.rotation_deg.some((v) => Math.abs(v) > 4) && rotParity,
    JSON.stringify({ rot: ps.adjustment.rotation_deg, rfields }));
  await page.selectOption('#authoring-gizmo-mode', 'translate');
  await page.click('#authoring-reset-placement-btn'); await waitIdle(page);

  // 4. Manual wrist/finger/thumb authoring, ownership and constraint reporting.
  await page.selectOption('#authoring-digit-select', 'index');
  await page.selectOption('#authoring-joint-select', 'mixamorig:RightHandIndex1');
  await page.fill('#authoring-jx', '55'); await page.fill('#authoring-jy', '5'); await page.fill('#authoring-jz', '-5');
  await page.click('#authoring-set-joint-btn'); await waitIdle(page);
  ps = await partState(page, 'sword_proxy');
  let a = await authState(page);
  check('individual finger joint edit creates a manual override and shows ownership',
    ps.grip_mode === 'manual' && JSON.stringify(ps.grip_manual_pose.joint_rotations_deg['mixamorig:RightHandIndex1']) === JSON.stringify([55, 5, -5]) &&
    /manual override/.test(a.ownerText) && /overrides animation clip|wins over procedural/.test(a.ownerText) &&
    /manual 1 · procedural 14/.test(a.claimsText),
    JSON.stringify({ claims: a.claimsText, owner: a.ownerText }));
  await page.selectOption('#authoring-digit-select', 'thumb');
  await page.selectOption('#authoring-joint-select', 'mixamorig:RightHandThumb2');
  await page.fill('#authoring-jx', '15'); await page.fill('#authoring-jy', '0'); await page.fill('#authoring-jz', '20');
  await page.click('#authoring-set-joint-btn'); await waitIdle(page);
  await page.selectOption('#authoring-digit-select', 'wrist');
  await page.fill('#authoring-jx', '8'); await page.fill('#authoring-jy', '-6'); await page.fill('#authoring-jz', '4');
  await page.click('#authoring-set-joint-btn'); await waitIdle(page);
  ps = await partState(page, 'sword_proxy');
  a = await authState(page);
  check('thumb opposition + wrist manual rotations combine in local joint angles',
    Object.keys(ps.grip_manual_pose.joint_rotations_deg).sort().join(',') ===
      ['mixamorig:RightHand','mixamorig:RightHandIndex1','mixamorig:RightHandThumb2'].sort().join(',') &&
    /manual 3 · procedural 13/.test(a.claimsText), a.claimsText);
  // reset joint then restore
  await page.selectOption('#authoring-digit-select', 'index');
  await page.selectOption('#authoring-joint-select', 'mixamorig:RightHandIndex1');
  await page.click('#authoring-reset-joint-btn'); await waitIdle(page);
  let psReset = await partState(page, 'sword_proxy');
  check('reset joint releases only the selected manual claim',
    !psReset.grip_manual_pose.joint_rotations_deg['mixamorig:RightHandIndex1'] &&
    Object.keys(psReset.grip_manual_pose.joint_rotations_deg).length === 2 && psReset.grip_mode === 'manual');
  await page.fill('#authoring-jx', '55'); await page.fill('#authoring-jy', '5'); await page.fill('#authoring-jz', '-5');
  await page.click('#authoring-set-joint-btn'); await waitIdle(page);
  // out-of-limit warning is not clamped
  await page.selectOption('#authoring-digit-select', 'wrist');
  await page.fill('#authoring-jx', '120'); await page.fill('#authoring-jy', '20'); await page.fill('#authoring-jz', '30');
  await page.click('#authoring-set-joint-btn'); await waitIdle(page);
  a = await authState(page);
  let psWarn = await partState(page, 'sword_proxy');
  check('out-of-limit manual wrist reports constraint warning instead of silently snapping',
    JSON.stringify(psWarn.grip_manual_pose.joint_rotations_deg['mixamorig:RightHand']) === JSON.stringify([120, 20, 30]) &&
    /Constraint warnings/.test(a.claimsText) && /not clamped/.test(a.claimsText) && a.report?.reachable === false,
    a.claimsText);
  // restore desired manual wrist/index/thumb pose
  await page.fill('#authoring-jx', '8'); await page.fill('#authoring-jy', '-6'); await page.fill('#authoring-jz', '4');
  await page.click('#authoring-set-joint-btn'); await waitIdle(page);
  await page.selectOption('#authoring-digit-select', 'middle');
  await page.selectOption('#authoring-joint-select', 'mixamorig:RightHandMiddle1');
  await page.fill('#authoring-jx', '62'); await page.fill('#authoring-jy', '3'); await page.fill('#authoring-jz', '-2');
  await page.click('#authoring-set-joint-btn'); await waitIdle(page);
  ps = await partState(page, 'sword_proxy');
  check('manual grip ready for preset persistence (>=4 claimed joints, finite)',
    ps.grip_mode === 'manual' && Object.keys(ps.grip_manual_pose.joint_rotations_deg).length >= 4);
  // Owner-tunable example item transform (local translation/rotation) persisted with the preset/recipe/GLB.
  await fillTransform(page, [5, -3, 2], [0, -4, 6]);

  // 5. Save preset via UI and inspect versioned shared item preset JSON.
  const presetName = 'Sword manual review';
  const expectedPresetId = 'sword_proxy_sword_manual_review';
  const shieldPresetName = 'Shield forearm close';
  const shieldPresetId = 'shield_proxy_shield_forearm_close';
  // deterministic start: remove any prior same-id test preset from the isolated store
  await page.evaluate(async (ids) => {
    for (const id of ids) await fetch('/api/equipment-presets/delete', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ preset_id: id }) });
    await window.characterStudio.loadEquipmentPresets();
  }, [expectedPresetId, shieldPresetId]);
  await page.fill('#equipment-preset-name', presetName);
  await page.click('#equipment-preset-save-btn');
  await page.waitForFunction(() => /Saved shared item preset/.test(document.querySelector('#equipment-preset-status')?.textContent || ''), null, { timeout: 10000 });
  const savedState = await authState(page);
  const presetResp = await (await fetch(BASE + '/api/equipment-presets')).json();
  const savedPreset = presetResp.presets.find((p) => p.preset_id === expectedPresetId);
  check('save item preset persists equipment id/revision, mode, transforms, support offsets, manual hand joints and constraints',
    !!savedPreset && savedPreset.schema_version === 1 && savedPreset.preset_revision === 1 &&
    savedPreset.item.equipment_id === 'sword_proxy' && savedPreset.item.revision === 1 &&
    savedPreset.compatibility.rig_id === 'las_mixamo_female_v1' &&
    savedPreset.compatibility.attachment_mode === 'hand_gripped' && savedPreset.grip.mode === 'manual' &&
    Math.abs(savedPreset.attachment.adjustment.offset_m[0] - 0.005) < 1e-6 &&
    Math.abs(savedPreset.attachment.adjustment.offset_m[1] + 0.003) < 1e-6 &&
    Math.abs(savedPreset.attachment.adjustment.offset_m[2] - 0.002) < 1e-6 &&
    Math.abs(savedPreset.attachment.adjustment.rotation_deg[1] + 4) < 1e-6 &&
    Math.abs(savedPreset.attachment.adjustment.rotation_deg[2] - 6) < 1e-6 &&
    Object.keys(savedPreset.grip.manual_pose.joint_rotations_deg).length >= 4 &&
    savedPreset.grip.constraints.allowed_joints.length === 16 &&
    savedPreset.grip.constraints.offset_limit_m === 0.1,
    JSON.stringify({ saved: savedState.presetStatus, presets: savedState.presets }));
  const presetFile = path.join(OUT_ROOT, `${expectedPresetId}.json`);
  fs.writeFileSync(presetFile, JSON.stringify(savedPreset, null, 2) + '\n');
  fs.writeFileSync(path.join(PRESET_DIR, `${expectedPresetId}.json`), JSON.stringify(savedPreset, null, 2) + '\n');
  results.artifacts.preset = path.relative(ROOT, path.join(PRESET_DIR, `${expectedPresetId}.json`));

  // 6. Shield mode / support anchor authoring and viewport selection.
  const shieldPick = await page.evaluate(() => window.characterStudio.getEquipmentScreenPoint('shield_proxy'));
  check('viewport pick point projects for shield', !!shieldPick && Number.isFinite(shieldPick.x) && Number.isFinite(shieldPick.y));
  await page.mouse.click(box.x + shieldPick.x, box.y + shieldPick.y);
  await sleep(150);
  a = await authState(page);
  check('viewport click selects equipped shield and shows support anchor controls',
    a.selectedId === 'shield_proxy' && await page.locator('#authoring-support-block').isVisible() &&
    a.attachmentMode === 'forearm_strapped' && /LeftForeArm/.test(a.report?.support_joint || ''),
    JSON.stringify({ selected: a.selectedId, mode: a.attachmentMode, diag: a.diagnosticsText.slice(0, 300) }));
  const shieldBefore = await page.evaluate(() => window.characterStudio.getDisplayedPartPositions('shield_proxy'));
  await setNum(page, '#authoring-sx', 15);
  await setNum(page, '#authoring-sry', 12);
  ps = await partState(page, 'shield_proxy');
  const shieldAfter = await page.evaluate(() => window.characterStudio.getDisplayedPartPositions('shield_proxy'));
  const shieldMove = shieldBefore.reduce((m, v, i) => Math.max(m, Math.abs(v - shieldAfter[i])), 0);
  check('shield forearm support offset/rotation persists in character override and moves shield',
    Math.abs(ps.attachment_params.mode_offsets.forearm_strapped.offset_m[0] - 0.015) < 1e-6 &&
    Math.abs(ps.attachment_params.mode_offsets.forearm_strapped.rotation_deg[1] - 12) < 1e-6 &&
    shieldMove > 0.005 && /Support anchor: mixamorig:LeftForeArm/.test((await authState(page)).diagnosticsText),
    JSON.stringify({ shieldMove, params: ps.attachment_params }));
  await page.fill('#equipment-preset-name', shieldPresetName);
  await page.click('#equipment-preset-save-btn');
  await page.waitForFunction((id) => /Saved shared item preset/.test(document.querySelector('#equipment-preset-status')?.textContent || '') && (document.querySelector('#equipment-preset-select')?.value === id), shieldPresetId, { timeout: 10000 });
  const shieldPresetResp = await (await fetch(BASE + '/api/equipment-presets')).json();
  const savedShieldPreset = shieldPresetResp.presets.find((p) => p.preset_id === shieldPresetId);
  check('shield forearm support preset persists mode-specific anchor offset/rotation and item revision',
    !!savedShieldPreset && savedShieldPreset.item.equipment_id === 'shield_proxy' &&
    savedShieldPreset.compatibility.attachment_mode === 'forearm_strapped' &&
    Math.abs(savedShieldPreset.attachment.attachment_params.mode_offsets.forearm_strapped.offset_m[0] - 0.015) < 1e-6 &&
    Math.abs(savedShieldPreset.attachment.attachment_params.mode_offsets.forearm_strapped.rotation_deg[1] - 12) < 1e-6,
    JSON.stringify(savedShieldPreset?.attachment?.attachment_params));
  fs.writeFileSync(path.join(PRESET_DIR, `${shieldPresetId}.json`), JSON.stringify(savedShieldPreset, null, 2) + '\n');
  results.artifacts.shieldPreset = path.relative(ROOT, path.join(PRESET_DIR, `${shieldPresetId}.json`));
  await page.click('#authoring-reset-support-btn'); await waitIdle(page);
  ps = await partState(page, 'shield_proxy');
  check('reset support anchor clears only the current mode offset',
    !ps.attachment_params.mode_offsets.forearm_strapped);
  await page.selectOption('#authoring-mode-select', 'hand_gripped'); await waitIdle(page);
  a = await authState(page);
  check('hand_gripped shield mode exposes LeftHand support anchor and distinct semantics',
    a.attachmentMode === 'hand_gripped' && a.report?.support_joint === 'mixamorig:LeftHand' &&
    /Hand-grip semantics/.test(await page.locator('#authoring-support-anchor').textContent()) &&
    /hand-gripped; follows hand joint/.test(a.diagnosticsText),
    a.diagnosticsText.slice(0, 400));
  await setNum(page, '#authoring-sx', -10);
  await setNum(page, '#authoring-srx', 5);
  ps = await partState(page, 'shield_proxy');
  check('shield hand_gripped support offset is stored separately from forearm mode',
    Math.abs(ps.attachment_params.mode_offsets.hand_gripped.offset_m[0] + 0.010) < 1e-6 &&
    Math.abs(ps.attachment_params.mode_offsets.hand_gripped.rotation_deg[0] - 5) < 1e-6);
  // Apply sword preset to shield must reject explicitly.
  await page.selectOption('#equipment-preset-select', expectedPresetId);
  allowExpected422 = true;
  await page.click('#equipment-preset-apply-btn');
  await page.waitForFunction(() => /Preset apply rejected/.test(document.querySelector('#equipment-preset-status')?.textContent || ''), null, { timeout: 10000 });
  await sleep(100);
  allowExpected422 = false;
  const rejectText = await page.locator('#equipment-preset-status').textContent();
  const shieldUnchanged = await partState(page, 'shield_proxy');
  check('incompatible equipment preset apply is rejected explicitly without mutating state',
    /incompatible equipment/.test(rejectText) && shieldUnchanged.attachment_mode === 'hand_gripped',
    rejectText);
  // invalid preset payloads (missing joint / unsupported pose) via API
  allowExpected422 = true;
  const invalidResp = await page.evaluate(async (good) => {
    const missing = JSON.parse(JSON.stringify(good));
    missing.preset_id = 'invalid_missing_joint';
    missing.compatibility.required_joints.push('mixamorig:NotAJoint');
    const r1 = await fetch('/api/equipment-presets/validate', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(missing) });
    const d1 = await r1.json();
    const pose = JSON.parse(JSON.stringify(good));
    pose.preset_id = 'invalid_unsupported_pose';
    pose.grip.manual_pose.joint_rotations_deg['mixamorig:RightHand'] = [120, 20, 30];
    const r2 = await fetch('/api/equipment-presets/validate', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(pose) });
    const d2 = await r2.json();
    const r3 = await fetch('/api/equipment-presets/apply', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ preset_id: good.preset_id, equipment_id: 'shield_proxy' }) });
    const d3 = await r3.json();
    return { r1: r1.status, m1: d1.error?.message, r2: r2.status, m2: d2.error?.message, r3: r3.status, m3: d3.error?.message };
  }, savedPreset);
  await sleep(150);
  allowExpected422 = false;
  check('preset validation rejects missing joints, unsupported poses and incompatible equipment explicitly',
    invalidResp.r1 === 422 && /missing joint/.test(invalidResp.m1 || '') &&
    invalidResp.r2 === 422 && /unsupported pose/.test(invalidResp.m2 || '') &&
    invalidResp.r3 === 422 && /incompatible equipment/.test(invalidResp.m3 || ''),
    JSON.stringify(invalidResp));

  // 7. Manual authoring survives Walking playback (dark elf) + export.
  await page.selectOption('#authoring-item-select', 'sword_proxy'); await waitIdle(page);
  await page.click('#anim-play-btn');
  await page.waitForFunction(() => window.characterStudio.getAnimationState().playing, null, { timeout: 20000 });
  await sleep(350);
  const playSamples = [];
  for (let i = 0; i < 4; i++) {
    playSamples.push(await page.evaluate(() => {
      const st = window.characterStudio.getState();
      const ev = window.characterStudio.getLastEvaluation();
      const rig = ev.rig;
      const gf = (name) => rig?.joints?.find((j) => j.name === name)?.local_rotation || null;
      const hand = rig?.joints?.find((j) => j.name === 'mixamorig:RightHand');
      const leftHand = rig?.joints?.find((j) => j.name === 'mixamorig:LeftHand');
      const parts = ev.modular_parts || [];
      const sw = parts.find((p) => p.id === 'sword_proxy');
      const sh = parts.find((p) => p.id === 'shield_proxy');
      const dists = (part, j) => {
        if (!part?.positions?.length || !j?.posed_head) return null;
        const h = j.posed_head;
        let acc = 0, n = 0;
        for (let k = 0; k < Math.min(part.positions.length, 60); k += 3) {
          const dx = part.positions[k] - h[0], dy = part.positions[k+1] - h[1], dz = part.positions[k+2] - h[2];
          acc += Math.sqrt(dx*dx + dy*dy + dz*dz); n++;
        }
        return acc / Math.max(1, n);
      };
      return {
        playing: window.characterStudio.getAnimationState().playing,
        time: window.characterStudio.getAnimationState().time,
        gripMode: st.parts?.sword_proxy?.grip_mode,
        manual: st.parts?.sword_proxy?.grip_manual_pose?.joint_rotations_deg || {},
        wrist: gf('mixamorig:RightHand'), index1: gf('mixamorig:RightHandIndex1'),
        thumb2: gf('mixamorig:RightHandThumb2'),
        swordDistHand: dists(sw, hand),
        shieldDistHand: dists(sh, leftHand),
      };
    }));
    await sleep(160);
  }
  const manual = playSamples[0].manual;
  const qClose = (a, b) => {
    if (!a || !b) return false;
    const na = Math.hypot(...a) || 1, nb = Math.hypot(...b) || 1;
    const d = (a[0]*b[0] + a[1]*b[1] + a[2]*b[2] + a[3]*b[3]) / (na * nb);
    return Math.abs(d) > 0.9999;
  };
  const qNonIdentity = (q) => !!q && Math.hypot(q[0], q[1], q[2]) > 0.05;
  check('manual wrist/finger/thumb rotations survive Walking playback without drift',
    playSamples.every(s => s.playing && s.gripMode === 'manual' &&
      qClose(s.wrist, playSamples[0].wrist) && qNonIdentity(s.wrist) &&
      qClose(s.index1, playSamples[0].index1) && qNonIdentity(s.index1) &&
      qClose(s.thumb2, playSamples[0].thumb2) && qNonIdentity(s.thumb2) &&
      Object.keys(s.manual).length === Object.keys(manual).length) &&
    playSamples[0].time !== playSamples[3].time,
    JSON.stringify(playSamples.map(s => ({ t: +s.time.toFixed(3), wrist: s.wrist, index: s.index1, thumb: s.thumb2 }))));
  check('rigid sword/shield stay attached to their support joints during local playback',
    playSamples.every(s => s.swordDistHand > 0 && s.shieldDistHand > 0) &&
    Math.abs(playSamples[0].swordDistHand - playSamples[3].swordDistHand) < 0.02 &&
    Math.abs(playSamples[0].shieldDistHand - playSamples[3].shieldDistHand) < 0.02,
    JSON.stringify(playSamples.map(s => [s.swordDistHand, s.shieldDistHand])));
  await page.click('#anim-stop-btn'); await waitIdle(page);

  // export static + animated GLBs for independent Blender/GLB parity check
  const finalExportState = await page.evaluate(() => window.characterStudio.getState());
  const staticResp = await fetch(BASE + '/api/export?format=glb', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(finalExportState) });
  const staticBuf = Buffer.from(await staticResp.arrayBuffer());
  check('static GLB export succeeded for authored manual equipment state', staticResp.ok && staticBuf.length > 100000);
  const staticGlb = parseGlb(staticBuf);
  const animResp = await fetch(BASE + '/api/export?format=glb&animation=mixamo_walking&variant=in_place', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(finalExportState) });
  const animBuf = Buffer.from(await animResp.arrayBuffer());
  check('animated GLB export succeeded for authored manual equipment state', animResp.ok && animBuf.length > 100000);
  const animGlb = parseGlb(animBuf);
  const staticArtifact = path.join(OUT_ROOT, 'cs06u_authored_static.glb');
  const animArtifact = path.join(OUT_ROOT, 'cs06u_authored_walking.glb');
  const stateOut = path.join(OUT_ROOT, 'cs06u_authored_state.json');
  const stateArtifact = path.join(EVIDENCE_DIR, 'cs06u_authored_state.json');
  const stateJson = JSON.stringify(finalExportState, null, 2) + '\n';
  fs.writeFileSync(staticArtifact, staticBuf);
  fs.writeFileSync(animArtifact, animBuf);
  fs.writeFileSync(stateOut, stateJson);
  fs.writeFileSync(stateArtifact, stateJson);
  const nodes = staticGlb.json.nodes || [];
  const swordNode = nodes.find(n => n.name === 'Part:sword_proxy');
  const shieldNode = nodes.find(n => n.name === 'Part:shield_proxy');
  const gripMeta = staticGlb.json.asset?.extras?.equipment_grip_authoring || {};
  const animJointIdx = (name) => (animGlb.json.nodes || []).findIndex(n => n.name === name);
  const animChannels = (animGlb.json.animations?.[0]?.channels || []);
  const hasRotationChannel = (name) => animChannels.some(c => c.target?.node === animJointIdx(name) && c.target?.path === 'rotation');
  check('GLB metadata/export carries manual transform, manual joint set, support joint and animated rotation channels',
    swordNode?.extras?.instance?.grip_mode === 'manual' &&
    swordNode?.extras?.instance?.grip_manual_pose?.joint_rotations_deg?.['mixamorig:RightHandIndex1'] &&
    shieldNode?.extras?.support_joint === 'mixamorig:LeftHand' &&
    shieldNode?.extras?.instance?.attachment_params?.mode_offsets?.hand_gripped &&
    (gripMeta.manual_joints || []).includes('mixamorig:RightHand') &&
    hasRotationChannel('mixamorig:RightHand') &&
    hasRotationChannel('mixamorig:RightHandIndex1') &&
    hasRotationChannel('mixamorig:RightHandThumb2') &&
    hasRotationChannel('mixamorig:LeftHand'),
    JSON.stringify({ gripMeta, shieldSupport: shieldNode?.extras?.support_joint }));
  results.artifacts.staticGlb = path.relative(ROOT, staticArtifact);
  results.artifacts.animatedGlb = path.relative(ROOT, animArtifact);
  results.artifacts.state = path.relative(ROOT, stateArtifact);

  // 8. Matched multi-angle/closeup screenshots on dark elf authored state.
  await page.evaluate(() => { const t = document.querySelector('#toast'); if (t) t.hidden = true; });
  await ensureRight(page, false);
  await ensureLeft(page, false);
  const shots = [];
  for (const view of ['front', 'side', 'back', 'threeq']) {
    await page.click(`[data-view="${view}"]`); await sleep(200);
    const p = path.join(EVIDENCE_DIR, `dark_elf_manual_${view}.png`);
    await page.locator('#viewport').screenshot({ path: p });
    shots.push(path.relative(ROOT, p));
  }
  const vbox = await page.locator('#viewport canvas').boundingBox();
  await page.click('[data-view="front"]');
  await page.mouse.move(vbox.x + vbox.width * 0.42, vbox.y + vbox.height * 0.40);
  await page.mouse.wheel(0, -900); await sleep(300);
  await page.click('[data-view="threeq"]'); await sleep(220);
  const close = path.join(EVIDENCE_DIR, 'dark_elf_manual_closeup_3q.png');
  await page.locator('#viewport').screenshot({ path: close }); shots.push(path.relative(ROOT, close));
  await page.click('[data-view="front"]'); await sleep(220);
  const closeFront = path.join(EVIDENCE_DIR, 'dark_elf_manual_closeup_front.png');
  await page.locator('#viewport').screenshot({ path: closeFront }); shots.push(path.relative(ROOT, closeFront));
  await ensureLeft(page, true); await ensureRight(page, true);
  await page.locator('#equipment-authoring-section').scrollIntoViewIfNeeded(); await sleep(150);
  const uiShot = path.join(EVIDENCE_DIR, 'manual_authoring_ui.png');
  await page.screenshot({ path: uiShot }); shots.push(path.relative(ROOT, uiShot));
  // Additional forearm-strapped shield review views (close to forearm).
  await page.evaluate(() => window.characterStudio.selectEquipment('shield_proxy'));
  await page.selectOption('#authoring-mode-select', 'forearm_strapped'); await waitIdle(page);
  await page.click('#authoring-reset-support-btn'); await waitIdle(page);
  await setNum(page, '#authoring-sx', 10);
  await ensureLeft(page, false); await ensureRight(page, false);
  await page.click('#reset-camera'); await page.click('#frame-body'); await sleep(280);
  for (const view of ['front', 'side', 'back', 'threeq']) {
    await page.click(`[data-view="${view}"]`); await sleep(220);
    const p = path.join(EVIDENCE_DIR, `dark_elf_shield_forearm_${view}.png`);
    await page.locator('#viewport').screenshot({ path: p });
    shots.push(path.relative(ROOT, p));
  }
  results.artifacts.screenshots = shots;

  // 9. Reload / new page: load human female compatible recipe, apply saved preset, confirm recipes overrides.
  const page2 = await context.newPage();
  const errors2 = [];
  page2.on('pageerror', e => errors2.push(e.message));
  page2.on('console', m => { if (m.type() === 'error') errors2.push(m.text()); });
  await page2.goto(BASE + '/', { waitUntil: 'load' });
  await page2.waitForFunction(() => window.characterStudio?.isReady(), null, { timeout: 30000 });
  await loadRecipe(page2, RECIPE_HUMAN);
  await page2.evaluate(() => window.characterStudio.selectEquipment('sword_proxy'));
  await page2.evaluate(() => window.characterStudio.loadEquipmentPresets());
  await sleep(150);
  await page2.selectOption('#equipment-preset-select', expectedPresetId);
  await page2.click('#equipment-preset-apply-btn');
  await page2.waitForFunction(() => /Applied sword_proxy_sword_manual_review/.test(document.querySelector('#equipment-preset-status')?.textContent || ''), null, { timeout: 10000 }).catch(() => {});
  await waitIdle(page2);
  const humanPart = await partState(page2, 'sword_proxy');
  check('saved item preset reloads and applies to compatible human female character while keeping character tint/visibility',
    humanPart.grip_mode === 'manual' &&
    humanPart.preset_ref?.preset_id === expectedPresetId &&
    JSON.stringify(humanPart.grip_manual_pose.joint_rotations_deg['mixamorig:RightHandThumb2']) === JSON.stringify([15, 0, 20]) &&
    humanPart.tint === '#ADC2DA' && humanPart.visible === true &&
    Math.abs(humanPart.adjustment.offset_m[0] - 0.005) < 1e-6 &&
    Math.abs(humanPart.adjustment.rotation_deg[2] - 6) < 1e-6 &&
    humanPart.grip_manual_pose.joint_rotations_deg['mixamorig:RightHand'] &&
    errors2.length === 0,
    JSON.stringify({ tint: humanPart.tint, preset_ref: humanPart.preset_ref, errs: errors2 }));
  // Character override remains separate from stored shared preset.
  await page2.evaluate(() => window.characterStudio.selectEquipment('sword_proxy'));
  await page2.selectOption('#authoring-digit-select', 'index');
  await page2.selectOption('#authoring-joint-select', 'mixamorig:RightHandIndex1');
  await page2.fill('#authoring-jx', '48'); await page2.fill('#authoring-jy', '0'); await page2.fill('#authoring-jz', '0');
  await page2.click('#authoring-set-joint-btn'); await waitIdle(page2);
  const presetAfterCharEdit = (await (await fetch(BASE + '/api/equipment-presets')).json()).presets.find(p => p.preset_id === expectedPresetId);
  const humanEdited = await partState(page2, 'sword_proxy');
  check('character-specific edit stays in recipe and does not mutate shared item preset',
    JSON.stringify(humanEdited.grip_manual_pose.joint_rotations_deg['mixamorig:RightHandIndex1']) === JSON.stringify([48, 0, 0]) &&
    JSON.stringify(presetAfterCharEdit.grip.manual_pose.joint_rotations_deg['mixamorig:RightHandIndex1']) === JSON.stringify([55, 5, -5]),
    JSON.stringify({ recipe: humanEdited.grip_manual_pose.joint_rotations_deg['mixamorig:RightHandIndex1'], preset: presetAfterCharEdit.grip.manual_pose.joint_rotations_deg['mixamorig:RightHandIndex1'] }));
  // Walking playback on human proportions retains manual grip.
  await page2.click('#anim-play-btn');
  await page2.waitForFunction(() => window.characterStudio.getAnimationState().playing, null, { timeout: 20000 });
  await sleep(350);
  const humanPlay = await page2.evaluate(() => {
    const ev = window.characterStudio.getLastEvaluation();
    const j = ev.rig?.joints?.find((x) => x.name === 'mixamorig:RightHandIndex1');
    return { playing: window.characterStudio.getAnimationState().playing, q: j?.local_rotation, mode: window.characterStudio.getState().parts.sword_proxy.grip_mode };
  });
  await page2.click('#anim-stop-btn'); await waitIdle(page2);
  const hq = humanPlay.q;
  check('manual edit survives Walking on human female proportions',
    humanPlay.playing && humanPlay.mode === 'manual' && !!hq && Math.abs(hq[3]) > 0.2 &&
    Math.abs(hq[3]) < 0.999 && Math.hypot(hq[0], hq[1], hq[2]) > 0.05,
    JSON.stringify(humanPlay));
  await page2.close();

  // 10. Legacy recipe still loads with cloak/cloth explicit and old semantics preserved.
  const page3 = await context.newPage();
  const errors3 = [];
  page3.on('pageerror', e => errors3.push(e.message));
  page3.on('console', m => { if (m.type() === 'error') errors3.push(m.text()); });
  await page3.goto(BASE + '/', { waitUntil: 'load' });
  await page3.waitForFunction(() => window.characterStudio?.isReady(), null, { timeout: 30000 });
  await loadRecipe(page3, RECIPE_OLD);
  await waitIdle(page3);
  const legacy = await page3.evaluate(() => {
    const st = window.characterStudio.getState();
    return {
      hasCloak: !!st.parts?.knee_cloak && st.parts.knee_cloak.visible === true,
      cloakChecked: !!document.querySelector('#modular-part-knee_cloak-equip')?.checked,
      clothEnabled: st.cloth?.enabled === true,
      clothChecked: !!document.querySelector('#cloth-enabled')?.checked,
      dynamicsEnabled: st.dynamics?.enabled === true,
      errs: [],
    };
  });
  check('existing CS-06R recipe preserves cloak, cloth opt-in and dynamics state',
    legacy.hasCloak && legacy.cloakChecked && legacy.clothEnabled && legacy.clothChecked && legacy.dynamicsEnabled && errors3.length === 0,
    JSON.stringify({ ...legacy, errs: errors3 }));
  await page3.close();

  // 11. persistence of preset store across server reload is covered by Rust test/file; verify GET list/warnings.
  const presetsNow = await (await fetch(BASE + '/api/equipment-presets')).json();
  check('preset store lists saved preset with shared item identity and character overrides location',
    presetsNow.equipment_presets === true && presetsNow.shared_item_presets === true &&
    presetsNow.presets.some(p => p.preset_id === expectedPresetId && p.preset_revision === 1) &&
    presetsNow.presets.some(p => p.preset_id === shieldPresetId && p.preset_revision === 1) &&
    (presetsNow.warnings || []).length === 0,
    JSON.stringify({ count: presetsNow.presets.length, warnings: presetsNow.warnings }));

  results.metrics.preset_id = expectedPresetId;
  results.metrics.preset_file_sha256 = sha256(fs.readFileSync(path.join(PRESET_DIR, `${expectedPresetId}.json`)));
  results.metrics.static_glb_bytes = staticBuf.length;
  results.metrics.animated_glb_bytes = animBuf.length;
  results.metrics.console_errors = consoleErrors;
  results.metrics.expected_422_rejections = expected422.length;
  results.metrics.request_count = networkRequests.length;
  check('no console/page errors during full manual authoring workflow', consoleErrors.length === 0, consoleErrors.join(' | '));
  await page.close();
  await browser.close();
  results.ok = results.checks.every(c => c.ok);
  results.check_count = results.checks.length;
  const outPath = path.join(EVIDENCE_DIR, 'manual_authoring_verification.json');
  fs.writeFileSync(outPath, JSON.stringify(results, null, 2) + '\n');
  console.log('CS-06U MANUAL AUTHORING CHECKS PASSED', results.check_count, 'evidence', path.relative(ROOT, outPath));
}

async function fillTransform(page, offsets, rot) {
  for (const [sel, v] of [['#authoring-tx', offsets[0]], ['#authoring-ty', offsets[1]], ['#authoring-tz', offsets[2]],
    ['#authoring-rx', rot[0]], ['#authoring-ry', rot[1]], ['#authoring-rz', rot[2]]]) {
    await setNum(page, sel, v);
  }
}

main().catch((err) => { console.error(err); try { results.errors = String(err.stack || err); } catch (_) {} process.exit(1); });
