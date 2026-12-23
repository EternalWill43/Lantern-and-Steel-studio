#!/usr/bin/env bun
/* CS-06U headed-browser performance audit.
 *
 * Requires a real X display and hardware WebGL (not headless/SwiftShader).
 * Launches one headed Chromium instance with remote debugging, verifies the
 * served build/asset identity, loads a recipe, and records clean rAF frame
 * intervals plus CDP counters for matched Character Studio scenarios.
 * Optional CPU allocation/sampling profiles and Chrome trace events are
 * recorded outside the clean walking measurement so they do not distort the
 * reported FPS.
 */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { spawn, execSync } = require('child_process');
const pw = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');

const ROOT = process.env.LAS_ROOT || '/run/media/zach/Games/lantern-and-steel';
const BASE = process.env.CS06U_PERF_URL || 'http://127.0.0.1:8787';
const LABEL = process.env.CS06U_PERF_LABEL || 'audit';
const RECIPE = process.env.CS06U_PERF_RECIPE || 'art/preview/character-studio/cs06r/dark_elf_corrected.json';
const OUT = process.env.CS06U_PERF_OUT || path.join(ROOT, 'art/lab/character-studio/out/cs06u/perf', `${LABEL}.json`);
const SHOTS = process.env.CS06U_PERF_SHOTS || path.join(ROOT, 'art/preview/character-studio/cs06u/perf');
const DURATION = Number(process.env.CS06U_PERF_DURATION || 3000);
const CHROMIUM = process.env.CHROMIUM_PATH || '/usr/lib/chromium/chromium';
const DISPLAY = process.env.CS06U_DISPLAY || process.env.DISPLAY || ':0';
const PORT = Number(process.env.CS06U_CDP_PORT || (9400 + (process.pid % 300)));
const SKIP_VARIANTS = process.env.CS06U_PERF_SKIP_VARIANTS === '1';

