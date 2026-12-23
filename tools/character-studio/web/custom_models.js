/* Custom Models experiment: standalone browser test harness for static FBX
 * meshes auto-fitted to the shared 66-joint LAS Humanoid v1 hierarchy.
 * Rust owns parsing/autorig/persistence; this page performs local playback
 * skinning and inspection so timeline scrubbing never issues per-frame HTTP.
 */
(() => {
  'use strict';
  const $ = (id) => document.getElementById(id);
  const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
  const clone = (v) => JSON.parse(JSON.stringify(v));
  const viewerPos = (x, y, z) => [-x, z, y];
  const state = {
    models: [], modelId: null, detail: null, canonicalRig: null, clips: [], clipsById: new Map(),
    clipId: 'bind', variantId: 'in_place', clip: null,
    time: 0, playing: false, loop: true, speed: 1,
    manual: new Map(), selectedJoint: 'mixamorig:Hips',
    showSkeleton: true, showWire: false, showTexture: true, clay: false,
    cam: { yaw: -0.48, pitch: 0.10, dist: 3.25, target: new THREE.Vector3(0, 0.95, 0) },
    viewer: null, lastSolveMs: 0, lastSkinMs: 0, lastSolve: null,
    ready: false, raf: 0, lastRaf: 0, frame: 0, error: null,
  };
  const readyPromise = new Promise((resolve) => { state._readyResolve = resolve; });

  function toast(msg, isErr = false) {
    const el = $('studio-toast'); if (!el) return;
    el.textContent = msg; el.hidden = false;
    el.classList.toggle('error', !!isErr);
    clearTimeout(toast._t);
    toast._t = setTimeout(() => { el.hidden = true; }, 2800);
  }
  async function fetchJson(url, opts) {
    const res = await fetch(url, opts);
    if (!res.ok) {
      const text = await res.text().catch(() => '');
      throw new Error(text || `${url} HTTP ${res.status}`);
    }
    return await res.json();
  }

  // ---------- Quaternion helpers ----------
  function qNormalize(q) {
    const n = Math.hypot(q[0], q[1], q[2], q[3]) || 1;
    return [q[0] / n, q[1] / n, q[2] / n, q[3] / n];
  }
  function qInv(q) { const n = q[0]*q[0]+q[1]*q[1]+q[2]*q[2]+q[3]*q[3] || 1; return [-q[0]/n, -q[1]/n, -q[2]/n, q[3]/n]; }
  function qMul(a, b) {
    const [ax, ay, az, aw] = a, [bx, by, bz, bw] = b;
    return [
      aw * bx + ax * bw + ay * bz - az * by,
      aw * by - ax * bz + ay * bw + az * bx,
      aw * bz + ax * by - ay * bx + az * bw,
      aw * bw - ax * bx - ay * by - az * bz,
    ];
  }
  function qSlerp(a, b, t) {
    let [bx, by, bz, bw] = b;
    let dot = a[0] * bx + a[1] * by + a[2] * bz + a[3] * bw;
    if (dot < 0) { bx = -bx; by = -by; bz = -bz; bw = -bw; dot = -dot; }
    if (dot > 0.9995) return qNormalize([a[0] + (bx - a[0]) * t, a[1] + (by - a[1]) * t, a[2] + (bz - a[2]) * t, a[3] + (bw - a[3]) * t]);
    const theta = Math.acos(clamp(dot, -1, 1)), sin = Math.sin(theta);
    const wa = Math.sin((1 - t) * theta) / sin, wb = Math.sin(t * theta) / sin;
    return qNormalize([a[0] * wa + bx * wb, a[1] * wa + by * wb, a[2] * wa + bz * wb, a[3] * wa + bw * wb]);
  }
  function qBetween(a, b) {
    const la = Math.hypot(a[0], a[1], a[2]), lb = Math.hypot(b[0], b[1], b[2]);
    if (!la || !lb) return [0, 0, 0, 1];
    const ax = a[0] / la, ay = a[1] / la, az = a[2] / la;
    const bx = b[0] / lb, by = b[1] / lb, bz = b[2] / lb;
    const dot = clamp(ax * bx + ay * by + az * bz, -1, 1);
    if (dot < -0.999999) {
      let cx = 0, cy = 0, cz = 0;
      if (Math.abs(ax) < 0.8) { cx = ay; cy = -ax; } else { cy = az; cz = -ay; }
      const l = Math.hypot(cx, cy, cz) || 1;
      return [cx / l, cy / l, cz / l, 0];
    }
    const cx = ay * bz - az * by, cy = az * bx - ax * bz, cz = ax * by - ay * bx;
    return qNormalize([cx, cy, cz, 1 + dot]);
  }
  function qFromEulerDegXYZDeg(d) {
    const [x, y, z] = d.map(v => v * Math.PI / 360);
    const cx = Math.cos(x), sx = Math.sin(x), cy = Math.cos(y), sy = Math.sin(y), cz = Math.cos(z), sz = Math.sin(z);
    return qNormalize([
      sx * cy * cz + cx * sy * sz,
      cx * sy * cz - sx * cy * sz,
      cx * cy * sz + sx * sy * cz,
      cx * cy * cz - sx * sy * sz,
    ]);
  }

  // ---------- Clip sampling ----------
  function clipDuration() {
    if (!state.clip) return 0;
    const frames = state.clip.frames || [];
    return Math.max(0, Number(state.clip.duration_s ?? frames[frames.length - 1]?.time ?? 0));
  }
  function variantOf(id) {
    return state.clip?.variants?.find(v => v.id === id) || state.clip?.variants?.[0] || null;
  }
  function sampleClip(t) {
    if (!state.clip || state.clipId === 'bind') return { pose: new Map(), root: [0, 0, 0] };
    const frames = state.clip.frames || [];
    if (!frames.length) return { pose: new Map(), root: [0, 0, 0] };
    const duration = clipDuration();
    const tt = clamp(t, 0, duration);
    let i = 0;
    while (i + 1 < frames.length && frames[i + 1].time <= tt + 1e-12) i++;
    const a = frames[i], b = frames[Math.min(i + 1, frames.length - 1)];
    const alpha = b.time > a.time ? clamp((tt - a.time) / (b.time - a.time), 0, 1) : 0;
    const pose = new Map();
    for (const [name, e0] of Object.entries(a.pose || {})) {
      const e1 = b.pose?.[name] || e0;
      const t0 = e0.translation || [0, 0, 0], t1 = e1.translation || [0, 0, 0];
      pose.set(name, {
        rotation: qSlerp(qNormalize(e0.rotation || [0, 0, 0, 1]), qNormalize(e1.rotation || [0, 0, 0, 1]), alpha),
        translation: [t0[0] + (t1[0] - t0[0]) * alpha, t0[1] + (t1[1] - t0[1]) * alpha, t0[2] + (t1[2] - t0[2]) * alpha],
      });
    }
    const v = variantOf(state.variantId);
    let root = [0, 0, 0];
    if (v && v.root_translation_policy === 'frame_root_translation') {
      const r0 = a.root_translation || [0, 0, 0], r1 = b.root_translation || [0, 0, 0];
      root = [r0[0] + (r1[0] - r0[0]) * alpha, r0[1] + (r1[1] - r0[1]) * alpha, r0[2] + (r1[2] - r0[2]) * alpha];
    }
    return { pose, root };
  }

  // ---------- Local skinned evaluation ----------
  function solvePose() {
    const d = state.detail;
    if (!d) return null;
    const t0 = performance.now();
    const sample = sampleClip(state.time);
    const n = d.joints.length;
    const worlds = new Array(n);
    const skins = new Array(n);
    const skinFlat = new Float32Array(n * 16);
    const headPos = new Array(n);
    const tailPos = new Array(n);
    const poseEntries = sample.pose;
    // Canonical clip entries are local deltas relative to the studio rig rest.
    // Convert them into canonical world-space rotation deltas, then apply those
    // world deltas to the custom rest skeleton. This lets a T-pose static mesh
    // retarget a clip authored on the studio A-pose rest without keeping the
    // imported T-pose arm span during locomotion.
    const canon = state.canonicalRig?.joints || [];
    const worldDelta = new Array(n);
    const restAlign = new Array(n).fill([0, 0, 0, 1]);
    if (canon.length === n) {
      for (let i = 0; i < n; i++) {
        const cj = canon[i];
        const entry = poseEntries.get(cj.name);
        const localQ = entry ? qNormalize(entry.rotation) : [0, 0, 0, 1];
        const restW = qNormalize(cj.rest_orientation_xyzw || [0, 0, 0, 1]);
        const conj = qMul(qMul(restW, localQ), qInv(restW));
        const parentIdx = cj.parent ? canon.findIndex(x => x.name === cj.parent) : -1;
        worldDelta[i] = parentIdx >= 0 && worldDelta[parentIdx] ? qMul(worldDelta[parentIdx], conj) : conj;
        const dj = d.joints[i];
        if (state.clipId !== 'bind' && dj.name !== 'las_motion_root') {
          const cd = [cj.rest_tail[0] - cj.rest_head[0], cj.rest_tail[1] - cj.rest_head[1], cj.rest_tail[2] - cj.rest_head[2]];
          const ud = [dj.bind_tail[0] - dj.bind_head[0], dj.bind_tail[1] - dj.bind_head[1], dj.bind_tail[2] - dj.bind_head[2]];
          restAlign[i] = qBetween(ud, cd);
        }
      }
    }
    let parentRestRot = [0, 0, 0, 1];
    const worldsRest = new Array(n);
    const restWorldRots = new Array(n);
    const posedParentRots = new Array(n);
    for (let i = 0; i < n; i++) {
      const j = d.joints[i];
      const bindLocal = new THREE.Matrix4().fromArray(j.bind_local);
      const bindWorldInv = new THREE.Matrix4().fromArray(j.bind_world_inv);
      const entry = poseEntries.get(j.name);
      let tr = entry ? entry.translation.slice() : [0, 0, 0];
      if (j.name === 'las_motion_root') {
        tr[0] += sample.root[0]; tr[1] += sample.root[1]; tr[2] += sample.root[2];
      }
      const restWorld = j.parent_index == null ? bindLocal.clone() : worldsRest[j.parent_index].clone().multiply(bindLocal);
      worldsRest[i] = restWorld;
      const restRotQ = new THREE.Quaternion().setFromRotationMatrix(restWorld).toArray();
      restWorldRots[i] = restRotQ;
      const parentRestQ = j.parent_index == null ? [0, 0, 0, 1] : restWorldRots[j.parent_index];
      const localRestQ = qMul(qInv(parentRestQ), restRotQ);
      const dw = worldDelta[i] || [0, 0, 0, 1];
      const desiredWorldQ = qMul(qMul(dw, restAlign[i]), restRotQ);
      const parentPosedQ = j.parent_index == null ? [0, 0, 0, 1] : posedParentRots[j.parent_index];
      const posedLocalQ = qMul(qInv(parentPosedQ), desiredWorldQ);
      let deltaQ = qMul(qInv(localRestQ), posedLocalQ);
      const mq = state.manual.get(j.name);
      if (mq) deltaQ = qMul(deltaQ, qFromEulerDegXYZDeg(mq));
      const delta = new THREE.Matrix4().compose(
        new THREE.Vector3(tr[0], tr[1], tr[2]),
        new THREE.Quaternion(deltaQ[0], deltaQ[1], deltaQ[2], deltaQ[3]),
        new THREE.Vector3(1, 1, 1),
      );
      const local = bindLocal.clone().multiply(delta);
      const world = j.parent_index == null ? local : worlds[j.parent_index].clone().multiply(local);
      worlds[i] = world;
      const actualPosedQ = new THREE.Quaternion().setFromRotationMatrix(world).toArray();
      posedParentRots[i] = actualPosedQ;
      const skin = world.clone().multiply(bindWorldInv);
      skins[i] = skin;
      skin.toArray(skinFlat, i * 16);
      const hv = new THREE.Vector3(...j.bind_head).applyMatrix4(skin);
      const tv = new THREE.Vector3(...j.bind_tail).applyMatrix4(skin);
      headPos[i] = [hv.x, hv.y, hv.z];
      tailPos[i] = [tv.x, tv.y, tv.z];
    }
    const solveMs = performance.now() - t0;
    const t1 = performance.now();
    const vc = d.vertex_count;
    const basePos = d.positions, baseNrm = d.normals;
    const wj = d.weight_joints, wv = d.weight_values;
    const outPos = new Float32Array(vc * 3), outNrm = new Float32Array(vc * 3);
    let minX = Infinity, minY = Infinity, minZ = Infinity, maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
    let nonFinite = 0;
    for (let vi = 0; vi < vc; vi++) {
      const x = basePos[vi * 3], y = basePos[vi * 3 + 1], z = basePos[vi * 3 + 2];
      const nx = baseNrm[vi * 3], ny = baseNrm[vi * 3 + 1], nz = baseNrm[vi * 3 + 2];
      let px = 0, py = 0, pz = 0, ax = 0, ay = 0, az = 0;
      for (let k = 0; k < 4; k++) {
        const w = wv[vi * 4 + k];
        if (w <= 0) continue;
        const o = wj[vi * 4 + k] * 16;
        const m0 = skinFlat[o], m1 = skinFlat[o + 1], m2 = skinFlat[o + 2];
        const m4 = skinFlat[o + 4], m5 = skinFlat[o + 5], m6 = skinFlat[o + 6];
        const m8 = skinFlat[o + 8], m9 = skinFlat[o + 9], m10 = skinFlat[o + 10];
        const m12 = skinFlat[o + 12], m13 = skinFlat[o + 13], m14 = skinFlat[o + 14];
        px += w * (m0 * x + m4 * y + m8 * z + m12);
        py += w * (m1 * x + m5 * y + m9 * z + m13);
        pz += w * (m2 * x + m6 * y + m10 * z + m14);
        if (nx || ny || nz) {
          ax += w * (m0 * nx + m4 * ny + m8 * nz);
          ay += w * (m1 * nx + m5 * ny + m9 * nz);
          az += w * (m2 * nx + m6 * ny + m10 * nz);
        }
      }
      if (!Number.isFinite(px) || !Number.isFinite(py) || !Number.isFinite(pz)) nonFinite++;
      if (px < minX) minX = px; if (px > maxX) maxX = px;
      if (py < minY) minY = py; if (py > maxY) maxY = py;
      if (pz < minZ) minZ = pz; if (pz > maxZ) maxZ = pz;
      // canonical LAS -> viewer [-x, z, y], matching Character/Animation Studio.
      outPos[vi * 3] = -px; outPos[vi * 3 + 1] = pz; outPos[vi * 3 + 2] = py;
      const nl = Math.hypot(ax, ay, az) || 0;
      outNrm[vi * 3] = nl ? -ax / nl : 0; outNrm[vi * 3 + 1] = nl ? az / nl : 0; outNrm[vi * 3 + 2] = nl ? ay / nl : 0;
    }
    const skinMs = performance.now() - t1;
    return {
      skinFlat, worlds, headPos, tailPos, outPos, outNrm, nonFinite,
      bounds: { min: [minX, minY, minZ], max: [maxX, maxY, maxZ] },
      solveMs, skinMs,
    };
  }

  // ---------- Viewer ----------
  function setupViewer() {
    const host = $('custom-viewport');
    if (typeof THREE === 'undefined') {
      $('custom-webgl-error').hidden = false;
      $('custom-webgl-error').textContent = 'Three.js failed to load from the local vendor bundle.';
      return null;
    }
    let renderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
    } catch (e) {
      $('custom-webgl-error').hidden = false;
      $('custom-webgl-error').textContent = `WebGL preview unavailable: ${e.message}`;
      return null;
    }
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.05;
    host.appendChild(renderer.domElement);
    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x101821);
    scene.fog = new THREE.Fog(0x101821, 6, 14);
    const camera = new THREE.PerspectiveCamera(38, 1, 0.01, 30);
    scene.add(new THREE.HemisphereLight(0xfff4e6, 0x34465a, 1.55));
    for (const [x, y, z, power, color] of [[3, 4, 4, 2.3, 0xffe8d0], [-4, 2.4, 1.5, 1.2, 0xaedbff], [0, 3, -4, 1.5, 0xffd2aa]]) {
      const l = new THREE.DirectionalLight(color, power); l.position.set(x, y, z); scene.add(l);
    }
    const grid = new THREE.GridHelper(5, 20, 0x31465a, 0x1b2935);
    grid.material.transparent = true; grid.material.opacity = 0.55; scene.add(grid);
    const ground = new THREE.Mesh(new THREE.CircleGeometry(2.7, 64), new THREE.MeshStandardMaterial({ color: 0x14202a, roughness: 0.95, metalness: 0 }));
    ground.rotation.x = -Math.PI / 2; ground.position.y = -0.002; scene.add(ground);
    const group = new THREE.Group(); scene.add(group);
    const skeletonLines = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicMaterial({ color: 0x7ec8ff, transparent: true, opacity: 0.85, depthTest: false }));
    skeletonLines.renderOrder = 5; group.add(skeletonLines);
    const skeletonPoints = new THREE.Points(new THREE.BufferGeometry(), new THREE.PointsMaterial({ color: 0xffd27a, size: 0.024, sizeAttenuation: true, depthTest: false }));
    skeletonPoints.renderOrder = 6; group.add(skeletonPoints);
    const selectedJointMarker = new THREE.Mesh(new THREE.SphereGeometry(0.028, 12, 8), new THREE.MeshBasicMaterial({ color: 0xff5d7a, depthTest: false }));
    selectedJointMarker.renderOrder = 7; group.add(selectedJointMarker);
    const viewer = {
      renderer, scene, camera, group,
      mesh: null, geometry: null, material: null, textures: {},
      skeletonLines, skeletonPoints, selectedJointMarker,
      resizeObserver: null,
    };
    const resize = () => {
      const w = Math.max(1, host.clientWidth), h = Math.max(1, host.clientHeight);
      renderer.setSize(w, h, false);
      camera.aspect = w / h; camera.updateProjectionMatrix();
    };
    viewer.resizeObserver = new ResizeObserver(resize); viewer.resizeObserver.observe(host); resize();
    let drag = null;
    renderer.domElement.addEventListener('contextmenu', e => e.preventDefault());
    renderer.domElement.addEventListener('pointerdown', e => {
      drag = { x: e.clientX, y: e.clientY, pan: e.button !== 0 && !e.shiftKey };
      renderer.domElement.setPointerCapture?.(e.pointerId);
    });
    renderer.domElement.addEventListener('pointermove', e => {
      if (!drag) return;
      const dx = e.clientX - drag.x, dy = e.clientY - drag.y; drag.x = e.clientX; drag.y = e.clientY;
      const pan = drag.pan || e.shiftKey;
      if (pan) {
        const right = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 0);
        const up = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 1);
        state.cam.target.addScaledVector(right, -dx * state.cam.dist * 0.0012).addScaledVector(up, dy * state.cam.dist * 0.0012);
      } else {
        state.cam.yaw -= dx * 0.006;
        state.cam.pitch = clamp(state.cam.pitch + dy * 0.005, -1.25, 1.25);
      }
      renderScene();
    });
    const endDrag = () => { drag = null; };
    renderer.domElement.addEventListener('pointerup', endDrag);
    renderer.domElement.addEventListener('pointercancel', endDrag);
    renderer.domElement.addEventListener('wheel', e => {
      e.preventDefault();
      state.cam.dist = clamp(state.cam.dist * Math.exp(e.deltaY * 0.001), 0.8, 9.0);
      renderScene();
    }, { passive: false });
    return viewer;
  }

  function disposeModel() {
    const v = state.viewer; if (!v) return;
    if (v.mesh) { v.group.remove(v.mesh); }
    v.geometry?.dispose();
    v.material?.dispose();
    for (const t of Object.values(v.textures || {})) t?.dispose?.();
    v.textures = {};
    v.mesh = null; v.geometry = null; v.material = null;
    v.skeletonLines.geometry.dispose(); v.skeletonLines.geometry = new THREE.BufferGeometry();
    v.skeletonPoints.geometry.dispose(); v.skeletonPoints.geometry = new THREE.BufferGeometry();
  }

  function createModelVisual(detail) {
    const v = state.viewer; if (!v) return;
    disposeModel();
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(detail.vertex_count * 3), 3));
    geo.setAttribute('normal', new THREE.BufferAttribute(new Float32Array(detail.vertex_count * 3), 3));
    geo.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(detail.uvs), 2));
    geo.setIndex(new THREE.BufferAttribute(new Uint32Array(detail.indices), 1));
    const mat = new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.62, metalness: 0.35, side: THREE.DoubleSide });
    const mesh = new THREE.Mesh(geo, mat); mesh.frustumCulled = false;
    v.group.add(mesh);
    v.mesh = mesh; v.geometry = geo; v.material = mat;
    const loader = new THREE.TextureLoader();
    const urls = detail.texture_urls || {};
    const load = (kind, cb) => {
      if (!urls[kind]) return;
      loader.load(urls[kind], (tex) => {
        if (state.detail?.id !== detail.id) { tex.dispose(); return; }
        if (kind === 'base') tex.colorSpace = THREE.SRGBColorSpace;
        tex.anisotropy = Math.min(8, v.renderer.capabilities.getMaxAnisotropy());
        v.textures[kind] = tex; cb(tex); applyMaterialOptions();
      }, undefined, () => {});
    };
    load('base', tex => { mat.map = state.showTexture && !state.clay ? tex : null; mat.needsUpdate = true; renderScene(); });
    load('normal', tex => { mat.normalMap = state.showTexture && !state.clay ? tex : null; mat.normalScale = new THREE.Vector2(1, 1); mat.needsUpdate = true; renderScene(); });
    load('roughness', tex => { mat.roughnessMap = state.showTexture && !state.clay ? tex : null; mat.roughness = 1; mat.needsUpdate = true; renderScene(); });
    load('metallic', tex => { mat.metalnessMap = state.showTexture && !state.clay ? tex : null; mat.metalness = 1; mat.needsUpdate = true; renderScene(); });
  }

  function applyMaterialOptions() {
    const v = state.viewer, mat = v?.material; if (!mat) return;
    const useTex = state.showTexture && !state.clay;
    mat.wireframe = state.showWire;
    mat.color.set(state.clay ? 0xb8b2aa : 0xffffff);
    mat.roughness = state.clay ? 0.88 : (v.textures.roughness ? 1 : 0.62);
    mat.metalness = state.clay ? 0.0 : (v.textures.metallic ? 1 : 0.35);
    mat.map = useTex ? (v.textures.base || null) : null;
    mat.normalMap = useTex ? (v.textures.normal || null) : null;
    mat.roughnessMap = useTex ? (v.textures.roughness || null) : null;
    mat.metalnessMap = useTex ? (v.textures.metallic || null) : null;
    mat.needsUpdate = true;
  }

  function renderScene() {
    const v = state.viewer; if (!v || !state.detail) return;
    const solved = state.lastSolve; if (!solved) return;
    const vc = state.detail.vertex_count;
    const pa = v.geometry.attributes.position, na = v.geometry.attributes.normal;
    pa.array.set(solved.outPos); na.array.set(solved.outNrm);
    pa.needsUpdate = true; na.needsUpdate = true;
    v.geometry.computeBoundingSphere();
    // Skeleton lines/points in viewer coordinates.
    const lpos = [];
    const ppos = [];
    const jn = state.detail.joints;
    for (let i = 0; i < jn.length; i++) {
      const h = solved.headPos[i], t = solved.tailPos[i];
      const hv = viewerPos(h[0], h[1], h[2]), tv = viewerPos(t[0], t[1], t[2]);
      lpos.push(...hv, ...tv);
      if (jn[i].weighted) ppos.push(...hv);
    }
    v.skeletonLines.geometry.dispose();
    v.skeletonLines.geometry = new THREE.BufferGeometry();
    v.skeletonLines.geometry.setAttribute('position', new THREE.Float32BufferAttribute(lpos, 3));
    v.skeletonPoints.geometry.dispose();
    v.skeletonPoints.geometry = new THREE.BufferGeometry();
    v.skeletonPoints.geometry.setAttribute('position', new THREE.Float32BufferAttribute(ppos, 3));
    const showSkeleton = state.showSkeleton;
    v.skeletonLines.visible = showSkeleton; v.skeletonPoints.visible = showSkeleton;
    const sj = jn.find(j => j.name === state.selectedJoint);
    const si = sj?.index ?? -1;
    if (si >= 0 && showSkeleton) {
      const h = solved.headPos[si];
      v.selectedJointMarker.position.set(...viewerPos(h[0], h[1], h[2]));
      v.selectedJointMarker.visible = true;
    } else v.selectedJointMarker.visible = false;
    const cam = state.cam;
    const cp = Math.cos(cam.pitch);
    v.camera.position.set(
      cam.target.x + cam.dist * cp * Math.sin(cam.yaw),
      cam.target.y + cam.dist * Math.sin(cam.pitch),
      cam.target.z + cam.dist * cp * Math.cos(cam.yaw),
    );
    v.camera.lookAt(cam.target);
    v.renderer.render(v.scene, v.camera);
  }

  function updateMeshFromSolve(solved) {
    state.lastSolve = solved;
    state.lastSolveMs = solved.solveMs; state.lastSkinMs = solved.skinMs;
    renderScene();
  }
  function evaluateAndRender() {
    if (!state.detail) return null;
    const solved = solvePose();
    if (solved) updateMeshFromSolve(solved);
    updateTimelineLabels();
    return solved;
  }
  function updateTimelineLabels() {
    const dur = clipDuration();
    $('custom-time-label').textContent = `${state.clipId === 'bind' ? 'bind' : state.clipId} · ${state.time.toFixed(3)} / ${dur.toFixed(3)} s`;
    $('custom-play-status').textContent = state.playing ? `playing · ${state.speed.toFixed(2)}×` : 'paused';
    const tl = $('custom-timeline');
    tl.max = String(Math.max(dur, 0.001));
    if (document.activeElement !== tl) tl.value = String(state.time);
    $('custom-status').textContent = state.detail
      ? `${state.detail.vertex_count.toLocaleString()} render verts · ${state.detail.triangle_count.toLocaleString()} tris · ${state.detail.joints.filter(j => j.weighted).length} weighted joints · ${state.detail.bounds_max.map(v => v.toFixed(2)).join(' × ')} m · local solve ${state.lastSolveMs.toFixed(2)} ms: skin ${state.lastSkinMs.toFixed(2)} ms`
      : 'Select or import a model.';
    $('custom-viewport-empty').hidden = !!state.detail;
  }

  // ---------- Model/clip loading ----------
  function refreshClipOptions() {
    const sel = $('custom-clip'); sel.innerHTML = '';
    const bind = document.createElement('option'); bind.value = 'bind'; bind.textContent = 'Bind / rest pose'; sel.appendChild(bind);
    for (const clip of state.clips) {
      const o = document.createElement('option'); o.value = clip.animation_id;
      o.textContent = `${clip.name || clip.animation_id} (${clip.animation_id})`;
      sel.appendChild(o);
    }
    sel.value = state.clipId;
  }
  function refreshVariantOptions() {
    const sel = $('custom-variant'); sel.innerHTML = '';
    const variants = state.clip?.variants || [];
    for (const v of variants) {
      const o = document.createElement('option'); o.value = v.id; o.textContent = v.label || v.id; sel.appendChild(o);
    }
    sel.disabled = !variants.length;
    if (variants.some(v => v.id === state.variantId)) sel.value = state.variantId;
    else if (variants.length) { state.variantId = variants[0].id; sel.value = state.variantId; }
  }
  async function loadClip(id) {
    state.clipId = id; state.clip = null; state.time = 0; state.playing = false;
    refreshClipOptions();
    if (id !== 'bind') {
      try {
        let clip = state.clipsById.get(id);
        if (!clip) { clip = await fetchJson(`/api/animations/${encodeURIComponent(id)}`); state.clipsById.set(id, clip); }
        state.clip = clip;
      } catch (e) {
        state.error = e.message; toast(`Clip load failed: ${e.message}`, true);
      }
    }
    const variants = state.clip?.variants || [];
    if (!variants.some(v => v.id === state.variantId)) state.variantId = variants.some(v => v.id === 'in_place') ? 'in_place' : (variants[0]?.id || 'in_place');
    refreshVariantOptions();
    evaluateAndRender();
  }
  function refreshModelList() {
    const host = $('custom-model-list'); host.innerHTML = '';
    if (!state.models.length) { host.innerHTML = '<div class="hint">No custom models imported yet.</div>'; return; }
    for (const m of state.models) {
      const btn = document.createElement('button'); btn.type = 'button';
      btn.className = `btn custom-model-btn${m.id === state.modelId ? ' active' : ''}`;
      btn.dataset.customModelId = m.id;
      btn.innerHTML = `<strong>${escapeHtml(m.name || m.id)}</strong><small>${escapeHtml(m.id)} · ${m.vertex_count.toLocaleString()} verts · ${m.triangle_count.toLocaleString()} tris</small>`;
      btn.addEventListener('click', () => selectModel(m.id));
      host.appendChild(btn);
    }
  }
  function escapeHtml(s) { return String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])); }
  async function refreshModels(selectId = null) {
    const data = await fetchJson('/api/custom-models');
    state.models = data.models || [];
    if (selectId) state.modelId = selectId;
    if (!state.models.some(m => m.id === state.modelId)) state.modelId = state.models[0]?.id || null;
    refreshModelList();
    if (state.modelId) await selectModel(state.modelId); else renderModelInfo(null);
  }
  async function selectModel(id) {
    state.modelId = id;
    state.playing = false; state.error = null;
    refreshModelList();
    try {
      const detail = await fetchJson(`/api/custom-models/${encodeURIComponent(id)}`);
      state.detail = detail; state.manual.clear();
      const mid = (detail.bounds_min[2] + detail.bounds_max[2]) * 0.5;
      state.cam.target.set(0, detail.bounds_max[2] * 0.5, 0);
      state.cam.dist = Math.max(2.3, detail.height_m * 1.85);
      state.cam.yaw = -0.48; state.cam.pitch = 0.10;
      createModelVisual(detail);
      refreshJointOptions();
      renderModelInfo(detail);
      evaluateAndRender();
    } catch (e) {
      state.error = e.message; toast(`Model load failed: ${e.message}`, true);
      $('custom-import-error').textContent = e.message;
    }
  }
  function refreshJointOptions() {
    const sel = $('custom-joint-select'); sel.innerHTML = '';
    for (const j of state.detail?.joints || []) {
      const o = document.createElement('option'); o.value = j.name;
      o.textContent = `${j.name}${j.weighted ? '' : ' · marker'}`;
      sel.appendChild(o);
    }
    if (state.detail && !state.detail.joints.some(j => j.name === state.selectedJoint)) state.selectedJoint = 'mixamorig:Hips';
    sel.value = state.selectedJoint;
    syncJointSliders();
  }
  function renderModelInfo(d) {
    const stats = $('custom-model-stats'), raw = $('custom-model-raw'), warn = $('custom-model-warnings');
    if (!d) {
      $('custom-model-title').textContent = 'No model selected.';
      stats.innerHTML = ''; raw.textContent = ''; warn.textContent = ''; return;
    }
    $('custom-model-title').textContent = `${d.name} · ${d.id}`;
    const auto = d.autorig || {}, w = auto.weights || {};
    const rows = [
      ['source verts', d.source_vertex_count], ['render verts', d.vertex_count],
      ['triangles', d.triangle_count], ['height m', Number(d.height_m).toFixed(3)],
      ['joints', d.joints?.length || 0], ['weighted joints', w.weighted_joints ?? '-'],
      ['max influences', w.max_influences ?? '-'], ['unweighted', w.unweighted ?? '-'],
      ['weight sum', w.weight_sum_min != null ? `${Number(w.weight_sum_min).toFixed(4)}..${Number(w.weight_sum_max).toFixed(4)}` : '-'],
      ['textures', Object.keys(d.texture_files || {}).join(', ') || 'none'],
    ];
    stats.innerHTML = rows.map(([k, v]) => `<span>${escapeHtml(k)}</span><span>${escapeHtml(v)}</span>`).join('');
    raw.textContent = JSON.stringify({ autorig: { method: auto.method, height_scale: auto.height_scale, arm_span_m: auto.arm_span_m, shoulder_x_m: auto.shoulder_x_m, wrist_x_m: auto.wrist_x_m, pose_assumption: auto.pose_assumption, notes: auto.notes, weights: w, texture_sources: auto.texture_sources }, coordinate_conversion: d.coordinate_conversion, bounds_min: d.bounds_min, bounds_max: d.bounds_max }, null, 2);
    warn.textContent = [...(d.warnings || []), ...(auto.notes ? [auto.notes] : [])].join('\n');
  }
  function syncJointSliders() {
    const mq = state.manual.get(state.selectedJoint) || [0, 0, 0];
    ['x', 'y', 'z'].forEach((ax, i) => {
      const el = $(`custom-rot-${ax}`); if (el) el.value = String(mq[i]);
      const val = $(`custom-rot-${ax}-val`); if (val) val.textContent = String(Math.round(mq[i]));
    });
  }

  async function importFile(file) {
    $('custom-import-status').textContent = `Importing ${file.name}…`;
    $('custom-import-error').textContent = '';
    try {
      const body = await file.arrayBuffer();
      const res = await fetch(`/api/custom-models/import?filename=${encodeURIComponent(file.name)}`, {
        method: 'POST', headers: { 'Content-Type': 'application/octet-stream' }, body,
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data.message || data.error || `import HTTP ${res.status}`);
      $('custom-import-status').textContent = `Imported ${data.model_id} · ${data.model.vertex_count.toLocaleString()} render verts, ${data.model.autorig?.weights?.weighted_joints ?? '?'} weighted joints`;
      await refreshModels(data.model_id);
      toast(`Imported and auto-rigged ${data.model.name || data.model_id}`);
    } catch (e) {
      $('custom-import-error').textContent = e.message;
      $('custom-import-status').textContent = 'Import failed';
      toast(`Import failed: ${e.message}`, true);
    }
  }

  // ---------- Playback ----------
  function tick(now) {
    state.raf = 0;
    if (!state.playing) return;
    const dt = Math.min((now - (state.lastRaf || now)) / 1000, 0.1);
    state.lastRaf = now;
    const dur = clipDuration();
    if (dur > 0) {
      state.time += dt * state.speed;
      if (state.time > dur) {
        if (state.loop) state.time %= dur; else { state.time = dur; state.playing = false; }
      }
      updateTimelineLabels();
      evaluateAndRender();
    } else state.playing = false;
    if (state.playing) state.raf = requestAnimationFrame(tick);
  }
  function setPlaying(on) {
    state.playing = !!on && !!state.clip;
    state.lastRaf = performance.now();
    if (state.playing && !state.raf) state.raf = requestAnimationFrame(tick);
    updateTimelineLabels();
  }

  function bindUi() {
    $('custom-import-btn').addEventListener('click', () => $('custom-file').click());
    $('custom-file').addEventListener('change', (e) => { const f = e.target.files?.[0]; if (f) importFile(f); e.target.value = ''; });
    $('custom-reload-btn').addEventListener('click', () => refreshModels().catch(e => toast(`Refresh failed: ${e.message}`, true)));
    $('custom-clip').addEventListener('change', (e) => loadClip(e.target.value));
    $('custom-variant').addEventListener('change', (e) => { state.variantId = e.target.value; evaluateAndRender(); });
    $('custom-play-btn').addEventListener('click', () => setPlaying(true));
    $('custom-pause-btn').addEventListener('click', () => setPlaying(false));
    $('custom-reset-btn').addEventListener('click', () => { setPlaying(false); state.time = 0; loadClip('bind'); });
    $('custom-speed').addEventListener('input', (e) => { state.speed = Number(e.target.value); $('custom-speed-label').textContent = `${state.speed.toFixed(2)}×`; updateTimelineLabels(); });
    $('custom-timeline').addEventListener('input', (e) => { state.time = Number(e.target.value); updateTimelineLabels(); evaluateAndRender(); });
    $('custom-joint-select').addEventListener('change', (e) => { state.selectedJoint = e.target.value; syncJointSliders(); renderScene(); });
    ['x', 'y', 'z'].forEach((ax, i) => {
      $(`custom-rot-${ax}`).addEventListener('input', (e) => {
        const cur = state.manual.get(state.selectedJoint) || [0, 0, 0];
        cur[i] = Number(e.target.value); state.manual.set(state.selectedJoint, cur);
        $(`custom-rot-${ax}-val`).textContent = String(Math.round(cur[i]));
        evaluateAndRender();
      });
    });
    $('custom-reset-joint-btn').addEventListener('click', () => { state.manual.clear(); syncJointSliders(); evaluateAndRender(); });
    $('custom-show-skeleton').addEventListener('change', (e) => { state.showSkeleton = e.target.checked; renderScene(); });
    $('custom-show-wire').addEventListener('change', (e) => { state.showWire = e.target.checked; applyMaterialOptions(); renderScene(); });
    $('custom-show-texture').addEventListener('change', (e) => { state.showTexture = e.target.checked; state.clay = !e.target.checked; applyMaterialOptions(); renderScene(); });
    document.querySelectorAll('[data-camera-view]').forEach(btn => {
      btn.addEventListener('click', () => {
        const view = btn.dataset.cameraView;
        state.cam.pitch = 0.08;
        if (view === 'front') state.cam.yaw = 0;
        else if (view === 'three') state.cam.yaw = -0.56;
        else if (view === 'side') state.cam.yaw = Math.PI / 2;
        else state.cam.yaw = Math.PI;
        state.cam.dist = Math.max(2.3, (state.detail?.height_m || 1.85) * 1.82);
        if (state.detail) state.cam.target.set(0, state.detail.bounds_max[2] * 0.5, 0);
        renderScene();
      });
    });
  }

  async function init() {
    bindUi();
    state.viewer = setupViewer();
    try {
      const [models, anims, rig] = await Promise.all([fetchJson('/api/custom-models'), fetchJson('/api/animations'), fetchJson('/api/rig')]);
      state.canonicalRig = rig;
      state.models = models.models || [];
      state.clips = anims.animations || [];
      refreshClipOptions();
      refreshVariantOptions();
      refreshModelList();
      if (state.models.length) {
        await selectModel(state.models.some(m => m.id === 'meshy_ai_crimson_iron_warlord_20261220_texture_remesh_tri') ? 'meshy_ai_crimson_iron_warlord_20261220_texture_remesh_tri' : state.models[0].id);
      } else renderModelInfo(null);
    } catch (e) {
      state.error = e.message;
      $('custom-import-error').textContent = e.message;
    }
    state.ready = true;
    state._readyResolve?.();
    updateTimelineLabels();
  }

  window.customModels = {
    isReady: () => state.ready,
    ready: readyPromise,
    refreshModels,
    selectModel,
    loadClip,
    setTime: (t) => { state.time = Number(t); evaluateAndRender(); },
    setPlaying,
    getModels: () => clone(state.models),
    getState: () => ({
      modelId: state.modelId, clipId: state.clipId, clipReady: state.clipId === 'bind' || !!state.clip, variantId: state.variantId, time: state.time,
      playing: state.playing, speed: state.speed, manual: Object.fromEntries(state.manual),
      showSkeleton: state.showSkeleton, showWire: state.showWire, showTexture: state.showTexture,
      lastSolveMs: state.lastSolveMs, lastSkinMs: state.lastSkinMs, error: state.error,
      renderVertices: state.detail?.vertex_count || 0, triangles: state.detail?.triangle_count || 0,
      jointCount: state.detail?.joints?.length || 0, weightedJoints: state.detail?.joints?.filter(j => j.weighted).length || 0,
      textureMaps: state.detail ? Object.keys(state.detail.texture_files || {}) : [],
      hasViewer: !!state.viewer, bounds: state.lastSolve?.bounds || null, nonFinite: state.lastSolve?.nonFinite ?? 0,
    }),
    getSolved: () => state.lastSolve ? {
      bounds: state.lastSolve.bounds, nonFinite: state.lastSolve.nonFinite,
      headPositions: state.lastSolve.headPos, tailPositions: state.lastSolve.tailPos,
      positions: Array.from(state.lastSolve.outPos), normals: Array.from(state.lastSolve.outNrm),
    } : null,
    setManualJoint: (name, deg) => { state.manual.set(name, deg || [0, 0, 0]); evaluateAndRender(); },
    resetManual: () => { state.manual.clear(); syncJointSliders(); evaluateAndRender(); },
  };
  if (document.readyState === 'loading') window.addEventListener('DOMContentLoaded', () => { init().catch(e => { state.error = e.message; console.error(e); }); });
  else init().catch(e => { state.error = e.message; console.error(e); });
})();
