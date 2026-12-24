#!/usr/bin/env node
/* Headless check of the Animation Studio "Combat layers" panel.
 *
 *   CHROME=/path/to/chrome-or-edge node combat_layers_verify.js [url] [out-dir]
 *
 * Needs a running Studio, Node 22+ and any Chromium browser; no npm packages
 * and no visible window. Drives real mouse and key events, checks what the
 * page does with them and writes screenshots plus pose sheets to out-dir.
 * WEB_DIR=tools/character-studio/web serves page files from disk instead of
 * the copies embedded in the running binary. */
'use strict';
const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const url = process.argv[2] || 'http://127.0.0.1:8787';
const out = path.resolve(process.argv[3] || path.join(os.tmpdir(), 'combat-layers-verify'));
const chrome = process.env.CHROME;
if (!chrome) { console.error('Set CHROME to a Chromium, Chrome or Edge executable.'); process.exit(2); }
fs.mkdirSync(out, { recursive: true });

const FILES = {
  '/animation-studio': ['animation_studio.html', 'text/html'], '/animation-studio.js': ['animation_studio.js', 'text/javascript'],
  '/combat-layers.js': ['combat_layers.js', 'text/javascript'], '/pose-compose.js': ['pose_compose.js', 'text/javascript'],
  '/studio.css': ['studio.css', 'text/css'],
};

async function launch() {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'combat-layers-chrome-'));
  const args = ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', '--mute-audio',
    '--enable-unsafe-swiftshader', '--window-size=1500,950', 'about:blank'];
  const proc = spawn(chrome, args, { windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'] });
  const ws = await new Promise((resolve, reject) => {
    let text = '';
    proc.stderr.on('data', (d) => { text += d; const m = /ws:\/\/\S+/.exec(text); if (m) resolve(m[0]); });
    proc.on('exit', () => reject(new Error(`browser exited: ${text}`)));
    setTimeout(() => reject(new Error('browser did not start')), 30000).unref();
  });
  const http = `http://${new URL(ws).host}`;
  const target = (await (await fetch(`${http}/json`)).json()).find((t) => t.type === 'page');
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((r) => { socket.onopen = r; });
  let id = 0;
  const waiting = new Map(), errors = [];
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    waiting.set(++id, { resolve, reject, method });
    socket.send(JSON.stringify({ id, method, params }));
  });
  socket.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) {
      const w = waiting.get(m.id); waiting.delete(m.id);
      if (m.error) w.reject(new Error(`${w.method}: ${m.error.message}`)); else w.resolve(m.result);
    } else if (m.method === 'Runtime.exceptionThrown') {
      const d = m.params.exceptionDetails;
      errors.push(d.exception?.description || d.text);
    } else if (m.method === 'Fetch.requestPaused') {
      const file = FILES[new URL(m.params.request.url).pathname];
      const { requestId } = m.params;
      if (!file) { send('Fetch.continueRequest', { requestId }); return; }
      send('Fetch.fulfillRequest', { requestId, responseCode: 200, responseHeaders: [{ name: 'Content-Type', value: file[1] }],
        body: fs.readFileSync(path.join(process.env.WEB_DIR, file[0])).toString('base64') });
    }
  };
  const close = async () => {
    const gone = new Promise((r) => proc.on('exit', r));
    await send('Browser.close').catch(() => {});
    await gone;
    fs.rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  };
  return { send, errors, close };
}

/** Runs in the page: draw poses of one sequence into a single sheet. */
async function drawSheet(job) {
  const host = window.animationStudioHost, v = host.studio.viewer, c = window.combatLayers;
  const W = 250, H = 330, across = 6;
  c.setCamera('orbit');
  const sheet = document.createElement('canvas');
  sheet.width = W * Math.min(job.times.length, across);
  sheet.height = H * job.views.length * Math.ceil(job.times.length / across);
  const g = sheet.getContext('2d');
  c.selectSequence(job.sequence, false, job.move || null);
  job.times.forEach((t, i) => {
    c.seekSequence(t);
    job.views.forEach((yaw, k) => {
      Object.assign(v.cam, { yaw, pitch: 0.08, dist: 3.7 });
      v.cam.target.set(0, 0.9, 0);
      host.updateCamera();
      host.evaluateAndRender(false);
      v.renderer.render(v.scene, v.camera);
      const src = v.renderer.domElement, w = (src.height * W) / H;
      const x = (i % across) * W, y = (Math.floor(i / across) * job.views.length + k) * H;
      g.drawImage(src, (src.width - w) / 2, 0, w, src.height, x, y, W, H);
      g.fillStyle = '#ffd46a';
      g.font = '14px sans-serif';
      const h = c.getState().runtime.history;
      g.fillText(`${t.toFixed(2)} ${h[h.length - 1].state}`, x + 4, y + 16);
    });
  });
  return sheet.toDataURL('image/png').split(',')[1];
}

