// Capture a short synchronized walk playback strip (body + dynamic cloak + pouch).
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url = process.env.CHARACTER_STUDIO_URL || 'http://127.0.0.1:8787';
const out = process.env.CS06R_MOTION_OUT || 'art/lab/character-studio/out/cs06r/motion';
fs.mkdirSync(out, { recursive: true });
(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || '/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome', args: ['--no-sandbox', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
  const p = await b.newPage({ viewport: { width: 1280, height: 860 } });
  await p.goto(url); await p.waitForFunction(() => window.characterStudio?.isReady());
  await p.setInputFiles('#load-file-input', 'art/preview/character-studio/cs06r/dark_elf_corrected.json');
  await p.evaluate(async () => { await characterStudio.waitForIdle(); await characterStudio.waitForSimulationIdle(15000); });
  await p.click('[data-view="threeq"]');
  await p.evaluate(() => {
    document.querySelector('#right-panel')?.classList.add('collapsed');
    document.querySelector('#left-panel')?.classList.add('collapsed');
    document.querySelector('#dynamics-overlay') && (document.querySelector('#dynamics-overlay').checked = false);
    if (characterStudio.setRigViewOption) { characterStudio.setRigViewOption('skeletonVisible', false); characterStudio.setRigViewOption('axesVisible', false); }
  });
  await p.waitForTimeout(200);
  await p.evaluate(() => document.querySelector('#anim-play-btn').click());
  await p.waitForFunction(() => characterStudio.getAnimationState().playing && characterStudio.getClothState().mode === 'clip' && characterStudio.getClothState().status === 'ready', { timeout: 15000 });
  const frames = [];
  const start = Date.now();
  for (let i = 0; i < 12; i++) {
    const file = path.join(out, `frame-${String(i).padStart(2, '0')}.png`);
    await p.locator('#viewport').screenshot({ path: file });
    frames.push({ file, t: await p.evaluate(() => characterStudio.getAnimationState().time), clothFrame: await p.evaluate(() => characterStudio.getClothState().frameTime), pose: await p.evaluate(() => ({ playing: characterStudio.getAnimationState().playing, cloth: characterStudio.getClothState().status, mode: characterStudio.getClothState().mode, dyn: characterStudio.getDynamicsState().status })) });
    await p.waitForTimeout(80);
  }
  await p.evaluate(() => document.querySelector('#anim-stop-btn').click());
  fs.writeFileSync(path.join(out, 'frames.json'), JSON.stringify({ url, recipe: 'art/preview/character-studio/cs06r/dark_elf_corrected.json', elapsed_ms: Date.now() - start, frames }, null, 2) + '\n');
  await b.close();
  console.log('CS06R_MOTION_CAPTURE_OK', frames.length, frames[0].t.toFixed(3), frames[frames.length - 1].t.toFixed(3));
})().catch(e => { console.error(e); process.exit(1); });
