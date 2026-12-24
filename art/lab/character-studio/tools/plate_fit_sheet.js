#!/usr/bin/env node
/* Headless picture check of the full plate kit in Equipment Studio. Same setup
 * as combat_layers_verify.js:
 *
 *   CHROME=/path/to/chrome-or-edge node plate_fit_sheet.js [url] [out-dir] [body,...]
 *
 * Dresses each body from the recipe files on disk and draws a row of guard,
 * look and attack poses for it. Changes the running Studio's session, so give
 * it a Studio of its own. */
'use strict';
const fs = require('fs');
const path = require('path');
const { launch, url, out } = require('./combat_layers_verify.js');

const ROOT = path.join(__dirname, '../../../..');
const FIXTURES = path.join(ROOT, 'tools/character-studio/assets/equipment_studio');
const read = (...p) => fs.readFileSync(path.join(...p), 'utf8');
const KIT = { torso: 'tailored_linen', legs: 'tailored_trousers', feet: 'tailored_boots', sleeves: 'tailored_sleeves', bracers: 'tailored_bracers',
  cuirass: 'fitted_cuirass', shoulders: 'fitted_pauldrons', forearms: 'fitted_vambraces', shins: 'fitted_greaves', head: 'fitted_helmet' };
const preset = (name, macro) => {
  const c = JSON.parse(read(ROOT, `art/lab/character-studio/presets/${name}.json`));
  Object.assign(c.macro, macro);
  return JSON.stringify(c);
};
const BODIES = {
  owner: () => read(FIXTURES, 'owner_dark_elf_female.json'),
  female: () => preset('human_female', {}),
  'heavy-female': () => preset('human_female', { weight: 0.75 }),
  male: () => preset('human_male', {}),
};
// Clip, seconds, turn, tilt, distance, height looked at.
const SHOTS = [
  ['loco_guard_idle', 0, 0.35, 0.05, 2.6, 1.05], ['loco_guard_idle', 0, 2.8, 0.05, 2.6, 1.05], ['walk', 0.23, 0, 0.05, 3.7, 0.9],
  ['sword_attack', 0.27, 0.2, 0.05, 2.6, 1.05], ['sword_attack', 0.33, 0.2, 0.05, 2.6, 1.05], ['loco_guard_idle', 0, 0, 0.1, 1.2, 1.5], ['loco_guard_idle', 0, 1.2, 0.1, 1.2, 1.4],
];

/** Runs in the page: one row of shots. */
async function drawRow(label, shots) {
  const W = 260, H = 340, page = window.__equipmentStudio, { state } = page;
  const frame = () => new Promise((r) => { requestAnimationFrame(() => requestAnimationFrame(r)); });
  const sheet = document.createElement('canvas');
  sheet.width = W * shots.length;
  sheet.height = H;
  const g = sheet.getContext('2d');
  for (const [x, [clip, time, yaw, pitch, dist, height]] of shots.entries()) {
    await page.selectClip(clip, { time, playing: false });
    Object.assign(state.cam, { yaw, pitch, dist });
    state.cam.target.set(0, height, 0);
    await frame();
    state.renderer.render(state.scene, state.camera);
    const src = state.renderer.domElement, w = (src.height * W) / H;
    g.drawImage(src, (src.width - w) / 2, 0, w, src.height, x * W, 0, W, H);
    g.fillStyle = '#ffd46a';
    g.font = '13px sans-serif';
    g.fillText(`${label}: ${clip} ${time.toFixed(2)} s`, x * W + 6, 16);
  }
  return sheet.toDataURL('image/jpeg', 0.85).split(',')[1];
}

(async () => {
  const page = await launch();
  const post = async (where, body) => {
    const r = await fetch(`${url}/api/equipment-studio/${where}`, { method: 'POST', body, headers: { 'Content-Type': 'application/json' } });
    const v = await r.json();
    if (!r.ok) throw new Error(`${where}: ${v.error?.message}`);
    return v;
  };
  const run = async (expression) => {
    const r = await page.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  try {
    await page.send('Runtime.enable');
    await page.send('Page.enable');
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1500, height: 950, deviceScaleFactor: 1, mobile: false });
    for (const [slot, file] of Object.entries(KIT)) {
      await post('pieces/apply', JSON.stringify({ slot, recipe_text: read(FIXTURES, 'fixtures', `${file}.json`), equipped: true }));
    }
    for (const body of (process.argv[4] || Object.keys(BODIES).join()).split(',')) {
      await post('character/import', BODIES[body]());
      await page.send('Page.navigate', { url: `${url}/equipment-studio?paused=1` });
      const end = Date.now() + 120000;
      await new Promise((r) => { setTimeout(r, 500); });
      while (!(await run('!!window.__equipmentStudio?.state.clipTracks.size'))) {
        if (Date.now() > end) throw new Error('page did not load');
        await new Promise((r) => { setTimeout(r, 100); });
      }
      const file = path.join(out, `plate-${body}.jpg`);
      fs.writeFileSync(file, Buffer.from(await run(`(${drawRow})(${JSON.stringify(body)}, ${JSON.stringify(SHOTS)})`), 'base64'));
      console.log(file);
    }
    if (page.errors.length) throw new Error(page.errors[0]);
  } finally {
    await page.close();
  }
  process.exit(0);
})().catch((e) => { console.error(e); process.exit(1); });