const THREE_QUARTER = -0.7, SIDE = 1.57, BACK = Math.PI;
const SHEETS = [
  { name: 'block-swing-recover', sequence: 'block_swing_recover', views: [THREE_QUARTER, SIDE], times: [0.3, 0.62, 1.2, 1.5, 1.62, 1.78, 1.88, 1.95, 2.03, 2.15, 2.3, 3] },
  { name: 'bash-combo', sequence: 'bash_combo', views: [THREE_QUARTER, SIDE], times: [0.55, 0.68, 0.8, 1.65, 1.78, 1.9, 2.0, 2.1, 2.3, 2.65, 2.85, 2.95] },
  { name: 'block-hit-riposte', sequence: 'block_hit_riposte', views: [THREE_QUARTER, SIDE], times: [0.6, 0.78, 1.0, 2.05, 2.15, 2.3] },
  { name: 'parry-heavy', sequence: 'parry_heavy', views: [THREE_QUARTER, SIDE], times: [0.5, 0.62, 1.2, 1.35, 1.48, 1.6] },
  { name: 'stance-shift', sequence: 'stance_shift', views: [THREE_QUARTER, SIDE], times: [1.0, 1.2, 1.4, 1.6, 1.8, 2.0, 2.2, 2.4, 2.6, 2.8, 3.4, 5.6] },
  { name: 'look-sweep', sequence: 'look_sweep', views: [0, BACK, SIDE], times: [0.3, 1.0, 1.8, 2.7, 3.5, 4.9] },
  { name: 'guarded-strafe', sequence: 'look_sweep', move: [1, 0], views: [0, SIDE], times: [0.2, 0.3, 0.4, 4.5, 4.6, 4.7] },
];

