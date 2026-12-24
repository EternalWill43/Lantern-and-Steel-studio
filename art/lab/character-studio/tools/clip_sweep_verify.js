#!/usr/bin/env node
/* Headless check of Equipment Studio's clip list and sweep, and of Animation
 * Studio's arm clearance. Same setup as combat_layers_verify.js:
 *
 *   CHROME=/path/to/chrome-or-edge node clip_sweep_verify.js [url] [out-dir]
 *
 * Writes corrected and source poses side by side, and one shot of each page. */
'use strict';
const fs = require('fs');
const path = require('path');
const { launch, url, out } = require('./combat_layers_verify.js');

/** Runs in the page: `rows` of poses into one sheet, a canvas grab at a time. */
async function drawSheet(rows) {
  const W = 260, H = 340, frame = () => new Promise((r) => { requestAnimationFrame(() => requestAnimationFrame(r)); });
  const sheet = document.createElement('canvas');
  sheet.width = W * Math.max(...rows.map((r) => r.times.length));
  sheet.height = H * rows.length;
  const g = sheet.getContext('2d'), page = window.__equipmentStudio;
  for (const [y, row] of rows.entries()) {
    page.setView(row.view);
    for (const [x, time] of row.times.entries()) {
      await page.selectClip(row.clip, { time, playing: false });
      await frame();
      const { renderer, scene, camera } = page.state;
      renderer.render(scene, camera);
      const src = renderer.domElement, w = (src.height * W) / H;
      g.drawImage(src, (src.width - w) / 2, 0, w, src.height, x * W, y * H, W, H);
      g.fillStyle = '#ffd46a';
      g.font = '13px sans-serif';
      g.fillText(`${row.clip} ${time.toFixed(2)} s`, x * W + 6, y * H + 16);
    }
  }
  return sheet.toDataURL('image/jpeg', 0.85).split(',')[1];
}

const WALK = [0, 0.23, 0.47, 0.7], SWING = [0.13, 0.27, 0.33, 0.6];
const rows = (walkView, clips) => clips.map(([clip, times]) => ({ clip, times, view: walkView }));

(async () => {
  const page = await launch();
  const { send } = page;
  const checks = [];
  const check = (name, ok, detail) => { checks.push({ name, ok: !!ok, detail }); console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}: ${JSON.stringify(detail)}`); };
  const run = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  const until = async (expression, ms = 120000) => {
    const end = Date.now() + ms;
    while (!(await run(expression))) {
      if (Date.now() > end) throw new Error(`timed out: ${expression}`);
      await new Promise((r) => { setTimeout(r, 100); });
    }
  };
  const save = (name, data) => fs.writeFileSync(path.join(out, name), Buffer.from(data, 'base64'));
  const shot = async (name) => save(name, (await send('Page.captureScreenshot', { format: 'jpeg', quality: 80 })).data);

  try {
    await send('Runtime.enable');
    await send('Page.enable');
    await send('Emulation.setDeviceMetricsOverride', { width: 1500, height: 950, deviceScaleFactor: 1, mobile: false });

    await send('Page.navigate', { url: `${url}/equipment-studio?clip=seq_bash_combo&time=0.8&paused=1` });
    await until('!!window.__equipmentStudio?.state.clipTracks.has("seq_bash_combo")');
    const list = await run(`(() => {
      const s = document.getElementById('es-clip-select');
      return { groups: [...s.querySelectorAll('optgroup')].map((g) => [g.label, g.children.length]), chosen: s.value,
        loaded: [...window.__equipmentStudio.state.clipTracks.keys()], note: document.getElementById('es-clip-note').textContent };
    })()`);
    check('clips are grouped and only the chosen one is fetched', list.groups.length >= 5 && list.chosen === 'seq_bash_combo' && list.loaded.length === 5, list);
    await run(`window.__equipmentStudio.selectClip('walk', { time: 0.23, playing: false }).then(() => true)`);
    const note = await run('document.getElementById("es-clip-note").textContent');
    check('the walk says how far the arms are held out', /Arms held out.*left .*°, right .*°/.test(note), note);
    // Do not write the report to disk.
    await run('HTMLAnchorElement.prototype.click = () => {}');
    await run('document.getElementById("es-sweep").click()');
    await until('!document.getElementById("es-sweep").disabled');
    const summary = await run('document.getElementById("es-analysis").innerText');
    check('the sweep summary is readable', /sample/.test(summary) && !/cuts the|undefined|NaN/.test(summary), summary);
    await run('document.getElementById("es-analysis").scrollIntoView({ block: "center" })');
    await shot('equipment-studio.jpg');
    save('walk-front.jpg', await run(`(${drawSheet})(${JSON.stringify(rows('front', [['walk_source', WALK], ['walk', WALK]]))})`));
    save('attack.jpg', await run(`(${drawSheet})(${JSON.stringify(rows('front', [['sword_attack_source', SWING], ['sword_attack', SWING]]))})`));

    await send('Page.navigate', { url: `${url}/animation-studio` });
    await until('window.animationStudio?.isReady() && !!window.animationStudio.getArmTurns()');
    const turns = await run('window.animationStudio.getArmTurns()');
    check('arm turns arrive for every walk and the attack', turns.walks.length === 10 && Object.keys(turns.clip_turns).length === 11, turns.walks.map((w) => [w.clip, w.arms.map((a) => +a.out_deg.toFixed(1))]));
    const arm = async (on) => { await run(`void window.animationStudio.setArmsClear(${on})`); return run('document.getElementById("studio-arms-clear").checked'); };
    check('the arms can be switched to the stored clip and back', !(await arm(false)) && (await arm(true)), await run('document.getElementById("studio-arms-clear").parentElement.title'));
    await shot('animation-studio.jpg');
    check('no page errors', page.errors.length === 0, [...new Set(page.errors)].slice(0, 3));
  } finally {
    await page.close();
  }
  fs.writeFileSync(path.join(out, 'checks.json'), `${JSON.stringify(checks, null, 2)}\n`);
  console.log(`images and checks.json in ${out}`);
  process.exit(checks.every((c) => c.ok) ? 0 : 1);
})().catch((e) => { console.error(e); process.exit(1); });
