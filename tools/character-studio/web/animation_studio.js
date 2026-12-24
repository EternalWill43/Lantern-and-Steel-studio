/* Animation Studio workspace — presentation client + local display-rate evaluator.
 * Rust remains authoritative for scene/clip definitions, parity endpoint and
 * export. Live playback samples clips, composes layers, solves FK, skins body
 * (and optional parts) and updates sockets locally with zero per-frame HTTP.
 */
(() => {
  'use strict';
  const $ = (id) => document.getElementById(id);
  const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
  const clone = (v) => JSON.parse(JSON.stringify(v));
  const Q = window.LASPoseCompose;
  const IDQ = [0, 0, 0, 1];
  const BODY_PRESETS = [
    { id: 'human_female', label: 'Human female' },
    { id: 'human_male', label: 'Human male' },
    { id: 'dark_elf_male', label: 'Dark elf male' },
    { id: 'dark_elf_female', label: 'Dark elf female' },
    { id: 'tall_slender', label: 'Tall / slender' },
    { id: 'short_stocky', label: 'Short / stocky' },
  ];
  const studio = {
    payload: null, rig: null, mesh: null, catalog: null, partsCatalog: null,
    weights: null, bind: null, state: null, config: null, timeline: null,
    partDetails: new Map(), activeParts: new Set(['cc0_elegant_blouse']),
    shieldVisible: true, swordVisible: true, skeletonVisible: false, lastDirectionDeg: 0,
    authoredClips: null, authoredClipId: null, authoringDraft: null, authoringActive: false,
    actorFacing: null, sharedTarget: [0.45, 0.55, 1.62],
    attackDefinitions: null, attackId: null, attackDraft: null, attackActive: false, attackStatus: '',
    attackCanceled: null, attackEventLog: [], attackInterruptedAt: null, attackBaseline: null,
    attackBackup: null, attackScrubTime: 0, attackStoreWarnings: [], attackLedger: null,
    collisionResult: null, collisionAuto: false, collisionBusy: false, collisionCompareReference: false, collisionScenarioNote: '',
    collisionOverlays: { shapes: true, ghosts: true, paths: true, contacts: true, target: true },
    collisionSelectedShapeId: null,
    interactive: { active: false, keys: new Set(), attack: null, shield: null, shieldTemplate: null, backup: null, mouseTarget: 'gaze', lastWrapped: 0, baseSpeed: 0.8 },
    poseDirty: true, cameraDirty: true, overlayDirty: true, sceneDirty: true,
    rafPending: false, rafId: 0, frameRequested: false, inAnimate: false, disposed: false, disposeReason: null,
    _attackDraftRevision: 0, _sourceContentVersion: 0, _attackValidationCache: null,
    _fingerprintCache: new WeakMap(), collisionRequestRevision: 0, collisionAbortController: null,
    _lastEvalMs: 0, _lastSolveMs: 0, _lastUploadMs: 0, _lastUiMs: 0,
    _frameTimingEnabled: false, _frameTiming: [],
    perfCounters: { solveLocalCalls: 0, evaluateCalls: 0, geometryUploads: 0, renders: 0, rafTicks: 0, overlayUpdates: 0,
      validationComputations: 0, fingerprintComputations: 0, fullStaticSyncs: 0, liveUiUpdates: 0,
      collisionAsyncRequests: 0, collisionStaleRejected: 0, lifecycleDisposals: 0 },
    authoringSelectedFrame: 0, authoringHistory: [], authoringRedo: [],
    authoringBackup: null, authoringStatus: '', authoringTargetName: 'right_hand',
    authoredStoreWarnings: [], equipment: null, contactCorrection: null, authoredLastAction: '',

    timelineTime: 0, playing: false, loop: true, speed: 1,
    selectedEvent: 'gesture', selectedJoint: 'mixamorig:Spine2',
    muted: new Set(), solo: null,
    viewer: null, lastEval: null, bindToken: 0, armToken: 0, armTurns: null, armBody: '', armsClear: true,
    profile: { frames: [], current: null, fps: 0, rafHz: 0, poseHz: 0, frameCount: 0, lastFpsTime: performance.now(), lastUiUpdate: 0,
      rafTicks: 0, evaluatedPoses: 0, renderedFrames: 0, windowStart: performance.now(), windowRaf: 0, windowEval: 0, windowRender: 0 },
    lastError: null, ready: false,
  };
  const readyPromise = new Promise((resolve) => { studio._readyResolve = resolve; });
  function toast(msg, isErr = false) {
    const el = $('studio-toast');
    el.textContent = msg;
    el.hidden = false;
    el.style.borderColor = isErr ? '#a84f4f' : '#3a708f';
    clearTimeout(toast._t);
    toast._t = setTimeout(() => { el.hidden = true; }, 2800);
  }
  function setTextIfChanged(el, text) {
    if (!el) return false;
    if (el.__lastText === text) return false;
    el.textContent = text; el.__lastText = text; return true;
  }
  function setValueIfChanged(el, value) {
    if (!el) return false;
    const v = String(value);
    if (el.value === v) return false;
    el.value = v; return true;
  }
  function setHtmlIfChanged(el, html) {
    if (!el) return false;
    if (el.__lastHtml === html) return false;
    el.innerHTML = html; el.__lastHtml = html; return true;
  }
  function detailsOpenFor(contentId) {
    const el = $(contentId); if (!el) return false;
    const d = el.closest('details'); return !d || d.open;
  }
  function viewerPos(x, y, z) { return [-x, z, y]; }
  function qcols(q) {
    let [x, y, z, w] = q;
    const n = Math.hypot(x, y, z, w) || 1;
    x /= n; y /= n; z /= n; w /= n;
    const xx = x * x, yy = y * y, zz = z * z, xy = x * y, xz = x * z, yz = y * z;
    const wx = w * x, wy = w * y, wz = w * z;
    const m = new Float64Array(16);
    m[0] = 1 - 2 * (yy + zz); m[1] = 2 * (xy + wz); m[2] = 2 * (xz - wy); m[3] = 0;
    m[4] = 2 * (xy - wz); m[5] = 1 - 2 * (xx + zz); m[6] = 2 * (yz + wx); m[7] = 0;
    m[8] = 2 * (xz + wy); m[9] = 2 * (yz - wx); m[10] = 1 - 2 * (xx + yy); m[11] = 0;
    m[12] = 0; m[13] = 0; m[14] = 0; m[15] = 1;
    return m;
  }
  function mat4Mul(out, a, b) {
    for (let c = 0; c < 4; c++) {
      const b0 = b[c * 4], b1 = b[c * 4 + 1], b2 = b[c * 4 + 2], b3 = b[c * 4 + 3];
      out[c * 4] = a[0] * b0 + a[4] * b1 + a[8] * b2 + a[12] * b3;
      out[c * 4 + 1] = a[1] * b0 + a[5] * b1 + a[9] * b2 + a[13] * b3;
      out[c * 4 + 2] = a[2] * b0 + a[6] * b1 + a[10] * b2 + a[14] * b3;
      out[c * 4 + 3] = a[3] * b0 + a[7] * b1 + a[11] * b2 + a[15] * b3;
    }
  }
  function transformPoint(m, x, y, z) {
    return [m[0] * x + m[4] * y + m[8] * z + m[12], m[1] * x + m[5] * y + m[9] * z + m[13], m[2] * x + m[6] * y + m[10] * z + m[14]];
  }
  function hexColor(hex) { const c = new THREE.Color(); c.setStyle(hex || '#ffffff', THREE.SRGBColorSpace); return c; }

  // ---------- Data loading ----------
  async function fetchJson(url) {
    const r = await fetch(url);
    if (!r.ok) throw new Error(`${url} HTTP ${r.status}`);
    return await r.json();
  }
  async function loadSkinWeights() {
    if (studio.weights) return studio.weights;
    const buf = await (await fetch('/api/rig/skin-weights')).arrayBuffer();
    const view = new DataView(buf);
    const metaLen = view.getUint32(0, true);
    const meta = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, metaLen)));
    const base = 4 + ((metaLen + 3) & ~3);
    const weightsOffset = base;
    const jointOffset = weightsOffset + meta.total_influences * 4;
    const countsOffset = jointOffset + meta.total_influences;
    studio.weights = {
      meta,
      weights: new Float32Array(buf, weightsOffset, meta.total_influences),
      jointIndices: new Uint8Array(buf, jointOffset, meta.total_influences),
      counts: new Uint8Array(buf, countsOffset, meta.vertex_count),
    };
    return studio.weights;
  }
  function bodyStateForPreset(id) {
    if (id === 'from_editor') return clone(studio.editorState);
    const presets = studio.catalog.presets || [];
    const base = presets.find((p) => p.id === id) || presets[0];
    const st = clone(base.state);
    if (id === 'tall_slender') { st.macro.height = 1; st.macro.weight = 0; st.macro.muscle = 0; st.name = 'Tall slender preview'; st.preset = null; }
    if (id === 'short_stocky') { st.macro.height = 0; st.macro.weight = 1; st.macro.muscle = 0.5; st.name = 'Short stocky preview'; st.preset = null; }
    return st;
  }
  function applyPartsToState() {
    if (!studio.state) return;
    const parts = {};
    for (const id of studio.activeParts) {
      const detail = studio.partDetails.get(id);
      const summary = (studio.partsCatalog.parts || []).find((p) => p.part_id === id);
      const revision = detail?.revision ?? summary?.revision ?? 1;
      const tint = summary?.material?.default_tint || '#FFFFFF';
      parts[id] = { version: revision, tint, hue_shift: 0, saturation: 1, brightness: 1,
        wireframe: false, apply_body_mask: true, ...studio.editorState?.parts?.[id], visible: true };
      if (summary?.attachment?.fit_profile) parts[id].fit_profile ??= summary.attachment.fit_profile;
    }
    studio.state.parts = parts;
  }
  function selectPart(id, visible) {
    if (!visible) { studio.activeParts.delete(id); return; }
    const part = studio.partsCatalog.parts.find(p => p.part_id === id);
    if (!part) throw Error(`Unknown part ${id}`);
    for (const other of studio.partsCatalog.parts) {
      if (other.slots.some(s => part.slots.includes(s))) studio.activeParts.delete(other.part_id);
    }
    studio.activeParts.add(id);
  }
  async function ensurePartDetail(id) {
    if (!studio.partDetails.has(id)) {
      const detail = await fetchJson(`/api/parts/${encodeURIComponent(id)}`);
      const wraw = detail.weights || [];
      const counts = new Uint8Array(wraw.length);
      const jidx = [], wval = [];
      wraw.forEach((entries, vi) => { counts[vi] = entries.length; for (const [j, w] of entries) { jidx.push(j); wval.push(w); } });
      const tris = [];
      for (const t of detail.mesh.triangle_vertices || []) tris.push(t[0], t[1], t[2]);
      const pd = {
        detail, counts, jointIndices: new Uint16Array(jidx), weights: new Float32Array(wval),
        triangleVertices: new Uint32Array(tris),
        gp: new Float32Array(detail.mesh.vertex_count * 3),
        gn: new Float32Array(detail.mesh.vertex_count * 3),
        accum: new Float64Array(detail.mesh.vertex_count * 3),
      };
      studio.partDetails.set(id, pd);
      ensurePartMesh(id);
    }
    return studio.partDetails.get(id);
  }
  function ensurePartMesh(id) {
    const viewer = studio.viewer; if (!viewer) return;
    if (viewer.partMeshes.has(id)) return;
    const pd = studio.partDetails.get(id); if (!pd) return;
    const d = pd.detail;
    const geo = new THREE.BufferGeometry();
    const rc = d.mesh.render_to_vertex.length;
    geo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(rc * 3), 3));
    geo.setAttribute('normal', new THREE.BufferAttribute(new Float32Array(rc * 3), 3));
    geo.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(d.mesh.uvs), 2));
    geo.setIndex(new THREE.BufferAttribute(new Uint32Array(d.mesh.indices), 1));
    const mat = new THREE.MeshStandardMaterial({
      color: hexColor(d.material.default_tint || '#ffffff'),
      roughness: Number(d.material.roughness ?? 0.7), metalness: Number(d.material.metallic ?? 0),
      side: d.material.double_sided ? THREE.DoubleSide : THREE.FrontSide,
    });
    mat.map = partDiffuse(d);
    const mesh = new THREE.Mesh(geo, mat);
    mesh.userData.characterPart = id;
    mesh.frustumCulled = false; mesh.visible = false; mesh.castShadow = true; mesh.receiveShadow = true;
    viewer.scene.add(mesh);
    viewer.partMeshes.set(id, { mesh, geo, mat });
  }
  async function fetchBind() {
    // A newly equipped part may not exist in the previous bind. Only the
    // latest request can install its buffers, including while paused.
    const token = ++studio.bindToken;
    try {
      const st = clone(studio.state); st.rig = null;
      const res = await fetch('/api/rig/playback-bind', {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ revision: token, state: st }),
      });
      if (!res.ok) throw new Error(`bind HTTP ${res.status}`);
      const buf = await res.arrayBuffer();
      if (token !== studio.bindToken) return;
      const view = new DataView(buf);
      const metaLen = view.getUint32(0, true);
      const meta = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, metaLen)));
      const base = 4 + ((metaLen + 3) & ~3);
      const basePositions = new Float32Array(buf, base, meta.base_positions_float_count);
      const parts = new Map();
      for (const p of meta.parts || []) {
        const off = base + Number(p.data_byte_offset || 0);
        parts.set(p.part_id, { basePositions: new Float32Array(buf, off, p.base_positions_float_count), vertexCount: p.vertex_count });
      }
      const joints = meta.joints.map((j) => ({
        index: j.index, name: j.name, parent: j.parent,
        parentIndex: j.parent_index == null ? -1 : j.parent_index,
        bindLocal: Float64Array.from(j.bind_local_cols),
        bindLocalQ: Array.isArray(j.bind_local_rotation_xyzw) ? Q.quatNormalize(j.bind_local_rotation_xyzw) : [0, 0, 0, 1],
        bindWorldInv: Float64Array.from(j.bind_world_inv_cols),
        bindHead: j.bind_head, bindTail: j.bind_tail, role: j.role, semanticAlias: j.semantic_alias,
      }));
      const sockets = meta.sockets.map((s) => ({
        name: s.name, parent: s.parent, parentIndex: s.parent_index == null ? -1 : s.parent_index,
        localTranslation: s.local_translation,
        localRotationCols: Float64Array.from(qcols(s.local_rotation_xyzw)),
      }));
      studio.bind = { meta, basePositions, parts, joints, sockets, vertexCount: meta.base_positions_float_count / 3 };
      if (token === studio.bindToken) studio.lastError = null;
    } catch (err) {
      if (token === studio.bindToken) {
        studio.lastError = err.message;
        toast(`Bind refresh failed: ${err.message}`, true);
      }
    }
  }
  async function reloadBodyPreset(id) {
    studio.state = bodyStateForPreset(id);
    applyPartsToState();
    await refreshEquipmentAndBind();
  }
  // How far this body needs its arms turned to miss hips and head. Measured
  // once per body or outfit; playback only reads it.
  async function fetchArmTurns() {
    const st = { ...clone(studio.state), rig: null, parts: {}, materials: undefined };
    const body = JSON.stringify(st);
    if (body === studio.armBody) return; // clothes do not change the turns
    studio.armBody = body;
    const token = ++studio.armToken;
    try {
      const res = await fetch('/api/studio/arm-clearance', {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ state: st }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data.error?.message || `HTTP ${res.status}`);
      if (token === studio.armToken) studio.armTurns = data;
    } catch (err) {
      if (token === studio.armToken) { studio.armBody = ''; toast(`Arm clearance not updated: ${err.message}`, true); }
    }
    syncArmTurnsUi();
  }
  /** Turns the composer adds to walks and the attack. Stored clips never
   *  change; editing one shows it exactly as stored. */
  function clipTurns() {
    const a = studio.armTurns;
    if (!a || !studio.armsClear || studio.authoringActive) return {};
    return a.clip_turns;
  }
  function syncArmTurnsUi() {
    const a = studio.armTurns, box = $('studio-arms-clear');
    if (!box) return;
    box.checked = studio.armsClear;
    if (!a) return;
    const arms = (list) => list.map((x) => `${x.joint.includes('Left') ? 'left' : 'right'} ${x.out_deg.toFixed(1)}°`).join(', ');
    box.parentElement.title = `Forward walk: ${arms(a.walks.find((w) => w.clip === 'locomotion_walk_fwd_v1').arms)}. `
      + a.clearances.map((c) => `Attack: right arm up to ${c.peak_deg.toFixed(1)}° clear of the head.`).join(' ')
      + ' Untick to play the stored clips as they are.';
  }
  async function refreshEquipmentAndBind() {
    for (const id of studio.activeParts) { await ensurePartDetail(id); ensurePartMesh(id); }
    applyPartsToState();
    applyBodyMask();
    applyEquipmentMaterials();
    await Promise.all([fetchBind(), fetchArmTurns()]);
  }

  // ---------- Three.js viewer ----------
  function setupViewer() {
    if (typeof THREE === 'undefined') { $('studio-webgl-error').hidden = false; $('studio-webgl-error').textContent = 'Three.js failed to load.'; return null; }
    const host = $('studio-viewport');
    let renderer;
    try { renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true }); }
    catch (err) { $('studio-webgl-error').hidden = false; $('studio-webgl-error').textContent = `WebGL unavailable: ${err.message}`; return null; }
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 0.98;
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    renderer.setClearColor(0x000000, 0);
    host.appendChild(renderer.domElement);
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(31, 1, 0.05, 40);
    scene.add(new THREE.HemisphereLight(0xdcecff, 0x2b2e35, 0.7));
    const key = new THREE.DirectionalLight(0xfff2e0, 1.8); key.position.set(2.6, 3.8, 4.2); key.target.position.set(0, 0.95, 0); key.castShadow = true; key.shadow.mapSize.set(1024, 1024); key.shadow.camera.left = -1.5; key.shadow.camera.right = 1.5; key.shadow.camera.top = 2.2; key.shadow.camera.bottom = -0.3; scene.add(key, key.target);
    const fill = new THREE.DirectionalLight(0x9fc6ff, 0.36); fill.position.set(-3.2, 1.8, 2.8); scene.add(fill);
    const rim = new THREE.DirectionalLight(0xcfe4ff, 0.6); rim.position.set(-0.5, 3.0, -4.0); scene.add(rim);
    const ground = new THREE.Mesh(new THREE.CircleGeometry(3.0, 64), new THREE.ShadowMaterial({ color: 0x000000, opacity: 0.25, transparent: true }));
    ground.rotation.x = -Math.PI / 2; ground.receiveShadow = true; scene.add(ground);
    const grid = new THREE.GridHelper(5.2, 32, 0x5a7188, 0x2c3948); grid.position.y = 0.003; grid.material.transparent = true; grid.material.opacity = 0.55; scene.add(grid);
    // Body geometry
    const mesh = studio.mesh;
    const geo = new THREE.BufferGeometry();
    const rc = mesh.render_vertex_count;
    geo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(rc * 3), 3));
    geo.setAttribute('normal', new THREE.BufferAttribute(new Float32Array(rc * 3), 3));
    geo.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(mesh.uvs), 2));
    const mats = (mesh.materials || []).map((m) => new THREE.MeshStandardMaterial({ color: hexColor(m.base_color), roughness: Number(m.roughness ?? 0.65), metalness: 0.0 }));
    while (mats.length < 5) mats.push(new THREE.MeshStandardMaterial({ color: 0x8a909a, roughness: 0.8 }));
    const body = new THREE.Mesh(geo, mats);
    body.userData.characterPart = 'body';
    body.castShadow = true; body.receiveShadow = true; body.frustumCulled = false;
    scene.add(body);
    // Procedural shield proxy attached to socket_shield.L.
    const shield = new THREE.Group();
    const discMat = new THREE.MeshStandardMaterial({ color: 0x6f8194, roughness: 0.48, metalness: 0.35, side: THREE.DoubleSide });
    const rimMat = new THREE.MeshStandardMaterial({ color: 0x9a8c6b, roughness: 0.5, metalness: 0.35 });
    const bossMat = new THREE.MeshStandardMaterial({ color: 0xcfd6dd, roughness: 0.3, metalness: 0.7 });
    const disc = new THREE.Mesh(new THREE.CylinderGeometry(0.17, 0.17, 0.022, 32), discMat); disc.rotation.x = Math.PI / 2; disc.castShadow = true; shield.add(disc);
    const rimMesh = new THREE.Mesh(new THREE.TorusGeometry(0.17, 0.014, 8, 36), rimMat); shield.add(rimMesh);
    const boss = new THREE.Mesh(new THREE.SphereGeometry(0.038, 16, 10), bossMat); boss.position.z = 0.025; shield.add(boss);
    shield.visible = false; scene.add(shield);
    // Procedural staff and paired dagger proxies for containment families (validation placeholders).
    const staff = new THREE.Group();
    const staffMat = new THREE.MeshStandardMaterial({ color: 0x8a6a43, roughness: 0.65, metalness: 0.15 });
    const staffShaft = new THREE.Mesh(new THREE.CylinderGeometry(0.022, 0.026, 1.62, 10), staffMat); staffShaft.castShadow = true; staff.add(staffShaft);
    const staffHead = new THREE.Mesh(new THREE.OctahedronGeometry(0.055, 0), new THREE.MeshStandardMaterial({ color: 0x9fb4c8, roughness: 0.35, metalness: 0.6 }));
    staffHead.position.y = 0.81; staff.add(staffHead);
    staff.visible = false; scene.add(staff);
    const makeDagger = () => {
      const g = new THREE.Group();
      const blade = new THREE.Mesh(new THREE.ConeGeometry(0.028, 0.34, 8), new THREE.MeshStandardMaterial({ color: 0xc7d2dc, roughness: 0.28, metalness: 0.75 }));
      blade.position.y = 0.17; blade.castShadow = true; g.add(blade);
      const guard = new THREE.Mesh(new THREE.BoxGeometry(0.11, 0.018, 0.03), new THREE.MeshStandardMaterial({ color: 0x9a8c6b, roughness: 0.5, metalness: 0.4 }));
      guard.position.y = -0.005; g.add(guard);
      const grip = new THREE.Mesh(new THREE.CylinderGeometry(0.018, 0.02, 0.12, 8), staffMat); grip.position.y = -0.075; g.add(grip);
      g.visible = false; scene.add(g); return g;
    };
    const daggerL = makeDagger(), daggerR = makeDagger();
    // Procedural sword proxy attached to socket_grip.R via editable grip transform.
    const sword = new THREE.Group();
    const swordBladeMat = new THREE.MeshStandardMaterial({ color: 0xcbd7e2, roughness: 0.26, metalness: 0.8 });
    const swordHiltMat = new THREE.MeshStandardMaterial({ color: 0x6e5a3a, roughness: 0.65, metalness: 0.2 });
    const swordBlade = new THREE.Mesh(new THREE.BoxGeometry(0.052, 0.76, 0.014), swordBladeMat); swordBlade.position.y = 0.43; swordBlade.castShadow = true; sword.add(swordBlade);
    const swordTip = new THREE.Mesh(new THREE.ConeGeometry(0.036, 0.11, 4), swordBladeMat); swordTip.position.y = 0.865; swordTip.rotation.y = Math.PI / 4; sword.add(swordTip);
    const swordGuard = new THREE.Mesh(new THREE.BoxGeometry(0.19, 0.026, 0.036), new THREE.MeshStandardMaterial({ color: 0x9a8c6b, roughness: 0.5, metalness: 0.4 })); swordGuard.position.y = 0.035; sword.add(swordGuard);
    const swordGrip = new THREE.Mesh(new THREE.CylinderGeometry(0.017, 0.019, 0.13, 8), swordHiltMat); swordGrip.position.y = -0.04; sword.add(swordGrip);
    const swordPommel = new THREE.Mesh(new THREE.SphereGeometry(0.027, 10, 8), swordHiltMat); swordPommel.position.y = -0.11; sword.add(swordPommel);
    sword.visible = false; scene.add(sword);
    // Procedural focus target gizmo (orange sphere + axes + ring).
    const targetGroup = new THREE.Group();
    const targetMat = new THREE.MeshBasicMaterial({ color: 0xffb347, depthTest: false, transparent: true, opacity: 0.95 });
    const targetSphere = new THREE.Mesh(new THREE.SphereGeometry(0.032, 16, 10), targetMat); targetSphere.renderOrder = 20; targetGroup.add(targetSphere);
    const targetRing = new THREE.Mesh(new THREE.TorusGeometry(0.072, 0.006, 8, 28), targetMat); targetRing.renderOrder = 20; targetGroup.add(targetRing);
    const targetAxesGeo = new THREE.BufferGeometry();
    targetAxesGeo.setAttribute('position', new THREE.BufferAttribute(new Float32Array([0, 0, 0, 0.16, 0, 0, 0, 0, 0, 0, 0.16, 0, 0, 0, 0, 0, 0, 0.16]), 3));
    const targetAxes = new THREE.LineSegments(targetAxesGeo, new THREE.LineBasicMaterial({ color: 0xffd28a, depthTest: false, transparent: true, opacity: 0.9 }));
    targetAxes.renderOrder = 19; targetGroup.add(targetAxes);
    targetGroup.visible = false; scene.add(targetGroup);
    // Independent shield-hand target gizmo (teal cube + ring).
    const shieldTargetGroup = new THREE.Group();
    const shieldTargetMat = new THREE.MeshBasicMaterial({ color: 0x5fd0c2, depthTest: false, transparent: true, opacity: 0.95 });
    const shieldTargetCube = new THREE.Mesh(new THREE.BoxGeometry(0.052, 0.052, 0.052), shieldTargetMat); shieldTargetCube.renderOrder = 20; shieldTargetGroup.add(shieldTargetCube);
    const shieldTargetRing = new THREE.Mesh(new THREE.TorusGeometry(0.07, 0.006, 8, 28), shieldTargetMat); shieldTargetRing.renderOrder = 20; shieldTargetGroup.add(shieldTargetRing);
    shieldTargetGroup.visible = false; scene.add(shieldTargetGroup);
    // Authored right-hand wrist target gizmo (magenta sphere + ring) and selected joint marker.
    const wristGizmo = new THREE.Group();
    const wristMat = new THREE.MeshBasicMaterial({ color: 0xe58bff, depthTest: false, transparent: true, opacity: 0.95 });
    const wristSphere = new THREE.Mesh(new THREE.SphereGeometry(0.03, 14, 10), wristMat); wristSphere.renderOrder = 20; wristGizmo.add(wristSphere);
    const wristRing = new THREE.Mesh(new THREE.TorusGeometry(0.066, 0.006, 8, 26), wristMat); wristRing.renderOrder = 20; wristGizmo.add(wristRing);
    wristGizmo.visible = false; scene.add(wristGizmo);
    const jointMarker = new THREE.Group();
    const jointMat = new THREE.MeshBasicMaterial({ color: 0xffe066, depthTest: false, transparent: true, opacity: 0.95 });
    const jointSphere = new THREE.Mesh(new THREE.SphereGeometry(0.026, 12, 8), jointMat); jointSphere.renderOrder = 21; jointMarker.add(jointSphere);
    const jointRing = new THREE.Mesh(new THREE.TorusGeometry(0.055, 0.005, 8, 22), jointMat); jointRing.renderOrder = 21; jointMarker.add(jointRing);
    jointMarker.visible = false; scene.add(jointMarker);
    // Actor facing / world movement / gaze indicators (blue/green/orange).
    const actorFacingArrow = new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), new THREE.Vector3(0, 0, 0), 0.86, 0x6fb7ff, 0.15, 0.09);
    actorFacingArrow.visible = false; scene.add(actorFacingArrow);
    const movementArrow = new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), new THREE.Vector3(0, 0, 0), 0.68, 0x7ee787, 0.13, 0.08);
    movementArrow.visible = false; scene.add(movementArrow);
    const gazeRayGeo = new THREE.BufferGeometry();
    gazeRayGeo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(6), 3));
    const gazeRay = new THREE.Line(gazeRayGeo, new THREE.LineBasicMaterial({ color: 0xffb347, transparent: true, opacity: 0.85, depthTest: false }));
    gazeRay.frustumCulled = false; gazeRay.renderOrder = 18; gazeRay.visible = false; scene.add(gazeRay);
    const actorFacingAnchor = new THREE.Object3D(); scene.add(actorFacingAnchor);
    const movementAnchor = new THREE.Object3D(); scene.add(movementAnchor);
    const gazeDirectionAnchor = new THREE.Object3D(); scene.add(gazeDirectionAnchor);
    // Optional skeleton overlay
    const skelGeo = new THREE.BufferGeometry();
    skelGeo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(66 * 2 * 3), 3));
    const skel = new THREE.LineSegments(skelGeo, new THREE.LineBasicMaterial({ color: 0xffd46a, transparent: true, opacity: 0.75 }));
    skel.frustumCulled = false; skel.visible = false; scene.add(skel);
    const collisionShapesGroup = new THREE.Group(); collisionShapesGroup.name = 'collision_attack_shapes'; scene.add(collisionShapesGroup);
    const collisionTargetGroup = new THREE.Group(); collisionTargetGroup.name = 'collision_target_shapes'; scene.add(collisionTargetGroup);
    const collisionGhostGroup = new THREE.Group(); collisionGhostGroup.name = 'collision_sweep_samples'; scene.add(collisionGhostGroup);
    const collisionPathGroup = new THREE.Group(); collisionPathGroup.name = 'collision_sweep_paths'; scene.add(collisionPathGroup);
    const collisionContactGroup = new THREE.Group(); collisionContactGroup.name = 'collision_contacts'; scene.add(collisionContactGroup);
    const viewer = {
      renderer, scene, camera, geo, body, mats, shield, sword, staff, daggerL, daggerR, targetGizmo: targetGroup,
      shieldTargetGizmo: shieldTargetGroup, wristGizmo, jointMarker, skel, skelGeo,
      actorFacingArrow, movementArrow, gazeRay, gazeRayGeo, actorFacingAnchor, movementAnchor, gazeDirectionAnchor,
      collisionShapesGroup, collisionTargetGroup, collisionGhostGroup, collisionPathGroup, collisionContactGroup,
      collisionMeshCache: new Map(), collisionResultRef: null, keyLight: key, grid,
      partMeshes: new Map(), cam: { yaw: 0.42, pitch: 0.14, dist: 3.25, target: new THREE.Vector3(0, 0.94, 0) },
      width: 1, height: 1,
    };
    studio.viewer = viewer;
    applyBodyMask();
    updateCamera();
    // Simple orbit/pan/zoom + draggable focus target gizmo.
    let drag = null;
    const raycaster = new THREE.Raycaster();
    const dragPlane = new THREE.Plane();
    const dragHit = new THREE.Vector3();
    function gizmoScreenDist(tg, clientX, clientY) {
      if (!tg || !tg.visible) return Infinity;
      const rect = renderer.domElement.getBoundingClientRect();
      const p = tg.position.clone().project(camera);
      const sx = rect.left + (p.x * 0.5 + 0.5) * rect.width;
      const sy = rect.top + (-p.y * 0.5 + 0.5) * rect.height;
      return Math.hypot(clientX - sx, clientY - sy);
    }
    renderer.domElement.addEventListener('contextmenu', (e) => e.preventDefault());
    function pickNearestJoint(clientX, clientY) {
      const r = studio.lastEval; if (!r) return null;
      const rect = renderer.domElement.getBoundingClientRect();
      let best = null, bestDist = 24;
      for (let i = 0; i < r.jointHeads.length; i++) {
        const hp = r.jointHeads[i];
        const vp = viewerPos(hp[0], hp[1], hp[2]);
        const p = new THREE.Vector3(vp[0], vp[1], vp[2]).project(camera);
        const sx = rect.left + (p.x * 0.5 + 0.5) * rect.width;
        const sy = rect.top + (-p.y * 0.5 + 0.5) * rect.height;
        const d = Math.hypot(clientX - sx, clientY - sy);
        if (d < bestDist) { bestDist = d; best = studio.payload.joints[i]; }
      }
      return best;
    }
    renderer.domElement.addEventListener('pointerdown', (e) => {
      const attDist = gizmoScreenDist(viewer.targetGizmo, e.clientX, e.clientY);
      const shieldDist = gizmoScreenDist(viewer.shieldTargetGizmo, e.clientX, e.clientY);
      const wristDist = gizmoScreenDist(viewer.wristGizmo, e.clientX, e.clientY);
      const minG = Math.min(attDist, shieldDist, wristDist);
      if (minG < 24) {
        let mode = 'target';
        let tg = viewer.targetGizmo;
        if (wristDist === minG) { mode = 'wrist_target'; tg = viewer.wristGizmo; }
        else if (shieldDist === minG) { mode = studio.authoringActive ? 'authored_shield_target' : 'shield_target'; tg = viewer.shieldTargetGizmo; }
        if ((mode === 'wrist_target' || mode === 'authored_shield_target') && studio.authoringActive) authoringBeginEditAtCurrentFrame();
        drag = { mode };
        const normal = new THREE.Vector3(); camera.getWorldDirection(normal);
        dragPlane.setFromNormalAndCoplanarPoint(normal, tg.position);
      } else {
        drag = { mode: (e.button === 2 || e.shiftKey) ? 'pan' : 'orbit', x: e.clientX, y: e.clientY, startX: e.clientX, startY: e.clientY, moved: false, button: e.button };
      }
      renderer.domElement.setPointerCapture(e.pointerId);
    });
    renderer.domElement.addEventListener('pointermove', (e) => {
      if (!drag) return;
      if (drag.mode === 'target' || drag.mode === 'shield_target' || drag.mode === 'wrist_target' || drag.mode === 'authored_shield_target') {
        const rect = renderer.domElement.getBoundingClientRect();
        const ndc = new THREE.Vector2(((e.clientX - rect.left) / rect.width) * 2 - 1, -(((e.clientY - rect.top) / rect.height) * 2 - 1));
        raycaster.setFromCamera(ndc, camera);
        if (raycaster.ray.intersectPlane(dragPlane, dragHit)) {
          const world = [-dragHit.x, dragHit.z, dragHit.y];
          if (drag.mode === 'target') {
            studio.attention.target = world;
            maybeShareFromTargetJS(world);
            syncAttentionUi();
          } else if (drag.mode === 'shield_target') {
            studio.shieldTarget.world_target = world;
            maybeShareFromTargetJS(world);
            syncShieldUi();
          } else if (drag.mode === 'wrist_target') {
            if (studio.authoringActive) {
              const af = studio.lastEval?.actor_facing;
              setAuthoringTargetPositionLive('right_hand', af ? actorToLocalPointJS(af, world) : world);
            } else {
              studio.ikContact.enabled = true; studio.ikContact.target_mode = 'world'; studio.ikContact.world_target = world;
              if (studio.actorFacing?.shared_target) propagateSharedTargetJS(world);
              syncIkUi();
            }
          } else if (drag.mode === 'authored_shield_target') {
            const af = studio.lastEval?.actor_facing;
            const localWorld = af ? actorToLocalPointJS(af, world) : world;
            setAuthoringTargetPositionLive('left_shield', localWorld);
          }
          evaluateAndRender(true);
        }
        return;
      }
      if (Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) > 3) drag.moved = true;
      const dx = e.clientX - drag.x, dy = e.clientY - drag.y; drag.x = e.clientX; drag.y = e.clientY;
      if (drag.mode === 'pan') {
        const right = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 0);
        const up = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 1);
        viewer.cam.target.addScaledVector(right, -dx * 0.0017 * viewer.cam.dist);
        viewer.cam.target.addScaledVector(up, dy * 0.0017 * viewer.cam.dist);
      } else {
        viewer.cam.yaw -= dx * 0.008;
        viewer.cam.pitch = clamp(viewer.cam.pitch + dy * 0.006, -0.5, 0.9);
      }
      updateCamera();
    });
    renderer.domElement.addEventListener('pointerup', (e) => {
      if (drag && drag.mode === 'orbit' && !drag.moved && drag.button === 0) {
        const picked = pickNearestJoint(e.clientX, e.clientY);
        if (picked) selectJointFromViewport(picked);
      }
      drag = null; try { renderer.domElement.releasePointerCapture(e.pointerId); } catch (_) {}
    });
    renderer.domElement.addEventListener('wheel', (e) => {
      e.preventDefault();
      viewer.cam.dist = clamp(viewer.cam.dist * (1 + Math.sign(e.deltaY) * 0.08), 1.15, 7.5);
      updateCamera();
    }, { passive: false });
    return viewer;
  }
  function requestStudioFrame() {
    if (studio.disposed) return false;
    studio.frameRequested = true;
    if (studio.rafPending) return false;
    studio.rafPending = true;
    studio.rafId = requestAnimationFrame(animate);
    return true;
  }
  function updateFrameRateWindow(now) {
    const p = studio.profile;
    const dt = now - p.windowStart;
    if (dt < 500) return;
    p.rafHz = p.windowRaf * 1000 / dt;
    p.poseHz = p.windowEval * 1000 / dt;
    p.fps = p.windowRender * 1000 / dt;
    p.windowStart = now; p.windowRaf = 0; p.windowEval = 0; p.windowRender = 0;
  }
  function resetFrameRateWindow(now = performance.now()) {
    const p = studio.profile;
    p.windowStart = now; p.windowRaf = 0; p.windowEval = 0; p.windowRender = 0;
    p.rafHz = 0; p.poseHz = 0; p.fps = 0;
  }
  function updateCamera() {
    const v = studio.viewer; if (!v) return;
    const c = v.cam;
    const cp = Math.cos(c.pitch), sp = Math.sin(c.pitch);
    v.camera.position.set(c.target.x + Math.sin(c.yaw) * cp * c.dist, c.target.y + sp * c.dist, c.target.z + Math.cos(c.yaw) * cp * c.dist);
    v.camera.lookAt(c.target);
    studio.cameraDirty = true;
    studio.sceneDirty = true;
    requestStudioFrame();
  }
  function resizeRenderer() {
    const v = studio.viewer; if (!v) return;
    const host = $('studio-viewport');
    const w = Math.max(320, host.clientWidth), h = Math.max(200, host.clientHeight);
    if (w === v.width && h === v.height) return;
    v.width = w; v.height = h;
    v.renderer.setSize(w, h, false);
    v.camera.aspect = w / h; v.camera.updateProjectionMatrix();
    studio.cameraDirty = true; studio.sceneDirty = true;
  }
  function applyBodyMask() {
    const v = studio.viewer; if (!v) return;
    const masked = new Set();
    for (const id of studio.activeParts) {
      if (studio.state.parts[id]?.apply_body_mask === false) continue;
      const pd = studio.partDetails.get(id);
      for (const t of (pd?.detail?.mask?.masked_body_triangles || [])) masked.add(t);
    }
    const full = studio.mesh.indices;
    const subs = studio.mesh.submeshes || [];
    const sig = [...masked].sort((a, b) => a - b).join(',');
    if (v.lastMaskSig === sig) return;
    v.lastMaskSig = sig;
    const newIndices = []; const groups = [];
    for (const sub of subs) {
      const triStart = sub.start / 3, triCount = sub.count / 3, gs = newIndices.length;
      for (let t = 0; t < triCount; t++) {
        const tri = triStart + t;
        if (masked.has(tri)) continue;
        newIndices.push(full[tri * 3], full[tri * 3 + 1], full[tri * 3 + 2]);
      }
      const added = newIndices.length - gs;
      if (added > 0) groups.push({ start: gs, count: added, material: sub.material });
    }
    v.geo.clearGroups(); for (const g of groups) v.geo.addGroup(g.start, g.count, g.material);
    v.geo.setIndex(new THREE.BufferAttribute(new Uint32Array(newIndices), 1));
    studio._fullIndices = new Uint32Array(full);
    studio.bodyMaskedCount = masked.size;
  }
  function applyEquipmentMaterials() {
    const v = studio.viewer; if (!v) return;
    const body = studio.state?.materials;
    for (const m of studio.mesh.materials) {
      const color = m.tintable_skin ? body?.skin_srgb : m.key === 'eyes' ? body?.eyes_srgb : null;
      v.mats[m.id].color.copy(hexColor(body?.look === 'clay' ? '#B8B3A8' : color || m.base_color));
      applyPigment(v.mats[m.id], m.key, body?.look);
    }
    for (const [id, pm] of v.partMeshes) {
      const inst = studio.state?.parts?.[id];
      pm.mesh.visible = !!inst?.visible;
      if (!inst) continue;
      const c = hexColor(inst.tint);
      if (inst.hue_shift || inst.saturation !== 1 || inst.brightness !== 1) {
        c.convertLinearToSRGB();
        const {r,g,b} = c, max = Math.max(r,g,b), delta = max - Math.min(r,g,b);
        const h = (delta ? ((max === r ? (g-b)/delta : max === g ? (b-r)/delta+2 : (r-g)/delta+4) / 6) : 0) + inst.hue_shift / 360;
        const s = max ? Math.min(1, delta / max * inst.saturation) : 0, v = Math.min(1, max * inst.brightness);
        c.setHSL(h,v*s/(1-Math.abs(2*v-v*s-1)||1),v*(1-s/2)).convertSRGBToLinear();
      }
      pm.mat.color.copy(c);
      const defaults = studio.partDetails.get(id).detail.material;
      pm.mat.metalness = inst.metallic ?? defaults.metallic;
      pm.mat.roughness = inst.roughness ?? defaults.roughness;
      pm.mat.opacity = inst.opacity ?? defaults.opacity;
      pm.mat.alphaTest = inst.alpha_cutoff ?? 0;
      const blend = pm.mat.opacity < 1 && !pm.mat.alphaTest;
      if (blend !== pm.mat.transparent) pm.mat.needsUpdate = true;
      pm.mat.transparent = blend;
      pm.mat.depthWrite = !pm.mat.transparent;
      pm.mat.wireframe = !!inst.wireframe;
    }
  }

  // ---------- Local composed evaluator (zero per-frame HTTP) ----------
  function runtimeConfig() {
    const events = [];
    for (const ev of studio.config.events) {
      if (studio.solo && ev.id !== studio.solo) continue;
      if (studio.muted.has(ev.id)) continue;
      events.push(ev);
    }
    return {
      joint_count: studio.config.joint_count,
      locomotion_clip_id: studio.config.locomotion_clip_id,
      locomotion_looped: !!studio.config.locomotion_looped,
      locomotion_speed: Number(studio.config.locomotion_speed),
      directional: studio.config.directional ? clone(studio.config.directional) : null,
      clip_turns: clipTurns(),
      events,
    };
  }
  function normalizeDeg(d) { return ((Number(d) % 360) + 360) % 360; }
  function dirLabel(deg) {
    const a = normalizeDeg(deg);
    const labels = ['forward', 'forward-right', 'right', 'back-right', 'back', 'back-left', 'left', 'forward-left'];
    return labels[Math.round(a / 45) % 8];
  }
  function currentDirectionalSpeedDir() {
    const d = studio.config?.directional; if (!d) return { speed: 0, deg: studio.lastDirectionDeg };
    const v = d.velocity || [0, 0];
    const speed = Math.hypot(v[0], v[1]);
    const deg = speed > 1e-9 ? normalizeDeg(Math.atan2(v[0], v[1]) * 180 / Math.PI) : studio.lastDirectionDeg;
    return { speed, deg };
  }
  function directionalModeOptions(family) {
    const modes = studio.payload?.locomotion_templates?.[family] || {};
    const labels = {
      four_cardinal: '4 cardinal clips (forward/right/back/left, 360° blend)',
      eight_directional: '8 directional clips (45° sectors, full 360°)',
    };
    return Object.keys(modes).map((m) => ({ value: m, label: labels[m] || m }));
  }
  function syncDirectionalModeSelect(selectId, family, preferredMode = null) {
    const sel = $(selectId); if (!sel) return null;
    const opts = directionalModeOptions(family);
    if (!opts.length) return null;
    const sig = opts.map((o) => o.value).join(',');
    if (sel.dataset.modeSig !== sig) {
      sel.innerHTML = '';
      for (const o of opts) {
        const el = document.createElement('option'); el.value = o.value; el.textContent = o.label; sel.appendChild(el);
      }
      sel.dataset.modeSig = sig;
    }
    const wanted = opts.some((o) => o.value === preferredMode) ? preferredMode : opts[0].value;
    sel.value = wanted;
    sel.disabled = opts.length <= 1;
    return wanted;
  }
  function applyDirectionalTemplate(family, mode) {
    const templates = studio.payload.locomotion_templates || {};
    const familyTemplates = templates?.[family];
    if (!familyTemplates) throw new Error(`unknown locomotion family ${family}`);
    let requested = mode;
    if (!requested || !familyTemplates[requested]) requested = Object.keys(familyTemplates)[0];
    const tpl = familyTemplates[requested];
    if (!tpl) throw new Error(`unknown locomotion family/mode ${family}/${requested}`);
    const cur = studio.config.directional;
    if (!cur) throw new Error('scenario has no directional locomotion config');
    const preserved = {
      velocity: (cur.velocity || [0, 1.2]).slice(),
      velocity_keys: clone(cur.velocity_keys || []),
      velocity_interpolation: cur.velocity_interpolation || 'linear',
      phase_origin_cycles: cur.phase_origin_cycles || 0,
      idle_blend_speed_m_s: cur.idle_blend_speed_m_s ?? 0.2,
      direction_transition_ms: cur.direction_transition_ms ?? tpl.direction_transition_ms ?? 100,
      mode: requested,
    };
    const next = Object.assign(clone(cur), clone(tpl), preserved, { mode: requested });
    // Template display metadata is not part of the evaluator config contract.
    delete next.recommended_speed_m_s_overridden;
    studio.config.directional = next;
    syncDirectionalModeSelect('loco-mode', family, requested);
    syncDirectionalModeSelect('interactive-mode', family, requested);
    buildConfigDirectionalVelocity();
    return studio.config.directional;
  }
  function buildConfigDirectionalVelocity() {
    const d = studio.config.directional; if (!d) return;
    const speed = Math.max(0, Number(studio.movementSpeed ?? Math.hypot(...(d.velocity || [0, 0]))));
    const deg = normalizeDeg(studio.lastDirectionDeg);
    const rad = deg * Math.PI / 180;
    d.velocity = [Math.sin(rad) * speed, Math.cos(rad) * speed];
    if (d.velocity_keys && d.velocity_keys.length) d.velocity_keys = [];
    d.velocity_interpolation = d.velocity_interpolation || 'linear';
  }
  function setMovementInput(directionDeg, speedMps) {
    if (directionDeg != null && Number.isFinite(Number(directionDeg))) studio.lastDirectionDeg = normalizeDeg(Number(directionDeg));
    if (speedMps != null && Number.isFinite(Number(speedMps))) studio.movementSpeed = clamp(Number(speedMps), 0, 2.5);
    if (studio.movementSpeed == null) studio.movementSpeed = Math.hypot(...(studio.config.directional?.velocity || [0, 1.2]));
    buildConfigDirectionalVelocity();
    return { direction_deg: studio.lastDirectionDeg, speed_m_s: studio.movementSpeed };
  }
  function preparePartBuffers(bind, pd) {
    const id = pd.detail.part_id;
    const pm = studio.viewer?.partMeshes.get(id);
    if (!pm) return null;
    return { pd, pm, bp: bind.parts.get(id) };
  }
  function jointIndex(name) { return studio.payload.joints.indexOf(name); }
  function matrixFK(q, tr) {
    const bind = studio.bind, nJ = bind.joints.length;
    const world = Array.from({ length: nJ }, () => new Float64Array(16));
    const skin = Array.from({ length: nJ }, () => new Float64Array(16));
    const delta = new Float64Array(16), local = new Float64Array(16);
    for (let i = 0; i < nJ; i++) {
      const qi = q[i], ti = tr[i];
      const n = Math.hypot(qi[0], qi[1], qi[2], qi[3]) || 1;
      const x = qi[0] / n, y = qi[1] / n, z = qi[2] / n, w = qi[3] / n;
      const xx = x * x, yy = y * y, zz = z * z, xy = x * y, xz = x * z, yz = y * z;
      const wx = w * x, wy = w * y, wz = w * z;
      delta[0] = 1 - 2 * (yy + zz); delta[1] = 2 * (xy + wz); delta[2] = 2 * (xz - wy); delta[3] = 0;
      delta[4] = 2 * (xy - wz); delta[5] = 1 - 2 * (xx + zz); delta[6] = 2 * (yz + wx); delta[7] = 0;
      delta[8] = 2 * (xz + wy); delta[9] = 2 * (yz - wx); delta[10] = 1 - 2 * (xx + yy); delta[11] = 0;
      delta[12] = ti[0]; delta[13] = ti[1]; delta[14] = ti[2]; delta[15] = 1;
      mat4Mul(local, bind.joints[i].bindLocal, delta);
      if (bind.joints[i].parentIndex >= 0) mat4Mul(world[i], world[bind.joints[i].parentIndex], local);
      else world[i].set(local);
      mat4Mul(skin[i], world[i], bind.joints[i].bindWorldInv);
    }
    const jointHeads = new Array(nJ);
    for (let i = 0; i < nJ; i++) {
      const bh = bind.joints[i].bindHead;
      jointHeads[i] = transformPoint(skin[i], bh[0], bh[1], bh[2]);
    }
    return { world, skin, jointHeads };
  }
  function worldRotQuats(q) {
    const bind = studio.bind, out = new Array(bind.joints.length);
    for (let i = 0; i < bind.joints.length; i++) {
      const local = Q.quatMul(bind.joints[i].bindLocalQ, q[i]);
      const pi = bind.joints[i].parentIndex;
      out[i] = pi >= 0 ? Q.quatMul(out[pi], local) : local;
    }
    return out;
  }
  function attentionTargetRaw(cfg, wrapped, duration, looped) {
    const sampleT = Q.timelineTime(wrapped - Math.max(0, cfg.reaction_delay_s || 0), duration, looped);
    if (cfg.auto_orbit && Math.abs(cfg.orbit_period_s) > 1e-6) {
      const angle = 2 * Math.PI * sampleT / cfg.orbit_period_s;
      return [cfg.target[0] + cfg.orbit_radius_m * Math.cos(angle), cfg.target[1] + cfg.orbit_radius_m * Math.sin(angle), cfg.target[2]];
    }
    return cfg.target.slice();
  }
  // Deterministic target-track smoothing: pure function of timeline time, no stateful
  // per-frame history, so scrubbing/replay/loop wrap stay identical.
  function attentionTargetPosition(cfg, wrapped, duration, looped) {
    const raw = attentionTargetRaw(cfg, wrapped, duration, looped);
    const tauCfg = Number(cfg.smoothing_tau_s || 0);
    if (!cfg.enabled || tauCfg <= 1e-9 || !cfg.auto_orbit) return { target: raw, source: raw, smoothed: false };
    const tau = clamp(tauCfg, 1e-4, 4.0);
    const n = Math.max(2, Math.min(64, Math.round(cfg.smoothing_samples ?? 12)));
    const lookback = 4 * tau;
    const step = lookback / (n - 1);
    const acc = [0, 0, 0]; let wsum = 0;
    for (let k = 0; k < n; k++) {
      const age = k * step, w = Math.exp(-age / tau);
      const p = attentionTargetRaw(cfg, wrapped - age, duration, looped);
      for (let c = 0; c < 3; c++) acc[c] += p[c] * w;
      wsum += w;
    }
    return { target: acc.map((v) => v / wsum), source: raw, smoothed: true };
  }
  function wrapDeg360(v) { let r = v % 360; if (r < 0) r += 360; return r >= 360 - 1e-12 ? 0 : r; }
  function wrapDeg180(v) { let r = ((v + 180) % 360 + 360) % 360 - 180; if (r === -180 && v > 0) r = 180; return r; }
  function actorSecretRotationQ(yawDeg) { return Q.quatAxisAngle([0, 0, 1], -yawDeg * Math.PI / 180); }
  function actorIdentityJS() {
    return { enabled: false, mode: 'gaze_only', turn_style: 'immediate', yaw_deg: 0, desired_yaw_deg: 0, yaw_delta_deg: 0,
      max_turn_rate_deg_s: 0, base_yaw_deg: 0, target_source: 'disabled', target_lost: false, coincident_target: false,
      movement_active: false, movement_frame: 'actor_local', movement_local_velocity: [0, 0], movement_world_velocity: [0, 0],
      movement_world_direction_deg: 0, body_facing_target: null, actor_position: [0, 0, 0], rotation_xyzw: [0, 0, 0, 1],
      world_forward: [0, 1, 0], world_right: [1, 0, 0], note: 'actor facing disabled' };
  }
  function validateActorFacingJS(cfg) {
    if (!cfg) return;
    if (!['gaze_only', 'target_facing', 'travel_facing'].includes(cfg.mode)) throw new Error(`unknown actor facing mode '${cfg.mode}'`);
    if (!['immediate', 'smooth'].includes(cfg.turn_style)) throw new Error(`unknown actor facing turn_style '${cfg.turn_style}'`);
    const rate = Number(cfg.max_turn_rate_deg_s ?? 360);
    if (!Number.isFinite(rate) || rate < 0 || rate > 1440) throw new Error('actor max_turn_rate_deg_s must be finite in 0..1440');
    if (cfg.turn_dt_s != null && (!Number.isFinite(Number(cfg.turn_dt_s)) || Number(cfg.turn_dt_s) < 0 || Number(cfg.turn_dt_s) > 2)) throw new Error('actor turn_dt_s must be finite in 0..2');
    if (!Number.isFinite(Number(cfg.base_yaw_deg ?? 0))) throw new Error('actor base_yaw_deg must be finite');
    if (cfg.previous_yaw_deg != null && !Number.isFinite(Number(cfg.previous_yaw_deg))) throw new Error('actor previous_yaw_deg must be finite');
    const pos = cfg.actor_position || [0, 0, 0];
    if (!pos.every(Number.isFinite)) throw new Error('actor_position must be finite');
    if (cfg.body_facing_target != null && !cfg.body_facing_target.every(Number.isFinite)) throw new Error('actor body_facing_target must be finite');
  }
  function evaluateActorFacingJS(cfg, config, clips, timeS) {
    if (!cfg) return actorIdentityJS();
    validateActorFacingJS(cfg);
    const enabled = cfg.enabled !== false;
    const base = wrapDeg360(Number(cfg.base_yaw_deg ?? 0));
    const mode = !enabled ? 'gaze_only' : cfg.mode;
    const actorPos = (cfg.actor_position || [0, 0, 0]).slice();
    let targetLost = false, coincident = false;
    let desired = base, targetSource = 'base_yaw', bodyTarget = null;
    if (enabled) {
      if (cfg.mode === 'gaze_only') { desired = base; targetSource = 'gaze_only'; }
      else if (cfg.mode === 'target_facing') {
        bodyTarget = cfg.body_facing_target == null ? null : cfg.body_facing_target.slice();
        if (bodyTarget) {
          const dx = bodyTarget[0] - actorPos[0], dy = bodyTarget[1] - actorPos[1];
          if (Math.hypot(dx, dy) < 1e-4) { coincident = true; desired = base; targetSource = 'coincident_target'; }
          else { desired = wrapDeg360(Math.atan2(dx, dy) * 180 / Math.PI); targetSource = 'body_facing_target'; }
        } else { targetLost = true; desired = base; targetSource = 'target_lost'; }
      } else if (cfg.mode === 'travel_facing') {
        const raw = config?.directional ? Q.directionalRawVelocityAtTime(config, clips, timeS) : [0, 0];
        const speed = Math.hypot(raw[0], raw[1]);
        if (speed > 1e-6) { desired = wrapDeg360(Math.atan2(raw[0], raw[1]) * 180 / Math.PI); targetSource = 'movement_direction'; }
        else { desired = base; targetSource = 'no_movement'; }
      } else throw new Error(`unknown actor facing mode '${cfg.mode}'`);
    }
    let yaw = desired, note = '';
    if (enabled && cfg.turn_style === 'smooth') {
      if (cfg.previous_yaw_deg != null) {
        const prev = wrapDeg360(Number(cfg.previous_yaw_deg));
        const dt = Math.max(0, Number(cfg.turn_dt_s ?? 0));
        const delta = wrapDeg180(desired - prev);
        const maxStep = Math.max(0, Number(cfg.max_turn_rate_deg_s ?? 360)) * dt;
        const step = Math.abs(delta) <= maxStep + 1e-12 ? delta : Math.sign(delta) * maxStep;
        yaw = wrapDeg360(prev + step);
        note = Math.abs(wrapDeg180(desired - yaw)) > 1e-9
          ? `smooth NPC turn rate-limited to ${Number(cfg.max_turn_rate_deg_s ?? 360).toFixed(1)} deg/s` : 'smooth turn settled';
      } else note = 'smooth turn settled (no previous yaw supplied)';
    }
    const yawDelta = wrapDeg180(desired - yaw);
    const dirMoveFrame = config?.directional?.movement_frame || 'actor_local';
    const effectiveFrame = enabled && cfg.mode === 'travel_facing' ? 'world' : dirMoveFrame;
    const rawVel = config?.directional ? Q.directionalRawVelocityAtTime(config, clips, timeS) : [0, 0];
    let localVel, worldVel;
    if (effectiveFrame === 'world') {
      localVel = Q.actorWorldToLocalXY(yaw, rawVel);
      worldVel = rawVel.slice();
    } else {
      localVel = rawVel.slice();
      worldVel = Q.actorLocalToWorldXY(yaw, rawVel);
    }
    const movementSpeed = Math.hypot(worldVel[0], worldVel[1]);
    const movementActive = movementSpeed > 1e-6;
    const rad = yaw * Math.PI / 180;
    if (targetLost) note = note ? `${note}; target lost` : 'body-facing target lost; holding base yaw';
    if (coincident) note = note ? `${note}; coincident target` : 'body-facing target coincides with actor; holding base yaw';
    return { enabled, mode, turn_style: cfg.turn_style, yaw_deg: yaw, desired_yaw_deg: desired, yaw_delta_deg: yawDelta,
      max_turn_rate_deg_s: Number(cfg.max_turn_rate_deg_s ?? 360), base_yaw_deg: base, target_source: targetSource,
      target_lost: targetLost, coincident_target: coincident, movement_active: movementActive, movement_frame: effectiveFrame,
      movement_local_velocity: localVel, movement_world_velocity: worldVel,
      movement_world_direction_deg: movementSpeed > 1e-9 ? wrapDeg360(Math.atan2(worldVel[0], worldVel[1]) * 180 / Math.PI) : 0,
      body_facing_target: bodyTarget, actor_position: actorPos, rotation_xyzw: actorSecretRotationQ(yaw),
      world_forward: [Math.sin(rad), Math.cos(rad), 0], world_right: [Math.cos(rad), -Math.sin(rad), 0], note };
  }
  function actorCosSinJS(a) { const r = a.yaw_deg * Math.PI / 180; return [Math.cos(r), Math.sin(r)]; }
  function actorToWorldPointJS(a, p) {
    if (!a) return p.slice();
    const [c, s] = actorCosSinJS(a), o = a.actor_position || [0, 0, 0];
    const dx = p[0] - o[0], dy = p[1] - o[1], dz = p[2] - o[2];
    return [o[0] + dx * c + dy * s, o[1] - dx * s + dy * c, o[2] + dz];
  }
  function actorToLocalPointJS(a, p) {
    if (!a) return p.slice();
    const [c, s] = actorCosSinJS(a), o = a.actor_position || [0, 0, 0];
    const dx = p[0] - o[0], dy = p[1] - o[1], dz = p[2] - o[2];
    return [o[0] + dx * c - dy * s, o[1] + dx * s + dy * c, o[2] + dz];
  }
  function actorToWorldDirJS(a, v) {
    if (!a) return v.slice();
    const [c, s] = actorCosSinJS(a);
    return [v[0] * c + v[1] * s, -v[0] * s + v[1] * c, v[2]];
  }
  function actorToWorldQuatJS(a, q) {
    if (!a) return Q.shortestQuat(q);
    return Q.quatMul(actorSecretRotationQ(a.yaw_deg), Q.shortestQuat(q));
  }
  function actorToLocalQuatJS(a, q) {
    if (!a) return Q.shortestQuat(q);
    return Q.quatMul(Q.quatInv(actorSecretRotationQ(a.yaw_deg)), Q.shortestQuat(q));
  }
  function actorWorldDeltaFromLocalJS(a, delta) {
    if (!a) return Q.shortestQuat(delta);
    const r = actorSecretRotationQ(a.yaw_deg);
    return Q.quatMul(Q.quatMul(r, Q.shortestQuat(delta)), Q.quatInv(r));
  }
  function actorMatrixJS(a) {
    const [c, s] = actorCosSinJS(a), o = a.actor_position || [0, 0, 0];
    return new Float64Array([
      c, -s, 0, 0,
      s, c, 0, 0,
      0, 0, 1, 0,
      o[0], o[1], o[2], 1,
    ]);
  }
  function actorIsNonIdentity(a) {
    if (!a) return false;
    if (Math.abs(a.yaw_deg) > 1e-12) return true;
    const o = a.actor_position || [0, 0, 0];
    return Math.abs(o[0]) > 1e-12 || Math.abs(o[1]) > 1e-12 || Math.abs(o[2]) > 1e-12;
  }
  function applyAttentionJS(cfg, q, tr, claims, wrapped, duration, looped, actor = null) {
    const targetSel = attentionTargetPosition(cfg, wrapped, duration, looped);
    const target = targetSel.target;
    const res = { enabled: !!cfg.enabled, profile: cfg.profile, available: true,
      target_position: target, source_target_position: targetSel.source,
      smoothing_tau_s: Number(cfg.smoothing_tau_s || 0), smoothing_applied: targetSel.smoothed,
      yaw_deg: 0, pitch_deg: 0, raw_angle_deg: 0, clamped_to_cone: false, clamped_to_limits: false, deadzone: false,
      applied_joints: [], skipped_claimed_joints: [], note: '' };
    if (!cfg.enabled) { res.note = 'attention disabled'; return res; }
    let chain;
    if (cfg.profile === 'upper_body') chain = [['mixamorig:Spine1', 0.12], ['mixamorig:Spine2', 0.18], ['mixamorig:Neck', 0.25], ['mixamorig:Head', 0.45]];
    else if (cfg.profile === 'head_neck') chain = [['mixamorig:Neck', 0.35], ['mixamorig:Head', 0.65]];
    else if (cfg.profile === 'eyes_only') { res.available = false; res.note = 'eye-only profile unavailable: LAS Humanoid v1 has no eye bones; use head_neck or upper_body'; return res; }
    else throw new Error(`unknown attention profile '${cfg.profile}'`);
    const headIdx = jointIndex('mixamorig:Head');
    const kin = matrixFK(q, tr);
    const hp = kin.jointHeads[headIdx];
    const localTarget = actor ? actorToLocalPointJS(actor, target) : target;
    const dir = [localTarget[0] - hp[0], localTarget[1] - hp[1], localTarget[2] - hp[2]];
    const aim = Q.aimYawPitch(dir, cfg.deadzone_deg, cfg.cone_half_angle_deg, cfg.max_yaw_deg, cfg.max_pitch_deg);
    res.yaw_deg = aim.yaw_rad * 180 / Math.PI; res.pitch_deg = aim.pitch_rad * 180 / Math.PI; res.raw_angle_deg = aim.raw_angle_rad * 180 / Math.PI;
    res.clamped_to_cone = aim.clamped_to_cone; res.clamped_to_limits = aim.clamped_to_limits; res.deadzone = aim.deadzone;
    if (!aim.valid) { res.note = 'target coincides with head pivot; neutral'; return res; }
    if (aim.deadzone) { res.note = 'target inside dead zone; neutral'; return res; }
    const qTotal = Q.worldAimQuat(aim.yaw_rad, aim.pitch_rad);
    let worldQ = worldRotQuats(q);
    for (const [name, weight] of chain) {
      const idx = jointIndex(name); if (idx < 0) throw new Error(`missing attention joint ${name}`);
      if (claims[idx] && !claims[idx].allow_constraints) { res.skipped_claimed_joints.push(name); continue; }
      const worldDelta = Q.quatSlerp(Q.IDENTITY_Q, qTotal, weight);
      q[idx] = Q.applyWorldDeltaToLocal(q[idx], worldQ[idx], worldDelta);
      res.applied_joints.push(name);
      worldQ = worldRotQuats(q);
    }
    if (!res.skipped_claimed_joints.length) res.note = (res.clamped_to_cone || res.clamped_to_limits) ? 'aimed with cone/limit clamp' : 'aimed';
    else res.note = `partial aim: ${res.skipped_claimed_joints.length} claimed joints skipped`;
    return res;
  }
  function applyIkJS(cfg, q, tr, claims, actor = null, targetInActorLocal = false) {
    const res = { enabled: !!cfg.enabled, available: true, chain: cfg.chain, target_mode: cfg.target_mode,
      anchor_parent: null, target_position: null, wrist_position: null, target_error_m: null, reachable: null, clamped: null,
      target_orientation_xyzw: null, wrist_orientation_xyzw: null, rotational_error_deg: null,
      rotation_applied: false, rotation_clamped: null,
      applied_joints: [], skipped_claimed_joints: [], note: '' };
    if (!cfg.enabled) { res.note = 'IK contact disabled'; return res; }
    let names;
    if (cfg.chain === 'right_arm') names = ['mixamorig:RightArm', 'mixamorig:RightForeArm', 'mixamorig:RightHand'];
    else if (cfg.chain === 'left_arm') names = ['mixamorig:LeftArm', 'mixamorig:LeftForeArm', 'mixamorig:LeftHand'];
    else throw new Error(`unknown IK contact chain '${cfg.chain}'`);
    const [upperIdx, foreIdx, handIdx] = names.map(jointIndex);
    for (let k = 0; k < 3; k++) {
      const c = claims[[upperIdx, foreIdx, handIdx][k]];
      if (c && !c.allow_constraints) res.skipped_claimed_joints.push(names[k]);
    }
    if (res.skipped_claimed_joints.length) { res.note = 'claimed action bones block IK contact'; return res; }
    let kin = matrixFK(q, tr);
    let target;
    if (cfg.target_mode === 'head_relative') {
      const pIdx = jointIndex(cfg.anchor_parent); if (pIdx < 0) throw new Error(`unknown IK anchor parent ${cfg.anchor_parent}`);
      res.anchor_parent = cfg.anchor_parent;
      const bh = studio.bind.joints[pIdx].bindHead;
      target = transformPoint(kin.skin[pIdx], bh[0] + cfg.local_offset[0], bh[1] + cfg.local_offset[1], bh[2] + cfg.local_offset[2]);
    } else if (cfg.target_mode === 'world') {
      target = targetInActorLocal ? cfg.world_target.slice() : (actor ? actorToLocalPointJS(actor, cfg.world_target) : cfg.world_target.slice());
    } else throw new Error(`unknown IK target_mode '${cfg.target_mode}'`);
    const root = kin.jointHeads[upperIdx], elbow = kin.jointHeads[foreIdx], wrist = kin.jointHeads[handIdx];
    const l1 = Math.hypot(elbow[0] - root[0], elbow[1] - root[1], elbow[2] - root[2]);
    const l2 = Math.hypot(wrist[0] - elbow[0], wrist[1] - elbow[1], wrist[2] - elbow[2]);
    if (l1 < 1e-6 || l2 < 1e-6) { res.available = false; res.note = 'degenerate IK bone length'; return res; }
    const pole = [elbow[0] - root[0], elbow[1] - root[1], elbow[2] - root[2]];
    const sol = Q.twoBoneIk(root, target, pole, l1, l2);
    const weight = clamp(cfg.weight, 0, 1);
    const nrm = (v) => { const l = Math.hypot(...v); return l < 1e-15 ? [0, 0, 0] : [v[0] / l, v[1] / l, v[2] / l]; };
    if (weight > 1e-9) {
      const cur1 = nrm([elbow[0] - root[0], elbow[1] - root[1], elbow[2] - root[2]]);
      const des1 = nrm([sol.elbow[0] - root[0], sol.elbow[1] - root[1], sol.elbow[2] - root[2]]);
      const q1 = Q.quatSlerp(Q.IDENTITY_Q, Q.quatRotationBetween(cur1, des1), weight);
      let worldQ = worldRotQuats(q);
      q[upperIdx] = Q.applyWorldDeltaToLocal(q[upperIdx], worldQ[upperIdx], q1);
      res.applied_joints.push(names[0]);
      kin = matrixFK(q, tr);
      const root2 = kin.jointHeads[foreIdx], wrist2 = kin.jointHeads[handIdx];
      const cur2 = nrm([wrist2[0] - root2[0], wrist2[1] - root2[1], wrist2[2] - root2[2]]);
      const des2 = nrm([sol.wrist[0] - sol.elbow[0], sol.wrist[1] - sol.elbow[1], sol.wrist[2] - sol.elbow[2]]);
      const q2 = Q.quatSlerp(Q.IDENTITY_Q, Q.quatRotationBetween(cur2, des2), weight);
      worldQ = worldRotQuats(q);
      q[foreIdx] = Q.applyWorldDeltaToLocal(q[foreIdx], worldQ[foreIdx], q2);
      res.applied_joints.push(names[1]);
      kin = matrixFK(q, tr);
    }
    if (cfg.target_orientation_xyzw) {
      const targetQWorld = Q.shortestQuat(cfg.target_orientation_xyzw);
      const targetQ = targetInActorLocal
        ? targetQWorld
        : (actor ? actorToLocalQuatJS(actor, targetQWorld) : targetQWorld);
      res.target_orientation_xyzw = targetInActorLocal && actor ? actorToWorldQuatJS(actor, targetQWorld) : targetQWorld;
      const rotW = clamp(Number(cfg.rotation_weight ?? 1), 0, 1);
      if (rotW > 1e-9) {
        const curHandWorld = worldRotQuats(q)[handIdx];
        const rawDelta = Q.quatMul(targetQ, Q.quatInv(curHandWorld));
        const clampedDelta = Q.clampQuatAngle(rawDelta, Number(cfg.max_rotation_deg ?? 180));
        const appliedDelta = Q.quatSlerp(Q.IDENTITY_Q, clampedDelta.quat, rotW);
        q[handIdx] = Q.applyWorldDeltaToLocal(q[handIdx], curHandWorld, appliedDelta);
        if (!res.applied_joints.includes(names[2])) res.applied_joints.push(names[2]);
        res.rotation_applied = true;
        res.rotation_clamped = clampedDelta.clamped;
        kin = matrixFK(q, tr);
      }
      const finalHandQ = worldRotQuats(q)[handIdx];
      res.rotational_error_deg = Q.quatAngleDeg(finalHandQ, targetQ);
      res.wrist_orientation_xyzw = actor ? actorToWorldQuatJS(actor, finalHandQ) : finalHandQ;
    } else {
      const handQ = worldRotQuats(q)[handIdx];
      res.wrist_orientation_xyzw = actor ? actorToWorldQuatJS(actor, handQ) : handQ;
    }
    const finalWrist = kin.jointHeads[handIdx];
    const err = Math.hypot(finalWrist[0] - target[0], finalWrist[1] - target[1], finalWrist[2] - target[2]);
    res.target_position = actor ? actorToWorldPointJS(actor, target) : target;
    res.wrist_position = actor ? actorToWorldPointJS(actor, finalWrist) : finalWrist;
    res.target_error_m = err;
    res.reachable = sol.reachable; res.clamped = sol.clamped;
    res.note = weight <= 1e-9 ? 'IK weight is zero; no change'
      : (!sol.reachable ? 'target outside arm reach; clamped to reachable ray'
        : (res.rotation_clamped === true ? 'IK contact solved; wrist orientation clamped'
          : (res.rotation_applied ? 'IK contact solved; wrist oriented' : 'IK contact solved')));
    return res;
  }

  function applyShieldJS(cfg, q, tr, claims, actor = null, targetInActorLocal = false) {
    const res = { enabled: !!cfg.enabled, available: true, target_mode: cfg.target_mode,
      anchor_parent: null, target_position: null, wrist_position: null, target_error_m: null, reachable: null, clamped: null,
      facing_target: cfg.facing_target || null, blocking_normal: null, rotational_error_deg: null,
      rotation_applied: false, rotation_clamped: null, equipment_orientation_delta_xyzw: null,
      applied_joints: [], skipped_claimed_joints: [], note: '' };
    if (!cfg.enabled) { res.note = 'shield target disabled'; return res; }
    const names = ['mixamorig:LeftArm', 'mixamorig:LeftForeArm', 'mixamorig:LeftHand'];
    const [upperIdx, foreIdx, handIdx] = names.map(jointIndex);
    for (let k = 0; k < 3; k++) {
      const c = claims[[upperIdx, foreIdx, handIdx][k]];
      if (c && !c.allow_constraints) res.skipped_claimed_joints.push(names[k]);
    }
    if (res.skipped_claimed_joints.length) { res.note = 'claimed action bones block shield target'; return res; }
    let kin = matrixFK(q, tr);
    let target;
    if (cfg.target_mode === 'head_relative') {
      const pIdx = jointIndex(cfg.anchor_parent); if (pIdx < 0) throw new Error(`unknown shield target anchor parent ${cfg.anchor_parent}`);
      res.anchor_parent = cfg.anchor_parent;
      const bh = studio.bind.joints[pIdx].bindHead;
      target = transformPoint(kin.skin[pIdx], bh[0] + cfg.local_offset[0], bh[1] + cfg.local_offset[1], bh[2] + cfg.local_offset[2]);
    } else if (cfg.target_mode === 'world') {
      target = targetInActorLocal ? cfg.world_target.slice() : (actor ? actorToLocalPointJS(actor, cfg.world_target) : cfg.world_target.slice());
    } else throw new Error(`unknown shield target_mode '${cfg.target_mode}'`);
    const root = kin.jointHeads[upperIdx], elbow = kin.jointHeads[foreIdx], wrist = kin.jointHeads[handIdx];
    const l1 = Math.hypot(elbow[0] - root[0], elbow[1] - root[1], elbow[2] - root[2]);
    const l2 = Math.hypot(wrist[0] - elbow[0], wrist[1] - elbow[1], wrist[2] - elbow[2]);
    if (l1 < 1e-6 || l2 < 1e-6) { res.available = false; res.note = 'degenerate shield target bone length'; return res; }
    const pole = [elbow[0] - root[0], elbow[1] - root[1], elbow[2] - root[2]];
    const sol = Q.twoBoneIk(root, target, pole, l1, l2);
    const weight = clamp(cfg.weight, 0, 1);
    const nrm = (v) => { const l = Math.hypot(...v); return l < 1e-15 ? [0, 0, 0] : [v[0] / l, v[1] / l, v[2] / l]; };
    if (weight > 1e-9) {
      const cur1 = nrm([elbow[0] - root[0], elbow[1] - root[1], elbow[2] - root[2]]);
      const des1 = nrm([sol.elbow[0] - root[0], sol.elbow[1] - root[1], sol.elbow[2] - root[2]]);
      const q1 = Q.quatSlerp(Q.IDENTITY_Q, Q.quatRotationBetween(cur1, des1), weight);
      let worldQ = worldRotQuats(q);
      q[upperIdx] = Q.applyWorldDeltaToLocal(q[upperIdx], worldQ[upperIdx], q1);
      res.applied_joints.push(names[0]);
      kin = matrixFK(q, tr);
      const root2 = kin.jointHeads[foreIdx], wrist2 = kin.jointHeads[handIdx];
      const cur2 = nrm([wrist2[0] - root2[0], wrist2[1] - root2[1], wrist2[2] - root2[2]]);
      const des2 = nrm([sol.wrist[0] - sol.elbow[0], sol.wrist[1] - sol.elbow[1], sol.wrist[2] - sol.elbow[2]]);
      const q2 = Q.quatSlerp(Q.IDENTITY_Q, Q.quatRotationBetween(cur2, des2), weight);
      worldQ = worldRotQuats(q);
      q[foreIdx] = Q.applyWorldDeltaToLocal(q[foreIdx], worldQ[foreIdx], q2);
      res.applied_joints.push(names[1]);
      kin = matrixFK(q, tr);
    }
    const shieldSock = socketTransformJS(kin, 'socket_shield.L');
    if (shieldSock) {
      const nrmS = (v) => { const l = Math.hypot(...v); return l < 1e-15 ? [0, 0, 0] : v.map((x) => x / l); };
      const currentNormal = nrmS(shieldSock.axes[2]);
      if (cfg.facing_target) {
        const faceTargetWorld = cfg.facing_target;
        const localFace = targetInActorLocal ? faceTargetWorld.slice() : (actor ? actorToLocalPointJS(actor, faceTargetWorld) : faceTargetWorld.slice());
        const desired = nrmS([localFace[0] - shieldSock.position[0], localFace[1] - shieldSock.position[1], localFace[2] - shieldSock.position[2]]);
        if (Math.hypot(...desired) > 1e-6) {
          const rawDelta = Q.quatRotationBetween(currentNormal, desired);
          const clampedDelta = Q.clampQuatAngle(rawDelta, Number(cfg.max_rotation_deg ?? 90));
          const rotW = clamp(Number(cfg.rotation_weight ?? 1), 0, 1);
          const appliedDelta = Q.quatSlerp(Q.IDENTITY_Q, clampedDelta.quat, rotW);
          const finalNormal = nrmS(Q.rotateVecByQuat(appliedDelta, currentNormal));
          const dot = clamp(finalNormal[0] * desired[0] + finalNormal[1] * desired[1] + finalNormal[2] * desired[2], -1, 1);
          res.facing_target = targetInActorLocal && actor ? actorToWorldPointJS(actor, faceTargetWorld) : faceTargetWorld.slice();
          res.blocking_normal = actor ? actorToWorldDirJS(actor, finalNormal) : finalNormal;
          res.rotational_error_deg = Math.acos(dot) * 180 / Math.PI;
          res.rotation_applied = rotW > 1e-9;
          res.rotation_clamped = clampedDelta.clamped;
          res.equipment_orientation_delta_xyzw = actor ? actorWorldDeltaFromLocalJS(actor, appliedDelta) : appliedDelta;
        } else {
          res.facing_target = targetInActorLocal && actor ? actorToWorldPointJS(actor, faceTargetWorld) : faceTargetWorld.slice();
          res.blocking_normal = actor ? actorToWorldDirJS(actor, currentNormal) : currentNormal;
        }
      } else {
        res.blocking_normal = actor ? actorToWorldDirJS(actor, currentNormal) : currentNormal;
      }
    }
    const finalWrist = kin.jointHeads[handIdx];
    const err = Math.hypot(finalWrist[0] - target[0], finalWrist[1] - target[1], finalWrist[2] - target[2]);
    res.target_position = actor ? actorToWorldPointJS(actor, target) : target;
    res.wrist_position = actor ? actorToWorldPointJS(actor, finalWrist) : finalWrist;
    res.target_error_m = err;
    res.reachable = sol.reachable; res.clamped = sol.clamped;
    res.note = weight <= 1e-9 ? 'shield target weight is zero; no change'
      : (!sol.reachable ? 'shield target outside arm reach; clamped to reachable ray'
        : (cfg.facing_target ? (res.rotation_clamped === true ? 'shield target solved; facing clamped' : 'shield target solved; facing oriented') : 'shield target solved'));
    return res;
  }

  function socketTransformJS(kin, name) {
    const sb = studio.bind.sockets.find((s) => s.name === name);
    if (!sb || sb.parentIndex < 0) return null;
    const wm = kin.world[sb.parentIndex], lt = sb.localTranslation;
    const pos = transformPoint(wm, lt[0], lt[1], lt[2]);
    const p0 = [wm[0], wm[1], wm[2]], p1 = [wm[4], wm[5], wm[6]], p2 = [wm[8], wm[9], wm[10]];
    const np0 = Math.hypot(...p0) || 1, np1 = Math.hypot(...p1) || 1, np2 = Math.hypot(...p2) || 1;
    const q0 = p0.map((v) => v / np0), q1 = p1.map((v) => v / np1), q2 = p2.map((v) => v / np2);
    const lr = sb.localRotationCols, axes = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
    for (let c = 0; c < 3; c++) {
      const lx = lr[c * 4], ly = lr[c * 4 + 1], lz = lr[c * 4 + 2];
      const ax = [q0[0] * lx + q1[0] * ly + q2[0] * lz, q0[1] * lx + q1[1] * ly + q2[1] * lz, q0[2] * lx + q1[2] * ly + q2[2] * lz];
      const an = Math.hypot(...ax) || 1; axes[c] = ax.map((v) => v / an);
    }
    return { name: sb.name, parent: sb.parent, position: pos, axes };
  }
  function equipmentProxyJS(name, socketName, socket, grip, visible, isShield, shieldWorldDelta, facingTarget) {
    const socketQ = Q.quatFromAxes(socket.axes);
    const localQ = Q.quatNormalize(grip.local_rotation_xyzw || [0, 0, 0, 1]);
    let worldQ = Q.quatMul(socketQ, localQ);
    if (isShield && shieldWorldDelta) worldQ = Q.quatMul(Q.shortestQuat(shieldWorldDelta), worldQ);
    worldQ = Q.quatNormalize(worldQ);
    const off = Q.rotateVecByQuat(socketQ, grip.local_translation || [0, 0, 0]);
    const position = [socket.position[0] + off[0], socket.position[1] + off[1], socket.position[2] + off[2]];
    const localForward = isShield ? [0, 0, 1] : [0, 1, 0];
    let forward = Q.rotateVecByQuat(worldQ, localForward);
    const fl = Math.hypot(...forward) || 1; forward = forward.map((v) => v / fl);
    const tip = isShield ? null : [position[0] + forward[0] * 0.86, position[1] + forward[1] * 0.86, position[2] + forward[2] * 0.86];
    let facingErrorDeg = null;
    if (isShield && facingTarget) {
      let desired = [facingTarget[0] - position[0], facingTarget[1] - position[1], facingTarget[2] - position[2]];
      const dl = Math.hypot(...desired) || 1; desired = desired.map((v) => v / dl);
      const dot = clamp(forward[0] * desired[0] + forward[1] * desired[1] + forward[2] * desired[2], -1, 1);
      facingErrorDeg = Math.acos(dot) * 180 / Math.PI;
    }
    return { name, socket: socketName, visible, grip_local_translation: (grip.local_translation || [0, 0, 0]).slice(),
      grip_local_rotation_xyzw: localQ, position, orientation_xyzw: worldQ, forward, tip, facing_error_deg: facingErrorDeg };
  }
  function evaluateEquipmentJS(sockets, cfg, shieldWorldDelta) {
    const facing = cfg.shield_facing_target || cfg.block_rotation_target || null;
    const swordSock = sockets.find((s) => s.name === 'socket_grip.R');
    const shieldSock = sockets.find((s) => s.name === 'socket_shield.L');
    const swordGrip = cfg.sword_grip || { local_translation: [0, 0, 0], local_rotation_xyzw: [0, 0, 0, 1] };
    const shieldGrip = cfg.shield_grip || { local_translation: [0, 0, 0], local_rotation_xyzw: [0, 0, 0, 1] };
    const sword = swordSock
      ? equipmentProxyJS('sword_proxy', 'socket_grip.R', swordSock, swordGrip, !!cfg.show_sword, false, null, null)
      : { name: 'sword_proxy', socket: 'socket_grip.R', visible: false, grip_local_translation: (swordGrip.local_translation || [0, 0, 0]).slice(),
          grip_local_rotation_xyzw: Q.quatNormalize(swordGrip.local_rotation_xyzw || [0, 0, 0, 1]), position: [0, 0, 0], orientation_xyzw: [0, 0, 0, 1],
          forward: [0, 1, 0], tip: null, facing_error_deg: null };
    const shield = shieldSock
      ? equipmentProxyJS('shield_proxy', 'socket_shield.L', shieldSock, shieldGrip, !!cfg.show_shield, true, shieldWorldDelta, facing)
      : { name: 'shield_proxy', socket: 'socket_shield.L', visible: false, grip_local_translation: (shieldGrip.local_translation || [0, 0, 0]).slice(),
          grip_local_rotation_xyzw: Q.quatNormalize(shieldGrip.local_rotation_xyzw || [0, 0, 0, 1]), position: [0, 0, 0], orientation_xyzw: [0, 0, 0, 1],
          forward: [0, 0, 1], tip: null, facing_error_deg: null };
    return { sword, shield, shield_facing_target: facing ? facing.slice() : null };
  }
  function defaultEquipmentConfig() {
    return {
      sword_grip: { local_translation: [0, 0, 0], local_rotation_xyzw: [0, 0, 0, 1] },
      shield_grip: { local_translation: [0, 0, 0], local_rotation_xyzw: [0, 0, 0, 1] },
      shield_facing_target: null, show_sword: false, show_shield: true, block_rotation_target: null,
    };
  }
  function authoredSegmentJS(meta, localTimeS) {
    const frames = meta.keyframes || [];
    if (frames.length <= 1) return { ia: 0, ib: 0, alpha: 0 };
    let t = clamp(localTimeS, 0, Math.max(0, meta.duration_s));
    if (meta.looped && meta.duration_s > 0) { t = ((t % meta.duration_s) + meta.duration_s) % meta.duration_s; }
    if (t <= frames[0].time_s + 1e-8) return { ia: 0, ib: Math.min(1, frames.length - 1), alpha: 0 };
    const last = frames.length - 1;
    if (t >= frames[last].time_s - 1e-8) return { ia: last, ib: last, alpha: 0 };
    let idx = 0;
    while (idx + 1 < frames.length && frames[idx + 1].time_s <= t + 1e-8) idx++;
    const a = frames[idx], b = idx + 1 < frames.length ? frames[idx + 1] : a;
    const span = Math.max(1e-8, b.time_s - a.time_s);
    const raw = clamp((t - a.time_s) / span, 0, 1);
    return { ia: idx, ib: idx + 1 < frames.length ? idx + 1 : idx, alpha: Q.interpolationAlpha(a.interpolation || 'linear', raw) };
  }
  function sampleAuthoredTargetJS(meta, name, localTimeS) {
    const { ia, ib, alpha } = authoredSegmentJS(meta, localTimeS);
    const a = meta.keyframes[ia]?.targets?.[name];
    if (!a) return null;
    const b = meta.keyframes[ib]?.targets?.[name] || null;
    let out;
    if (b) {
      const qa = a.orientation_xyzw || null, qb = b.orientation_xyzw || null;
      let ori = null;
      if (qa && qb) ori = Q.quatSlerp(Q.quatNormalize(qa), Q.quatNormalize(qb), alpha);
      else if (qa) ori = Q.quatNormalize(qa);
      else if (qb) ori = Q.quatNormalize(qb);
      const fa = a.facing_target || null, fb = b.facing_target || null;
      let facing = null;
      if (fa && fb) facing = fa.map((v, i) => v + (fb[i] - v) * alpha);
      else if (fa) facing = fa.slice();
      else if (fb) facing = fb.slice();
      out = {
        enabled: !!a.enabled,
        weight: Number(a.weight ?? 1) + (Number(b.weight ?? 1) - Number(a.weight ?? 1)) * alpha,
        position: a.position.map((v, i) => v + (b.position[i] - v) * alpha),
        orientation_xyzw: ori, facing_target: facing,
        max_rotation_deg: Number(a.max_rotation_deg ?? 90),
      };
    } else {
      out = JSON.parse(JSON.stringify(a));
    }
    if (!out.enabled) out.weight = 0;
    return out;
  }
  function sampleAuthoredTracksJS(meta, localTimeS) {
    const { ia } = authoredSegmentJS(meta, localTimeS);
    const k = meta.keyframes[ia];
    return {
      frame: k.frame, nearest_keyframe_frame: k.frame, label: k.label || '', interpolation: k.interpolation || 'linear',
      right_hand: sampleAuthoredTargetJS(meta, 'right_hand', localTimeS),
      left_shield: sampleAuthoredTargetJS(meta, 'left_shield', localTimeS),
      contacts: JSON.parse(JSON.stringify(k.contacts || { left: { planted: false }, right: { planted: false } })),
    };
  }
  function activeAuthoredJS(cfg, clips, authoredMap, activeLayers, timeS) {
    if (!authoredMap) return null;
    let best = null;
    for (const ev of (cfg.events || [])) {
      const meta = authoredMap[ev.clip_id];
      if (!meta) continue;
      const layer = (activeLayers || []).find((l) => l.id === ev.id);
      if (!layer || layer.effective_envelope <= 1e-9) continue;
      const clip = clips[ev.clip_id]; if (!clip) continue;
      const speed = Number.isFinite(ev.speed) && Math.abs(ev.speed) > 1e-9 ? ev.speed : 1;
      const duration = Math.max(0, ev.duration_s != null ? ev.duration_s : clip.duration_s / Math.abs(speed));
      if (timeS < ev.start_time - 1e-9 || timeS > ev.start_time + duration + 1e-9) continue;
      const attackTime = (timeS - ev.start_time) * speed;
      const hasRetiming = Array.isArray(ev.retiming) && ev.retiming.length > 0;
      const retime = hasRetiming ? Q.retimeSample(ev.retiming, attackTime) : {
        source_time_s: attackTime, segment_index: 0, source_span_s: 0, attack_span_s: 0, playback_speed: speed,
      };
      const sourceTime = retime.source_time_s;
      const sampleSource = meta.looped && meta.duration_s > 1e-9
        ? ((sourceTime % meta.duration_s) + meta.duration_s) % meta.duration_s
        : clamp(sourceTime, 0, Math.max(0, meta.duration_s));
      if (!best || ev.priority > best.ev.priority ||
        (ev.priority === best.ev.priority && (ev.order > best.ev.order || (ev.order === best.ev.order && ev.id > best.ev.id)))) {
        best = {
          ev, meta, attack_time_s: attackTime, source_time_s: sourceTime,
          sample_source_time_s: sampleSource, local_time_s: sampleSource,
          playback_speed: Math.max(0, Number(retime.playback_speed || 0)),
          retime_segment_index: retime.segment_index || 0, has_retiming: hasRetiming,
          envelope: layer.effective_envelope,
        };
      }
    }
    return best;
  }
  function attackRetimePoints(def) {
    return (def.markers || []).map((m) => ({ attack_time_s: Number(m.attack_time_s), source_time_s: Number(m.source_time_s) }));
  }
  const ACTIVE_WINDOW_SEMANTICS = 'half_open_start_inclusive_end_exclusive';
  function defaultTargetMannequinJS() {
    return { id: 'target_mannequin_v1', position_m: [0.0, 1.25, 0.0], yaw_deg: 180.0, height_scale: 1.0, width_scale: 1.0, crouch: 0.0, shield_blocking: false, velocity_m_s: [0.0, 0.0] };
  }
  function sourceClipRevisionJS(clipId, payload) {
    const meta = payload?.authored_clips?.[clipId];
    return meta ? Number(meta.revision || 1) : 1;
  }
  function f6JS(v) { return Number.isFinite(Number(v)) ? Number(v).toFixed(6) : 'nan'; }
  function f9JS(v) { return Number.isFinite(Number(v)) ? Number(v).toFixed(9) : 'nan'; }
  function b01JS(v) { return v ? '1' : '0'; }
  function append3JS(s, v) { s.push(`${f6JS(v[0])},${f6JS(v[1])},${f6JS(v[2])}`); }
  function append4JS(s, v) { s.push(`${f9JS(v[0])},${f9JS(v[1])},${f9JS(v[2])},${f9JS(v[3])}`); }
  function appendOpt3JS(s, v) { if (v) { s.push('some:'); append3JS(s, v); } else s.push('none'); }
  function appendOpt4JS(s, v) { if (v) { s.push('some:'); append4JS(s, v); } else s.push('none'); }
  function interpNameJS(mode) { return mode || 'linear'; }
  function canonicalAuthoredSourceContent(meta) {
    const parts = [];
    parts.push(`authored_clip_v1|id=${meta.clip_id}|fps=${f6JS(meta.fps)}|dur=${f6JS(meta.duration_s)}|loop=${b01JS(meta.looped)}|interp=${interpNameJS(meta.default_interpolation)}`);
    const eq = meta.equipment || {};
    const sg = eq.sword_grip || { local_translation: [0, 0, 0], local_rotation_xyzw: [0, 0, 0, 1] };
    const hg = eq.shield_grip || { local_translation: [0, 0, 0], local_rotation_xyzw: [0, 0, 0, 1] };
    parts.push('|eq:sword='); append3JS(parts, sg.local_translation); parts.push(':'); append4JS(parts, sg.local_rotation_xyzw);
    parts.push(';shield='); append3JS(parts, hg.local_translation); parts.push(':'); append4JS(parts, hg.local_rotation_xyzw);
    parts.push(';sf='); appendOpt3JS(parts, eq.shield_facing_target);
    parts.push(`;sw=${b01JS(eq.show_sword)};sh=${b01JS(eq.show_shield ?? true)};br=`); appendOpt3JS(parts, eq.block_rotation_target);
    const cc = meta.contact_correction || {};
    const markers = cc.markers || [];
    parts.push(`|cc:en=${b01JS(cc.enabled)};mv=${f6JS(cc.max_vertical_correction_m ?? 0.15)};mh=${f6JS(cc.max_horizontal_correction_m ?? 0.25)};w=${f6JS(cc.weight ?? 1)};n=${markers.length}`);
    for (const m of markers) {
      parts.push(`|m:${m.id}:${m.foot}:${f6JS(m.start_time_s)}:${f6JS(m.end_time_s)}:`); appendOpt3JS(parts, m.anchor_position);
      parts.push(`:${f6JS(m.ground_z ?? 0)}:${f6JS(m.weight ?? 1)}`);
    }
    const keys = meta.keyframes || [];
    parts.push(`|keys=${keys.length}`);
    for (const k of keys) {
      parts.push(`|k:${k.frame}:${f6JS(k.time_s)}:${k.label || ''}:${interpNameJS(k.interpolation)}:r=${(k.rotations || []).length}`);
      for (const q of (k.rotations || [])) { parts.push(','); append4JS(parts, q); }
      const tr = k.translations || [];
      parts.push(`:t=${tr.length}`);
      for (const t of tr) { parts.push(','); append3JS(parts, t); }
      const targets = k.targets || {};
      const tkeys = Object.keys(targets).sort();
      parts.push(`:targets=${tkeys.length}`);
      for (const key of tkeys) {
        const tg = targets[key];
        parts.push(`|tg:${key}:${b01JS(tg.enabled)}:${f6JS(tg.weight ?? 1)}:`); append3JS(parts, tg.position || [0, 0, 0]);
        parts.push(':'); appendOpt4JS(parts, tg.orientation_xyzw || null);
        parts.push(':'); appendOpt3JS(parts, tg.facing_target || null);
        parts.push(`:${f6JS(tg.max_rotation_deg ?? 90)}`);
      }
      parts.push('|ct:');
      for (const side of ['left', 'right']) {
        const c = (k.contacts && k.contacts[side]) || {};
        parts.push(`${side}=${b01JS(c.planted)}:`); appendOpt3JS(parts, c.anchor_position || null);
        parts.push(`:${f6JS(c.ground_z ?? 0)};`);
      }
    }
    return parts.join('');
  }
  function canonicalPoseClipSourceContent(clip) {
    const parts = [];
    parts.push(`pose_clip_v1|id=${clip.clip_id}|dur=${f6JS(clip.duration_s)}|jc=${clip.joint_count}|frames=${(clip.frames || []).length}`);
    for (const f of (clip.frames || [])) {
      parts.push(`|f:${f6JS(f.time)}:${interpNameJS(f.interpolation)}:r=${(f.rotations || []).length}`);
      for (const q of (f.rotations || [])) { parts.push(','); append4JS(parts, q); }
      parts.push(`:t=${(f.translations || []).length}`);
      for (const t of (f.translations || [])) { parts.push(','); append3JS(parts, t); }
    }
    return parts.join('');
  }
  function fnv1a64Hex(content) {
    let h = 0xcbf29ce484222325n;
    const prime = 0x100000001b3n;
    const mask = 0xffffffffffffffffn;
    const bytes = new TextEncoder().encode(content);
    for (const b of bytes) { h ^= BigInt(b); h = (h * prime) & mask; }
    return `fnv1a64:${h.toString(16).padStart(16, '0')}`;
  }
  function invalidateSourceContentCache() {
    studio._sourceContentVersion = (studio._sourceContentVersion || 0) + 1;
    studio._fingerprintCache = new WeakMap();
    studio._attackValidationCache = null;
  }
  function invalidateAttackDraftCache() {
    studio._attackDraftRevision = (studio._attackDraftRevision || 0) + 1;
    studio._attackValidationCache = null;
  }
  function cancelPendingCollisionRequest() {
    studio.collisionRequestRevision = (studio.collisionRequestRevision || 0) + 1;
    if (studio.collisionAbortController) {
      try { studio.collisionAbortController.abort(); } catch (_) {}
      studio.collisionAbortController = null;
    }
  }
  function sourceContentFingerprintJS(clipId, payload) {
    const meta = payload?.authored_clips?.[clipId];
    const clip = meta ? null : payload?.clips?.[clipId];
    const obj = meta || clip;
    if (!obj) return '';
    const cache = studio._fingerprintCache || (studio._fingerprintCache = new WeakMap());
    const revision = meta ? Number(meta.revision || 1) : 0;
    const version = studio._sourceContentVersion || 0;
    const cached = cache.get(obj);
    if (cached && cached.revision === revision && cached.version === version) return cached.fp;
    const fp = fnv1a64Hex(meta ? canonicalAuthoredSourceContent(meta) : canonicalPoseClipSourceContent(clip));
    studio.perfCounters.fingerprintComputations++;
    cache.set(obj, { fp, revision, version });
    return fp;
  }
  function evaluateAttackAt(def, attackTimeRaw, options = {}) {
    const canceled = !!options.canceled;
    const points = attackRetimePoints(def);
    const total = points.length ? points[points.length - 1].attack_time_s : 0;
    const attackTime = Number.isFinite(attackTimeRaw) ? clamp(attackTimeRaw, 0, total) : 0;
    const sample = Q.retimeSample(points, attackTime);
    const fps = Number(def.source_fps) || 30;
    const markers = def.markers || [];
    const segments = [];
    for (let i = 0; i < markers.length - 1; i++) {
      const a = markers[i], b = markers[i + 1];
      const sourceSpan = b.source_time_s - a.source_time_s;
      const attackSpan = b.attack_time_s - a.attack_time_s;
      segments.push({
        index: i, marker_id: a.id, label: a.label || '', role: a.role,
        source_start_s: a.source_time_s, source_end_s: b.source_time_s,
        attack_start_s: a.attack_time_s, attack_end_s: b.attack_time_s,
        source_span_s: sourceSpan, attack_span_s: attackSpan,
        playback_speed: sourceSpan / Math.max(1e-12, attackSpan),
        source_start_frame: a.source_time_s * fps, source_end_frame: b.source_time_s * fps,
        attack_start_frame: a.attack_time_s * fps, attack_end_frame: b.attack_time_s * fps,
      });
    }
    const segIdx = (attackTime >= total - 1e-9 && segments.length) ? segments.length - 1
      : Math.min(sample.segment_index || 0, Math.max(0, segments.length - 1));
    const seg = segments[segIdx] || null;
    const evalWindows = (windows) => (windows || []).map((w) => {
      const as = Q.sourceToRetime(points, w.source_start_s);
      const ae = Q.sourceToRetime(points, w.source_end_s);
      return {
        id: w.id, label: w.label || '', source_start_s: w.source_start_s, source_end_s: w.source_end_s,
        attack_start_s: as, attack_end_s: ae,
        source_start_frame: w.source_start_s * fps, source_end_frame: w.source_end_s * fps,
        attack_start_frame: as * fps, attack_end_frame: ae * fps,
        active: attackTime >= as - 1e-9 && attackTime < ae - 1e-9,
      };
    });
    const activeWindows = evalWindows(def.active_windows);
    const cancelWindows = evalWindows(def.cancel_windows);
    const recoveryWindows = evalWindows(def.recovery_windows);
    const events = (def.events || []).map((ev) => {
      const at = Q.sourceToRetime(points, ev.source_time_s);
      const state = attackTime < at - 1e-9 ? 'upcoming' : (attackTime > at + 1e-9 ? 'past' : 'at');
      return {
        id: ev.id, label: ev.label || '', kind: ev.kind, one_shot: !!ev.one_shot,
        payload: ev.payload || '', source_time_s: ev.source_time_s, attack_time_s: at,
        source_frame: ev.source_time_s * fps, attack_frame: at * fps, state,
      };
    }).sort((a, b) => a.attack_time_s - b.attack_time_s || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
    const inRecovery = recoveryWindows.some((w) => w.active) || (seg && seg.role === 'recovery');
    const collisionShapes = (def.collision_shapes || []).map((sh) => ({
      id: sh.id, enabled: sh.enabled !== false, role: sh.role, shape_type: sh.shape_type,
      attachment_kind: sh.attachment_kind || 'joint', attachment_joint: sh.attachment_joint || '',
      socket: sh.socket ?? null, local_translation: (sh.local_translation || [0, 0, 0]).slice(),
      local_rotation_xyzw: Q.quatNormalize(sh.local_rotation_xyzw || [0, 0, 0, 1]),
      dimensions_m: (sh.dimensions_m || [0, 0, 0]).slice(), event_mode: sh.event_mode || 'swept',
      one_shot: sh.one_shot !== false,
      instant_source_time_s: sh.instant_source_time_s ?? null,
      instant_attack_time_s: sh.instant_source_time_s != null ? Q.sourceToRetime(points, sh.instant_source_time_s) : null,
      windows: evalWindows(sh.source_windows || []),
      world_position: null, world_orientation_xyzw: null,
      solver_evaluated: false,
    }));
    const anyAttackVolume = (def.collision_shapes || []).some((sh) => sh.enabled !== false && sh.role === 'attack_volume');
    const collisionEligible = !canceled && activeWindows.some((w) => w.active) && anyAttackVolume;
    const target = clone(def.target_mannequin || defaultTargetMannequinJS());
    const targetShapes = Q.targetMannequinShapes(target, attackTime);
    return {
      attack_id: def.attack_id, status: def.status, source_clip_id: def.source_clip_id,
      total_duration_s: total, baseline_duration_s: def.source_end_s - def.source_start_s,
      attack_time_s: attackTime, source_time_s: sample.source_time_s,
      attack_frame: attackTime * fps, source_frame: sample.source_time_s * fps, source_fps: fps,
      segment_index: segIdx, segment_label: seg ? seg.label : '', segment_role: inRecovery ? 'recovery' : (seg ? seg.role : ''),
      playback_speed: seg ? seg.playback_speed : 1,
      in_windup: !!(seg && seg.role === 'windup' && !inRecovery), in_strike: !!(seg && seg.role === 'strike'),
      in_recovery: !!inRecovery, can_cancel: cancelWindows.some((w) => w.active),
      canceled, events_enabled: !canceled, collision_eligible: collisionEligible,
      active_window_semantics: ACTIVE_WINDOW_SEMANTICS,
      segments, active_windows: activeWindows, cancel_windows: cancelWindows, recovery_windows: recoveryWindows,
      events, collision_shapes: collisionShapes,
      target_mannequin: target, target_shapes: targetShapes,
      sweep_interface: JSON.parse(JSON.stringify(def.sweep_interface || {})),
      collision_evaluation_implemented: true,
    };
  }
  function attackEventsAtTimeJS(def, t) {
    if (!Number.isFinite(t)) return [];
    const points = attackRetimePoints(def);
    const fps = Number(def.source_fps) || 30;
    return (def.events || []).map((ev) => {
      const at = Q.sourceToRetime(points, ev.source_time_s);
      return { id: ev.id, label: ev.label || '', kind: ev.kind, one_shot: !!ev.one_shot, payload: ev.payload || '',
        source_time_s: ev.source_time_s, attack_time_s: at, source_frame: ev.source_time_s * fps, attack_frame: at * fps, state: 'at' };
    }).filter((ev) => Math.abs(ev.attack_time_s - t) <= 1e-9)
      .sort((a, b) => a.attack_time_s - b.attack_time_s || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  }
  function attackEventsBetweenJS(def, fromT, toT) {
    if (!Number.isFinite(fromT) || !Number.isFinite(toT) || toT <= fromT + 1e-12) return [];
    const points = attackRetimePoints(def);
    const fps = Number(def.source_fps) || 30;
    return (def.events || []).map((ev) => {
      const at = Q.sourceToRetime(points, ev.source_time_s);
      return { id: ev.id, label: ev.label || '', kind: ev.kind, one_shot: !!ev.one_shot, payload: ev.payload || '',
        source_time_s: ev.source_time_s, attack_time_s: at, source_frame: ev.source_time_s * fps, attack_frame: at * fps, state: 'at' };
    }).filter((ev) => ev.attack_time_s > fromT + 1e-9 && ev.attack_time_s <= toT + 1e-9)
      .sort((a, b) => a.attack_time_s - b.attack_time_s || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  }
  function createAttackEventLedgerJS() {
    const ledger = {
      fired: new Set(), started: false, canceled: false,
      reset() { this.fired = new Set(); this.started = false; this.canceled = false; },
      emit(candidates) {
        const out = [];
        for (const ev of candidates) if (!this.fired.has(ev.id)) { this.fired.add(ev.id); out.push(ev); }
        return out;
      },
      start(def, t) { this.reset(); this.started = true; return this.emit(attackEventsAtTimeJS(def, t)); },
      advance(def, fromT, toT) {
        if (this.canceled || !this.started || !Number.isFinite(fromT) || !Number.isFinite(toT) || toT <= fromT + 1e-12) return [];
        return this.emit(attackEventsBetweenJS(def, fromT, toT));
      },
      cancel() { this.canceled = true; },
    };
    return ledger;
  }
  function validateAttackDefinitionJS(def, payload) {
    const errors = [];
    if (!def || def.schema_version !== 1) errors.push('schema_version must be 1');
    if (!def || !def.attack_id || !String(def.attack_id).startsWith('attack_')) errors.push("attack_id must start with 'attack_'");
    if (!def || def.status !== 'ca2_offline_collision_validation') errors.push('status must be ca2_offline_collision_validation');
    if (!def) return { ok: false, errors };
    const srcMeta = payload?.authored_clips?.[def.source_clip_id];
    if (!payload?.clips?.[def.source_clip_id]) errors.push(`source clip '${def.source_clip_id}' not available`);
    const expectedRevision = sourceClipRevisionJS(def.source_clip_id, payload);
    if (!(Number(def.source_revision) > 0) || Number(def.source_revision) !== expectedRevision) errors.push(`source_revision ${def.source_revision} does not match source clip revision ${expectedRevision}`);
    const expectedFp = sourceContentFingerprintJS(def.source_clip_id, payload);
    if (!def.source_content_fingerprint || def.source_content_fingerprint !== expectedFp) errors.push(`source_content_fingerprint mismatch for '${def.source_clip_id}': expected ${expectedFp}`);
    if (!(def.source_fps > 0)) errors.push('source_fps must be positive');
    if (!(def.source_end_s > def.source_start_s && def.source_start_s >= 0)) errors.push('source interval invalid');
    const srcClip = payload?.clips?.[def.source_clip_id];
    if (srcClip && def.source_end_s > Number(srcClip.duration_s || 0) + 1e-6) errors.push(`source_end_s ${Number(def.source_end_s).toFixed(3)} exceeds source clip duration ${Number(srcClip.duration_s).toFixed(3)}`);
    const markers = def.markers || [];
    if (markers.length < 2) errors.push('requires at least two markers');
    const markerIds = new Set();
    markers.forEach((m, i) => {
      if (!m.id || markerIds.has(m.id)) errors.push(`marker ${i} missing/duplicate id`);
      markerIds.add(m.id);
      if (!['windup', 'strike', 'recovery', 'custom', 'end'].includes(m.role)) errors.push(`marker '${m.id}' unknown role`);
      if (!(m.source_time_s >= def.source_start_s - 1e-9 && m.source_time_s <= def.source_end_s + 1e-9)) errors.push(`marker '${m.id}' source out of range`);
      if (i > 0 && !(m.attack_time_s > markers[i - 1].attack_time_s + 1e-9)) errors.push('attack times must be strictly increasing');
      if (i > 0 && !(m.source_time_s > markers[i - 1].source_time_s + 1e-9)) errors.push('source times must be strictly increasing');
    });
    if (markers.length) {
      if (Math.abs(markers[0].source_time_s - def.source_start_s) > 1e-6 || Math.abs(markers[0].attack_time_s) > 1e-6) errors.push('first marker must map source start to attack 0');
      if (Math.abs(markers[markers.length - 1].source_time_s - def.source_end_s) > 1e-6) errors.push('last marker must end at source_end_s');
      if (!(markers[markers.length - 1].attack_time_s > 1e-6)) errors.push('attack total duration must be positive');
    }
    const winOk = (w) => w.id && Number.isFinite(w.source_start_s) && Number.isFinite(w.source_end_s) &&
      w.source_start_s >= def.source_start_s - 1e-9 && w.source_end_s <= def.source_end_s + 1e-9 && w.source_end_s > w.source_start_s + 1e-9;
    const windowIds = new Set();
    for (const key of ['active_windows', 'cancel_windows', 'recovery_windows']) {
      for (const w of (def[key] || [])) {
        if (!winOk(w)) errors.push(`${key} '${w.id}' invalid interval`);
        if (windowIds.has(w.id)) errors.push(`attack window id '${w.id}' duplicate`);
        windowIds.add(w.id);
      }
    }
    if (!(def.active_windows || []).length) errors.push('requires at least one active attack window');
    const eventIds = new Set();
    for (const ev of (def.events || [])) {
      if (!ev.id || eventIds.has(ev.id) || !['impact', 'sound'].includes(ev.kind)) errors.push(`event '${ev.id}' invalid kind/id`);
      eventIds.add(ev.id);
      if (ev.kind === 'impact' && !ev.one_shot) errors.push('impact markers must be one_shot');
      if (!(ev.source_time_s >= def.source_start_s - 1e-9 && ev.source_time_s <= def.source_end_s + 1e-9)) errors.push(`event '${ev.id}' source out of range`);
    }
    const jointNames = payload?.joints || [];
    const metas = payload?.clip_summaries || [];
    void metas;
    const shapeIds = new Set();
    const instant = (t) => (t >= def.source_start_s - 1e-9 && t <= def.source_end_s + 1e-9);
    for (const sh of (def.collision_shapes || [])) {
      if (!sh.id || shapeIds.has(sh.id) || !['attack_volume', 'hurtbox', 'block_volume', 'world_proxy'].includes(sh.role)) errors.push(`shape '${sh.id}' invalid role/id`);
      shapeIds.add(sh.id);
      if (!['sphere', 'capsule', 'box'].includes(sh.shape_type)) errors.push(`shape '${sh.id}' invalid shape_type`);
      const kind = sh.attachment_kind || 'joint';
      if (!['joint', 'socket', 'equipment_socket'].includes(kind)) errors.push(`shape '${sh.id}' invalid attachment_kind`);
      const socketNames = payload?.socket_names || [];
      if (kind === 'joint') {
        if (!sh.attachment_joint || !jointNames.includes(sh.attachment_joint)) errors.push(`shape '${sh.id}' attachment joint unknown`);
      } else {
        if (!sh.socket) errors.push(`shape '${sh.id}' ${kind} attachment requires socket`);
        else if (socketNames.length && !socketNames.includes(sh.socket)) errors.push(`shape '${sh.id}' unknown socket '${sh.socket}'`);
      }
      if (sh.attachment_joint && !jointNames.includes(sh.attachment_joint)) errors.push(`shape '${sh.id}' attachment joint unknown`);
      if (!['swept', 'instant'].includes(sh.event_mode || 'swept')) errors.push(`shape '${sh.id}' invalid event_mode`);
      const dims = sh.dimensions_m || [];
      if (!dims.every((v) => Number.isFinite(Number(v)) && Number(v) > 0) || !(sh.local_translation || [0, 0, 0]).every(Number.isFinite) || !(sh.local_rotation_xyzw || [0, 0, 0, 1]).every(Number.isFinite)) errors.push(`shape '${sh.id}' invalid transform/dimensions`);
      const sws = sh.source_windows || [];
      for (const w of sws) {
        if (!winOk(w)) errors.push(`collision_shape '${w.id}' invalid interval`);
        if (windowIds.has(w.id)) errors.push(`attack/shape window id '${w.id}' duplicate`);
        windowIds.add(w.id);
      }
      if ((sh.event_mode || 'swept') === 'instant') {
        if (sh.one_shot === false) errors.push(`instant impact shape '${sh.id}' must be one_shot`);
        const t = sh.instant_source_time_s;
        if (t == null || !Number.isFinite(Number(t)) || !instant(Number(t))) errors.push(`instant shape '${sh.id}' instant_source_time_s out of range`);
        const inActive = (def.active_windows || []).some((w) => t >= w.source_start_s - 1e-9 && t < w.source_end_s - 1e-9);
        if (!inActive) errors.push(`instant shape '${sh.id}' time is outside active attack windows`);
        if (sws.length && !sws.some((w) => t >= w.source_start_s - 1e-9 && t < w.source_end_s - 1e-9)) errors.push(`instant shape '${sh.id}' time is outside its source windows`);
      } else if (sh.role === 'attack_volume' && !sws.length) {
        errors.push(`swept attack volume '${sh.id}' requires at least one active source window`);
      }
    }
    const sw = def.sweep_interface || {};
    if (!(sw.sample_spacing_m > 0) || !(sw.max_rotation_per_step_deg > 0) || !(sw.max_substeps > 0) || !((Number(sw.max_time_step_s ?? 0.05)) > 0)) errors.push('sweep interface parameters must be positive');
    if (def.locomotion_policy != null && !['full_body_override', 'upper_body_with_locomotion'].includes(def.locomotion_policy)) errors.push('locomotion_policy must be full_body_override or upper_body_with_locomotion');
    if (def.root_motion_policy != null && !['preserve_source', 'in_place'].includes(def.root_motion_policy)) errors.push('root_motion_policy must be preserve_source or in_place');
    if (sw.implementation_status !== 'ca2_offline_sweep') errors.push('sweep implementation_status must be ca2_offline_sweep');
    const tm = def.target_mannequin;
    if (!tm) errors.push('target_mannequin missing');
    else {
      if (!tm.id) errors.push('target mannequin id empty');
      if (!(tm.position_m || []).every(Number.isFinite) || !(tm.velocity_m_s || []).every(Number.isFinite) || !Number.isFinite(tm.yaw_deg)) errors.push('target mannequin position/yaw/velocity must be finite');
      if (!(tm.height_scale >= 0.25 && tm.height_scale <= 3.0) || !(tm.width_scale >= 0.25 && tm.width_scale <= 3.0)) errors.push('target mannequin height/width scales invalid');
      if (!(tm.crouch >= 0 && tm.crouch <= 1)) errors.push('target mannequin crouch invalid');
    }
    void srcMeta;
    return { ok: errors.length === 0, errors };
  }
  function validateAttackDraftCachedJS(def = studio.attackDraft) {
    if (!def) return { ok: false, errors: ['no attack draft'] };
    if (def !== studio.attackDraft) return validateAttackDefinitionJS(def, studio.payload);
    const key = `${studio._attackDraftRevision || 0}|${studio._sourceContentVersion || 0}|${studio.attackId || ''}`;
    if (studio._attackValidationCache && studio._attackValidationCache.key === key) return studio._attackValidationCache.value;
    studio.perfCounters.validationComputations++;
    const value = validateAttackDefinitionJS(def, studio.payload);
    studio._attackValidationCache = { key, value };
    return value;
  }
  function applyContactCorrectionJS(markers, cfg, claims, allowedLayer, q, tr, actor = null) {
    const res = { enabled: !!(cfg && cfg.enabled && markers.length), applied_feet: [], skipped_frames: [], hips_offset_m: [0, 0, 0], note: '' };
    if (!cfg || !cfg.enabled) { res.note = 'contact correction disabled'; return res; }
    if (!markers.length) { res.note = 'no active foot-contact markers'; return res; }
    const notes = [];
    const nrm = (v) => { const l = Math.hypot(...v); return l < 1e-15 ? [0, 0, 0] : v.map((x) => x / l); };
    const hipsIdx = jointIndex('mixamorig:Hips');
    let kin = matrixFK(q, tr);
    const active = [];
    for (const marker of markers) {
      const prefix = marker.foot === 'left' ? 'Left' : (marker.foot === 'right' ? 'Right' : null);
      if (!prefix) throw new Error(`unknown contact marker foot '${marker.foot}'`);
      const names = [`mixamorig:${prefix}UpLeg`, `mixamorig:${prefix}Leg`, `mixamorig:${prefix}Foot`, `mixamorig:${prefix}ToeBase`];
      const [upIdx, legIdx, footIdx, toeIdx] = names.map(jointIndex);
      let blocked = null;
      for (const idx of [upIdx, legIdx, footIdx]) {
        const c = claims[idx];
        if (c && !c.allow_constraints && allowedLayer !== c.layer_id) { blocked = c.layer_id; break; }
      }
      const beforeFoot = kin.jointHeads[footIdx].slice(), beforeToe = kin.jointHeads[toeIdx].slice();
      if (blocked) {
        const wpt = (p) => actor ? actorToWorldPointJS(actor, p) : p;
        res.applied_feet.push({ foot: marker.foot, marker_id: marker.id, ground_z: marker.ground_z,
          anchor_position: marker.anchor_position ? wpt(marker.anchor_position) : null,
          before_toe_position: wpt(beforeToe), after_toe_position: wpt(beforeToe), before_foot_position: wpt(beforeFoot), after_foot_position: wpt(beforeFoot),
          vertical_correction_m: 0, horizontal_correction_m: 0, clamped: false, applied: false, skipped_claim: blocked,
          applied_joints: [], note: `claimed by ${blocked}; contact correction skipped` });
        notes.push(`${marker.foot} skipped (claim ${blocked})`);
        continue;
      }
      active.push({ marker, side: marker.foot, upIdx, legIdx, footIdx, toeIdx, beforeFoot, beforeToe });
    }
    if (!active.length) { res.note = notes.join('; '); return res; }
    let errSum = 0, wSum = 0;
    for (const a of active) { const w = Math.max(0, Number(a.marker.weight ?? 1)); errSum += (Number(a.marker.ground_z ?? 0) - a.beforeToe[2]) * w; wSum += w; }
    let dz = wSum > 1e-9 ? errSum / wSum * clamp(Number(cfg.weight ?? 1), 0, 1) : 0;
    const maxV = Math.max(0, Number(cfg.max_vertical_correction_m ?? 0.15));
    let hipsClamped = false;
    if (Math.abs(dz) > maxV) { dz = Math.sign(dz) * maxV; hipsClamped = true; }
    const hipsApplied = Math.abs(dz) > 1e-9;
    if (hipsApplied) {
      const hipsJoint = studio.bind.joints[hipsIdx];
      const parentQ = hipsJoint.parentIndex >= 0 ? worldRotQuats(q)[hipsJoint.parentIndex] : Q.IDENTITY_Q;
      const bindQ = Q.quatNormalize(studio.bind.meta.joints[hipsIdx].bind_local_rotation_xyzw || Q.IDENTITY_Q);
      const totalQ = Q.quatMul(parentQ, bindQ);
      const localDelta = Q.rotateVecByQuat(Q.quatInv(totalQ), [0, 0, dz]);
      for (let k = 0; k < 3; k++) tr[hipsIdx][k] += localDelta[k];
      res.hips_offset_m = [0, 0, dz];
      kin = matrixFK(q, tr);
    }
    for (const a of active) {
      const weight = clamp(Number(a.marker.weight ?? 1) * Number(cfg.weight ?? 1), 0, 1);
      const appliedJoints = [];
      if (hipsApplied) appliedJoints.push('mixamorig:Hips');
      let clamped = hipsClamped;
      let afterFoot = kin.jointHeads[a.footIdx].slice(), afterToe = kin.jointHeads[a.toeIdx].slice();
      if (a.marker.anchor_position && weight > 1e-9) {
        const beforeFootWorldQ = worldRotQuats(q)[a.footIdx];
        for (let iter = 0; iter < 2; iter++) {
          kin = matrixFK(q, tr);
          const footPos = kin.jointHeads[a.footIdx], toePos = kin.jointHeads[a.toeIdx];
          const dx = (a.marker.anchor_position[0] - toePos[0]) * weight;
          const dy = (a.marker.anchor_position[1] - toePos[1]) * weight;
          const mag = Math.hypot(dx, dy);
          const maxH = Math.max(0, Number(cfg.max_horizontal_correction_m ?? 0.25));
          let ddx = dx, ddy = dy;
          if (mag > maxH && mag > 1e-15) { ddx = dx * maxH / mag; ddy = dy * maxH / mag; clamped = true; }
          if (Math.abs(ddx) + Math.abs(ddy) < 1e-7) break;
          const root = kin.jointHeads[a.upIdx], knee = kin.jointHeads[a.legIdx], ankle = kin.jointHeads[a.footIdx];
          const l1 = Math.hypot(knee[0] - root[0], knee[1] - root[1], knee[2] - root[2]);
          const l2 = Math.hypot(ankle[0] - knee[0], ankle[1] - knee[1], ankle[2] - knee[2]);
          if (l1 < 1e-6 || l2 < 1e-6) throw new Error('degenerate leg bone length in contact correction');
          const targetAnkle = [footPos[0] + ddx, footPos[1] + ddy, footPos[2]];
          const pole = [knee[0] - root[0], knee[1] - root[1], knee[2] - root[2]];
          const sol = Q.twoBoneIk(root, targetAnkle, pole, l1, l2);
          const curUpper = nrm([knee[0] - root[0], knee[1] - root[1], knee[2] - root[2]]);
          const desUpper = nrm([sol.elbow[0] - root[0], sol.elbow[1] - root[1], sol.elbow[2] - root[2]]);
          const q1 = Q.quatRotationBetween(curUpper, desUpper);
          let worldQ = worldRotQuats(q);
          q[a.upIdx] = Q.applyWorldDeltaToLocal(q[a.upIdx], worldQ[a.upIdx], q1);
          const upName = studio.payload.joints[a.upIdx];
          if (!appliedJoints.includes(upName)) appliedJoints.push(upName);
          kin = matrixFK(q, tr);
          const root2 = kin.jointHeads[a.legIdx], ankle2 = kin.jointHeads[a.footIdx];
          const curLower = nrm([ankle2[0] - root2[0], ankle2[1] - root2[1], ankle2[2] - root2[2]]);
          const desLower = nrm([sol.wrist[0] - sol.elbow[0], sol.wrist[1] - sol.elbow[1], sol.wrist[2] - sol.elbow[2]]);
          const q2 = Q.quatRotationBetween(curLower, desLower);
          worldQ = worldRotQuats(q);
          q[a.legIdx] = Q.applyWorldDeltaToLocal(q[a.legIdx], worldQ[a.legIdx], q2);
          const legName = studio.payload.joints[a.legIdx];
          if (!appliedJoints.includes(legName)) appliedJoints.push(legName);
          kin = matrixFK(q, tr);
          const curFootQ = worldRotQuats(q)[a.footIdx];
          const restoreDelta = Q.quatMul(beforeFootWorldQ, Q.quatInv(curFootQ));
          q[a.footIdx] = Q.applyWorldDeltaToLocal(q[a.footIdx], curFootQ, restoreDelta);
          const footName = studio.payload.joints[a.footIdx];
          if (!appliedJoints.includes(footName)) appliedJoints.push(footName);
          kin = matrixFK(q, tr);
          afterFoot = kin.jointHeads[a.footIdx].slice();
          afterToe = kin.jointHeads[a.toeIdx].slice();
        }
      } else {
        kin = matrixFK(q, tr);
        afterFoot = kin.jointHeads[a.footIdx].slice();
        afterToe = kin.jointHeads[a.toeIdx].slice();
      }
      const verticalCorrection = afterToe[2] - a.beforeToe[2];
      const horizontalCorrection = Math.hypot(afterToe[0] - a.beforeToe[0], afterToe[1] - a.beforeToe[1]);
      const applied = horizontalCorrection > 1e-6 || Math.abs(verticalCorrection) > 1e-6;
      const note = clamped ? `contact corrected/clamped; joints ${appliedJoints.join(', ')}`
        : (applied ? `contact corrected; joints ${appliedJoints.join(', ')}` : 'contact already on target');
      notes.push(`${a.side}: ${note}`);
      const wptEnd = (p) => actor ? actorToWorldPointJS(actor, p) : p;
      res.applied_feet.push({ foot: a.side, marker_id: a.marker.id, ground_z: a.marker.ground_z,
        anchor_position: a.marker.anchor_position ? wptEnd(a.marker.anchor_position) : null,
        before_toe_position: wptEnd(a.beforeToe), after_toe_position: wptEnd(afterToe),
        before_foot_position: wptEnd(a.beforeFoot), after_foot_position: wptEnd(afterFoot),
        vertical_correction_m: verticalCorrection, horizontal_correction_m: horizontalCorrection,
        clamped, applied, skipped_claim: null, applied_joints: appliedJoints, note });
    }
    if (!res.note) res.note = notes.join('; ');
    return res;
  }
  function normalize3JS(v) {
    const l = Math.hypot(v[0], v[1], v[2]) || 1;
    return [v[0] / l, v[1] / l, v[2] / l];
  }
  function jointQuatFromWorldMatrixJS(m) {
    const cols = [normalize3JS([m[0], m[1], m[2]]), normalize3JS([m[4], m[5], m[6]]), normalize3JS([m[8], m[9], m[10]])];
    return Q.quatFromAxes(cols);
  }
  function fillAttackCollisionWorldJS(attackResult, attackDef, ctx) {
    if (!attackResult || !attackDef) return;
    const defShapes = attackDef.collision_shapes || [];
    (attackResult.collision_shapes || []).forEach((es, i) => {
      const sh = defShapes[i];
      if (!sh) return;
      let base = null;
      const kind = sh.attachment_kind || 'joint';
      const socket = sh.socket || null;
      if (kind === 'equipment_socket') {
        if (socket === 'socket_grip.R') base = [ctx.equipment.sword.position, ctx.equipment.sword.orientation_xyzw];
        else if (socket === 'socket_shield.L') base = [ctx.equipment.shield.position, ctx.equipment.shield.orientation_xyzw];
        else {
          const sock = ctx.sockets.find((x) => x.name === socket);
          if (sock) base = [sock.position, Q.quatFromAxes(sock.axes)];
        }
      } else if (kind === 'socket') {
        const sock = ctx.sockets.find((x) => x.name === socket);
        if (sock) base = [sock.position, Q.quatFromAxes(sock.axes)];
      } else {
        const idx = ctx.jointNames.indexOf(sh.attachment_joint);
        if (idx >= 0 && ctx.jointHeads[idx] && ctx.world[idx]) base = [ctx.jointHeads[idx], jointQuatFromWorldMatrixJS(ctx.world[idx])];
      }
      if (!base) return;
      const tf = Q.collisionComposeTransform(base[0], base[1], sh.local_translation || [0, 0, 0], sh.local_rotation_xyzw || [0, 0, 0, 1]);
      es.world_position = tf.position;
      es.world_orientation_xyzw = tf.orientation_xyzw;
    });
    const tm = attackDef.target_mannequin || defaultTargetMannequinJS();
    attackResult.target_mannequin = clone(tm);
    attackResult.target_shapes = Q.targetMannequinShapes(tm, attackResult.attack_time_s);
  }
  function authoredEventOwnsLowerBodyJS(ev) {
    if (!ev) return false;
    if (ev.suspend_locomotion) return true;
    const lower = ['mixamorig:Hips', 'mixamorig:LeftUpLeg', 'mixamorig:RightUpLeg', 'mixamorig:LeftLeg', 'mixamorig:RightLeg', 'mixamorig:LeftFoot', 'mixamorig:RightFoot', 'mixamorig:LeftToeBase', 'mixamorig:RightToeBase'];
    return lower.some((name) => { const i = jointIndex(name); return i >= 0 && Number(ev.mask?.[i] || 0) > 1e-9; });
  }
  function solveLocal(timeS, config = null, attentionOverride = null, ikOverride = null, shieldOverride = null, extras = null, poseOnly = false) {
    studio.perfCounters.solveLocalCalls++;
    const tStart = performance.now();
    const cfg = config || runtimeConfig();
    const dur = studio.timeline.duration_s;
    const looped = studio.loop;
    const wrapped = Q.timelineTime(timeS, dur, looped);
    const actorCfg = extras?.actorFacing !== undefined ? extras.actorFacing : (studio.actorFacing || studio.payload.actor_facing || null);
    // combat_layers.js supplies its own composed pose and actor yaw.
    const layered = extras?.layered || null;
    const actor = layered ? layered.actor : actorCfg ? evaluateActorFacingJS(actorCfg, cfg, studio.payload.clips, wrapped) : actorIdentityJS();
    const composeCfg = actorCfg ? Object.assign({}, cfg, {
      directional: cfg.directional ? Object.assign({}, cfg.directional, {
        actor_yaw_deg: actor.yaw_deg,
        movement_frame: (actorCfg.enabled !== false && actor.mode === 'travel_facing') ? 'world' : (cfg.directional.movement_frame || 'actor_local'),
      }) : cfg.directional,
    }) : cfg;
    const comp = layered ? layered.comp : Q.compose(composeCfg, studio.payload.clips, wrapped);
    const composeTimings = comp._timings || { clip_sampling_ms: 0, pose_composition_ms: 0 };
    const bind = studio.bind, wd = studio.weights;
    const nJ = bind.joints.length;
    const world = studio._world || (studio._world = Array.from({ length: nJ }, () => new Float64Array(16)));
    const skin = studio._skin || (studio._skin = Array.from({ length: nJ }, () => new Float64Array(16)));
    const delta = studio._delta || (studio._delta = new Float64Array(16));
    const local = studio._local || (studio._local = new Float64Array(16));
    const q = comp.pose.rotations.map((r) => r.slice());
    const tr = comp.pose.translations.map((v) => v.slice());
    const authoredMap = extras?.authoredClips || studio.authoredClips || studio.payload.authored_clips || null;
    const activeAuthored = activeAuthoredJS(composeCfg, studio.payload.clips, authoredMap, comp.active_layers, wrapped);
    const authoredTracks = activeAuthored ? sampleAuthoredTracksJS(activeAuthored.meta, activeAuthored.sample_source_time_s) : null;
    const tContact = performance.now();
    const baseContact = extras?.contactCorrection || studio.contactCorrection || { enabled: false, markers: [], max_vertical_correction_m: 0.15, max_horizontal_correction_m: 0.25, weight: 1 };
    let contactCfg = JSON.parse(JSON.stringify(baseContact));
    const activeMarkers = [];
    if (baseContact.enabled) {
      for (const m of (baseContact.markers || [])) {
        if (m.start_time_s <= wrapped + 1e-9 && wrapped < m.end_time_s - 1e-9) activeMarkers.push(m);
      }
    }
    if (activeAuthored && authoredTracks && authoredEventOwnsLowerBodyJS(activeAuthored.ev)) {
      const metaContact = activeAuthored.meta.contact_correction || { enabled: false, markers: [], max_vertical_correction_m: 0.15, max_horizontal_correction_m: 0.25, weight: 1 };
      if (metaContact.enabled) {
        if (baseContact.enabled) {
          contactCfg.enabled = true;
          contactCfg.max_vertical_correction_m = Math.max(Number(contactCfg.max_vertical_correction_m ?? 0.15), Number(metaContact.max_vertical_correction_m ?? 0.15));
          contactCfg.max_horizontal_correction_m = Math.max(Number(contactCfg.max_horizontal_correction_m ?? 0.25), Number(metaContact.max_horizontal_correction_m ?? 0.25));
          contactCfg.weight = clamp(Number(contactCfg.weight ?? 1) * Number(metaContact.weight ?? 1), 0, 1);
        } else {
          contactCfg = JSON.parse(JSON.stringify(metaContact));
        }
        for (const side of ['left', 'right']) {
          const c = authoredTracks.contacts?.[side];
          if (c && c.planted) {
            activeMarkers.push({
              id: `authored:${activeAuthored.meta.clip_id}:${side}`, foot: side,
              start_time_s: activeAuthored.attack_time_s, end_time_s: activeAuthored.attack_time_s + 1.0,
              anchor_position: c.anchor_position || null, ground_z: Number(c.ground_z || 0), weight: 1.0,
            });
          }
        }
      }
    }
    const contactResult = applyContactCorrectionJS(activeMarkers, contactCfg, comp.claims, activeAuthored ? activeAuthored.ev.id : null, q, tr, actor);
    const contactMs = performance.now() - tContact;
    const tConstraints = performance.now();
    const attentionCfg = attentionOverride || studio.attention;
    const ikCfg = ikOverride || studio.ikContact;
    const attentionResult = attentionCfg ? applyAttentionJS(attentionCfg, q, tr, comp.claims, wrapped, dur, looped, actor) : null;
    const ikResult = ikCfg ? applyIkJS(ikCfg, q, tr, comp.claims, actor, false) : null;
    const shieldCfg = shieldOverride || studio.shieldTarget;
    const shieldResult = shieldCfg ? applyShieldJS(shieldCfg, q, tr, comp.claims, actor, false) : null;
    let authoredResult = null;
    let authoredShieldDelta = null;
    if (activeAuthored) {
      const tracks = authoredTracks;
      const ownClaims = comp.claims.map((c) => c ? { ...c } : null);
      ownClaims.forEach((c) => { if (c && c.layer_id === activeAuthored.ev.id) c.allow_constraints = true; });
      let rightHand = null, leftShield = null;
      if (tracks.right_hand) {
        const t = tracks.right_hand;
        const weight = clamp(t.weight * activeAuthored.envelope, 0, 1);
        const cfgIk = {
          enabled: !!t.enabled && weight > 1e-9, chain: 'right_arm', target_mode: 'world',
          anchor_parent: 'mixamorig:Head', local_offset: [0.085, 0.01, 0.105], weight,
          world_target: t.position, target_orientation_xyzw: t.orientation_xyzw || null,
          rotation_weight: 1.0, max_rotation_deg: Number(t.max_rotation_deg ?? 180),
        };
        rightHand = applyIkJS(cfgIk, q, tr, ownClaims, actor, true);
      }
      if (tracks.left_shield) {
        const t = tracks.left_shield;
        const weight = clamp(t.weight * activeAuthored.envelope, 0, 1);
        const equip = activeAuthored.meta.equipment || {};
        const facing = t.facing_target || equip.shield_facing_target || equip.block_rotation_target || null;
        const cfgSh = {
          enabled: !!t.enabled && weight > 1e-9, target_mode: 'world',
          anchor_parent: 'mixamorig:Head', local_offset: [-0.34, 0.08, 0.2], weight,
          world_target: t.position, facing_target: facing, rotation_weight: 1.0,
          max_rotation_deg: Number(t.max_rotation_deg ?? 90),
        };
        leftShield = applyShieldJS(cfgSh, q, tr, ownClaims, actor, true);
        if (leftShield && leftShield.equipment_orientation_delta_xyzw) authoredShieldDelta = leftShield.equipment_orientation_delta_xyzw;
      }
      Q.applySolvedTurns(composeCfg, activeAuthored.meta.clip_id, activeAuthored.sample_source_time_s, activeAuthored.envelope, q);
      authoredResult = {
        clip_id: activeAuthored.meta.clip_id, event_id: activeAuthored.ev.id,
        local_time_s: activeAuthored.sample_source_time_s,
        attack_time_s: activeAuthored.attack_time_s, source_time_s: activeAuthored.source_time_s,
        attack_frame: activeAuthored.attack_time_s * activeAuthored.meta.fps,
        source_frame: activeAuthored.source_time_s * activeAuthored.meta.fps,
        playback_speed: activeAuthored.playback_speed,
        frame: tracks.frame, nearest_keyframe_frame: tracks.nearest_keyframe_frame, label: tracks.label,
        interpolation: tracks.interpolation, right_hand: rightHand, left_shield: leftShield,
        contacts: tracks.contacts, keyframe_count: activeAuthored.meta.keyframes.length,
      };
    }
    const constraintsMs = performance.now() - tConstraints;
    const attackDef = extras?.attack || studio.attackDraft || null;
    const attackResult = (activeAuthored && activeAuthored.has_retiming && attackDef && attackDef.source_clip_id === activeAuthored.meta.clip_id)
      ? evaluateAttackAt(attackDef, activeAuthored.attack_time_s, {
          canceled: !!(extras?.attackCanceled || (studio.attackCanceled && studio.attackId === attackDef.attack_id)),
        }) : null;

    // F3 grip pose: Rust resolves the anatomical grip into the playback bind
    // metadata (no duplicate hand solver); fall back to legacy contract curls
    // only when no bind metadata exists.
    const gripJoints = new Map();
    const solvedGrip = studio.bind?.meta?.grip_pose;
    const gripReplacesAuthored = solvedGrip?.solver === 'anatomical_handle_v1';
    const gripManual = new Set(solvedGrip?.manual_joints || []);
    if (solvedGrip) {
      if (solvedGrip.applied) {
        for (const [name, qv] of Object.entries(solvedGrip.joint_rotations_xyzw || {})) {
          const idx = jointIndex(name); if (idx < 0) continue;
          gripJoints.set(idx, { q: Q.quatNormalize(qv), replace: gripReplacesAuthored || gripManual.has(name) });
        }
      }
    } else {
      for (const asset of (studio.partsCatalog?.parts || [])) {
        const contract = asset.attachment?.equipment;
        const fp = contract?.finger_pose;
        if (!fp) continue;
        const inst = studio.state?.parts?.[asset.part_id];
        const visible = inst ? inst.visible === true : studio.activeParts?.has(asset.part_id);
        if (!visible) continue;
        const mode = inst?.attachment_mode || contract.default_attachment_type;
        if (inst?.grip_mode === 'manual') {
          for (const [name, deg] of Object.entries(inst.grip_manual_pose?.joint_rotations_deg || {})) {
            const idx = jointIndex(name); if (idx < 0) continue;
            gripJoints.set(idx, { q: Q.quatNormalize(Q.quatFromEulerDegXYZ(deg[0], deg[1], deg[2])), replace: true });
          }
        }
        if (contract.semantic === 'shield' && mode !== 'hand_gripped') continue;
        const closure = Math.max(0, Math.min(1, Number(inst?.finger_closure ?? 1) * Number(fp.default_closure ?? 1)));
        if (closure <= 1e-6) continue;
        for (const [name, deg] of Object.entries(fp.joint_rotations_deg || {})) {
          const idx = jointIndex(name); if (idx < 0) continue;
          if (gripJoints.has(idx)) continue;
          const curl = Q.quatFromEulerDegXYZ(deg[0] * closure, deg[1] * closure, deg[2] * closure);
          gripJoints.set(idx, { q: curl, replace: false });
        }
      }
    }
    for (const [idx, entry] of gripJoints.entries()) {
      const curl = entry.q;
      q[idx] = entry.replace ? Q.quatNormalize(curl) : Q.quatMul(q[idx] || [0, 0, 0, 1], curl);
      const n = Math.hypot(...q[idx]) || 1; q[idx] = q[idx].map(v => v / n);
    }
    const tFk = performance.now();
    for (let i = 0; i < nJ; i++) {
      const qi = q[i], ti = tr[i];
      const n = Math.hypot(qi[0], qi[1], qi[2], qi[3]) || 1;
      const x = qi[0] / n, y = qi[1] / n, z = qi[2] / n, w = qi[3] / n;
      const xx = x * x, yy = y * y, zz = z * z, xy = x * y, xz = x * z, yz = y * z;
      const wx = w * x, wy = w * y, wz = w * z;
      delta[0] = 1 - 2 * (yy + zz); delta[1] = 2 * (xy + wz); delta[2] = 2 * (xz - wy); delta[3] = 0;
      delta[4] = 2 * (xy - wz); delta[5] = 1 - 2 * (xx + zz); delta[6] = 2 * (yz + wx); delta[7] = 0;
      delta[8] = 2 * (xz + wy); delta[9] = 2 * (yz - wx); delta[10] = 1 - 2 * (xx + yy); delta[11] = 0;
      delta[12] = ti[0]; delta[13] = ti[1]; delta[14] = ti[2]; delta[15] = 1;
      mat4Mul(local, bind.joints[i].bindLocal, delta);
      if (bind.joints[i].parentIndex >= 0) mat4Mul(world[i], world[bind.joints[i].parentIndex], local);
      else world[i].set(local);
      mat4Mul(skin[i], world[i], bind.joints[i].bindWorldInv);
    }
    if (actorIsNonIdentity(actor)) {
      const actorM = actorMatrixJS(actor);
      const actorTmp = studio._actorTmp || (studio._actorTmp = new Float64Array(16));
      for (let i = 0; i < nJ; i++) {
        actorTmp.set(world[i]); mat4Mul(world[i], actorM, actorTmp);
        actorTmp.set(skin[i]); mat4Mul(skin[i], actorM, actorTmp);
      }
    }
    const fkMs = performance.now() - tFk;
    const jointHeads = new Array(nJ);
    for (let i = 0; i < nJ; i++) {
      const bh = bind.joints[i].bindHead;
      jointHeads[i] = transformPoint(skin[i], bh[0], bh[1], bh[2]);
    }
    // Sockets (separate stage timing)
    const tSock = performance.now();
    const socketOut = [];
    for (const sb of bind.sockets) {
      if (sb.parentIndex < 0) continue;
      const wm = world[sb.parentIndex], lt = sb.localTranslation;
      const pos = transformPoint(wm, lt[0], lt[1], lt[2]);
      const p0 = [wm[0], wm[1], wm[2]], p1 = [wm[4], wm[5], wm[6]], p2 = [wm[8], wm[9], wm[10]];
      const np0 = Math.hypot(...p0) || 1, np1 = Math.hypot(...p1) || 1, np2 = Math.hypot(...p2) || 1;
      const q0 = p0.map((v) => v / np0), q1 = p1.map((v) => v / np1), q2 = p2.map((v) => v / np2);
      const lr = sb.localRotationCols, axes = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
      for (let c = 0; c < 3; c++) {
        const lx = lr[c * 4], ly = lr[c * 4 + 1], lz = lr[c * 4 + 2];
        const ax = [q0[0] * lx + q1[0] * ly + q2[0] * lz, q0[1] * lx + q1[1] * ly + q2[1] * lz, q0[2] * lx + q1[2] * ly + q2[2] * lz];
        const an = Math.hypot(...ax) || 1; axes[c] = ax.map((v) => v / an);
      }
      socketOut.push({ name: sb.name, parent: sb.parent, position: pos, axes });
    }
    const socketMs = performance.now() - tSock;
    const tEquip = performance.now();
    const authoredEquipment = !extras?.equipmentOverride && !!activeAuthored;
    let equipmentCfg = extras?.equipmentOverride || (activeAuthored ? activeAuthored.meta.equipment : null) || extras?.equipment || studio.equipment || defaultEquipmentConfig();
    if (authoredEquipment && actorIsNonIdentity(actor)) {
      equipmentCfg = Object.assign({}, equipmentCfg);
      if (equipmentCfg.shield_facing_target) equipmentCfg.shield_facing_target = actorToWorldPointJS(actor, equipmentCfg.shield_facing_target);
      if (equipmentCfg.block_rotation_target) equipmentCfg.block_rotation_target = actorToWorldPointJS(actor, equipmentCfg.block_rotation_target);
    }
    const shieldWorldDelta = (shieldResult && shieldResult.equipment_orientation_delta_xyzw) || authoredShieldDelta || null;
    const equipmentResult = evaluateEquipmentJS(socketOut, equipmentCfg, shieldWorldDelta);
    const equipMs = performance.now() - tEquip;
    if (attackResult) {
      fillAttackCollisionWorldJS(attackResult, attackDef, {
        equipment: equipmentResult, sockets: socketOut, world, jointHeads,
        jointNames: studio.payload?.joints || [],
      });
    }
    const skinningMsPlaceholder = 0;
    if (poseOnly) {
      return {
        wrapped, timelineTime: wrapped, duration: dur, looped,
        composed: { rotations: q, translations: tr }, claims: comp.claims, activeLayers: comp.active_layers, conflicts: comp.conflicts,
        attention: attentionResult, actor_facing: actor, ikContact: ikResult, shieldTarget: shieldResult,
        authored: authoredResult, attack: attackResult, contactCorrection: contactResult, equipment: equipmentResult,
        locomotionTime: comp.locomotion_time_s, directional: comp.directional || null,
        positions: [], normals: [], jointHeads, sockets: socketOut, partOut: [],
        cache: null,
        timings_ms: {
          clip_sampling: composeTimings.clip_sampling_ms, pose_composition: composeTimings.pose_composition_ms,
          constraints: constraintsMs, contact_correction: contactMs, equipment: equipMs,
          fk: fkMs, skinning: skinningMsPlaceholder, socket_updates: socketMs, total: performance.now() - tStart,
        },
      };
    }
    // Skinning body + equipped parts
    const tSkin = performance.now();
    const pos = studio._positions || (studio._positions = new Float32Array(bind.vertexCount * 3));
    const base = bind.basePositions;
    const counts = wd.counts, jindices = wd.jointIndices, weights = wd.weights;
    let wOff = 0;
    for (let vi = 0; vi < bind.vertexCount; vi++) {
      const x = base[vi * 3], y = base[vi * 3 + 1], z = base[vi * 3 + 2];
      const cnt = counts[vi]; let qx = 0, qy = 0, qz = 0;
      for (let k = 0; k < cnt; k++) {
        const m = skin[jindices[wOff + k]], wt = weights[wOff + k];
        qx += (m[0] * x + m[4] * y + m[8] * z + m[12]) * wt;
        qy += (m[1] * x + m[5] * y + m[9] * z + m[13]) * wt;
        qz += (m[2] * x + m[6] * y + m[10] * z + m[14]) * wt;
      }
      wOff += cnt; pos[vi * 3] = qx; pos[vi * 3 + 1] = qy; pos[vi * 3 + 2] = qz;
    }
    const norm = studio._normals || (studio._normals = new Float32Array(bind.vertexCount * 3));
    const accum = studio._accum || (studio._accum = new Float64Array(bind.vertexCount * 3));
    accum.fill(0);
    const fullIdx = studio._fullIndices || new Uint32Array(studio.mesh.indices);
    const rmap = studio.mesh.render_to_canonical;
    for (let ti = 0; ti < fullIdx.length; ti += 3) {
      const a = rmap[fullIdx[ti]] * 3, b = rmap[fullIdx[ti + 1]] * 3, c = rmap[fullIdx[ti + 2]] * 3;
      const p0x = pos[a], p0y = pos[a + 1], p0z = pos[a + 2];
      const e1x = pos[b] - p0x, e1y = pos[b + 1] - p0y, e1z = pos[b + 2] - p0z;
      const e2x = pos[c] - p0x, e2y = pos[c + 1] - p0y, e2z = pos[c + 2] - p0z;
      const nx = e1y * e2z - e1z * e2y, ny = e1z * e2x - e1x * e2z, nz = e1x * e2y - e1y * e2x;
      if (nx * nx + ny * ny + nz * nz < 1e-20) continue;
      accum[a] += nx; accum[a + 1] += ny; accum[a + 2] += nz;
      accum[b] += nx; accum[b + 1] += ny; accum[b + 2] += nz;
      accum[c] += nx; accum[c + 1] += ny; accum[c + 2] += nz;
    }
    for (let vi = 0; vi < bind.vertexCount; vi++) {
      const ax = accum[vi * 3], ay = accum[vi * 3 + 1], az = accum[vi * 3 + 2], len = Math.hypot(ax, ay, az);
      if (len > 1e-12) { norm[vi * 3] = ax / len; norm[vi * 3 + 1] = ay / len; norm[vi * 3 + 2] = az / len; }
      else { norm[vi * 3] = norm[vi * 3 + 1] = norm[vi * 3 + 2] = 0; }
    }
    const partOut = [];
    for (const id of studio.activeParts) {
      const pd = studio.partDetails.get(id);
      if (!pd) continue;
      const pp = preparePartBuffers(bind, pd);
      if (!pp || !pp.bp) continue;
      const bp = pp.bp.basePositions, gp = pd.gp, gn = pd.gn, wwd = pd;
      const angleQ = (name) => { const i = jointIndex(name); if (i < 0) return 0; const w = Math.min(1, Math.max(0, Math.abs(q[i]?.[3] ?? 1))); return 2 * Math.acos(w); };
      const sh = Math.max(angleQ('mixamorig:LeftArm'), angleQ('mixamorig:RightArm'));
      const el = Math.max(angleQ('mixamorig:LeftForeArm'), angleQ('mixamorig:RightForeArm'));
      const nk = Math.max(angleQ('mixamorig:Neck'), angleQ('mixamorig:Head'));
      const lift = id === 'cc0_elegant_blouse' && studio.state?.parts?.[id]?.corrections !== false && Math.max(sh, el, nk) > 1e-4;
      let zmax = -Infinity;
      if (lift) for (let vi = 0; vi < pp.bp.vertexCount; vi++) zmax = Math.max(zmax, bp[vi * 3 + 2]);
      wOff = 0;
      for (let vi = 0; vi < pp.bp.vertexCount; vi++) {
        const x = bp[vi * 3], y = bp[vi * 3 + 1], z = bp[vi * 3 + 2], cnt = wwd.counts[vi];
        let dxr = 0, dyr = 0, dzr = 0;
        if (lift && cnt > 0) {
          let domJi = bind.joints[wwd.jointIndices[wOff]].index, domW = wwd.weights[wOff];
          for (let k = 1; k < cnt; k++) { const wi = wwd.weights[wOff + k]; if (wi > domW) { domW = wi; domJi = bind.joints[wwd.jointIndices[wOff + k]].index; } }
          const jb = bind.joints[domJi], name = jb.name;
          const isArm = name.includes('Arm') || name.includes('ForeArm') || name.includes('Hand');
          if (isArm) {
            const ss = name.includes('Arm') ? sh : el;
            if (ss > 1e-4) {
              let ax = jb.bindTail[0]-jb.bindHead[0], ay = jb.bindTail[1]-jb.bindHead[1], az = jb.bindTail[2]-jb.bindHead[2];
              const al = Math.hypot(ax, ay, az) || 1; ax/=al; ay/=al; az/=al;
              const vx = x-jb.bindHead[0], vy = y-jb.bindHead[1], vz = z-jb.bindHead[2], dot = vx*ax+vy*ay+vz*az;
              let rx=vx-ax*dot, ry=vy-ay*dot, rz=vz-az*dot; const rl = Math.hypot(rx,ry,rz);
              if (rl > 1e-12) { const amt = Math.min(0.004*Math.sin(ss*0.5), 0.0035); dxr = rx/rl*amt; dyr = ry/rl*amt; dzr = rz/rl*amt; }
            }
          } else if (z > zmax - 0.055 && nk > 1e-4) {
            const rl = Math.hypot(x, y);
            if (rl > 1e-12) { const amt = Math.min(0.003*Math.sin(nk*0.5), 0.0025); dxr = x/rl*amt; dyr = y/rl*amt; }
          }
        }
        let qx = 0, qy = 0, qz = 0;
        for (let k = 0; k < cnt; k++) {
          const m = skin[wwd.jointIndices[wOff + k]], wt = wwd.weights[wOff + k];
          const px = x + dxr, py = y + dyr, pz = z + dzr;
          qx += (m[0] * px + m[4] * py + m[8] * pz + m[12]) * wt;
          qy += (m[1] * px + m[5] * py + m[9] * pz + m[13]) * wt;
          qz += (m[2] * px + m[6] * py + m[10] * pz + m[14]) * wt;
        }
        wOff += cnt; gp[vi * 3] = qx; gp[vi * 3 + 1] = qy; gp[vi * 3 + 2] = qz;
      }
      // The single joint has already carried this mesh to the raw socket.
      // Apply the authored grip / shield aim delta once, before normals.
      const proxy = equipmentResult[pd.detail.attachment?.proxy];
      if (proxy) {
        const raw = socketOut.find(s => s.name === proxy.socket);
        const q = Q.quatMul(proxy.orientation_xyzw, Q.quatInv(Q.quatFromAxes(raw.axes)));
        const m = new THREE.Matrix4().makeRotationFromQuaternion(new THREE.Quaternion(...q)).elements;
        for (let i = 0; i < gp.length; i += 3) {
          const x = gp[i]-raw.position[0], y = gp[i+1]-raw.position[1], z = gp[i+2]-raw.position[2];
          for (let k = 0; k < 3; k++) gp[i+k] = proxy.position[k]+m[k]*x+m[k+4]*y+m[k+8]*z;
        }
      }
      const acc = pd.accum; acc.fill(0);
      for (let ti = 0; ti < pd.triangleVertices.length; ti += 3) {
        const a = pd.triangleVertices[ti] * 3, b = pd.triangleVertices[ti + 1] * 3, c = pd.triangleVertices[ti + 2] * 3;
        const p0x = gp[a], p0y = gp[a + 1], p0z = gp[a + 2];
        const e1x = gp[b] - p0x, e1y = gp[b + 1] - p0y, e1z = gp[b + 2] - p0z;
        const e2x = gp[c] - p0x, e2y = gp[c + 1] - p0y, e2z = gp[c + 2] - p0z;
        const nx = e1y * e2z - e1z * e2y, ny = e1z * e2x - e1x * e2z, nz = e1x * e2y - e1y * e2x;
        if (nx * nx + ny * ny + nz * nz < 1e-20) continue;
        acc[a] += nx; acc[a + 1] += ny; acc[a + 2] += nz; acc[b] += nx; acc[b + 1] += ny; acc[b + 2] += nz; acc[c] += nx; acc[c + 1] += ny; acc[c + 2] += nz;
      }
      for (let vi = 0; vi < pp.bp.vertexCount; vi++) {
        const ax = acc[vi * 3], ay = acc[vi * 3 + 1], az = acc[vi * 3 + 2], len = Math.hypot(ax, ay, az);
        if (len > 1e-12) { gn[vi * 3] = ax / len; gn[vi * 3 + 1] = ay / len; gn[vi * 3 + 2] = az / len; }
        else { gn[vi * 3] = gn[vi * 3 + 1] = gn[vi * 3 + 2] = 0; }
      }
      partOut.push({ id, pd, pp });
    }
    const skinMs = performance.now() - tSkin;
    const totalMs = performance.now() - tStart;
    return {
      wrapped, timelineTime: wrapped, duration: dur, looped,
      composed: { rotations: q, translations: tr }, claims: comp.claims, activeLayers: comp.active_layers, conflicts: comp.conflicts,
      attention: attentionResult, actor_facing: actor, ikContact: ikResult, shieldTarget: shieldResult,
      authored: authoredResult, attack: attackResult, contactCorrection: contactResult, equipment: equipmentResult,
      locomotionTime: comp.locomotion_time_s,
      directional: comp.directional || null,
      positions: pos, normals: norm, jointHeads, sockets: socketOut, partOut,
      cache: { q, tr, world, skin, pos, norm, normals: norm, jointHeads, sockets: socketOut, partOut },
      timings_ms: {
        clip_sampling: composeTimings.clip_sampling_ms,
        pose_composition: composeTimings.pose_composition_ms,
        constraints: constraintsMs, contact_correction: contactMs, equipment: equipMs,
        fk: fkMs, skinning: skinMs, socket_updates: socketMs, total: totalMs,
      },
    };
  }
  function applyGeometryToViewer(result) {
    const v = studio.viewer; if (!v) return;
    const mesh = studio.mesh, pos = result.positions, norm = result.normals;
    const pAttr = v.geo.attributes.position, nAttr = v.geo.attributes.normal;
    const rmap = mesh.render_to_canonical;
    for (let r = 0; r < rmap.length; r++) {
      const c = rmap[r] * 3, x = pos[c], y = pos[c + 1], z = pos[c + 2], nx = norm[c], ny = norm[c + 1], nz = norm[c + 2];
      pAttr.array[r * 3] = -x; pAttr.array[r * 3 + 1] = z; pAttr.array[r * 3 + 2] = y;
      nAttr.array[r * 3] = -nx; nAttr.array[r * 3 + 1] = nz; nAttr.array[r * 3 + 2] = ny;
    }
    pAttr.needsUpdate = true; nAttr.needsUpdate = true;
    for (const { id, pd, pp } of result.partOut) {
      const pm = v.partMeshes.get(id); if (!pm) continue;
      const gp = pd.gp, gn = pd.gn, rmapP = pd.detail.mesh.render_to_vertex;
      const pa = pm.geo.attributes.position, na = pm.geo.attributes.normal;
      for (let r = 0; r < rmapP.length; r++) {
        const s = rmapP[r] * 3, x = gp[s], y = gp[s + 1], z = gp[s + 2], nx = gn[s], ny = gn[s + 1], nz = gn[s + 2];
        pa.array[r * 3] = -x; pa.array[r * 3 + 1] = z; pa.array[r * 3 + 2] = y;
        na.array[r * 3] = -nx; na.array[r * 3 + 1] = nz; na.array[r * 3 + 2] = ny;
      }
      pa.needsUpdate = true; na.needsUpdate = true;
      const inst = studio.state?.parts?.[id];
      const role = pd.detail.attachment?.equipment?.semantic;
      pm.mesh.visible = !!inst?.visible && (role !== 'weapon_grip' || studio.swordVisible)
        && (role !== 'shield' || studio.shieldVisible);
    }
    // Socket / equipment proxy placement in viewer basis.
    const placeBasis = (obj, pos, axes) => {
      if (!obj) return;
      const p = viewerPos(...pos);
      const bx = viewerPos(...axes[0]), by = viewerPos(...axes[1]), bz = viewerPos(...axes[2]);
      const basis = new THREE.Matrix4().makeBasis(new THREE.Vector3(...bx), new THREE.Vector3(...by), new THREE.Vector3(...bz));
      obj.position.set(...p);
      obj.quaternion.setFromRotationMatrix(basis);
    };
    const placeProxy = (obj, sock, localT, localQ) => {
      if (!obj || !sock) return;
      const sockQ = Q.quatFromAxes(sock.axes || [[1, 0, 0], [0, 1, 0], [0, 0, 1]]);
      const off = localT ? Q.rotateVecByQuat(sockQ, localT) : [0, 0, 0];
      const pos = [sock.position[0] + off[0], sock.position[1] + off[1], sock.position[2] + off[2]];
      const oq = localQ ? Q.quatMul(sockQ, Q.quatNormalize(localQ)) : sockQ;
      const axes = [[1, 0, 0], [0, 1, 0], [0, 0, 1]].map((a) => Q.rotateVecByQuat(oq, a));
      placeBasis(obj, pos, axes);
    };
    const placeEquipment = (obj, proxy) => {
      if (!obj || !proxy) return;
      const axes = [[1, 0, 0], [0, 1, 0], [0, 0, 1]].map((a) => Q.rotateVecByQuat(proxy.orientation_xyzw, a));
      placeBasis(obj, proxy.position, axes);
    };
    const proxies = studio.config.directional?.proxies || [];
    const equip = result.equipment;
    let hasSword = false, hasShield = false;
    for (const id of studio.activeParts) {
      const role = studio.partDetails.get(id)?.detail.attachment?.equipment?.semantic;
      hasSword ||= role === 'weapon_grip';
      hasShield ||= role === 'shield';
    }
    if (equip?.shield) {
      placeEquipment(v.shield, equip.shield);
      v.shield.visible = !studio.editorState && !hasShield && studio.shieldVisible && equip.shield.visible;
    } else {
      const sock = result.sockets.find((s) => s.name === 'socket_shield.L');
      if (sock) { placeProxy(v.shield, sock); v.shield.visible = studio.shieldVisible; }
    }
    if (v.sword) {
      if (equip?.sword) { placeEquipment(v.sword, equip.sword); v.sword.visible = !studio.editorState && !hasSword && studio.swordVisible && equip.sword.visible; }
      else v.sword.visible = false;
    }
    if (v.staff) {
      placeProxy(v.staff, result.sockets.find((s) => s.name === 'socket_grip.R'), [0, 0.02, 0], null);
      v.staff.visible = proxies.includes('staff_proxy');
    }
    if (v.daggerL && v.daggerR) {
      placeProxy(v.daggerL, result.sockets.find((s) => s.name === 'socket_grip.L'));
      placeProxy(v.daggerR, result.sockets.find((s) => s.name === 'socket_grip.R'));
      const dual = proxies.includes('dual_dagger_proxy');
      v.daggerL.visible = dual; v.daggerR.visible = dual;
    }
    // Focus target gizmo (viewer basis from canonical actor/world coords).
    if (v.targetGizmo) {
      const at = result.attention;
      if (studio.attention?.enabled && at?.target_position) {
        const p = viewerPos(...at.target_position);
        v.targetGizmo.position.set(p[0], p[1], p[2]);
        v.targetGizmo.visible = true;
      } else {
        v.targetGizmo.visible = false;
      }
    }
    if (v.shieldTargetGizmo) {
      if (studio.authoringActive && result.authored) {
        const at = result.authored.left_shield;
        if (at?.target_position) {
          const p = viewerPos(...at.target_position);
          v.shieldTargetGizmo.position.set(p[0], p[1], p[2]);
          v.shieldTargetGizmo.visible = true;
        } else v.shieldTargetGizmo.visible = false;
      } else {
        const st = result.shieldTarget;
        if (studio.shieldTarget?.enabled && st?.target_position) {
          const p = viewerPos(...st.target_position);
          v.shieldTargetGizmo.position.set(p[0], p[1], p[2]);
          v.shieldTargetGizmo.visible = true;
        } else {
          v.shieldTargetGizmo.visible = false;
        }
      }
    }
    if (v.wristGizmo) {
      const wr = studio.authoringActive ? result.authored?.right_hand : null;
      const ikWorld = (!studio.authoringActive && studio.ikContact?.enabled && result.ikContact?.target_position) ? result.ikContact : null;
      if (wr?.target_position) {
        const p = viewerPos(...wr.target_position);
        v.wristGizmo.position.set(p[0], p[1], p[2]);
        v.wristGizmo.visible = true;
      } else if (ikWorld?.target_position) {
        const p = viewerPos(...ikWorld.target_position);
        v.wristGizmo.position.set(p[0], p[1], p[2]);
        v.wristGizmo.visible = true;
      } else v.wristGizmo.visible = false;
    }
    if (v.jointMarker) {
      const idx = studio.payload.joints.indexOf(studio.selectedJoint);
      if (idx >= 0 && result.jointHeads?.[idx]) {
        const p = viewerPos(...result.jointHeads[idx]);
        v.jointMarker.position.set(p[0], p[1], p[2]);
        v.jointMarker.visible = true;
      } else v.jointMarker.visible = false;
    }
    // Independent actor facing / movement / gaze indicators in viewer basis.
    const af = result.actor_facing || null;
    const att = result.attention || null;
    const canonicalToViewerVec = (v) => new THREE.Vector3(-v[0], v[2], v[1]);
    if (af && (af.enabled || studio.interactive?.active)) {
      const fwd = canonicalToViewerVec(af.world_forward).normalize();
      v.actorFacingArrow.position.set(0, 0.03, 0);
      v.actorFacingArrow.setDirection(fwd);
      v.actorFacingArrow.setLength(0.86, 0.15, 0.09);
      v.actorFacingArrow.visible = true;
      v.actorFacingAnchor.position.copy(canonicalToViewerVec([af.world_forward[0] * 0.82, af.world_forward[1] * 0.82, 1.08]));
      v.actorFacingAnchor.visible = true;
      v.actorFacingAnchor.updateMatrixWorld(true);
    } else {
      v.actorFacingArrow.visible = false;
      v.actorFacingAnchor.visible = false;
    }
    const mvx = af?.movement_world_velocity?.[0] || 0, mvy = af?.movement_world_velocity?.[1] || 0;
    const mspd = Math.hypot(mvx, mvy);
    if (af && af.movement_active && mspd > 1e-6) {
      const mdir = canonicalToViewerVec([mvx / mspd, mvy / mspd, 0]).normalize();
      v.movementArrow.position.set(0, 0.09, 0);
      v.movementArrow.setDirection(mdir);
      v.movementArrow.setLength(0.68, 0.13, 0.08);
      v.movementArrow.visible = true;
      v.movementAnchor.position.copy(canonicalToViewerVec([(mvx / mspd) * 0.66, (mvy / mspd) * 0.66, 0.72]));
      v.movementAnchor.visible = true;
      v.movementAnchor.updateMatrixWorld(true);
    } else {
      v.movementArrow.visible = false;
      v.movementAnchor.visible = false;
    }
    const headIdx = studio.payload.joints.indexOf('mixamorig:Head');
    if (att && att.enabled && att.target_position && headIdx >= 0 && result.jointHeads?.[headIdx]) {
      const hpC = result.jointHeads[headIdx];
      const tpC = att.target_position;
      const hp = viewerPos(hpC[0], hpC[1], hpC[2]);
      const tp = viewerPos(tpC[0], tpC[1], tpC[2]);
      const arr = v.gazeRayGeo.attributes.position.array;
      arr[0] = hp[0]; arr[1] = hp[1]; arr[2] = hp[2];
      arr[3] = tp[0]; arr[4] = tp[1]; arr[5] = tp[2];
      v.gazeRayGeo.attributes.position.needsUpdate = true;
      v.gazeRay.visible = true;
      v.gazeDirectionAnchor.position.copy(canonicalToViewerVec([
        (hpC[0] + tpC[0]) * 0.5, (hpC[1] + tpC[1]) * 0.5, (hpC[2] + tpC[2]) * 0.5,
      ]));
      v.gazeDirectionAnchor.visible = true;
      v.gazeDirectionAnchor.updateMatrixWorld(true);
    } else {
      v.gazeRay.visible = false;
      v.gazeDirectionAnchor.visible = false;
    }
    // Optional skeleton overlay.
    if (studio.skeletonVisible) {
      const arr = v.skelGeo.attributes.position.array;
      let k = 0;
      for (let i = 0; i < studio.bind.joints.length; i++) {
        const p = studio.bind.joints[i], pi = p.parentIndex;
        if (pi < 0) continue;
        const a = viewerPos(...result.jointHeads[i]), b = viewerPos(...result.jointHeads[pi]);
        arr.set(a, k); k += 3; arr.set(b, k); k += 3;
      }
      arr.fill(0, k);
      v.skelGeo.attributes.position.needsUpdate = true;
    }
  }

  // ---------- UI construction ----------
  function populateSelects() {
    const bodySel = $('studio-body-preset');
    bodySel.innerHTML = '';
    for (const b of BODY_PRESETS) { const o = document.createElement('option'); o.value = b.id; o.textContent = b.label; bodySel.appendChild(o); }
    const famSel = $('loco-family');
    if (famSel) {
      famSel.innerHTML = '';
      for (const f of (studio.payload.locomotion_families || [])) {
        const o = document.createElement('option'); o.value = f.family_id; o.textContent = `${f.label} (${f.status})`; famSel.appendChild(o);
      }
      famSel.value = studio.config.directional?.family_id || 'civilian';
    }
    syncDirectionalModeSelect('loco-mode', studio.config.directional?.family_id || 'civilian', studio.config.directional?.mode || 'eight_directional');
    const evSel = $('event-select');
    evSel.innerHTML = '';
    for (const ev of studio.config.events) {
      const o = document.createElement('option'); o.value = ev.id; o.textContent = studio.payload.event_labels[ev.id] || ev.id; evSel.appendChild(o);
    }
    evSel.value = studio.selectedEvent;
    const js = $('studio-joint-select');
    js.innerHTML = '';
    studio.payload.joints.forEach((name, idx) => { const o = document.createElement('option'); o.value = name; o.textContent = `${name} · ${studio.rig.joints[idx].role}`; js.appendChild(o); });
    js.value = studio.selectedJoint;
  }
  function renderEventCards() {
    const evSel = $('event-select');
    if (evSel) {
      evSel.innerHTML = '';
      for (const ev of studio.config.events) {
        const o = document.createElement('option'); o.value = ev.id;
        o.textContent = studio.payload.event_labels[ev.id] || (studio.authoringDraft && ev.clip_id === studio.authoringDraft.clip_id ? `Authored layer · ${studio.authoringDraft.name}` : ev.id);
        evSel.appendChild(o);
      }
      evSel.value = studio.selectedEvent;
    }
    const host = $('studio-event-cards'); host.innerHTML = '';
    for (const ev of studio.config.events) {
      const label = studio.payload.event_labels[ev.id] || (studio.authoringDraft && ev.clip_id === studio.authoringDraft.clip_id ? `Authored layer · ${studio.authoringDraft.name}` : ev.id);
      const clip = studio.payload.clips[ev.clip_id];
      const card = document.createElement('div');
      card.className = 'studio-event-card'; card.dataset.eventCard = ev.id;
      card.innerHTML = `
        <div class="studio-event-head">
          <input type="checkbox" data-ev-mute="${ev.id}" title="Mute">
          <strong>${label}</strong>
          <button class="btn tiny" data-ev-solo="${ev.id}" type="button">Solo</button>
          <button class="btn tiny" data-ev-select="${ev.id}" type="button">Edit</button>
        </div>
        <div class="field-row"><span>Start</span><input type="range" min="0" max="${studio.timeline.duration_s}" step="0.01" value="${ev.start_time}" data-ev-start="${ev.id}"><span class="mono">${Number(ev.start_time).toFixed(2)}s</span></div>
        <div class="field-row"><span>Clip</span><span class="mono">${clip ? clip.clip_id : ev.clip_id} · ${Number(clip ? clip.duration_s : 0).toFixed(2)}s</span></div>
        <div class="field-row"><span>P=${ev.priority} · O=${ev.order || 0} · ${ev.blend_mode}${ev.interrupt_previous ? ' · interrupts ' + (ev.interrupt_group || '') : ''}</span></div>`;
      card.querySelector(`[data-ev-mute="${ev.id}"]`).checked = studio.muted.has(ev.id);
      card.querySelector(`[data-ev-mute="${ev.id}"]`).addEventListener('change', (e) => { if (e.target.checked) studio.muted.add(ev.id); else studio.muted.delete(ev.id); renderEventCards(); renderTimeline(); evaluateAndRender(true); });
      const soloBtn = card.querySelector(`[data-ev-solo="${ev.id}"]`);
      if (studio.solo === ev.id) soloBtn.classList.add('primary');
      soloBtn.addEventListener('click', () => { studio.solo = studio.solo === ev.id ? null : ev.id; renderEventCards(); renderTimeline(); evaluateAndRender(true); });
      card.querySelector(`[data-ev-select="${ev.id}"]`).addEventListener('click', () => { studio.selectedEvent = ev.id; $('event-select').value = ev.id; renderMaskEditor(); renderEventCardSelection(); });
      card.querySelector(`[data-ev-start="${ev.id}"]`).addEventListener('input', (e) => { ev.start_time = Number(e.target.value); const row = e.target.closest('.field-row'); row.querySelector('.mono').textContent = `${ev.start_time.toFixed(2)}s`; renderTimeline(); evaluateAndRender(true); });
      host.appendChild(card);
    }
    renderEventCardSelection();
  }
  function renderEventCardSelection() {
    const t = Q.timelineTime(studio.timelineTime, studio.timeline.duration_s, studio.loop);
    document.querySelectorAll('[data-event-card]').forEach((el) => {
      const ev = studio.config.events.find((e) => e.id === el.dataset.eventCard);
      const clip = studio.payload.clips[ev.clip_id];
      const dur = ev.duration_s ?? (clip.duration_s / Math.max(0.0001, Math.abs(ev.speed || 1)));
      el.classList.toggle('active', t >= ev.start_time && t <= ev.start_time + dur && !studio.muted.has(ev.id));
    });
  }
  function selectedEvent() { return studio.config.events.find((e) => e.id === studio.selectedEvent) || studio.config.events[0]; }
  function renderMaskEditor() {
    const ev = selectedEvent(); if (!ev) return;
    $('event-priority').value = ev.priority;
    $('event-order').value = ev.order || 0;
    $('event-mode').value = ev.blend_mode;
    $('event-weight').value = ev.weight;
    $('event-weight-label').textContent = Number(ev.weight).toFixed(2);
    $('event-blend-in').value = ev.blend_in_s;
    $('event-blend-out').value = ev.blend_out_s;
    $('event-allow-constraints').checked = !!ev.allow_constraints;
    const filter = ($('mask-filter').value || '').toLowerCase();
    const host = $('mask-rows'); host.innerHTML = '';
    studio.payload.joints.forEach((name, idx) => {
      if (filter && !name.toLowerCase().includes(filter)) return;
      const row = document.createElement('div'); row.className = 'studio-mask-row';
      const lab = document.createElement('span'); lab.textContent = name.replace('mixamorig:', ''); lab.title = name;
      const inp = document.createElement('input'); inp.type = 'range'; inp.min = '0'; inp.max = '1'; inp.step = '0.05'; inp.value = String(ev.mask[idx]); inp.dataset.maskEvent = ev.id; inp.dataset.maskJoint = String(idx);
      const val = document.createElement('span'); val.className = 'val'; val.textContent = Number(ev.mask[idx]).toFixed(2);
      inp.addEventListener('input', () => { ev.mask[idx] = Number(inp.value); val.textContent = Number(ev.mask[idx]).toFixed(2); evaluateAndRender(true); });
      row.append(lab, inp, val); host.appendChild(row);
    });
  }
  function renderTimeline() {
    const dur = studio.timeline.duration_s;
    const tracks = $('studio-timeline-tracks'); tracks.innerHTML = '';
    const addTrack = (label, bars) => {
      const row = document.createElement('div'); row.className = 'studio-track-row';
      const lab = document.createElement('div'); lab.className = 'studio-track-label'; lab.textContent = label;
      const lane = document.createElement('div'); lane.className = 'studio-track-lane'; lane.title = 'Click to scrub';
      for (const b of bars) {
        const el = document.createElement('div'); el.className = `studio-track-bar ${b.cls || ''}`;
        el.style.left = `${(b.start / dur) * 100}%`;
        el.style.width = `${Math.max(1.5, ((b.end - b.start) / dur) * 100)}%`;
        el.textContent = b.label || ''; el.dataset.trackEvent = b.id || '';
        lane.appendChild(el);
      }
      lane.addEventListener('click', (e) => {
        const rect = lane.getBoundingClientRect();
        const t = clamp(((e.clientX - rect.left) / rect.width) * dur, 0, dur);
        const bar = e.target.closest('.studio-track-bar');
        if (bar?.dataset.trackEvent) { studio.selectedEvent = bar.dataset.trackEvent; $('event-select').value = studio.selectedEvent; renderMaskEditor(); }
        setTimeline(t, true);
      });
      row.append(lab, lane); tracks.appendChild(row);
    };
    const dirCfg = studio.config.directional;
    const locoLabel = dirCfg
      ? `locomotion · ${dirCfg.family_id} · ${dirCfg.mode} (${dirCfg.slots.length} phase-aligned ${String(dirCfg.status || '').startsWith('original_authored') ? 'authored' : 'derived'} clips)`
      : `locomotion · ${studio.config.locomotion_clip_id}`;
    addTrack(locoLabel, [{ start: 0, end: dur, label: dirCfg ? `${dirCfg.family_label} · ${dirCfg.status}` : `${studio.config.locomotion_clip_id} (loop)`, cls: 'motion' }]);
    const active = studio.lastEval?.activeLayers?.map((l) => l.id) || [];
    for (const ev of studio.config.events) {
      const clip = studio.payload.clips[ev.clip_id];
      const evDur = ev.duration_s ?? ((clip?.duration_s || 1) / Math.max(0.0001, Math.abs(ev.speed || 1)));
      const cls = [ev.id === 'shield_guard' ? 'shield' : '', ev.interrupt_previous ? 'interrupted' : '', studio.muted.has(ev.id) || (studio.solo && studio.solo !== ev.id) ? 'muted' : ''].join(' ');
      addTrack(`${ev.id} · P${ev.priority} O${ev.order || 0}`, [{ id: ev.id, start: ev.start_time, end: Math.min(dur, ev.start_time + evDur), label: `${studio.payload.event_labels[ev.id] || ev.id}`, cls }]);
    }
  }
  function renderPerformance() {
    const p = studio.profile.current;
    if (!p) return;
    const stats = profileStats();
    const row = (name, key) => `<div>${name.padEnd(15)} <strong>${p[key].toFixed(3)} ms</strong>${stats[key] ? ` · p50 ${stats[key].p50.toFixed(3)} / p95 ${stats[key].p95.toFixed(3)}` : ''}</div>`;
    $('studio-perf-table').innerHTML = row('clip sampling', 'clip_sampling') + row('pose composition', 'pose_composition') + row('constraints', 'constraints') + row('contact corr.', 'contact_correction') + row('equipment', 'equipment') + row('FK', 'fk') + row('skinning', 'skinning') + row('socket updates', 'socket_updates') + row('total', 'total') +
      `<div>active layers: ${studio.lastEval?.activeLayers?.length || 0} · conflicts: ${studio.lastEval?.conflicts?.length || 0}</div>`;
    $('studio-live-badge').textContent = `${studio.playing ? 'playing' : 'paused'} · rAF ${studio.profile.rafHz.toFixed(1)} Hz · eval ${studio.profile.poseHz.toFixed(1)} Hz · render ${studio.profile.fps.toFixed(1)} fps · total ${p.total.toFixed(2)} ms (local, 0 HTTP/frame)`;
  }
  function profileStats() {
    const frames = studio.profile.frames;
    if (!frames.length) return {};
    const keys = ['clip_sampling', 'pose_composition', 'constraints', 'contact_correction', 'equipment', 'fk', 'skinning', 'socket_updates', 'total'];
    const out = {};
    for (const key of keys) {
      const vals = frames.map((f) => f[key]).sort((a, b) => a - b);
      out[key] = { p50: vals[Math.floor((vals.length - 1) * 0.5)], p95: vals[Math.floor((vals.length - 1) * 0.95)], min: vals[0], max: vals[vals.length - 1] };
    }
    return out;
  }
  function updateInspector(result) {
    const idx = studio.payload.joints.indexOf(studio.selectedJoint);
    if (idx < 0) return;
    const q = result.composed.rotations[idx], t = result.composed.translations[idx];
    const e = new THREE.Euler().setFromQuaternion(new THREE.Quaternion(q[0], q[1], q[2], q[3]), 'XYZ');
    const deg = [e.x, e.y, e.z].map((v) => THREE.MathUtils.radToDeg(v));
    const claim = result.claims[idx];
    const ev = selectedEvent();
    const maskW = ev ? ev.mask[idx] : 0;
    const head = result.jointHeads[idx];
    setTextIfChanged($('studio-joint-inspector'),
      `local XYZ rot: ${deg.map((v) => v.toFixed(1)).join(', ')}° · translation: ${t.map((v) => v.toFixed(4)).join(', ')}\n` +
      `world head: ${head.map((v) => v.toFixed(3)).join(', ')} m · claim: ${claim ? `${claim.layer_id} (P${claim.priority}/O${claim.order})` : 'none'}\n` +
      `selected layer mask: ${Number(maskW).toFixed(2)} · active: ${result.activeLayers.map((l) => `${l.id}@${l.effective_envelope.toFixed(2)}`).join(' ') || 'base only'}`);
  }
  function renderPartsList() {
    const host = $('studio-part-list'); host.innerHTML = '';
    for (const part of (studio.partsCatalog.parts || [])) {
      const row = document.createElement('label'); row.className = 'inline-check tight'; row.style.display = 'flex';
      const cb = document.createElement('input'); cb.type = 'checkbox'; cb.checked = studio.activeParts.has(part.part_id); cb.dataset.studioPart = part.part_id;
      cb.addEventListener('change', async () => {
        selectPart(part.part_id, cb.checked);
        renderPartsList();
        await refreshEquipmentAndBind();
        evaluateAndRender(true);
      });
      const span = document.createElement('span'); span.textContent = `${part.display_name || part.part_id} (${part.commercial_status}${part.rigid_joint ? ', rigid ' + part.rigid_joint : ''})`;
      row.append(cb, span); host.appendChild(row);
    }
  }

  // ---------- Evaluation / UI event wiring ----------
  function updateDirectionalUi(result) {
    const d = studio.config.directional; if (!d) return;
    const dir = result?.directional || null;
    const speed = dir ? dir.speed_m_s : Math.hypot(...(d.velocity || [0, 0]));
    const deg = dir && dir.speed_m_s > 1e-9 ? dir.direction_deg : studio.lastDirectionDeg;
    if (dir && dir.speed_m_s > 1e-9) studio.lastDirectionDeg = normalizeDeg(dir.direction_deg);
    const arrow = $('movement-dial-arrow');
    if (arrow) { const tf = `rotate(${normalizeDeg(deg).toFixed(2)}deg)`; if (arrow.style.transform !== tf) arrow.style.transform = tf; }
    const dial = $('movement-dial');
    if (dial) { const av = String(Math.round(normalizeDeg(deg))); if (dial.getAttribute('aria-valuenow') !== av) dial.setAttribute('aria-valuenow', av); }
    setTextIfChanged($('movement-dir-readout'), `${Math.round(normalizeDeg(deg))}° ${dirLabel(deg)}`);
    const dirInput = $('movement-direction');
    if (dirInput && document.activeElement !== dirInput) setValueIfChanged(dirInput, Math.round(normalizeDeg(deg)));
    const speedInput = $('movement-speed');
    if (speedInput && document.activeElement !== speedInput) setValueIfChanged(speedInput, clamp(speed, 0, 2.5));
    setTextIfChanged($('movement-speed-label'), `${speed.toFixed(2)} m/s`);
    const v = dir ? dir.velocity : (d.velocity || [0, 0]);
    const wv = dir?.world_velocity || v;
    const frame = dir?.movement_frame || d.movement_frame || 'actor_local';
    setTextIfChanged($('loco-velocity'), `actor-local velocity vx=${v[0].toFixed(3)} (right) vy=${v[1].toFixed(3)} (forward) · ${speed.toFixed(2)} m/s · frame=${frame} · world v=(${Number(wv[0]).toFixed(3)},${Number(wv[1]).toFixed(3)}) ${Number(dir?.world_direction_deg || 0).toFixed(1)}°`);
    setTextIfChanged($('loco-weights'), dir
      ? (dir.weights.length
        ? `weights: ${dir.weights.map((w) => `${Math.round(w.angle_deg)}° ${w.clip_id.replace('locomotion_walk_', '').replace('_v1', '')} ${(w.weight * 100).toFixed(1)}%`).join(' + ')}`
        : 'weights: stopped / idle blend')
      : '');
    setTextIfChanged($('loco-phase'), dir
      ? `phase ${dir.phase_cycles.toFixed(4)} cycles · distance ${dir.distance_m.toFixed(3)} m · stride ${dir.stride_length_m.toFixed(3)} m · direction ${dir.direction_deg.toFixed(1)}° · locomotion weight ${dir.locomotion_weight.toFixed(2)}`
      : '');
    setTextIfChanged($('loco-weapons'), `family ${d.family_id} · proxies: ${(d.proxies || []).join(', ') || 'none'}${d.upper_override ? ` · override ${d.upper_override.clip_id} (${dir?.upper_override_applied ? 'active' : 'inactive'})` : ''}`);
    const transInput = $('direction-transition-ms');
    if (transInput && document.activeElement !== transInput) setValueIfChanged(transInput, clamp(Number(d.direction_transition_ms ?? 100), 0, 300));
    const transLabel = $('direction-transition-ms-label'); if (transLabel) setTextIfChanged(transLabel, `${Math.round(Number(d.direction_transition_ms ?? 100))} ms`);
    const cs = studio.payload.directional_clip_set || {};
    const acs = studio.payload.combat_locomotion_clip_set || {};
    const authored = d.family_id === 'shielded_combat' || String(d.status || '').startsWith('original_authored');
    setTextIfChanged($('loco-set-status'), authored
      ? `Clip set ${acs.clip_set_id || '?'} · ${d.status || acs.status || '?'} · ${d.slots.length} authored cycles · ${Number(d.stride_length_m).toFixed(2)} m stride / ${Number(acs.cycle_duration_s || 0.5).toFixed(2)} s · original authored (no V2BM)`
      : `Clip set ${cs.clip_set_id || '?'} · ${cs.status || '?'} · ${d.slots.length} slots · source ${cs.source_clip || '?'} (placeholder validation cycles)`);
  }
  function updateAttackLiveUi() {
    const def = studio.attackDraft; if (!def) return;
    const total = def.markers[def.markers.length - 1].attack_time_s;
    const ct = currentAttackTime();
    const range = $('attack-time-range');
    if (range) {
      const mx = String(total);
      if (range.max !== mx) range.max = mx;
      if (document.activeElement !== range) setValueIfChanged(range, ct);
    }
    setTextIfChanged($('attack-time-label'), `${ct.toFixed(3)} / ${total.toFixed(3)} s`);
    const ev = evaluateAttackAt(def, ct, { canceled: !!studio.attackCanceled });
    const srcDur = def.source_end_s - def.source_start_s;
    setTextIfChanged($('attack-display'), `Attack ${ct.toFixed(3)} / ${total.toFixed(3)} s · attack frame ${ev.attack_frame.toFixed(1)} · source ${ev.source_time_s.toFixed(3)} / ${srcDur.toFixed(3)} s (frame ${ev.source_frame.toFixed(1)}) · segment ${ev.segment_index} ${ev.segment_label} (${ev.segment_role}) · speed ${ev.playback_speed.toFixed(3)}× · windup=${ev.in_windup} strike=${ev.in_strike} recovery=${ev.in_recovery} can_cancel=${ev.can_cancel} · window semantics=${ev.active_window_semantics} · canceled=${ev.canceled} events_enabled=${ev.events_enabled} collision_eligible=${ev.collision_eligible}`);
    const ph = document.querySelector('#attack-timeline .attack-playhead');
    if (ph) { const left = `${(total > 1e-12 ? clamp(ct / total, 0, 1) * 100 : 0).toFixed(3)}%`; if (ph.style.left !== left) ph.style.left = left; }
    studio.perfCounters.liveUiUpdates++;
  }
  function updateAuthoringLiveUi() {
    if (!studio.authoringActive || !studio.authoringDraft) return;
    const draft = studio.authoringDraft; const f = currentAuthoringFrame();
    const maxF = authoredDraftMaxFrame(draft);
    const frameEl = $('authoring-frame');
    if (frameEl) { if (frameEl.max !== String(maxF)) frameEl.max = String(maxF); if (document.activeElement !== frameEl) setValueIfChanged(frameEl, f); }
    setTextIfChanged($('authoring-frame-label'), `${f} / ${maxF} · ${(f / draft.fps).toFixed(3)} s`);
    if (studio._authoringLiveCell) { studio._authoringLiveCell.classList.remove('current'); studio._authoringLiveCell = null; }
    const cell = document.querySelector(`#authoring-key-strip .key-cell[data-frame="${f}"]`);
    if (cell) { cell.classList.add('current'); studio._authoringLiveCell = cell; }
    studio.perfCounters.liveUiUpdates++;
  }
  function prepareInteractiveActorTurnJS(dtS = null) {
    const cfg = studio.actorFacing;
    if (!cfg || cfg.enabled === false) return;
    if (cfg.turn_style !== 'smooth') { cfg.previous_yaw_deg = null; cfg.turn_dt_s = null; return; }
    const it = studio.interactive;
    if (it?.active) {
      const dt = dtS != null ? dtS : (it._pendingTurnDt != null ? it._pendingTurnDt : (it.lastActorYaw != null ? 1 / 60 : 0));
      cfg.previous_yaw_deg = it.lastActorYaw != null ? it.lastActorYaw : null;
      cfg.turn_dt_s = Math.max(0, Math.min(0.2, Number(dt) || 0));
      it._pendingTurnDt = null;
      return;
    }
    const last = studio._lastActorYaw;
    const dt = dtS != null ? dtS : (studio._pendingTurnDt != null ? studio._pendingTurnDt : (last != null ? 1 / 60 : 0));
    cfg.previous_yaw_deg = last != null ? last : null;
    cfg.turn_dt_s = Math.max(0, Math.min(0.2, Number(dt) || 0));
    studio._pendingTurnDt = null;
  }
  function evaluateAndRender(forceUi = false) {
    if (!studio.bind || !studio.payload) return null;
    const tEvalStart = performance.now();
    prepareInteractiveActorTurnJS();
    const layers = studio.layers?.active ? studio.layers.frame() : null;
    const result = layers
      ? solveLocal(studio.timelineTime, null, layers.attention, layers.ik, layers.shield, layers.extras)
      : solveLocal(studio.timelineTime);
    if (result?.actor_facing && !layers) {
      studio._lastActorYaw = result.actor_facing.yaw_deg;
      if (studio.interactive?.active) studio.interactive.lastActorYaw = result.actor_facing.yaw_deg;
    }
    const tSolveEnd = performance.now();
    studio.perfCounters.evaluateCalls++;
    studio.profile.evaluatedPoses++;
    studio.profile.windowEval++;
    studio.lastEval = result;
    studio.poseDirty = false;
    studio.sceneDirty = true;
    studio.overlayDirty = true;
    studio.profile.current = result.timings_ms;
    studio.profile.frames.push(result.timings_ms);
    if (studio.profile.frames.length > 90) studio.profile.frames.shift();
    const tUploadStart = performance.now();
    applyGeometryToViewer(result);
    if (layers) studio.layers.afterFrame();
    studio.perfCounters.geometryUploads++;
    const tUploadEnd = performance.now();
    studio._lastSolveMs = tSolveEnd - tEvalStart;
    studio._lastUploadMs = tUploadEnd - tUploadStart;
    const now = performance.now();
    let uiMs = 0;
    if (forceUi || now - studio.profile.lastUiUpdate > 120) {
      const tUiStart = performance.now();
      studio.profile.lastUiUpdate = now;
      const rangeEl = $('studio-timeline-range');
      if (rangeEl && document.activeElement !== rangeEl) setValueIfChanged(rangeEl, result.timelineTime);
      setTextIfChanged($('studio-time-label'), `${result.timelineTime.toFixed(3)} / ${result.duration.toFixed(3)} s`);
      setTextIfChanged($('studio-phase-label'), `locomotion ${result.locomotionTime.toFixed(3)} s · active ${result.activeLayers.map((l) => l.id).join(', ') || 'base'}`);
      setTextIfChanged($('studio-timeline-status'), `layer trace: ${result.activeLayers.map((l) => `${l.id}@${l.effective_envelope.toFixed(2)}`).join(' ') || 'locomotion only'}` + (result.conflicts.length ? ` · ${result.conflicts.length} conflicts resolved` : ''));
      updateDirectionalUi(result);
      updateActorFacingUi(result);
      setTextIfChanged($('loco-status'), result.directional
        ? `Locomotion clock ${result.locomotionTime.toFixed(3)} s · directional ${result.directional.family_label} · phase cycle ${result.directional.phase_cycles.toFixed(4)} · ${result.directional.status}`
        : `Locomotion clock ${result.locomotionTime.toFixed(3)} s · loop ${studio.config.locomotion_looped} · ${studio.config.locomotion_speed.toFixed(2)}×`);
      setTextIfChanged($('studio-live-badge'), `${studio.playing ? 'playing' : 'paused'} · rAF ${studio.profile.rafHz.toFixed(1)} Hz · eval ${studio.profile.poseHz.toFixed(1)} Hz · render ${studio.profile.fps.toFixed(1)} fps · local ${result.timings_ms.total.toFixed(2)} ms`);
      updateInspector(result);
      if (result.attention) {
        const a = result.attention;
        setTextIfChanged($('attention-status'), a.enabled
          ? `target (${a.target_position.map((v) => v.toFixed(2)).join(', ')}) · yaw ${a.yaw_deg.toFixed(1)}° pitch ${a.pitch_deg.toFixed(1)}° · applied: ${a.applied_joints.map((n) => n.split(':')[1]).join(', ') || 'none'} · blocked: ${a.skipped_claimed_joints.map((n) => n.split(':')[1]).join(', ') || 'none'}${a.clamped_to_cone ? ' · cone clamp' : ''}${a.clamped_to_limits ? ' · limit clamp' : ''}${a.deadzone ? ' · dead zone' : ''}${a.smoothing_applied ? ` · smoothed τ=${a.smoothing_tau_s.toFixed(2)}s` : ''}${a.available ? '' : ' · UNAVAILABLE'} · ${a.note}`
          : 'attention disabled');
      }
      if (result.ikContact) {
        const k = result.ikContact;
        setTextIfChanged($('ik-status'), k.enabled
          ? `${k.available ? k.note : 'unavailable'} · applied: ${k.applied_joints.map((n) => n.split(':')[1]).join(', ') || 'none'} · blocked: ${k.skipped_claimed_joints.map((n) => n.split(':')[1]).join(', ') || 'none'}${k.target_error_m != null ? ` · pos error ${(k.target_error_m * 1000).toFixed(1)} mm` : ''}${k.rotational_error_deg != null ? ` · rot error ${k.rotational_error_deg.toFixed(2)}°${k.rotation_clamped ? ' (clamped)' : ''}` : ''}${k.clamped ? ' · clamped to reach' : ''}`
          : 'IK contact disabled');
      }
      if (result.shieldTarget && $('shield-target-status')) {
        const st = result.shieldTarget;
        setTextIfChanged($('shield-target-status'), st.enabled
          ? `${st.available ? st.note : 'unavailable'} · applied: ${st.applied_joints.map((n) => n.split(':')[1]).join(', ') || 'none'} · blocked: ${st.skipped_claimed_joints.map((n) => n.split(':')[1]).join(', ') || 'none'}${st.target_error_m != null ? ` · pos error ${(st.target_error_m * 1000).toFixed(1)} mm` : ''}${st.rotational_error_deg != null ? ` · rot error ${st.rotational_error_deg.toFixed(2)}°${st.rotation_clamped ? ' (clamped)' : ''}` : ''}${st.clamped ? ' · clamped to reach' : ''}`
          : 'shield target disabled');
      }
      updateAuthoringLiveUi();
      updateAttackLiveUi();
      updateInteractiveLiveUi(result);
      // Event-card active classes are cheap; only update when playing/timeline moving or force.
      renderEventCardSelection();
      if (forceUi || now - (studio.profile.lastPerfUiUpdate || 0) > 500) {
        studio.profile.lastPerfUiUpdate = now;
        renderPerformance();
      }
      uiMs = performance.now() - tUiStart;
    }
    studio._lastUiMs = uiMs;
    studio._lastEvalMs = performance.now() - tEvalStart;
    if (!studio.inAnimate) requestStudioFrame();
    return result;
  }
  function setTimeline(t, pause = false) {
    if (pause && studio.playing) { studio.playing = false; $('studio-play-btn').disabled = false; }
    const prevW = studio.interactive?.active ? Q.timelineTime(studio.timelineTime, studio.timeline.duration_s, studio.loop) : 0;
    studio.timelineTime = clamp(Number(t) || 0, 0, studio.timeline.duration_s);
    if (studio.interactive?.active) {
      const newW = Q.timelineTime(studio.timelineTime, studio.timeline.duration_s, studio.loop);
      let delta = newW - prevW;
      const D = Number(studio.timeline.duration_s) || 600;
      if (studio.loop && newW < prevW - 1e-9 && prevW > D * 0.5) delta = newW + D - prevW;
      interactiveSyncEventsAtTime(prevW, newW, delta);
    }
    evaluateAndRender(true);
  }
  function triggerEventAtPlayhead(id) {
    const ev = studio.config.events.find((e) => e.id === id);
    if (!ev) return;
    const t = Q.timelineTime(studio.timelineTime, studio.timeline.duration_s, studio.loop);
    ev.start_time = t;
    studio.selectedEvent = id; $('event-select').value = id;
    renderEventCards(); renderTimeline(); renderMaskEditor();
    setTimeline(t, true);
    toast(`Triggered ${studio.payload.event_labels[id] || id} at ${t.toFixed(2)} s`);
  }
  function defaultActorFacingJS() {
    return { enabled: true, mode: 'target_facing', body_facing_target: [0.0, 1.0, 0.0], turn_style: 'immediate',
      max_turn_rate_deg_s: 360, previous_yaw_deg: null, turn_dt_s: null, actor_position: [0, 0, 0], base_yaw_deg: 0, shared_target: false };
  }
  function syncActorFacingUi() {
    const a = studio.actorFacing; if (!a) return;
    const set = (id, val) => { const el = $(id); if (el && document.activeElement !== el) { if (el.type === 'checkbox') el.checked = !!val; else el.value = String(val); } };
    set('actor-facing-enabled', a.enabled !== false);
    set('actor-facing-mode', a.mode || 'target_facing');
    set('actor-turn-style', a.turn_style || 'immediate');
    const rate = clamp(Number(a.max_turn_rate_deg_s ?? 360), 30, 720);
    set('actor-turn-rate', rate);
    setTextIfChanged($('actor-turn-rate-label'), `${Math.round(rate)} °/s`);
    const bt = a.body_facing_target || [0, 1, 0];
    ['x', 'y', 'z'].forEach((ax, i) => set(`actor-facing-target-${ax}`, Number(bt[i] ?? 0).toFixed(2)));
    set('shared-target-enabled', !!a.shared_target);
    const st = studio.sharedTarget || studio.attention?.target || [0, 1, 0];
    ['x', 'y', 'z'].forEach((ax, i) => set(`shared-target-${ax}`, Number(st[i] ?? 0).toFixed(2)));
    const itMode = $(`interactive-facing-mode`); if (itMode && document.activeElement !== itMode) itMode.value = a.mode || 'target_facing';
    const itTurn = $(`interactive-turn-style`); if (itTurn && document.activeElement !== itTurn) itTurn.value = a.turn_style || 'immediate';
    const itEn = $(`interactive-facing-enabled`); if (itEn) itEn.checked = a.enabled !== false;
  }
  function propagateSharedTargetJS(world) {
    const w = [Number(world[0]) || 0, Number(world[1]) || 0, Number(world[2]) || 0];
    studio.sharedTarget = w.slice();
    if (!studio.actorFacing?.shared_target) return w;
    studio.actorFacing.body_facing_target = w.slice();
    if (studio.attention) studio.attention.target = w.slice();
    if (studio.shieldTarget) { studio.shieldTarget.target_mode = 'world'; studio.shieldTarget.world_target = w.slice(); }
    if (studio.ikContact) { studio.ikContact.target_mode = 'world'; studio.ikContact.world_target = w.slice(); }
    return w;
  }
  function maybeShareFromTargetJS(world) {
    if (!studio.actorFacing?.shared_target) return;
    propagateSharedTargetJS(world);
    syncAttentionUi(); syncShieldUi(); syncIkUi(); syncActorFacingUi();
  }
  function updateActorFacingUi(result = studio.lastEval) {
    const el = $('actor-facing-status'); if (!el) return;
    const a = result?.actor_facing; if (!a) { setTextIfChanged(el, 'actor facing unavailable'); return; }
    const dir = result?.directional;
    const mv = a.movement_world_velocity || [0, 0];
    const lv = a.movement_local_velocity || [0, 0];
    const flags = `${a.target_lost ? ' · TARGET LOST' : ''}${a.coincident_target ? ' · COINCIDENT TARGET' : ''}${a.movement_active ? ' · moving' : ''}`;
    setTextIfChanged(el,
      `${a.enabled ? a.mode : 'disabled/gaze_only'} · actor yaw ${Number(a.yaw_deg).toFixed(1)}° (desired ${Number(a.desired_yaw_deg).toFixed(1)}°, Δ ${Number(a.yaw_delta_deg).toFixed(1)}°) · ${a.target_source} · turn=${a.turn_style}${a.turn_style === 'smooth' ? ` @${Number(a.max_turn_rate_deg_s).toFixed(0)}°/s` : ''}${flags} · movement local=(${Number(lv[0]).toFixed(2)},${Number(lv[1]).toFixed(2)}) frame=${a.movement_frame} world=(${Number(mv[0]).toFixed(2)},${Number(mv[1]).toFixed(2)}) ${Number(a.movement_world_direction_deg).toFixed(1)}°${dir ? ` · gait phase ${Number(dir.phase_cycles).toFixed(4)}` : ''} · ${a.note}`);
  }
  function bindActorFacingUi() {
    const en = $('actor-facing-enabled');
    if (en) en.addEventListener('change', (e) => {
      studio.actorFacing.enabled = e.target.checked;
      if (!e.target.checked) { studio.actorFacing.previous_yaw_deg = null; studio.actorFacing.turn_dt_s = null; }
      syncActorFacingUi(); evaluateAndRender(true); syncInteractiveUi();
    });
    const mode = $('actor-facing-mode');
    if (mode) mode.addEventListener('change', (e) => {
      studio.actorFacing.mode = e.target.value;
      studio.actorFacing.previous_yaw_deg = null; studio.actorFacing.turn_dt_s = null;
      syncActorFacingUi(); evaluateAndRender(true); syncInteractiveUi();
    });
    ['x', 'y', 'z'].forEach((ax, i) => {
      const el = $(`actor-facing-target-${ax}`); if (!el) return;
      el.addEventListener('input', () => {
        const bt = (studio.actorFacing.body_facing_target || [0, 0, 0]).slice();
        bt[i] = Number(el.value) || 0;
        studio.actorFacing.body_facing_target = bt;
        if (studio.actorFacing.shared_target) { propagateSharedTargetJS(bt); syncAttentionUi(); syncShieldUi(); syncIkUi(); syncActorFacingUi(); }
        evaluateAndRender(true);
      });
    });
    const sh = $('shared-target-enabled');
    if (sh) sh.addEventListener('change', (e) => {
      studio.actorFacing.shared_target = e.target.checked;
      if (e.target.checked) {
        const seed = studio.attention?.target || studio.actorFacing.body_facing_target || [0, 1, 0];
        propagateSharedTargetJS(seed);
        syncAttentionUi(); syncShieldUi(); syncIkUi();
      }
      syncActorFacingUi(); evaluateAndRender(true);
    });
    ['x', 'y', 'z'].forEach((ax, i) => {
      const el = $(`shared-target-${ax}`); if (!el) return;
      el.addEventListener('input', () => {
        const cur = (studio.sharedTarget || [0, 0, 0]).slice();
        cur[i] = Number(el.value) || 0;
        if (studio.actorFacing.shared_target) {
          propagateSharedTargetJS(cur); syncAttentionUi(); syncShieldUi(); syncIkUi(); syncActorFacingUi();
        } else {
          studio.sharedTarget = cur;
        }
        evaluateAndRender(true);
      });
    });
    const ts = $('actor-turn-style');
    if (ts) ts.addEventListener('change', (e) => {
      studio.actorFacing.turn_style = e.target.value;
      studio.actorFacing.previous_yaw_deg = null; studio.actorFacing.turn_dt_s = null;
      syncActorFacingUi(); evaluateAndRender(true); syncInteractiveUi();
    });
    const rate = $('actor-turn-rate');
    if (rate) rate.addEventListener('input', (e) => {
      studio.actorFacing.max_turn_rate_deg_s = clamp(Number(e.target.value) || 360, 30, 720);
      const lbl = $('actor-turn-rate-label'); if (lbl) lbl.textContent = `${Math.round(studio.actorFacing.max_turn_rate_deg_s)} °/s`;
      evaluateAndRender(true);
    });
  }
  function syncAttentionUi() {
    const a = studio.attention; if (!a) return;
    $('attention-enabled').checked = !!a.enabled;
    $('attention-profile').value = a.profile;
    $('attention-target-x').value = Number(a.target[0]).toFixed(2);
    $('attention-target-y').value = Number(a.target[1]).toFixed(2);
    $('attention-target-z').value = Number(a.target[2]).toFixed(2);
    $('attention-auto-orbit').checked = !!a.auto_orbit;
    $('attention-delay').value = String(a.reaction_delay_s);
    $('attention-delay-label').textContent = `${Number(a.reaction_delay_s).toFixed(2)} s`;
    $('attention-orbit-radius').value = String(a.orbit_radius_m);
    $('attention-orbit-radius-label').textContent = `${Number(a.orbit_radius_m).toFixed(2)} m`;
    $('attention-orbit-period').value = String(a.orbit_period_s);
    $('attention-orbit-period-label').textContent = `${Number(a.orbit_period_s).toFixed(1)} s`;
    $('attention-deadzone').value = String(a.deadzone_deg);
    $('attention-cone').value = String(a.cone_half_angle_deg);
    $('attention-max-yaw').value = String(a.max_yaw_deg);
    $('attention-max-pitch').value = String(a.max_pitch_deg);
    const smooth = $('attention-smoothing');
    if (smooth) {
      smooth.value = String(a.smoothing_tau_s ?? 0);
      $('attention-smoothing-label').textContent = `${Number(a.smoothing_tau_s ?? 0).toFixed(2)} s`;
    }
  }
  function syncShieldUi() {
    const t = studio.shieldTarget; if (!t) return;
    $('shield-target-enabled').checked = !!t.enabled;
    $('shield-target-mode').value = t.target_mode || 'world';
    const target = t.target_mode === 'head_relative' ? t.local_offset : t.world_target;
    $('shield-target-x').value = Number(target[0]).toFixed(2);
    $('shield-target-y').value = Number(target[1]).toFixed(2);
    $('shield-target-z').value = Number(target[2]).toFixed(2);
    $('shield-target-weight').value = String(t.weight);
    $('shield-target-weight-label').textContent = Number(t.weight).toFixed(2);
    const sfe = $('shield-facing-enabled'); if (sfe) sfe.checked = !!t.facing_target;
    const f = t.facing_target || [0.25, 0.65, 1.25];
    ['x', 'y', 'z'].forEach((ax, i) => { const el = $(`shield-facing-${ax}`); if (el && document.activeElement !== el) el.value = Number(f[i]).toFixed(2); });
    const sm = $('shield-max-rot'); if (sm) sm.value = String(t.max_rotation_deg ?? 90);
    const sml = $('shield-max-rot-label'); if (sml) sml.textContent = String(Math.round(t.max_rotation_deg ?? 90));
  }
  function syncIkUi() {
    const k = studio.ikContact; if (!k) return;
    $('ik-enabled').checked = !!k.enabled;
    const itm = $('ik-target-mode'); if (itm) itm.value = k.target_mode || 'head_relative';
    $('ik-offset-x').value = Number(k.local_offset[0]).toFixed(3);
    $('ik-offset-y').value = Number(k.local_offset[1]).toFixed(3);
    $('ik-offset-z').value = Number(k.local_offset[2]).toFixed(3);
    const w = k.world_target || [0, 0.5, 1.5];
    ['x', 'y', 'z'].forEach((ax, i) => { const el = $(`ik-world-${ax}`); if (el && document.activeElement !== el) el.value = Number(w[i]).toFixed(2); });
    $('ik-weight').value = String(k.weight);
    $('ik-weight-label').textContent = Number(k.weight).toFixed(2);
    const oq = k.target_orientation_xyzw ? quatToEulerDegXYZ(k.target_orientation_xyzw) : [0, 0, 0];
    const io = $('ik-orientation-enabled'); if (io) io.checked = !!k.target_orientation_xyzw;
    ['rx', 'ry', 'rz'].forEach((ax, i) => { const el = $(`ik-orient-${ax}`); if (el && document.activeElement !== el) el.value = Number(oq[i]).toFixed(1); });
    const mr = $('ik-max-rot'); if (mr) mr.value = String(k.max_rotation_deg ?? 180);
    const mrl = $('ik-max-rot-label'); if (mrl) mrl.textContent = String(Math.round(k.max_rotation_deg ?? 180));
  }
  function bindAttentionUi() {
    $('attention-enabled').addEventListener('change', (e) => { studio.attention.enabled = e.target.checked; evaluateAndRender(true); });
    $('attention-profile').addEventListener('change', (e) => { studio.attention.profile = e.target.value; evaluateAndRender(true); });
    ['x', 'y', 'z'].forEach((ax, i) => {
      $(`attention-target-${ax}`).addEventListener('input', (e) => {
        studio.attention.target[i] = Number(e.target.value) || 0;
        maybeShareFromTargetJS(studio.attention.target);
        evaluateAndRender(true);
      });
    });
    document.querySelectorAll('[data-attention-preset]').forEach((btn) => btn.addEventListener('click', () => {
      const presets = {
        front: [0.10, 0.80, 1.58], right: [0.65, 0.30, 1.58], left: [-0.65, 0.30, 1.58],
        above: [0.0, 0.08, 1.98], behind: [0.15, -0.55, 1.58],
      };
      studio.attention.target = (presets[btn.dataset.attentionPreset] || [0.45, 0.55, 1.62]).slice();
      maybeShareFromTargetJS(studio.attention.target);
      syncAttentionUi(); evaluateAndRender(true);
    }));
    $('attention-reset-btn').addEventListener('click', () => { studio.attention.target = [0.45, 0.55, 1.62]; maybeShareFromTargetJS(studio.attention.target); syncAttentionUi(); evaluateAndRender(true); });
    $('attention-auto-orbit').addEventListener('change', (e) => { studio.attention.auto_orbit = e.target.checked; evaluateAndRender(true); });
    $('attention-delay').addEventListener('input', (e) => { studio.attention.reaction_delay_s = Number(e.target.value); $('attention-delay-label').textContent = `${Number(e.target.value).toFixed(2)} s`; evaluateAndRender(true); });
    $('attention-orbit-radius').addEventListener('input', (e) => { studio.attention.orbit_radius_m = Number(e.target.value); $('attention-orbit-radius-label').textContent = `${Number(e.target.value).toFixed(2)} m`; evaluateAndRender(true); });
    $('attention-orbit-period').addEventListener('input', (e) => { studio.attention.orbit_period_s = Number(e.target.value); $('attention-orbit-period-label').textContent = `${Number(e.target.value).toFixed(1)} s`; evaluateAndRender(true); });
    [['attention-deadzone', 'deadzone_deg'], ['attention-cone', 'cone_half_angle_deg'], ['attention-max-yaw', 'max_yaw_deg'], ['attention-max-pitch', 'max_pitch_deg']].forEach(([id, key]) => {
      $(id).addEventListener('input', (e) => { studio.attention[key] = Number(e.target.value) || 0; evaluateAndRender(true); });
    });
    $('ik-enabled').addEventListener('change', (e) => { studio.ikContact.enabled = e.target.checked; evaluateAndRender(true); });
    const itm = $('ik-target-mode');
    if (itm) itm.addEventListener('change', (e) => { studio.ikContact.target_mode = e.target.value; syncIkUi(); evaluateAndRender(true); });
    [['ik-offset-x', 0], ['ik-offset-y', 1], ['ik-offset-z', 2]].forEach(([id, idx]) => {
      $(id).addEventListener('input', (e) => { studio.ikContact.local_offset[idx] = Number(e.target.value) || 0; evaluateAndRender(true); });
    });
    [['ik-world-x', 0], ['ik-world-y', 1], ['ik-world-z', 2]].forEach(([id, idx]) => {
      const el = $(id); if (!el) return;
      el.addEventListener('input', () => {
        const w = (studio.ikContact.world_target || [0, 0, 0]).slice();
        w[idx] = Number(el.value) || 0;
        studio.ikContact.world_target = w;
        if (studio.ikContact.target_mode === 'world') maybeShareFromTargetJS(w);
        evaluateAndRender(true);
      });
    });
    $('ik-weight').addEventListener('input', (e) => { studio.ikContact.weight = Number(e.target.value); $('ik-weight-label').textContent = studio.ikContact.weight.toFixed(2); evaluateAndRender(true); });
    const smooth = $('attention-smoothing');
    if (smooth) smooth.addEventListener('input', (e) => {
      studio.attention.smoothing_tau_s = Number(e.target.value) || 0;
      $('attention-smoothing-label').textContent = `${studio.attention.smoothing_tau_s.toFixed(2)} s`;
      evaluateAndRender(true);
    });
    $('shield-target-enabled').addEventListener('change', (e) => { studio.shieldTarget.enabled = e.target.checked; evaluateAndRender(true); });
    $('shield-target-mode').addEventListener('change', (e) => {
      studio.shieldTarget.target_mode = e.target.value; syncShieldUi(); evaluateAndRender(true);
    });
    [['shield-target-x', 0], ['shield-target-y', 1], ['shield-target-z', 2]].forEach(([id, idx]) => {
      $(id).addEventListener('input', (e) => {
        const t = studio.shieldTarget;
        const arr = t.target_mode === 'head_relative' ? t.local_offset : t.world_target;
        arr[idx] = Number(e.target.value) || 0;
        if (t.target_mode === 'world') maybeShareFromTargetJS(t.world_target);
        evaluateAndRender(true);
      });
    });
    $('shield-target-weight').addEventListener('input', (e) => {
      studio.shieldTarget.weight = Number(e.target.value);
      $('shield-target-weight-label').textContent = studio.shieldTarget.weight.toFixed(2);
      evaluateAndRender(true);
    });
    const io = $('ik-orientation-enabled');
    if (io) io.addEventListener('change', (e) => {
      if (e.target.checked) {
        const r = ['rx', 'ry', 'rz'].map((ax) => Number($(`ik-orient-${ax}`)?.value) || 0);
        studio.ikContact.target_orientation_xyzw = Q.quatFromEulerDegXYZ(r[0], r[1], r[2]);
      } else studio.ikContact.target_orientation_xyzw = null;
      evaluateAndRender(true);
    });
    ['rx', 'ry', 'rz'].forEach((ax) => {
      const el = $(`ik-orient-${ax}`); if (!el) return;
      el.addEventListener('input', () => {
        const r = ['rx', 'ry', 'rz'].map((a) => Number($(`ik-orient-${a}`)?.value) || 0);
        studio.ikContact.target_orientation_xyzw = Q.quatFromEulerDegXYZ(r[0], r[1], r[2]);
        const cb = $('ik-orientation-enabled'); if (cb) cb.checked = true;
        evaluateAndRender(true);
      });
    });
    const mr = $('ik-max-rot');
    if (mr) mr.addEventListener('input', (e) => { studio.ikContact.max_rotation_deg = Number(e.target.value); $('ik-max-rot-label').textContent = String(Math.round(studio.ikContact.max_rotation_deg)); evaluateAndRender(true); });
    const sfe = $('shield-facing-enabled');
    if (sfe) sfe.addEventListener('change', (e) => {
      if (e.target.checked) studio.shieldTarget.facing_target = ['x', 'y', 'z'].map((ax) => Number($(`shield-facing-${ax}`)?.value) || 0);
      else studio.shieldTarget.facing_target = null;
      evaluateAndRender(true);
    });
    ['x', 'y', 'z'].forEach((ax) => {
      const el = $(`shield-facing-${ax}`); if (!el) return;
      el.addEventListener('input', () => {
        studio.shieldTarget.facing_target = ['x', 'y', 'z'].map((a) => Number($(`shield-facing-${a}`)?.value) || 0);
        const cb = $('shield-facing-enabled'); if (cb) cb.checked = true;
        evaluateAndRender(true);
      });
    });
    const sm = $('shield-max-rot');
    if (sm) sm.addEventListener('input', (e) => { studio.shieldTarget.max_rotation_deg = Number(e.target.value); $('shield-max-rot-label').textContent = String(Math.round(studio.shieldTarget.max_rotation_deg)); evaluateAndRender(true); });
  }

  function bindUi() {
    $('studio-body-preset').addEventListener('change', async (e) => { await reloadBodyPreset(e.target.value); evaluateAndRender(true); });
    $('studio-play-btn').addEventListener('click', () => {
      if (studio.timelineTime >= studio.timeline.duration_s - 1e-6) studio.timelineTime = 0;
      studio.playing = true; resetFrameRateWindow(); requestStudioFrame();
      $('studio-play-btn').disabled = true;
    });
    $('studio-pause-btn').addEventListener('click', () => { studio.playing = false; $('studio-play-btn').disabled = false; });
    $('studio-reset-btn').addEventListener('click', () => { studio.playing = false; $('studio-play-btn').disabled = false; studio.timelineTime = 0; evaluateAndRender(true); });
    $('studio-loop').addEventListener('change', (e) => { studio.loop = e.target.checked; evaluateAndRender(true); });
    $('studio-speed').addEventListener('input', (e) => { studio.speed = Number(e.target.value); $('studio-speed-label').textContent = `${studio.speed.toFixed(2)}×`; });
    const famSel = $('loco-family');
    if (famSel) famSel.addEventListener('change', (e) => {
      applyDirectionalTemplate(e.target.value, studio.config.directional.mode);
      renderTimeline(); evaluateAndRender(true); syncInteractiveUi();
    });
    const modeSel = $('loco-mode');
    if (modeSel) modeSel.addEventListener('change', (e) => {
      applyDirectionalTemplate(studio.config.directional.family_id, e.target.value);
      renderTimeline(); evaluateAndRender(true); syncInteractiveUi();
    });
    const trans = $('direction-transition-ms');
    if (trans) trans.addEventListener('input', (e) => {
      if (!studio.config.directional) return;
      studio.config.directional.direction_transition_ms = clamp(Number(e.target.value) || 0, 0, 300);
      const lbl = $('direction-transition-ms-label'); if (lbl) lbl.textContent = `${Math.round(studio.config.directional.direction_transition_ms)} ms`;
      const it = $('interactive-transition-ms'); if (it && document.activeElement !== it) it.value = String(studio.config.directional.direction_transition_ms);
      const itl = $('interactive-transition-ms-label'); if (itl) itl.textContent = `${Math.round(studio.config.directional.direction_transition_ms)} ms`;
      evaluateAndRender(true);
    });
    const dirInput = $('movement-direction');
    if (dirInput) dirInput.addEventListener('input', (e) => {
      setMovementInput(Number(e.target.value), studio.movementSpeed ?? currentDirectionalSpeedDir().speed);
      evaluateAndRender(true);
    });
    const moveSpeed = $('movement-speed');
    if (moveSpeed) moveSpeed.addEventListener('input', (e) => {
      setMovementInput(studio.lastDirectionDeg, Number(e.target.value));
      evaluateAndRender(true);
    });
    const dial = $('movement-dial');
    if (dial) {
      const dialAngle = (ev) => {
        const rect = dial.getBoundingClientRect();
        const cx = rect.left + rect.width / 2, cy = rect.top + rect.height / 2;
        const dx = ev.clientX - cx, dy = ev.clientY - cy;
        return normalizeDeg(Math.atan2(dx, -dy) * 180 / Math.PI);
      };
      let dialDrag = false;
      const applyDial = (ev) => {
        const deg = dialAngle(ev);
        const speed = studio.movementSpeed ?? currentDirectionalSpeedDir().speed;
        setMovementInput(deg, speed);
        evaluateAndRender(true);
      };
      dial.addEventListener('pointerdown', (e) => { dialDrag = true; try { dial.setPointerCapture(e.pointerId); } catch (_) {} applyDial(e); e.preventDefault(); });
      dial.addEventListener('pointermove', (e) => { if (dialDrag) applyDial(e); });
      const endDial = (e) => { dialDrag = false; try { dial.releasePointerCapture(e.pointerId); } catch (_) {} };
      dial.addEventListener('pointerup', endDial);
      dial.addEventListener('pointercancel', endDial);
      dial.addEventListener('keydown', (e) => {
        const step = e.shiftKey ? 15 : 5;
        let d = studio.lastDirectionDeg;
        if (e.key === 'ArrowRight' || e.key === 'ArrowUp') d += step;
        else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') d -= step;
        else if (e.key === 'Home') d = 0;
        else return;
        e.preventDefault();
        setMovementInput(d, studio.movementSpeed ?? currentDirectionalSpeedDir().speed);
        evaluateAndRender(true);
      });
    }
    $('studio-timeline-range').addEventListener('input', (e) => setTimeline(Number(e.target.value), true));
    $('studio-scrub-back-btn').addEventListener('click', () => setTimeline(studio.timelineTime - 0.25, true));
    $('studio-scrub-fwd-btn').addEventListener('click', () => setTimeline(studio.timelineTime + 0.25, true));
    document.querySelectorAll('[data-trigger-event]').forEach((btn) => btn.addEventListener('click', () => triggerEventAtPlayhead(btn.dataset.triggerEvent)));
    document.querySelectorAll('[data-studio-view]').forEach((btn) => btn.addEventListener('click', () => {
      const v = studio.viewer; if (!v) return;
      const yaw = { front: 0, threeq: -0.58, side: Math.PI / 2, back: Math.PI }[btn.dataset.studioView] ?? 0;
      v.cam.yaw = yaw; v.cam.pitch = 0.08; v.cam.dist = 3.25; v.cam.target.set(0, 0.94, 0); updateCamera();
    }));
    $('studio-frame-btn').addEventListener('click', () => { const v = studio.viewer; if (!v) return; v.cam.dist = 3.25; v.cam.target.set(0, 0.94, 0); updateCamera(); });
    $('event-select').addEventListener('change', (e) => { studio.selectedEvent = e.target.value; renderMaskEditor(); renderEventCardSelection(); });
    const onEv = () => {
      const ev = selectedEvent(); if (!ev) return;
      ev.priority = parseInt($('event-priority').value, 10) || 0;
      ev.order = parseInt($('event-order').value, 10) || 0;
      ev.blend_mode = $('event-mode').value;
      ev.weight = Number($('event-weight').value);
      ev.blend_in_s = Math.max(0, Number($('event-blend-in').value) || 0);
      ev.blend_out_s = Math.max(0, Number($('event-blend-out').value) || 0);
      ev.allow_constraints = $('event-allow-constraints').checked;
      $('event-weight-label').textContent = ev.weight.toFixed(2);
      renderEventCards(); renderTimeline(); evaluateAndRender(true);
    };
    ['event-priority', 'event-order', 'event-mode', 'event-weight', 'event-blend-in', 'event-blend-out', 'event-allow-constraints'].forEach((id) => $(id).addEventListener('input', onEv));
    $('mask-filter').addEventListener('input', renderMaskEditor);
    $('mask-clear-btn').addEventListener('click', () => { const ev = selectedEvent(); if (!ev) return; ev.mask.fill(0); renderMaskEditor(); evaluateAndRender(true); });
    $('mask-upper-body-btn').addEventListener('click', () => {
      const ev = selectedEvent(); if (!ev) return;
      ev.mask.fill(0);
      studio.payload.joints.forEach((name, i) => {
        if (/Spine|Neck|Head|Shoulder|Arm|ForeArm|Hand/.test(name) && !/UpLeg|Leg$|Foot|Toe/.test(name)) ev.mask[i] = 1.0;
      });
      renderMaskEditor(); evaluateAndRender(true);
    });
    $('mask-arm-btn').addEventListener('click', () => {
      const ev = selectedEvent(); if (!ev) return;
      const side = ev.id === 'shield_guard' ? 'Left' : 'Right';
      studio.payload.joints.forEach((name, i) => { if (name.includes(side) && /Shoulder|Arm|ForeArm|Hand/.test(name)) ev.mask[i] = 1.0; });
      renderMaskEditor(); evaluateAndRender(true);
    });
    $('studio-joint-select').addEventListener('change', (e) => { studio.selectedJoint = e.target.value; studio.poseDirty = true; requestStudioFrame(); if (studio.lastEval) updateInspector(studio.lastEval); });
    $('studio-show-skeleton').addEventListener('change', (e) => { studio.skeletonVisible = e.target.checked; if (studio.viewer) studio.viewer.skel.visible = e.target.checked; evaluateAndRender(true); });
    $('studio-arms-clear').addEventListener('change', (e) => { studio.armsClear = e.target.checked; evaluateAndRender(true); });
    $('studio-show-shield').addEventListener('change', (e) => { studio.shieldVisible = e.target.checked; evaluateAndRender(true); });
    const showSword = $('studio-show-sword');
    if (showSword) showSword.addEventListener('change', (e) => { studio.swordVisible = e.target.checked; evaluateAndRender(true); });
    studio._resizeHandler = () => { studio.cameraDirty = true; studio.sceneDirty = true; resizeRenderer(); requestStudioFrame(); };
    window.addEventListener('resize', studio._resizeHandler);
  }
  function animate(now) {
    studio.rafPending = false; studio.rafId = 0; studio.frameRequested = false;
    if (studio.disposed) return;
    studio.inAnimate = true;
    studio.profile.rafTicks++;
    studio.profile.windowRaf++;
    studio.perfCounters.rafTicks++;
    updateFrameRateWindow(now);
    const tFrameStart = performance.now();
    const dt = Math.min(0.1, Math.max(0, (now - (studio.lastTick || now)) / 1000));
    studio.lastTick = now;
    const wasPlaying = studio.playing;
    const attackPrevTime = studio.timelineTime;
    let timelineAdvanceS = 0;
    if (studio.playing) {
      const dur = studio.timeline.duration_s;
      const step = dt * studio.speed;
      let t = studio.timelineTime + step;
      if (studio.loop) t = Q.timelineTime(t, dur, true);
      else if (t >= dur) { t = dur; studio.playing = false; $('studio-play-btn').disabled = false; }
      if (t !== studio.timelineTime) studio.poseDirty = true;
      timelineAdvanceS = step;
      studio.timelineTime = t;
    }
    if (wasPlaying && studio.attackActive && studio.attackDraft && studio.attackLedger && studio.timelineTime > attackPrevTime + 1e-12) {
      const fired = studio.attackLedger.advance(studio.attackDraft, attackPrevTime, studio.timelineTime);
      for (const ev of fired) {
        studio.attackEventLog.push({ ...ev, fired_at_attack_time_s: studio.timelineTime, sequence: studio.attackEventLog.length + 1 });
      }
    }
    if (studio.interactive?.active) {
      const prevW = Q.timelineTime(attackPrevTime, studio.timeline.duration_s, studio.loop);
      const newW = Q.timelineTime(studio.timelineTime, studio.timeline.duration_s, studio.loop);
      interactiveSyncEventsAtTime(prevW, newW, timelineAdvanceS);
    }
    if (studio.layers?.active && studio.bind) studio.layers.tick(dt);
    let evalMs = 0, overlayMs = 0, renderMs = 0, rendered = false, evaluated = false;
    if (studio.poseDirty && studio.bind && studio.payload) {
      if (studio.interactive?.active) studio.interactive._pendingTurnDt = timelineAdvanceS;
      else if (studio.actorFacing?.turn_style === 'smooth') studio._pendingTurnDt = timelineAdvanceS;
      const t0 = performance.now();
      evaluateAndRender(false);
      evalMs = performance.now() - t0; evaluated = true;
    }
    if (studio.viewer) {
      resizeRenderer();
      let labelsDirty = false;
      if (studio.overlayDirty) {
        const t0 = performance.now();
        updateCollisionOverlays(studio.lastEval);
        overlayMs = performance.now() - t0;
        studio.perfCounters.overlayUpdates++;
        studio.overlayDirty = false;
        labelsDirty = true;
      }
      if (studio.cameraDirty) {
        studio.cameraDirty = false; studio.sceneDirty = true; labelsDirty = true;
      }
      if (labelsDirty) updateGizmoLabels(studio.lastEval);
      if (studio.sceneDirty) {
        const t0 = performance.now();
        studio.viewer.renderer.render(studio.viewer.scene, studio.viewer.camera);
        renderMs = performance.now() - t0;
        studio.sceneDirty = false; rendered = true;
        studio.perfCounters.renders++;
        studio.profile.renderedFrames++;
        studio.profile.windowRender++;
      }
    }
    updateFrameRateWindow(performance.now());
    if (studio._frameTimingEnabled && (evaluated || overlayMs > 0 || rendered || studio.frameRequested)) {
      const totalMs = performance.now() - tFrameStart;
      const rec = { total_ms: totalMs, eval_ms: evalMs, solve_ms: studio._lastSolveMs || 0, upload_ms: studio._lastUploadMs || 0, ui_ms: studio._lastUiMs || 0, overlay_ms: overlayMs, render_ms: renderMs, evaluated, rendered, playing: !!studio.playing };
      const arr = studio._frameTiming;
      if (arr.length >= 900) arr.shift();
      arr.push(rec);
    }
    studio.inAnimate = false;
    const keepRunning = !studio.disposed && (studio.playing || studio.frameRequested || studio.poseDirty || studio.cameraDirty || studio.overlayDirty || studio.sceneDirty);
    // Something inside this frame may have asked for the next one already.
    if (keepRunning) requestStudioFrame();
  }

  // ---------- CA2 offline collision shape evaluation (mirrors collision.rs) ----------
  const COLLISION_EPS = 1e-9;
  const COLLISION_REFINE_ITERS = 14;
  const ATTACK_LOWER_BODY_JOINTS = ['las_motion_root', 'mixamorig:Hips', 'mixamorig:LeftUpLeg', 'mixamorig:RightUpLeg', 'mixamorig:LeftLeg', 'mixamorig:RightLeg', 'mixamorig:LeftFoot', 'mixamorig:RightFoot', 'mixamorig:LeftToeBase', 'mixamorig:RightToeBase'];
  function attackAllowsLocomotionJS(def) {
    return (def?.locomotion_policy || 'full_body_override') === 'upper_body_with_locomotion';
  }
  function attackMaskForPolicyJS(def, jointNames) {
    const allow = attackAllowsLocomotionJS(def);
    return jointNames.map((name) => name === 'las_motion_root' || (allow && ATTACK_LOWER_BODY_JOINTS.includes(name)) ? 0.0 : 1.0);
  }
  function attackPreviewEventJS(def, jointNames) {
    return {
      id: `attack_timeline_${def.attack_id}`, clip_id: def.source_clip_id, start_time: 0.0,
      priority: 65, order: 20, blend_mode: 'override', weight: 1.0, blend_in_s: 0.0, blend_out_s: 0.0,
      duration_s: def.markers[def.markers.length - 1].attack_time_s, looped: false, speed: 1.0,
      mask: attackMaskForPolicyJS(def, jointNames),
      interrupt_group: 'attack', interrupt_previous: false, interrupt_blend_s: 0.0,
      suspend_locomotion: !attackAllowsLocomotionJS(def), allow_constraints: false, retiming: attackRetimePoints(def),
    };
  }
  function ensureAttackEventJS(config, def, jointNames) {
    const expected = attackRetimePoints(def);
    const total = def.markers[def.markers.length - 1].attack_time_s;
    const has = (config.events || []).some((ev) => ev.clip_id === def.source_clip_id &&
      Math.abs(Number(ev.start_time || 0)) <= 1e-9 &&
      Math.abs(Number(ev.duration_s ?? total) - total) <= 1e-9 &&
      Array.isArray(ev.retiming) && ev.retiming.length === expected.length &&
      ev.retiming.every((r, i) => Math.abs(r.attack_time_s - expected[i].attack_time_s) < 1e-9 && Math.abs(r.source_time_s - expected[i].source_time_s) < 1e-9));
    if (has) return clone(config);
    const cfg = clone(config);
    cfg.events = cfg.events || [];
    cfg.events.push(attackPreviewEventJS(def, jointNames));
    return cfg;
  }
  function attackSweepSpecJS(def) {
    const points = attackRetimePoints(def);
    const mapWindow = (w) => ({
      id: w.id, attack_start_s: Q.sourceToRetime(points, w.source_start_s), attack_end_s: Q.sourceToRetime(points, w.source_end_s),
      source_start_s: w.source_start_s, source_end_s: w.source_end_s,
    });
    const activeWindows = (def.active_windows || []).map(mapWindow);
    const shapes = (def.collision_shapes || []).filter((sh) => sh.enabled !== false && sh.role === 'attack_volume').map((sh) => ({
      id: sh.id, shape_type: sh.shape_type, dimensions_m: (sh.dimensions_m || [0, 0, 0]).slice(),
      event_mode: sh.event_mode || 'swept', one_shot: sh.one_shot !== false,
      instant_attack_time_s: sh.instant_source_time_s != null ? Q.sourceToRetime(points, sh.instant_source_time_s) : null,
      source_windows: (sh.source_windows || []).map(mapWindow),
    }));
    const srcClip = studio.payload?.clips?.[def.source_clip_id];
    const keyframes = (srcClip?.frames || []).map((f) => Number(f.time));
    return { attack_id: def.attack_id, active_windows: activeWindows, shapes, retime_points: points, source_keyframe_times_s: keyframes };
  }
  function collisionWindowContainsHalfOpenJS(start, end, t) { return t >= start - COLLISION_EPS && t < end - COLLISION_EPS; }
  function collisionShapeContactEligibleJS(shape, activeWindows, t) {
    if (!activeWindows.some((w) => collisionWindowContainsHalfOpenJS(w.attack_start_s, w.attack_end_s, t))) return false;
    if (!shape.source_windows.length) return true;
    return shape.source_windows.some((w) => collisionWindowContainsHalfOpenJS(w.attack_start_s, w.attack_end_s, t));
  }
  function collisionShapeQueryEligibleForWindowJS(shape, window, t) {
    if (t < window.attack_start_s - COLLISION_EPS || t > window.attack_end_s + COLLISION_EPS) return false;
    if (!shape.source_windows.length) return true;
    return shape.source_windows.some((w) => t >= w.attack_start_s - COLLISION_EPS && t <= w.attack_end_s + COLLISION_EPS);
  }
  function collisionTimeKeyJS(t) { return Math.round(t * 1e9); }
  function collisionWorldShapeFromJS(shapeType, dims, position, orientation) {
    return { id: '', shape_type: shapeType, transform: { position: position.slice(), orientation_xyzw: orientation.slice() }, dimensions_m: dims.slice() };
  }
  function denseReferenceAccuracyJS(base) {
    return {
      sample_spacing_m: Math.max(1e-5, base.sample_spacing_m / 8),
      max_rotation_per_step_deg: Math.max(0.05, base.max_rotation_per_step_deg / 4),
      max_substeps: Math.min(4096, Math.max(1024, base.max_substeps * 8)),
      max_time_step_s: Math.max(0.001, (Number(base.max_time_step_s) || 0.05) / 8),
    };
  }
  function solveCollisionCoreJS(spec, targetCfg, sampler, accuracy, options, canceled, uniformTimeStepS = null) {
    const tStart = performance.now();
    const maxTimeStep = Number(accuracy.max_time_step_s ?? 0.05);
    if (canceled) {
      return {
        attack_id: spec.attack_id, instance_id: options.instanceId || 'attack_instance_preview',
        canceled: true, collision_eligible: false, active_window_semantics: ACTIVE_WINDOW_SEMANTICS,
        target_mannequin_id: targetCfg.id, contacts: [], miss: true, ledger_keys: [],
        duplicate_contacts_suppressed: 0, previously_hit_suppressed: 0, samples_evaluated: 0, queries: 0,
        refinement_samples: 0, substeps_evaluated: 0, max_substeps: accuracy.max_substeps,
        subdivision_budget_exhausted: false, budget_exhausted_windows: [], windows: [], instant_shapes: [],
        sweep_samples: [], sweep_paths: [], solve_ms: performance.now() - tStart,
        sampling_independent_of_render_fps: true, presentation_fps_ignored: options.renderFps ?? null, reference: null,
        result_status: 'canceled', uncertain: false, incomplete: false, warnings: [],
      };
    }
    const solver = {
      cache: new Map(), samples_evaluated: 0, queries: 0, refinement_samples: 0,
      candidates: [], contacts: [], ledger_keys: [],
      duplicate_contacts_suppressed: 0, previously_hit_suppressed: 0, hit_targets: new Set(),
      already_hit_keys: new Set(options.alreadyHitKeys || []), instance_id: options.instanceId || 'attack_instance_preview',
      sweep_samples: [], windows: [], instant_shapes: [], budget_exhausted: false,
      budget_exhausted_windows: [], substeps_evaluated: 0, uniform_time_step_s: uniformTimeStepS,
    };
    const timeSource = (t) => spec.retime_points.length >= 2 ? Q.retimeToSource(spec.retime_points, t) : t;
    const targetKey = (targetId) => `${solver.instance_id}|${targetId}`;
    function sampleCached(t) {
      const key = collisionTimeKeyJS(t);
      if (solver.cache.has(key)) {
        const f = solver.cache.get(key);
        return { attack_time_s: f.attack_time_s, shapes: f.shapes.map((x) => ({ id: x.id, position: x.position.slice(), orientation_xyzw: x.orientation_xyzw.slice() })) };
      }
      const shapes = sampler(t).map((x) => ({ id: x.id, position: x.position.slice(), orientation_xyzw: x.orientation_xyzw.slice() }));
      solver.samples_evaluated++;
      const frame = { attack_time_s: t, shapes };
      solver.cache.set(key, frame);
      return { attack_time_s: t, shapes: shapes.map((x) => ({ id: x.id, position: x.position.slice(), orientation_xyzw: x.orientation_xyzw.slice() })) };
    }
    function frameShape(frame, id) { return frame.shapes.find((x) => x.id === id) || null; }
    function targetShapesAt(t) { return Q.targetMannequinShapes(targetCfg, t); }
    function frameMotion(t0, a, t1, b) {
      let translation = 0, rotation = 0;
      const targetsA = targetShapesAt(t0), targetsB = targetShapesAt(t1);
      for (const shape of spec.shapes) {
        if (shape.event_mode !== 'swept') continue;
        const sa = frameShape(a, shape.id), sb = frameShape(b, shape.id);
        if (!sa || !sb) continue;
        const m = Q.collisionMotionBetween(shape.shape_type, shape.dimensions_m,
          { position: sa.position, orientation_xyzw: sa.orientation_xyzw },
          { position: sb.position, orientation_xyzw: sb.orientation_xyzw });
        translation = Math.max(translation, m.translation_m);
        rotation = Math.max(rotation, m.rotation_deg);
        for (const ta of targetsA) {
          const tb = targetsB.find((x) => x.id === ta.id); if (!tb) continue;
          const ra = [sa.position[0] - ta.position[0], sa.position[1] - ta.position[1], sa.position[2] - ta.position[2]];
          const rb = [sb.position[0] - tb.position[0], sb.position[1] - tb.position[1], sb.position[2] - tb.position[2]];
          translation = Math.max(translation, Math.hypot(rb[0] - ra[0], rb[1] - ra[1], rb[2] - ra[2]));
          const tm = Q.collisionMotionBetween(ta.shape_type, ta.dimensions_m,
            { position: ta.position, orientation_xyzw: ta.orientation_xyzw },
            { position: tb.position, orientation_xyzw: tb.orientation_xyzw });
          rotation = Math.max(rotation, tm.rotation_deg);
        }
      }
      return { translation_m: translation, rotation_deg: rotation };
    }
    function pushSeed(list, t, start, end) {
      if (Number.isFinite(t) && t >= start - COLLISION_EPS && t <= end + COLLISION_EPS) list.push(clamp(t, start, end));
    }
    function windowSeedTimes(window) {
      const start = window.attack_start_s, end = window.attack_end_s, out = [];
      pushSeed(out, start, start, end); pushSeed(out, end, start, end);
      for (const pt of (spec.retime_points || [])) pushSeed(out, pt.attack_time_s, start, end);
      for (const st of (spec.source_keyframe_times_s || [])) {
        const at = (spec.retime_points || []).length >= 2 ? Q.sourceToRetime(spec.retime_points, st) : st;
        pushSeed(out, at, start, end);
      }
      for (const shape of spec.shapes) for (const w of (shape.source_windows || [])) {
        pushSeed(out, w.attack_start_s, start, end); pushSeed(out, w.attack_end_s, start, end);
      }
      out.sort((a, b) => a - b);
      const uniq = [];
      for (const t of out) if (!uniq.length || Math.abs(t - uniq[uniq.length - 1]) > COLLISION_EPS) uniq.push(t);
      return uniq;
    }
    function overlapAt(shape, targetShape, frame) {
      const resolved = frameShape(frame, shape.id);
      if (!resolved) return null;
      solver.queries++;
      const a = collisionWorldShapeFromJS(shape.shape_type, shape.dimensions_m, resolved.position, resolved.orientation_xyzw);
      const b = collisionWorldShapeFromJS(targetShape.shape_type, targetShape.dimensions_m, targetShape.position, targetShape.orientation_xyzw);
      return Q.collisionShapesIntersect(a, b);
    }
    function refineContact(shape, targetShapeId, loT, hiT, initialGeom) {
      let lo = loT, hi = hiT, bestGeom = initialGeom;
      for (let it = 0; it < COLLISION_REFINE_ITERS; it++) {
        const mid = (lo + hi) * 0.5;
        const before = solver.samples_evaluated;
        const frame = sampleCached(mid);
        if (solver.samples_evaluated > before) solver.refinement_samples++;
        const targetMid = targetShapesAt(mid).find((x) => x.id === targetShapeId);
        if (!targetMid) { lo = mid; continue; }
        const g = overlapAt(shape, targetMid, frame);
        if (g) { hi = mid; bestGeom = g; } else lo = mid;
      }
      return { contact_time_s: hi, geometry: bestGeom };
    }
    function subdivide(t0, f0, t1, f1, depth, intervalsUsed, windowTimes, windowExhausted) {
      const motion = frameMotion(t0, f0, t1, f1);
      const needs = motion.translation_m > accuracy.sample_spacing_m + COLLISION_EPS
        || motion.rotation_deg > accuracy.max_rotation_per_step_deg + COLLISION_EPS
        || (t1 - t0) > maxTimeStep + COLLISION_EPS;
      if (!needs) return;
      if (intervalsUsed.count < Math.max(1, accuracy.max_substeps) && depth < 64) {
        const tm = (t0 + t1) * 0.5;
        const fm = sampleCached(tm);
        intervalsUsed.count++;
        windowTimes.set(collisionTimeKeyJS(tm), tm);
        subdivide(t0, f0, tm, fm, depth + 1, intervalsUsed, windowTimes, windowExhausted);
        subdivide(tm, fm, t1, f1, depth + 1, intervalsUsed, windowTimes, windowExhausted);
      } else windowExhausted.value = true;
    }
    function recordSweptCandidate(shape, targetShape, attackTime, windowId, geom) {
      const outcome = targetShape.role === 'block_volume' ? 'blocked' : 'hit';
      solver.candidates.push({
        shape_id: shape.id, target_id: targetCfg.id, target_shape_id: targetShape.id,
        target_role: targetShape.role, outcome, event_mode: 'swept', one_shot: false,
        attack_time_s: attackTime, window_id: windowId, geometry: geom,
        duplicate_count: 0, instant_shape_index: null,
      });
    }
    function evaluateWindow(window) {
      const wq0 = solver.queries, ws0 = solver.samples_evaluated;
      const hasSwept = spec.shapes.some((s) => s.event_mode === 'swept');
      if (!hasSwept) {
        solver.windows.push({ id: window.id, attack_start_s: window.attack_start_s, attack_end_s: window.attack_end_s, samples: 0, queries: 0, contacts: 0, budget_exhausted: false });
        return;
      }
      const seeds = windowSeedTimes(window);
      const windowTimes = new Map();
      for (const t of seeds) windowTimes.set(collisionTimeKeyJS(t), t);
      const windowExhausted = { value: false };
      if (solver.uniform_time_step_s != null) {
        const dt = Math.max(1e-6, solver.uniform_time_step_s);
        let totalIntervals = 0;
        for (let i = 0; i + 1 < seeds.length; i++) {
          const a = seeds[i], b = seeds[i + 1];
          if (b - a <= COLLISION_EPS) continue;
          const n = Math.max(1, Math.ceil((b - a) / dt));
          totalIntervals += n;
          for (let k = 1; k < n; k++) {
            const t = a + (b - a) * k / n;
            windowTimes.set(collisionTimeKeyJS(t), t);
          }
        }
        if (totalIntervals > accuracy.max_substeps) windowExhausted.value = true;
      } else {
        const intervalsUsed = { count: 0 };
        for (let i = 0; i + 1 < seeds.length; i++) {
          const a = seeds[i], b = seeds[i + 1];
          if (b - a <= COLLISION_EPS) continue;
          const fa = sampleCached(a), fb = sampleCached(b);
          subdivide(a, fa, b, fb, 0, intervalsUsed, windowTimes, windowExhausted);
        }
      }
      const times = Array.from(windowTimes.values()).sort((a, b) => a - b);
      solver.substeps_evaluated += Math.max(0, times.length - 1);
      if (windowExhausted.value) {
        solver.budget_exhausted = true;
        if (!solver.budget_exhausted_windows.includes(window.id)) solver.budget_exhausted_windows.push(window.id);
      }
      for (const t of times) {
        const frame = sampleCached(t);
        for (const shape of spec.shapes) {
          if (shape.event_mode !== 'swept' || !collisionShapeQueryEligibleForWindowJS(shape, window, t)) continue;
          const resolved = frameShape(frame, shape.id); if (!resolved) continue;
          const cs = collisionWorldShapeFromJS(shape.shape_type, shape.dimensions_m, resolved.position, resolved.orientation_xyzw);
          const pts = Q.collisionShapeSegmentEndpoints(cs);
          solver.sweep_samples.push({
            shape_id: shape.id, window_id: window.id, attack_time_s: t, source_time_s: timeSource(t),
            position: resolved.position.slice(), orientation_xyzw: resolved.orientation_xyzw.slice(),
            segment_start: pts[0].slice(), segment_end: pts[1].slice(),
          });
        }
      }
      const seenPairs = new Set();
      let prevSampleT = window.attack_start_s;
      for (let i = 0; i < times.length; i++) {
        const t = times[i];
        const frame = sampleCached(t);
        const targetShapes = targetShapesAt(t);
        const overlaps = [];
        for (let si = 0; si < spec.shapes.length; si++) {
          const shape = spec.shapes[si];
          if (shape.event_mode !== 'swept' || !collisionShapeQueryEligibleForWindowJS(shape, window, t)) continue;
          for (let ti = 0; ti < targetShapes.length; ti++) {
            const geom = overlapAt(shape, targetShapes[ti], frame);
            if (geom) overlaps.push({ si, ti, geom });
          }
        }
        if (!overlaps.length) { prevSampleT = t; continue; }
        for (const cand of overlaps) {
          const shape = spec.shapes[cand.si], ts = targetShapes[cand.ti];
          const pairKey = `${shape.id}|${ts.id}`;
          if (seenPairs.has(pairKey)) { solver.duplicate_contacts_suppressed++; continue; }
          seenPairs.add(pairKey);
          const r = (t <= window.attack_start_s + COLLISION_EPS || i === 0)
            ? { contact_time_s: t, geometry: cand.geom }
            : refineContact(shape, ts.id, prevSampleT, t, cand.geom);
          if (collisionShapeContactEligibleJS(shape, spec.active_windows, r.contact_time_s) &&
              collisionWindowContainsHalfOpenJS(window.attack_start_s, window.attack_end_s, r.contact_time_s)) {
            recordSweptCandidate(shape, ts, r.contact_time_s, window.id, r.geometry);
          }
        }
        prevSampleT = t;
      }
      solver.windows.push({
        id: window.id, attack_start_s: window.attack_start_s, attack_end_s: window.attack_end_s,
        samples: solver.samples_evaluated - ws0, queries: solver.queries - wq0,
        contacts: 0, budget_exhausted: windowExhausted.value,
      });
    }
    function evaluateInstantShapes() {
      const shapes = spec.shapes.filter((s) => s.event_mode === 'instant');
      for (const shape of shapes) {
        const t = shape.instant_attack_time_s;
        if (t == null) {
          solver.instant_shapes.push({ shape_id: shape.id, instant_attack_time_s: null, eligible: false, status: 'missing_instant_time', overlaps: 0 });
          continue;
        }
        const defOk = spec.active_windows.some((w) => collisionWindowContainsHalfOpenJS(w.attack_start_s, w.attack_end_s, t));
        const shapeOk = !shape.source_windows.length || shape.source_windows.some((w) => collisionWindowContainsHalfOpenJS(w.attack_start_s, w.attack_end_s, t));
        if (!(defOk && shapeOk)) {
          solver.instant_shapes.push({ shape_id: shape.id, instant_attack_time_s: t, eligible: false, status: 'outside_active_window', overlaps: 0 });
          continue;
        }
        const frame = sampleCached(t);
        const targetShapes = targetShapesAt(t);
        let overlaps = 0; const candidates = [];
        for (let ti = 0; ti < targetShapes.length; ti++) {
          const geom = overlapAt(shape, targetShapes[ti], frame);
          if (geom) { overlaps++; candidates.push({ ti, geom }); }
        }
        const idx = solver.instant_shapes.length;
        if (!candidates.length) {
          solver.instant_shapes.push({ shape_id: shape.id, instant_attack_time_s: t, eligible: true, status: 'miss', overlaps });
          continue;
        }
        candidates.sort((a, b) => {
          const ra = targetShapes[a.ti].role === 'block_volume' ? 0 : 1;
          const rb = targetShapes[b.ti].role === 'block_volume' ? 0 : 1;
          if (ra !== rb) return ra - rb;
          const ta = targetShapes[a.ti].id, tb = targetShapes[b.ti].id;
          return ta < tb ? -1 : ta > tb ? 1 : 0;
        });
        const chosen = candidates[0];
        const targetShape = targetShapes[chosen.ti];
        const outcome = targetShape.role === 'block_volume' ? 'blocked' : 'hit';
        solver.candidates.push({
          shape_id: shape.id, target_id: targetCfg.id, target_shape_id: targetShape.id,
          target_role: targetShape.role, outcome, event_mode: 'instant', one_shot: shape.one_shot,
          attack_time_s: t, window_id: 'instant', geometry: chosen.geom,
          duplicate_count: candidates.length - 1, instant_shape_index: idx,
        });
        solver.instant_shapes.push({ shape_id: shape.id, instant_attack_time_s: t, eligible: true, status: 'pending_resolution', overlaps });
      }
    }
    function resolveCandidates() {
      const cands = solver.candidates.slice().sort((a, b) => {
        if (a.attack_time_s !== b.attack_time_s) return a.attack_time_s - b.attack_time_s;
        const ra = a.target_role === 'block_volume' ? 0 : 1;
        const rb = b.target_role === 'block_volume' ? 0 : 1;
        if (ra !== rb) return ra - rb;
        if (a.shape_id !== b.shape_id) return a.shape_id < b.shape_id ? -1 : 1;
        if (a.target_shape_id !== b.target_shape_id) return a.target_shape_id < b.target_shape_id ? -1 : 1;
        if (a.event_mode !== b.event_mode) return a.event_mode < b.event_mode ? -1 : 1;
        return a.window_id < b.window_id ? -1 : a.window_id > b.window_id ? 1 : 0;
      });
      for (const cand of cands) {
        const tkey = targetKey(cand.target_id);
        if (solver.already_hit_keys.has(tkey) || solver.hit_targets.has(tkey)) {
          if (!solver.hit_targets.has(tkey)) {
            solver.previously_hit_suppressed += 1;
            solver.hit_targets.add(tkey);
          } else {
            solver.duplicate_contacts_suppressed += 1 + cand.duplicate_count;
          }
          if (cand.instant_shape_index != null) solver.instant_shapes[cand.instant_shape_index].status = 'already_hit';
          continue;
        }
        solver.contacts.push({
          contact_key: tkey, shape_id: cand.shape_id, target_id: cand.target_id, target_shape_id: cand.target_shape_id,
          target_role: cand.target_role, outcome: cand.outcome, event_mode: cand.event_mode, one_shot: cand.one_shot,
          attack_time_s: cand.attack_time_s, source_time_s: timeSource(cand.attack_time_s), window_id: cand.window_id,
          position: cand.geometry.point.slice(), normal: cand.geometry.normal.slice(), penetration_m: cand.geometry.penetration_m,
        });
        solver.ledger_keys.push(tkey);
        solver.hit_targets.add(tkey);
        solver.duplicate_contacts_suppressed += cand.duplicate_count;
        if (cand.instant_shape_index != null) solver.instant_shapes[cand.instant_shape_index].status = 'contact';
      }
      for (const entry of solver.instant_shapes) if (entry.status === 'pending_resolution') entry.status = 'already_hit';
      const counts = new Map();
      for (const c of solver.contacts) counts.set(c.window_id, (counts.get(c.window_id) || 0) + 1);
      for (const w of solver.windows) w.contacts = counts.get(w.id) || 0;
    }
    function buildPaths() {
      const groups = new Map();
      for (const sm of solver.sweep_samples) {
        const key = `${sm.shape_id}\u0000${sm.window_id}`;
        if (!groups.has(key)) groups.set(key, { shape_id: sm.shape_id, window_id: sm.window_id, base_points: [], tip_points: [] });
        const g = groups.get(key); g.base_points.push(sm.segment_start.slice()); g.tip_points.push(sm.segment_end.slice());
      }
      return Array.from(groups.values()).sort((a, b) => {
        if (a.shape_id !== b.shape_id) return a.shape_id < b.shape_id ? -1 : 1;
        return a.window_id < b.window_id ? -1 : a.window_id > b.window_id ? 1 : 0;
      });
    }
    for (const window of spec.active_windows) evaluateWindow(window);
    evaluateInstantShapes();
    resolveCandidates();
    const sweepPaths = buildPaths();
    const warnings = solver.budget_exhausted_windows.map((w) => `subdivision_budget_exhausted:${w}`);
    const status = solver.budget_exhausted ? 'uncertain_incomplete' : 'complete';
    return {
      attack_id: spec.attack_id, instance_id: solver.instance_id, canceled: false,
      collision_eligible: spec.active_windows.length > 0, active_window_semantics: ACTIVE_WINDOW_SEMANTICS,
      target_mannequin_id: targetCfg.id, contacts: solver.contacts, miss: solver.contacts.length === 0,
      ledger_keys: solver.ledger_keys, duplicate_contacts_suppressed: solver.duplicate_contacts_suppressed,
      previously_hit_suppressed: solver.previously_hit_suppressed, samples_evaluated: solver.samples_evaluated,
      queries: solver.queries, refinement_samples: solver.refinement_samples,
      substeps_evaluated: solver.substeps_evaluated, max_substeps: accuracy.max_substeps,
      subdivision_budget_exhausted: solver.budget_exhausted, budget_exhausted_windows: solver.budget_exhausted_windows,
      windows: solver.windows, instant_shapes: solver.instant_shapes, sweep_samples: solver.sweep_samples,
      sweep_paths: sweepPaths, solve_ms: performance.now() - tStart,
      sampling_independent_of_render_fps: true, presentation_fps_ignored: options.renderFps ?? null, reference: null,
      result_status: status, uncertain: solver.budget_exhausted, incomplete: solver.budget_exhausted, warnings,
    };
  }
  function evaluateCollisionOfflineJS(def, targetCfg, accuracy, options = {}) {
    if (!targetCfg || !(targetCfg.height_scale >= 0.25 && targetCfg.height_scale <= 3) || !(targetCfg.width_scale >= 0.25 && targetCfg.width_scale <= 3) ||
      !(targetCfg.crouch >= 0 && targetCfg.crouch <= 1) || !(targetCfg.height_scale > 0)) throw new Error('target mannequin config invalid');
    const maxTimeStep = Number(accuracy?.max_time_step_s ?? 0.05);
    if (!(accuracy && accuracy.sample_spacing_m > 0 && accuracy.max_rotation_per_step_deg > 0 && accuracy.max_substeps > 0 && maxTimeStep > 0)) throw new Error('sweep accuracy parameters must be positive finite');
    const normAccuracy = { sample_spacing_m: Number(accuracy.sample_spacing_m), max_rotation_per_step_deg: Number(accuracy.max_rotation_per_step_deg), max_substeps: Number(accuracy.max_substeps), max_time_step_s: maxTimeStep };
    const jointNames = studio.payload.joints;
    const config = ensureAttackEventJS(options.config || studio.config, def, jointNames);
    const extras = {
      authoredClips: options.authoredClips || studio.authoredClips || studio.payload.authored_clips,
      contactCorrection: options.contactCorrection || studio.contactCorrection || studio.payload.contact_correction,
      equipment: options.equipment || studio.equipment || studio.payload.equipment,
      equipmentOverride: options.equipmentOverride || null,
      attack: def,
      attackCanceled: !!options.canceled,
      actorFacing: options.actorFacing !== undefined ? options.actorFacing : (studio.actorFacing || null),
    };
    const attOverride = options.attentionOverride !== undefined ? options.attentionOverride : studio.attention;
    const ikOverride = options.ikOverride !== undefined ? options.ikOverride : studio.ikContact;
    const shieldOverride = options.shieldOverride !== undefined ? options.shieldOverride : studio.shieldTarget;
    const sampler = (attackTimeS) => {
      const ev = solveLocal(attackTimeS, config, attOverride, ikOverride, shieldOverride, extras, true);
      if (!ev.attack) throw new Error('attack evaluation missing during collision sampling');
      const out = [];
      for (const sh of ev.attack.collision_shapes || []) {
        if (!sh.enabled || sh.role !== 'attack_volume') continue;
        if (!sh.world_position || !sh.world_orientation_xyzw) throw new Error(`collision shape '${sh.id}' missing world transform during sampling`);
        out.push({ id: sh.id, position: sh.world_position.slice(), orientation_xyzw: sh.world_orientation_xyzw.slice() });
      }
      return out;
    };
    const spec = attackSweepSpecJS(def);
    const opts = {
      instanceId: options.instanceId || 'attack_instance_preview',
      alreadyHitKeys: options.alreadyHitKeys || [],
      canceled: !!options.canceled,
      compareReference: !!options.compareReference,
      renderFps: options.renderFps ?? null,
    };
    const primary = solveCollisionCoreJS(spec, targetCfg, sampler, normAccuracy, opts, opts.canceled, null);
    if (opts.compareReference && !opts.canceled) {
      const refAccuracy = denseReferenceAccuracyJS(normAccuracy);
      const refOpts = { ...opts, alreadyHitKeys: [], compareReference: false };
      const reference = solveCollisionCoreJS(spec, targetCfg, sampler, refAccuracy, refOpts, false, refAccuracy.max_time_step_s);
      const presenceMatch = primary.contacts.length === reference.contacts.length;
      let outcomeMatch = presenceMatch, maxTimeDelta = 0, maxPosDelta = 0;
      if (presenceMatch) {
        const cmp = (a, b) => {
          if (a.shape_id !== b.shape_id) return a.shape_id < b.shape_id ? -1 : 1;
          if (a.target_shape_id !== b.target_shape_id) return a.target_shape_id < b.target_shape_id ? -1 : 1;
          return a.outcome < b.outcome ? -1 : a.outcome > b.outcome ? 1 : 0;
        };
        const pc = primary.contacts.slice().sort(cmp), rc = reference.contacts.slice().sort(cmp);
        for (let i = 0; i < pc.length; i++) {
          const a = pc[i], b = rc[i];
          if (a.shape_id !== b.shape_id || a.target_shape_id !== b.target_shape_id || a.outcome !== b.outcome) outcomeMatch = false;
          maxTimeDelta = Math.max(maxTimeDelta, Math.abs(a.attack_time_s - b.attack_time_s));
          for (let k = 0; k < 3; k++) maxPosDelta = Math.max(maxPosDelta, Math.abs(a.position[k] - b.position[k]));
        }
      }
      primary.reference = {
        accuracy: refAccuracy, contacts: reference.contacts.length, samples_evaluated: reference.samples_evaluated,
        queries: reference.queries, subdivision_budget_exhausted: reference.subdivision_budget_exhausted,
        solve_ms: reference.solve_ms, contact_presence_match: presenceMatch, outcome_match: outcomeMatch,
        max_contact_time_delta_s: maxTimeDelta, max_contact_position_delta_m: maxPosDelta,
        agreement: presenceMatch && outcomeMatch && maxTimeDelta <= 0.02 && maxPosDelta <= 0.02 &&
          !primary.subdivision_budget_exhausted && !primary.incomplete &&
          !reference.subdivision_budget_exhausted && !reference.incomplete,
      };
    }
    return primary;
  }

  function updateGizmoLabels(result = studio.lastEval) {
    const v = studio.viewer; if (!v) return;
    v.camera.updateMatrixWorld();
    const w = v.width || 1, h = v.height || 1;
    const tmp = studio._gizmoVec || (studio._gizmoVec = new THREE.Vector3());
    const setLabel = (id, obj, visible, text = null) => {
      const el = $(id); if (!el) return;
      if (!obj || !obj.visible || !visible) { if (!el.hidden) el.hidden = true; return; }
      tmp.setFromMatrixPosition(obj.matrixWorld).project(v.camera);
      if (!Number.isFinite(tmp.x) || !Number.isFinite(tmp.y) || tmp.z < -1 || tmp.z > 1 || Math.abs(tmp.x) > 1.2 || Math.abs(tmp.y) > 1.2) {
        if (!el.hidden) el.hidden = true; return;
      }
      const x = Math.round((tmp.x * 0.5 + 0.5) * w);
      const y = Math.round((-tmp.y * 0.5 + 0.5) * h);
      const lx = `${x}px`, ty = `${y}px`;
      if (el.style.left !== lx) el.style.left = lx;
      if (el.style.top !== ty) el.style.top = ty;
      if (text && el.__lastText !== text) { el.textContent = text; el.__lastText = text; }
      if (el.hidden) el.hidden = false;
    };
    const targetVisible = !!(studio.attention?.enabled && result?.attention?.target_position);
    setLabel('gizmo-label-gaze', v.targetGizmo, targetVisible, 'Gaze target · DRAG');
    const shieldVisible = !!v.shieldTargetGizmo?.visible;
    setLabel('gizmo-label-shield', v.shieldTargetGizmo, shieldVisible, studio.authoringActive ? 'Shield IK target · DRAG' : 'Shield target · DRAG');
    setLabel('gizmo-label-wrist', v.wristGizmo, !!v.wristGizmo?.visible, studio.authoringActive ? 'Wrist target · DRAG' : 'Weapon target · DRAG');
    const boneName = (studio.selectedJoint || '').split(':').pop();
    setLabel('gizmo-label-joint', v.jointMarker, !!v.jointMarker?.visible, `Selected bone: ${boneName} · INFO (ring)`);
    let swordEl = null;
    if (v.sword && v.sword.visible && result?.equipment?.sword?.tip) {
      const p = viewerPos(...result.equipment.sword.tip);
      const m = studio._gizmoSwordMatrix || (studio._gizmoSwordMatrix = new THREE.Matrix4());
      m.makeTranslation(p[0], p[1], p[2]);
      swordEl = { visible: true, matrixWorld: m };
    }
    setLabel('gizmo-label-sword', swordEl, !!swordEl, 'Sword proxy · INFO');
    const af = result?.actor_facing || null;
    setLabel('gizmo-label-actor-facing', v.actorFacingAnchor, !!v.actorFacingAnchor?.visible,
      af ? `Actor facing ${Number(af.yaw_deg).toFixed(1)}° · ${af.mode}` : 'Actor facing · INFO');
    const mvr = af?.movement_world_velocity || [0, 0];
    const mspd = Math.hypot(mvr[0], mvr[1]);
    setLabel('gizmo-label-movement', v.movementAnchor, !!v.movementAnchor?.visible,
      mspd > 1e-6 ? `World movement ${Number(af.movement_world_direction_deg).toFixed(1)}° · ${mspd.toFixed(2)} m/s` : 'World movement · INFO');
    setLabel('gizmo-label-gaze-direction', v.gazeDirectionAnchor, !!v.gazeDirectionAnchor?.visible, 'Gaze ray (head → target)');
  }

  // ---------- Manual animation authoring, equipment & contact UI ----------
  function quatToEulerDegXYZ(q) {
    const e = new THREE.Euler().setFromQuaternion(new THREE.Quaternion(q[0], q[1], q[2], q[3]), 'XYZ');
    return [THREE.MathUtils.radToDeg(e.x), THREE.MathUtils.radToDeg(e.y), THREE.MathUtils.radToDeg(e.z)];
  }
  function authoredJointCount() { return studio.payload?.joints?.length || 0; }
  function draftToPoseClip(draft) {
    const n = authoredJointCount();
    const frames = (draft.keyframes || []).map((k) => ({
      time: Number(k.time_s),
      rotations: k.rotations.map((q) => q.slice()),
      translations: (k.translations && k.translations.length === n) ? k.translations.map((t) => t.slice()) : Array.from({ length: n }, () => [0, 0, 0]),
      interpolation: k.interpolation || 'linear',
    }));
    return { clip_id: draft.clip_id, duration_s: Number(draft.duration_s), joint_count: n, frames };
  }
  function authoredDraftMaxFrame(draft = studio.authoringDraft) {
    if (!draft) return 0;
    const last = draft.keyframes[draft.keyframes.length - 1];
    return Math.max(last ? last.frame : 0, Math.round(draft.duration_s * draft.fps));
  }
  function currentAuthoringFrame() {
    const draft = studio.authoringDraft; if (!draft) return 0;
    return clamp(Math.round(studio.timelineTime * draft.fps), 0, authoredDraftMaxFrame(draft));
  }
  function keyframeAtFrame(frame, draft = studio.authoringDraft, create = false, record = false) {
    if (!draft) return null;
    let k = draft.keyframes.find((x) => x.frame === frame);
    if (k || !create) return k || null;
    if (record) authoringRecordHistory();
    const n = authoredJointCount();
    const time = frame / draft.fps;
    const sampled = Q.sampleClip(draftToPoseClip(draft), time, false);
    const near = draft.keyframes.reduce((best, cur) => Math.abs(cur.frame - frame) < Math.abs(best.frame - frame) ? cur : best, draft.keyframes[0]);
    const targets = {};
    for (const name of ['right_hand', 'left_shield']) {
      const sampledTarget = sampleAuthoredTargetJS(draft, name, time);
      const base = near?.targets?.[name];
      if (sampledTarget) targets[name] = sampledTarget;
      else if (base) targets[name] = clone(base);
      else targets[name] = { enabled: false, weight: 1, position: [0, 0, 0], orientation_xyzw: null, facing_target: null, max_rotation_deg: 90 };
    }
    k = {
      frame, time_s: time, label: `key ${frame}`, interpolation: draft.default_interpolation || 'smoothstep',
      rotations: sampled.rotations.map((q) => q.slice()),
      translations: sampled.translations.map((t) => t.slice()),
      targets, contacts: clone(near?.contacts || { left: { planted: false }, right: { planted: false } }),
    };
    draft.keyframes.push(k);
    draft.keyframes.sort((a, b) => a.frame - b.frame);
    draft.keyframes.forEach((x) => { x.time_s = x.frame / draft.fps; });
    return k;
  }
  function syncAuthoringDraftToRuntime() {
    const draft = studio.authoringDraft; if (!draft) return;
    if (!studio.authoredClips) studio.authoredClips = {};
    studio.authoredClips[draft.clip_id] = clone(draft);
    if (!studio.payload.clips) studio.payload.clips = {};
    studio.payload.clips[draft.clip_id] = draftToPoseClip(draft);
    // Source content identity changed for any attack definition referencing this clip.
    invalidateSourceContentCache();
  }
  function authoringSnapshot() { return studio.authoringDraft ? clone(studio.authoringDraft) : null; }
  function authoringRecordHistory() {
    if (!studio.authoringDraft) return;
    studio.authoringHistory.push(authoringSnapshot());
    if (studio.authoringHistory.length > 60) studio.authoringHistory.shift();
    studio.authoringRedo = [];
  }
  function authoringAfterChange(message = '') {
    syncAuthoringDraftToRuntime();
    if (studio.authoringActive && studio.authoringDraft) {
      const ev = studio.config.events.find((e) => e.clip_id === studio.authoringDraft.clip_id);
      if (ev) ev.duration_s = studio.authoringDraft.duration_s;
      studio.equipment = clone(studio.authoringDraft.equipment);
    }
    if (message) studio.authoringStatus = message;
    syncAuthoringUi();
    renderTimeline();
    evaluateAndRender(true);
  }
  function undoAuthoring() {
    if (!studio.authoringHistory.length) return false;
    studio.authoringRedo.push(authoringSnapshot());
    studio.authoringDraft = studio.authoringHistory.pop();
    studio.authoringLastAction = 'undo';
    authoringAfterChange('Undo');
    return true;
  }
  function redoAuthoring() {
    if (!studio.authoringRedo.length) return false;
    studio.authoringHistory.push(authoringSnapshot());
    studio.authoringDraft = studio.authoringRedo.pop();
    studio.authoringLastAction = 'redo';
    authoringAfterChange('Redo');
    return true;
  }
  function authoringBeginEditAtCurrentFrame() {
    if (!studio.authoringDraft) return null;
    authoringRecordHistory();
    const frame = currentAuthoringFrame();
    studio.authoringSelectedFrame = frame;
    let k = keyframeAtFrame(frame, studio.authoringDraft, false, false);
    if (!k) k = keyframeAtFrame(frame, studio.authoringDraft, true, false);
    return k;
  }
  function authoringEventForDraft(draft) {
    const mask = studio.payload.joints.map((name) => name === 'las_motion_root' ? 0 : 1);
    return {
      id: `authored_layer_${draft.clip_id}`, clip_id: draft.clip_id, start_time: 0.0,
      priority: 60, order: 10, blend_mode: 'override', weight: 1.0, blend_in_s: 0.0, blend_out_s: 0.0,
      duration_s: draft.duration_s, looped: false, speed: 1.0, mask,
      interrupt_group: 'upper_body', interrupt_previous: false, interrupt_blend_s: 0.2,
      suspend_locomotion: true, allow_constraints: false,
    };
  }
  function enterAuthoringPreview(clipId = studio.authoredClipId) {
    if (!studio.authoredClips) studio.authoredClips = {};
    if (clipId && studio.authoredClips[clipId]) {
      if (!studio.authoringDraft || studio.authoringDraft.clip_id !== clipId) {
        studio.authoredClipId = clipId;
        studio.authoringDraft = clone(studio.authoredClips[clipId]);
        studio.authoringSelectedFrame = 0;
        studio.authoringHistory = []; studio.authoringRedo = [];
      }
    }
    if (!studio.authoringDraft) throw new Error('no authored clip available');
    syncAuthoringDraftToRuntime();
    if (!studio.authoringActive) {
      studio.authoringBackup = {
        config: clone(studio.config), timeline: clone(studio.timeline), loop: studio.loop,
        selectedEvent: studio.selectedEvent, equipment: clone(studio.equipment),
        muted: new Set(studio.muted), solo: studio.solo,
      };
      studio.authoringActive = true;
    }
    const draft = studio.authoringDraft;
    studio.config.events = [authoringEventForDraft(draft)];
    studio.selectedEvent = studio.config.events[0].id;
    studio.muted.clear(); studio.solo = null;
    studio.timeline = { duration_s: draft.duration_s, looped: false, fps: draft.fps };
    studio.loop = false;
    studio.equipment = clone(draft.equipment);
    $('studio-loop').checked = false;
    const range = $('studio-timeline-range');
    if (range) { range.max = String(draft.duration_s); range.step = String(1 / draft.fps); }
    const frameRange = $('authoring-frame');
    if (frameRange) frameRange.max = String(authoredDraftMaxFrame(draft));
    studio.timelineTime = clamp(studio.authoringSelectedFrame / draft.fps, 0, draft.duration_s);
    renderEventCards(); renderMaskEditor(); renderTimeline();
    authoringAfterChange('Authoring preview active · independent original layer');
    return true;
  }
  function exitAuthoringPreview() {
    if (!studio.authoringActive) return false;
    const b = studio.authoringBackup;
    studio.authoringActive = false;
    if (b) {
      studio.config = b.config; studio.timeline = b.timeline; studio.loop = b.loop;
      studio.selectedEvent = b.selectedEvent; studio.equipment = b.equipment;
      studio.muted = b.muted; studio.solo = b.solo;
      studio.authoringBackup = null;
    }
    studio.playing = false;
    studio.timelineTime = clamp(studio.timelineTime, 0, studio.timeline.duration_s);
    $('studio-loop').checked = studio.loop;
    const range = $('studio-timeline-range');
    if (range) { range.max = String(studio.timeline.duration_s); range.step = '0.001'; }
    renderEventCards(); renderMaskEditor(); renderTimeline(); syncEquipmentUi();
    syncAuthoringUi();
    evaluateAndRender(true);
    return true;
  }
  function selectAuthoringClip(clipId) {
    if (!studio.authoredClips?.[clipId]) return false;
    const wasActive = studio.authoringActive;
    if (wasActive) exitAuthoringPreview();
    studio.authoredClipId = clipId;
    studio.authoringDraft = clone(studio.authoredClips[clipId]);
    studio.authoringSelectedFrame = 0; studio.authoringHistory = []; studio.authoringRedo = [];
    studio.equipment = clone(studio.authoringDraft.equipment);
    syncAuthoringUi();
    if (wasActive) enterAuthoringPreview(clipId);
    else evaluateAndRender(true);
    return true;
  }
  function setAuthoringFrame(frame, pause = true) {
    const draft = studio.authoringDraft; if (!draft) return 0;
    const f = clamp(Math.round(Number(frame) || 0), 0, authoredDraftMaxFrame(draft));
    studio.authoringSelectedFrame = f;
    studio.timelineTime = clamp(f / draft.fps, 0, studio.timeline.duration_s);
    if (pause && studio.playing) { studio.playing = false; $('studio-play-btn').disabled = false; }
    syncAuthoringUi();
    evaluateAndRender(true);
    return f;
  }
  function selectAuthoringKeyframe(frame) {
    const f = setAuthoringFrame(frame, true);
    const k = keyframeAtFrame(f, studio.authoringDraft, false);
    if (k) syncAuthoringUi();
    return !!k;
  }
  function insertAuthoringKeyframe() {
    const draft = studio.authoringDraft; if (!draft) return null;
    const frame = currentAuthoringFrame();
    if (keyframeAtFrame(frame, draft, false)) { toast(`Keyframe already exists at frame ${frame}`); return null; }
    authoringRecordHistory();
    const k = keyframeAtFrame(frame, draft, true, false);
    authoringAfterChange(`Inserted keyframe ${frame}`);
    return clone(k);
  }
  function replaceAuthoringKeyframe() {
    const draft = studio.authoringDraft; if (!draft) return null;
    const frame = currentAuthoringFrame();
    const existing = keyframeAtFrame(frame, draft, false);
    authoringRecordHistory();
    if (!existing) {
      const k = keyframeAtFrame(frame, draft, true, false);
      authoringAfterChange(`Inserted replacement keyframe ${frame}`);
      return clone(k);
    }
    // Replace the existing authored key pose with the current live authored
    // pose and selected FK input values, preserving frame metadata.
    const n = authoredJointCount();
    const sampled = Q.sampleClip(draftToPoseClip(draft), frame / draft.fps, false);
    existing.rotations = sampled.rotations.map((q) => q.slice());
    existing.translations = sampled.translations.map((t) => t.slice());
    const idx = selectedJointIndex();
    if (idx >= 0) {
      const vals = ['x', 'y', 'z'].map((a) => Number($(`authoring-fk-${a}`)?.value) || 0);
      existing.rotations[idx] = Q.quatFromEulerDegXYZ(vals[0], vals[1], vals[2]);
    }
    if (!existing.targets) existing.targets = {};
    const tn = studio.authoringTargetName;
    const pos = ['x', 'y', 'z'].map((a) => Number($(`authoring-target-${a}`)?.value) || 0);
    if (!existing.targets[tn]) existing.targets[tn] = { enabled: true, weight: 1, position: pos, orientation_xyzw: null, facing_target: null, max_rotation_deg: tn === 'right_hand' ? 150 : 90 };
    else if (document.activeElement && ['authoring-target-x', 'authoring-target-y', 'authoring-target-z'].includes(document.activeElement.id)) existing.targets[tn].position = pos;
    existing.translations = existing.translations.length === n ? existing.translations : sampled.translations.map((t) => t.slice());
    authoringAfterChange(`Replaced keyframe ${frame} with current pose/FK values`);
    return clone(existing);
  }
  function duplicateAuthoringKeyframe() {
    const draft = studio.authoringDraft; if (!draft) return null;
    const target = clamp(currentAuthoringFrame() + 1, 0, authoredDraftMaxFrame(draft));
    if (keyframeAtFrame(target, draft, false)) { toast(`Keyframe already exists at frame ${target}`); return null; }
    const src = keyframeAtFrame(currentAuthoringFrame(), draft, false) || draft.keyframes.reduce((b, c) => Math.abs(c.frame - currentAuthoringFrame()) < Math.abs(b.frame - currentAuthoringFrame()) ? c : b, draft.keyframes[0]);
    authoringRecordHistory();
    const copy = clone(src);
    copy.frame = target; copy.time_s = target / draft.fps; copy.label = `${src.label || 'key'} copy`;
    draft.keyframes.push(copy); draft.keyframes.sort((a, b) => a.frame - b.frame);
    studio.authoringSelectedFrame = target;
    studio.timelineTime = target / draft.fps;
    authoringAfterChange(`Duplicated keyframe to ${target}`);
    return clone(copy);
  }
  function deleteAuthoringKeyframe() {
    const draft = studio.authoringDraft; if (!draft) return false;
    const frame = currentAuthoringFrame();
    const idx = draft.keyframes.findIndex((k) => k.frame === frame);
    if (idx < 0) { toast(`No keyframe at frame ${frame}`); return false; }
    if (draft.keyframes.length <= 2) { toast('Authored clip needs at least two keyframes'); return false; }
    authoringRecordHistory();
    draft.keyframes.splice(idx, 1);
    const next = draft.keyframes[Math.min(idx, draft.keyframes.length - 1)];
    studio.authoringSelectedFrame = next.frame;
    studio.timelineTime = next.time_s;
    authoringAfterChange(`Deleted keyframe ${frame}`);
    return true;
  }
  function updateCurrentKeyframeField(field, value) {
    const draft = studio.authoringDraft; if (!draft) return;
    authoringBeginEditAtCurrentFrame();
    const k = keyframeAtFrame(currentAuthoringFrame(), draft, true, false);
    if (field === 'interpolation') k.interpolation = value;
    else if (field === 'label') k.label = String(value);
    authoringAfterChange();
  }
  function selectedJointIndex() { return studio.payload.joints.indexOf(studio.selectedJoint); }
  function currentFKQuaternion() {
    const idx = selectedJointIndex(); if (idx < 0) return [0, 0, 0, 1];
    const draft = studio.authoringDraft;
    const k = draft ? keyframeAtFrame(currentAuthoringFrame(), draft, false) : null;
    if (k) return k.rotations[idx];
    if (studio.lastEval?.composed?.rotations?.[idx]) return studio.lastEval.composed.rotations[idx];
    if (draft) return Q.sampleClip(draftToPoseClip(draft), studio.timelineTime, false).rotations[idx];
    return [0, 0, 0, 1];
  }
  function applyAuthoringLocalRotation(euler) {
    const draft = studio.authoringDraft; if (!draft) return;
    const idx = selectedJointIndex(); if (idx < 0) return;
    authoringBeginEditAtCurrentFrame();
    const k = keyframeAtFrame(currentAuthoringFrame(), draft, true, false);
    k.rotations[idx] = Q.quatFromEulerDegXYZ(euler[0], euler[1], euler[2]);
    authoringAfterChange(`Edited local FK ${studio.selectedJoint.split(':')[1] || studio.selectedJoint}`);
  }
  function selectJointFromViewport(name) {
    studio.selectedJoint = name;
    const sel = $('studio-joint-select'); if (sel) sel.value = name;
    syncAuthoringUi();
    if (studio.lastEval) updateInspector(studio.lastEval);
    evaluateAndRender(true);
    updateGizmoLabels(studio.lastEval);
    toast(`Selected bone ${name.split(':')[1] || name}`);
  }
  const REGION_REPRESENTATIVE = {
    full: 'mixamorig:Hips', head: 'mixamorig:Head', torso: 'mixamorig:Spine2',
    left_arm: 'mixamorig:LeftArm', right_arm: 'mixamorig:RightArm',
    left_hand: 'mixamorig:LeftHand', right_hand: 'mixamorig:RightHand',
    left_leg: 'mixamorig:LeftLeg', right_leg: 'mixamorig:RightLeg',
  };
  function selectAuthoringRegion(region) {
    const name = REGION_REPRESENTATIVE[region] || REGION_REPRESENTATIVE.full;
    selectJointFromViewport(name);
    return name;
  }
  function authoringTargetKey(create = false, record = false) {
    const draft = studio.authoringDraft; if (!draft) return null;
    if (create) authoringBeginEditAtCurrentFrame();
    const k = keyframeAtFrame(currentAuthoringFrame(), draft, create, record);
    if (!k) return null;
    const name = studio.authoringTargetName;
    if (!k.targets) k.targets = {};
    if (!k.targets[name]) {
      k.targets[name] = { enabled: false, weight: 1, position: [0, 0, 0], orientation_xyzw: null, facing_target: null, max_rotation_deg: name === 'right_hand' ? 150 : 90 };
    }
    return k.targets[name];
  }
  function setAuthoringTargetPositionLive(name, world) {
    const draft = studio.authoringDraft; if (!draft) return;
    const frame = currentAuthoringFrame();
    let k = keyframeAtFrame(frame, draft, false);
    if (!k) k = keyframeAtFrame(frame, draft, true, false);
    if (!k.targets) k.targets = {};
    if (!k.targets[name]) k.targets[name] = { enabled: true, weight: 1, position: [0, 0, 0], orientation_xyzw: null, facing_target: null, max_rotation_deg: name === 'right_hand' ? 150 : 110 };
    k.targets[name].position = world.map((v) => Number(v));
    syncAuthoringDraftToRuntime();
    syncAuthoringUi();
  }
  function applyAuthoringTargetField(patch) {
    const draft = studio.authoringDraft; if (!draft) return;
    const t = authoringTargetKey(true, false);
    if (!t) return;
    const name = studio.authoringTargetName;
    if ('enabled' in patch) t.enabled = !!patch.enabled;
    if ('weight' in patch) t.weight = clamp(Number(patch.weight) || 0, 0, 1);
    if ('max_rotation_deg' in patch) t.max_rotation_deg = clamp(Number(patch.max_rotation_deg) || 0, 0, 180);
    if ('position' in patch) t.position = patch.position.map(Number);
    if ('orientation_xyzw' in patch) t.orientation_xyzw = patch.orientation_xyzw ? patch.orientation_xyzw.map(Number) : null;
    if ('facing_target' in patch) t.facing_target = patch.facing_target ? patch.facing_target.map(Number) : null;
    authoringAfterChange(`Edited authored ${name} target`);
  }
  function applyAuthoringContactField(patch) {
    const draft = studio.authoringDraft; if (!draft) return;
    authoringBeginEditAtCurrentFrame();
    const k = keyframeAtFrame(currentAuthoringFrame(), draft, true, false);
    if (!k.contacts) k.contacts = { left: { planted: false }, right: { planted: false } };
    for (const side of ['left', 'right']) {
      if (!k.contacts[side]) k.contacts[side] = { planted: false, anchor_position: null, ground_z: 0 };
      if (patch.planted && side in patch.planted) k.contacts[side].planted = !!patch.planted[side];
      if (patch.ground_z != null) k.contacts[side].ground_z = Number(patch.ground_z) || 0;
      if (patch.anchor && side in patch.anchor) k.contacts[side].anchor_position = patch.anchor[side];
    }
    authoringAfterChange('Edited keyframe foot-contact markers');
  }
  function captureAuthoringToeAnchor(side) {
    const joint = side === 'left' ? 'mixamorig:LeftToeBase' : 'mixamorig:RightToeBase';
    const idx = studio.payload.joints.indexOf(joint);
    const r = studio.lastEval || solveLocal(studio.timelineTime);
    const p = r.jointHeads[idx];
    applyAuthoringContactField({ anchor: { [side]: [p[0], p[1], p[2]] } });
  }
  function clearAuthoringAnchors() {
    applyAuthoringContactField({ anchor: { left: null, right: null } });
  }
  function activeContactConfig() {
    if (studio.authoringActive && studio.authoringDraft) return studio.authoringDraft.contact_correction;
    return studio.contactCorrection;
  }
  function syncActiveContactConfigFromDraft() {
    syncAuthoringDraftToRuntime();
    syncAuthoringUi();
    evaluateAndRender(true);
  }
  function addContactMarkerAtPlayhead() {
    const cfg = activeContactConfig(); if (!cfg) return null;
    if (studio.authoringActive) authoringRecordHistory();
    const foot = $('contact-marker-foot')?.value || 'left';
    const dur = Math.max(0.02, Number($('contact-marker-duration')?.value) || 0.25);
    const start = studio.timelineTime;
    const end = Math.min(studio.timeline.duration_s, start + dur);
    const anchorMode = $('contact-marker-anchor')?.value || 'none';
    let anchor = null;
    if (anchorMode === 'capture') {
      const joint = foot === 'left' ? 'mixamorig:LeftToeBase' : 'mixamorig:RightToeBase';
      const idx = studio.payload.joints.indexOf(joint);
      const r = studio.lastEval || solveLocal(studio.timelineTime);
      const p = r.jointHeads[idx]; anchor = [p[0], p[1], p[2]];
    }
    const marker = {
      id: `marker_${foot}_${Math.round(start * 1000)}_${cfg.markers.length + 1}`, foot,
      start_time_s: start, end_time_s: end, anchor_position: anchor,
      ground_z: Number($('contact-ground-z')?.value ?? 0), weight: 1.0,
    };
    cfg.enabled = true; cfg.markers.push(marker);
    if (studio.authoringActive) { syncActiveContactConfigFromDraft(); } else { syncContactUi(); evaluateAndRender(true); }
    return clone(marker);
  }
  function removeContactMarker(id) {
    const cfg = activeContactConfig(); if (!cfg) return false;
    if (studio.authoringActive) authoringRecordHistory();
    const before = cfg.markers.length;
    cfg.markers = cfg.markers.filter((m) => m.id !== id);
    if (studio.authoringActive) syncActiveContactConfigFromDraft(); else { syncContactUi(); evaluateAndRender(true); }
    return cfg.markers.length !== before;
  }
  function clearContactMarkers() {
    const cfg = activeContactConfig(); if (!cfg) return;
    if (studio.authoringActive) authoringRecordHistory();
    cfg.markers = [];
    if (studio.authoringActive) syncActiveContactConfigFromDraft(); else { syncContactUi(); evaluateAndRender(true); }
  }
  function currentEquipment() {
    if (!studio.equipment) studio.equipment = clone(studio.payload.equipment || defaultEquipmentConfig());
    return studio.equipment;
  }
  function setEquipmentField(mutator, message = '') {
    if (studio.authoringActive && studio.authoringDraft) authoringRecordHistory();
    const eq = currentEquipment();
    mutator(eq);
    if (studio.authoringActive && studio.authoringDraft) {
      studio.authoringDraft.equipment = clone(eq);
      syncAuthoringDraftToRuntime();
      syncAuthoringUi();
    } else {
      syncEquipmentUi();
    }
    if (message) { studio.authoringStatus = message; }
    renderTimeline();
    evaluateAndRender(true);
  }
  function syncEquipmentUi() {
    const eq = currentEquipment(); if (!eq) return;
    const swordT = eq.sword_grip?.local_translation || [0, 0, 0];
    const swordR = quatToEulerDegXYZ(eq.sword_grip?.local_rotation_xyzw || [0, 0, 0, 1]);
    const shieldT = eq.shield_grip?.local_translation || [0, 0, 0];
    const shieldR = quatToEulerDegXYZ(eq.shield_grip?.local_rotation_xyzw || [0, 0, 0, 1]);
    const set = (id, v, digits = 2) => { const el = $(id); if (el) el.value = Number(v).toFixed(digits); };
    set('equipment-sword-tx', swordT[0]); set('equipment-sword-ty', swordT[1]); set('equipment-sword-tz', swordT[2]);
    set('equipment-sword-rx', swordR[0], 1); set('equipment-sword-ry', swordR[1], 1); set('equipment-sword-rz', swordR[2], 1);
    set('equipment-shield-tx', shieldT[0]); set('equipment-shield-ty', shieldT[1]); set('equipment-shield-tz', shieldT[2]);
    set('equipment-shield-rx', shieldR[0], 1); set('equipment-shield-ry', shieldR[1], 1); set('equipment-shield-rz', shieldR[2], 1);
    const facing = eq.shield_facing_target || eq.block_rotation_target || null;
    const en = $('equipment-shield-facing-enabled'); if (en) en.checked = !!facing;
    const ft = facing || [0.25, 0.65, 1.25];
    set('equipment-facing-x', ft[0]); set('equipment-facing-y', ft[1]); set('equipment-facing-z', ft[2]);
    const st = $('equipment-status');
    if (st) st.textContent = 'Grip transforms are local to socket_grip.R / socket_shield.L; shield face is socket Z.';
  }
  function syncContactUi() {
    const cfg = activeContactConfig(); if (!cfg) return;
    const en = $('contact-correction-enabled'); if (en) en.checked = !!cfg.enabled;
    const gz = $('contact-ground-z'); if (gz && document.activeElement !== gz) gz.value = String(Number(cfg.markers?.[0]?.ground_z ?? 0));
    const mv = $('contact-max-v'); if (mv) mv.value = String(cfg.max_vertical_correction_m ?? 0.15);
    const mh = $('contact-max-h'); if (mh) mh.value = String(cfg.max_horizontal_correction_m ?? 0.25);
    const list = $('contact-marker-list');
    if (list) {
      if (studio.authoringActive) {
        list.innerHTML = '';
        const wrap = document.createElement('div');
        wrap.textContent = `Authored contact config: enabled=${!!cfg.enabled}, markers=${(cfg.markers || []).length}, keyframe planted flags control stance correction.`;
        list.appendChild(wrap);
      } else {
        list.innerHTML = '';
        (cfg.markers || []).forEach((m) => {
          const row = document.createElement('div'); row.className = 'marker-row';
          const span = document.createElement('span');
          span.textContent = `${m.id} · ${m.foot} ${m.start_time_s.toFixed(2)}–${m.end_time_s.toFixed(2)}s · z=${Number(m.ground_z).toFixed(2)}${m.anchor_position ? ' · anchor' : ''}`;
          const btn = document.createElement('button'); btn.className = 'btn tiny'; btn.type = 'button'; btn.textContent = 'Delete';
          btn.addEventListener('click', () => removeContactMarker(m.id));
          row.append(span, btn); list.appendChild(row);
        });
      }
    }
  }
  function renderAuthoringKeyStrip(draft) {
    const strip = $('authoring-key-strip');
    if (!strip || !draft) return;
    const maxFrame = authoredDraftMaxFrame(draft);
    const curFrame = currentAuthoringFrame();
    const keyFrames = new Set((draft.keyframes || []).map((k) => k.frame));
    strip.innerHTML = '';
    for (let f = 0; f <= maxFrame; f++) {
      const authored = keyFrames.has(f);
      const cell = document.createElement('button');
      cell.type = 'button';
      cell.className = `key-cell ${authored ? 'authored' : 'interpolated'}${f === curFrame ? ' current' : ''}`;
      cell.dataset.frame = String(f);
      cell.setAttribute('role', 'listitem');
      cell.title = authored ? `Authored keyframe f${f} (${(f / draft.fps).toFixed(3)} s)` : `Interpolated sample f${f} (not an authored keyframe)`;
      cell.setAttribute('aria-label', cell.title);
      cell.textContent = String(f);
      strip.appendChild(cell);
    }
    const summary = $('authoring-frame-summary');
    if (summary) {
      const authoredFrames = [...keyFrames].sort((a, b) => a - b);
      const interpCount = Math.max(0, maxFrame + 1 - authoredFrames.length);
      summary.textContent = `${authoredFrames.length} authored keyframes (gold ◆) at frames ${authoredFrames.join(', ')} · ${interpCount} interpolated sample frames (dashed, NOT authored keys) · current f${curFrame}${keyFrames.has(curFrame) ? ' = authored key' : ' = interpolated sample'}`;
    }
  }
  function syncAuthoringUi() {
    const draft = studio.authoringDraft;
    const frameEl = $('authoring-frame');
    const previewCb = $('authoring-preview-toggle');
    if (previewCb) previewCb.checked = !!studio.authoringActive;
    if (!draft) return;
    if (frameEl) {
      frameEl.max = String(authoredDraftMaxFrame(draft));
      frameEl.value = String(currentAuthoringFrame());
    }
    const fl = $('authoring-frame-label'); if (fl) fl.textContent = `${currentAuthoringFrame()} / ${authoredDraftMaxFrame(draft)} · ${(currentAuthoringFrame() / draft.fps).toFixed(3)} s`;
    renderAuthoringKeyStrip(draft);
    document.querySelectorAll('[data-authoring-bone]').forEach((btn) => {
      const active = btn.dataset.authoringBone === studio.selectedJoint;
      btn.classList.toggle('primary', active);
      btn.setAttribute('aria-pressed', active ? 'true' : 'false');
    });
    const keySel = $('authoring-keyframe');
    if (keySel) {
      keySel.innerHTML = '';
      draft.keyframes.forEach((k) => {
        const o = document.createElement('option'); o.value = String(k.frame);
        o.textContent = `f${k.frame} · ${k.time_s.toFixed(3)}s · ${k.label || 'key'} · ${k.interpolation || 'linear'}`;
        keySel.appendChild(o);
      });
      const cur = keyframeAtFrame(currentAuthoringFrame(), draft, false);
      if (cur) keySel.value = String(cur.frame);
    }
    const cur = keyframeAtFrame(currentAuthoringFrame(), draft, false);
    const interp = $('authoring-interpolation'); if (interp) interp.value = cur?.interpolation || draft.default_interpolation || 'smoothstep';
    const lbl = $('authoring-key-label'); if (lbl && document.activeElement !== lbl) lbl.value = cur?.label || '';
    const q = currentFKQuaternion();
    const deg = quatToEulerDegXYZ(q);
    ['x', 'y', 'z'].forEach((ax, i) => { const el = $(`authoring-fk-${ax}`); if (el && document.activeElement !== el) el.value = deg[i].toFixed(1); });
    const fks = $('authoring-fk-status');
    if (fks) {
      const r = studio.lastEval;
      fks.textContent = `${studio.selectedJoint} · ${cur ? `key f${cur.frame}` : 'no key at frame (edit will insert)'} · active layers: ${r?.activeLayers?.map((l) => l.id).join(', ') || 'none'} · ${studio.authoringLastAction || 'ready'}`;
    }
    const name = studio.authoringTargetName;
    const t = cur?.targets?.[name] || null;
    const ten = $('authoring-target-enabled'); if (ten) ten.checked = !!t?.enabled;
    const pos = t?.position || [0, 0, 0];
    ['x', 'y', 'z'].forEach((ax, i) => { const el = $(`authoring-target-${ax}`); if (el && document.activeElement !== el) el.value = Number(pos[i]).toFixed(2); });
    const ori = t?.orientation_xyzw ? quatToEulerDegXYZ(t.orientation_xyzw) : [0, 0, 0];
    ['rx', 'ry', 'rz'].forEach((ax, i) => { const el = $(`authoring-target-${ax}`); if (el && document.activeElement !== el) el.value = Number(ori[i]).toFixed(1); });
    const face = t?.facing_target || [0, 0, 0];
    ['fx', 'fy', 'fz'].forEach((ax, i) => { const el = $(`authoring-target-${ax}`); if (el && document.activeElement !== el) el.value = Number(face[i]).toFixed(2); });
    const tw = $('authoring-target-weight'); if (tw) { tw.value = String(t?.weight ?? 1); const tl = $('authoring-target-weight-label'); if (tl) tl.textContent = Number(t?.weight ?? 1).toFixed(2); }
    const tm = $('authoring-target-maxrot'); if (tm && document.activeElement !== tm) tm.value = String(t?.max_rotation_deg ?? (name === 'right_hand' ? 150 : 90));
    const ts = $('authoring-target-status');
    if (ts) {
      const r = studio.lastEval;
      const ar = r?.authored;
      const hr = ar?.right_hand, sh = ar?.left_shield;
      const fmtErr = (r) => r.target_error_m != null ? `${(r.target_error_m * 1000).toFixed(2)} mm` : '-';
      const fmtRot = (r) => r.rotational_error_deg != null ? `${r.rotational_error_deg.toFixed(2)}°` : '-';
      ts.textContent = `key targets · right: ${hr ? `${hr.enabled ? 'on' : 'off'} pos ${fmtErr(hr)} rot ${fmtRot(hr)}${hr.rotation_clamped ? ' (clamped)' : ''}` : 'none'} · shield: ${sh ? `${sh.enabled ? 'on' : 'off'} pos ${fmtErr(sh)} rot ${fmtRot(sh)}${sh.rotation_clamped ? ' (clamped)' : ''}` : 'none'}`;
    }
    const k = cur;
    const lc = $('authoring-contact-left'); if (lc) lc.checked = !!k?.contacts?.left?.planted;
    const rc = $('authoring-contact-right'); if (rc) rc.checked = !!k?.contacts?.right?.planted;
    const cg = $('authoring-contact-ground'); if (cg && document.activeElement !== cg) cg.value = String(k?.contacts?.left?.ground_z ?? 0);
    const status = $('authoring-status');
    if (status) {
      const stored = studio.authoredStoreWarnings?.length ? ` · store warnings: ${studio.authoredStoreWarnings.join('; ')}` : '';
      status.textContent = `${draft.clip_id} · ${draft.status} · ${draft.keyframes.length} keyframes · ${studio.authoringActive ? 'PREVIEW ACTIVE (independent layer)' : 'preview off'} · ${studio.authoringStatus || 'ready'}${stored}`;
    }
    const targetSel = $('authoring-target'); if (targetSel) targetSel.value = studio.authoringTargetName;
    syncEquipmentUi();
    syncContactUi();
    const cs = $('contact-status');
    if (cs) {
      const cc = studio.lastEval?.contactCorrection;
      cs.textContent = cc ? `${cc.enabled ? 'contact correction active' : 'inactive'} · feet: ${cc.applied_feet.map((f) => `${f.foot} Δz=${(f.vertical_correction_m * 1000).toFixed(1)}mm Δxy=${(f.horizontal_correction_m * 1000).toFixed(1)}mm${f.skipped_claim ? ' blocked:' + f.skipped_claim : ''}`).join(', ') || 'none'} · ${cc.note}` : '';
    }
  }
  async function saveAuthoringClip() {
    const draft = studio.authoringDraft; if (!draft) throw new Error('no authored draft');
    syncAuthoringDraftToRuntime();
    const res = await fetch('/api/studio/authored-clips', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(draft) });
    const data = await res.json();
    if (!res.ok) throw new Error(data.error || `save HTTP ${res.status}`);
    studio.authoredClips[draft.clip_id] = clone(draft);
    studio.authoringStatus = `Saved ${draft.clip_id} (${draft.keyframes.length} keys) to local authored store`;
    syncAuthoringUi();
    toast(studio.authoringStatus);
    return data;
  }
  async function reloadAuthoringClip() {
    const id = studio.authoringDraft?.clip_id || studio.authoredClipId;
    const wasActive = studio.authoringActive;
    const res = await fetch(`/api/studio/authored-clips`);
    const data = await res.json();
    if (!res.ok) throw new Error(data.error || `reload HTTP ${res.status}`);
    let found = (data.clips || []).find((c) => c.clip_id === id);
    if (!found) {
      const demo = await fetchJson('/api/studio/demo');
      found = demo.authored_clips?.[id];
      studio.payload = demo;
    }
    if (!found) throw new Error(`authored clip ${id} not found`);
    if (wasActive) exitAuthoringPreview();
    studio.authoredClips = studio.authoredClips || {};
    studio.authoredClips[id] = clone(found);
    studio.authoringDraft = clone(found);
    syncAuthoringDraftToRuntime();
    invalidateSourceContentCache();
    studio.authoringStatus = `Reloaded ${id} (${found.keyframes.length} keys)`;
    syncAuthoringUi();
    if (wasActive) enterAuthoringPreview(id);
    else evaluateAndRender(true);
    return clone(found);
  }
  function bindAuthoringUi() {
    const clipSel = $('authoring-clip');
    if (clipSel) {
      clipSel.innerHTML = '';
      Object.values(studio.authoredClips || {}).forEach((c) => {
        const o = document.createElement('option'); o.value = c.clip_id; o.textContent = `${c.name || c.clip_id} (${c.status})`; clipSel.appendChild(o);
      });
      if (studio.authoredClipId) clipSel.value = studio.authoredClipId;
      clipSel.addEventListener('change', (e) => selectAuthoringClip(e.target.value));
    }
    const previewCb = $('authoring-preview-toggle');
    if (previewCb) previewCb.addEventListener('change', (e) => { if (e.target.checked) enterAuthoringPreview(); else exitAuthoringPreview(); });
    const saveBtn = $('authoring-save-btn'); if (saveBtn) saveBtn.addEventListener('click', () => saveAuthoringClip().catch((err) => toast(`Save failed: ${err.message}`, true)));
    const reloadBtn = $('authoring-reload-btn'); if (reloadBtn) reloadBtn.addEventListener('click', () => reloadAuthoringClip().catch((err) => toast(`Reload failed: ${err.message}`, true)));
    const undoBtn = $('authoring-undo-btn'); if (undoBtn) undoBtn.addEventListener('click', undoAuthoring);
    const redoBtn = $('authoring-redo-btn'); if (redoBtn) redoBtn.addEventListener('click', redoAuthoring);
    const frameEl = $('authoring-frame'); if (frameEl) frameEl.addEventListener('input', (e) => setAuthoringFrame(Number(e.target.value)));
    const prevF = $('authoring-prev-frame'); if (prevF) prevF.addEventListener('click', () => setAuthoringFrame(currentAuthoringFrame() - 1));
    const nextF = $('authoring-next-frame'); if (nextF) nextF.addEventListener('click', () => setAuthoringFrame(currentAuthoringFrame() + 1));
    const ins = $('authoring-insert-key'); if (ins) ins.addEventListener('click', insertAuthoringKeyframe);
    const repKey = $('authoring-replace-key'); if (repKey) repKey.addEventListener('click', replaceAuthoringKeyframe);
    const dup = $('authoring-duplicate-key'); if (dup) dup.addEventListener('click', duplicateAuthoringKeyframe);
    const del = $('authoring-delete-key'); if (del) del.addEventListener('click', deleteAuthoringKeyframe);
    const strip = $('authoring-key-strip');
    if (strip) strip.addEventListener('click', (e) => {
      const cell = e.target.closest('.key-cell'); if (!cell) return;
      selectAuthoringKeyframe(Number(cell.dataset.frame));
    });
    document.querySelectorAll('[data-authoring-bone]').forEach((btn) => btn.addEventListener('click', () => selectJointFromViewport(btn.dataset.authoringBone)));
    const keySel = $('authoring-keyframe'); if (keySel) keySel.addEventListener('change', (e) => selectAuthoringKeyframe(Number(e.target.value)));
    const interp = $('authoring-interpolation'); if (interp) interp.addEventListener('change', (e) => updateCurrentKeyframeField('interpolation', e.target.value));
    const lbl = $('authoring-key-label'); if (lbl) lbl.addEventListener('input', (e) => updateCurrentKeyframeField('label', e.target.value));
    document.querySelectorAll('[data-authoring-region]').forEach((btn) => btn.addEventListener('click', () => selectAuthoringRegion(btn.dataset.authoringRegion)));
    ['x', 'y', 'z'].forEach((ax, i) => {
      const el = $(`authoring-fk-${ax}`);
      if (el) el.addEventListener('input', () => {
        const vals = ['x', 'y', 'z'].map((a) => Number($(`authoring-fk-${a}`)?.value) || 0);
        applyAuthoringLocalRotation(vals);
      });
    });
    const tsel = $('authoring-target');
    if (tsel) tsel.addEventListener('change', (e) => { studio.authoringTargetName = e.target.value; syncAuthoringUi(); });
    const ten = $('authoring-target-enabled'); if (ten) ten.addEventListener('change', (e) => applyAuthoringTargetField({ enabled: e.target.checked }));
    ['x', 'y', 'z'].forEach((ax, i) => {
      const el = $(`authoring-target-${ax}`);
      if (el) el.addEventListener('input', () => {
        const pos = ['x', 'y', 'z'].map((a) => Number($(`authoring-target-${a}`)?.value) || 0);
        applyAuthoringTargetField({ position: pos });
      });
    });
    ['rx', 'ry', 'rz'].forEach((ax) => {
      const el = $(`authoring-target-${ax}`);
      if (el) el.addEventListener('input', () => {
        const e = ['rx', 'ry', 'rz'].map((a) => Number($(`authoring-target-${a}`)?.value) || 0);
        applyAuthoringTargetField({ orientation_xyzw: Q.quatFromEulerDegXYZ(e[0], e[1], e[2]) });
      });
    });
    ['fx', 'fy', 'fz'].forEach((ax) => {
      const el = $(`authoring-target-${ax}`);
      if (el) el.addEventListener('input', () => {
        const f = ['fx', 'fy', 'fz'].map((a) => Number($(`authoring-target-${a}`)?.value) || 0);
        applyAuthoringTargetField({ facing_target: f });
      });
    });
    const tw = $('authoring-target-weight');
    if (tw) tw.addEventListener('input', (e) => { const l = $('authoring-target-weight-label'); if (l) l.textContent = Number(e.target.value).toFixed(2); applyAuthoringTargetField({ weight: Number(e.target.value) }); });
    const tm = $('authoring-target-maxrot'); if (tm) tm.addEventListener('input', (e) => applyAuthoringTargetField({ max_rotation_deg: Number(e.target.value) }));
    const lc = $('authoring-contact-left'); if (lc) lc.addEventListener('change', (e) => applyAuthoringContactField({ planted: { left: e.target.checked } }));
    const rc = $('authoring-contact-right'); if (rc) rc.addEventListener('change', (e) => applyAuthoringContactField({ planted: { right: e.target.checked } }));
    const cg = $('authoring-contact-ground'); if (cg) cg.addEventListener('input', (e) => applyAuthoringContactField({ ground_z: Number(e.target.value) || 0 }));
    const al = $('authoring-anchor-left'); if (al) al.addEventListener('click', () => captureAuthoringToeAnchor('left'));
    const ar = $('authoring-anchor-right'); if (ar) ar.addEventListener('click', () => captureAuthoringToeAnchor('right'));
    const ca = $('authoring-clear-anchors'); if (ca) ca.addEventListener('click', clearAuthoringAnchors);
    // Equipment fields
    const equipT = { 'equipment-sword-tx': ['sword', 0], 'equipment-sword-ty': ['sword', 1], 'equipment-sword-tz': ['sword', 2],
      'equipment-shield-tx': ['shield', 0], 'equipment-shield-ty': ['shield', 1], 'equipment-shield-tz': ['shield', 2] };
    Object.entries(equipT).forEach(([id, [which, idx]]) => {
      const el = $(id); if (!el) return;
      el.addEventListener('input', () => setEquipmentField((eq) => {
        const key = which === 'sword' ? 'sword_grip' : 'shield_grip';
        eq[key].local_translation[idx] = Number(el.value) || 0;
      }, `Edited ${which} grip translation`));
    });
    const equipR = { 'equipment-sword-rx': ['sword', 0], 'equipment-sword-ry': ['sword', 1], 'equipment-sword-rz': ['sword', 2],
      'equipment-shield-rx': ['shield', 0], 'equipment-shield-ry': ['shield', 1], 'equipment-shield-rz': ['shield', 2] };
    Object.keys(equipR).forEach((id) => {
      const el = $(id); if (!el) return;
      el.addEventListener('input', () => setEquipmentField((eq) => {
        const which = id.includes('sword') ? 'sword' : 'shield';
        const e = ['rx', 'ry', 'rz'].map((a) => Number($(`equipment-${which}-${a}`)?.value) || 0);
        const key = which === 'sword' ? 'sword_grip' : 'shield_grip';
        eq[key].local_rotation_xyzw = Q.quatFromEulerDegXYZ(e[0], e[1], e[2]);
      }, 'Edited equipment grip rotation'));
    });
    const sfe = $('equipment-shield-facing-enabled');
    if (sfe) sfe.addEventListener('change', (e) => setEquipmentField((eq) => {
      if (e.target.checked) {
        const f = ['x', 'y', 'z'].map((a) => Number($(`equipment-facing-${a}`)?.value) || 0);
        eq.shield_facing_target = f; eq.block_rotation_target = f.slice();
      } else { eq.shield_facing_target = null; eq.block_rotation_target = null; }
    }, 'Edited shield facing target'));
    ['x', 'y', 'z'].forEach((ax, i) => {
      const el = $(`equipment-facing-${ax}`); if (!el) return;
      el.addEventListener('input', () => setEquipmentField((eq) => {
        const f = ['x', 'y', 'z'].map((a) => Number($(`equipment-facing-${a}`)?.value) || 0);
        eq.shield_facing_target = f; eq.block_rotation_target = f.slice();
      }, 'Edited shield facing target'));
    });
    const cce = $('contact-correction-enabled');
    if (cce) cce.addEventListener('change', (e) => {
      const cfg = activeContactConfig(); if (studio.authoringActive) authoringRecordHistory();
      cfg.enabled = e.target.checked;
      if (studio.authoringActive) syncActiveContactConfigFromDraft(); else { syncContactUi(); evaluateAndRender(true); }
    });
    [['contact-max-v', 'max_vertical_correction_m'], ['contact-max-h', 'max_horizontal_correction_m']].forEach(([id, key]) => {
      const el = $(id); if (!el) return;
      el.addEventListener('input', (e) => {
        const cfg = activeContactConfig(); if (studio.authoringActive) authoringRecordHistory();
        cfg[key] = Number(e.target.value) || 0;
        if (studio.authoringActive) syncActiveContactConfigFromDraft(); else { syncContactUi(); evaluateAndRender(true); }
      });
    });
    const cam = $('contact-add-marker'); if (cam) cam.addEventListener('click', addContactMarkerAtPlayhead);
    const ccm = $('contact-clear-markers'); if (ccm) ccm.addEventListener('click', clearContactMarkers);
    window.addEventListener('keydown', (e) => {
      if (!studio.authoringDraft) return;
      const tag = (e.target?.tagName || '').toLowerCase();
      if (tag === 'input' || tag === 'select' || tag === 'textarea') return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') { e.preventDefault(); if (e.shiftKey) redoAuthoring(); else undoAuthoring(); }
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y') { e.preventDefault(); redoAuthoring(); }
    });
  }


  // ---------- CA1 combat attack authoring UI & deterministic preview ----------
  function uniqueAttackId(prefix, used) {
    let i = 1;
    const set = new Set(used || []);
    while (set.has(`${prefix}_${i}`)) i++;
    return `${prefix}_${i}`;
  }
  function attackEventsForDef(def) { return def?.events || []; }
  function currentAttackTime() {
    const total = studio.attackDraft?.markers?.length
      ? studio.attackDraft.markers[studio.attackDraft.markers.length - 1].attack_time_s : 0;
    const raw = studio.attackActive ? studio.timelineTime : (studio.attackScrubTime || 0);
    return clamp(Number(raw) || 0, 0, Math.max(0, total));
  }
  function attackTimingDurations(def) {
    const markers = def?.markers || [];
    const out = { windup: 0, strike: 0, recovery: 0, hasRecovery: false };
    if (!markers.length) return out;
    const last = markers[markers.length - 1];
    const strikeIdx = markers.findIndex((m) => m.role === 'strike');
    const recIdx = markers.findIndex((m, i) => i > 0 && i < markers.length - 1 && m.role === 'recovery');
    out.hasRecovery = recIdx > 0;
    if (strikeIdx > 0) {
      out.windup = markers[strikeIdx].attack_time_s - markers[0].attack_time_s;
      if (out.hasRecovery) {
        out.strike = markers[recIdx].attack_time_s - markers[strikeIdx].attack_time_s;
        out.recovery = last.attack_time_s - markers[recIdx].attack_time_s;
      } else {
        out.strike = last.attack_time_s - markers[strikeIdx].attack_time_s;
      }
    } else {
      out.windup = last.attack_time_s;
    }
    return out;
  }
  function applyAttackTimingDurations(def, windup, strike, recovery) {
    const markers = def?.markers || [];
    if (!markers.length) return false;
    const last = markers[markers.length - 1];
    const strikeIdx = markers.findIndex((m) => m.role === 'strike');
    const recIdx = markers.findIndex((m, i) => i > 0 && i < markers.length - 1 && m.role === 'recovery');
    const w = Math.max(0.02, Number(windup) || 0.02);
    let st = Math.max(0.02, Number(strike) || 0.02);
    let rec = Math.max(0, Number(recovery) || 0);
    if (strikeIdx <= 0) return false;
    if (recIdx > 0) {
      rec = Math.max(0.02, rec);
      markers[strikeIdx].attack_time_s = w;
      markers[recIdx].attack_time_s = w + st;
      last.attack_time_s = w + st + rec;
    } else {
      markers[strikeIdx].attack_time_s = w;
      last.attack_time_s = w + st;
    }
    return true;
  }
  function attackEventForDraft(def) {
    return attackPreviewEventJS(def, studio.payload.joints);
  }
  function attackAfterChange(message = '') {
    const def = studio.attackDraft; if (!def) return;
    invalidateAttackDraftCache();
    cancelPendingCollisionRequest();
    if (message) studio.attackStatus = message;
    if (!studio.attackDefinitions) studio.attackDefinitions = {};
    studio.attackDefinitions[def.attack_id] = clone(def);
    if (studio.attackActive) {
      const total = def.markers[def.markers.length - 1].attack_time_s;
      const ev = studio.config.events.find((e) => e.id.startsWith('attack_timeline_'));
      if (ev) { ev.duration_s = total; ev.retiming = attackRetimePoints(def); ev.mask = attackMaskForPolicyJS(def, studio.payload.joints); ev.suspend_locomotion = !attackAllowsLocomotionJS(def); }
      studio.timeline.duration_s = total;
      studio.timeline.fps = def.source_fps;
      const range = $('studio-timeline-range');
      if (range) { range.max = String(total); range.step = String(1 / def.source_fps); }
      studio.timelineTime = clamp(studio.timelineTime, 0, total);
    }
    studio.attackScrubTime = clamp(studio.attackScrubTime || 0, 0, def.markers[def.markers.length - 1].attack_time_s);
    studio.collisionResult = null;
    syncAttackUi();
    renderTimeline();
    evaluateAndRender(true);
    if (typeof scheduleCollisionEvaluation === 'function') scheduleCollisionEvaluation();
  }
  function enterAttackPreview(defId = null) {
    if (defId) studio.attackId = defId;
    if (!studio.attackDraft) {
      const d = studio.attackDefinitions?.[studio.attackId];
      if (!d) throw new Error('no attack definition available');
      studio.attackDraft = clone(d);
    }
    const def = studio.attackDraft;
    if (studio.authoringActive) exitAuthoringPreview();
    if (!studio.attackActive) {
      studio.attackBackup = {
        config: clone(studio.config), timeline: clone(studio.timeline), loop: studio.loop,
        selectedEvent: studio.selectedEvent, equipment: clone(studio.equipment),
        muted: new Set(studio.muted), solo: studio.solo, playing: studio.playing,
      };
      studio.attackActive = true;
    }
    studio.playing = false;
    studio.attackEventLog = []; studio.attackCanceled = null; studio.attackInterruptedAt = null;
    studio.attackLedger = createAttackEventLedgerJS(); studio.collisionResult = null;
    studio.config.events = [attackEventForDraft(def)];
    studio.selectedEvent = studio.config.events[0].id;
    studio.muted.clear(); studio.solo = null;
    const total = def.markers[def.markers.length - 1].attack_time_s;
    studio.timeline = { duration_s: total, looped: false, fps: def.source_fps };
    studio.loop = false;
    const loopCb = $('studio-loop'); if (loopCb) loopCb.checked = false;
    const range = $('studio-timeline-range');
    if (range) { range.max = String(total); range.step = String(1 / def.source_fps); }
    studio.timelineTime = 0; studio.attackScrubTime = 0;
    renderEventCards(); renderMaskEditor(); renderTimeline();
    attackAfterChange(`Attack preview active · CA1 retiming ${(def.source_end_s - def.source_start_s).toFixed(2)}→${total.toFixed(2)} s · source keyframes immutable`);
    return true;
  }
  function exitAttackPreview() {
    if (!studio.attackActive) return false;
    const b = studio.attackBackup;
    studio.attackActive = false;
    if (b) {
      studio.config = b.config; studio.timeline = b.timeline; studio.loop = b.loop;
      studio.selectedEvent = b.selectedEvent; studio.equipment = b.equipment;
      studio.muted = b.muted; studio.solo = b.solo;
      studio.playing = !!b.playing;
      studio.attackBackup = null;
    } else {
      studio.playing = false;
    }
    studio.timelineTime = clamp(studio.timelineTime, 0, studio.timeline.duration_s);
    const loopCb = $('studio-loop'); if (loopCb) loopCb.checked = studio.loop;
    const range = $('studio-timeline-range');
    if (range) { range.max = String(studio.timeline.duration_s); range.step = '0.001'; }
    renderEventCards(); renderMaskEditor(); renderTimeline(); syncEquipmentUi();
    syncAttackUi();
    evaluateAndRender(true);
    return true;
  }
  function selectAttackDefinition(id) {
    if (!studio.attackDefinitions?.[id]) return false;
    const wasActive = studio.attackActive;
    if (wasActive) exitAttackPreview();
    studio.attackId = id;
    studio.attackDraft = clone(studio.attackDefinitions[id]);
    invalidateAttackDraftCache();
    studio.attackScrubTime = 0; studio.attackEventLog = []; studio.attackCanceled = null;
    studio.attackLedger = createAttackEventLedgerJS(); studio.collisionResult = null;
    studio.attackStatus = `Loaded ${id}`;
    syncAttackUi();
    if (wasActive) enterAttackPreview(id); else evaluateAndRender(true);
    return true;
  }
  function setAttackTime(t, pause = true) {
    const def = studio.attackDraft; if (!def) return 0;
    const total = def.markers[def.markers.length - 1].attack_time_s;
    const at = clamp(Number(t) || 0, 0, total);
    studio.attackScrubTime = at;
    if (studio.attackActive) {
      if (pause && studio.playing) { studio.playing = false; const pb = $('studio-play-btn'); if (pb) pb.disabled = false; }
      studio.timelineTime = at;
      studio.poseDirty = true;
      evaluateAndRender(true);
      updateAttackLiveUi();
    } else {
      updateAttackLiveUi();
    }
    return at;
  }
  function playAttack() {
    if (!studio.attackActive) enterAttackPreview();
    const def = studio.attackDraft;
    const total = def.markers[def.markers.length - 1].attack_time_s;
    if (studio.timelineTime >= total - 1e-6) { studio.timelineTime = 0; studio.attackScrubTime = 0; }
    studio.attackEventLog = []; studio.attackCanceled = null; studio.attackInterruptedAt = null;
    studio.attackLedger = createAttackEventLedgerJS();
    const startEvents = studio.attackLedger.start(def, studio.timelineTime);
    for (const ev of startEvents) {
      studio.attackEventLog.push({ ...ev, fired_at_attack_time_s: studio.timelineTime, sequence: studio.attackEventLog.length + 1 });
    }
    studio.playing = true; resetFrameRateWindow(); requestStudioFrame();
    const pb = $('studio-play-btn'); if (pb) pb.disabled = true;
    studio.attackStatus = `Playing attack timeline (${startEvents.length ? 'start-boundary event fired; ' : ''}events fire once across (prev, next], inclusive end)`;
    syncAttackUi();
    evaluateAndRender(true);
    return true;
  }
  function pauseAttack() {
    studio.playing = false;
    const pb = $('studio-play-btn'); if (pb) pb.disabled = false;
    studio.attackStatus = `Paused at attack ${currentAttackTime().toFixed(3)} s`;
    syncAttackUi();
    evaluateAndRender(true);
    return true;
  }
  function stepAttackFrame(delta) {
    const def = studio.attackDraft; if (!def) return 0;
    const total = def.markers[def.markers.length - 1].attack_time_s;
    const fps = def.source_fps || 30;
    const curFrame = Math.round(currentAttackTime() * fps);
    const next = clamp(curFrame + Math.round(Number(delta) || 0), 0, Math.round(total * fps));
    return setAttackTime(next / fps, true);
  }
  function cancelAttack() {
    const def = studio.attackDraft; if (!def || !studio.attackActive) return { canceled: false, reason: 'preview_inactive' };
    const at = studio.timelineTime;
    const ev = evaluateAttackAt(def, at);
    const allowed = !!ev.can_cancel || !!ev.in_recovery;
    if (!allowed) {
      studio.attackStatus = `Cancel rejected at attack ${at.toFixed(3)} s: outside cancel/recovery window`;
      syncAttackUi();
      return { canceled: false, reason: 'outside_cancel_recovery_window', attack_time_s: at, can_cancel: false, in_recovery: false };
    }
    studio.playing = false; const pb = $('studio-play-btn'); if (pb) pb.disabled = false;
    studio.attackInterruptedAt = at;
    if (studio.attackLedger) studio.attackLedger.cancel();
    studio.attackCanceled = {
      canceled: true, attack_time_s: at, source_time_s: ev.source_time_s,
      in_recovery: ev.in_recovery, can_cancel: ev.can_cancel,
      active_windows: ev.active_windows.filter((w) => w.active).map((w) => w.id),
      events_enabled: false, collision_eligible: false,
    };
    studio.collisionResult = null;
    studio.attackStatus = `Canceled attack at ${at.toFixed(3)} s (${ev.in_recovery ? 'recovery' : 'cancel'} window active); future events and collision eligibility disabled`;
    syncAttackUi();
    evaluateAndRender(true);
    if (typeof scheduleCollisionEvaluation === 'function') scheduleCollisionEvaluation();
    return clone(studio.attackCanceled);
  }
  function addAttackRecoveryPhase() {
    const def = studio.attackDraft; if (!def) return false;
    const markers = def.markers;
    if (markers.some((m, i) => i > 0 && i < markers.length - 1 && m.role === 'recovery')) return false;
    const last = markers[markers.length - 1];
    const strikeIdx = markers.findIndex((m) => m.role === 'strike');
    if (strikeIdx <= 0) return false;
    const prev = markers[strikeIdx];
    const dur = attackTimingDurations(def);
    const rw = (def.recovery_windows || [])[0];
    let srcStart = Number.isFinite(rw?.source_start_s) ? rw.source_start_s : last.source_time_s - 0.1;
    const lo = prev.source_time_s + 1e-3, hi = last.source_time_s - 1e-3;
    srcStart = clamp(srcStart, lo, Math.max(lo, hi));
    if (!(srcStart > prev.source_time_s + 1e-6 && srcStart < last.source_time_s - 1e-6)) return false;
    const id = uniqueAttackId('m_recovery', markers.map((m) => m.id));
    const recMarker = { id, label: 'recovery start', role: 'recovery', source_time_s: srcStart, attack_time_s: 0 };
    markers.splice(markers.length - 1, 0, recMarker);
    const rec = 0.1;
    const newStrike = Math.max(0.02, dur.strike - rec);
    applyAttackTimingDurations(def, dur.windup, newStrike, rec);
    attackAfterChange('Added optional recovery phase (independently retimeable)');
    return true;
  }
  function addAttackMarkerAtPlayhead() {
    const def = studio.attackDraft; if (!def) return null;
    const markers = def.markers;
    if (markers.length < 2) return null;
    const points = attackRetimePoints(def);
    const curSource = Q.retimeToSource(points, currentAttackTime());
    let seg = 0;
    while (seg + 2 < markers.length && curSource >= markers[seg + 1].source_time_s) seg++;
    seg = clamp(seg, 0, markers.length - 2);
    const a = markers[seg], b = markers[seg + 1];
    if (!(b.source_time_s - a.source_time_s > 1e-5) || !(b.attack_time_s - a.attack_time_s > 1e-5)) return null;
    const attackTime = (a.attack_time_s + b.attack_time_s) * 0.5;
    const sourceTime = Q.retimeToSource(points, attackTime);
    const id = uniqueAttackId('m_custom', markers.map((m) => m.id));
    const marker = { id, label: `marker f${(sourceTime * def.source_fps).toFixed(0)}`, role: 'custom', source_time_s: Math.round(sourceTime * 1e6) / 1e6, attack_time_s: Math.round(attackTime * 1e6) / 1e6 };
    if (!(marker.source_time_s > a.source_time_s + 1e-6 && marker.source_time_s < b.source_time_s - 1e-6)) return null;
    markers.splice(seg + 1, 0, marker);
    attackAfterChange(`Inserted retiming marker ${id} at source ${marker.source_time_s.toFixed(3)} s → attack ${marker.attack_time_s.toFixed(3)} s`);
    return clone(marker);
  }
  function addAttackWindow(group) {
    const def = studio.attackDraft; if (!def) return null;
    if (!Array.isArray(def[group])) def[group] = [];
    const points = attackRetimePoints(def);
    const src = Q.retimeToSource(points, currentAttackTime());
    const span = 0.1;
    let start = clamp(src, def.source_start_s, def.source_end_s - 0.02);
    let end = Math.min(def.source_end_s, start + span);
    if (end <= start + 0.01) { start = Math.max(def.source_start_s, def.source_end_s - span); end = def.source_end_s; }
    const ids = ['active_windows', 'cancel_windows', 'recovery_windows'].flatMap((g) => (def[g] || []).map((w) => w.id));
    const prefix = group === 'active_windows' ? 'active' : group === 'cancel_windows' ? 'cancel' : 'recovery';
    const id = uniqueAttackId(prefix, ids);
    const win = { id, label: group.replace('_windows', '') + ' window', source_start_s: Math.round(start * 1e6) / 1e6, source_end_s: Math.round(end * 1e6) / 1e6 };
    def[group].push(win);
    if (group === 'recovery_windows') {
      // Ensure the optional recovery marker exists? Window definitions are independent.
    }
    attackAfterChange(`Added ${prefix} window ${id}`);
    return clone(win);
  }
  function addAttackEvent(kind) {
    const def = studio.attackDraft; if (!def) return null;
    if (!Array.isArray(def.events)) def.events = [];
    const points = attackRetimePoints(def);
    const src = Q.retimeToSource(points, currentAttackTime());
    const prefix = kind === 'impact' ? 'impact' : 'sound';
    const id = uniqueAttackId(prefix, def.events.map((e) => e.id));
    const ev = {
      id, label: kind === 'impact' ? 'Impact' : 'Sound event', kind,
      source_time_s: Math.round(src * 1e6) / 1e6, one_shot: true,
      payload: kind === 'impact' ? 'impact.blade' : 'combat.sword.whoosh',
    };
    def.events.push(ev);
    attackAfterChange(`Added one-shot ${kind} marker ${id}`);
    return clone(ev);
  }
  function deleteAttackItem(group, id) {
    const def = studio.attackDraft; if (!def) return false;
    if (group === 'markers') {
      const idx = def.markers.findIndex((m) => m.id === id);
      if (idx <= 0 || idx >= def.markers.length - 1) return false;
      def.markers.splice(idx, 1);
    } else if (['active_windows', 'cancel_windows', 'recovery_windows', 'events'].includes(group)) {
      const arr = def[group] || [];
      const idx = arr.findIndex((x) => x.id === id);
      if (idx < 0) return false;
      arr.splice(idx, 1);
    } else return false;
    attackAfterChange(`Deleted ${group} item ${id}`);
    return true;
  }
  function attackInputChange(group, id, field, rawValue, isCheckbox = false) {
    const def = studio.attackDraft; if (!def) return;
    let obj = null;
    if (group === 'markers') obj = def.markers.find((m) => m.id === id);
    else if (group === 'events') obj = (def.events || []).find((e) => e.id === id);
    else if (['active_windows', 'cancel_windows', 'recovery_windows'].includes(group)) obj = (def[group] || []).find((w) => w.id === id);
    if (!obj) return;
    if (field === 'label' || field === 'payload' || field === 'role' || field === 'kind') obj[field] = String(rawValue);
    else if (field === 'one_shot') obj.one_shot = isCheckbox ? !!rawValue : (rawValue === true || rawValue === 'true');
    else {
      const v = Number(rawValue);
      if (!Number.isFinite(v)) return;
      obj[field] = v;
    }
    if (obj.kind === 'impact') obj.one_shot = true;
    attackAfterChange(`Edited ${group}${id ? ' ' + id : ''}.${field}`);
  }
  function renderAttackTimeline(def, ev) {
    const host = $('attack-timeline'); if (!host) return;
    const total = Math.max(1e-9, ev.total_duration_s || 1);
    const frac = (t) => clamp(t / total, 0, 1) * 100;
    host.innerHTML = '';
    for (const seg of ev.segments) {
      const d = document.createElement('div');
      d.className = `attack-seg ${seg.role}`;
      d.style.left = `${frac(seg.attack_start_s)}%`;
      d.style.width = `${frac(seg.attack_end_s) - frac(seg.attack_start_s)}%`;
      d.title = `${seg.label} · source ${seg.source_start_s.toFixed(3)}-${seg.source_end_s.toFixed(3)} s → attack ${seg.attack_start_s.toFixed(3)}-${seg.attack_end_s.toFixed(3)} s · speed ${seg.playback_speed.toFixed(3)}×`;
      d.textContent = `${seg.role} ${seg.attack_span_s.toFixed(2)}s`;
      host.appendChild(d);
    }
    const addWindow = (w, cls, kind) => {
      const d = document.createElement('div');
      d.className = `attack-window ${cls}`;
      d.style.left = `${frac(w.attack_start_s)}%`;
      d.style.width = `${frac(w.attack_end_s) - frac(w.attack_start_s)}%`;
      d.title = `${kind} ${w.id} · attack ${w.attack_start_s.toFixed(3)}-${w.attack_end_s.toFixed(3)} s`;
      host.appendChild(d);
    };
    for (const w of ev.active_windows) addWindow(w, 'active', 'active');
    for (const w of ev.cancel_windows) addWindow(w, 'cancel', 'cancel');
    for (const w of ev.recovery_windows) addWindow(w, 'recovery-win', 'recovery');
    for (const m of def.markers) {
      const d = document.createElement('div');
      d.className = 'attack-marker';
      d.style.left = `${frac(m.attack_time_s)}%`;
      const sp = document.createElement('span'); sp.textContent = m.id; d.appendChild(sp);
      host.appendChild(d);
    }
    for (const e of ev.events) {
      const d = document.createElement('div');
      d.className = `attack-event ${e.kind} ${e.state}`;
      d.style.left = `${frac(e.attack_time_s)}%`;
      d.style.top = '58px';
      d.title = `${e.kind} ${e.id} @ attack ${e.attack_time_s.toFixed(3)} s / source ${e.source_time_s.toFixed(3)} s`;
      host.appendChild(d);
    }
    const col = studio.collisionResult;
    if (col && !col.canceled) {
      for (const c of (col.contacts || [])) {
        const d = document.createElement('div');
        d.className = `attack-event contact ${c.outcome} ${c.event_mode}`;
        d.style.left = `${frac(c.attack_time_s)}%`;
        d.style.top = '76px';
        d.title = `CA2 ${c.outcome} ${c.shape_id} -> ${c.target_shape_id} @ ${c.attack_time_s.toFixed(3)} s (${c.event_mode})`;
        host.appendChild(d);
      }
    }
    const ph = document.createElement('div');
    ph.className = 'attack-playhead';
    ph.style.left = `${frac(ev.attack_time_s)}%`;
    host.appendChild(ph);
  }
  function buildMarkerRow(def, m, index) {
    const row = document.createElement('div'); row.className = 'attack-row';
    const id = document.createElement('span'); id.className = 'attack-row-id'; id.textContent = `${m.id}${index === 0 ? ' (start)' : index === def.markers.length - 1 ? ' (end)' : ''}`;
    const label = document.createElement('input'); label.type = 'text'; label.dataset.attackGroup = 'markers'; label.dataset.attackId = m.id; label.dataset.attackField = 'label'; label.title = 'Marker label';
    const role = document.createElement('select'); role.dataset.attackGroup = 'markers'; role.dataset.attackId = m.id; role.dataset.attackField = 'role';
    for (const r of ['windup', 'strike', 'recovery', 'custom', 'end']) { const o = document.createElement('option'); o.value = r; o.textContent = r; role.appendChild(o); }
    const src = document.createElement('input'); src.type = 'number'; src.step = '0.001'; src.dataset.attackGroup = 'markers'; src.dataset.attackId = m.id; src.dataset.attackField = 'source_time_s'; src.title = 'Source time (s)';
    const att = document.createElement('input'); att.type = 'number'; att.step = '0.001'; att.dataset.attackGroup = 'markers'; att.dataset.attackId = m.id; att.dataset.attackField = 'attack_time_s'; att.title = 'Retimed attack time (s)';
    const del = document.createElement('button'); del.type = 'button'; del.className = 'btn tiny'; del.dataset.attackDelete = 'markers'; del.dataset.attackId = m.id; del.textContent = 'Delete'; del.disabled = index === 0 || index === def.markers.length - 1;
    row.append(id, label, role, src, att, del);
    return row;
  }
  function buildWindowRow(def, group, w) {
    const row = document.createElement('div'); row.className = 'attack-row';
    const id = document.createElement('span'); id.className = 'attack-row-id'; id.textContent = w.id;
    const label = document.createElement('input'); label.type = 'text'; label.dataset.attackGroup = group; label.dataset.attackId = w.id; label.dataset.attackField = 'label';
    const start = document.createElement('input'); start.type = 'number'; start.step = '0.01'; start.dataset.attackGroup = group; start.dataset.attackId = w.id; start.dataset.attackField = 'source_start_s'; start.title = 'Source start (s)';
    const end = document.createElement('input'); end.type = 'number'; end.step = '0.01'; end.dataset.attackGroup = group; end.dataset.attackId = w.id; end.dataset.attackField = 'source_end_s'; end.title = 'Source end (s)';
    const del = document.createElement('button'); del.type = 'button'; del.className = 'btn tiny'; del.dataset.attackDelete = group; del.dataset.attackId = w.id; del.textContent = 'Delete';
    row.append(id, label, start, end, del);
    return row;
  }
  function buildEventRow(def, ev) {
    const row = document.createElement('div'); row.className = 'attack-row event-row';
    const id = document.createElement('span'); id.className = 'attack-row-id'; id.textContent = `${ev.id} · ${ev.kind} · one-shot`;
    const label = document.createElement('input'); label.type = 'text'; label.dataset.attackGroup = 'events'; label.dataset.attackId = ev.id; label.dataset.attackField = 'label';
    const src = document.createElement('input'); src.type = 'number'; src.step = '0.01'; src.dataset.attackGroup = 'events'; src.dataset.attackId = ev.id; src.dataset.attackField = 'source_time_s'; src.title = 'Source time (s)';
    const payload = document.createElement('input'); payload.type = 'text'; payload.dataset.attackGroup = 'events'; payload.dataset.attackId = ev.id; payload.dataset.attackField = 'payload'; payload.title = 'Event payload';
    const os = document.createElement('label'); os.className = 'hint'; const cb = document.createElement('input'); cb.type = 'checkbox'; cb.checked = !!ev.one_shot; cb.disabled = ev.kind === 'impact'; cb.dataset.attackGroup = 'events'; cb.dataset.attackId = ev.id; cb.dataset.attackField = 'one_shot'; os.append(cb, ' one-shot');
    const del = document.createElement('button'); del.type = 'button'; del.className = 'btn tiny'; del.dataset.attackDelete = 'events'; del.dataset.attackId = ev.id; del.textContent = 'Delete';
    row.append(id, label, src, payload, os, del);
    return row;
  }
  function syncAttackRows(def) {
    const groups = [
      ['attack-markers', 'markers', def.markers, (m, i) => buildMarkerRow(def, m, i)],
      ['attack-active-windows', 'active_windows', def.active_windows || [], (w) => buildWindowRow(def, 'active_windows', w)],
      ['attack-impact-events', 'impact_events', (def.events || []).filter((e) => e.kind === 'impact'), (e) => buildEventRow(def, e)],
      ['attack-sound-events', 'sound_events', (def.events || []).filter((e) => e.kind === 'sound'), (e) => buildEventRow(def, e)],
      ['attack-cancel-windows', 'cancel_windows', def.cancel_windows || [], (w) => buildWindowRow(def, 'cancel_windows', w)],
      ['attack-recovery-windows', 'recovery_windows', def.recovery_windows || [], (w) => buildWindowRow(def, 'recovery_windows', w)],
    ];
    for (const [containerId, sigKind, items, builder] of groups) {
      const host = $(containerId); if (!host) continue;
      const sig = `${sigKind}:${items.map((it) => `${it.id}:${it.role || it.kind || ''}`).join('|')}`;
      if (host.dataset.attackSig !== sig) {
        host.innerHTML = '';
        items.forEach((it, i) => host.appendChild(builder(it, i)));
        host.dataset.attackSig = sig;
      }
      host.querySelectorAll('[data-attack-field]').forEach((el) => {
        if (document.activeElement === el) return;
        const obj = sigKind === 'impact_events' || sigKind === 'sound_events'
          ? (def.events || []).find((e) => e.id === el.dataset.attackId)
          : (sigKind === 'markers' ? def.markers : (def[sigKind] || [])).find((x) => x.id === el.dataset.attackId);
        if (!obj) return;
        const field = el.dataset.attackField;
        if (el.type === 'checkbox') el.checked = !!obj[field];
        else el.value = obj[field] ?? '';
      });
    }
  }
  function syncAttackUi() {
    const def = studio.attackDraft;
    const sel = $('attack-definition');
    if (sel && studio.attackDefinitions) {
      const ids = Object.keys(studio.attackDefinitions);
      const sig = ids.join('|');
      if (sel.dataset.attackSig !== sig) {
        sel.innerHTML = '';
        ids.forEach((id) => { const o = document.createElement('option'); o.value = id; o.textContent = `${studio.attackDefinitions[id].name || id} (${id})`; sel.appendChild(o); });
        sel.dataset.attackSig = sig;
      }
      if (studio.attackId) sel.value = studio.attackId;
    }
    const pv = $('attack-preview-toggle'); if (pv) pv.checked = !!studio.attackActive;
    if (!def) { const st = $('attack-status'); if (st) st.textContent = 'No attack definition loaded'; return; }
    studio.perfCounters.fullStaticSyncs++;
    const dur = attackTimingDurations(def);
    const total = def.markers[def.markers.length - 1].attack_time_s;
    const srcDur = def.source_end_s - def.source_start_s;
    const validation = validateAttackDraftCachedJS(def);
    const errors = validation.errors || [];
    const setVal = (id, v, disabled = false) => { const el = $(id); if (!el) return; el.disabled = !!disabled; if (document.activeElement !== el) el.value = Number(v || 0).toFixed(3); };
    setVal('attack-windup-duration', dur.windup);
    setVal('attack-strike-duration', dur.strike);
    setVal('attack-recovery-duration', dur.recovery, !dur.hasRecovery);
    const addRec = $('attack-add-recovery-btn'); if (addRec) addRec.disabled = !!dur.hasRecovery;
    const note = $('attack-example-note');
    if (note) note.textContent = dur.hasRecovery
      ? `Total ${total.toFixed(3)} s · source ${srcDur.toFixed(3)} s → attack ${total.toFixed(3)} s (windup ${dur.windup.toFixed(3)} + strike ${dur.strike.toFixed(3)} + recovery ${dur.recovery.toFixed(3)} s; documented CA1 example 0.7 + 0.4 = 1.100 s → 0.7 + 0.3 = 1.000 s)`
      : `Total ${total.toFixed(3)} s · source ${srcDur.toFixed(3)} s → attack ${total.toFixed(3)} s (windup ${dur.windup.toFixed(3)} + strike ${dur.strike.toFixed(3)} s; documented CA1 example 0.7 + 0.4 = 1.100 s → 0.7 + 0.3 = 1.000 s)`;
    const valEl = $('attack-validation');
    if (valEl) valEl.textContent = errors.length ? `Validation errors: ${errors.join('; ')}` : `Validation OK · schema v${def.schema_version} · source clip ${def.source_clip_id} rev ${def.source_revision} (${def.source_content_fingerprint}) verified immutable · source keyframes never modified`;
    const status = $('attack-status');
    if (status) {
      const warns = studio.attackStoreWarnings?.length ? ` · store warnings: ${studio.attackStoreWarnings.join('; ')}` : '';
      status.textContent = `${def.attack_id} · ${def.status} · ${studio.attackActive ? 'PREVIEW ACTIVE (independent layer, event priority 65)' : 'preview off'} · ${studio.attackStatus || 'ready'}${warns}`;
    }
    const ct = currentAttackTime();
    const ev = evaluateAttackAt(def, ct, { canceled: !!studio.attackCanceled });
    const range = $('attack-time-range');
    if (range) { range.max = String(total); range.step = String(1 / (def.source_fps || 30)); if (document.activeElement !== range) range.value = String(ct); }
    const tl = $('attack-time-label'); if (tl) tl.textContent = `${ct.toFixed(3)} / ${total.toFixed(3)} s`;
    const disp = $('attack-display');
    if (disp) {
      disp.textContent = `Attack ${ct.toFixed(3)} / ${total.toFixed(3)} s · attack frame ${ev.attack_frame.toFixed(1)} · source ${ev.source_time_s.toFixed(3)} / ${srcDur.toFixed(3)} s (frame ${ev.source_frame.toFixed(1)}) · segment ${ev.segment_index} ${ev.segment_label} (${ev.segment_role}) · speed ${ev.playback_speed.toFixed(3)}× · windup=${ev.in_windup} strike=${ev.in_strike} recovery=${ev.in_recovery} can_cancel=${ev.can_cancel} · window semantics=${ev.active_window_semantics} · canceled=${ev.canceled} events_enabled=${ev.events_enabled} collision_eligible=${ev.collision_eligible}`;
    }
    const segSum = $('attack-segment-summary');
    if (segSum) {
      segSum.textContent = ev.segments.map((sg) => `[${sg.index}] ${sg.role}/${sg.label}: source ${sg.source_start_s.toFixed(3)}–${sg.source_end_s.toFixed(3)} s (f${sg.source_start_frame.toFixed(1)}–${sg.source_end_frame.toFixed(1)}) → attack ${sg.attack_start_s.toFixed(3)}–${sg.attack_end_s.toFixed(3)} s (f${sg.attack_start_frame.toFixed(1)}–${sg.attack_end_frame.toFixed(1)}), ${sg.attack_span_s.toFixed(3)} s @ ${sg.playback_speed.toFixed(3)}×`).join(' | ');
    }
    renderAttackTimeline(def, ev);
    syncAttackRows(def);
    const ca2 = $('attack-ca2-interface');
    if (ca2) {
      ca2.textContent = `Offline CA2 collision authoring/sweep (collision_evaluation_implemented=true; production hit/damage/GAS not implemented).\n` +
        `Shapes: ${ev.collision_shapes.map((s) => `${s.id}[${s.enabled ? 'on' : 'off'} ${s.role}/${s.shape_type} ${s.attachment_kind}:${s.socket || s.attachment_joint} ${s.event_mode} dims=${s.dimensions_m.join('x')} windows=${s.windows.map((w) => `${w.id}@${w.attack_start_s.toFixed(3)}-${w.attack_end_s.toFixed(3)}`).join(',') || 'none'} solver=${s.solver_evaluated}]`).join(' | ') || 'none'}\n` +
        `Sweep: ${JSON.stringify(ev.sweep_interface)}`;
    }
    const diag = $('attack-diagnostics');
    if (diag && detailsOpenFor('attack-diagnostics')) {
      setTextIfChanged(diag, JSON.stringify({
        schema_version: def.schema_version, attack_id: def.attack_id, status: def.status,
        source_clip_id: def.source_clip_id, source_revision: def.source_revision,
        source_content_fingerprint: def.source_content_fingerprint, rig_id: def.rig_id, source_fps: def.source_fps,
        source_start_s: def.source_start_s, source_end_s: def.source_end_s,
        baseline_duration_s: srcDur, total_duration_s: total,
        playback_speed_by_segment: ev.segments.map((s) => ({ role: s.role, speed: s.playback_speed, source_span_s: s.source_span_s, attack_span_s: s.attack_span_s })),
        markers: def.markers.length, active_windows: (def.active_windows || []).length,
        cancel_windows: (def.cancel_windows || []).length, recovery_windows: (def.recovery_windows || []).length,
        events: (def.events || []).length, collision_shapes: (def.collision_shapes || []).length,
        active_window_semantics: ev.active_window_semantics, events_enabled: ev.events_enabled,
        collision_eligible: ev.collision_eligible, target_mannequin: ev.target_mannequin,
        source_animations_immutable: true, collision_evaluation_implemented: true, production_combat_implemented: false,
        active: studio.attackActive, canceled: studio.attackCanceled, interrupted_at_s: studio.attackInterruptedAt,
      }, null, 1));
    }
    const logEl = $('attack-event-log');
    if (logEl && detailsOpenFor('attack-event-log')) {
      const canceledNote = studio.attackLedger?.canceled ? ' · CANCELED: future event emission and collision eligibility disabled for this attack instance' : '';
      setTextIfChanged(logEl, (studio.attackEventLog.length
        ? `One-shot event log (${studio.attackEventLog.length}): ` + studio.attackEventLog.map((e) => `${e.id}[${e.kind}]@${e.attack_time_s.toFixed(3)}s(${e.payload})`).join(', ')
        : 'One-shot event log: empty (start-boundary events fire once on play start; advances fire across (prev,next], inclusive end; scrubbing/pausing emit none)') + canceledNote);
    }
    if (typeof syncCollisionUi === 'function') syncCollisionUi();
    if (typeof syncInteractiveUi === 'function') syncInteractiveUi();
  }
  function loadAttackDefinitionDraft(def) {
    if (!def) return false;
    studio.attackDraft = clone(def);
    studio.attackId = def.attack_id;
    invalidateAttackDraftCache();
    if (!studio.attackDefinitions) studio.attackDefinitions = {};
    studio.attackDefinitions[def.attack_id] = clone(def);
    studio.attackScrubTime = 0; studio.attackEventLog = []; studio.attackCanceled = null; studio.attackInterruptedAt = null;
    studio.attackLedger = createAttackEventLedgerJS(); studio.collisionResult = null;
    syncAttackUi();
    if (typeof syncCollisionUi === 'function') syncCollisionUi();
    return true;
  }
  async function saveAttackDefinition() {
    const def = studio.attackDraft; if (!def) throw new Error('no attack definition draft');
    const res = await fetch('/api/studio/attack-definitions', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(def) });
    const data = await res.json();
    if (!res.ok) throw new Error(data.error || `save HTTP ${res.status}`);
    studio.attackDefinitions[def.attack_id] = clone(data.definition || def);
    studio.attackDraft = clone(data.definition || def);
    invalidateAttackDraftCache();
    studio.attackStatus = `Saved ${def.attack_id} (versioned attack-definition store; source animation immutable)`;
    syncAttackUi();
    toast(studio.attackStatus);
    return data;
  }
  async function reloadAttackDefinition() {
    const id = studio.attackDraft?.attack_id || studio.attackId;
    const wasActive = studio.attackActive;
    const res = await fetch('/api/studio/attack-definitions');
    const data = await res.json();
    if (!res.ok) throw new Error(data.error || `reload HTTP ${res.status}`);
    studio.attackDefinitions = clone(data.definitions || studio.attackDefinitions || {});
    studio.attackStoreWarnings = clone(data.warnings || []);
    studio.attackBaseline = clone(data.tracked_example || studio.attackBaseline || studio.attackDefinitions[id]);
    const found = studio.attackDefinitions[id];
    if (!found) throw new Error(`attack definition ${id} not found`);
    if (wasActive) exitAttackPreview();
    loadAttackDefinitionDraft(found);
    studio.attackStatus = `Reloaded ${id} from versioned store`;
    syncAttackUi();
    if (wasActive) enterAttackPreview(id); else evaluateAndRender(true);
    return clone(found);
  }
  async function resetAttackExample() {
    const id = studio.attackDraft?.attack_id || studio.attackId;
    const wasActive = studio.attackActive;
    try {
      await fetch('/api/studio/attack-definitions/delete', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ attack_id: id }) });
    } catch (_) {}
    const res = await fetch('/api/studio/attack-definitions');
    const data = await res.json();
    if (res.ok) {
      studio.attackDefinitions = clone(data.definitions || {});
      studio.attackStoreWarnings = clone(data.warnings || []);
      const tracked = clone(data.tracked_example || studio.attackBaseline);
      if (tracked) { studio.attackDefinitions[tracked.attack_id] = tracked; studio.attackBaseline = clone(tracked); }
      const found = data.tracked_example || studio.attackDefinitions[id];
      if (found) {
        if (wasActive) exitAttackPreview();
        loadAttackDefinitionDraft(found);
        studio.attackStatus = 'Reset to tracked CA1 example (0.7 s windup + 0.4 s strike → 0.7 s + 0.3 s = 1.0 s total; baseline 1.1 s)';
        syncAttackUi();
        if (wasActive) enterAttackPreview(found.attack_id); else evaluateAndRender(true);
        return clone(found);
      }
    }
    if (studio.attackBaseline) {
      if (wasActive) exitAttackPreview();
      loadAttackDefinitionDraft(studio.attackBaseline);
      studio.attackStatus = 'Reset to tracked CA1 example (local baseline)';
      syncAttackUi();
      return clone(studio.attackBaseline);
    }
    throw new Error('no tracked attack example available');
  }
  function bindAttackUi() {
    const sec = $('studio-attack-section'); if (!sec) return;
    sec.querySelectorAll('details').forEach((d) => d.addEventListener('toggle', () => { if (d.open && studio.attackDraft) syncAttackUi(); }));
    const sel = $('attack-definition'); if (sel) sel.addEventListener('change', (e) => selectAttackDefinition(e.target.value));
    const pv = $('attack-preview-toggle');
    if (pv) pv.addEventListener('change', (e) => { if (e.target.checked) { try { enterAttackPreview(); } catch (err) { toast(err.message, true); e.target.checked = false; } } else exitAttackPreview(); });
    const bindAsync = (id, fn, label) => { const el = $(id); if (el) el.addEventListener('click', () => fn().catch((err) => toast(`${label} failed: ${err.message}`, true))); };
    bindAsync('attack-save-btn', saveAttackDefinition, 'Save attack');
    bindAsync('attack-reload-btn', reloadAttackDefinition, 'Reload attack');
    bindAsync('attack-reset-example-btn', resetAttackExample, 'Reset attack example');
    const play = $('attack-play-btn'); if (play) play.addEventListener('click', () => playAttack());
    const pause = $('attack-pause-btn'); if (pause) pause.addEventListener('click', () => pauseAttack());
    const prev = $('attack-prev-frame'); if (prev) prev.addEventListener('click', () => stepAttackFrame(-1));
    const next = $('attack-next-frame'); if (next) next.addEventListener('click', () => stepAttackFrame(1));
    const cancel = $('attack-cancel-btn'); if (cancel) cancel.addEventListener('click', () => { const r = cancelAttack(); if (!r.canceled) toast(studio.attackStatus, true); });
    const applyDurations = () => {
      const def = studio.attackDraft; if (!def) return;
      const w = Number($('attack-windup-duration')?.value);
      const st = Number($('attack-strike-duration')?.value);
      const rec = Number($('attack-recovery-duration')?.value);
      if (!Number.isFinite(w) || !Number.isFinite(st)) return;
      if (!applyAttackTimingDurations(def, w, st, Number.isFinite(rec) ? rec : 0)) return;
      attackAfterChange(`Retimed durations: windup ${w.toFixed(3)} s + strike ${st.toFixed(3)} s${attackTimingDurations(def).hasRecovery ? ' + recovery ' + rec.toFixed(3) + ' s' : ''}`);
    };
    ['attack-windup-duration', 'attack-strike-duration', 'attack-recovery-duration'].forEach((id) => {
      const el = $(id); if (el) el.addEventListener('change', applyDurations);
    });
    const addRec = $('attack-add-recovery-btn'); if (addRec) addRec.addEventListener('click', () => addAttackRecoveryPhase());
    const addMarker = $('attack-add-marker-btn'); if (addMarker) addMarker.addEventListener('click', () => { const m = addAttackMarkerAtPlayhead(); if (!m) toast('Could not insert marker in current segment', true); });
    const addActive = $('attack-add-active-btn'); if (addActive) addActive.addEventListener('click', () => addAttackWindow('active_windows'));
    const addImpact = $('attack-add-impact-btn'); if (addImpact) addImpact.addEventListener('click', () => addAttackEvent('impact'));
    const addSound = $('attack-add-sound-btn'); if (addSound) addSound.addEventListener('click', () => addAttackEvent('sound'));
    const addCancel = $('attack-add-cancel-btn'); if (addCancel) addCancel.addEventListener('click', () => addAttackWindow('cancel_windows'));
    const addRecWin = $('attack-add-recovery-window-btn'); if (addRecWin) addRecWin.addEventListener('click', () => addAttackWindow('recovery_windows'));
    const range = $('attack-time-range'); if (range) range.addEventListener('input', (e) => setAttackTime(Number(e.target.value), true));
    sec.addEventListener('input', (e) => {
      const el = e.target.closest('[data-attack-group]'); if (!el) return;
      const group = el.dataset.attackGroup === 'impact_events' || el.dataset.attackGroup === 'sound_events' ? 'events' : el.dataset.attackGroup;
      attackInputChange(group, el.dataset.attackId, el.dataset.attackField, el.type === 'checkbox' ? el.checked : el.value, el.type === 'checkbox');
    });
    sec.addEventListener('change', (e) => {
      const el = e.target.closest('[data-attack-group]'); if (!el) return;
      if (el.tagName !== 'SELECT' && el.type !== 'checkbox') return;
      const group = el.dataset.attackGroup === 'impact_events' || el.dataset.attackGroup === 'sound_events' ? 'events' : el.dataset.attackGroup;
      attackInputChange(group, el.dataset.attackId, el.dataset.attackField, el.type === 'checkbox' ? el.checked : el.value, el.type === 'checkbox');
    });
    sec.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-attack-delete]'); if (!btn) return;
      deleteAttackItem(btn.dataset.attackDelete, btn.dataset.attackId);
    });
  }

  // ---------- CA2 collision authoring UI, overlays & target mannequin controls ----------
  function escHtmlAttr(v) {
    return String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }
  function collisionTarget(def = studio.attackDraft) {
    if (!def) return defaultTargetMannequinJS();
    if (!def.target_mannequin) def.target_mannequin = defaultTargetMannequinJS();
    const t = def.target_mannequin;
    if (!t.position_m) t.position_m = [0, 1.25, 0];
    if (!t.velocity_m_s) t.velocity_m_s = [0, 0];
    return t;
  }
  function collisionAccuracy(def = studio.attackDraft) {
    const sw = def?.sweep_interface || {};
    return {
      sample_spacing_m: Number(sw.sample_spacing_m) || 0.025,
      max_rotation_per_step_deg: Number(sw.max_rotation_per_step_deg) || 15,
      max_substeps: Number(sw.max_substeps) || 64,
      max_time_step_s: Number(sw.max_time_step_s) || 0.05,
    };
  }
  function collisionAfterChange(message = '') {
    const def = studio.attackDraft; if (!def) return;
    studio.collisionResult = null; studio.collisionScenarioNote = message || studio.collisionScenarioNote;
    attackAfterChange(message);
    syncCollisionUi();
  }
  function collisionShapeById(id) {
    return (studio.attackDraft?.collision_shapes || []).find((sh) => sh.id === id) || null;
  }
  function buildCollisionShapeCardHtml(def, sh) {
    const id = escHtmlAttr(sh.id);
    const opt = (vals, cur) => vals.map((v) => `<option value="${v}"${v === cur ? ' selected' : ''}>${v}</option>`).join('');
    const kind = sh.attachment_kind || 'joint';
    const evMode = sh.event_mode || 'swept';
    const t = Q.quatNormalize(sh.local_rotation_xyzw || [0, 0, 0, 1]);
    const e = quatToEulerDegXYZ(t);
    const pos = sh.local_translation || [0, 0, 0], dims = sh.dimensions_m || [1, 1, 1];
    const wins = (sh.source_windows || []).map((w) => `<div class="collision-shape-window-row" data-collision-window-id="${escHtmlAttr(w.id)}">
      <span class="hint mono">${escHtmlAttr(w.id)}</span>
      <input type="number" step="0.01" title="Source start (s)" data-collision-shape-id="${id}" data-collision-window-id="${escHtmlAttr(w.id)}" data-collision-window-field="source_start_s" value="${Number(w.source_start_s).toFixed(3)}">
      <input type="number" step="0.01" title="Source end (s)" data-collision-shape-id="${id}" data-collision-window-id="${escHtmlAttr(w.id)}" data-collision-window-field="source_end_s" value="${Number(w.source_end_s).toFixed(3)}">
      <button class="btn tiny" type="button" data-collision-window-action="delete" data-collision-shape-id="${id}" data-collision-window-id="${escHtmlAttr(w.id)}">×</button>
    </div>`).join('');
    return `<div class="collision-shape-card${sh.enabled === false ? ' disabled' : ''}" data-collision-shape-card="${id}">
      <div class="collision-shape-head">
        <input type="checkbox" title="Enabled" data-collision-shape-toggle="${id}"${sh.enabled !== false ? ' checked' : ''}>
        <span class="shape-id">${id}</span>
        <select title="Role" data-collision-shape-id="${id}" data-collision-shape-field="role">${opt(['attack_volume', 'hurtbox', 'block_volume', 'world_proxy'], sh.role || 'attack_volume')}</select>
        <select title="Shape type" data-collision-shape-id="${id}" data-collision-shape-field="shape_type">${opt(['sphere', 'capsule', 'box'], sh.shape_type || 'capsule')}</select>
        <select title="Event mode" data-collision-shape-id="${id}" data-collision-shape-field="event_mode">${opt(['swept', 'instant'], evMode)}</select>
        <button class="btn tiny" type="button" data-collision-shape-action="delete" data-collision-shape-id="${id}">Delete</button>
      </div>
      <div class="collision-shape-grid">
        <label>Attachment<select data-collision-shape-id="${id}" data-collision-shape-field="attachment_kind">${opt(['equipment_socket', 'socket', 'joint'], kind)}</select></label>
        <label>Joint<input type="text" data-collision-shape-id="${id}" data-collision-shape-field="attachment_joint" value="${escHtmlAttr(sh.attachment_joint || '')}"></label>
        <label>Socket<input type="text" data-collision-shape-id="${id}" data-collision-shape-field="socket" value="${escHtmlAttr(sh.socket || '')}" placeholder="socket_grip.R"></label>
        <label>Local X (m)<input type="number" step="0.01" data-collision-shape-id="${id}" data-collision-shape-field="local_x" value="${Number(pos[0]).toFixed(3)}"></label>
        <label>Local Y (m)<input type="number" step="0.01" data-collision-shape-id="${id}" data-collision-shape-field="local_y" value="${Number(pos[1]).toFixed(3)}"></label>
        <label>Local Z (m)<input type="number" step="0.01" data-collision-shape-id="${id}" data-collision-shape-field="local_z" value="${Number(pos[2]).toFixed(3)}"></label>
        <label>Orient X°<input type="number" step="1" data-collision-shape-id="${id}" data-collision-shape-field="orient_x" value="${e[0].toFixed(1)}"></label>
        <label>Orient Y°<input type="number" step="1" data-collision-shape-id="${id}" data-collision-shape-field="orient_y" value="${e[1].toFixed(1)}"></label>
        <label>Orient Z°<input type="number" step="1" data-collision-shape-id="${id}" data-collision-shape-field="orient_z" value="${e[2].toFixed(1)}"></label>
        <label>Dim X (m)<input type="number" step="0.01" min="0.001" data-collision-shape-id="${id}" data-collision-shape-field="dim_x" value="${Number(dims[0]).toFixed(3)}"></label>
        <label>Dim Y / len (m)<input type="number" step="0.01" min="0.001" data-collision-shape-id="${id}" data-collision-shape-field="dim_y" value="${Number(dims[1]).toFixed(3)}"></label>
        <label>Dim Z (m)<input type="number" step="0.01" min="0.001" data-collision-shape-id="${id}" data-collision-shape-field="dim_z" value="${Number(dims[2]).toFixed(3)}"></label>
        <label>One-shot<input type="checkbox" data-collision-shape-id="${id}" data-collision-shape-field="one_shot"${sh.one_shot !== false ? ' checked' : ''}></label>
        <label>Instant time (source s)<input type="number" step="0.01" data-collision-shape-id="${id}" data-collision-shape-field="instant_source_time_s" value="${sh.instant_source_time_s != null ? Number(sh.instant_source_time_s).toFixed(3) : ''}"></label>
      </div>
      <div class="shape-windows">
        <div class="hint">Active source windows [start,end) · shape current event: ${escHtmlAttr(evMode)}</div>
        ${wins}
        <button class="btn tiny" type="button" data-collision-window-action="add" data-collision-shape-id="${id}">Add window at playhead</button>
      </div>
    </div>`;
  }
  function syncCollisionShapeRows(def) {
    const host = $('collision-shape-list'); if (!host || !def) return;
    const shapes = def.collision_shapes || [];
    const sig = shapes.map((sh) => `${sh.id}:${sh.shape_type}:${sh.attachment_kind || 'joint'}:${sh.event_mode || 'swept'}:${(sh.source_windows || []).map((w) => w.id).join(',')}`).join('|');
    if (host.dataset.collisionSig !== sig) {
      host.innerHTML = shapes.map((sh) => buildCollisionShapeCardHtml(def, sh)).join('');
      host.dataset.collisionSig = sig;
    }
    for (const sh of shapes) {
      const card = host.querySelector(`[data-collision-shape-card="${CSS.escape(sh.id)}"]`); if (!card) continue;
      card.classList.toggle('disabled', sh.enabled === false);
      const set = (field, val) => {
        const el = card.querySelector(`[data-collision-shape-field="${field}"]`);
        if (!el || document.activeElement === el) return;
        if (el.type === 'checkbox') { if (el.checked !== !!val) el.checked = !!val; }
        else if (el.value !== String(val ?? '')) el.value = val ?? '';
      };
      set('role', sh.role); set('shape_type', sh.shape_type); set('event_mode', sh.event_mode || 'swept');
      set('attachment_kind', sh.attachment_kind || 'joint'); set('attachment_joint', sh.attachment_joint || ''); set('socket', sh.socket || '');
      const pos = sh.local_translation || [0, 0, 0], dims = sh.dimensions_m || [0, 0, 0];
      const e = quatToEulerDegXYZ(Q.quatNormalize(sh.local_rotation_xyzw || [0, 0, 0, 1]));
      set('local_x', pos[0].toFixed(3)); set('local_y', pos[1].toFixed(3)); set('local_z', pos[2].toFixed(3));
      set('orient_x', e[0].toFixed(1)); set('orient_y', e[1].toFixed(1)); set('orient_z', e[2].toFixed(1));
      set('dim_x', dims[0].toFixed(3)); set('dim_y', dims[1].toFixed(3)); set('dim_z', dims[2].toFixed(3));
      set('one_shot', sh.one_shot !== false);
      set('instant_source_time_s', sh.instant_source_time_s != null ? Number(sh.instant_source_time_s).toFixed(3) : '');
      const toggle = card.querySelector(`[data-collision-shape-toggle="${CSS.escape(sh.id)}"]`);
      if (toggle && document.activeElement !== toggle) toggle.checked = sh.enabled !== false;
      for (const w of (sh.source_windows || [])) {
        for (const field of ['source_start_s', 'source_end_s']) {
          const el = card.querySelector(`[data-collision-window-id="${CSS.escape(w.id)}"][data-collision-window-field="${field}"]`);
          if (el && document.activeElement !== el) el.value = Number(w[field]).toFixed(3);
        }
      }
    }
  }
  function syncCollisionUi() {
    const def = studio.attackDraft; if (!def) return;
    studio.perfCounters.fullStaticSyncs++;
    const target = collisionTarget(def);
    const setField = (id, val, isCheck = false) => {
      const el = $(id); if (!el || document.activeElement === el) return;
      if (isCheck) { if (el.checked !== !!val) el.checked = !!val; }
      else setValueIfChanged(el, val);
    };
    setField('collision-target-x', Number(target.position_m[0]).toFixed(2));
    setField('collision-target-y', Number(target.position_m[1]).toFixed(2));
    setField('collision-target-z', Number(target.position_m[2]).toFixed(2));
    setField('collision-target-yaw', Number(target.yaw_deg).toFixed(1));
    setField('collision-target-height', Number(target.height_scale).toFixed(2));
    setField('collision-target-width', Number(target.width_scale).toFixed(2));
    setField('collision-target-vx', Number(target.velocity_m_s[0]).toFixed(2));
    setField('collision-target-vy', Number(target.velocity_m_s[1]).toFixed(2));
    setField('collision-target-shield', target.shield_blocking, true);
    const crouch = $('collision-target-crouch');
    if (crouch && document.activeElement !== crouch) crouch.value = String(target.crouch);
    const crl = $('collision-target-crouch-label'); if (crl) crl.textContent = Number(target.crouch).toFixed(2);
    const acc = collisionAccuracy(def);
    setField('collision-sample-spacing', String(acc.sample_spacing_m));
    setField('collision-max-rotation', String(acc.max_rotation_per_step_deg));
    setField('collision-max-substeps', String(acc.max_substeps));
    setField('collision-max-time', String(acc.max_time_step_s));
    if (typeof syncInteractiveTargetInputs === 'function') syncInteractiveTargetInputs();
    const auto = $('collision-auto-toggle'); if (auto) auto.checked = !!studio.collisionAuto;
    const ref = $('collision-reference-toggle'); if (ref) ref.checked = !!studio.collisionCompareReference;
    for (const k of ['shapes', 'ghosts', 'paths', 'contacts', 'target']) {
      const cb = $(`collision-overlay-${k}`); if (cb) cb.checked = studio.collisionOverlays[k] !== false;
    }
    syncCollisionShapeRows(def);
    const res = studio.collisionResult;
    const status = $('collision-status');
    if (status) {
      const val = validateAttackDraftCachedJS(def);
      const valText = val.ok ? 'definition valid' : `definition errors: ${val.errors.join('; ')}`;
      if (!res) setTextIfChanged(status, `${def.attack_id} · ${valText} · ${studio.collisionScenarioNote || 'ready'} · no sweep evaluated yet (live shapes update with attack timeline; click Evaluate sweep)`);
      else if (res.error) setTextIfChanged(status, `${def.attack_id} · sweep error: ${res.error} · ${valText}`);
      else setTextIfChanged(status, `${def.attack_id} · ${valText} · ${studio.collisionScenarioNote || 'offline sweep'} · ${res.canceled ? 'CANCELED (events/collision disabled)' : (res.miss ? 'MISS' : res.contacts.map((c) => `${c.outcome.toUpperCase()} ${c.shape_id}→${c.target_shape_id}@${c.attack_time_s.toFixed(3)}s`).join(' | '))}`);
    }
    const summary = $('collision-summary');
    if (summary) {
      if (!res) summary.textContent = 'Sweep result: not evaluated';
      else if (res.error) summary.textContent = `Sweep error: ${res.error}`;
      else summary.textContent = `Sweep: contacts=${res.contacts.length} miss=${res.miss} canceled=${res.canceled} collision_eligible=${res.collision_eligible} · window semantics=${res.active_window_semantics} · samples=${res.samples_evaluated} (refine=${res.refinement_samples}) · queries=${res.queries} · substeps=${res.substeps_evaluated}/${res.max_substeps} · status=${res.result_status || (res.subdivision_budget_exhausted ? 'uncertain_incomplete' : 'complete')}${res.uncertain || res.incomplete ? ' (UNCERTAIN/INCOMPLETE)' : ''} · budget_exhausted=${res.subdivision_budget_exhausted}${res.budget_exhausted_windows.length ? ' [' + res.budget_exhausted_windows.join(',') + ']' : ''}${(res.warnings || []).length ? ' · warnings=' + res.warnings.join(';') : ''} · duplicate_contacts_suppressed=${res.duplicate_contacts_suppressed} · previously_hit_suppressed=${res.previously_hit_suppressed} · cost=${Number(res.solve_ms).toFixed(2)} ms${res.ui_round_trip_ms != null ? ` · round-trip=${Number(res.ui_round_trip_ms).toFixed(1)} ms (${res.solver_transport || 'local'})` : ''} · FPS independent (ignored fps=${res.presentation_fps_ignored}) · instance=${res.instance_id}`;
    }
    const contactsEl = $('collision-contacts');
    if (contactsEl) {
      if (!res || res.error) contactsEl.textContent = 'Contacts: none';
      else if (!res.contacts.length) contactsEl.textContent = `Contacts: none (miss)${res.instant_shapes?.length ? ' · instant: ' + res.instant_shapes.map((x) => `${x.shape_id}:${x.status}`).join(', ') : ''}`;
      else contactsEl.textContent = 'Contacts: ' + res.contacts.map((c) => `${c.outcome.toUpperCase()} ${c.shape_id} -> ${c.target_shape_id} (${c.target_role}, ${c.event_mode}${c.one_shot ? ', one-shot' : ''}) @ attack ${c.attack_time_s.toFixed(4)}s / source ${c.source_time_s.toFixed(4)}s pos=[${c.position.map((v) => v.toFixed(3)).join(',')}] n=[${c.normal.map((v) => v.toFixed(2)).join(',')}] pen=${c.penetration_m.toFixed(4)}m key=${c.contact_key}`).join(' | ') + (res.instant_shapes?.length ? ' · instant: ' + res.instant_shapes.map((x) => `${x.shape_id}:${x.status}`).join(', ') : '');
    }
    const refEl = $('collision-reference');
    if (refEl) {
      if (!res || res.error) refEl.textContent = 'Dense reference: not compared';
      else if (!res.reference) refEl.textContent = 'Dense reference: not compared (enable Compare dense reference 8×)';
      else refEl.textContent = `Dense reference: contacts=${res.reference.contacts} agreement=${res.reference.agreement} presence=${res.reference.contact_presence_match} outcome=${res.reference.outcome_match} max_time_delta=${res.reference.max_contact_time_delta_s.toFixed(6)}s max_pos_delta=${res.reference.max_contact_position_delta_m.toFixed(6)}m samples=${res.reference.samples_evaluated} queries=${res.reference.queries} budget_exhausted=${res.reference.subdivision_budget_exhausted} cost=${Number(res.reference.solve_ms).toFixed(2)} ms`;
    }
    const diag = $('collision-diagnostics');
    if (diag && detailsOpenFor('collision-diagnostics')) {
      const diagObj = {
        source_clip_id: def.source_clip_id, source_revision: def.source_revision, source_content_fingerprint: def.source_content_fingerprint,
        active_window_semantics: ACTIVE_WINDOW_SEMANTICS, active_windows: def.active_windows,
        target_mannequin: target, accuracy: acc,
        shapes: (def.collision_shapes || []).map((sh) => ({ id: sh.id, enabled: sh.enabled !== false, role: sh.role, shape_type: sh.shape_type, attachment_kind: sh.attachment_kind, attachment_joint: sh.attachment_joint, socket: sh.socket, local_translation: sh.local_translation, local_rotation_xyzw: sh.local_rotation_xyzw, dimensions_m: sh.dimensions_m, event_mode: sh.event_mode, one_shot: sh.one_shot, instant_source_time_s: sh.instant_source_time_s, source_windows: sh.source_windows })),
        result: res && !res.error ? {
          canceled: res.canceled, collision_eligible: res.collision_eligible, miss: res.miss,
          instance_id: res.instance_id, ledger_keys: res.ledger_keys, duplicate_contacts_suppressed: res.duplicate_contacts_suppressed,
          previously_hit_suppressed: res.previously_hit_suppressed, samples_evaluated: res.samples_evaluated, queries: res.queries,
          refinement_samples: res.refinement_samples, substeps_evaluated: res.substeps_evaluated, max_substeps: res.max_substeps,
          subdivision_budget_exhausted: res.subdivision_budget_exhausted, budget_exhausted_windows: res.budget_exhausted_windows,
          result_status: res.result_status ?? (res.subdivision_budget_exhausted ? 'uncertain_incomplete' : 'complete'), uncertain: !!res.uncertain, incomplete: !!res.incomplete, warnings: res.warnings || [],
          windows: res.windows, instant_shapes: res.instant_shapes, contacts: res.contacts, sweep_sample_count: res.sweep_samples.length,
          sweep_paths: res.sweep_paths.map((p) => ({ shape_id: p.shape_id, window_id: p.window_id, samples: p.base_points.length })),
          reference: res.reference, solve_ms: res.solve_ms, ui_round_trip_ms: res.ui_round_trip_ms ?? null, solver_transport: res.solver_transport || 'local', sampling_independent_of_render_fps: res.sampling_independent_of_render_fps,
          presentation_fps_ignored: res.presentation_fps_ignored,
        } : (res?.error ? { error: res.error } : null),
        overlays: studio.collisionOverlays,
      };
      setTextIfChanged(diag, JSON.stringify(diagObj, null, 1));
    }
  }
  function collisionSourceTimeAtPlayhead(def) {
    const t = currentAttackTime();
    return Q.retimeToSource(attackRetimePoints(def), t);
  }
  function addCollisionShape(kind) {
    const def = studio.attackDraft; if (!def) return null;
    if (!Array.isArray(def.collision_shapes)) def.collision_shapes = [];
    const used = def.collision_shapes.map((s) => s.id);
    const id = uniqueAttackId(`shape_${kind}`, used);
    const active = (def.active_windows || [])[0] || { id: 'active', source_start_s: def.source_start_s, source_end_s: def.source_end_s };
    const winStart = clamp(Number(active.source_start_s), def.source_start_s, def.source_end_s - 0.05);
    const winEnd = Math.min(def.source_end_s, Math.max(winStart + 0.05, Number(active.source_end_s)));
    const base = {
      id, enabled: true, role: 'attack_volume', shape_type: kind, attachment_kind: 'equipment_socket',
      attachment_joint: 'mixamorig:RightHand', socket: 'socket_grip.R', local_translation: [0, 0.45, 0],
      local_rotation_xyzw: [0, 0, 0, 1], dimensions_m: [0.09, 0.2, 0.09],
      source_windows: [], event_mode: 'swept', one_shot: true, instant_source_time_s: null,
    };
    if (kind === 'sphere') {
      base.event_mode = 'instant'; base.local_translation = [0, 0.8, 0]; base.dimensions_m = [0.1, 0.2, 0.2];
      base.instant_source_time_s = clamp((winStart + winEnd) * 0.5, def.source_start_s, def.source_end_s);
    } else if (kind === 'capsule') {
      base.dimensions_m = [0.045, 0.78, 0.045];
      base.source_windows = [{ id: uniqueAttackId('window', def.collision_shapes.flatMap((x) => x.source_windows || []).map((w) => w.id)), label: 'shape active window', source_start_s: winStart, source_end_s: winEnd }];
    } else {
      base.dimensions_m = [0.12, 0.18, 0.06];
      base.source_windows = [{ id: uniqueAttackId('window', def.collision_shapes.flatMap((x) => x.source_windows || []).map((w) => w.id)), label: 'shape active window', source_start_s: winStart, source_end_s: winEnd }];
    }
    def.collision_shapes.push(base);
    collisionAfterChange(`Added ${kind} collision shape ${id}`);
    return base;
  }
  function deleteCollisionShape(id) {
    const def = studio.attackDraft; if (!def) return false;
    const before = def.collision_shapes.length;
    def.collision_shapes = def.collision_shapes.filter((sh) => sh.id !== id);
    if (def.collision_shapes.length === before) return false;
    collisionAfterChange(`Deleted collision shape ${id}`);
    return true;
  }
  function addCollisionShapeWindow(shapeId) {
    const def = studio.attackDraft; const sh = collisionShapeById(shapeId); if (!sh) return null;
    sh.source_windows = sh.source_windows || [];
    const ids = (def.collision_shapes || []).flatMap((x) => (x.source_windows || []).map((w) => w.id));
    const src = collisionSourceTimeAtPlayhead(def);
    const start = clamp(src, def.source_start_s, def.source_end_s - 0.05);
    const end = Math.min(def.source_end_s, start + 0.1);
    const win = { id: uniqueAttackId('window', ids), label: 'shape active window', source_start_s: Math.round(start * 1e6) / 1e6, source_end_s: Math.round(Math.max(start + 0.01, end) * 1e6) / 1e6 };
    sh.source_windows.push(win);
    collisionAfterChange(`Added window ${win.id} to ${shapeId}`);
    return clone(win);
  }
  function deleteCollisionShapeWindow(shapeId, windowId) {
    const sh = collisionShapeById(shapeId); if (!sh) return false;
    const before = (sh.source_windows || []).length;
    sh.source_windows = (sh.source_windows || []).filter((w) => w.id !== windowId);
    if (sh.source_windows.length === before) return false;
    collisionAfterChange(`Deleted window ${windowId} from ${shapeId}`);
    return true;
  }
  function buildCollisionRequestJS(def, options = {}) {
    const acc = collisionAccuracy(def);
    const target = clone(collisionTarget(def));
    const baseConfig = clone(studio.config);
    baseConfig.events = (baseConfig.events || []).filter((ev) => ev.clip_id !== def.source_clip_id &&
      !String(ev.id).startsWith('attack_timeline_') && !String(ev.id).startsWith('interactive_attack_') &&
      !(studio.interactive?.active && ev.id === 'shield_guard'));
    const config = ensureAttackEventJS(baseConfig, def, studio.payload.joints);
    return {
      state: studio.state,
      revision: studio.collisionRequestRevision || 0,
      timeline_time: 0,
      config_override: config,
      attention_override: studio.attention,
      actor_facing_override: clone(studio.actorFacing || defaultActorFacingJS()),
      ik_override: studio.ikContact,
      shield_target_override: studio.shieldTarget,
      equipment_override: studio.equipment,
      contact_correction_override: studio.contactCorrection,
      authored_clips_override: studio.authoredClips || studio.payload.authored_clips,
      attack_override: def,
      target_mannequin_override: target,
      accuracy_override: acc,
      compare_reference: options.compareReference ?? studio.collisionCompareReference,
      already_hit_keys: options.alreadyHitKeys || [],
      instance_id: options.instanceId || 'attack_instance_preview',
      canceled: !!(options.canceled ?? (studio.interactive?.active ? false : studio.attackCanceled)),
      render_fps: options.renderFps ?? null,
    };
  }
  function runCollisionSweepLocal(options = {}) {
    const def = studio.attackDraft; if (!def) return null;
    const acc = collisionAccuracy(def);
    const target = clone(collisionTarget(def));
    return evaluateCollisionOfflineJS(def, target, acc, {
      canceled: options.canceled ?? !!studio.attackCanceled,
      alreadyHitKeys: options.alreadyHitKeys || [],
      instanceId: options.instanceId || 'attack_instance_preview',
      compareReference: options.compareReference ?? studio.collisionCompareReference,
      renderFps: options.renderFps ?? null,
      config: studio.config,
      attentionOverride: studio.attention,
      ikOverride: studio.ikContact,
      shieldOverride: studio.shieldTarget,
      authoredClips: studio.authoredClips || studio.payload.authored_clips,
      contactCorrection: studio.contactCorrection,
      equipment: studio.equipment,
      actorFacing: clone(studio.actorFacing || defaultActorFacingJS()),
    });
  }
  async function runCollisionSweep(options = {}) {
    const def = studio.attackDraft; if (!def) return null;
    clearTimeout(studio._collisionTimer);
    if (!studio.attackActive && !studio.interactive?.active) {
      const savedTime = studio.attackScrubTime || 0;
      const wasAuto = studio.collisionAuto; studio.collisionAuto = false;
      try { enterAttackPreview(); } catch (_) {} finally { studio.collisionAuto = wasAuto; }
      if (savedTime > 0) setAttackTime(savedTime, true);
    }
    cancelPendingCollisionRequest();
    const reqId = studio.collisionRequestRevision;
    const draftRev = studio._attackDraftRevision || 0;
    const sourceVer = studio._sourceContentVersion || 0;
    const attackId = studio.attackId;
    const canceledAtStart = studio.interactive?.active ? false : !!studio.attackCanceled;
    const controller = new AbortController();
    studio.collisionAbortController = controller;
    studio.collisionBusy = true;
    const status = $('collision-status');
    if (status) setTextIfChanged(status, `${def.attack_id} · evaluating offline sweep asynchronously in Rust (${studio.collisionCompareReference ? 'with dense reference 8×' : 'adaptive sweep'})…`);
    studio.perfCounters.collisionAsyncRequests++;
    const requestBody = buildCollisionRequestJS(def, options);
    const t0 = performance.now();
    try {
      const res = await fetch('/api/studio/collision/evaluate', {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(requestBody), signal: controller.signal,
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data.error || `collision HTTP ${res.status}`);
      const stale = reqId !== studio.collisionRequestRevision || draftRev !== (studio._attackDraftRevision || 0) ||
        sourceVer !== (studio._sourceContentVersion || 0) || attackId !== studio.attackId || canceledAtStart !== (studio.interactive?.active ? false : !!studio.attackCanceled);
      if (stale) {
        studio.perfCounters.collisionStaleRejected++;
        if (reqId === studio.collisionRequestRevision) { studio.collisionBusy = false; studio.collisionAbortController = null; }
        return null;
      }
      const evaluation = data.evaluation;
      if (!evaluation) throw new Error('collision response missing evaluation');
      evaluation.ui_round_trip_ms = performance.now() - t0;
      evaluation.solver_transport = 'rust_async_endpoint';
      studio.collisionResult = evaluation;
      studio.collisionBusy = false; studio.collisionAbortController = null;
      studio._collisionOverlayStamp = null;
      studio.overlayDirty = true; studio.sceneDirty = true; requestStudioFrame();
      if (studio.viewer) studio.viewer.collisionResultRef = null;
      syncCollisionUi();
      if (!studio.interactive?.active) {
        renderAttackTimeline(def, evaluateAttackAt(def, currentAttackTime(), { canceled: !!studio.attackCanceled }));
        updateAttackLiveUi();
      } else {
        studio.poseDirty = true; studio.overlayDirty = true; studio.sceneDirty = true; requestStudioFrame();
        syncInteractiveUi();
      }
      return clone(evaluation);
    } catch (err) {
      if (err?.name === 'AbortError' || reqId !== studio.collisionRequestRevision) {
        studio.perfCounters.collisionStaleRejected++;
        if (reqId === studio.collisionRequestRevision) { studio.collisionBusy = false; studio.collisionAbortController = null; }
        return null;
      }
      studio.collisionBusy = false; studio.collisionAbortController = null;
      studio.collisionResult = { error: err.message };
      studio.overlayDirty = true; studio.sceneDirty = true; requestStudioFrame();
      syncCollisionUi();
      toast(`Collision sweep failed: ${err.message}`, true);
      throw err;
    }
  }
  async function applyCollisionScenario(name) {
    const def = studio.attackDraft; if (!def) return null;
    const base = defaultTargetMannequinJS();
    const cfgs = {
      contact: { ...base, position_m: [0, 1.25, 0] },
      reach_miss: { ...base, position_m: [0, 2.4, 0] },
      crouch_miss: { ...base, crouch: 1.0 },
      shield_block: { ...base, shield_blocking: true },
      moving_target: { ...base, position_m: [0, 1.8, 0], velocity_m_s: [0, -1.4] },
      narrow_fast: { ...base, width_scale: 0.25 },
      instant_impact: { ...base, position_m: [-0.08, 1.15, 0] },
      repeated_hit: { ...base },
    };
    def.target_mannequin = clone(cfgs[name] || base);
    const instantOnly = name === 'instant_impact';
    for (const sh of (def.collision_shapes || [])) {
      if (sh.id === 'sword_blade_capsule') sh.enabled = !instantOnly;
      else if (sh.id === 'sword_impact_sphere') sh.enabled = instantOnly;
      else if (sh.role === 'block_volume') sh.enabled = true;
    }
    const times = { contact: 0.403, reach_miss: 0.403, crouch_miss: 0.403, shield_block: 0.382, moving_target: 0.403, narrow_fast: 0.413, instant_impact: 0.55, repeated_hit: 0.403 };
    const demoTime = times[name] ?? 0.403;
    const sel = $('collision-scenario'); if (sel) sel.value = name;
    studio.attackScrubTime = demoTime;
    studio.collisionResult = null;
    studio.collisionScenarioNote = `scenario: ${name}`;
    if (!studio.attackActive && !studio.interactive?.active) {
      const wasAuto = studio.collisionAuto; studio.collisionAuto = false;
      try { enterAttackPreview(); } finally { studio.collisionAuto = wasAuto; }
    } else if (studio.interactive?.active) {
      invalidateAttackDraftCache(); studio.overlayDirty = true; studio.sceneDirty = true;
    } else {
      attackAfterChange(`Applied CA2 scenario ${name}`);
    }
    setAttackTime(demoTime, true);
    studio.collisionScenarioNote = `scenario: ${name}`;
    syncCollisionUi();
    return await runCollisionSweep();
  }
  function scheduleCollisionEvaluation() {
    if (!studio.collisionAuto || !studio.attackDraft) return;
    clearTimeout(studio._collisionTimer);
    studio._collisionTimer = setTimeout(() => {
      if (!studio.collisionAuto || !studio.attackDraft || studio.collisionBusy) return;
      runCollisionSweep().catch(() => {});
    }, 90);
  }
  function updateCollisionShapeField(el) {
    const def = studio.attackDraft; if (!def) return;
    const sh = collisionShapeById(el.dataset.collisionShapeId); if (!sh) return;
    const field = el.dataset.collisionShapeField;
    if (!field) return;
    const num = () => Number(el.value);
    if (field === 'role' || field === 'shape_type' || field === 'attachment_kind' || field === 'event_mode') {
      sh[field] = el.value;
      if (field === 'event_mode' && el.value === 'instant') {
        if (!sh.one_shot) sh.one_shot = true;
        if (sh.instant_source_time_s == null) {
          const w = (def.active_windows || [])[0];
          sh.instant_source_time_s = w ? Math.round((w.source_start_s + w.source_end_s) * 0.5 * 1e6) / 1e6 : def.source_start_s;
        }
      } else if (field === 'event_mode' && el.value === 'swept' && sh.role === 'attack_volume' && !(sh.source_windows || []).length) {
        const w = (def.active_windows || [])[0];
        if (w) sh.source_windows = [{ id: uniqueAttackId('window', (def.collision_shapes || []).flatMap((x) => x.source_windows || []).map((x) => x.id)), label: 'shape active window', source_start_s: w.source_start_s, source_end_s: w.source_end_s }];
      }
      collisionAfterChange(`Edited ${sh.id}.${field}`);
      return;
    }
    if (field === 'attachment_joint') sh.attachment_joint = el.value;
    else if (field === 'socket') sh.socket = el.value.trim() ? el.value.trim() : null;
    else if (field === 'one_shot') sh.one_shot = el.checked;
    else if (field === 'instant_source_time_s') {
      const v = el.value === '' ? null : num();
      sh.instant_source_time_s = Number.isFinite(v) ? v : null;
    } else if (field.startsWith('local_') || field.startsWith('dim_')) {
      const idx = field.endsWith('_x') ? 0 : field.endsWith('_y') ? 1 : 2;
      const key = field.startsWith('local_') ? 'local_translation' : 'dimensions_m';
      const arr = (sh[key] || [0, 0, 0]).slice();
      if (Number.isFinite(num())) arr[idx] = field.startsWith('dim_') ? Math.max(0.001, num()) : num();
      sh[key] = arr;
    } else if (field === 'orient_x' || field === 'orient_y' || field === 'orient_z') {
      const cur = quatToEulerDegXYZ(Q.quatNormalize(sh.local_rotation_xyzw || [0, 0, 0, 1]));
      if (Number.isFinite(num())) cur[field === 'orient_x' ? 0 : field === 'orient_y' ? 1 : 2] = num();
      sh.local_rotation_xyzw = Q.quatFromEulerDegXYZ(cur[0], cur[1], cur[2]);
    } else return;
    collisionAfterChange(`Edited ${sh.id}.${field}`);
  }
  function updateCollisionWindowField(el) {
    const sh = collisionShapeById(el.dataset.collisionShapeId); if (!sh) return;
    const win = (sh.source_windows || []).find((w) => w.id === el.dataset.collisionWindowId); if (!win) return;
    const v = Number(el.value); if (!Number.isFinite(v)) return;
    win[el.dataset.collisionWindowField] = v;
    collisionAfterChange(`Edited ${sh.id} window ${win.id}.${el.dataset.collisionWindowField}`);
  }
  function updateCollisionTargetField(el) {
    const def = studio.attackDraft; if (!def) return;
    const t = collisionTarget(def);
    const f = el.dataset.collisionTargetField;
    const num = () => Number(el.value);
    if (f === 'position_x' || f === 'position_y' || f === 'position_z') {
      const i = f === 'position_x' ? 0 : f === 'position_y' ? 1 : 2;
      if (Number.isFinite(num())) t.position_m[i] = num();
    } else if (f === 'yaw_deg') { if (Number.isFinite(num())) t.yaw_deg = num(); }
    else if (f === 'height_scale') { if (Number.isFinite(num())) t.height_scale = clamp(num(), 0.25, 3); }
    else if (f === 'width_scale') { if (Number.isFinite(num())) t.width_scale = clamp(num(), 0.25, 3); }
    else if (f === 'velocity_x' || f === 'velocity_y') {
      const i = f === 'velocity_x' ? 0 : 1;
      if (Number.isFinite(num())) t.velocity_m_s[i] = num();
    } else if (f === 'crouch') { if (Number.isFinite(num())) t.crouch = clamp(num(), 0, 1); }
    else if (f === 'shield_blocking') t.shield_blocking = el.checked;
    else return;
    collisionAfterChange(`Edited target mannequin ${f}`);
  }
  function updateCollisionAccuracyField(el) {
    const def = studio.attackDraft; if (!def) return;
    const f = el.dataset.collisionAccuracyField;
    const v = Number(el.value); if (!Number.isFinite(v)) return;
    def.sweep_interface = def.sweep_interface || {};
    if (f === 'max_substeps') def.sweep_interface[f] = Math.max(1, Math.round(v));
    else def.sweep_interface[f] = Math.max(0.001, v);
    collisionAfterChange(`Edited sweep accuracy ${f}`);
  }
  function bindCollisionUi() {
    const sec = $('studio-collision-section'); if (!sec) return;
    sec.querySelectorAll('details').forEach((d) => d.addEventListener('toggle', () => { if (d.open && studio.attackDraft) syncCollisionUi(); }));
    const evalBtn = $('collision-eval-btn'); if (evalBtn) evalBtn.addEventListener('click', () => { runCollisionSweep().catch(() => {}); });
    const repeatBtn = $('collision-repeat-btn');
    if (repeatBtn) repeatBtn.addEventListener('click', async () => {
      const keys = studio.collisionResult?.ledger_keys?.length ? studio.collisionResult.ledger_keys : (studio.collisionResult?.contacts || []).map((c) => c.contact_key);
      const instanceId = studio.collisionResult?.instance_id || 'attack_instance_preview';
      try {
        const res = await runCollisionSweep({ alreadyHitKeys: keys, instanceId });
        if (res) { studio.collisionScenarioNote = `repeat same instance: ${res.contacts.length} new contacts, previously_hit_suppressed=${res.previously_hit_suppressed}`; syncCollisionUi(); }
      } catch (_) {}
    });
    const auto = $('collision-auto-toggle'); if (auto) auto.addEventListener('change', (e) => { studio.collisionAuto = e.target.checked; syncCollisionUi(); if (studio.collisionAuto) scheduleCollisionEvaluation(); });
    const ref = $('collision-reference-toggle'); if (ref) ref.addEventListener('change', (e) => { studio.collisionCompareReference = e.target.checked; syncCollisionUi(); });
    const applyBtn = $('collision-apply-scenario-btn'); if (applyBtn) applyBtn.addEventListener('click', () => { applyCollisionScenario($('collision-scenario')?.value || 'contact').catch(() => {}); });
    ['shapes', 'ghosts', 'paths', 'contacts', 'target'].forEach((k) => {
      const cb = $(`collision-overlay-${k}`); if (!cb) return;
      cb.addEventListener('change', (e) => { studio.collisionOverlays[k] = e.target.checked; syncCollisionUi(); studio.overlayDirty = true; studio.sceneDirty = true; requestStudioFrame(); });
    });
    const addS = $('collision-add-sphere-btn'); if (addS) addS.addEventListener('click', () => addCollisionShape('sphere'));
    const addC = $('collision-add-capsule-btn'); if (addC) addC.addEventListener('click', () => addCollisionShape('capsule'));
    const addB = $('collision-add-box-btn'); if (addB) addB.addEventListener('click', () => addCollisionShape('box'));
    sec.addEventListener('input', (e) => {
      const el = e.target;
      if (el.dataset.collisionTargetField && !(el.type === 'checkbox')) updateCollisionTargetField(el);
      else if (el.dataset.collisionAccuracyField) updateCollisionAccuracyField(el);
      else if (el.dataset.collisionWindowField) updateCollisionWindowField(el);
      else if (el.dataset.collisionShapeField && el.type !== 'checkbox' && el.tagName !== 'SELECT') updateCollisionShapeField(el);
    });
    sec.addEventListener('change', (e) => {
      const el = e.target;
      if (el.dataset.collisionShapeToggle) {
        const sh = collisionShapeById(el.dataset.collisionShapeToggle); if (sh) { sh.enabled = el.checked; collisionAfterChange(`${sh.id} ${el.checked ? 'enabled' : 'disabled'}`); }
      } else if (el.dataset.collisionTargetField) updateCollisionTargetField(el);
      else if (el.dataset.collisionShapeField && (el.type === 'checkbox' || el.tagName === 'SELECT')) updateCollisionShapeField(el);
    });
    sec.addEventListener('click', (e) => {
      const shBtn = e.target.closest('[data-collision-shape-action]');
      if (shBtn && shBtn.dataset.collisionShapeAction === 'delete') { deleteCollisionShape(shBtn.dataset.collisionShapeId); return; }
      const wBtn = e.target.closest('[data-collision-window-action]');
      if (wBtn) {
        if (wBtn.dataset.collisionWindowAction === 'add') addCollisionShapeWindow(wBtn.dataset.collisionShapeId);
        else if (wBtn.dataset.collisionWindowAction === 'delete') deleteCollisionShapeWindow(wBtn.dataset.collisionShapeId, wBtn.dataset.collisionWindowId);
      }
    });
    syncCollisionUi();
  }

  // ---------- CA3 integrated interactive combat preview + reproducible export ----------
  function interactiveWrappedTime() {
    return Q.timelineTime(studio.timelineTime, studio.timeline.duration_s, studio.loop);
  }
  function interactiveLiveContactJS(result = studio.lastEval) {
    const atk = result?.attack || null;
    if (!atk) return { status: 'no_active_attack', outcome: null };
    if (atk.canceled || !atk.events_enabled) {
      return { status: atk.canceled ? 'attack_canceled' : 'events_disabled', outcome: null, attack_time_s: atk.attack_time_s };
    }
    const attackTime = Number(atk.attack_time_s) || 0;
    const inWindow = (w) => !!w && (w.active || (attackTime >= Number(w.attack_start_s) - 1e-9 && attackTime < Number(w.attack_end_s) - 1e-9));
    if (!(atk.active_windows || []).some(inWindow)) {
      return { status: 'inactive_attack_window', outcome: null, attack_time_s: attackTime };
    }
    let best = null;
    let sawEnabledVolume = false;
    let sawActiveVolume = false;
    for (const sh of (atk.collision_shapes || [])) {
      if (sh.enabled === false || sh.role !== 'attack_volume') continue;
      sawEnabledVolume = true;
      let shapeEligible = false;
      if (sh.event_mode === 'instant') {
        const it = sh.instant_attack_time_s;
        shapeEligible = it != null && Math.abs(attackTime - Number(it)) <= 1e-6;
      } else {
        const wins = sh.windows || [];
        shapeEligible = wins.length > 0 ? wins.some(inWindow) : false;
      }
      if (!shapeEligible) continue;
      if (!sh.world_position || !sh.world_orientation_xyzw) continue;
      sawActiveVolume = true;
      const a = collisionWorldShapeFromJS(sh.shape_type, sh.dimensions_m, sh.world_position, sh.world_orientation_xyzw);
      for (const ts of (atk.target_shapes || [])) {
        const b = collisionWorldShapeFromJS(ts.shape_type, ts.dimensions_m, ts.position, ts.orientation_xyzw);
        const geom = Q.collisionShapesIntersect(a, b);
        if (!geom) continue;
        const hit = {
          status: 'contact', outcome: ts.role === 'block_volume' ? 'blocked' : 'hit',
          shape_id: sh.id, target_shape_id: ts.id, target_role: ts.role,
          event_mode: sh.event_mode || 'swept', attack_time_s: attackTime,
          position: geom.position, normal: geom.normal, penetration_m: geom.penetration_m,
        };
        if (!best || hit.outcome === 'blocked') best = hit;
      }
    }
    if (best) return best;
    if (!sawEnabledVolume) return { status: 'inactive_collision_shape', outcome: null, attack_time_s: attackTime };
    if (!sawActiveVolume) return { status: 'inactive_shape_window', outcome: null, attack_time_s: attackTime };
    return { status: 'no_overlap', outcome: 'miss', attack_time_s: attackTime };
  }
  function interactiveCurrentAttackTime() {
    const atk = studio.interactive?.attack;
    if (!atk) return 0;
    const total = atk.def.total_duration_s ? atk.def.total_duration_s : atk.def.markers[atk.def.markers.length - 1].attack_time_s;
    if (Number.isFinite(atk.elapsed)) return clamp(atk.elapsed, 0, total);
    const now = interactiveWrappedTime();
    const raw = now - atk.startTime;
    return clamp(raw, 0, total);
  }
  function interactiveTargetValueFromPointer(clientX, clientY) {
    const host = $('studio-viewport'); if (!host) return null;
    const rect = host.getBoundingClientRect();
    if (!rect.width || !rect.height) return null;
    const nx = clamp(((clientX - rect.left) / rect.width) * 2 - 1, -1, 1);
    const ny = clamp(((clientY - rect.top) / rect.height) * 2 - 1, -1, 1);
    const yaw = clamp(nx * 70, -70, 70) * Math.PI / 180;
    const pitch = clamp(-ny * 35, -35, 35) * Math.PI / 180;
    const r = 1.25 * Math.cos(pitch);
    return [Math.sin(yaw) * r, Math.cos(yaw) * r, 1.35 + Math.sin(pitch) * 0.85];
  }
  function interactiveAimFromPointer(clientX, clientY) {
    if (!studio.interactive?.active) return null;
    const target = interactiveTargetValueFromPointer(clientX, clientY); if (!target) return null;
    const mode = studio.interactive.mouseTarget || 'gaze';
    if (mode === 'gaze') {
      studio.attention.enabled = true; studio.attention.target = target; syncAttentionUi();
    } else if (mode === 'shield') {
      studio.shieldTarget.enabled = true; studio.shieldTarget.target_mode = 'world'; studio.shieldTarget.world_target = target; syncShieldUi();
    } else if (mode === 'weapon') {
      studio.ikContact.enabled = true; studio.ikContact.target_mode = 'world'; studio.ikContact.world_target = target; syncIkUi();
    }
    if (studio.actorFacing?.shared_target) {
      propagateSharedTargetJS(target);
      syncAttentionUi(); syncShieldUi(); syncIkUi(); syncActorFacingUi();
    }
    studio.interactive.aim = { target: target.slice(), mode };
    if (!studio.playing) requestStudioFrame();
    return target;
  }
  function interactiveSetMovementFromKeys() {
    const it = studio.interactive; if (!it?.active) return;
    const dx = (it.keys.has('KeyD') ? 1 : 0) - (it.keys.has('KeyA') ? 1 : 0);
    const dy = (it.keys.has('KeyW') ? 1 : 0) - (it.keys.has('KeyS') ? 1 : 0);
    const baseSpeed = clamp(Number(it.baseSpeed) || Number(studio.movementSpeed) || 0.8, 0.05, 2.5);
    let vx = 0, vy = 0, deg = null;
    if (dx || dy) {
      const len = Math.hypot(dx, dy) || 1;
      deg = normalizeDeg(Math.atan2(dx / len, dy / len) * 180 / Math.PI);
      const rad = deg * Math.PI / 180;
      vx = Math.sin(rad) * baseSpeed; vy = Math.cos(rad) * baseSpeed;
    }
    // Opposing inputs (W+S, A+D, or both pairs) naturally produce zero intent.
    const cfg = studio.config.directional;
    if (cfg) {
      const now = interactiveWrappedTime();
      const prevKeys = Array.isArray(cfg.velocity_keys)
        ? cfg.velocity_keys.map((k) => ({ time_s: Number(k.time_s), vx: Number(k.vx), vy: Number(k.vy) }))
          .filter((k) => Number.isFinite(k.time_s) && Number.isFinite(k.vx) && Number.isFinite(k.vy) && k.time_s <= now + 1e-9)
        : [];
      let keys = prevKeys;
      if (!keys.length) keys = [{ time_s: 0, vx: Number(cfg.velocity?.[0]) || 0, vy: Number(cfg.velocity?.[1]) || 0 }];
      if (now <= 1e-9) keys = [{ time_s: 0, vx, vy }];
      else if (Math.abs(keys[keys.length - 1].time_s - now) <= 1e-6) {
        keys[keys.length - 1] = { time_s: keys[keys.length - 1].time_s, vx, vy };
      } else keys.push({ time_s: now, vx, vy });
      cfg.velocity = [vx, vy];
      cfg.velocity_keys = keys;
      cfg.velocity_interpolation = 'step';
      if (deg != null) studio.lastDirectionDeg = deg;
      studio.movementSpeed = baseSpeed;
    }
    studio.poseDirty = true;
    evaluateAndRender(true);
    if (!studio.playing) requestStudioFrame();
  }
  function interactivePreserveMovementPhaseOnWrap() {
    const cfg = studio.config.directional; if (!cfg) return;
    const D = Number(studio.timeline.duration_s) || 600;
    const stride = Math.max(1e-9, Number(cfg.stride_length_m) || 1);
    const keys = Array.isArray(cfg.velocity_keys) ? cfg.velocity_keys : [];
    let lastV = cfg.velocity || [0, 0];
    let dist = 0;
    if (keys.length) {
      dist = Q.directionalDistanceAt(cfg, D);
      lastV = [keys[keys.length - 1].vx, keys[keys.length - 1].vy];
    } else {
      dist = Math.hypot(lastV[0], lastV[1]) * D;
    }
    cfg.phase_origin_cycles = (((Number(cfg.phase_origin_cycles) || 0) + dist / stride) % 1 + 1) % 1;
    cfg.velocity = [Number(lastV[0]) || 0, Number(lastV[1]) || 0];
    cfg.velocity_keys = [{ time_s: 0, vx: cfg.velocity[0], vy: cfg.velocity[1] }];
    cfg.velocity_interpolation = 'step';
  }
  function interactiveAttackEventJS(def, startTime) {
    const policyDef = { ...def, locomotion_policy: def.locomotion_policy || 'full_body_override' };
    const ev = attackPreviewEventJS(policyDef, studio.payload.joints);
    ev.id = `interactive_attack_${def.attack_id}`;
    ev.start_time = startTime;
    ev.interrupt_previous = false;
    return ev;
  }
  function triggerInteractiveAttack() {
    const it = studio.interactive; if (!it?.active) return { started: false, reason: 'interactive_inactive' };
    const def = studio.attackDraft; if (!def) return { started: false, reason: 'no_attack_definition' };
    if (it.attack?.active) return { started: false, reason: 'attack_already_active', attack_time_s: interactiveCurrentAttackTime(), claims_retained: true };
    const t = interactiveWrappedTime();
    const ev = interactiveAttackEventJS(def, t);
    studio.config.events = (studio.config.events || []).filter((e) => !String(e.id).startsWith('interactive_attack_'));
    studio.config.events.push(ev);
    const ledger = createAttackEventLedgerJS();
    const startEvents = ledger.start(def, 0);
    const eventLog = startEvents.map((e, i) => ({ ...e, fired_at_attack_time_s: 0, sequence: i + 1 }));
    it.attack = { active: true, startTime: t, elapsed: 0, eventId: ev.id, def: clone(def), ledger, eventLog, canceled: null, interruptedAt: null, recovered: false, completed: false, policy: ev.suspend_locomotion ? 'full_body_override' : 'upper_body_with_locomotion' };
    studio.collisionResult = null; if (studio.viewer) studio.viewer.collisionResultRef = null;
    studio.poseDirty = true; studio.overlayDirty = true; studio.sceneDirty = true;
    evaluateAndRender(true); requestStudioFrame(); syncInteractiveUi();
    return { started: true, attack_id: def.attack_id, start_time_s: t, policy: it.attack.policy, event_id: ev.id };
  }
  function interactiveCancelAttack(reason = 'cancel') {
    const it = studio.interactive; if (!it?.active) return { canceled: false, reason: 'interactive_inactive' };
    const atk = it.attack;
    if (!atk?.active) return { canceled: false, reason: 'no_active_attack' };
    const at = interactiveCurrentAttackTime();
    const ev = evaluateAttackAt(atk.def, at, { canceled: false });
    const allowed = !!ev.can_cancel || !!ev.in_recovery;
    if (!allowed) {
      atk.lastRejected = { reason: 'outside_cancel_recovery_window', attack_time_s: at, can_cancel: false, in_recovery: false, claims_retained: true };
      syncInteractiveUi();
      return { canceled: false, reason: 'outside_cancel_recovery_window', attack_time_s: at, can_cancel: false, in_recovery: false, claims_retained: true };
    }
    if (atk.ledger) atk.ledger.cancel();
    atk.interruptedAt = at; atk.canceledAtTimelineS = interactiveWrappedTime();
    atk.canceled = { canceled: true, attack_time_s: at, source_time_s: ev.source_time_s, in_recovery: ev.in_recovery, can_cancel: ev.can_cancel, reason, events_enabled: false, collision_eligible: false, policy: atk.policy };
    studio.config.events = (studio.config.events || []).filter((e) => e.id !== atk.eventId);
    atk.active = false; atk.recovered = true; atk.claims_released = true;
    studio.poseDirty = true; studio.overlayDirty = true; studio.sceneDirty = true;
    evaluateAndRender(true); requestStudioFrame(); syncInteractiveUi();
    return clone(atk.canceled);
  }
  function triggerInteractiveShield() {
    const it = studio.interactive; if (!it?.active) return { triggered: false, reason: 'interactive_inactive' };
    const atk = it.attack;
    if (atk?.active) {
      const at = interactiveCurrentAttackTime();
      const ev = evaluateAttackAt(atk.def, at, { canceled: false });
      if (!(ev.can_cancel || ev.in_recovery)) {
        atk.lastRejected = { reason: 'attack_claim_priority', attack_time_s: at, can_cancel: false, in_recovery: false, claims_retained: true };
        syncInteractiveUi();
        return { triggered: false, reason: 'attack_claim_priority', attack_time_s: at, can_cancel: false, in_recovery: false, claims_retained: true };
      }
      interactiveCancelAttack('shield_guard_interrupt');
    }
    const tpl = it.shieldTemplate; if (!tpl) return { triggered: false, reason: 'shield_clip_missing' };
    const clip = studio.payload.clips[tpl.clip_id];
    const speed = Math.abs(Number(tpl.speed) || 1);
    const dur = Number(tpl.duration_s ?? (clip?.duration_s ?? 1) / Math.max(1e-6, speed));
    const t = interactiveWrappedTime();
    const ev = clone(tpl); ev.id = 'shield_guard'; ev.start_time = t; ev.suspend_locomotion = false;
    studio.config.events = (studio.config.events || []).filter((e) => e.id !== 'shield_guard');
    studio.config.events.push(ev);
    it.shield = { active: true, startTime: t, elapsed: 0, duration_s: dur, eventId: 'shield_guard', raised: true };
    studio.poseDirty = true; studio.sceneDirty = true; studio.overlayDirty = true;
    evaluateAndRender(true); requestStudioFrame(); syncInteractiveUi();
    return { triggered: true, event_id: 'shield_guard', start_time_s: t, duration_s: dur };
  }
  function interactiveSyncEventsAtTime(prevWrapped, newWrapped, deltaS = null) {
    const it = studio.interactive; if (!it?.active) return;
    const D = Number(studio.timeline.duration_s) || 600;
    let delta = deltaS;
    if (delta == null) {
      delta = newWrapped - prevWrapped;
      if (studio.loop && newWrapped < prevWrapped - 1e-9 && prevWrapped > D * 0.5) delta = newWrapped + D - prevWrapped;
    }
    const wrappedForward = studio.loop && prevWrapped > D * 0.5 && newWrapped < prevWrapped - 1e-9 && delta > 1e-12;
    if (wrappedForward) interactivePreserveMovementPhaseOnWrap();
    let changed = false;
    const atk = it.attack;
    if (atk?.active) {
      const total = atk.def.markers[atk.def.markers.length - 1].attack_time_s;
      const prevAt = clamp(Number(atk.elapsed) || 0, 0, total);
      const nextRaw = (Number(atk.elapsed) || 0) + delta;
      const curAt = clamp(nextRaw, 0, total);
      if (delta > 1e-12 && curAt > prevAt + 1e-12 && !atk.canceled && atk.ledger) {
        const fired = atk.ledger.advance(atk.def, prevAt, curAt);
        for (const ev of fired) atk.eventLog.push({ ...ev, fired_at_attack_time_s: curAt, sequence: atk.eventLog.length + 1 });
      }
      atk.elapsed = curAt;
      // Re-anchor the layer event to the wrapped timeline so local time equals
      // the accumulated attack clock even when the wrapped timeline crosses 0.
      const ev = (studio.config.events || []).find((e) => e.id === atk.eventId);
      if (ev) ev.start_time = newWrapped - atk.elapsed;
      if (nextRaw >= total - 1e-9) {
        studio.config.events = (studio.config.events || []).filter((e) => e.id !== atk.eventId);
        atk.active = false; atk.completed = true; atk.recovered = true; atk.recoveredAtTimelineS = newWrapped;
        studio.collisionResult = null; if (studio.viewer) studio.viewer.collisionResultRef = null;
        changed = true;
      }
    }
    const sh = it.shield;
    if (sh?.active) {
      sh.elapsed = Math.max(0, (Number(sh.elapsed) || 0) + delta);
      const ev = (studio.config.events || []).find((e) => e.id === sh.eventId);
      if (ev) ev.start_time = newWrapped - sh.elapsed;
      if (sh.elapsed >= sh.duration_s - 1e-9) {
        studio.config.events = (studio.config.events || []).filter((e) => e.id !== sh.eventId);
        sh.active = false; sh.completed = true; changed = true;
      }
    }
    it.lastWrapped = newWrapped;
    if (changed) { studio.poseDirty = true; studio.overlayDirty = true; studio.sceneDirty = true; }
  }
  function enterInteractivePreview() {
    if (studio.interactive?.active) return true;
    if (studio.authoringActive) exitAuthoringPreview();
    if (studio.attackActive) exitAttackPreview();
    const backup = {
      config: clone(studio.config), timeline: clone(studio.timeline), loop: studio.loop, playing: studio.playing,
      timelineTime: studio.timelineTime, selectedEvent: studio.selectedEvent, equipment: clone(studio.equipment),
      muted: new Set(studio.muted), solo: studio.solo, attention: clone(studio.attention), ikContact: clone(studio.ikContact),
      shieldTarget: clone(studio.shieldTarget), contactCorrection: clone(studio.contactCorrection),
      collisionAuto: studio.collisionAuto, collisionResult: studio.collisionResult,
      collisionScenarioNote: studio.collisionScenarioNote, swordVisible: studio.swordVisible, shieldVisible: studio.shieldVisible,
      movementSpeed: studio.movementSpeed, lastDirectionDeg: studio.lastDirectionDeg,
      actorFacing: clone(studio.actorFacing), sharedTarget: clone(studio.sharedTarget),
    };
    const shieldTemplate = clone((studio.config.events || []).find((e) => e.id === 'shield_guard') || null);
    // Start visual validation on the authored shielded combat family when
    // available; its four-cardinal set uses original authored cycles.
    const preferredFamily = studio.payload?.locomotion_templates?.shielded_combat ? 'shielded_combat' : (studio.config.directional?.family_id || 'civilian');
    applyDirectionalTemplate(preferredFamily, preferredFamily === 'shielded_combat' ? 'four_cardinal' : studio.config.directional?.mode);
    const activeTpl = studio.payload?.locomotion_templates?.[preferredFamily]?.[studio.config.directional?.mode];
    const baseSpeed = clamp(Number(activeTpl?.recommended_speed_m_s) || Number(studio.movementSpeed) || 0.8, 0.1, 2.5);
    if (studio.config.directional) {
      studio.config.directional.velocity = [0, 0];
      studio.config.directional.velocity_keys = [{ time_s: 0, vx: 0, vy: 0 }];
      studio.config.directional.velocity_interpolation = 'step';
      studio.config.directional.phase_origin_cycles = 0;
      if (Number.isFinite(Number(activeTpl?.direction_transition_ms))) studio.config.directional.direction_transition_ms = Number(activeTpl.direction_transition_ms);
    }
    studio.movementSpeed = baseSpeed;
    studio.lastDirectionDeg = 0;
    if (!studio.actorFacing) studio.actorFacing = defaultActorFacingJS();
    studio.actorFacing.enabled = true;
    studio.actorFacing.mode = 'target_facing';
    const liveTarget = studio.attackDraft ? collisionTarget(studio.attackDraft) : null;
    const tp = liveTarget?.position_m || [0, 1.25, 0];
    studio.actorFacing.body_facing_target = [Number(tp[0]) || 0, Number(tp[1]) || 0, 1.0];
    studio.actorFacing.previous_yaw_deg = null;
    studio.actorFacing.turn_dt_s = null;
    studio.interactive = { active: true, keys: new Set(), attack: null, shield: null, shieldTemplate, backup, mouseTarget: 'gaze', aim: null, liveContact: null, lastWrapped: 0, baseSpeed,
      lastActorYaw: null, _pendingTurnDt: null, actorFacingFollowMannequin: true };
    studio._lastActorYaw = null; studio._pendingTurnDt = null;
    studio.collisionAuto = false; studio.collisionResult = null; if (studio.viewer) studio.viewer.collisionResultRef = null;
    studio.config.events = [];
    studio.timeline = { duration_s: 600, looped: true, fps: 30 };
    studio.loop = true; studio.timelineTime = 0;
    studio.attention.enabled = true;
    studio.attention.auto_orbit = false;
    studio.attention.smoothing_tau_s = Math.min(Number(studio.attention.smoothing_tau_s) || 0.08, 0.12);
    studio.equipment.show_sword = true; studio.equipment.show_shield = true;
    studio.swordVisible = true; studio.shieldVisible = true;
    studio.selectedEvent = null;
    const loopCb = $('studio-loop'); if (loopCb) loopCb.checked = true;
    const range = $('studio-timeline-range'); if (range) { range.max = '600'; range.step = '0.001'; }
    renderEventCards(); renderMaskEditor(); renderTimeline(); syncEquipmentUi(); syncActorFacingUi(); syncAttentionUi(); syncIkUi(); syncShieldUi(); syncCollisionUi();
    renderPartsList(); syncDirectionalModeSelect('loco-mode', preferredFamily, studio.config.directional?.mode);
    studio.playing = true; resetFrameRateWindow();
    syncInteractiveUi();
    evaluateAndRender(true); requestStudioFrame();
    return true;
  }
  function exitInteractivePreview() {
    const it = studio.interactive;
    if (!it?.active) return false;
    const b = it.backup;
    studio.movementSpeed = b.movementSpeed ?? studio.movementSpeed;
    studio.lastDirectionDeg = b.lastDirectionDeg ?? studio.lastDirectionDeg;
    studio.interactive = { active: false, keys: new Set(), attack: null, shield: null, shieldTemplate: null, backup: null, mouseTarget: 'gaze', aim: null, liveContact: null, lastWrapped: 0, baseSpeed: 0.8, lastAttack: it.attack, lastShield: it.shield };
    if (b.actorFacing) studio.actorFacing = b.actorFacing;
    if (b.sharedTarget) studio.sharedTarget = b.sharedTarget;
    studio._lastActorYaw = null; studio._pendingTurnDt = null;
    studio.config = b.config; studio.timeline = b.timeline; studio.loop = b.loop; studio.playing = b.playing;
    studio.timelineTime = clamp(b.timelineTime, 0, studio.timeline.duration_s);
    studio.selectedEvent = b.selectedEvent; studio.equipment = b.equipment; studio.muted = b.muted; studio.solo = b.solo;
    studio.attention = b.attention; studio.ikContact = b.ikContact; studio.shieldTarget = b.shieldTarget; studio.contactCorrection = b.contactCorrection;
    studio.collisionAuto = b.collisionAuto; studio.collisionResult = b.collisionResult; studio.collisionScenarioNote = b.collisionScenarioNote;
    studio.swordVisible = b.swordVisible; studio.shieldVisible = b.shieldVisible;
    if (studio.viewer) studio.viewer.collisionResultRef = null;
    const loopCb = $('studio-loop'); if (loopCb) loopCb.checked = studio.loop;
    const range = $('studio-timeline-range'); if (range) { range.max = String(studio.timeline.duration_s); range.step = '0.001'; }
    document.body.classList.remove('interactive-preview');
    renderEventCards(); renderMaskEditor(); renderTimeline(); syncEquipmentUi(); syncActorFacingUi(); syncAttentionUi(); syncIkUi(); syncShieldUi(); syncContactUi(); syncCollisionUi();
    syncDirectionalModeSelect('loco-mode', studio.config.directional?.family_id || 'civilian', studio.config.directional?.mode);
    syncInteractiveUi();
    evaluateAndRender(true);
    if (studio.playing) { resetFrameRateWindow(); requestStudioFrame(); }
    return true;
  }
  function syncInteractiveTargetInputs() {
    const def = studio.attackDraft; if (!def) return;
    const t = collisionTarget(def);
    const set = (id, val) => { const el = $(id); if (el && document.activeElement !== el) setValueIfChanged(el, val); };
    set('interactive-target-x', Number(t.position_m[0]).toFixed(2));
    set('interactive-target-y', Number(t.position_m[1]).toFixed(2));
    set('interactive-target-yaw', Number(t.yaw_deg).toFixed(1));
    set('interactive-target-vx', Number(t.velocity_m_s[0]).toFixed(2));
    set('interactive-target-vy', Number(t.velocity_m_s[1]).toFixed(2));
    const cr = $('interactive-target-crouch'); if (cr && document.activeElement !== cr) cr.value = String(t.crouch);
    setTextIfChanged($('interactive-target-crouch-label'), Number(t.crouch).toFixed(2));
  }
  function updateInteractiveLiveUi(result = studio.lastEval) {
    const it = studio.interactive;
    let status = 'Interactive preview inactive';
    if (it?.active) {
      const dir = studio.config.directional || {};
      const v = dir.velocity || [0, 0];
      const keys = [...it.keys].map((k) => k.replace('Key', '')).join('+') || 'idle';
      const parts = ['INTERACTIVE PREVIEW ACTIVE'];
      parts.push(`move=${keys} v=(${Number(v[0]).toFixed(2)},${Number(v[1]).toFixed(2)}) family=${dir.family_id || '?'}/${dir.mode || '?'}`);
      const atk = it.attack;
      if (atk?.active) {
        const a = result?.attack;
        const at = interactiveCurrentAttackTime();
        const total = atk.def.markers[atk.def.markers.length - 1].attack_time_s;
        const live = interactiveLiveContactJS(result);
        it.liveContact = live;
        parts.push(`ATTACK ${atk.def.attack_id} ${at.toFixed(3)}/${total.toFixed(3)}s phase=${a?.segment_role || '?'} windup=${!!a?.in_windup} strike=${!!a?.in_strike} recovery=${!!a?.in_recovery} can_cancel=${!!a?.can_cancel} collision_eligible=${!!a?.collision_eligible} policy=${atk.def.locomotion_policy || 'full_body_override'} live_contact=${live.status}${live.outcome ? ':' + live.outcome : ''}${live.shape_id ? ':' + live.shape_id + '->' + live.target_shape_id : ''}`);
      } else if (atk?.recovered) {
        parts.push(`attack=${atk.canceled ? 'canceled' : 'completed'} → recovered into ordinary locomotion (${atk.canceled?.reason || 'end'}${atk.claims_released ? ', claims released' : ''}) log=${atk.eventLog?.length || 0}`);
      } else {
        parts.push('attack=idle (Space/button to trigger)');
      }
      if (it.shield?.active) parts.push(`shield_guard=active (raise/hold/lower, ${Math.max(0, it.shield.duration_s - (Number(it.shield.elapsed) || 0)).toFixed(2)}s left)`);
      else parts.push('shield=idle (F/button)');
      const af = result?.actor_facing;
      if (af) parts.push(`facing=${af.enabled ? af.mode : 'off'} yaw=${Number(af.yaw_deg).toFixed(1)}°/desired ${Number(af.desired_yaw_deg).toFixed(1)}° source=${af.target_source}${af.target_lost ? ' TARGET_LOST' : ''}${af.coincident_target ? ' COINCIDENT' : ''} turn=${af.turn_style} moveWorld=${Number(af.movement_world_direction_deg).toFixed(1)}° gaitPhase=${result?.directional ? Number(result.directional.phase_cycles).toFixed(4) : '-'}`);
      parts.push(`targets gaze=${studio.attention?.enabled ? 'on' : 'off'} shield=${studio.shieldTarget?.enabled ? 'on' : 'off'} weapon=${studio.ikContact?.enabled ? 'on' : 'off'} body=${studio.actorFacing?.mode || 'target_facing'} mouse=${it.mouseTarget || 'gaze'} shared=${studio.actorFacing?.shared_target ? 'on' : 'off'}`);
      if (it.attack?.lastRejected) parts.push(`last_rejected=${it.attack.lastRejected.reason}`);
      const sw = studio.collisionResult;
      if (sw && !sw.error) parts.push(`sweep=${sw.canceled ? 'canceled' : sw.miss ? 'miss' : sw.contacts.map((c) => `${c.outcome}:${c.shape_id}->${c.target_shape_id}@${c.attack_time_s.toFixed(3)}s`).join('|')} (${sw.solver_transport || 'local'})`);
      status = parts.join(' · ');
    }
    setTextIfChanged($('interactive-status'), status);
    const btn = $('interactive-toggle-btn');
    if (btn) {
      const label = it?.active ? 'Exit interactive preview' : 'Enter interactive preview';
      if (btn.textContent !== label) btn.textContent = label;
      btn.classList.toggle('primary', !it?.active);
    }
    document.body.classList.toggle('interactive-preview', !!it?.active);
  }
  function syncInteractiveUi() {
    const it = studio.interactive;
    const dir = studio.config?.directional;
    const fam = $('interactive-family'), mode = $('interactive-mode'), mouseSel = $('interactive-mouse-target');
    if (fam) {
      if (!fam.options.length) {
        for (const f of (studio.payload?.locomotion_families || [])) { const o = document.createElement('option'); o.value = f.family_id; o.textContent = `${f.label} (${f.status})`; fam.appendChild(o); }
      }
      if (dir && document.activeElement !== fam) fam.value = dir.family_id;
    }
    if (dir) syncDirectionalModeSelect('interactive-mode', dir.family_id, dir.mode);
    if (mouseSel && document.activeElement !== mouseSel) mouseSel.value = it?.mouseTarget || 'gaze';
    const def = studio.attackDraft;
    const pol = $('interactive-policy'); if (pol && def && document.activeElement !== pol) pol.value = def.locomotion_policy || 'full_body_override';
    const transMs = clamp(Number(dir?.direction_transition_ms ?? 100), 0, 300);
    const itTrans = $('interactive-transition-ms'); if (itTrans && document.activeElement !== itTrans) setValueIfChanged(itTrans, transMs);
    const itTransLbl = $('interactive-transition-ms-label'); if (itTransLbl) setTextIfChanged(itTransLbl, `${Math.round(transMs)} ms`);
    const itSpeed = $('interactive-speed'); if (itSpeed && document.activeElement !== itSpeed) setValueIfChanged(itSpeed, clamp(Number(it?.baseSpeed ?? 0.8), 0.2, 2.0));
    const itSpeedLbl = $('interactive-speed-label'); if (itSpeedLbl) setTextIfChanged(itSpeedLbl, `${Number(it?.baseSpeed ?? 0.8).toFixed(2)} m/s`);
    const rootPol = $('interactive-root-policy'); if (rootPol && def && document.activeElement !== rootPol) rootPol.value = def.root_motion_policy || 'preserve_source';
    const expRoot = $('export-root-policy'); if (expRoot && def && document.activeElement !== expRoot) expRoot.value = def.root_motion_policy || 'preserve_source';
    const gz = $('interactive-target-gaze'); if (gz) gz.checked = !!studio.attention?.enabled;
    const sh = $('interactive-target-shield'); if (sh) sh.checked = !!studio.shieldTarget?.enabled;
    const wp = $('interactive-target-weapon'); if (wp) wp.checked = !!studio.ikContact?.enabled;
    const osh = $('interactive-overlay-shapes'); if (osh) osh.checked = studio.collisionOverlays.shapes !== false;
    const otg = $('interactive-overlay-target'); if (otg) otg.checked = studio.collisionOverlays.target !== false;
    const ife = $('interactive-facing-enabled'); if (ife) ife.checked = studio.actorFacing?.enabled !== false;
    const ifm = $('interactive-facing-mode'); if (ifm && document.activeElement !== ifm) ifm.value = studio.actorFacing?.mode || 'target_facing';
    const ift = $('interactive-turn-style'); if (ift && document.activeElement !== ift) ift.value = studio.actorFacing?.turn_style || 'immediate';
    syncInteractiveTargetInputs();
    updateInteractiveLiveUi();
  }
  function setInteractiveTargetField(field, value) {
    const def = studio.attackDraft; if (!def) return null;
    const t = collisionTarget(def);
    const v = Number(value);
    if (!Number.isFinite(v)) return null;
    if (field === 'position_x') t.position_m[0] = v;
    else if (field === 'position_y') t.position_m[1] = v;
    else if (field === 'yaw_deg') t.yaw_deg = v;
    else if (field === 'velocity_x') t.velocity_m_s[0] = v;
    else if (field === 'velocity_y') t.velocity_m_s[1] = v;
    else if (field === 'crouch') t.crouch = clamp(v, 0, 1);
    if (studio.interactive?.active && (field === 'position_x' || field === 'position_y') &&
        studio.actorFacing && studio.actorFacing.mode === 'target_facing' && studio.interactive.actorFacingFollowMannequin !== false) {
      const bt = (studio.actorFacing.body_facing_target || [t.position_m[0], t.position_m[1], 1.0]).slice();
      if (field === 'position_x') bt[0] = t.position_m[0]; else bt[1] = t.position_m[1];
      studio.actorFacing.body_facing_target = bt;
      if (studio.actorFacing.shared_target) propagateSharedTargetJS(bt);
      syncActorFacingUi();
    }
    invalidateAttackDraftCache(); cancelPendingCollisionRequest();
    studio.collisionResult = null; if (studio.viewer) studio.viewer.collisionResultRef = null;
    studio.poseDirty = true; studio.overlayDirty = true; studio.sceneDirty = true;
    syncCollisionUi(); syncInteractiveUi(); evaluateAndRender(true); requestStudioFrame();
    return clone(t);
  }
  function bindInteractiveUi() {
    const sec = $('studio-interactive-section'); if (!sec) return;
    const toggle = $('interactive-toggle-btn');
    if (toggle) toggle.addEventListener('click', () => { if (studio.interactive?.active) exitInteractivePreview(); else enterInteractivePreview(); });
    const atkBtn = $('interactive-attack-btn'); if (atkBtn) atkBtn.addEventListener('click', () => { triggerInteractiveAttack(); });
    const shBtn = $('interactive-shield-btn'); if (shBtn) shBtn.addEventListener('click', () => { triggerInteractiveShield(); });
    const canBtn = $('interactive-cancel-btn'); if (canBtn) canBtn.addEventListener('click', () => { interactiveCancelAttack('cancel'); });
    const sweepBtn = $('interactive-sweep-btn'); if (sweepBtn) sweepBtn.addEventListener('click', () => { runCollisionSweep().catch(() => {}); });
    const adoptInteractiveTemplate = (family, modeWanted) => {
      try {
        const dcfg = applyDirectionalTemplate(family, modeWanted);
        const tpl = studio.payload?.locomotion_templates?.[dcfg.family_id]?.[dcfg.mode];
        const it = studio.interactive; if (!it) return;
        it.baseSpeed = clamp(Number(tpl?.recommended_speed_m_s) || Number(it.baseSpeed) || 0.8, 0.1, 2.5);
        studio.movementSpeed = it.baseSpeed;
        if (studio.config.directional) {
          if (Number.isFinite(Number(tpl?.direction_transition_ms))) studio.config.directional.direction_transition_ms = Number(tpl.direction_transition_ms);
          studio.config.directional.velocity = [0, 0];
          studio.config.directional.velocity_keys = [{ time_s: 0, vx: 0, vy: 0 }];
          studio.config.directional.velocity_interpolation = 'step';
        }
        if (it.keys.size) {
          const now = interactiveWrappedTime();
          if (studio.config.directional) studio.config.directional.velocity_keys = [{ time_s: 0, vx: 0, vy: 0 }, ...(now > 1e-6 ? [{ time_s: now, vx: 0, vy: 0 }] : [])];
          interactiveSetMovementFromKeys();
        }
      } catch (err) { toast(err.message, true); }
    };
    const fam = $('interactive-family'); if (fam) fam.addEventListener('change', (e) => {
      if (!studio.interactive?.active) return;
      adoptInteractiveTemplate(e.target.value, studio.config.directional.mode);
      evaluateAndRender(true); syncInteractiveUi();
    });
    const mode = $('interactive-mode'); if (mode) mode.addEventListener('change', (e) => {
      if (!studio.interactive?.active) return;
      adoptInteractiveTemplate(studio.config.directional.family_id, e.target.value);
      evaluateAndRender(true); syncInteractiveUi();
    });
    const itTrans = $('interactive-transition-ms'); if (itTrans) itTrans.addEventListener('input', (e) => {
      if (!studio.config.directional) return;
      studio.config.directional.direction_transition_ms = clamp(Number(e.target.value) || 0, 0, 300);
      const lbl = $('interactive-transition-ms-label'); if (lbl) lbl.textContent = `${Math.round(studio.config.directional.direction_transition_ms)} ms`;
      const lt = $('direction-transition-ms'); if (lt && document.activeElement !== lt) lt.value = String(studio.config.directional.direction_transition_ms);
      const ltl = $('direction-transition-ms-label'); if (ltl) ltl.textContent = `${Math.round(studio.config.directional.direction_transition_ms)} ms`;
      evaluateAndRender(true);
    });
    const itSpeed = $('interactive-speed'); if (itSpeed) itSpeed.addEventListener('input', (e) => {
      const it = studio.interactive; if (!it?.active) return;
      it.baseSpeed = clamp(Number(e.target.value) || 0.8, 0.05, 2.5);
      studio.movementSpeed = it.baseSpeed;
      const lbl = $('interactive-speed-label'); if (lbl) lbl.textContent = `${it.baseSpeed.toFixed(2)} m/s`;
      interactiveSetMovementFromKeys();
    });
    const mouseSel = $('interactive-mouse-target'); if (mouseSel) mouseSel.addEventListener('change', (e) => { if (studio.interactive) studio.interactive.mouseTarget = e.target.value; updateInteractiveLiveUi(); });
    const policySel = $('interactive-policy'); if (policySel) policySel.addEventListener('change', (e) => {
      const def = studio.attackDraft; if (!def) return;
      def.locomotion_policy = e.target.value; invalidateAttackDraftCache();
      if (studio.interactive?.attack?.active) {
        const ev = (studio.config.events || []).find((x) => x.id === studio.interactive.attack.eventId);
        if (ev) { ev.mask = attackMaskForPolicyJS(def, studio.payload.joints); ev.suspend_locomotion = !attackAllowsLocomotionJS(def); studio.interactive.attack.def.locomotion_policy = def.locomotion_policy; studio.interactive.attack.policy = ev.suspend_locomotion ? 'full_body_override' : 'upper_body_with_locomotion'; }
      }
      if (studio.attackActive) attackAfterChange('Edited attack locomotion policy');
      else evaluateAndRender(true);
      syncInteractiveUi();
    });
    const rootSel = $('interactive-root-policy'); if (rootSel) rootSel.addEventListener('change', (e) => {
      const def = studio.attackDraft; if (!def) return; def.root_motion_policy = e.target.value; invalidateAttackDraftCache();
      const expRoot = $('export-root-policy'); if (expRoot) expRoot.value = e.target.value;
      evaluateAndRender(true); syncInteractiveUi();
    });
    sec.addEventListener('input', (e) => {
      const el = e.target; if (el.dataset.interactiveTargetField) setInteractiveTargetField(el.dataset.interactiveTargetField, el.value);
    });
    sec.addEventListener('change', (e) => {
      const el = e.target;
      if (el.dataset.interactiveTargetField) { setInteractiveTargetField(el.dataset.interactiveTargetField, el.value); return; }
      if (el.id === 'interactive-target-gaze') { studio.attention.enabled = el.checked; syncAttentionUi(); evaluateAndRender(true); syncInteractiveUi(); }
      else if (el.id === 'interactive-target-shield') { studio.shieldTarget.enabled = el.checked; syncShieldUi(); evaluateAndRender(true); syncInteractiveUi(); }
      else if (el.id === 'interactive-target-weapon') { studio.ikContact.enabled = el.checked; syncIkUi(); evaluateAndRender(true); syncInteractiveUi(); }
      else if (el.id === 'interactive-facing-enabled') { studio.actorFacing.enabled = el.checked; studio.actorFacing.previous_yaw_deg = null; studio.actorFacing.turn_dt_s = null; syncActorFacingUi(); syncInteractiveUi(); evaluateAndRender(true); requestStudioFrame(); }
      else if (el.id === 'interactive-facing-mode') { studio.actorFacing.mode = el.value; studio.actorFacing.previous_yaw_deg = null; studio.actorFacing.turn_dt_s = null; syncActorFacingUi(); syncInteractiveUi(); evaluateAndRender(true); requestStudioFrame(); }
      else if (el.id === 'interactive-turn-style') { studio.actorFacing.turn_style = el.value; studio.actorFacing.previous_yaw_deg = null; studio.actorFacing.turn_dt_s = null; if (el.value === 'smooth' && studio.interactive) studio.interactive.lastActorYaw = studio.lastEval?.actor_facing?.yaw_deg ?? null; syncActorFacingUi(); syncInteractiveUi(); evaluateAndRender(true); requestStudioFrame(); }
      else if (el.id === 'interactive-overlay-shapes') { studio.collisionOverlays.shapes = el.checked; syncCollisionUi(); studio.overlayDirty = true; studio.sceneDirty = true; requestStudioFrame(); }
      else if (el.id === 'interactive-overlay-target') { studio.collisionOverlays.target = el.checked; syncCollisionUi(); studio.overlayDirty = true; studio.sceneDirty = true; requestStudioFrame(); }
    });
    window.addEventListener('keydown', (e) => {
      if (!studio.interactive?.active) return;
      const tag = String(e.target?.tagName || '').toLowerCase();
      if (tag === 'input' || tag === 'select' || tag === 'textarea') return;
      if (e.code === 'KeyW' || e.code === 'KeyA' || e.code === 'KeyS' || e.code === 'KeyD') {
        e.preventDefault(); studio.interactive.keys.add(e.code); interactiveSetMovementFromKeys(); return;
      }
      if (e.repeat) return;
      if (e.code === 'Space') { e.preventDefault(); triggerInteractiveAttack(); }
      else if (e.code === 'KeyF') { e.preventDefault(); triggerInteractiveShield(); }
      else if (e.code === 'KeyX' || e.code === 'Escape') { e.preventDefault(); interactiveCancelAttack('key_cancel'); }
    });
    window.addEventListener('keyup', (e) => {
      if (!studio.interactive?.active) return;
      if (studio.interactive.keys.delete(e.code)) { e.preventDefault(); interactiveSetMovementFromKeys(); }
    });
    const vp = $('studio-viewport');
    if (vp) vp.addEventListener('pointermove', (e) => {
      if (!studio.interactive?.active || e.buttons !== 0) return;
      if (e.target?.tagName !== 'CANVAS') return;
      if (interactiveAimFromPointer(e.clientX, e.clientY)) { if (!studio.playing) requestStudioFrame(); }
    });
    const mouseSel2 = $('interactive-mouse-target');
    if (mouseSel2) mouseSel2.value = 'gaze';
    syncInteractiveUi();
  }
  function buildExportConfigJS() {
    const def = studio.attackDraft;
    const config = { ...clone(studio.config), clip_turns: clipTurns() };
    if (!def) return config;
    // Canonical retimed attack preview composition: base locomotion (including
    // directional family/mode) + the attack layer + active constraints. Do not
    // leak transient interactive events into the reproducible export.
    config.events = [];
    return ensureAttackEventJS(config, def, studio.payload.joints);
  }
  function downloadJsonFile(filename, data) {
    const blob = new Blob([JSON.stringify(data, null, 2) + '\n'], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a'); a.href = url; a.download = filename; document.body.appendChild(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  async function exportCombatAuthoring(mode = 'bundle', options = {}) {
    const def = studio.attackDraft; if (!def) throw new Error('no attack definition');
    const sampleFps = Number(options.sampleFps ?? $('export-sample-fps')?.value ?? 30);
    const rootPolicy = options.rootMotionPolicy ?? $('export-root-policy')?.value ?? def.root_motion_policy ?? 'preserve_source';
    const includeCollision = options.includeCollision ?? ($('export-include-collision')?.checked ?? true);
    const compareReference = options.compareReference ?? ($('export-compare-reference')?.checked ?? false);
    const config = buildExportConfigJS();
    const actorExport = clone(studio.actorFacing || defaultActorFacingJS());
    actorExport.previous_yaw_deg = null;
    actorExport.turn_dt_s = null;
    const body = {
      revision: 0, state: studio.state, mode, sample_fps: sampleFps, root_motion_policy: rootPolicy,
      include_collision: includeCollision, compare_reference: compareReference,
      config_override: config, attention_override: studio.attention, actor_facing_override: actorExport, ik_override: studio.ikContact,
      shield_target_override: studio.shieldTarget, equipment_override: studio.equipment,
      contact_correction_override: studio.contactCorrection,
      authored_clips_override: studio.authoredClips || studio.payload.authored_clips,
      attack_override: def, target_mannequin_override: collisionTarget(def), accuracy_override: collisionAccuracy(def),
    };
    const status = $('export-status');
    if (status) setTextIfChanged(status, `Exporting ${mode} in Rust (${sampleFps} fps, root=${rootPolicy})…`);
    const res = await fetch('/api/studio/export', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    const data = await res.json();
    if (!res.ok) { if (status) setTextIfChanged(status, `Export failed: ${data.error || res.status}`); throw new Error(data.error || `export HTTP ${res.status}`); }
    if (options.download !== false) {
      const ext = mode === 'attack_definition' ? 'attack_definition' : mode === 'composed_animation' ? 'composed_animation' : 'combat_bundle';
      downloadJsonFile(`${def.attack_id}_${ext}.json`, data);
    }
    if (status) setTextIfChanged(status, `Exported ${data.format || mode} · ${data.composed_animation?.sample_count ?? data.attack_definition?.attack_id ?? def.attack_id} ${data.format === 'gon.attack_definition_export.v1' ? 'definition' : 'frames'} · deterministic reproducible JSON`);
    return data;
  }
  function bindExportUi() {
    const sec = $('studio-export-section'); if (!sec) return;
    const wrap = (btnId, mode) => { const btn = $(btnId); if (btn) btn.addEventListener('click', () => { exportCombatAuthoring(mode, { download: true }).catch((err) => toast(`Export failed: ${err.message}`, true)); }); };
    wrap('export-bundle-btn', 'bundle');
    wrap('export-composed-btn', 'composed_animation');
    wrap('export-attack-btn', 'attack_definition');
    const rp = $('export-root-policy'); if (rp) rp.addEventListener('change', (e) => {
      const def = studio.attackDraft; if (def) { def.root_motion_policy = e.target.value; invalidateAttackDraftCache(); syncInteractiveUi(); }
    });
  }

  // ---------- CA2 collision overlay rendering (Three.js proxies) ----------
  function viewerCollisionVec(pos) { return new THREE.Vector3(-pos[0], pos[2], pos[1]); }
  function viewerCollisionQuat(q) {
    const axes = [[1, 0, 0], [0, 1, 0], [0, 0, 1]].map((a) => Q.rotateVecByQuat(q, a)).map((v) => viewerCollisionVec(v));
    const m = new THREE.Matrix4().makeBasis(
      new THREE.Vector3(axes[0].x, axes[0].y, axes[0].z),
      new THREE.Vector3(axes[1].x, axes[1].y, axes[1].z),
      new THREE.Vector3(axes[2].x, axes[2].y, axes[2].z));
    return new THREE.Quaternion().setFromRotationMatrix(m);
  }
  function collisionOverlayColor(role, eventMode, isTarget) {
    if (role === 'block_volume') return 0x5fd0c2;
    if (role === 'hurtbox') return isTarget ? 0x76c27a : 0x698f8c;
    if (role === 'world_proxy') return 0x9fb3c8;
    return eventMode === 'instant' ? 0xff4fd8 : 0xff8a3d;
  }
  function makeCollisionOverlayObject(shapeType, dims, role, eventMode, isTarget) {
    const color = collisionOverlayColor(role, eventMode, isTarget);
    const mat = new THREE.MeshBasicMaterial({ color, transparent: true, opacity: eventMode === 'instant' ? 0.42 : 0.24, depthWrite: false, side: THREE.DoubleSide });
    const edgeMat = new THREE.LineBasicMaterial({ color, transparent: true, opacity: 0.9 });
    let obj;
    if (shapeType === 'sphere') {
      obj = new THREE.Mesh(new THREE.SphereGeometry(Math.max(0.005, dims[0]), 14, 10), mat);
      obj.renderOrder = 8;
    } else if (shapeType === 'box') {
      const geo = new THREE.BoxGeometry(Math.max(0.004, dims[0]), Math.max(0.004, dims[1]), Math.max(0.004, dims[2]));
      obj = new THREE.Group();
      const mesh = new THREE.Mesh(geo, mat); mesh.renderOrder = 8; obj.add(mesh);
      const edges = new THREE.LineSegments(new THREE.EdgesGeometry(geo), edgeMat); edges.renderOrder = 9; obj.add(edges);
    } else {
      const r = Math.max(0.005, dims[0]), len = Math.max(0.01, dims[1]);
      obj = new THREE.Group();
      const cyl = new THREE.Mesh(new THREE.CylinderGeometry(r, r, len, 12, 1, true), mat); cyl.renderOrder = 8; obj.add(cyl);
      const s1 = new THREE.Mesh(new THREE.SphereGeometry(r, 10, 6), mat); s1.position.y = len * 0.5; s1.renderOrder = 8; obj.add(s1);
      const s2 = new THREE.Mesh(new THREE.SphereGeometry(r, 10, 6), mat); s2.position.y = -len * 0.5; s2.renderOrder = 8; obj.add(s2);
      const ring = new THREE.Mesh(new THREE.TorusGeometry(r, Math.min(0.004, r * 0.12), 6, 16), new THREE.MeshBasicMaterial({ color, transparent: true, opacity: 0.85, depthWrite: false }));
      ring.rotation.x = Math.PI / 2; ring.position.y = len * 0.5; obj.add(ring);
    }
    return obj;
  }
  function disposeCollisionObject(obj) {
    if (!obj) return;
    const seenGeo = new Set(), seenMat = new Set();
    obj.traverse((ch) => {
      if (ch.geometry && !seenGeo.has(ch.geometry)) { seenGeo.add(ch.geometry); ch.geometry.dispose(); }
      if (ch.material) {
        const mats = Array.isArray(ch.material) ? ch.material : [ch.material];
        for (const m of mats) if (m && !seenMat.has(m)) { seenMat.add(m); m.dispose(); }
      }
    });
  }
  function syncCollisionOverlayGroup(group, shapes, isTarget, visible) {
    if (!group) return;
    group.visible = !!visible && shapes.length > 0;
    if (!group.visible) return;
    const v = studio.viewer;
    const map = v.collisionOverlayObjects || (v.collisionOverlayObjects = new Map());
    const prefix = `${group.name}|`;
    const used = new Set();
    for (const sh of shapes) {
      const mapKey = prefix + sh.id;
      used.add(mapKey);
      const key = `${sh.shape_type}|${sh.dimensions_m.map((v) => Number(v).toFixed(4)).join(',')}|${sh.role}|${sh.event_mode || 'swept'}|${isTarget}`;
      let obj = map.get(mapKey);
      if (!obj || obj.userData.collisionKey !== key) {
        if (obj) { group.remove(obj); disposeCollisionObject(obj); }
        obj = makeCollisionOverlayObject(sh.shape_type, sh.dimensions_m, sh.role, sh.event_mode || 'swept', isTarget);
        obj.name = sh.id; obj.userData.collisionKey = key;
        group.add(obj); map.set(mapKey, obj);
      }
      obj.visible = true;
      obj.position.copy(viewerCollisionVec(sh.position));
      obj.quaternion.copy(viewerCollisionQuat(sh.orientation_xyzw));
    }
    for (let i = group.children.length - 1; i >= 0; i--) {
      const ch = group.children[i];
      const mapKey = prefix + ch.name;
      if (!used.has(mapKey)) {
        group.remove(ch); map.delete(mapKey); disposeCollisionObject(ch);
      }
    }
  }
  function clearCollisionGroup(group) {
    while (group && group.children.length) {
      const ch = group.children.pop();
      disposeCollisionObject(ch);
    }
  }
  function rebuildCollisionSweepOverlays() {
    const v = studio.viewer; if (!v) return;
    const res = studio.collisionResult;
    if (v.collisionResultRef === res) return;
    v.collisionResultRef = res;
    clearCollisionGroup(v.collisionGhostGroup);
    clearCollisionGroup(v.collisionPathGroup);
    clearCollisionGroup(v.collisionContactGroup);
    if (!res || res.error || res.canceled) return;
    // Previous samples as ghost points at each sample shape origin.
    const pts = [];
    for (const sm of (res.sweep_samples || [])) {
      pts.push(viewerCollisionVec(sm.position));
      if (pts.length >= 600) break;
    }
    if (pts.length) {
      const geo = new THREE.BufferGeometry().setFromPoints(pts);
      const mat = new THREE.PointsMaterial({ color: 0xf4ead5, size: 0.035, transparent: true, opacity: 0.65, depthWrite: false, sizeAttenuation: true });
      const points = new THREE.Points(geo, mat); points.renderOrder = 10; v.collisionGhostGroup.add(points);
    }
    // Sweep paths: connect successive base and tip segment endpoints.
    for (const path of (res.sweep_paths || [])) {
      const drawPath = (list, color) => {
        if (!list || list.length < 2) return;
        const geo = new THREE.BufferGeometry().setFromPoints(list.map((p) => viewerCollisionVec(p)));
        const line = new THREE.Line(geo, new THREE.LineBasicMaterial({ color, transparent: true, opacity: 0.85, depthWrite: false }));
        line.renderOrder = 11; v.collisionPathGroup.add(line);
      };
      const isTarget = false; void isTarget;
      drawPath(path.base_points, 0xffb36b);
      drawPath(path.tip_points, 0xff6b4a);
    }
    // Contact points with surface normal rays.
    for (const c of (res.contacts || [])) {
      const col = c.outcome === 'blocked' ? 0x5fd0c2 : (c.event_mode === 'instant' ? 0xff4fd8 : 0xff4a3d);
      const p = viewerCollisionVec(c.position);
      const ball = new THREE.Mesh(new THREE.SphereGeometry(c.event_mode === 'instant' ? 0.045 : 0.038, 12, 8), new THREE.MeshBasicMaterial({ color: col, depthTest: false }));
      ball.position.copy(p); ball.renderOrder = 22; v.collisionContactGroup.add(ball);
      const n = viewerCollisionVec(c.normal).normalize();
      const geo = new THREE.BufferGeometry().setFromPoints([p, p.clone().addScaledVector(n, 0.24)]);
      const line = new THREE.Line(geo, new THREE.LineBasicMaterial({ color: 0xffe066, depthTest: false, transparent: true, opacity: 0.95 }));
      line.renderOrder = 22; v.collisionContactGroup.add(line);
    }
  }
  function updateCollisionOverlays(result) {
    const v = studio.viewer; if (!v || typeof THREE === 'undefined') return;
    const attack = result?.attack || null;
    const ov = studio.collisionOverlays;
    const attackShapes = attack ? (attack.collision_shapes || []).filter((sh) => sh.enabled && sh.world_position && sh.world_orientation_xyzw).map((sh) => ({
      id: sh.id, shape_type: sh.shape_type, dimensions_m: sh.dimensions_m, role: sh.role, event_mode: sh.event_mode,
      position: sh.world_position, orientation_xyzw: sh.world_orientation_xyzw,
    })) : [];
    syncCollisionOverlayGroup(v.collisionShapesGroup, attackShapes, false, ov.shapes && !!attack);
    const interactiveTarget = !attack && studio.interactive?.active && studio.attackDraft
      ? Q.targetMannequinShapes(collisionTarget(studio.attackDraft), Q.timelineTime(studio.timelineTime, studio.timeline.duration_s, studio.loop))
      : [];
    const targetShapes = attack ? (attack.target_shapes || []).map((sh) => ({
      id: sh.id, shape_type: sh.shape_type, dimensions_m: sh.dimensions_m, role: sh.role, event_mode: 'target',
      position: sh.position, orientation_xyzw: sh.orientation_xyzw,
    })) : interactiveTarget.map((sh) => ({
      id: sh.id, shape_type: sh.shape_type, dimensions_m: sh.dimensions_m, role: sh.role, event_mode: 'target',
      position: sh.position, orientation_xyzw: sh.orientation_xyzw,
    }));
    syncCollisionOverlayGroup(v.collisionTargetGroup, targetShapes, true, ov.target && (!!attack || !!interactiveTarget.length));
    rebuildCollisionSweepOverlays();
    const res = studio.collisionResult;
    v.collisionGhostGroup.visible = !!ov.ghosts && !!res && !res.error && !res.canceled;
    v.collisionPathGroup.visible = !!ov.paths && !!res && !res.error && !res.canceled;
    v.collisionContactGroup.visible = !!ov.contacts && !!res && !res.error && !res.canceled;
  }

  function disposeMaterialTextures(mat) {
    if (!mat) return;
    for (const key of ['map', 'alphaMap', 'aoMap', 'bumpMap', 'displacementMap', 'emissiveMap', 'envMap', 'lightMap', 'metalnessMap', 'normalMap', 'roughnessMap', 'specularMap', 'clearcoatMap', 'clearcoatNormalMap', 'clearcoatRoughnessMap', 'iridescenceMap', 'sheenColorMap', 'sheenRoughnessMap', 'transmissionMap', 'thicknessMap']) {
      const tex = mat[key];
      if (tex && tex.dispose) { try { tex.dispose(); } catch (_) {} }
    }
  }
  function disposeStudio(reason = 'manual') {
    if (studio.disposed) return false;
    studio.disposed = true; studio.disposeReason = reason;
    studio.playing = false;
    studio.perfCounters.lifecycleDisposals++;
    if (studio.rafPending && studio.rafId) cancelAnimationFrame(studio.rafId);
    studio.rafPending = false; studio.rafId = 0; studio.frameRequested = false;
    cancelPendingCollisionRequest();
    clearTimeout(studio._collisionTimer); studio._collisionTimer = null;
    clearTimeout(toast._t);
    if (studio._resizeHandler) { window.removeEventListener('resize', studio._resizeHandler); studio._resizeHandler = null; }
    const v = studio.viewer;
    if (v) {
      const seenGeo = new Set(), seenMat = new Set();
      v.scene?.traverse((obj) => {
        if (obj.geometry && !seenGeo.has(obj.geometry)) { seenGeo.add(obj.geometry); try { obj.geometry.dispose(); } catch (_) {} }
        const mats = obj.material ? (Array.isArray(obj.material) ? obj.material : [obj.material]) : [];
        for (const m of mats) if (m && !seenMat.has(m)) { seenMat.add(m); disposeMaterialTextures(m); try { m.dispose(); } catch (_) {} }
        if (obj.isLight && obj.shadow) { try { obj.shadow.map?.dispose(); } catch (_) {} try { obj.shadow.mapPass?.dispose?.(); } catch (_) {} }
      });
      try { v.scene?.clear(); } catch (_) {}
      try { v.renderer?.dispose(); } catch (_) {}
      try { v.renderer?.forceContextLoss(); } catch (_) {}
      try { v.renderer?.domElement?.remove(); } catch (_) {}
      v.partMeshes?.clear(); v.collisionMeshCache?.clear(); v.collisionOverlayObjects?.clear();
      v.collisionResultRef = null;
    }
    studio.partDetails?.clear();
    studio.attackLedger = null;
    studio.collisionResult = null;
    studio.lastEval = null;
    studio.bind = null;
    studio.weights = null;
    return true;
  }

  // ---------- Initialization / test hooks ----------
  async function init() {
    const [mesh, rig, catalog, partsCatalog, payload] = await Promise.all([
      fetchJson('/api/mesh'), fetchJson('/api/rig'), fetchJson('/api/catalog'), fetchJson('/api/parts'), fetchJson('/api/studio/demo'),
    ]);
    studio.mesh = mesh; studio.rig = rig; studio.catalog = catalog; studio.partsCatalog = partsCatalog;
    studio.payload = payload; studio.config = clone(payload.config); studio.timeline = clone(payload.timeline);
    studio.authoredClips = clone(payload.authored_clips || {});
    studio.authoredClipId = studio.authoredClips.authored_sword_attack_v1 ? 'authored_sword_attack_v1' : (Object.keys(studio.authoredClips)[0] || null);
    studio.authoringDraft = studio.authoredClipId ? clone(studio.authoredClips[studio.authoredClipId]) : null;
    studio.equipment = clone(payload.equipment || defaultEquipmentConfig());
    studio.contactCorrection = clone(payload.contact_correction || { enabled: false, markers: [], max_vertical_correction_m: 0.15, max_horizontal_correction_m: 0.25, weight: 1 });
    studio.authoredStoreWarnings = [];
    studio.attackDefinitions = clone(payload.attack_definitions || {});
    studio.attackId = payload.attack_definition_id || Object.keys(studio.attackDefinitions)[0] || null;
    studio.attackDraft = studio.attackId ? clone(studio.attackDefinitions[studio.attackId]) : null;
    studio.attackBaseline = studio.attackDraft ? clone(studio.attackDraft) : null;
    studio.attackStoreWarnings = [];
    invalidateSourceContentCache(); invalidateAttackDraftCache();
    if (studio.authoringDraft) syncAuthoringDraftToRuntime();
    if (studio.config.directional) {
      const v = studio.config.directional.velocity || [0, 0];
      studio.movementSpeed = Math.hypot(v[0], v[1]);
      studio.lastDirectionDeg = studio.movementSpeed > 1e-9 ? normalizeDeg(Math.atan2(v[0], v[1]) * 180 / Math.PI) : 0;
      if (!payload.locomotion_templates || !payload.locomotion_templates[studio.config.directional.family_id]?.[studio.config.directional.mode]) {
        studio.config.directional = clone(payload.directional);
      }
    }
    studio.timeline.duration_s = Number(studio.timeline.duration_s);
    studio.attention = clone(payload.attention || { enabled: false, profile: 'upper_body', target: [0.45, 0.55, 1.62], deadzone_deg: 2.0, cone_half_angle_deg: 110.0, max_yaw_deg: 70.0, max_pitch_deg: 45.0, reaction_delay_s: 0.15, auto_orbit: false, orbit_radius_m: 0.30, orbit_period_s: 4.0 });
    studio.attention.smoothing_tau_s = Number(studio.attention.smoothing_tau_s ?? 0);
    studio.attention.smoothing_samples = Number(studio.attention.smoothing_samples ?? 12);
    studio.actorFacing = clone(payload.actor_facing || defaultActorFacingJS());
    studio.actorFacing.body_facing_target = studio.actorFacing.body_facing_target || [0.0, 1.0, 0.0];
    studio.actorFacing.actor_position = studio.actorFacing.actor_position || [0, 0, 0];
    studio.actorFacing.base_yaw_deg = Number(studio.actorFacing.base_yaw_deg ?? 0);
    studio.actorFacing.max_turn_rate_deg_s = Number(studio.actorFacing.max_turn_rate_deg_s ?? 360);
    studio.actorFacing.previous_yaw_deg = studio.actorFacing.previous_yaw_deg ?? null;
    studio.actorFacing.turn_dt_s = studio.actorFacing.turn_dt_s ?? null;
    studio.sharedTarget = clone(studio.attention.target || studio.actorFacing.body_facing_target || [0.45, 0.55, 1.62]);
    studio.ikContact = clone(payload.ik_contact || { enabled: false, chain: 'right_arm', target_mode: 'head_relative', anchor_parent: 'mixamorig:Head', local_offset: [0.085, 0.01, 0.105], weight: 1.0, world_target: [0.0, 0.5, 1.5] });
    studio.ikContact.target_orientation_xyzw = studio.ikContact.target_orientation_xyzw || null;
    studio.ikContact.rotation_weight = Number(studio.ikContact.rotation_weight ?? 1.0);
    studio.ikContact.max_rotation_deg = Number(studio.ikContact.max_rotation_deg ?? 180.0);
    studio.shieldTarget = clone(payload.shield_target || { enabled: false, target_mode: 'world', anchor_parent: 'mixamorig:Head', local_offset: [-0.34, 0.08, 0.20], weight: 1.0, world_target: [-0.38, 0.42, 1.18] });
    studio.shieldTarget.facing_target = studio.shieldTarget.facing_target || null;
    studio.shieldTarget.rotation_weight = Number(studio.shieldTarget.rotation_weight ?? 1.0);
    studio.shieldTarget.max_rotation_deg = Number(studio.shieldTarget.max_rotation_deg ?? 90.0);
    await loadSkinWeights();
    if (location.hash.startsWith('#character=')) {
      const imported = JSON.parse(decodeURIComponent(location.hash.slice(11)));
      // Validate the whole recipe before resolving IDs or changing the demo.
      const res = await fetch('/api/evaluate', {method:'POST', headers:{'Content-Type':'application/json'},
        body: JSON.stringify({revision:0,state:imported})});
      if (!res.ok) throw Error(`Invalid Character Studio recipe: ${await res.text()}`);
      imported.rig = null;
      studio.editorState = imported;
      BODY_PRESETS.unshift({id:'from_editor',label:'From Character Studio'});
      studio.activeParts.clear();
      for (const [id, inst] of Object.entries(imported.parts)) if (inst.visible) selectPart(id, true);
    }
    studio.state = bodyStateForPreset(BODY_PRESETS[0].id);
    applyPartsToState();
    setupViewer();
    await ensurePartDetail('cc0_elegant_blouse');
    for (const id of studio.partDetails.keys()) ensurePartMesh(id);
    await refreshEquipmentAndBind();
    populateSelects(); renderEventCards(); renderMaskEditor(); renderTimeline(); renderPartsList();
    syncActorFacingUi(); syncAttentionUi(); syncIkUi(); syncShieldUi(); syncEquipmentUi(); syncAuthoringUi(); syncAttackUi(); bindUi(); bindActorFacingUi(); bindAttentionUi(); bindAuthoringUi(); bindAttackUi(); bindCollisionUi(); bindInteractiveUi(); bindExportUi(); syncInteractiveUi();
    evaluateAndRender(true);
    requestStudioFrame();
    window.addEventListener('pagehide', () => disposeStudio('pagehide'));
    window.addEventListener('beforeunload', () => disposeStudio('beforeunload'));
    studio.ready = true;
    studio._readyResolve();
  }

  // Narrow seam for combat_layers.js, which adds its own pose source.
  window.animationStudioHost = {
    studio, waitForReady: () => readyPromise, selectPart, refreshEquipmentAndBind, evaluateAndRender,
    requestStudioFrame, updateCamera, actorIdentityJS, defaultEquipmentConfig,
  };

  window.animationStudio = {
    isReady: () => studio.ready,
    waitForReady: () => readyPromise,
    getPayload: () => studio.payload,
    getConfig: () => clone(studio.config),
    getArmTurns: () => clone(studio.armTurns),
    setArmsClear: (on) => { studio.armsClear = !!on; syncArmTurnsUi(); return evaluateAndRender(true); },
    getTimeline: () => ({
      time: studio.timelineTime, duration: studio.timeline.duration_s, loop: studio.loop,
      speed: studio.speed, playing: studio.playing, loopedLocomotion: studio.config.locomotion_looped,
      locomotionClipId: studio.config.locomotion_clip_id,
      directional: studio.config.directional ? {
        family_id: studio.config.directional.family_id, mode: studio.config.directional.mode,
        velocity: (studio.config.directional.velocity || []).slice(), stride_length_m: studio.config.directional.stride_length_m,
      } : null,
      authoringActive: studio.authoringActive,
      authoringClipId: studio.authoringDraft?.clip_id || null,
      authoringFrame: currentAuthoringFrame(),
    }),
    setTimelineTime: (t) => { setTimeline(t, true); return studio.timelineTime; },
    setPlaying: (on) => { studio.playing = !!on; $('studio-play-btn').disabled = !!on; if (on) { resetFrameRateWindow(); requestStudioFrame(); } },
    setLoop: (on) => { studio.loop = !!on; $('studio-loop').checked = studio.loop; return evaluateAndRender(true); },
    setSpeed: (v) => { studio.speed = clamp(Number(v) || 1, 0.1, 2); return studio.speed; },
    triggerEvent: (id) => { triggerEventAtPlayhead(id); return studio.config.events.find((e) => e.id === id)?.start_time; },
    updateEvent: (id, patch) => {
      const ev = studio.config.events.find((e) => e.id === id); if (!ev) throw new Error(`unknown event ${id}`);
      Object.assign(ev, clone(patch));
      renderEventCards(); renderMaskEditor(); renderTimeline(); evaluateAndRender(true);
      return clone(ev);
    },
    setMaskWeight: (eventId, jointIndex, weight) => {
      const ev = studio.config.events.find((e) => e.id === eventId); if (!ev) throw new Error(`unknown event ${eventId}`);
      ev.mask[jointIndex] = clamp(Number(weight), 0, 1);
      renderMaskEditor(); evaluateAndRender(true); return ev.mask[jointIndex];
    },
    setEventMuted: (id, muted) => { if (muted) studio.muted.add(id); else studio.muted.delete(id); renderEventCards(); renderTimeline(); evaluateAndRender(true); },
    setSolo: (id) => { studio.solo = id || null; renderEventCards(); renderTimeline(); evaluateAndRender(true); },
    setSelectedEvent: (id) => { studio.selectedEvent = id; $('event-select').value = id; renderMaskEditor(); renderEventCardSelection(); },
    setSelectedJoint: (name) => { studio.selectedJoint = name; $('studio-joint-select').value = name; studio.poseDirty = true; requestStudioFrame(); if (studio.lastEval) updateInspector(studio.lastEval); if (studio.authoringDraft) syncAuthoringUi(); },
    setBodyPreset: async (id) => { $('studio-body-preset').value = id; await reloadBodyPreset(id); evaluateAndRender(true); },
    setPart: async (id, visible) => {
      selectPart(id,visible);
      await refreshEquipmentAndBind(); evaluateAndRender(true);
    },
    setShieldVisible: (v) => { studio.shieldVisible = !!v; $('studio-show-shield').checked = studio.shieldVisible; evaluateAndRender(true); },
    setSwordVisible: (v) => { studio.swordVisible = !!v; if ($('studio-show-sword')) $('studio-show-sword').checked = studio.swordVisible; evaluateAndRender(true); },
    getEvaluation: () => {
      const r = studio.lastEval; if (!r) return null;
      return {
        timeline_time: r.timelineTime, locomotion_time: r.locomotionTime, wrapped: r.wrapped,
        composed: r.composed, claims: r.claims, active_layers: r.activeLayers, conflicts: r.conflicts,
        attention: r.attention, actor_facing: r.actor_facing, ik_contact: r.ikContact, shield_target: r.shieldTarget,
        authored: r.authored, attack: r.attack, contact_correction: r.contactCorrection, equipment: r.equipment, directional: r.directional,
        joint_heads: r.jointHeads, sockets: r.sockets, timings_ms: r.timings_ms,
        positions: Array.from(r.positions), normals: Array.from(r.normals),
        activePartIds: [...studio.activeParts], shieldVisible: studio.shieldVisible,
        swordVisible: studio.swordVisible, skeletonVisible: studio.skeletonVisible,
      };
    },
    getComposedSummary: () => {
      const r = studio.lastEval; if (!r) return null;
      return { time: r.timelineTime, locomotionTime: r.locomotionTime, composed: r.composed, claims: r.claims,
        activeLayers: r.activeLayers, conflicts: r.conflicts, attention: r.attention, actorFacing: r.actor_facing, ikContact: r.ikContact,
        shieldTarget: r.shieldTarget, authored: r.authored, attack: r.attack, contactCorrection: r.contactCorrection,
        equipment: r.equipment, directional: r.directional, jointHeads: r.jointHeads, sockets: r.sockets,
        partPositions: r.partOut.map(({ id, pd, pp }) => ({ id, positions: Array.from(pd.gp).slice(0, pp.bp.vertexCount * 3) })) };
    },
    getProfileStats: () => ({ current: studio.profile.current, stats: profileStats(), fps: studio.profile.fps, rafHz: studio.profile.rafHz, poseHz: studio.profile.poseHz, rafTicks: studio.profile.rafTicks, evaluatedPoses: studio.profile.evaluatedPoses, renderedFrames: studio.profile.renderedFrames, frameCount: studio.profile.frames.length }),
    // Pure evaluation hook for Rust/JS parity checks (does not mutate timeline/UI).
    evaluateAtForParity: (timeS, configOverride = null, attentionOverride = null, ikOverride = null, shieldOverride = null, extrasOverride = null) => {
      const r = solveLocal(Number(timeS), configOverride, attentionOverride, ikOverride, shieldOverride, extrasOverride);
      const q = r.composed.rotations, tr = r.composed.translations;
      return {
        timeline_time_s: r.wrapped, locomotion_time_s: r.locomotionTime,
        composed: { rotations: q, translations: tr },
        claims: r.claims.map((c) => c ? { layer_id: c.layer_id, priority: c.priority, order: c.order, allow_constraints: c.allow_constraints } : null),
        active_layers: r.activeLayers, conflicts: r.conflicts,
        attention: r.attention, actor_facing: r.actor_facing, ik_contact: r.ikContact, shield_target: r.shieldTarget,
        authored: r.authored, attack: r.attack, contact_correction: r.contactCorrection, equipment: r.equipment, directional: r.directional,
        joint_heads: r.jointHeads, sockets: r.sockets.map((s) => ({ name: s.name, parent: s.parent, position: s.position, axes: s.axes })),
        part_positions: r.partOut.map(({ id, pd, pp }) => ({ id, positions: Array.from(pd.gp).slice(0, pp.bp.vertexCount * 3) })),
        part_render_positions: r.partOut.map(({ id, pd, pp }) => {
          const rmapP = pd.detail.mesh.render_to_vertex;
          const out = new Array(rmapP.length * 3);
          for (let r = 0; r < rmapP.length; r++) {
            const s = rmapP[r] * 3;
            out[r * 3] = pd.gp[s]; out[r * 3 + 1] = pd.gp[s + 1]; out[r * 3 + 2] = pd.gp[s + 2];
          }
          return { id, positions: out };
        }),
        positions: Array.from(r.positions), normals: Array.from(r.normals), timings_ms: r.timings_ms,
      };
    },
    solveLocalForParity: (timeS, configOverride = null, attentionOverride = null, ikOverride = null, shieldOverride = null, extrasOverride = null) => {
      const r = solveLocal(Number(timeS), configOverride, attentionOverride, ikOverride, shieldOverride, extrasOverride);
      return { composed: r.composed, claims: r.claims, attention: r.attention, actor_facing: r.actor_facing, ik_contact: r.ikContact, shield_target: r.shieldTarget, authored: r.authored, attack: r.attack, contact_correction: r.contactCorrection, equipment: r.equipment, directional: r.directional, jointHeads: r.jointHeads, sockets: r.sockets, positions: Array.from(r.positions), timings_ms: r.timings_ms };
    },
    getDirectionalConfig: () => clone(studio.config.directional),
    getDirectionalTemplates: () => clone(studio.payload.locomotion_templates || {}),
    setLocomotionFamily: (family, mode = null) => {
      const d = applyDirectionalTemplate(family, mode || studio.config.directional.mode);
      $('loco-family').value = d.family_id; syncDirectionalModeSelect('loco-mode', d.family_id, d.mode); syncDirectionalModeSelect('interactive-mode', d.family_id, d.mode);
      renderTimeline(); evaluateAndRender(true); syncInteractiveUi(); return clone(d);
    },
    setLocomotionMode: (mode) => {
      const d = applyDirectionalTemplate(studio.config.directional.family_id, mode);
      syncDirectionalModeSelect('loco-mode', d.family_id, d.mode); syncDirectionalModeSelect('interactive-mode', d.family_id, d.mode);
      renderTimeline(); evaluateAndRender(true); syncInteractiveUi(); return clone(d);
    },
    setMovementDirection: (deg) => {
      const r = setMovementInput(deg, studio.movementSpeed ?? currentDirectionalSpeedDir().speed);
      evaluateAndRender(true); return r;
    },
    setMovementSpeed: (speed) => {
      const r = setMovementInput(studio.lastDirectionDeg, speed);
      evaluateAndRender(true); return r;
    },
    setDirectionalConfig: (patch) => {
      Object.assign(studio.config.directional, clone(patch));
      if (patch.velocity) {
        const v = studio.config.directional.velocity;
        studio.movementSpeed = Math.hypot(v[0], v[1]);
        if (studio.movementSpeed > 1e-9) studio.lastDirectionDeg = normalizeDeg(Math.atan2(v[0], v[1]) * 180 / Math.PI);
      }
      if (studio.config.directional.family_id) $('loco-family').value = studio.config.directional.family_id;
      if (studio.config.directional.mode) $('loco-mode').value = studio.config.directional.mode;
      renderTimeline(); evaluateAndRender(true); return clone(studio.config.directional);
    },
    getProxyTransforms: () => {
      const v = studio.viewer; if (!v) return null;
      const grab = (obj) => {
        if (!obj) return null;
        obj.updateMatrixWorld(true);
        const p = new THREE.Vector3().setFromMatrixPosition(obj.matrixWorld);
        const q = new THREE.Quaternion(); obj.getWorldQuaternion(q);
        return { visible: obj.visible, position: [p.x, p.y, p.z], quaternion: [q.x, q.y, q.z, q.w] };
      };
      return { shield: grab(v.shield), sword: grab(v.sword), staff: grab(v.staff), daggerL: grab(v.daggerL), daggerR: grab(v.daggerR) };
    },
    getShieldTargetConfig: () => clone(studio.shieldTarget),
    setShieldTarget: (patch) => {
      Object.assign(studio.shieldTarget, clone(patch)); syncShieldUi(); evaluateAndRender(true);
      return clone(studio.shieldTarget);
    },
    getShieldTargetGizmoTransform: () => {
      const tg = studio.viewer?.shieldTargetGizmo; if (!tg) return null;
      return { visible: tg.visible, position: [tg.position.x, tg.position.y, tg.position.z] };
    },
    getAttentionConfig: () => clone(studio.attention),
    getIkConfig: () => clone(studio.ikContact),
    setAttention: (patch) => { Object.assign(studio.attention, clone(patch)); syncAttentionUi(); evaluateAndRender(true); return clone(studio.attention); },
    setIkContact: (patch) => { Object.assign(studio.ikContact, clone(patch)); syncIkUi(); evaluateAndRender(true); return clone(studio.ikContact); },
    getAttentionGizmoTransform: () => {
      const tg = studio.viewer?.targetGizmo; if (!tg) return null;
      return { visible: tg.visible, position: [tg.position.x, tg.position.y, tg.position.z] };
    },
    getState: () => clone(studio.state),
    getPartPositions: () => (studio.lastEval?.partOut || []).map(({ id, pd, pp }) => ({ id, positions: Array.from(pd.gp).slice(0, pp.bp.vertexCount * 3) })),
    getLowerBodyVertexIndices: () => {
      const lower = new Set(['mixamorig:Hips', 'mixamorig:LeftUpLeg', 'mixamorig:RightUpLeg', 'mixamorig:LeftLeg', 'mixamorig:RightLeg', 'mixamorig:LeftFoot', 'mixamorig:RightFoot', 'mixamorig:LeftToeBase', 'mixamorig:RightToeBase']);
      const allowed = new Set(studio.rig.joints.map((j, i) => lower.has(j.name) ? i : -1).filter((i) => i >= 0));
      const wd = studio.weights; const out = []; let off = 0;
      for (let vi = 0; vi < wd.meta.vertex_count; vi++) {
        const cnt = wd.counts[vi]; let allLower = cnt > 0;
        for (let k = 0; k < cnt; k++) if (!allowed.has(wd.jointIndices[off + k])) { allLower = false; break; }
        off += cnt; if (allLower) out.push(vi);
      }
      return out;
    },
    getCacheFootComparison: (timeS, configA, configB) => {
      const a = solveLocal(timeS, configA), b = solveLocal(timeS, configB);
      const names = ['las_motion_root', 'mixamorig:Hips', 'mixamorig:LeftUpLeg', 'mixamorig:RightUpLeg', 'mixamorig:LeftLeg', 'mixamorig:RightLeg', 'mixamorig:LeftFoot', 'mixamorig:RightFoot', 'mixamorig:LeftToeBase', 'mixamorig:RightToeBase'];
      const idxs = names.map((n) => studio.payload.joints.indexOf(n));
      let jointMax = 0;
      for (const i of idxs) for (let k = 0; k < 3; k++) jointMax = Math.max(jointMax, Math.abs(a.jointHeads[i][k] - b.jointHeads[i][k]));
      const lower = new Set(['mixamorig:Hips', 'mixamorig:LeftUpLeg', 'mixamorig:RightUpLeg', 'mixamorig:LeftLeg', 'mixamorig:RightLeg', 'mixamorig:LeftFoot', 'mixamorig:RightFoot', 'mixamorig:LeftToeBase', 'mixamorig:RightToeBase']);
      const allowed = new Set(studio.rig.joints.map((j, i) => lower.has(j.name) ? i : -1).filter((i) => i >= 0));
      const wd = studio.weights; let skinMax = 0, off = 0, checked = 0;
      for (let vi = 0; vi < wd.meta.vertex_count; vi++) {
        const cnt = wd.counts[vi]; let allLower = cnt > 0;
        for (let k = 0; k < cnt; k++) if (!allowed.has(wd.jointIndices[off + k])) { allLower = false; break; }
        off += cnt;
        if (allLower) { checked++; for (let k = 0; k < 3; k++) skinMax = Math.max(skinMax, Math.abs(a.positions[vi * 3 + k] - b.positions[vi * 3 + k])); }
      }
      return { jointMax, skinMax, checked, locomotionA: a.locomotionTime, locomotionB: b.locomotionTime };
    },
    getShieldProxyTransform: () => {
      const sh = studio.viewer?.shield; if (!sh) return null;
      sh.updateMatrixWorld(true);
      const p = new THREE.Vector3().setFromMatrixPosition(sh.matrixWorld);
      const q = new THREE.Quaternion(); sh.getWorldQuaternion(q);
      return { visible: sh.visible, position: [p.x, p.y, p.z], quaternion: [q.x, q.y, q.z, q.w] };
    },
    getAuthoringState: () => ({
      active: studio.authoringActive, clipId: studio.authoringDraft?.clip_id || null,
      frame: currentAuthoringFrame(), maxFrame: authoredDraftMaxFrame(), fps: studio.authoringDraft?.fps || 30,
      keyframeCount: studio.authoringDraft?.keyframes?.length || 0,
      keyframe: studio.authoringDraft ? clone(keyframeAtFrame(currentAuthoringFrame(), studio.authoringDraft, false)) : null,
      historyDepth: studio.authoringHistory.length, redoDepth: studio.authoringRedo.length,
      status: studio.authoringStatus, lastAction: studio.authoringLastAction,
      draft: clone(studio.authoringDraft),
    }),
    getAuthoringClips: () => clone(studio.authoredClips || {}),
    getAttackDefinitions: () => clone(studio.attackDefinitions || {}),
    getAttackState: () => {
      const def = studio.attackDraft;
      const ev = def ? evaluateAttackAt(def, currentAttackTime(), { canceled: !!studio.attackCanceled }) : null;
      return {
        active: studio.attackActive, attackId: studio.attackId,
        attackTime: currentAttackTime(), totalDuration: def ? def.markers[def.markers.length - 1].attack_time_s : 0,
        playing: studio.playing, status: studio.attackStatus, canceled: clone(studio.attackCanceled),
        interruptedAt: studio.attackInterruptedAt, eventLog: clone(studio.attackEventLog),
        ledger: studio.attackLedger ? { started: studio.attackLedger.started, canceled: studio.attackLedger.canceled, fired: [...studio.attackLedger.fired] } : null,
        evaluation: ev, draft: clone(def), validation: validateAttackDraftCachedJS(def),
      };
    },
    getAttackEvaluation: () => studio.attackDraft ? evaluateAttackAt(studio.attackDraft, currentAttackTime(), { canceled: !!studio.attackCanceled }) : null,
    getAttackEventsAtTime: (def, t) => attackEventsAtTimeJS(def || studio.attackDraft, Number(t)),
    simulateAttackEventLedger: (def, startTime, stepTimes, cancelAtStep = -1) => {
      const ledger = createAttackEventLedgerJS();
      const events = [];
      const d = def || studio.attackDraft;
      let prev = Number(startTime);
      events.push(...ledger.start(d, prev));
      (stepTimes || []).forEach((t, i) => {
        if (i === cancelAtStep) ledger.cancel();
        events.push(...ledger.advance(d, prev, Number(t)));
        prev = Number(t);
      });
      return { events: events.map((e) => ({ id: e.id, attack_time_s: e.attack_time_s })), fired: [...ledger.fired], canceled: ledger.canceled };
    },
    getCollisionState: () => ({
      target: studio.attackDraft ? clone(collisionTarget(studio.attackDraft)) : null,
      accuracy: studio.attackDraft ? collisionAccuracy(studio.attackDraft) : null,
      auto: !!(studio.attackDraft && studio.collisionAuto),
      compareReference: !!studio.collisionCompareReference,
      overlays: clone(studio.collisionOverlays),
      scenarioNote: studio.collisionScenarioNote,
      result: clone(studio.collisionResult),
      overlayCounts: (() => {
        const v = studio.viewer; if (!v) return null;
        return { attackShapes: v.collisionShapesGroup?.children.length || 0, targetShapes: v.collisionTargetGroup?.children.length || 0,
          ghosts: v.collisionGhostGroup?.children.length || 0, paths: v.collisionPathGroup?.children.length || 0,
          contacts: v.collisionContactGroup?.children.length || 0,
          visible: { attackShapes: !!v.collisionShapesGroup?.visible, targetShapes: !!v.collisionTargetGroup?.visible,
            ghosts: !!v.collisionGhostGroup?.visible, paths: !!v.collisionPathGroup?.visible, contacts: !!v.collisionContactGroup?.visible } };
      })(),
    }),
    evaluateAttackCollisionForParity: (def, target, accuracy, options = {}) => evaluateCollisionOfflineJS(def || studio.attackDraft, target || collisionTarget(studio.attackDraft), accuracy || collisionAccuracy(studio.attackDraft), options),
    runCollisionSweep: (options = {}) => runCollisionSweep(options),
    runCollisionSweepLocal: (options = {}) => runCollisionSweepLocal(options),
    applyCollisionScenario: (name) => applyCollisionScenario(name),
    addCollisionShape: (kind) => addCollisionShape(kind),
    deleteCollisionShape: (id) => deleteCollisionShape(id),
    addCollisionShapeWindow: (id) => addCollisionShapeWindow(id),
    deleteCollisionShapeWindow: (id, wid) => deleteCollisionShapeWindow(id, wid),
    setCollisionAuto: (on) => { studio.collisionAuto = !!on; syncCollisionUi(); if (studio.collisionAuto) scheduleCollisionEvaluation(); return studio.collisionAuto; },
    setCollisionCompareReference: (on) => { studio.collisionCompareReference = !!on; syncCollisionUi(); return studio.collisionCompareReference; },
    setCollisionOverlay: (key, on) => { if (key in studio.collisionOverlays) studio.collisionOverlays[key] = !!on; syncCollisionUi(); studio.overlayDirty = true; studio.sceneDirty = true; requestStudioFrame(); return clone(studio.collisionOverlays); },
    setCollisionAccuracy: (patch) => {
      const def = studio.attackDraft; if (!def) return null;
      def.sweep_interface = def.sweep_interface || {};
      if (patch.sample_spacing_m != null) def.sweep_interface.sample_spacing_m = Math.max(0.001, Number(patch.sample_spacing_m));
      if (patch.max_rotation_per_step_deg != null) def.sweep_interface.max_rotation_per_step_deg = Math.max(0.01, Number(patch.max_rotation_per_step_deg));
      if (patch.max_substeps != null) def.sweep_interface.max_substeps = Math.max(1, Math.round(Number(patch.max_substeps)));
      collisionAfterChange('Edited sweep accuracy');
      return collisionAccuracy(def);
    },
    setTargetMannequin: (patch) => {
      const def = studio.attackDraft; if (!def) return null;
      const t = collisionTarget(def);
      if (patch.position_m) t.position_m = patch.position_m.map(Number);
      if (patch.velocity_m_s) t.velocity_m_s = patch.velocity_m_s.map(Number);
      if (patch.yaw_deg != null) t.yaw_deg = Number(patch.yaw_deg);
      if (patch.height_scale != null) t.height_scale = clamp(Number(patch.height_scale), 0.25, 3);
      if (patch.width_scale != null) t.width_scale = clamp(Number(patch.width_scale), 0.25, 3);
      if (patch.crouch != null) t.crouch = clamp(Number(patch.crouch), 0, 1);
      if ('shield_blocking' in patch) t.shield_blocking = !!patch.shield_blocking;
      collisionAfterChange('Edited target mannequin');
      return clone(t);
    },
    getAttackDraft: () => clone(studio.attackDraft),
    setAttackDraft: (def) => { loadAttackDefinitionDraft(def); return clone(studio.attackDraft); },
    setAttackLocomotionPolicy: (policy) => { const def = studio.attackDraft; if (!def) return null; if (!['full_body_override', 'upper_body_with_locomotion'].includes(policy)) throw new Error('invalid locomotion_policy'); def.locomotion_policy = policy; invalidateAttackDraftCache(); return policy; },
    setAttackRootMotionPolicy: (policy) => { const def = studio.attackDraft; if (!def) return null; if (!['preserve_source', 'in_place'].includes(policy)) throw new Error('invalid root_motion_policy'); def.root_motion_policy = policy; invalidateAttackDraftCache(); return policy; },
    validateAttackDefinition: (def) => validateAttackDefinitionJS(def || studio.attackDraft, studio.payload),
    evaluateAttackAt: (timeS) => studio.attackDraft ? evaluateAttackAt(studio.attackDraft, Number(timeS)) : null,
    evaluateAttackDefinitionAt: (def, timeS) => evaluateAttackAt(def, Number(timeS)),
    getAttackEventsBetween: (fromS, toS) => studio.attackDraft ? attackEventsBetweenJS(studio.attackDraft, Number(fromS), Number(toS)) : [],
    selectAttackDefinition: (id) => selectAttackDefinition(id),
    enterAttackPreview: (id = null) => enterAttackPreview(id),
    exitAttackPreview: () => exitAttackPreview(),
    setAttackTime: (t) => setAttackTime(t, true),
    stepAttackFrame: (delta) => stepAttackFrame(delta),
    playAttack: () => playAttack(),
    pauseAttack: () => pauseAttack(),
    cancelAttack: () => cancelAttack(),
    setAttackDurations: (w, st, rec = 0) => {
      if (!studio.attackDraft) return false;
      const ok = applyAttackTimingDurations(studio.attackDraft, w, st, rec);
      if (ok) attackAfterChange(`Retimed durations: windup ${Number(w).toFixed(3)} + strike ${Number(st).toFixed(3)}${attackTimingDurations(studio.attackDraft).hasRecovery ? ' + recovery ' + Number(rec).toFixed(3) : ''} s`);
      return ok;
    },
    addAttackRecoveryPhase: () => addAttackRecoveryPhase(),
    addAttackMarkerAtPlayhead: () => addAttackMarkerAtPlayhead(),
    addAttackWindow: (group) => addAttackWindow(group),
    addAttackEvent: (kind) => addAttackEvent(kind),
    deleteAttackItem: (group, id) => deleteAttackItem(group, id),
    updateAttackField: (group, id, field, value) => { attackInputChange(group, id, field, value); return clone(studio.attackDraft); },
    saveAttackDefinition: () => saveAttackDefinition(),
    reloadAttackDefinition: () => reloadAttackDefinition(),
    resetAttackExample: () => resetAttackExample(),
    enterAuthoringPreview: (clipId = null) => enterAuthoringPreview(clipId || studio.authoredClipId),
    exitAuthoringPreview: () => exitAuthoringPreview(),
    selectAuthoringClip: (clipId) => selectAuthoringClip(clipId),
    setAuthoringFrame: (frame) => setAuthoringFrame(frame, true),
    stepAuthoringFrame: (delta) => setAuthoringFrame(currentAuthoringFrame() + Number(delta || 0), true),
    selectAuthoringKeyframe: (frame) => selectAuthoringKeyframe(Number(frame)),
    insertAuthoringKeyframe: () => insertAuthoringKeyframe(),
    replaceAuthoringKeyframe: () => replaceAuthoringKeyframe(),
    duplicateAuthoringKeyframe: () => duplicateAuthoringKeyframe(),
    deleteAuthoringKeyframe: () => deleteAuthoringKeyframe(),
    setAuthoringKeyframeField: (field, value) => updateCurrentKeyframeField(field, value),
    setAuthoringRegion: (region) => selectAuthoringRegion(region),
    setAuthoringLocalRotation: (euler) => { applyAuthoringLocalRotation(euler); return clone(keyframeAtFrame(currentAuthoringFrame(), studio.authoringDraft, false)); },
    setAuthoringTargetName: (name) => { studio.authoringTargetName = name; syncAuthoringUi(); return studio.authoringTargetName; },
    applyAuthoringTarget: (patch) => { applyAuthoringTargetField(patch); return clone(authoringTargetKey(true, false)); },
    setAuthoringContact: (patch) => { applyAuthoringContactField(patch); return clone(keyframeAtFrame(currentAuthoringFrame(), studio.authoringDraft, false)?.contacts); },
    anchorAuthoringToe: (side) => { captureAuthoringToeAnchor(side); return true; },
    undoAuthoring: () => undoAuthoring(),
    redoAuthoring: () => redoAuthoring(),
    saveAuthoringClip: () => saveAuthoringClip(),
    reloadAuthoringClip: () => reloadAuthoringClip(),
    getEquipmentConfig: () => clone(currentEquipment()),
    setEquipment: (patch) => {
      setEquipmentField((eq) => {
        if (patch.sword_grip) eq.sword_grip = Object.assign({}, eq.sword_grip, clone(patch.sword_grip));
        if (patch.shield_grip) eq.shield_grip = Object.assign({}, eq.shield_grip, clone(patch.shield_grip));
        if ('shield_facing_target' in patch) eq.shield_facing_target = patch.shield_facing_target ? patch.shield_facing_target.slice() : null;
        if ('block_rotation_target' in patch) eq.block_rotation_target = patch.block_rotation_target ? patch.block_rotation_target.slice() : null;
        if ('show_sword' in patch) eq.show_sword = !!patch.show_sword;
        if ('show_shield' in patch) eq.show_shield = !!patch.show_shield;
      }, 'Edited equipment config');
      return clone(currentEquipment());
    },
    getContactCorrectionConfig: () => clone(studio.contactCorrection),
    setContactCorrection: (patch) => {
      studio.contactCorrection = Object.assign({}, studio.contactCorrection, clone(patch));
      syncContactUi(); evaluateAndRender(true); return clone(studio.contactCorrection);
    },
    addContactMarker: () => addContactMarkerAtPlayhead(),
    removeContactMarker: (id) => removeContactMarker(id),
    getSwordProxyTransform: () => {
      const sw = studio.viewer?.sword; if (!sw) return null;
      sw.updateMatrixWorld(true);
      const p = new THREE.Vector3().setFromMatrixPosition(sw.matrixWorld);
      const q = new THREE.Quaternion(); sw.getWorldQuaternion(q);
      return { visible: sw.visible, position: [p.x, p.y, p.z], quaternion: [q.x, q.y, q.z, q.w] };
    },
    getWristTargetGizmoTransform: () => {
      const tg = studio.viewer?.wristGizmo; if (!tg) return null;
      return { visible: tg.visible, position: [tg.position.x, tg.position.y, tg.position.z] };
    },
    getJointMarkerTransform: () => {
      const tg = studio.viewer?.jointMarker; if (!tg) return null;
      return { visible: tg.visible, position: [tg.position.x, tg.position.y, tg.position.z] };
    },
    getParityExtras: () => ({
      authored_clips: clone(studio.authoredClips || {}),
      contact_correction: clone(studio.authoringActive && studio.authoringDraft ? studio.authoringDraft.contact_correction : studio.contactCorrection),
      equipment: clone(studio.equipment || defaultEquipmentConfig()),
      equipment_override: clone(studio.equipment || defaultEquipmentConfig()),
      attack: studio.attackDraft ? clone(studio.attackDraft) : null,
      actor_facing: clone(studio.actorFacing || defaultActorFacingJS()),
    }),
    getActorFacingConfig: () => clone(studio.actorFacing || defaultActorFacingJS()),
    setActorFacing: (patch) => {
      if (!studio.actorFacing) studio.actorFacing = defaultActorFacingJS();
      Object.assign(studio.actorFacing, clone(patch));
      if (patch && 'body_facing_target' in patch) studio.actorFacing.body_facing_target = patch.body_facing_target == null ? null : patch.body_facing_target.slice();
      syncActorFacingUi(); evaluateAndRender(true); syncInteractiveUi();
      return clone(studio.actorFacing);
    },
    getActorFacingIndicators: () => {
      const v = studio.viewer; if (!v) return null;
      const dirOf = (arrow) => {
        if (!arrow) return null;
        arrow.updateMatrixWorld(true);
        const v = new THREE.Vector3(0, 1, 0).applyQuaternion(new THREE.Quaternion().setFromRotationMatrix(arrow.matrixWorld));
        return [v.x, v.y, v.z];
      };
      const posOf = (obj) => obj ? [obj.position.x, obj.position.y, obj.position.z] : null;
      const arr = v.gazeRayGeo?.attributes?.position?.array;
      const label = (id) => { const el = $(id); return el ? { hidden: !!el.hidden, text: el.textContent || '' } : null; };
      return {
        actorFacingVisible: !!v.actorFacingArrow?.visible,
        actorFacingPosition: posOf(v.actorFacingArrow), actorFacingDirection: dirOf(v.actorFacingArrow),
        movementVisible: !!v.movementArrow?.visible,
        movementPosition: posOf(v.movementArrow), movementDirection: dirOf(v.movementArrow),
        gazeRayVisible: !!v.gazeRay?.visible,
        gazeRayStart: arr ? [arr[0], arr[1], arr[2]] : null,
        gazeRayEnd: arr ? [arr[3], arr[4], arr[5]] : null,
        labels: {
          actorFacing: label('gizmo-label-actor-facing'),
          movement: label('gizmo-label-movement'),
          gazeDirection: label('gizmo-label-gaze-direction'),
        },
      };
    },
    getSharedTarget: () => clone(studio.sharedTarget),
    setSharedTarget: (target, enabled = null) => {
      if (enabled != null && studio.actorFacing) studio.actorFacing.shared_target = !!enabled;
      propagateSharedTargetJS(target); syncActorFacingUi(); syncAttentionUi(); syncShieldUi(); syncIkUi();
      evaluateAndRender(true); syncInteractiveUi();
      return { shared_target: studio.actorFacing?.shared_target, target: clone(studio.sharedTarget) };
    },
    getSelectedJoint: () => studio.selectedJoint,
    getJointScreenPosition: (name) => {
      const idx = studio.payload?.joints?.indexOf(name); const r = studio.lastEval; const v = studio.viewer;
      if (idx == null || idx < 0 || !r || !v) return null;
      const hp = r.jointHeads[idx]; const vp = viewerPos(hp[0], hp[1], hp[2]);
      const p = new THREE.Vector3(vp[0], vp[1], vp[2]).project(v.camera);
      const rect = v.renderer.domElement.getBoundingClientRect();
      return [rect.left + (p.x * 0.5 + 0.5) * rect.width, rect.top + (-p.y * 0.5 + 0.5) * rect.height];
    },
    getGizmoScreenPosition: (name) => {
      const v = studio.viewer; if (!v) return null;
      const tg = name === 'attention' ? v.targetGizmo : (name === 'wrist' ? v.wristGizmo : v.shieldTargetGizmo);
      if (!tg || !tg.visible) return null;
      const p = tg.position.clone().project(v.camera);
      const rect = v.renderer.domElement.getBoundingClientRect();
      return [rect.left + (p.x * 0.5 + 0.5) * rect.width, rect.top + (-p.y * 0.5 + 0.5) * rect.height];
    },
    getRenderDiagnostics: () => {
      const v = studio.viewer; const r = v?.renderer; const gl = r?.getContext?.();
      const info = r?.info;
      const size = new THREE.Vector2(); const buf = new THREE.Vector2();
      if (r) { r.getSize(size); r.getDrawingBufferSize(buf); }
      let webglRenderer = null, contextLost = null, maxTex = null, samples = null;
      if (gl) {
        try {
          const ext = gl.getExtension('WEBGL_debug_renderer_info');
          webglRenderer = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
          contextLost = gl.isContextLost();
          maxTex = gl.getParameter(gl.MAX_TEXTURE_SIZE);
          samples = gl.getParameter(gl.SAMPLES);
        } catch (_) {}
      }
      return {
        disposed: !!studio.disposed, disposeReason: studio.disposeReason, rafPending: !!studio.rafPending,
        pixelRatio: r?.getPixelRatio?.() ?? null, size: r ? [size.x, size.y] : null, drawingBuffer: r ? [buf.x, buf.y] : null,
        canvasClient: v?.renderer?.domElement ? [v.renderer.domElement.clientWidth, v.renderer.domElement.clientHeight] : null,
        canvasAttr: v?.renderer?.domElement ? [v.renderer.domElement.width, v.renderer.domElement.height] : null,
        devicePixelRatio: window.devicePixelRatio,
        webglRenderer, contextLost, maxTex, samples,
        shadowMapEnabled: r?.shadowMap?.enabled ?? null, shadowMapType: r?.shadowMap?.type ?? null,
        keyLightCastShadow: v?.keyLight?.castShadow ?? null,
        sceneChildren: v?.scene?.children?.length ?? 0,
        geometries: info?.memory?.geometries ?? null, textures: info?.memory?.textures ?? null,
        programs: info?.programs?.length ?? null,
        render: info ? { calls: info.render.calls, triangles: info.render.triangles, points: info.render.points, lines: info.render.lines } : null,
        partMeshes: v?.partMeshes?.size ?? 0, collisionOverlayObjects: v?.collisionOverlayObjects?.size ?? 0,
        profile: { rafTicks: studio.profile.rafTicks, evaluatedPoses: studio.profile.evaluatedPoses, renderedFrames: studio.profile.renderedFrames, rafHz: studio.profile.rafHz, poseHz: studio.profile.poseHz, fps: studio.profile.fps },
      };
    },
    setShadowsEnabledForDiagnostics: (on) => {
      const v = studio.viewer; if (!v || !v.renderer) return false;
      const enabled = !!on;
      v.renderer.shadowMap.enabled = enabled;
      if (v.keyLight) v.keyLight.castShadow = enabled;
      v.scene.traverse((obj) => {
        if (!obj.material) return;
        const mats = Array.isArray(obj.material) ? obj.material : [obj.material];
        for (const m of mats) if (m) m.needsUpdate = true;
      });
      v.scene.traverse((obj) => { if (obj.isLight && obj.shadow) obj.castShadow = enabled && obj === v.keyLight; });
      studio.sceneDirty = true; requestStudioFrame();
      return { enabled, shadowMapEnabled: v.renderer.shadowMap.enabled, keyLightCastShadow: v.keyLight?.castShadow ?? null };
    },
    dispose: () => { disposeStudio('manual'); return { disposed: !!studio.disposed, reason: studio.disposeReason }; },
    enterInteractivePreview: () => enterInteractivePreview(),
    exitInteractivePreview: () => exitInteractivePreview(),
    triggerInteractiveAttack: () => triggerInteractiveAttack(),
    cancelInteractiveAttack: (reason = 'cancel') => interactiveCancelAttack(reason),
    triggerInteractiveShield: () => triggerInteractiveShield(),
    setInteractiveTargetField: (field, value) => setInteractiveTargetField(field, value),
    setInteractiveMouseTarget: (mode) => { if (studio.interactive) { studio.interactive.mouseTarget = mode; syncInteractiveUi(); } return studio.interactive?.mouseTarget || null; },
    getInteractiveState: () => {
      const it = studio.interactive || {};
      const live = interactiveLiveContactJS(studio.lastEval);
      return {
        active: !!it.active, keys: [...(it.keys || [])], mouseTarget: it.mouseTarget || 'gaze',
        attack: it.attack ? {
          active: !!it.attack.active, completed: !!it.attack.completed, recovered: !!it.attack.recovered,
          attack_id: it.attack.def?.attack_id || null, policy: it.attack.def?.locomotion_policy || 'full_body_override', startTime: it.attack.startTime,
          attack_time_s: interactiveCurrentAttackTime(), total_duration_s: it.attack.def?.markers?.[it.attack.def.markers.length - 1]?.attack_time_s || 0,
          canceled: clone(it.attack.canceled), interruptedAt: it.attack.interruptedAt, eventLog: clone(it.attack.eventLog || []),
          ledger: it.attack.ledger ? { started: it.attack.ledger.started, canceled: it.attack.ledger.canceled, fired: [...it.attack.ledger.fired] } : null,
          lastRejected: clone(it.attack.lastRejected || null), claims_released: !!it.attack.claims_released,
        } : null,
        shield: it.shield ? { active: !!it.shield.active, startTime: it.shield.startTime, duration_s: it.shield.duration_s, completed: !!it.shield.completed } : null,
        liveContact: live,
        timeline: { time: interactiveWrappedTime(), duration_s: studio.timeline.duration_s, looped: studio.loop, playing: studio.playing },
        directional: clone(studio.config.directional),
        attention: clone(studio.attention), shieldTarget: clone(studio.shieldTarget), ikContact: clone(studio.ikContact),
        target: studio.attackDraft ? clone(collisionTarget(studio.attackDraft)) : null,
        evaluationAttack: studio.lastEval?.attack ? {
          attack_time_s: studio.lastEval.attack.attack_time_s, segment_role: studio.lastEval.attack.segment_role,
          in_windup: studio.lastEval.attack.in_windup, in_strike: studio.lastEval.attack.in_strike, in_recovery: studio.lastEval.attack.in_recovery,
          can_cancel: studio.lastEval.attack.can_cancel, collision_eligible: studio.lastEval.attack.collision_eligible,
        } : null,
        activeLayers: studio.lastEval?.activeLayers || [],
        claims: studio.lastEval?.claims || [],
        locomotionTime: studio.lastEval?.locomotionTime ?? null,
      };
    },
    exportCombatAuthoring: (mode = 'bundle', options = {}) => exportCombatAuthoring(mode, options),
    solveCollisionCoreForParity: (spec, targetCfg, accuracy, options = {}, canceled = false, uniformTimeStepS = null, sampler = null) => {
      const fn = typeof sampler === 'function' ? sampler : (t) => sampler;
      const a = { sample_spacing_m: Number(accuracy.sample_spacing_m), max_rotation_per_step_deg: Number(accuracy.max_rotation_per_step_deg), max_substeps: Number(accuracy.max_substeps), max_time_step_s: Number(accuracy.max_time_step_s ?? 0.05) };
      const opts = { instanceId: options.instanceId || 'parity', alreadyHitKeys: options.alreadyHitKeys || [], renderFps: options.renderFps ?? null };
      const primary = solveCollisionCoreJS(spec, targetCfg, fn, a, opts, canceled, uniformTimeStepS);
      if (options.compareReference && !canceled) {
        const refAcc = denseReferenceAccuracyJS(a);
        const reference = solveCollisionCoreJS(spec, targetCfg, fn, refAcc, { ...opts, alreadyHitKeys: [] }, false, refAcc.max_time_step_s);
        const presence = primary.contacts.length === reference.contacts.length;
        let outcomeMatch = presence, maxTimeDelta = 0, maxPosDelta = 0;
        if (presence) {
          const cmp = (x, y) => {
            if (x.shape_id !== y.shape_id) return x.shape_id < y.shape_id ? -1 : 1;
            if (x.target_shape_id !== y.target_shape_id) return x.target_shape_id < y.target_shape_id ? -1 : 1;
            return x.outcome < y.outcome ? -1 : x.outcome > y.outcome ? 1 : 0;
          };
          const pc = primary.contacts.slice().sort(cmp), rc = reference.contacts.slice().sort(cmp);
          for (let i = 0; i < pc.length; i++) {
            if (pc[i].shape_id !== rc[i].shape_id || pc[i].target_shape_id !== rc[i].target_shape_id || pc[i].outcome !== rc[i].outcome) outcomeMatch = false;
            maxTimeDelta = Math.max(maxTimeDelta, Math.abs(pc[i].attack_time_s - rc[i].attack_time_s));
            for (let k = 0; k < 3; k++) maxPosDelta = Math.max(maxPosDelta, Math.abs(pc[i].position[k] - rc[i].position[k]));
          }
        }
        primary.reference = { accuracy: refAcc, contacts: reference.contacts.length, samples_evaluated: reference.samples_evaluated, queries: reference.queries, subdivision_budget_exhausted: reference.subdivision_budget_exhausted, solve_ms: reference.solve_ms, contact_presence_match: presence, outcome_match: outcomeMatch, max_contact_time_delta_s: maxTimeDelta, max_contact_position_delta_m: maxPosDelta, agreement: presence && outcomeMatch && maxTimeDelta <= 0.02 && maxPosDelta <= 0.02 && !primary.subdivision_budget_exhausted && !primary.incomplete && !reference.subdivision_budget_exhausted && !reference.incomplete };
      }
      return primary;
    },
    getPerfCounters: () => ({
      ...studio.perfCounters,
      lastSolveMs: studio._lastSolveMs, lastUploadMs: studio._lastUploadMs,
      lastUiMs: studio._lastUiMs, lastEvalMs: studio._lastEvalMs,
      rafPending: !!studio.rafPending, disposed: !!studio.disposed,
      profileRafTicks: studio.profile.rafTicks, profileEvaluatedPoses: studio.profile.evaluatedPoses, profileRenderedFrames: studio.profile.renderedFrames,
      collisionBusy: !!studio.collisionBusy,
      collisionRequestRevision: studio.collisionRequestRevision || 0,
      attackDraftRevision: studio._attackDraftRevision || 0,
      sourceContentVersion: studio._sourceContentVersion || 0,
      validationCacheHit: !!(studio._attackValidationCache),
    }),
    resetPerfCounters: () => {
      for (const k of Object.keys(studio.perfCounters)) studio.perfCounters[k] = 0;
      studio._frameTiming = [];
      studio.profile.rafTicks = 0; studio.profile.evaluatedPoses = 0; studio.profile.renderedFrames = 0;
      studio.profile.windowRaf = 0; studio.profile.windowEval = 0; studio.profile.windowRender = 0;
      studio.profile.rafHz = 0; studio.profile.poseHz = 0; studio.profile.fps = 0;
      studio.profile.windowStart = performance.now();
      return true;
    },
    setFrameTimingEnabled: (on) => { studio._frameTimingEnabled = !!on; if (!studio._frameTimingEnabled) studio._frameTiming = []; return studio._frameTimingEnabled; },
    getFrameTimingStats: () => {
      const arr = studio._frameTiming || [];
      const summarize = (key) => {
        const vals = arr.map((r) => r[key]).filter((v) => Number.isFinite(v)).sort((a, b) => a - b);
        if (!vals.length) return null;
        const pct = (p) => vals[Math.min(vals.length - 1, Math.floor((vals.length - 1) * p))];
        return { p50: pct(0.5), p95: pct(0.95), p99: pct(0.99), max: vals[vals.length - 1], mean: vals.reduce((a, b) => a + b, 0) / vals.length };
      };
      return {
        samples: arr.length,
        evaluated_frames: arr.filter((r) => r.evaluated).length,
        rendered_frames: arr.filter((r) => r.rendered).length,
        total_ms: summarize('total_ms'), eval_ms: summarize('eval_ms'), solve_ms: summarize('solve_ms'),
        upload_ms: summarize('upload_ms'), ui_ms: summarize('ui_ms'), overlay_ms: summarize('overlay_ms'),
        render_ms: summarize('render_ms'),
      };
    },
    invalidateSourceContentCache: () => { invalidateSourceContentCache(); return studio._sourceContentVersion; },
    getError: () => studio.lastError,
  };

  init().catch((err) => {
    console.error(err);
    const host = $('studio-webgl-error'); if (host) { host.hidden = false; host.textContent = `Animation Studio failed to load: ${err.message}`; }
    toast(`Animation Studio failed: ${err.message}`, true);
  });
})();
