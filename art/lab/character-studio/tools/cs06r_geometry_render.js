// CS-06R stage 3: offscreen matched canonical/QEM/clustering renders from the
// actual Rust preview payloads (neutral, grip/shield hold, walking, shield raise).
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const url = process.env.CHARACTER_STUDIO_URL || 'http://127.0.0.1:8787';
const recipe = 'art/preview/character-studio/cs06r/dark_elf_corrected.json';
const out = process.env.CS06R_GEOMETRY_RENDER_OUT || 'art/lab/character-studio/out/cs06r/geometry_review/offscreen';
fs.mkdirSync(out, { recursive: true });
const views = {
  front: [0, 0, 0, 0.92, 0, 2.05],
  threeq: [0.8, 0.08, 0, 0.92, 0, 2.05],
  back: [Math.PI, 0, 0, 0.92, 0, 2.05],
  face: [0.5, 0.05, 0, 1.56, 0.04, 0.58],
  ear: [Math.PI * 0.72, 0.05, 0, 1.60, 0.03, 0.34],
  hands: [-0.7, 0.2, -0.42, 1.08, 0.15, 0.52],
  garment: [0.15, 0.05, 0, 1.17, 0, 0.78],
  knee: [0.6, 0.05, 0, 0.52, 0, 0.78],
};
(async () => {
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM_PATH || '/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome',
    args: ['--no-sandbox', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'],
  });
  const page = await browser.newPage({ viewport: { width: 1500, height: 1000 } });
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto(url);
  await page.waitForFunction(() => window.characterStudio?.isReady());
  await page.setInputFiles('#load-file-input', recipe);
  await page.waitForFunction(() => characterStudio.getState()?.name === 'CS-06R corrected dark elf engineering proof', null, { timeout: 10000 });
  await page.evaluate(async () => { await characterStudio.waitForIdle(); });
  const baseState = await page.evaluate(() => characterStudio.getState());
  const clip = await page.evaluate(async () => (await fetch('/api/animations/mixamo_walking')).json());
  const q = (axis, deg) => { const a = deg * Math.PI / 360; const v = [0, 0, 0, Math.cos(a)]; v[axis] = Math.sin(a); return v; };
  const poseRigs = {
    neutral: null,
    grip_hold: { rig_id: 'las_mixamo_female_v1', pose: {} },
    walking: { rig_id: 'las_mixamo_female_v1', pose: clip.frames[7].pose },
    shield_raised: {
      rig_id: 'las_mixamo_female_v1',
      pose: {
        'mixamorig:LeftArm': { rotation: q(0, -35) },
        'mixamorig:LeftForeArm': { rotation: q(0, -50) },
      },
    },
  };
  await page.evaluate(() => {
    const renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
    renderer.setSize(560, 560);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 0.95;
    const clay = new THREE.MeshStandardMaterial({ color: 0xb9b4ad, roughness: 0.85 });
    const flatPos = (a) => {
      if (!Array.isArray(a?.[0]) && !ArrayBuffer.isView(a?.[0])) return a;
      const out = new Float32Array(a.length * 3);
      for (let i = 0; i < a.length; i++) { out[i*3] = a[i][0]; out[i*3+1] = a[i][1]; out[i*3+2] = a[i][2]; }
      return out;
    };
    const flatUV = (a) => {
      if (!a || (!Array.isArray(a?.[0]) && !ArrayBuffer.isView(a?.[0]))) return a || [];
      const out = new Float32Array(a.length * 2);
      for (let i = 0; i < a.length; i++) { out[i*2] = a[i][0]; out[i*2+1] = a[i][1]; }
      return out;
    };
    async function render(entries, view, clayMode) {
      const [yaw, pitch, fx, fy, fz, size] = view;
      const scene = new THREE.Scene();
      scene.background = new THREE.Color(0x303947);
      scene.add(new THREE.HemisphereLight(0xfffaff, 0xa2a3ba, 1.4));
      for (const [x, y, z, i] of [[3,4,3,2],[-2,2,-4,2.2],[-4,0,1,0.7]]) {
        const l = new THREE.DirectionalLight(0xffffff, i); l.position.set(x, y, z); scene.add(l);
      }
      for (const m of entries) {
        const mp = flatPos(m.positions), mnr = flatPos(m.normals); const n = mp.length / 3;
        const pos = new Float32Array(n * 3), nrm = new Float32Array(n * 3);
        for (let i = 0; i < n; i++) {
          pos[i*3] = -mp[i*3]; pos[i*3+1] = mp[i*3+2]; pos[i*3+2] = mp[i*3+1];
          nrm[i*3] = -mnr[i*3]; nrm[i*3+1] = mnr[i*3+2]; nrm[i*3+2] = mnr[i*3+1];
        }
        const geo = new THREE.BufferGeometry();
        geo.setAttribute('position', new THREE.BufferAttribute(pos, 3));
        geo.setAttribute('normal', new THREE.BufferAttribute(nrm, 3));
        const uv = flatUV(m.uvs); if (uv.length) geo.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(uv), 2));
        geo.setIndex(new THREE.BufferAttribute(new Uint32Array(m.indices), 1));
        let mat = clayMode ? clay : new THREE.MeshStandardMaterial({
          color: m.color || '#cccccc', roughness: m.roughness ?? 0.75, metalness: m.metallic ?? 0,
          side: m.double_sided || m.kind === 'body' ? THREE.DoubleSide : THREE.FrontSide,
        });
        if (!clayMode && m.texture) {
          const tex = await new THREE.TextureLoader().loadAsync(m.texture);
          tex.colorSpace = THREE.SRGBColorSpace; mat = mat.clone(); mat.map = tex; mat.needsUpdate = true;
        }
        scene.add(new THREE.Mesh(geo, mat));
      }
      const cam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.01, 10);
      cam.zoom = 2 / size; cam.updateProjectionMatrix();
      const center = new THREE.Vector3(fx, fy, fz);
      cam.position.setFromSphericalCoords(3, Math.PI / 2 - pitch, yaw).add(center);
      cam.lookAt(center);
      renderer.render(scene, cam);
      return renderer.domElement.toDataURL('image/png').split(',')[1];
    }
    window.cs06rRender = async (entries, view, clayMode) => await render(entries, view, clayMode);
  });
  const manifest = [];
  async function saveRender(tag, entries, viewName, clayMode) {
    const bytes = await page.evaluate(async ({ entries, view, clay }) => await cs06rRender(entries, view, clay), {
      entries, view: views[viewName], clay: clayMode,
    });
    const file = `${tag}-${viewName}-${clayMode ? 'clay' : 'textured'}.png`;
    fs.writeFileSync(path.join(out, file), Buffer.from(bytes, 'base64'));
    manifest.push({ tag, view: viewName, clay: clayMode, file });
  }
  async function fetchPreview(rig, algorithm, target) {
    const st = JSON.parse(JSON.stringify(baseState)); st.rig = rig;
    return await page.evaluate(async ({ state, algorithm, target }) => {
      const r = await fetch('/api/phase-f/reduction', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ state, target, algorithm, preview: true }),
      });
      if (!r.ok) throw Error(await r.text());
      return await r.json();
    }, { state: st, algorithm, target });
  }
  // Neutral matrix.
  const neutralQ7500 = await fetchPreview(poseRigs.neutral, 'qem', 7500);
  const neutralQ5000 = await fetchPreview(poseRigs.neutral, 'qem', 5000);
  const neutralClus = await fetchPreview(poseRigs.neutral, 'clustering', 5000);
  const neutralQ2500 = await fetchPreview(poseRigs.neutral, 'qem', 2500);
  const neutralQ1000 = await fetchPreview(poseRigs.neutral, 'qem', 1000);
  console.log('rendered payloads neutral');
  const neutralModels = [
    ['canonical', neutralQ7500.canonical],
    ['qem7500', neutralQ7500.reduced],
    ['qem5000', neutralQ5000.reduced],
    ['clustering5000', neutralClus.reduced],
  ];
  const allNeutralViews = ['front', 'threeq', 'back', 'face', 'ear', 'hands', 'garment', 'knee'];
  for (const [name, entries] of neutralModels) {
    for (const view of allNeutralViews) {
      await saveRender(`neutral-${name}`, entries, view, true);
      if (['front', 'threeq', 'back', 'garment'].includes(view)) await saveRender(`neutral-${name}`, entries, view, false);
      if (['face', 'ear', 'hands'].includes(view)) await saveRender(`neutral-${name}`, entries, view, false);
    }
  }
  for (const [name, payload] of [['qem2500', neutralQ2500], ['qem1000', neutralQ1000]]) {
    for (const view of ['front', 'face', 'hands']) await saveRender(`neutral-${name}`, payload.reduced, view, true);
    await saveRender(`neutral-${name}`, payload.reduced, 'threeq', false);
  }
  console.log('rendered neutral matrix');
  for (const poseName of ['grip_hold', 'walking', 'shield_raised']) {
    const pq75 = await fetchPreview(poseRigs[poseName], 'qem', 7500);
    const pq5 = await fetchPreview(poseRigs[poseName], 'qem', 5000);
    const models = [['canonical', pq75.canonical], ['qem7500', pq75.reduced], ['qem5000', pq5.reduced]];
    for (const [mname, entries] of models) {
      for (const view of ['front', 'threeq', 'garment']) {
        await saveRender(`${poseName}-${mname}`, entries, view, true);
        await saveRender(`${poseName}-${mname}`, entries, view, false);
      }
    }
    console.log('rendered pose', poseName);
  }
  const counts = {
    neutral: { canonical: neutralQ7500.counts.canonical, qem7500: neutralQ7500.counts.reduced, qem5000: neutralQ5000.counts.reduced, clustering5000: neutralClus.counts.reduced },
  };
  fs.writeFileSync(path.join(out, 'render-manifest.json'), JSON.stringify({ recipe, views, poses: Object.keys(poseRigs), files: manifest, counts, errors }, null, 2) + '\n');
  await browser.close();
  if (errors.length) throw Error(errors.join('; '));
  console.log('CS06R_GEOMETRY_RENDER_OK', manifest.length, 'images');
})().catch((e) => { console.error(e); process.exit(1); });