module.exports = { launch, url, out };
if (require.main === module) (async () => {
  const page = await launch();
  const { send } = page;
  const checks = [];
  const check = (name, ok, detail) => { checks.push({ name, ok: !!ok, detail }); console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}: ${JSON.stringify(detail)}`); };
  const run = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  const wait = (ms) => new Promise((r) => { setTimeout(r, ms); });
  const until = async (expression, ms = 60000) => {
    const end = Date.now() + ms;
    while (!(await run(expression))) { if (Date.now() > end) throw new Error(`timed out: ${expression}`); await wait(100); }
  };
  const state = () => run('window.combatLayers.getState()');
  const current = async () => (await state()).runtime.history.at(-1).state;
  const key = (type, code, k) => send('Input.dispatchKeyEvent', { type, code, key: k });
  const mouse = (type, x, y, button = 'none', buttons = 0) => send('Input.dispatchMouseEvent', { type, x, y, button, buttons, clickCount: button === 'none' ? 0 : 1 });
  const shot = async (name) => fs.writeFileSync(path.join(out, `${name}.png`), Buffer.from((await send('Page.captureScreenshot')).data, 'base64'));

  try {
    await send('Runtime.enable');
    await send('Page.enable');
    await send('Emulation.setDeviceMetricsOverride', { width: 1500, height: 950, deviceScaleFactor: 1, mobile: false });
    if (process.env.WEB_DIR) await send('Fetch.enable', { patterns: Object.keys(FILES).map((p) => ({ urlPattern: `*${p}` })) });
    await send('Page.navigate', { url: `${url}/animation-studio` });
    await until('window.animationStudio?.isReady() && !!window.combatLayers', 120000);
    const before = await run('document.querySelectorAll("canvas").length');
    // Pointer lock never settles without a window, so this drives the drag
    // fallback. Capturing the mouse needs a check in a visible browser.
    await run('void (Element.prototype.requestPointerLock = () => Promise.reject(new Error("no window")))');
    await run('document.getElementById("cl-toggle").click()');
    await until('window.combatLayers.getState().active');
    await wait(1500);
    check('preview enters in combat stance', await current() === 'guard', { state: await current(), canvases: before });
    await shot('panel');
    const wide = await run('(() => { const s = document.querySelector(".studio-left .panel-scroll"), right = s.getBoundingClientRect().left + s.clientWidth; return [...document.getElementById("combat-layers-section").querySelectorAll("*")].filter((e) => e.getBoundingClientRect().right > right + 1).slice(0, 4).map((e) => `${e.tagName} ${e.id} in ${e.parentElement.className}: ${e.textContent.slice(0, 40)}`); })()');
    check('panel controls fit its width', wide.length === 0, wide);

    // Mouse look by dragging, with real pointer events.
    const box = await run('(() => { const r = document.getElementById("studio-viewport").getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()');
    const [x, y] = box;
    await mouse('mousePressed', x, y, 'left', 1);
    for (let i = 1; i <= 10; i++) await mouse('mouseMoved', x + i * 25, y - i * 10, 'left', 1);
    await mouse('mouseReleased', x + 250, y - 100, 'left', 0);
    await wait(700);
    let s = await state();
    check('mouse right and up turns the look right and up', s.look[0] > 5 && s.look[1] > 2, s.look);
    check('aim spreads over spine, neck and head', s.aim.length >= 5 && s.aim.every((a) => a.yaw_deg >= 0), s.aim.map((a) => [a.joint, +a.yaw_deg.toFixed(1), +a.pitch_deg.toFixed(1)]));
    check('feet stay put for a small look', Math.abs(s.runtime.body_yaw.x) < 1, s.runtime.body_yaw.x);
    await shot('look');

    // Walk, block, swing with real keys.
    await run('window.combatLayers.setInput({ look: [0, 0] })');
    await key('keyDown', 'KeyW', 'w');
    await wait(900);
    s = await state();
    check('W walks forward in guarded steps', s.runtime.position[1] > 0.3 && s.runtime.stance.x > 0.99, s.runtime.position);
    await key('keyDown', 'KeyF', 'f');
    await wait(500);
    check('F raises and holds the shield', await current() === 'block_hold', await current());
    await shot('block-walking');
    // Record every state the page passes through, frame by frame.
    await run(`(() => {
      const seen = window.seenStates = [];
      const look = () => {
        const s = window.combatLayers.getState(), id = s.runtime.history.at(-1).state;
        if (seen.at(-1)?.[0] !== id) seen.push([id, s.runtime.position[1]]);
        if (seen.length < 5) requestAnimationFrame(look);
      };
      look();
    })()`);
    await key('keyDown', 'Digit1', '1');
    await key('keyUp', 'KeyF', 'f');
    await until('window.seenStates.at(-1)[0] === "guard"', 5000);
    const seen = await run('window.seenStates');
    check('attacking lowers the shield, swings and returns to guard', seen.map((e) => e[0]).join() === 'block_hold,open_light,swing_light_1,guard', seen.map((e) => e[0]));
    check('the walk continues underneath', seen.every((e, i) => !i || e[1] > seen[i - 1][1] + 0.005), seen.map((e) => +e[1].toFixed(2)));
    await key('keyUp', 'KeyW', 'w');

    // Turning past the cone brings the feet round.
    await run('window.combatLayers.setInput({ look: [90, 0] })');
    await wait(1500);
    s = await state();
    check('a wide look turns the feet', Math.abs(s.runtime.body_yaw.x - 90) < 6, s.runtime.body_yaw.x);

    // Masks and JSON edits.
    const edit = await run(`(async () => {
      const box = document.getElementById('cl-json'), m = JSON.parse(box.value);
      m.states.guard.tracks.main_hand.clip_id = 'act_block_hold';
      box.value = JSON.stringify(m);
      const bad = await window.combatLayers.applyJson(), text = document.getElementById('cl-json-status').textContent;
      m.states.guard.tracks.main_hand.clip_id = 'act_guard_idle';
      m.aim.max_yaw_deg = 60;
      box.value = JSON.stringify(m);
      const good = await window.combatLayers.applyJson();
      return { bad, text, good, yaw: window.combatLayers.getModel().aim.max_yaw_deg };
    })()`);
    check('a bad model is rejected with its reason, a good one applies', !edit.bad && /does not declare/.test(edit.text) && edit.good && edit.yaw === 60, edit);
    await run('document.getElementById("cl-json-reset").click()');

    for (const job of SHEETS) {
      fs.writeFileSync(path.join(out, `${job.name}.png`), Buffer.from(await run(`(${drawSheet})(${JSON.stringify(job)})`), 'base64'));
    }
    const perf = await run(`(() => {
      const Q = window.LASPoseCompose, c = window.combatLayers, { studio } = window.animationStudioHost;
      c.selectSequence('bash_combo', false, [0, 1]);
      let t = performance.now();
      for (let i = 0; i < 400; i++) studio.layers.frame();
      return { compose_ms: (performance.now() - t) / 400 };
    })()`);
    check('composing a frame is cheap', perf.compose_ms < 2, perf);

    await run('document.getElementById("cl-toggle").click()');
    await until('!window.combatLayers.getState().active');
    await wait(800);
    await shot('after-leaving');
    check('no page errors', page.errors.length === 0, [...new Set(page.errors)].slice(0, 3));
  } finally {
    await page.close();
  }
  fs.writeFileSync(path.join(out, 'checks.json'), `${JSON.stringify(checks, null, 2)}\n`);
  console.log(`images and checks.json in ${out}`);
  process.exit(checks.every((c) => c.ok) ? 0 : 1);
})().catch((e) => { console.error(e); process.exit(1); });
