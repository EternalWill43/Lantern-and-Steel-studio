// Deterministic offline Character Studio animation -> PNG sequence -> MP4/GIF.
// Unlike live playback, frame times are stepped exactly through the Rust
// evaluator, so output smoothness/foot contact/loop seam can be reviewed without
// depending on browser rAF timing or playback pipeline performance.
//
// Usage:
//   bun art/lab/character-studio/tools/render_animation_video.js \
//     [--name walk_in_place_female] [--preset human_female|human_male|tall_slender|short_stocky] \
//     [--variant in_place|root_motion] [--fps 60] [--loops 2] [--gif-width 420] \
//     [--out-dir art/lab/character-studio/out/video] [--no-gif] [--no-mp4]

const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');
const pw = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const BASE = process.env.CHARACTER_STUDIO_URL || 'http://127.0.0.1:8787';
const ROOT = process.env.LAS_ROOT || '/run/media/zach/Games/lantern-and-steel';
const CHROMIUM_PATH = process.env.CHROMIUM_PATH || '/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome';

function parseArgs(argv) {
  const args = {
    name: 'walk_in_place_human_female',
    preset: 'human_female',
    variant: 'in_place',
    fps: 30,
    loops: 2,
    gifWidth: 420,
    gifFps: null,
    outDir: path.join(ROOT, 'art/lab/character-studio/out/video'),
    mp4: true,
    gif: true,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const next = () => {
      if (i + 1 >= argv.length) throw new Error(`missing value for ${a}`);
      return argv[++i];
    };
    if (a === '--name') args.name = next();
    else if (a === '--preset') args.preset = next();
    else if (a === '--variant') args.variant = next();
    else if (a === '--fps') args.fps = Number(next());
    else if (a === '--loops') args.loops = Number(next());
    else if (a === '--gif-width') args.gifWidth = Number(next());
    else if (a === '--gif-fps') args.gifFps = Number(next());
    else if (a === '--out-dir') args.outDir = path.resolve(next());
    else if (a === '--no-gif') args.gif = false;
    else if (a === '--no-mp4') args.mp4 = false;
    else if (a === '--help' || a === '-h') args.help = true;
    else throw new Error(`unknown argument ${a}`);
  }
  if (!['human_female', 'human_male', 'tall_slender', 'short_stocky'].includes(args.preset)) {
    throw new Error(`unsupported preset ${args.preset}`);
  }
  if (!['in_place', 'root_motion'].includes(args.variant)) {
    throw new Error(`unsupported variant ${args.variant}`);
  }
  if (!(args.fps >= 1 && args.fps <= 120)) throw new Error('fps must be 1..120');
  if (!(args.loops >= 1 && args.loops <= 20)) throw new Error('loops must be 1..20');
  if (!args.gifFps) args.gifFps = Math.min(args.fps, 30);
  return args;
}