fs.mkdirSync(path.dirname(OUT), { recursive: true });
fs.mkdirSync(SHOTS, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function sha256File(p) {
  return crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex');
}
function cmd(c, fallback = null) {
  try { return execSync(c, { encoding: 'utf8', timeout: 5000 }).trim(); } catch (_) { return fallback; }
}
function stats(intervals) {
  const d = intervals.filter((x) => Number.isFinite(x) && x > 0).sort((a, b) => a - b);
  if (!d.length) return { frames: 0, fps: 0, mean_ms: 0, p50_ms: 0, p95_ms: 0, p99_ms: 0, max_ms: 0 };
  const p = (q) => d[Math.min(d.length - 1, Math.floor((d.length - 1) * q))];
  const sum = d.reduce((a, b) => a + b, 0);
  return {
    frames: d.length,
    fps: +(d.length / (sum / 1000)).toFixed(2),
    mean_ms: +(sum / d.length).toFixed(2),
    p50_ms: +p(0.5).toFixed(2),
    p95_ms: +p(0.95).toFixed(2),
    p99_ms: +p(0.99).toFixed(2),
    max_ms: +d[d.length - 1].toFixed(2),
  };
}
async function httpHash(url) {
  const r = await fetch(url);
  const b = Buffer.from(await r.arrayBuffer());
  return { status: r.status, bytes: b.length, sha256: crypto.createHash('sha256').update(b).digest('hex') };
}
function summarizeTrace(events) {
  const groups = new Map();
  for (const e of events) {
    if (e.ph !== 'X' || !Number.isFinite(e.dur)) continue;
    if (!/Layout|AnimationFrame|Script|FunctionCall|Paint|Raster|Draw|Composite|Update|Evaluate|Style|GC|Parse|Compile|MessageLoop|Task/.test(e.name)) continue;
    const g = groups.get(e.name) || { name: e.name, count: 0, total_ms: 0, max_ms: 0 };
    g.count++;
    g.total_ms += e.dur / 1000;
    g.max_ms = Math.max(g.max_ms, e.dur / 1000);
    groups.set(e.name, g);
  }
  return [...groups.values()].map((g) => ({
    name: g.name, count: g.count, total_ms: +g.total_ms.toFixed(2), max_ms: +g.max_ms.toFixed(2),
  })).sort((a, b) => b.total_ms - a.total_ms).slice(0, 20);
}
function summarizeCpuProfile(profile) {
  const nodes = profile.nodes || [];
  const idToNode = new Map(nodes.map((n) => [n.id, n]));
  const byFn = new Map();
  const samples = profile.samples || [];
  const deltas = profile.timeDeltas || [];
  for (let i = 0; i < samples.length; i++) {
    const n = idToNode.get(samples[i]);
    if (!n) continue;
    const cf = n.callFrame || {};
    const url = (cf.url || '').split('/').pop();
    const key = `${cf.functionName || '(anonymous)'} @ ${url}:${(cf.lineNumber || 0) + 1}`;
    const o = byFn.get(key) || { fn: cf.functionName || '(anon)', url, line: (cf.lineNumber || 0) + 1, ms: 0, samples: 0 };
    o.ms += (deltas[i] || 0) / 1000;
    o.samples++;
    byFn.set(key, o);
  }
  return [...byFn.values()].sort((a, b) => b.ms - a.ms).slice(0, 25)
    .map((o) => ({ ...o, ms: +o.ms.toFixed(2) }));
}
function summarizeAllocationProfile(profile) {
  const byFn = new Map();
  const visit = (node) => {
    if (!node) return;
    if (node.selfSize > 0 && node.callFrame) {
      const cf = node.callFrame;
      const url = (cf.url || '').split('/').pop();
      const key = `${cf.functionName || '(anonymous)'} @ ${url}:${(cf.lineNumber || 0) + 1}`;
      const o = byFn.get(key) || { fn: cf.functionName || '(anon)', url, line: (cf.lineNumber || 0) + 1, bytes: 0 };
      o.bytes += node.selfSize;
      byFn.set(key, o);
    }
    for (const c of (node.children || [])) visit(c);
  };
  visit(profile?.head);
  return [...byFn.values()].sort((a, b) => b.bytes - a.bytes).slice(0, 25);
}

(async () => {
  const userDir = `/tmp/opencode/cs06u_perf_profile_${LABEL}_${process.pid}`;
  fs.rmSync(userDir, { recursive: true, force: true });
  fs.mkdirSync(userDir, { recursive: true });
  const proc = spawn(CHROMIUM, [
    `--remote-debugging-port=${PORT}`,
    `--user-data-dir=${userDir}`,
    '--no-first-run',
    '--no-default-browser-check',
    '--window-size=1920,1080',
    '--window-position=0,0',
    'about:blank',
  ], { env: { ...process.env, DISPLAY }, stdio: ['ignore', 'ignore', 'ignore'] });
  let procExit = null;
  proc.on('exit', (code, signal) => { procExit = { code, signal }; });
  process.on('exit', () => { try { if (!procExit) proc.kill('SIGKILL'); } catch (_) {} try { fs.rmSync(userDir, { recursive: true, force: true }); } catch (_) {} });
  let ver = null;
  for (let i = 0; i < 150; i++) {
    try {
      const r = await fetch(`http://127.0.0.1:${PORT}/json/version`);
      if (r.ok) { ver = await r.json(); break; }
    } catch (_) {}
    await sleep(200);
  }
  if (!ver) throw new Error(`headed Chromium CDP not ready on ${PORT}`);
  const browser = await pw.chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
  const ctx = browser.contexts()[0];
  const page = await ctx.newPage();
  const errors = [];
  const requests = [];
  page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(`console: ${m.text()}`); });
  page.on('request', (r) => requests.push({ url: r.url(), method: r.method(), resource: r.resourceType(), t: Date.now() }));
  const client = await ctx.newCDPSession(page);
  await client.send('Performance.enable');
  await client.send('Runtime.enable');

  const pageEnv = await page.evaluate(() => ({})).catch(() => null); // page not yet navigated
  await page.goto(BASE + '/', { waitUntil: 'load' });
  await page.waitForFunction(() => window.characterStudio?.isReady(), null, { timeout: 30000 });

  const system = {
    uname: cmd('uname -a'),
    chromium_version: cmd(`${CHROMIUM} --version`),
    xrandr: cmd(`DISPLAY=${DISPLAY} xrandr --current | head -40`),
    nvidia_smi: cmd("nvidia-smi --query-gpu=name,driver_version,memory.total,utilization.gpu --format=csv,noheader"),
    display: DISPLAY,
    load_average: fs.readFileSync('/proc/loadavg', 'utf8').trim(),
    cpu_model: cmd("grep -m1 '^model name' /proc/cpuinfo | cut -d: -f2-"),
  };
  const env = await page.evaluate(() => {
    const c = document.createElement('canvas');
    const gl = c.getContext('webgl2') || c.getContext('webgl');
    let webgl = null;
    if (gl) {
      const e = gl.getExtension('WEBGL_debug_renderer_info');
      const attrs = gl.getContextAttributes ? gl.getContextAttributes() : null;
      webgl = {
        version: gl.getParameter(gl.VERSION),
        shading_language_version: gl.getParameter(gl.SHADING_LANGUAGE_VERSION),
        vendor: e ? gl.getParameter(e.UNMASKED_VENDOR_WEBGL) : gl.getParameter(gl.VENDOR),
        renderer: e ? gl.getParameter(e.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER),
        max_texture_size: gl.getParameter(gl.MAX_TEXTURE_SIZE),
        antialias: attrs?.antialias ?? null,
        premultiplied_alpha: attrs?.premultipliedAlpha ?? null,
      };
    }
    return {
      user_agent: navigator.userAgent,
      platform: navigator.platform,
      hardware_concurrency: navigator.hardwareConcurrency,
      device_memory_gb: navigator.deviceMemory,
      screen: [screen.width, screen.height],
      inner: [innerWidth, innerHeight],
      outer: [outerWidth, outerHeight],
      dpr: devicePixelRatio,
      webgl,
    };
  });
  const health = await (await fetch(BASE + '/api/health')).json();
  const service = {
    base: BASE,
    cdp_version: ver,
    health: {
      service: health.service, version: health.version, status: health.status,
      asset_pack: health.asset_pack, topology_sha256: health.topology_sha256,
      asset_dir: health.asset_dir,
    },
    root: await httpHash(BASE + '/'),
    app_js: await httpHash(BASE + '/app.js'),
    style_css: await httpHash(BASE + '/style.css'),
    recipe: {
      path: RECIPE,
      sha256: sha256File(path.resolve(ROOT, RECIPE)),
    },
  };
  const partsLib = await (await fetch(BASE + '/api/parts')).json();
  const visiblePartIds = () => page.evaluate(() => {
    const st = window.characterStudio.getState();
    return Object.entries(st?.parts || {}).filter(([, v]) => v === true || v?.visible === true).map(([k]) => k);
  });

  async function waitIdle(ms = 20000) {
    await page.evaluate(async (ms) => {
      if (window.characterStudio.waitForIdle) await window.characterStudio.waitForIdle();
      if (window.characterStudio.waitForSimulationIdle) await window.characterStudio.waitForSimulationIdle(ms);
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    }, ms);
  }
  async function ensurePanels(expanded = true) {
    for (const sel of ['#left-panel', '#right-panel']) {
      const isCol = await page.evaluate((s) => document.querySelector(s)?.classList.contains('collapsed'), sel);
      if (!!isCol === !!expanded) await page.click(sel === '#left-panel' ? '#toggle-left' : '#toggle-right');
    }
    await sleep(260);
  }
  async function loadRecipe() {
    await page.locator('#load-file-input').setInputFiles(path.resolve(ROOT, RECIPE));
    const name = JSON.parse(fs.readFileSync(path.resolve(ROOT, RECIPE), 'utf8')).name;
    await page.waitForFunction((n) => window.characterStudio.getState()?.name === n, name, { timeout: 15000 });
    await waitIdle(30000);
    await ensurePanels(true);
    await sleep(250);
  }
  async function metrics() {
    const r = await client.send('Performance.getMetrics');
    return Object.fromEntries(r.metrics.map((m) => [m.name, m.value]));
  }
  function deltaMetrics(a, b) {
    const out = {};
    for (const k of ['TaskDuration', 'ScriptDuration', 'LayoutDuration', 'RecalcStyleDuration', 'JSHeapUsedSize', 'Nodes', 'LayoutCount', 'RecalcStyleCount', 'Documents', 'Frames']) {
      if (a[k] != null && b[k] != null) out[k] = +(b[k] - a[k]).toFixed(5);
    }
    return out;
  }
  async function sampleRaf(ms) {
    return await page.evaluate(async (ms) => {
      const frames = [];
      const longtasks = [];
      let po = null;
      try {
        po = new PerformanceObserver((list) => {
          for (const e of list.getEntries()) longtasks.push({ start: +e.startTime.toFixed(1), duration: +e.duration.toFixed(1) });
        });
        po.observe({ entryTypes: ['longtask'] });
      } catch (_) {}
      let last = performance.now();
      let active = true;
      function tick(now) {
        if (!active) return;
        frames.push(now - last);
        last = now;
        requestAnimationFrame(tick);
      }
      requestAnimationFrame(tick);
      await new Promise((r) => setTimeout(r, ms));
      active = false;
      await new Promise((r) => requestAnimationFrame(r));
      try { po?.disconnect(); } catch (_) {}
      return { frames, longtasks };
    }, ms);
  }
  async function snapshots() {
    return await page.evaluate(() => {
      const c = document.querySelector('#viewport canvas') || document.querySelector('#studio-viewport canvas');
      const r = c?.getBoundingClientRect();
      if (!window.characterStudio) {
        const st = window.animationStudio;
        return {
          app: 'animation_studio',
          studio_timeline: st?.getTimeline ? st.getTimeline() : null,
          canvas: c ? { client: [c.clientWidth, c.clientHeight], drawing: [c.width, c.height], rect: r ? [r.x, r.y, r.width, r.height] : null } : null,
          live_badge: document.querySelector('#studio-live-badge')?.textContent || null,
          timeline_status: document.querySelector('#studio-timeline-status')?.textContent || null,
        };
      }
      const st = window.characterStudio.getState();
      const parts = Object.entries(st?.parts || {}).filter(([, v]) => v === true || v?.visible === true).map(([k]) => k);
      return {
        recipe_name: st?.name,
        visible_parts: parts,
        cloth: window.characterStudio.getClothState?.() || null,
        dynamics: window.characterStudio.getDynamicsState?.() || null,
        geometry: window.characterStudio.getGeometryState?.() || null,
        animation: window.characterStudio.getAnimationState?.() || null,
        playback: window.characterStudio.getPlaybackStats?.() || null,
        canvas: c ? { client: [c.clientWidth, c.clientHeight], drawing: [c.width, c.height], rect: r ? [r.x, r.y, r.width, r.height] : null } : null,
        panels: {
          left_collapsed: document.querySelector('#left-panel')?.classList.contains('collapsed'),
          right_collapsed: document.querySelector('#right-panel')?.classList.contains('collapsed'),
          left_scroll_height: document.querySelector('#left-panel-body')?.scrollHeight ?? null,
        },
        fps_text: document.querySelector('#status-fps')?.textContent || null,
        playback_hud: document.querySelector('#status-playback')?.textContent || null,
        rig_active: !!st?.rig,
        visible_parts_details: Object.fromEntries(Object.entries(st?.parts || {}).map(([k, v]) => [k, {
          visible: v === true || v?.visible === true,
          attachment_mode: v?.attachment_mode,
          finger_closure: v?.finger_closure,
          adjustment: v?.adjustment,
          grip_parameters: v?.grip_parameters,
        }])),
      };
    });
  }
  async function screenshot(name, fullPage = true, clipViewport = false) {
    const shots = [];
    if (clipViewport) {
      const el = page.locator('#viewport');
      const p = path.join(SHOTS, `${LABEL}_${name}_viewport.png`);
      await el.screenshot({ path: p });
      shots.push(p);
    }
    if (fullPage) {
      const p = path.join(SHOTS, `${LABEL}_${name}.png`);
      await page.screenshot({ path: p });
      shots.push(p);
    }
    return shots;
  }
  async function measureScenario(name, opts = {}) {
    const ms = opts.ms || DURATION;
    if (opts.setup) await opts.setup();
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    const reqMark = requests.length;
    const m0 = await metrics();
    const heap0 = await client.send('Runtime.getHeapUsage').catch(() => null);
    let cpuProfile = null, allocSummary = null, traceSummary = null, tracePath = null, traceError = null;
    let profilerOn = false, heapSamplingOn = false, tracingOn = false;
    const traceEvents = [];
    const traceDone = { resolve: null };
    client.on('Tracing.dataCollected', (ev) => { if (ev?.value) traceEvents.push(...ev.value); });
    client.on('Tracing.tracingComplete', () => { traceDone.resolve?.(); });
    if (opts.profile) {
      await client.send('Profiler.enable');
      await client.send('Profiler.setSamplingInterval', { interval: 200 });
      await client.send('Profiler.start');
      profilerOn = true;
      try {
        await client.send('HeapProfiler.enable');
        await client.send('HeapProfiler.startSampling', { samplingInterval: 32768, includeObjectsCollectedByMajorGC: false, includeObjectsCollectedByMinorGC: false });
        heapSamplingOn = true;
      } catch (_) { heapSamplingOn = false; }
    }
    if (opts.trace && process.env.CS06U_PERF_TRACE !== '0') {
      try {
        await client.send('Tracing.start', {
          categories: 'devtools.timeline,blink,v8,cc,disabled-by-default-devtools.timeline.frame',
          transferMode: 'ReportEvents',
        });
        tracingOn = true;
      } catch (e) { traceError = e.message; tracingOn = false; }
    }
    const sampleP = sampleRaf(ms);
    let actionError = null;
    if (opts.action) {
      try { await opts.action(ms); } catch (e) { actionError = e.message; }
    }
    const sample = await sampleP;
    if (tracingOn) {
      try {
        const complete = new Promise((resolve) => { traceDone.resolve = resolve; setTimeout(resolve, 8000); });
        await client.send('Tracing.end');
        await complete;
        traceSummary = summarizeTrace(traceEvents);
        tracePath = path.join(path.dirname(OUT), `${LABEL}_${name}_trace.json`);
        fs.writeFileSync(tracePath, JSON.stringify(traceEvents));
      } catch (e) { traceError = e.message; }
    }
    if (heapSamplingOn) {
      try {
        const r = await client.send('HeapProfiler.stopSampling');
        allocSummary = summarizeAllocationProfile(r.profile);
      } catch (_) {}
      try { await client.send('HeapProfiler.disable'); } catch (_) {}
    }
    if (profilerOn) {
      try {
        const r = await client.send('Profiler.stop');
        cpuProfile = summarizeCpuProfile(r.profile);
      } catch (_) {}
      try { await client.send('Profiler.disable'); } catch (_) {}
    }
    const m1 = await metrics();
    const heap1 = await client.send('Runtime.getHeapUsage').catch(() => null);
    const newRequests = requests.slice(reqMark).map((r) => ({ url: r.url, method: r.method, resource: r.resource }));
    const apiRequests = newRequests.filter((r) => r.url.startsWith(BASE + '/api/'));
    const snap = await snapshots();
    const frameStats = stats(sample.frames);
    const record = {
      duration_ms: ms,
      raf: frameStats,
      frame_intervals_ms: sample.frames.map((x) => +x.toFixed(2)),
      longtasks: sample.longtasks.length,
      longtask_max_ms: Math.max(0, ...sample.longtasks.map((x) => x.duration)),
      cdp_delta: deltaMetrics(m0, m1),
      heap: heap0 && heap1 ? {
        used_before: heap0.usedSize, used_after: heap1.usedSize, total_before: heap0.totalSize, total_after: heap1.totalSize,
      } : null,
      requests: { total: newRequests.length, api: apiRequests.length, api_urls: [...new Set(apiRequests.map((r) => r.url.replace(BASE, '')))] },
      action_error: actionError,
      snapshot: snap,
      cpu_profile_top: cpuProfile,
      allocation_top: allocSummary,
      trace_summary: traceSummary,
      trace_path: tracePath,
      trace_error: traceError,
    };
    if (opts.screenshot) {
      record.screenshots = [];
      for (const s of opts.screenshot) record.screenshots.push(...await screenshot(s.name, s.fullPage ?? true, s.viewport ?? false));
    }
    return record;
  }

  await loadRecipe();
  const initial = await snapshots();
  const scenario = {};

  // Matched baseline/fixed clean walking and idle first (default recipe & panels).
  scenario.idle = await measureScenario('idle', { ms: 2000 });
  scenario.orbit = await measureScenario('orbit', {
    ms: 2400,
    setup: async () => { await page.click('[data-view="front"]'); await sleep(200); },
    action: async (ms) => {
      const box = await page.locator('#viewport canvas').boundingBox();
      const cx = box.x + box.width * 0.5, cy = box.y + box.height * 0.45;
      await page.mouse.move(cx, cy);
      await page.mouse.down();
      const start = Date.now();
      let i = 0;
      while (Date.now() - start < ms) {
        i++;
        await page.mouse.move(cx + Math.sin(i * 0.11) * 170, cy + Math.sin(i * 0.07) * 35);
        await sleep(16);
      }
      await page.mouse.up();
    },
  });
  scenario.walking = await measureScenario('walking', {
    ms: 4000,
    setup: async () => {
      await page.click('#anim-play-btn');
      await page.waitForFunction(() => window.characterStudio.getAnimationState().playing, null, { timeout: 25000 });
      await sleep(450);
    },
    screenshot: [
      { name: 'walking', fullPage: true, viewport: true },
    ],
  });
  // Profile/trace in a separate walking window so clean FPS above is not perturbed.
  scenario.walking_profile = await measureScenario('walking_profile', {
    ms: 3000,
    profile: true,
    trace: true,
    setup: async () => {
      const playing = await page.evaluate(() => window.characterStudio.getAnimationState().playing);
      if (!playing) {
        await page.click('#anim-play-btn');
        await page.waitForFunction(() => window.characterStudio.getAnimationState().playing, null, { timeout: 20000 });
      }
      await sleep(300);
    },
  });
  await page.click('#anim-stop-btn');
  await sleep(350);
  await waitIdle(20000);
  await page.click('[data-view="threeq"]');
  await sleep(200);
  await screenshot('equipped_3q', true, true);

  scenario.scrub = await measureScenario('scrub', {
    ms: 2200,
    setup: async () => { await page.click('[data-view="front"]'); await page.locator('#anim-timeline').scrollIntoViewIfNeeded(); await sleep(150); },
    action: async (ms) => {
      await page.locator('#anim-timeline').scrollIntoViewIfNeeded();
      const box = await page.locator('#anim-timeline').boundingBox();
      const y = box.y + box.height * 0.5;
      await page.mouse.move(box.x + box.width * 0.12, y);
      await page.mouse.down();
      const start = Date.now();
      let i = 0;
      while (Date.now() - start < ms) {
        i++;
        const u = 0.12 + 0.76 * (0.5 - 0.5 * Math.cos(i * 0.16));
        await page.mouse.move(box.x + box.width * u, y);
        await sleep(20);
      }
      await page.mouse.up();
    },
  });
  await waitIdle(20000);

  scenario.pose_edit = await measureScenario('pose_edit', {
    ms: 2200,
    setup: async () => {
      const active = await page.evaluate(() => window.characterStudio.getRigViewState().active);
      if (!active) await page.click('#rig-enabled');
      await waitIdle(20000);
      await page.evaluate(() => window.characterStudio.selectRigJoint('mixamorig:RightArm'));
      await page.locator('#rig-rot-x').scrollIntoViewIfNeeded();
      await sleep(200);
    },
    action: async (ms) => {
      await page.locator('#rig-rot-x').scrollIntoViewIfNeeded();
      const box = await page.locator('#rig-rot-x').boundingBox();
      const y = box.y + box.height * 0.5;
      await page.mouse.move(box.x + box.width * 0.25, y);
      await page.mouse.down();
      const start = Date.now();
      let i = 0;
      while (Date.now() - start < ms) {
        i++;
        const u = 0.25 + 0.5 * (0.5 - 0.5 * Math.cos(i * 0.15));
        await page.mouse.move(box.x + box.width * u, y);
        await sleep(20);
      }
      await page.mouse.up();
    },
  });
  await waitIdle(20000);

  if (!SKIP_VARIANTS) {
    await loadRecipe();
    // Cloth + secondary explicitly off, same equipped geometry.
    await page.uncheck('#cloth-enabled');
    await page.uncheck('#dynamics-enabled');
    await sleep(250);
    scenario.walking_cloth_secondary_off = await measureScenario('walking_no_cloth_secondary', {
      ms: DURATION,
      setup: async () => {
        await page.click('#anim-play-btn');
        await page.waitForFunction(() => window.characterStudio.getAnimationState().playing, null, { timeout: 20000 });
        await sleep(350);
      },
    });
    await page.click('#anim-stop-btn');
    await sleep(250);
    await waitIdle(10000);

    // Body only (no modular parts), walking.
    await loadRecipe();
    // Hide dependants before their exterior parent (blouse) to avoid transient
    // layer-validation errors while walking through the UI checkboxes.
    const visible = await visiblePartIds();
    const ordered = partsLib.parts.map((p) => p.part_id)
      .filter((id) => visible.includes(id) && id !== 'cc0_elegant_blouse');
    if (visible.includes('cc0_elegant_blouse')) ordered.push('cc0_elegant_blouse');
    for (const id of ordered) {
      await page.evaluate((id) => {
        const cb = document.querySelector(`#modular-part-${id}-equip`);
        if (cb && cb.checked) {
          cb.checked = false;
          cb.dispatchEvent(new Event('change', { bubbles: true }));
        }
      }, id);
      await sleep(20);
    }
    await page.uncheck('#cloth-enabled').catch(() => {});
    await page.uncheck('#dynamics-enabled').catch(() => {});
    await waitIdle(15000);
    scenario.walking_body_only = await measureScenario('walking_body_only', {
      ms: DURATION,
      setup: async () => {
        await page.click('#anim-play-btn');
        await page.waitForFunction(() => window.characterStudio.getAnimationState().playing, null, { timeout: 20000 });
        await sleep(350);
      },
    });
    await page.click('#anim-stop-btn');
    await sleep(200);

    // Canonical equipped vs QEM 5000 preview.
    await loadRecipe();
    await page.click('[data-view="threeq"]');
    await page.selectOption('#geometry-tier', '5000');
    await page.click('#geometry-generate-btn');
    await page.waitForFunction(() => window.characterStudio.getGeometryState().status === 'ready', null, { timeout: 25000 }).catch(() => {});
    await page.evaluate(() => window.characterStudio.waitForGeometryIdle?.(20000));
    await waitIdle(15000);
    scenario.walking_qem5000 = await measureScenario('walking_qem5000', {
      ms: DURATION,
      setup: async () => {
        await page.click('#anim-play-btn');
        await page.waitForFunction(() => window.characterStudio.getAnimationState().playing, null, { timeout: 20000 });
        await sleep(350);
      },
      screenshot: [{ name: 'walking_qem5000', fullPage: true, viewport: true }],
    });
    await page.click('#anim-stop-btn');
    await sleep(250);

    // Overlay/diagnostic explicit on while walking (secondary chain overlay).
    await loadRecipe();
    await page.check('#dynamics-overlay');
    await page.check('#cloth-static').catch(() => {});
    await sleep(200);
    scenario.walking_overlays = await measureScenario('walking_overlays', {
      ms: DURATION,
      setup: async () => {
        await page.click('#anim-play-btn');
        await page.waitForFunction(() => window.characterStudio.getAnimationState().playing, null, { timeout: 20000 });
        await sleep(350);
      },
    });
    await page.click('#anim-stop-btn');
    await sleep(200);
  }

  // Animation Studio comparison on the same server/browser/display.
  await page.goto(BASE + '/animation-studio', { waitUntil: 'load' });
  await page.waitForFunction(() => window.animationStudio?.isReady(), null, { timeout: 30000 });
  await sleep(500);
  scenario.animation_studio_idle = await measureScenario('animation_studio_idle', { ms: 2000 });
  scenario.animation_studio_playing = await measureScenario('animation_studio_playing', {
    ms: DURATION,
    setup: async () => {
      await page.click('#studio-play-btn');
      await sleep(400);
    },
  });

  const output = {
    schema: 'cs06u-headed-performance-audit-v1',
    label: LABEL,
    timestamp_utc: new Date().toISOString(),
    environment: { system, browser: env },
    service,
    initial,
    scenarios: scenario,
    errors,
  };
  fs.writeFileSync(OUT, JSON.stringify(output, null, 2) + '\n');
  const brief = {};
  for (const [k, v] of Object.entries(scenario)) {
    brief[k] = {
      raf: v.raf,
      longtasks: v.longtasks,
      layout_s: v.cdp_delta.LayoutDuration,
      layout_count: v.cdp_delta.LayoutCount,
      script_s: v.cdp_delta.ScriptDuration,
      task_s: v.cdp_delta.TaskDuration,
      api_requests: v.requests.api,
    };
  }
  console.log(JSON.stringify({
    label: LABEL,
    out: OUT,
    served: { app_js: service.app_js, style_css: service.style_css },
    browser: env,
    scenarios: brief,
    errors,
  }, null, 2));

  try { await page.close(); } catch (_) {}
  try { await browser.close(); } catch (_) {}
  try { proc.kill('SIGTERM'); } catch (_) {}
  await sleep(400);
  try { if (!procExit) proc.kill('SIGKILL'); } catch (_) {}
  try { fs.rmSync(userDir, { recursive: true, force: true }); } catch (_) {}
})().catch((e) => { console.error(e); process.exit(1); });