(async () => {
  const args = parseArgs(process.argv.slice(2));
  if (args.help) {
    console.log('Usage: bun render_animation_video.js [--name name] [--preset human_female|human_male|tall_slender|short_stocky] [--variant in_place|root_motion] [--fps 30] [--loops 2] [--gif-width 420] [--out-dir dir] [--no-gif] [--no-mp4]');
    return;
  }
  fs.mkdirSync(args.outDir, { recursive: true });
  const framesDir = path.join(args.outDir, `frames_${args.name}`);
  fs.rmSync(framesDir, { recursive: true, force: true });
  fs.mkdirSync(framesDir, { recursive: true });

  const browser = await pw.chromium.launch({
    headless: true,
    executablePath: CHROMIUM_PATH,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--use-gl=angle', '--use-angle=swiftshader', '--enable-webgl', '--ignore-gpu-blocklist'],
  });
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  const consoleErrors = [];
  page.on('console', (m) => { if (m.type() === 'error') consoleErrors.push(m.text()); });
  page.on('pageerror', (e) => consoleErrors.push(`PAGEERROR: ${e.message}`));
  await page.goto(BASE + '/', { waitUntil: 'load' });
  await page.waitForFunction(() => window.characterStudio && window.characterStudio.isReady(), null, { timeout: 20000 });
  await page.evaluate(() => window.characterStudio.waitForIdle());

  await page.evaluate((preset) => window.characterStudio.applyAnimationBodyPreset(preset), args.preset);
  await page.evaluate(() => window.characterStudio.waitForIdle());
  await page.evaluate((variant) => window.characterStudio.setAnimationVariant(variant), args.variant);
  await page.evaluate(() => window.characterStudio.waitForIdle());
  await page.evaluate(() => window.characterStudio.setAnimationTime(0));
  await page.evaluate(() => window.characterStudio.waitForIdle());
  // Clean character preview without rig/skeleton/name overlays.
  for (const [key, value] of [['skeletonVisible', false], ['namesVisible', false], ['axesVisible', false], ['socketProxies', false], ['heatmapVisible', false], ['meshVisible', true]]) {
    await page.evaluate(([k, v]) => window.characterStudio.setRigViewOption(k, v), [key, value]);
  }
  await page.evaluate(() => window.characterStudio.waitForIdle());
  await page.click('[data-view="threeq"]');
  await page.click('#frame-body');
  await page.waitForTimeout(250);
  // Clean animation-only capture: hide panel/viewport overlays and toasts.
  await page.evaluate(() => {
    for (const sel of ['.viewport-bar', '.viewport-status', '.viewport-hint', '#rig-labels', '#toast', '#loading']) {
      for (const el of document.querySelectorAll(sel)) el.style.display = 'none';
    }
  });

  const meta = await page.evaluate(() => window.characterStudio.getAnimationState());
  const duration = Number(meta.duration);
  if (!(duration > 0)) throw new Error('clip duration unavailable');
  const framesPerLoop = Math.max(1, Math.round(duration * args.fps));
  const totalFrames = framesPerLoop * args.loops;
  console.log(`RENDER ${args.name}: ${args.preset} ${args.variant} ${args.fps} fps, ${duration.toFixed(4)} s loop = ${framesPerLoop} frames x ${args.loops} loops = ${totalFrames} frames`);

  for (let i = 0; i < totalFrames; i++) {
    const loopIndex = i % framesPerLoop;
    const t = loopIndex * duration / framesPerLoop;
    await page.evaluate((time) => window.characterStudio.setAnimationTime(time), t);
    await page.evaluate(() => window.characterStudio.waitForIdle());
    const framePath = path.join(framesDir, `frame_${String(i).padStart(5, '0')}.png`);
    await page.locator('#viewport').screenshot({ path: framePath });
    if (i === 0 || (i + 1) % 20 === 0 || i + 1 === totalFrames) {
      console.log(`  frame ${i + 1}/${totalFrames} t=${t.toFixed(3)}s`);
    }
  }
  await browser.close();
  if (consoleErrors.length) {
    console.error('BROWSER_ERRORS', consoleErrors.join('; '));
    process.exitCode = 1;
  }

  const outputs = {};
  const inputPattern = path.join(framesDir, 'frame_%05d.png');
  if (args.mp4) {
    const mp4Path = path.join(args.outDir, `${args.name}.mp4`);
    const r = spawnSync('ffmpeg', [
      '-y', '-loglevel', 'error', '-framerate', String(args.fps), '-i', inputPattern,
      '-vf', 'scale=trunc(iw/2)*2:trunc(ih/2)*2',
      '-c:v', 'libx264', '-preset', 'slow', '-crf', '18', '-pix_fmt', 'yuv420p',
      '-movflags', '+faststart', mp4Path,
    ], { stdio: 'inherit' });
    if (r.status !== 0) throw new Error('ffmpeg MP4 encode failed');
    outputs.mp4 = mp4Path;
    console.log('WROTE_MP4', mp4Path, fs.statSync(mp4Path).size);
  }
  if (args.gif) {
    const gifPath = path.join(args.outDir, `${args.name}.gif`);
    const filter = `fps=${args.gifFps},scale=${args.gifWidth}:-2:flags=lanczos,split[s0][s1];[s0]palettegen=max_colors=256:stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=3`;
    const r = spawnSync('ffmpeg', [
      '-y', '-loglevel', 'error', '-framerate', String(args.fps), '-i', inputPattern,
      '-vf', filter, '-loop', '0', gifPath,
    ], { stdio: 'inherit' });
    if (r.status !== 0) throw new Error('ffmpeg GIF encode failed');
    outputs.gif = gifPath;
    console.log('WROTE_GIF', gifPath, fs.statSync(gifPath).size);
  }
  const report = {
    name: args.name,
    preset: args.preset,
    variant: args.variant,
    fps: args.fps,
    loops: args.loops,
    duration_s: duration,
    framesPerLoop,
    totalFrames,
    framesDir,
    outputs,
    consoleErrors,
  };
  const reportPath = path.join(args.outDir, `${args.name}.json`);
  fs.writeFileSync(reportPath, JSON.stringify(report, null, 2));
  console.log('WROTE_REPORT', reportPath);
})().catch((err) => {
  console.error(err && err.stack ? err.stack : String(err));
  process.exit(1);
});
