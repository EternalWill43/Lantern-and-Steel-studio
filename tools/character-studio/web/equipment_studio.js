/* Equipment Studio — interactive character equipment authoring viewer.
 * Full-body orbit/zoom/pan, individual recipe editing/regeneration,
 * per-piece equip/hide/remove/material/dye controls, clip playback,
 * diagnostics overlays, assembly save/load, derived GLB and authoring bundle.
 */
(() => {
  'use strict';
  const $ = (id) => document.getElementById(id);
  const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

  const state = {
    payload: null,
    renderer: null,
    scene: null,
    camera: null,
    contentRoot: null,
    overlayGroup: null,
    bones: [],
    skeleton: null,
    boneByName: new Map(),
    bodyMesh: null,
    materialDefs: {},
    materials: new Map(),
    slotGroups: new Map(),
    slotMaterials: new Map(),
    pieces: new Map(),
    pieceOrder: [],
    selectedSlot: null,
    bodyMask: false,
    maskedTriangles: new Set(),
    bodyGeomBase: null,
    clips: [],
    clipTracks: new Map(),
    clipList: null,
    armsKey: '',
    clip: null,
    time: 0,
    playing: true,
    speed: 1,
    loop: true,
    clay: false,
    wire: false,
    autoOrbit: false,
    overlays: { bones: false, pivots: false, attachments: false, clipping: false },
    cam: { yaw: 0.55, pitch: 0.1, dist: 3.95, target: new THREE.Vector3(-0.05, 0.9, 0) },
    closeup: 'full',
    drag: null,
    lastTs: 0,
    lastValidation: null,
  };

  function toast(message, isError = false) {
    const el = $('studio-toast');
    if (!el) return;
    el.textContent = message;
    el.hidden = false;
    el.classList.toggle('error', !!isError);
    clearTimeout(toast._t);
    toast._t = setTimeout(() => { el.hidden = true; }, 3200);
  }

  async function fetchJson(url, options) {
    const res = await fetch(url, options);
    const text = await res.text();
    let data = null;
    try { data = text ? JSON.parse(text) : null; } catch (_) { data = null; }
    if (!res.ok) {
      const msg = data?.error?.message || data?.error || text || `${url} HTTP ${res.status}`;
      const err = new Error(typeof msg === 'string' ? msg : JSON.stringify(msg));
      err.status = res.status;
      err.data = data;
      throw err;
    }
    return data;
  }
  function postJson(url, obj) {
    return fetchJson(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(obj),
    });
  }
  function postText(url, text) {
    return fetchJson(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: text,
    });
  }

  function linearToSrgb(v) {
    const c = clamp(Number(v) || 0, 0, 1);
    return c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;
  }
  function srgbToLinear(v) {
    const c = clamp(Number(v) || 0, 0, 1);
    return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  }
  function rgbToHex(rgb) {
    return '#' + rgb.map((v) => Math.round(linearToSrgb(v) * 255).toString(16).padStart(2, '0')).join('');
  }
  function hexToLinearRgb(hex) {
    const s = String(hex || '').replace('#', '');
    if (s.length !== 6) return [0.5, 0.5, 0.5];
    return [0, 2, 4].map((i) => srgbToLinear(parseInt(s.slice(i, i + 2), 16) / 255));
  }
  function fmt3(v) { return (Math.round(v * 1000) / 1000).toFixed(3); }
  function esc(s) {
    return String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }

  // ---------------------------------------------------------------------
  // Three.js viewer setup
  // ---------------------------------------------------------------------
  function setupViewer() {
    if (typeof THREE === 'undefined') return false;
    try {
      const host = $('es-viewport');
      const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
      renderer.setClearColor(new THREE.Color(0x0b0f14), 1);
      if ('outputColorSpace' in renderer && THREE.SRGBColorSpace) renderer.outputColorSpace = THREE.SRGBColorSpace;
      if ('toneMapping' in renderer && THREE.ACESFilmicToneMapping) {
        renderer.toneMapping = THREE.ACESFilmicToneMapping;
        renderer.toneMappingExposure = 1.18;
      }
      host.appendChild(renderer.domElement);
      const scene = new THREE.Scene();
      const camera = new THREE.PerspectiveCamera(32, 1, 0.01, 100);
      scene.add(new THREE.HemisphereLight(0xcfe0f5, 0x252b35, 1.25));
      const key = new THREE.DirectionalLight(0xfff2df, 2.6); key.position.set(2.5, 4.0, 3.5); scene.add(key);
      const fill = new THREE.DirectionalLight(0x9fbdf0, 1.3); fill.position.set(-3.0, 1.6, 2.5); scene.add(fill);
      const rim = new THREE.DirectionalLight(0xffffff, 1.1); rim.position.set(0.5, 2.2, -3.0); scene.add(rim);
      try {
        const ec = document.createElement('canvas'); ec.width = 128; ec.height = 64;
        const x = ec.getContext('2d');
        const g = x.createLinearGradient(0, 0, 0, 64);
        g.addColorStop(0, '#eef4fc'); g.addColorStop(0.42, '#9fb0c6'); g.addColorStop(0.56, '#566475'); g.addColorStop(1, '#1a2029');
        x.fillStyle = g; x.fillRect(0, 0, 128, 64);
        x.fillStyle = '#ffffff'; x.beginPath(); x.arc(34, 18, 10, 0, Math.PI * 2); x.fill();
        const env = new THREE.CanvasTexture(ec);
        env.mapping = THREE.EquirectangularReflectionMapping;
        if (THREE.SRGBColorSpace) env.colorSpace = THREE.SRGBColorSpace;
        if (THREE.PMREMGenerator) {
          const pm = new THREE.PMREMGenerator(renderer);
          scene.environment = pm.fromEquirectangular(env).texture;
          pm.dispose();
        } else {
          scene.environment = env;
        }
      } catch (_) { /* lights remain sufficient */ }
      const grid = new THREE.GridHelper(4.0, 20, 0x3b4656, 0x222a35);
      grid.position.y = 0.0;
      grid.material.transparent = true; grid.material.opacity = 0.55;
      scene.add(grid);
      const contentRoot = new THREE.Group();
      scene.add(contentRoot);
      state.renderer = renderer;
      state.scene = scene;
      state.camera = camera;
      state.contentRoot = contentRoot;
      state.overlayGroup = new THREE.Group();
      contentRoot.add(state.overlayGroup);
      bindPointer(renderer.domElement);
      window.addEventListener('resize', resizeViewer);
      resizeViewer();
      return true;
    } catch (err) {
      $('es-webgl-error').hidden = false;
      $('es-webgl-error').textContent = `WebGL/Three.js viewer failed: ${err.message || err}`;
      return false;
    }
  }

  function resizeViewer() {
    if (!state.renderer) return;
    const host = $('es-viewport');
    const w = Math.max(320, host.clientWidth);
    const h = Math.max(260, host.clientHeight);
    state.renderer.setSize(w, h, false);
    state.camera.aspect = w / h;
    state.camera.updateProjectionMatrix();
  }

  function bindPointer(dom) {
    dom.addEventListener('pointerdown', (ev) => {
      if (ev.button !== 0 && ev.button !== 2) return;
      const pan = ev.button === 2 || ev.shiftKey;
      state.drag = { x: ev.clientX, y: ev.clientY, yaw: state.cam.yaw, pitch: state.cam.pitch, target: state.cam.target.clone(), pan };
      dom.setPointerCapture?.(ev.pointerId);
      dom.classList.add('dragging');
      ev.preventDefault();
    });
    dom.addEventListener('pointermove', (ev) => {
      if (!state.drag) return;
      const dx = ev.clientX - state.drag.x;
      const dy = ev.clientY - state.drag.y;
      if (state.drag.pan) {
        const s = state.cam.dist * 0.0016;
        const right = new THREE.Vector3(Math.cos(state.cam.yaw), 0, -Math.sin(state.cam.yaw));
        const up = new THREE.Vector3(0, 1, 0);
        state.cam.target.copy(state.drag.target).addScaledVector(right, -dx * s).addScaledVector(up, dy * s);
      } else {
        state.cam.yaw = state.drag.yaw - dx * 0.008;
        state.cam.pitch = clamp(state.drag.pitch + dy * 0.008, -1.35, 1.35);
      }
    });
    const end = () => { if (!state.drag) return; state.drag = null; dom.classList.remove('dragging'); };
    dom.addEventListener('pointerup', end);
    dom.addEventListener('pointercancel', end);
    dom.addEventListener('contextmenu', (ev) => ev.preventDefault());
    dom.addEventListener('wheel', (ev) => {
      ev.preventDefault();
      state.cam.dist = clamp(state.cam.dist * Math.exp(ev.deltaY * 0.001), 0.15, 20);
    }, { passive: false });
  }

  // ---------------------------------------------------------------------
  // Materials
  // ---------------------------------------------------------------------
  function makeTexture(loader, url, colorSpace) {
    if (!url) return null;
    const tex = loader.load(url);
    if (colorSpace && THREE.SRGBColorSpace) tex.colorSpace = colorSpace;
    tex.wrapS = THREE.RepeatWrapping; tex.wrapT = THREE.RepeatWrapping;
    return tex;
  }

  function applyMaterialColor(material, def) {
    if (!material || !def) return;
    if (state.clay) {
      material.color.setRGB(0.62, 0.63, 0.62);
      material.roughness = 0.72;
      material.metalness = 0.0;
      material.map = null; material.normalMap = null; material.roughnessMap = null; material.metalnessMap = null;
    } else {
      const c = def.color || [0.75, 0.75, 0.75];
      material.color.setRGB(c[0], c[1], c[2]);
      const maps = def._maps;
      if (maps) {
        material.map = maps.base;
        material.normalMap = maps.normal;
        if (maps.orm) {
          material.roughnessMap = maps.orm; material.metalnessMap = maps.orm;
          material.roughness = 1.0; material.metalness = 1.0;
        } else {
          material.roughnessMap = null; material.metalnessMap = null;
          material.roughness = def.roughness ?? 0.5;
          material.metalness = def.metallic ?? 0.0;
        }
        if (maps.base) {
          material.map = maps.base;
          // Modern Three multiplies color factor with base map.
        }
      } else {
        material.map = null; material.normalMap = null; material.roughnessMap = null; material.metalnessMap = null;
        material.roughness = def.roughness ?? 0.5;
        material.metalness = def.metallic ?? 0.0;
      }
    }
    material.wireframe = state.wire;
    material.side = def.double_sided === false ? THREE.FrontSide : THREE.DoubleSide;
    material.needsUpdate = true;
  }

  function installMaterialDef(key, def) {
    const loader = state._textureLoader || (state._textureLoader = new THREE.TextureLoader());
    if (!def._maps && (def.base_color_data_url || def.normal_data_url || def.metallic_roughness_data_url)) {
      def._maps = {
        base: makeTexture(loader, def.base_color_data_url, THREE.SRGBColorSpace),
        normal: makeTexture(loader, def.normal_data_url, null),
        orm: makeTexture(loader, def.metallic_roughness_data_url, null),
      };
    }
    state.materialDefs[key] = def;
    let material = state.materials.get(key);
    if (!material) {
      material = new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.6, metalness: 0.0, side: THREE.DoubleSide });
      material.envMapIntensity = 1.45;
      material.userData.equipmentStudioMaterialKey = key;
      state.materials.set(key, material);
    }
    applyMaterialColor(material, def);
    return material;
  }

  function refreshAllMaterials() {
    for (const [key, material] of state.materials.entries()) {
      const def = state.materialDefs[key];
      if (def) applyMaterialColor(material, def);
    }
  }

  // ---------------------------------------------------------------------
  // Scene building
  // ---------------------------------------------------------------------
  function disposeObject(root) {
    if (!root) return;
    root.traverse?.((obj) => {
      if (obj.geometry) obj.geometry.dispose?.();
    });
  }

  function clearContent() {
    if (!state.contentRoot) return;
    disposeObject(state.contentRoot);
    state.scene.remove(state.contentRoot);
    for (const m of state.materials.values()) m.dispose?.();
    state.materials.clear();
    state.materialDefs = {};
    state.slotGroups.clear();
    state.slotMaterials.clear();
    state.bones = [];
    state.boneByName = new Map();
    state.skeleton = null;
    state.bodyMesh = null;
    state.bodyGeomBase = null;
    state.contentRoot = new THREE.Group();
    state.scene.add(state.contentRoot);
    state.overlayGroup = new THREE.Group();
    state.contentRoot.add(state.overlayGroup);
  }

  function buildSkeleton(payload) {
    const joints = payload.skeleton?.joints || [];
    const bones = [];
    for (const j of joints) {
      const bone = new THREE.Bone();
      bone.name = j.name;
      const m = new THREE.Matrix4().fromArray(j.rest_local);
      const p = new THREE.Vector3(), q = new THREE.Quaternion(), s = new THREE.Vector3();
      m.decompose(p, q, s);
      bone.position.copy(p); bone.quaternion.copy(q); bone.scale.copy(s);
      bones.push(bone);
    }
    const root = bones[0];
    for (const j of joints) {
      if (j.parent === null || j.parent === undefined) continue;
      bones[j.parent].add(bones[j.index]);
    }
    const inverses = joints.map((j) => new THREE.Matrix4().fromArray(j.inverse_bind));
    const skeleton = new THREE.Skeleton(bones, inverses);
    skeleton.calculateInverses && bones.forEach((b) => b.updateMatrixWorld(true));
    state.bones = bones;
    state.boneByName = new Map(bones.map((b) => [b.name, b]));
    state.skeleton = skeleton;
    if (root) state.contentRoot.add(root);
    return skeleton;
  }

  function buildGeometry(raw) {
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(raw.positions, 3));
    if (raw.normals) geo.setAttribute('normal', new THREE.Float32BufferAttribute(raw.normals, 3));
    if (raw.uvs) geo.setAttribute('uv', new THREE.Float32BufferAttribute(raw.uvs, 2));
    if (raw.weights) {
      geo.setAttribute('skinIndex', new THREE.Uint16BufferAttribute(raw.weights.joints, 4));
      geo.setAttribute('skinWeight', new THREE.Float32BufferAttribute(raw.weights.weights, 4));
    }
    geo.setIndex(raw.indices);
    return geo;
  }

  function addSkinned(raw, skeleton, materialList, groups) {
    const geo = buildGeometry(raw);
    let mat;
    if (Array.isArray(materialList)) {
      mat = materialList;
      let idx = 0;
      for (const g of (groups || [])) {
        geo.addGroup(g.start, g.count, idx);
        idx += 1;
      }
    } else {
      mat = materialList;
    }
    const mesh = new THREE.SkinnedMesh(geo, mat);
    mesh.frustumCulled = false;
    mesh.bind(skeleton, new THREE.Matrix4());
    mesh.matrixAutoUpdate = false;
    return mesh;
  }

  function buildBodyGeometry(useMask) {
    const body = state.payload.body;
    const baseIndices = body.indices;
    const baseGroups = body.groups || [];
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(body.positions, 3));
    if (body.normals) geo.setAttribute('normal', new THREE.Float32BufferAttribute(body.normals, 3));
    if (body.uvs) geo.setAttribute('uv', new THREE.Float32BufferAttribute(body.uvs, 2));
    if (body.weights) {
      geo.setAttribute('skinIndex', new THREE.Uint16BufferAttribute(body.weights.joints, 4));
      geo.setAttribute('skinWeight', new THREE.Float32BufferAttribute(body.weights.weights, 4));
    }
    if (!useMask || !state.maskedTriangles.size) {
      geo.setIndex(baseIndices);
      let idx = 0;
      for (const g of baseGroups) {
        geo.addGroup(g.start, g.count, idx);
        idx += 1;
      }
      return geo;
    }
    const out = [];
    const newGroups = [];
    let matIdx = 0;
    for (const g of baseGroups) {
      const start = out.length;
      const triStart = Math.floor(g.start / 3);
      const triCount = Math.floor(g.count / 3);
      for (let t = 0; t < triCount; t++) {
        const tri = triStart + t;
        if (state.maskedTriangles.has(tri)) continue;
        const b = tri * 3;
        out.push(baseIndices[b], baseIndices[b + 1], baseIndices[b + 2]);
      }
      const count = out.length - start;
      if (count > 0) {
        geo.addGroup(start, count, matIdx);
        newGroups.push({ start, count, material: g.material });
      }
      matIdx += 1;
    }
    geo.setIndex(out);
    return geo;
  }

  function rebuildBodyMesh() {
    if (!state.bodyMesh || !state.payload) return;
    const old = state.bodyMesh.geometry;
    const geo = buildBodyGeometry(state.bodyMask);
    state.bodyMesh.geometry = geo;
    old?.dispose?.();
  }

  function buildBodyMesh(payload) {
    const defs = payload.body.groups || [];
    const mats = defs.map((g) => state.materials.get(g.material) || new THREE.MeshStandardMaterial({ color: 0x8899aa }));
    state.maskedTriangles = new Set((payload.body_mask?.masked_triangles || []).map(Number));
    const geo = buildBodyGeometry(state.bodyMask);
    const mesh = new THREE.SkinnedMesh(geo, mats);
    mesh.frustumCulled = false;
    mesh.bind(state.skeleton, new THREE.Matrix4());
    mesh.matrixAutoUpdate = false;
    state.contentRoot.add(mesh);
    state.bodyMesh = mesh;
  }

  function removeSlot(slot) {
    const group = state.slotGroups.get(slot);
    if (group) {
      state.contentRoot.remove(group);
      disposeObject(group);
      state.slotGroups.delete(slot);
    }
    for (const key of Array.from(state.materials.keys())) {
      if (key.startsWith(`piece.${slot}:`)) {
        const mat = state.materials.get(key);
        mat?.dispose?.();
        state.materials.delete(key);
        delete state.materialDefs[key];
      }
    }
    state.slotMaterials.delete(slot);
  }

  function applyPieceToScene(piece) {
    const slot = piece.slot;
    removeSlot(slot);
    if (piece.materials) {
      for (const [key, def] of Object.entries(piece.materials)) {
        installMaterialDef(key, def);
      }
    }
    if (!piece.equipped || !piece.meshes || !piece.meshes.length) {
      return;
    }
    const group = new THREE.Group();
    group.name = `piece_slot_${slot}`;
    group.visible = !piece.hidden;
    for (const mesh of piece.meshes) {
      const material = state.materials.get(mesh.material) || new THREE.MeshStandardMaterial({ color: 0xaaaaaa });
      const skinned = addSkinned(mesh, state.skeleton, material, null);
      skinned.userData.slot = slot;
      skinned.userData.meshName = mesh.name;
      skinned.userData.componentId = mesh.component_id;
      group.add(skinned);
    }
    state.contentRoot.add(group);
    state.slotGroups.set(slot, group);
  }

  function updateSlotVisibility(piece) {
    const group = state.slotGroups.get(piece.slot);
    if (!group) {
      if (piece.equipped && piece.meshes?.length) applyPieceToScene(piece);
      return;
    }
    group.visible = !piece.hidden;
  }

  // Decomposed joint tracks of one clip, kept until the arms change.
  function installTrack(clip) {
    const p = () => ({ p: new THREE.Vector3(), q: new THREE.Quaternion(), s: new THREE.Vector3() });
    const m = new THREE.Matrix4();
    const frames = (clip.joint_local_matrices || []).map((frame) => frame.map((arr) => {
      const out = p();
      m.fromArray(arr).decompose(out.p, out.q, out.s);
      return out;
    }));
    state.clipTracks.set(clip.id, { frames, times: clip.sample_times || [] });
  }

  function applyClipAt(clipId, time) {
    const track = state.clipTracks.get(clipId);
    if (!track?.frames.length) return;
    const { frames, times } = track;
    let a = 0, b = 0, alpha = 0;
    if (frames.length === 1 || times.length < 2) { a = b = 0; }
    else if (time <= times[0]) { a = b = 0; }
    else if (time >= times[times.length - 1]) { a = b = frames.length - 1; }
    else {
      for (let i = 0; i < times.length - 1; i++) {
        if (time >= times[i] && time <= times[i + 1]) {
          a = i; b = i + 1;
          alpha = (time - times[i]) / Math.max(1e-9, times[i + 1] - times[i]);
          break;
        }
      }
    }
    const fa = frames[a], fb = frames[b];
    for (let j = 0; j < state.bones.length; j++) {
      const bone = state.bones[j];
      const pa = fa[j], pb = fb[j];
      if (!pa || !pb) continue;
      if (a === b || alpha <= 0) {
        bone.position.copy(pa.p); bone.quaternion.copy(pa.q); bone.scale.copy(pa.s);
      } else {
        bone.position.lerpVectors(pa.p, pb.p, alpha);
        bone.quaternion.copy(pa.q).slerp(pb.q, alpha);
        bone.scale.lerpVectors(pa.s, pb.s, alpha);
      }
    }
  }

  // ---------------------------------------------------------------------
  // Diagnostics overlays
  // ---------------------------------------------------------------------
  function clearOverlays() {
    if (!state.overlayGroup) return;
    while (state.overlayGroup.children.length) {
      const child = state.overlayGroup.children.pop();
      disposeObject(child);
      state.overlayGroup.remove(child);
    }
  }

  function addMarker(pos, color, radius = 0.012) {
    const geo = new THREE.SphereGeometry(radius, 10, 8);
    const mat = new THREE.MeshBasicMaterial({ color, depthTest: false });
    const m = new THREE.Mesh(geo, mat);
    m.position.set(pos[0], pos[1], pos[2]);
    m.renderOrder = 1000;
    state.overlayGroup.add(m);
    return m;
  }

  function addAxes(pos, size = 0.08, color) {
    const axes = new THREE.AxesHelper(size);
    axes.position.set(pos[0], pos[1], pos[2]);
    axes.material.depthTest = false;
    axes.renderOrder = 1001;
    if (color) axes.material.tint = color;
    state.overlayGroup.add(axes);
    return axes;
  }

  function canonicalToGltfPoint(p) {
    // canonical (x right, y forward, z up) metres -> glTF (-x, z, y)
    return [-p[0], p[2], p[1]];
  }

  function refreshOverlays() {
    clearOverlays();
    if (!state.payload) return;
    const sel = state.selectedSlot ? state.pieces.get(state.selectedSlot) : null;
    if (state.overlays.bones && state.bones.length) {
      try {
        const helper = new THREE.SkeletonHelper(state.bones[0]);
        helper.material.depthTest = false;
        helper.material.linewidth = 1;
        helper.renderOrder = 999;
        state.overlayGroup.add(helper);
      } catch (_) { /* ignore */ }
    }
    if (state.overlays.pivots) {
      const joints = state.payload.skeleton?.joints || [];
      for (const j of joints) {
        addMarker(canonicalToGltfPoint(j.bind_head), 0x9fd7ff, 0.009);
        addAxes(canonicalToGltfPoint(j.bind_head), 0.045);
      }
      if (sel && sel.rigging?.component_rigs) {
        for (const cr of sel.rigging.component_rigs) {
          if (Array.isArray(cr.pivot_mm)) {
            addMarker([cr.pivot_mm[0] / 1000, cr.pivot_mm[1] / 1000, cr.pivot_mm[2] / 1000], 0xffd166, 0.018);
            addAxes([cr.pivot_mm[0] / 1000, cr.pivot_mm[1] / 1000, cr.pivot_mm[2] / 1000], 0.14);
          }
        }
      }
    }
    if (state.overlays.attachments) {
      for (const sock of (state.payload.attachment_sockets || [])) {
        if (Array.isArray(sock.reference_world_position)) {
          const p = canonicalToGltfPoint(sock.reference_world_position);
          addMarker(p, 0x7fffd4, 0.013);
          addAxes(p, 0.07);
        }
      }
      if (sel && sel.rigging?.attachment_socket_checks) {
        for (const chk of sel.rigging.attachment_socket_checks) {
          if (Array.isArray(chk.rest_mm)) {
            const p = [chk.rest_mm[0] / 1000, chk.rest_mm[1] / 1000, chk.rest_mm[2] / 1000];
            addMarker(p, 0xff9f43, 0.02);
          }
        }
      }
    }
    if (state.overlays.clipping) {
      for (const slot of state.pieceOrder) {
        const piece = state.pieces.get(slot);
        if (!piece || !piece.equipped || !piece.bounds_mm) continue;
        const pairs = piece.rest_clearance?.body_equipment_triangle_intersection_pairs ?? 0;
        if (!(pairs > 0) && slot !== state.selectedSlot) continue;
        const b = piece.bounds_mm;
        const min = new THREE.Vector3(b[0] / 1000, b[1] / 1000, b[2] / 1000);
        const max = new THREE.Vector3(b[3] / 1000, b[4] / 1000, b[5] / 1000);
        const box = new THREE.Box3(min, max);
        const color = pairs > 0 ? 0xff5555 : 0x58c7b4;
        const helper = new THREE.Box3Helper(box, color);
        helper.material.depthTest = false;
        helper.material.transparent = true;
        helper.material.opacity = 0.9;
        helper.renderOrder = 998;
        state.overlayGroup.add(helper);
      }
    }
  }

  // ---------------------------------------------------------------------
  // Camera views
  // ---------------------------------------------------------------------
  const VIEWS = {
    full: { yaw: 0.55, pitch: 0.10, dist: 3.95, target: [-0.05, 0.9, 0] },
    front: { yaw: 0.0, pitch: 0.04, dist: 3.85, target: [-0.05, 0.9, 0] },
    side: { yaw: Math.PI / 2, pitch: 0.04, dist: 3.85, target: [-0.05, 0.9, 0] },
    rear: { yaw: Math.PI, pitch: 0.04, dist: 3.85, target: [-0.05, 0.9, 0] },
    three: { yaw: 0.55, pitch: 0.10, dist: 3.95, target: [-0.05, 0.9, 0] },
  };

  function setView(name) {
    const v = VIEWS[name] || VIEWS.full;
    state.closeup = name;
    state.cam.target.set(v.target[0], v.target[1], v.target[2]);
    state.cam.dist = v.dist; state.cam.yaw = v.yaw; state.cam.pitch = v.pitch;
    document.querySelectorAll('.es-view').forEach((b) => b.classList.toggle('active', b.dataset.view === name));
  }

  function focusSelected() {
    const piece = state.selectedSlot ? state.pieces.get(state.selectedSlot) : null;
    if (!piece || !piece.focus) {
      toast('Select an equipped piece to focus', true);
      return;
    }
    const t = piece.focus.target_gltf || [0, 1, 0];
    const radius = Math.max(0.1, Number(piece.focus.radius_m) || 0.3);
    state.closeup = 'selected';
    state.cam.target.set(t[0], t[1], t[2]);
    state.cam.dist = clamp(radius * 3.0, 0.55, 4.2);
    state.cam.yaw = 0.55; state.cam.pitch = 0.12;
  }

  function updateCamera() {
    if (!state.camera) return;
    if (state.bones.length) state.bones[0].updateMatrixWorld(true);
    const { yaw, pitch, dist, target } = state.cam;
    const cp = Math.cos(pitch), sp = Math.sin(pitch);
    state.camera.position.set(
      target.x + Math.sin(yaw) * cp * dist,
      target.y + sp * dist,
      target.z + Math.cos(yaw) * cp * dist,
    );
    state.camera.lookAt(target);
  }

  function render() {
    if (!state.renderer) return;
    updateCamera();
    state.renderer.render(state.scene, state.camera);
  }

  function updateOverlayTop() {
    const top = $('es-overlay-top');
    const bottom = $('es-overlay-bottom');
    const clip = state.clip;
    const sel = state.selectedSlot ? state.pieces.get(state.selectedSlot) : null;
    const badges = [];
    if (state.payload?.character) badges.push(`<span class="es-badge">${esc(state.payload.character.name || 'character')}</span>`);
    if (sel) badges.push(`<span class="es-badge">Selected: ${esc(sel.slot)} · ${esc(sel.recipe_id)}</span>`);
    else badges.push(`<span class="es-badge">No piece selected</span>`);
    if (clip) {
      badges.push(`<span class="es-badge">${esc(clip.label)}</span>`);
      const t = state.time.toFixed(2);
      const d = Number(clip.duration_s || 0).toFixed(2);
      $('es-time-label').textContent = `${t} / ${d} s`;
      const scrub = $('es-scrub');
      scrub.max = String(Math.max(0.001, clip.duration_s || 0.001));
      scrub.value = String(clamp(state.time, 0, scrub.max));
    }
    top.innerHTML = badges.join('');
    const diag = [];
    if (state.bodyMask) diag.push('body mask ON');
    if (state.overlays.bones) diag.push('bones');
    if (state.overlays.pivots) diag.push('pivots');
    if (state.overlays.attachments) diag.push('attachments');
    if (state.overlays.clipping) diag.push('clipping');
    if (state.clay) diag.push('clay');
    if (state.wire) diag.push('wire');
    bottom.innerHTML = `<span>Drag orbit · wheel zoom · Shift/right-drag pan</span><span>${diag.length ? esc(diag.join(' · ')) : 'LAS66 rig · editable JSON recipes · independent piece regeneration'}</span>`;
  }

  function loop(ts) {
    requestAnimationFrame(loop);
    if (!state.renderer || !state.payload) return;
    const dt = state.lastTs ? Math.min(0.1, (ts - state.lastTs) / 1000) : 0;
    state.lastTs = ts;
    if (state.autoOrbit) state.cam.yaw += dt * 0.45;
    if (state.playing && state.clip) {
      state.time += dt * state.speed;
      const dur = Math.max(0.001, state.clip.duration_s || 0.001);
      if (state.time > dur) {
        if (state.loop || state.clip.looped) state.time = state.loop ? state.time % dur : 0;
        else state.time = dur;
      }
      if (!state.clip.looped && !state.loop && state.time >= dur) state.playing = false;
    }
    if (state.clip) applyClipAt(state.clip.id, state.time);
    updateOverlayTop();
    render();
  }

  // ---------------------------------------------------------------------
  // UI panels
  // ---------------------------------------------------------------------
  function kv(host, rows) {
    host.replaceChildren();
    for (const [k, v, cls] of rows) {
      const a = document.createElement('span'); a.className = 'k'; a.textContent = k;
      const b = document.createElement('span'); b.className = 'v' + (cls ? ` ${cls}` : ''); b.textContent = String(v);
      host.append(a, b);
    }
  }

  function renderCharacterPanel() {
    const c = state.payload?.character || {};
    kv($('es-character'), [
      ['Name', c.name || '—'],
      ['Source', c.source_label || '—'],
      ['Asset pack', c.asset_pack || '—', ''],
      ['Config hash', (c.config_hash || '').slice(0, 16) + '…'],
      ['Body hash', (c.body_hash || '').slice(0, 16) + '…'],
      ['Measurements', c.measurement_metadata?.source === 'neutral' ? 'neutral' : (c.measurement_source || '').slice(0, 42) + '…'],
      ['Ignored parts', (c.ignored_parts || []).length ? c.ignored_parts.join(', ') : 'none'],
      ['Rig config preserved', c.rig_config_preserved ? 'yes' : 'no', c.rig_config_preserved ? 'ok' : 'warn'],
      ['Height mm', c.body_dimensions?.height_mm ?? '—'],
      ['Shoulder width mm', c.body_dimensions?.shoulder_width_mm ?? '—'],
    ]);
  }

  function pieceTag(text, cls) {
    const s = document.createElement('span');
    s.className = `es-tag ${cls || ''}`.trim();
    s.textContent = text;
    return s;
  }

  function renderPieceList() {
    const host = $('es-piece-list');
    host.replaceChildren();
    if (!state.pieceOrder.length) {
      const empty = document.createElement('p');
      empty.className = 'hint';
      empty.textContent = 'No equipment pieces yet. Load a fixture or drop a recipe JSON.';
      host.appendChild(empty);
      return;
    }
    for (const slot of state.pieceOrder) {
      const p = state.pieces.get(slot);
      if (!p) continue;
      const card = document.createElement('div');
      card.className = 'es-piece-card' + (slot === state.selectedSlot ? ' selected' : '');
      card.dataset.slot = slot;
      const top = document.createElement('div'); top.className = 'top';
      const slotEl = document.createElement('span'); slotEl.className = 'slot'; slotEl.textContent = slot;
      const stateEl = document.createElement('span'); stateEl.className = 'hint';
      stateEl.textContent = !p.equipped ? 'unequipped' : (p.hidden ? 'hidden' : 'equipped');
      top.append(slotEl, stateEl);
      const nameEl = document.createElement('div'); nameEl.className = 'name';
      nameEl.textContent = `${p.recipe_id || '?'} · ${p.name || ''}`;
      const tags = document.createElement('div'); tags.className = 'tags';
      const pairs = p.rest_clearance?.body_equipment_triangle_intersection_pairs;
      if (p.validation?.ok) tags.appendChild(pieceTag('valid', 'ok'));
      else tags.appendChild(pieceTag('invalid', 'off'));
      if (p.layer) tags.appendChild(pieceTag(`layer: ${p.layer}`, 'layer'));
      if (!p.equipped) tags.appendChild(pieceTag('unequipped', 'off'));
      if (p.hidden) tags.appendChild(pieceTag('hidden', 'warn'));
      if (p.auxiliary_deformation_unsupported) tags.appendChild(pieceTag('aux remapped', 'warn'));
      if (pairs !== null && pairs !== undefined) tags.appendChild(pieceTag(`rest pairs: ${pairs}`, pairs > 0 ? 'warn' : 'ok'));
      const tris = p.validation?.triangles;
      if (tris !== undefined) tags.appendChild(pieceTag(`${tris} tris`));
      card.append(top, nameEl, tags);
      card.addEventListener('click', () => selectPiece(slot));
      host.appendChild(card);
    }
  }

  function renderSelectedMeta() {
    const p = state.selectedSlot ? state.pieces.get(state.selectedSlot) : null;
    const rows = p ? [
      ['Slot', p.slot],
      ['Recipe id', p.recipe_id || '—'],
      ['Revision', p.recipe_revision ?? '—'],
      ['Layer', p.layer || '—'],
      ['Rigging', p.rigging_mode || '—'],
      ['Recipe sha256', (p.recipe_sha256 || '').slice(0, 16) + '…'],
      ['Equipped', p.equipped ? 'yes' : 'no', p.equipped ? 'ok' : 'warn'],
      ['Hidden', p.hidden ? 'yes' : 'no', p.hidden ? 'warn' : ''],
      ['Rest body/equip pairs', p.rest_clearance?.body_equipment_triangle_intersection_pairs ?? '—', (p.rest_clearance?.body_equipment_triangle_intersection_pairs > 0) ? 'warn' : 'ok'],
    ] : [['Selected', 'none — select or create a piece']];
    kv($('es-selected-meta'), rows);
    $('es-equip-btn').textContent = p && p.equipped ? 'Unequip' : 'Equip';
    $('es-hide-btn').textContent = p && p.hidden ? 'Show' : 'Hide';
    $('es-equip-btn').disabled = !p;
    $('es-hide-btn').disabled = !p;
    $('es-remove-btn').disabled = !p;
    $('es-apply-btn').disabled = false;
  }

  function selectPiece(slot) {
    const p = slot ? state.pieces.get(slot) : null;
    state.selectedSlot = p ? slot : null;
    if (p) {
      $('es-slot-input').value = p.slot;
      $('es-layer-input').value = p.layer || '';
      $('es-recipe-text').value = p.reproducibility?.recipe_text ?? p.recipe_text ?? '';
      $('es-recipe-file-name').textContent = p.recipe_file ? `source file: ${p.recipe_file}` : '';
    }
    renderPieceList();
    renderSelectedMeta();
    renderMaterialControls();
    renderValidation();
    refreshOverlays();
  }

  function renderValidation() {
    const box = $('es-validation-box');
    const p = state.selectedSlot ? state.pieces.get(state.selectedSlot) : null;
    if (state.lastValidation) {
      box.className = `es-validation ${state.lastValidation.ok ? 'ok' : 'err'}`;
      box.textContent = state.lastValidation.message;
      return;
    }
    if (!p) {
      box.className = 'es-validation';
      box.textContent = '';
      return;
    }
    const v = p.validation || {};
    const lines = [
      `validation: ${v.ok ? 'ok' : 'FAILED'} · ${v.triangles ?? '?'} triangles · ${v.vertices ?? '?'} vertices · ${v.components ?? '?'} components · ${v.meshes ?? '?'} meshes`,
      `rig: ${p.rigging?.contract || '—'} · canonical ${p.rigging?.canonical_joint_count ?? '?'} · auxiliary ${p.rigging?.auxiliary_joint_count ?? 0} · weights normalized max4: ${p.rigging?.all_weights_normalized_max4 ? 'yes' : 'no'}`,
      `bounds mm: ${Array.isArray(p.bounds_mm) ? p.bounds_mm.map((x) => Number(x).toFixed(1)).join(', ') : '—'}`,
    ];
    const fit = p.validation?.fitting;
    if (Array.isArray(fit)) {
      for (const entry of fit) {
        const rep = entry.report || {};
        const meshes = Array.isArray(rep.meshes) ? rep.meshes : [];
        for (const mr of meshes) {
          const r = mr.report || {};
          lines.push(`fitting ${entry.component || mr.mesh} [${r.mode || rep.mode}]: body/equip pairs ${r.body_intersection_pairs_before ?? '—'} → ${r.body_intersection_pairs_after ?? '—'} · min clearance ${r.min_signed_clearance_after_mm ?? '—'} mm · moved ${r.vertices_moved ?? 0}`);
        }
      }
    }
    const stripComps = (p.component_reports || []).filter((c) => c.body_aware);
    for (const c of stripComps) {
      const ba = c.body_aware;
      if (['tailored_torso', 'tailored_lower', 'tailored_arm'].includes(ba.operation)) {
        lines.push(`${ba.layer}${ba.plate_section ? ' / ' + ba.plate_section : ''} over ${ba.underlying_mesh || 'body'} · ease ${ba.ease_mm.join('/')} mm · clearance ${ba.clearance_mm} mm · thickness ${ba.thickness_mm} mm`);
        continue;
      }
      if (ba.operation === 'fitted_plate') {
        const mm = (x) => Number(x).toFixed(1);
        const short = ba.fit.motion_shortfall_mm > 0 ? ` · ${mm(ba.fit.motion_shortfall_mm)} mm short in motion` : '';
        const overlap = ba.overlap ? ` · overlaps ${ba.overlap.component} by at least ${mm(ba.overlap.least_mm)} mm` : '';
        lines.push(`rigid plate ${c.id} on ${ba.joint} · ${ba.rest_skin_distance_mm.map(mm).join('–')} mm from skin at rest${short}${overlap}`);
        continue;
      }
      lines.push(`surface strip ${c.id}: landmarks [${(ba.landmarks || []).join(' → ')}] · width ${ba.width_mm} mm · clearance ${ba.clearance_mm} mm · thickness ${ba.thickness_mm} mm · body ${String(ba.body_hash || '').slice(0, 12)}…`);
    }
    if (p.warnings?.length) lines.push(`warnings: ${p.warnings.join('; ')}`);
    if (p.auxiliary_deformation_unsupported) lines.push('unsupported deformation: auxiliary equipment joints conservatively remapped to canonical parents');
    const hasWarn = (p.warnings?.length || 0) > 0 || p.auxiliary_deformation_unsupported || !v.ok;
    box.className = `es-validation ${!v.ok ? 'err' : (hasWarn ? 'warn' : 'ok')}`;
    box.textContent = lines.join('\n');
  }

  function renderMaterialControls() {
    const host = $('es-material-controls');
    host.replaceChildren();
    const p = state.selectedSlot ? state.pieces.get(state.selectedSlot) : null;
    if (!p || !p.materials || !Object.keys(p.materials).length) {
      const hint = document.createElement('p');
      hint.className = 'hint';
      hint.textContent = 'Select a piece with materials to control its colour/metal/roughness.';
      host.appendChild(hint);
      return;
    }
    for (const [key, def] of Object.entries(p.materials)) {
      const row = document.createElement('div');
      row.className = 'es-material-row';
      const name = document.createElement('div');
      name.className = 'mat-name';
      name.textContent = `${def.material_name || key}  (${key})`;
      const grid = document.createElement('div');
      grid.className = 'es-material-grid';

      const color = document.createElement('input');
      color.type = 'color';
      color.value = rgbToHex(def.color || [0.5, 0.5, 0.5]);
      color.addEventListener('input', () => {
        const rgb = hexToLinearRgb(color.value);
        const live = state.materialDefs[key];
        if (live) {
          live.color = rgb;
          const mat = state.materials.get(key);
          if (mat) applyMaterialColor(mat, live);
        }
        p.materials[key].color = rgb;
        code.textContent = `linear ${rgb.map(fmt3).join(', ')}`;
      });
      color.addEventListener('change', () => persistMaterialOverrides());
      const colorLabel = document.createElement('span'); colorLabel.className = 'hint'; colorLabel.textContent = 'Colour';

      const code = document.createElement('code');
      code.textContent = `linear ${(def.color || []).map(fmt3).join(', ')}`;
      grid.append(colorLabel, color);

      const metalLabel = document.createElement('span'); metalLabel.className = 'hint'; metalLabel.textContent = 'Metal';
      const metal = document.createElement('input'); metal.type = 'range'; metal.min = '0'; metal.max = '1'; metal.step = '0.01';
      metal.value = String(def.metallic ?? 0);
      metal.addEventListener('input', () => {
        const v = Number(metal.value);
        const live = state.materialDefs[key];
        if (live) {
          live.metallic = v;
          const mat = state.materials.get(key);
          if (mat) applyMaterialColor(mat, live);
        }
        p.materials[key].metallic = v;
      });
      metal.addEventListener('change', () => persistMaterialOverrides());
      grid.append(metalLabel, metal);

      const roughLabel = document.createElement('span'); roughLabel.className = 'hint'; roughLabel.textContent = 'Rough';
      const rough = document.createElement('input'); rough.type = 'range'; rough.min = '0'; rough.max = '1'; rough.step = '0.01';
      rough.value = String(def.roughness ?? 0.5);
      rough.addEventListener('input', () => {
        const v = Number(rough.value);
        const live = state.materialDefs[key];
        if (live) {
          live.roughness = v;
          const mat = state.materials.get(key);
          if (mat) applyMaterialColor(mat, live);
        }
        p.materials[key].roughness = v;
      });
      rough.addEventListener('change', () => persistMaterialOverrides());
      grid.append(roughLabel, rough);

      const codeLabel = document.createElement('span');
      grid.append(codeLabel, code);
      row.append(name, grid);
      host.appendChild(row);
    }
  }

  async function persistMaterialOverrides() {
    const slot = state.selectedSlot;
    const p = slot ? state.pieces.get(slot) : null;
    if (!p) return;
    const overrides = {};
    for (const [key, def] of Object.entries(p.materials || {})) {
      const live = state.materialDefs[key] || def;
      overrides[def.material_name || key.split(':').slice(1).join(':')] = {
        color: (live.color || [0.5, 0.5, 0.5]).slice(),
        metallic: live.metallic ?? live.metallic,
        roughness: live.roughness ?? 0.5,
      };
    }
    // If values equal base defaults server-side reset may be desired; explicit reset button clears overrides.
    try {
      const data = await postJson('/api/equipment-studio/pieces/state', { slot, material_overrides: overrides });
      syncPieceMaterialsFromResponse(data.piece);
      $('es-assembly-status').textContent = `Saved material overrides for ${slot} (geometry not regenerated).`;
    } catch (err) {
      toast(`Material update failed: ${err.message}`, true);
    }
  }

  function syncPieceMaterialsFromResponse(piece) {
    if (!piece) return;
    const old = state.pieces.get(piece.slot) || {};
    const merged = Object.assign({}, old, piece);
    state.pieces.set(piece.slot, merged);
    if (piece.materials) {
      for (const [key, def] of Object.entries(piece.materials)) {
        if (state.materialDefs[key]) {
          state.materialDefs[key].color = def.color;
          state.materialDefs[key].metallic = def.metallic;
          state.materialDefs[key].roughness = def.roughness;
          const mat = state.materials.get(key);
          if (mat) applyMaterialColor(mat, state.materialDefs[key]);
        } else if (state.pieces.get(piece.slot)?.equipped) {
          installMaterialDef(key, def);
        }
      }
    }
    if (state.selectedSlot === piece.slot) {
      renderMaterialControls();
      renderSelectedMeta();
    }
    renderPieceList();
    renderDiagnostics();
  }

  // The arms depend on the body and the outfit, so tracks go stale with them.
  function installClipList(list) {
    const { groups, ...arms } = list;
    const key = JSON.stringify(arms);
    const changed = key !== state.armsKey;
    if (changed) state.clipTracks = new Map();
    state.armsKey = key;
    state.clipList = list;
    state.clips = groups.flatMap((g) => g.clips);
    return changed;
  }

  function populateClips() {
    installClipList(state.payload.clip_list);
    state.clipTracks = new Map();
    state.payload.clips.forEach(installTrack);
    const host = $('es-clips');
    host.replaceChildren();
    for (const clip of state.payload.clips) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'btn small es-clip-btn';
      btn.dataset.clip = clip.id;
      btn.textContent = clip.label;
      btn.addEventListener('click', () => selectClip(clip.id));
      host.appendChild(btn);
    }
    $('es-clip-select').replaceChildren(...state.clipList.groups.map((g) => {
      const group = document.createElement('optgroup');
      group.label = g.label;
      group.append(...g.clips.map((c) => new Option(c.label, c.id)));
      return group;
    }));
    // An edit keeps the clip and moment being looked at.
    const keep = state.clips.find((c) => c.id === state.clip?.id);
    if (keep) selectClip(keep.id, { time: state.time, playing: state.playing });
    else selectClip(state.clips[0].id);
  }

  // Edits that did not reload the preview can still move the arms.
  async function refreshClips() {
    if (installClipList(await fetchJson('/api/equipment-studio/clips')) && state.clip) {
      await selectClip(state.clip.id, { time: state.time, playing: state.playing });
    }
  }

  function clipNote(clip) {
    const list = state.clipList;
    const group = list.groups.find((g) => g.clips.includes(clip));
    const turns = (arms) => arms.map((a) => `${a.joint.includes('Left') ? 'left' : 'right'} ${a.out_deg.toFixed(1)}°`).join(', ');
    const parts = [`${clip.source} · ${Number(clip.duration_s || 0).toFixed(2)} s.`];
    if (!group.sweep) parts.push('Unchanged source clip, for comparison. Garments are not fitted to it.');
    else if (clip.source.endsWith('arm carriage') || group.id === 'normal_gaits') {
      parts.push(`Arms held out for this body and outfit: ${turns(list.arm_carriage.arms)}.`);
    } else if (list.arm_carriage.guard.some((a) => a.out_deg + a.look_out_deg > 0.05)) {
      parts.push(`Guard arm held clear of this body and outfit: ${turns(list.arm_carriage.guard)}.`);
    }
    const cleared = list.arm_clearances.find((c) => c.clip === clip.id);
    if (cleared) parts.push(`Right arm turned up to ${cleared.peak_deg.toFixed(1)}° clear of the head.`);
    return parts.join(' ');
  }

  async function selectClip(id, { time = 0, playing = true } = {}) {
    const clip = state.clips.find((c) => c.id === id);
    if (!clip) return;
    state.clip = clip;
    state.time = clamp(time, 0, clip.duration_s || 0);
    state.playing = playing;
    $('es-play-btn').textContent = playing ? 'Pause' : 'Play';
    $('es-clip-note').textContent = clipNote(clip);
    $('es-clip-select').value = id;
    document.querySelectorAll('.es-clip-btn').forEach((b) => b.classList.toggle('active', b.dataset.clip === id));
    if (!state.clipTracks.has(id)) {
      const arms = state.armsKey;
      try {
        const track = await fetchJson(`/api/equipment-studio/clip?id=${encodeURIComponent(id)}`);
        if (arms !== state.armsKey) return;
        installTrack(track);
      } catch (err) {
        if (state.clip === clip) $('es-clip-note').textContent = `Could not load this clip: ${err.message}`;
        return;
      }
    }
    if (state.clip === clip) applyClipAt(id, state.time);
  }

  // Equipment conflicts are ours to fix; body self-contact is not. Each clip
  // gets one line for its conflicts, and the rest are only counted. Raw pair
  // counts stay in the downloaded report.
  function sweepLine(clip) {
    const deepest = (list, key) => clip.frames.flatMap((f) => f[list].map((c) => ({ ...c, time: f.time_s })))
      .filter((c) => c.pairs > (c.body_self_pairs || 0))
      .reduce((a, c) => (!a || c[key] > a[key] ? c : a), null);
    const short = (mesh) => mesh.split('.').pop();
    const at = (c, mm) => `${short(c.mesh)} into ${short(c.against)}, ${mm < 0.05 ? 'grazing' : `up to ${mm.toFixed(1)} mm`} at ${c.time.toFixed(2)} s`;
    const notes = [];
    const gear = deepest('contacts', 'equipment_depth_mm'), weapon = deepest('weapon_contacts', 'max_depth_mm');
    if (gear) notes.push(at(gear, gear.equipment_depth_mm));
    if (weapon) notes.push(`weapon: ${at(weapon, weapon.max_depth_mm)}`);
    if (!notes.length) return null;
    const row = document.createElement('div');
    row.textContent = `${clip.label}: ${notes.join('. Also ')}`;
    return row;
  }

  function sweepSummary(report) {
    const line = (text) => { const row = document.createElement('div'); row.textContent = text; return row; };
    const { clips } = report;
    const samples = clips.reduce((n, c) => n + c.samples, 0);
    const conflicts = clips.map(sweepLine).filter(Boolean);
    const labels = (test) => clips.filter(test).map((c) => c.label).join(', ');
    const rows = [line(conflicts.length
      ? `Equipment conflicts in ${conflicts.length} of ${clips.length} clips (${samples} samples):`
      : `No equipment conflicts in ${clips.length} clips (${samples} samples).`), ...conflicts];
    const folds = labels((c) => c.body_self_pairs);
    if (folds) rows.push(line(`Body self-contact, where nothing can fit: ${folds}.`));
    for (const [key, what] of [['hand_hip_pairs', 'hand cuts the hip'], ['leg_pairs', 'legs cut each other'], ['arm_head_pairs', 'arm cuts the head']]) {
      const where = labels((c) => c[key]);
      if (where) rows.push(line(`The bare ${what}: ${where}.`));
    }
    return rows;
  }

  function motionFitSummary(pieces) {
    const fits = pieces.flatMap((p) => Object.values(p.validation?.motion_fit || {}));
    if (!fits.length) return 'no flexible garments';
    const count = (status) => fits.filter((f) => f.status === status).length;
    const largest = Math.max(0, ...fits.map((f) => f.max_offset_mm || 0));
    const parts = [`${count('corrected')} reshaped (up to ${largest.toFixed(1)} mm)`, `${count('clear')} already clear`];
    if (count('off')) parts.push(`${count('off')} off`);
    return parts.join(', ');
  }

  function renderDiagnostics() {
    const payload = state.payload;
    if (!payload) return;
    const pieces = state.pieceOrder.map((s) => state.pieces.get(s)).filter(Boolean);
    const equipped = pieces.filter((p) => p.equipped);
    const visible = equipped.filter((p) => !p.hidden);
    const equipmentTris = visible.reduce((n, p) => n + (p.validation?.triangles || 0), 0);
    const bodyTris = payload.body?.indices ? payload.body.indices.length / 3 : 0;
    const restPairs = visible.reduce((n, p) => n + (p.rest_clearance?.body_equipment_triangle_intersection_pairs || 0), 0);
    const allValid = pieces.every((p) => p.validation?.ok);
    const auxSlots = pieces.filter((p) => p.auxiliary_deformation_unsupported).map((p) => p.slot);
    const maskCount = payload.body_mask?.masked_triangle_count ?? 0;
    const bounds = payload.assembly_summary?.assembly_measured_outer_bounds_mm;
    kv($('es-diagnostics'), [
      ['Skeleton joints', payload.skeleton?.joints?.length ?? '—'],
      ['Rig id', payload.skeleton?.rig_id || '—'],
      ['Body triangles', bodyTris],
      ['Equipment triangles', equipmentTris],
      ['Before panel masking: left for body + parts', `${$('es-tier').value - equipmentTris} / ${$('es-tier').value}`,equipmentTris >= Number($('es-tier').value) ? 'warn' : ''],
      ['Pieces / equipped / visible', `${pieces.length} / ${equipped.length} / ${visible.length}`],
      ['Recipe validation', allValid ? 'all valid' : 'FAILED', allValid ? 'ok' : 'err'],
      ['Rest body/equip pairs', restPairs, restPairs > 0 ? 'warn' : 'ok'],
      ['Garments fitted to clips', motionFitSummary(visible)],
      ['Aux remapped slots', auxSlots.length ? auxSlots.join(', ') : 'none', auxSlots.length ? 'warn' : 'ok'],
      ['Conservative body mask', `${maskCount} tris (toggle ${state.bodyMask ? 'ON' : 'off'})`],
      ['Assembly outer bounds mm', Array.isArray(bounds) ? bounds.map((x) => Number(x).toFixed(0)).join(', ') : '—'],
    ]);
    // Layer info
    const layerMap = new Map();
    for (const p of equipped) {
      const layer = p.layer || 'unspecified';
      if (!layerMap.has(layer)) layerMap.set(layer, { pieces: [], tris: 0, components: 0, types: new Set(), bounds: null });
      const L = layerMap.get(layer);
      L.pieces.push(`${p.slot}${p.hidden ? ' (hidden)' : ''}`);
      L.tris += p.validation?.triangles || 0;
      L.components += p.component_reports?.length || 0;
      for (const c of (p.component_reports || [])) if (c.geometry_type) L.types.add(c.geometry_type);
      if (Array.isArray(p.bounds_mm)) {
        const b = p.bounds_mm;
        L.bounds = L.bounds ? [
          Math.min(L.bounds[0], b[0]), Math.min(L.bounds[1], b[1]), Math.min(L.bounds[2], b[2]),
          Math.max(L.bounds[3], b[3]), Math.max(L.bounds[4], b[4]), Math.max(L.bounds[5], b[5]),
        ] : b.slice();
      }
    }
    const host = $('es-layers');
    host.replaceChildren();
    if (!layerMap.size) {
      const hint = document.createElement('p'); hint.className = 'hint'; hint.textContent = 'No equipped pieces.';
      host.appendChild(hint);
    }
    for (const [layer, L] of layerMap) {
      const row = document.createElement('div');
      row.className = 'es-layer-row';
      row.innerHTML = `<code>${esc(layer)}</code> · ${L.pieces.length} piece(s), ${L.components} component(s), ${L.tris} tris · types: ${esc(Array.from(L.types).join(', ') || '—')}<br>outer bounds mm: ${L.bounds ? L.bounds.map((x) => Number(x).toFixed(0)).join(', ') : '—'}`;
      host.appendChild(row);
    }
  }

  function populateAssembliesList(data) {
    const select = $('es-assembly-list');
    select.replaceChildren();
    const list = data?.assemblies || [];
    if (!list.length) {
      const opt = document.createElement('option');
      opt.value = '';
      opt.textContent = '(no saved assemblies yet)';
      select.appendChild(opt);
      return;
    }
    for (const a of list) {
      const opt = document.createElement('option');
      opt.value = a.id;
      opt.textContent = `${a.id} — ${a.name || ''} · ${a.character_name || 'character'} · ${a.piece_count} piece(s)`;
      select.appendChild(opt);
    }
  }

  async function refreshAssemblies() {
    try {
      const data = await fetchJson('/api/equipment-studio/assemblies');
      populateAssembliesList(data);
      $('es-assembly-status').textContent = `${data.count} saved assembly(ies) in ${data.store_dir}`;
    } catch (err) {
      $('es-assembly-status').textContent = `Assembly list failed: ${err.message}`;
    }
  }

  // ---------------------------------------------------------------------
  // Actions
  // ---------------------------------------------------------------------
  async function reloadPreview() {
    const payload = await fetchJson('/api/equipment-studio/preview');
    buildFromPayload(payload);
  }

  function buildFromPayload(payload) {
    clearContent();
    state.payload = payload;
    // install all material definitions (body + pieces)
    for (const [key, def] of Object.entries(payload.materials || {})) {
      installMaterialDef(key, def);
    }
    buildSkeleton(payload);
    buildBodyMesh(payload);
    state.pieces.clear();
    state.pieceOrder = [];
    for (const piece of (payload.pieces || [])) {
      state.pieces.set(piece.slot, piece);
      state.pieceOrder.push(piece.slot);
      applyPieceToScene(piece);
    }
    renderCharacterPanel();
    renderPieceList();
    populateClips();
    renderDiagnostics();
    refreshAssemblies();
    const firstSlot = state.selectedSlot && state.pieces.has(state.selectedSlot)
      ? state.selectedSlot
      : (state.pieceOrder[0] || null);
    state.lastValidation = null;
    selectPiece(firstSlot);
    refreshAllMaterials();
    $('es-bodymask-btn').textContent = `Body mask: ${state.bodyMask ? 'on' : 'off'}`;
    $('es-loading').hidden = true;
    $('es-status-chip').textContent = 'experimental';
    $('es-status-chip').classList.add('warn');
  }

  async function handleApplyPiece() {
    const slot = $('es-slot-input').value.trim();
    const recipeText = $('es-recipe-text').value;
    if (!slot) { toast('Enter a slot key (e.g. torso)', true); return; }
    if (!recipeText.trim()) { toast('Recipe JSON is empty', true); return; }
    const existing = state.pieces.get(slot);
    const body = {
      slot,
      recipe_text: recipeText,
      layer: $('es-layer-input').value.trim() || undefined,
      equipped: existing ? existing.equipped : true,
      hidden: existing ? existing.hidden : false,
      material_overrides: existing ? (existing.material_overrides || {}) : {},
    };
    $('es-validation-box').className = 'es-validation warn';
    $('es-validation-box').textContent = `Fitting '${slot}' and checking dependencies…`;
    try {
      const data = await postJson('/api/equipment-studio/pieces/apply', body);
      if (data.rebuilt_slots?.length > 1 || isTailored(data.piece) || isTailored(existing)) {
        await reloadPreview();
        selectPiece(slot);
        toastFit(data.piece, `Fitted: ${data.rebuilt_slots.join(', ')}`);
        return;
      }
      const piece = data.piece;
      // preserve exact recipe text client-side
      if (!piece.reproducibility) piece.reproducibility = { recipe_text: recipeText, recipe_sha256: piece.recipe_sha256 };
      if (!state.pieces.has(slot)) state.pieceOrder.push(slot);
      state.pieces.set(slot, piece);
      applyPieceToScene(piece);
      state.lastValidation = {
        ok: true,
        message: `Applied piece '${slot}' only (scope: ${data.scope}). ${piece.validation?.triangles ?? '?'} triangles · ${piece.validation?.meshes ?? '?'} meshes · rest pairs ${piece.rest_clearance?.body_equipment_triangle_intersection_pairs ?? '—'}.\nRecipe sha256: ${piece.recipe_sha256}\nOther outfit pieces were not rebuilt.`,
      };
      selectPiece(slot);
      renderMaterialControls();
      renderDiagnostics();
      refreshOverlays();
      toastFit(piece, `Piece '${slot}' updated independently`);
      await refreshClips();
    } catch (err) {
      state.lastValidation = {
        ok: false,
        message: `Piece update rejected; previous successful piece/assembly preserved.\n${err.message}`,
      };
      renderValidation();
      toast(`Piece update failed: ${err.message}`, true);
    }
  }

  // A piece that cuts through skin or another layer must not look like a success.
  function toastFit(piece, message) {
    const clash = piece?.warnings?.find((w) => w.startsWith('not fitted: '));
    toast(clash || message, Boolean(clash));
  }

  function isTailored(piece) {
    return piece?.component_reports?.some(c => ['tailored_torso', 'tailored_lower', 'tailored_arm', 'fitted_plate'].includes(c.geometry_type));
  }

  async function handlePieceState(patch, successMessage) {
    const slot = state.selectedSlot;
    if (!slot) return;
    try {
      const data = await postJson('/api/equipment-studio/pieces/state', Object.assign({ slot }, patch));
      if (data.geometry_regenerated || isTailored(data.piece)) {
        await reloadPreview();
        if (successMessage) toast(successMessage);
        return;
      }
      const old = state.pieces.get(slot) || {};
      const piece = Object.assign({}, old, data.piece);
      state.pieces.set(slot, piece);
      applyPieceToScene(piece);
      selectPiece(slot);
      renderDiagnostics();
      refreshOverlays();
      if (successMessage) toast(successMessage);
      await refreshClips();
    } catch (err) {
      toast(`Piece state change failed: ${err.message}`, true);
    }
  }

  async function handleRemovePiece() {
    const slot = state.selectedSlot;
    if (!slot) return;
    try {
      const data = await postJson('/api/equipment-studio/pieces/remove', { slot });
      if (data.rebuilt_slots?.length || isTailored(state.pieces.get(slot))) {
        await reloadPreview();
        toast(`Removed '${slot}'`);
        return;
      }
      removeSlot(slot);
      state.pieces.delete(slot);
      state.pieceOrder = state.pieceOrder.filter((s) => s !== slot);
      state.selectedSlot = null;
      state.lastValidation = { ok: true, message: `Removed piece '${slot}'.` };
      selectPiece(state.pieceOrder[0] || null);
      renderDiagnostics();
      refreshOverlays();
      toast(`Removed piece '${slot}'`);
      await refreshClips();
    } catch (err) {
      toast(`Remove failed: ${err.message}`, true);
    }
  }

  async function handleCharacterImportText(text, label) {
    $('es-character-status').textContent = `Importing character config ${label || ''}…`;
    try {
      const url = `/api/equipment-studio/character/import${label ? `?source=${encodeURIComponent(label)}` : ''}`;
      const data = await postText(url, text);
      await reloadPreview();
      $('es-character-status').textContent = `Imported '${data.character?.name || 'character'}' (${data.ignored_parts?.length || 0} optional part(s) ignored; rig config preserved: ${data.character?.rig_config_preserved ? 'yes' : 'no'}).`;
      toast('Character config imported');
    } catch (err) {
      $('es-character-status').textContent = `Import rejected; previous session preserved: ${err.message}`;
      toast(`Character import failed: ${err.message}`, true);
    }
  }

  async function handleSaveAssembly() {
    const value = $('es-assembly-id').value.trim();
    const body = value ? { id: value, name: value } : {};
    try {
      const data = await postJson('/api/equipment-studio/assembly/save', body);
      await refreshAssemblies();
      $('es-assembly-status').textContent = `Saved assembly '${data.id}' (${data.bytes} bytes) at ${data.saved_path}`;
      toast(`Saved assembly '${data.id}'`);
    } catch (err) {
      $('es-assembly-status').textContent = `Save failed: ${err.message}`;
      toast(`Save failed: ${err.message}`, true);
    }
  }

  async function handleLoadAssemblyBody(body, label) {
    try {
      const data = await postJson('/api/equipment-studio/assembly/load', body);
      await reloadPreview();
      $('es-assembly-status').textContent = `Loaded assembly ${label || data.assembly_summary?.pieces?.length || ''} · ${data.assembly_summary?.piece_count ?? '?'} piece(s); exact recipe/config text restored.`;
      toast('Assembly loaded and reproduced');
    } catch (err) {
      $('es-assembly-status').textContent = `Load rejected; previous successful assembly preserved: ${err.message}`;
      toast(`Assembly load failed: ${err.message}`, true);
    }
  }

  function readFileText(file) {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result || ''));
      reader.onerror = () => reject(reader.error || new Error('file read failed'));
      reader.readAsText(file);
    });
  }

  function bindDropZone(id, onFile) {
    const el = $(id);
    if (!el) return;
    el.addEventListener('dragover', (ev) => { ev.preventDefault(); el.classList.add('dragover'); });
    el.addEventListener('dragleave', () => el.classList.remove('dragover'));
    el.addEventListener('drop', async (ev) => {
      ev.preventDefault();
      el.classList.remove('dragover');
      const file = ev.dataTransfer?.files?.[0];
      if (file) await onFile(file);
    });
  }

  function bindUi() {
    // View controls
    document.querySelectorAll('.es-view').forEach((btn) => btn.addEventListener('click', () => setView(btn.dataset.view)));
    $('es-closeup-btn').onclick = focusSelected;
    $('es-clay-btn').onclick = () => { state.clay = true; $('es-clay-btn').classList.add('active'); $('es-textured-btn').classList.remove('active'); refreshAllMaterials(); };
    $('es-textured-btn').onclick = () => { state.clay = false; $('es-textured-btn').classList.add('active'); $('es-clay-btn').classList.remove('active'); refreshAllMaterials(); };
    $('es-wire-btn').onclick = () => { state.wire = !state.wire; $('es-wire-btn').classList.toggle('active', state.wire); refreshAllMaterials(); };
    $('es-orbit-btn').onclick = () => { state.autoOrbit = !state.autoOrbit; $('es-orbit-btn').classList.toggle('active', state.autoOrbit); };
    $('es-bodymask-btn').onclick = () => {
      state.bodyMask = !state.bodyMask;
      $('es-bodymask-btn').textContent = `Body mask: ${state.bodyMask ? 'on' : 'off'}`;
      $('es-bodymask-btn').classList.toggle('active', state.bodyMask);
      rebuildBodyMesh();
      renderDiagnostics();
    };
    $('es-textured-btn').classList.add('active');
    // Diagnostics toggles
    const diagMap = { 'es-diag-bones': 'bones', 'es-diag-pivots': 'pivots', 'es-diag-attachments': 'attachments', 'es-diag-clipping': 'clipping' };
    for (const [id, key] of Object.entries(diagMap)) {
      $(id).onchange = (ev) => { state.overlays[key] = ev.target.checked; refreshOverlays(); };
    }
    // Playback
    $('es-play-btn').onclick = () => { state.playing = !state.playing; $('es-play-btn').textContent = state.playing ? 'Pause' : 'Play'; };
    $('es-restart-btn').onclick = () => { state.time = 0; state.playing = true; $('es-play-btn').textContent = 'Pause'; };
    $('es-loop-chk').onchange = (ev) => { state.loop = ev.target.checked; };
    $('es-speed').onchange = (ev) => { state.speed = Number(ev.target.value) || 1; };
    $('es-scrub').oninput = (ev) => { state.time = Number(ev.target.value) || 0; state.playing = false; $('es-play-btn').textContent = 'Play'; };

    // Piece actions
    $('es-apply-btn').onclick = handleApplyPiece;
    $('es-equip-btn').onclick = () => {
      const p = state.selectedSlot ? state.pieces.get(state.selectedSlot) : null;
      if (!p) return;
      handlePieceState({ equipped: !p.equipped }, !p.equipped ? 'Piece equipped' : 'Piece unequipped');
    };
    $('es-hide-btn').onclick = () => {
      const p = state.selectedSlot ? state.pieces.get(state.selectedSlot) : null;
      if (!p) return;
      handlePieceState({ hidden: !p.hidden }, !p.hidden ? 'Piece hidden' : 'Piece shown');
    };
    $('es-remove-btn').onclick = handleRemovePiece;
    $('es-format-btn').onclick = () => {
      try {
        const text = $('es-recipe-text').value;
        $('es-recipe-text').value = JSON.stringify(JSON.parse(text), null, 2) + '\n';
        state.lastValidation = { ok: true, message: 'Formatted JSON in editor (not yet applied).' };
        renderValidation();
      } catch (err) {
        toast(`JSON format failed: ${err.message}`, true);
      }
    };
    $('es-download-recipe-btn').onclick = () => {
      const text = $('es-recipe-text').value;
      const slot = $('es-slot-input').value.trim() || 'recipe';
      const blob = new Blob([text], { type: 'application/json' });
      const a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      a.download = `${slot}.json`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    };
    $('es-material-reset-btn').onclick = async () => {
      const slot = state.selectedSlot;
      if (!slot) return;
      try {
        const data = await postJson('/api/equipment-studio/pieces/state', { slot, material_overrides: {} });
        const piece = Object.assign({}, state.pieces.get(slot), data.piece);
        state.pieces.set(slot, piece);
        for (const [key, def] of Object.entries(piece.materials || {})) {
          state.materialDefs[key] = def;
          const mat = state.materials.get(key);
          if (mat) applyMaterialColor(mat, def);
        }
        renderMaterialControls();
        renderPieceList();
        toast('Material overrides reset for selected piece');
      } catch (err) {
        toast(`Reset failed: ${err.message}`, true);
      }
    };

    // Fixtures
    const fixtures = () => state.payload?.fixtures || {};
    for (const button of document.querySelectorAll('[data-tailored]')) {
      button.onclick = () => {
        const f = fixtures().tailored[button.dataset.tailored];
        $('es-slot-input').value = f.suggested_slot;
        $('es-layer-input').value = '';
        $('es-recipe-text').value = f.recipe_text;
        $('es-recipe-file-name').textContent = `${button.textContent} → ${f.suggested_slot}`;
        handleApplyPiece();
      };
    }
    $('es-clip-select').onchange = (e) => selectClip(e.target.value);
    $('es-tier').onchange = renderDiagnostics;
    for (const id of ['es-budget', 'es-sweep']) {
      $(id).onclick = async () => {
        const sweep = id === 'es-sweep';
        const limit = $('es-tier').value;
        const status = $('es-analysis');
        status.textContent = sweep ? 'Checking every sample of every clip. This takes several seconds…' : 'Reducing and validating export…';
        $(id).disabled = true;
        try {
          const res = await fetch(`/api/equipment-studio/${sweep ? 'sweep' : 'export?budget=' + limit}`);
          if (!res.ok) {
            const data = await res.json();
            throw new Error(data.error?.message || data.message || JSON.stringify(data));
          }
          const blob = await res.blob();
          if (sweep) {
            const report = JSON.parse(await blob.text());
            status.replaceChildren(...sweepSummary(report));
            const bent = [...new Set(report.clips.flatMap(c => (c.rigidity || []).filter(r => r.plate && r.max_edge_change_mm > 0.1).map(r => r.mesh)))];
            if (bent.length) {
              const row = document.createElement('div');
              row.textContent = `Plates that stretch: ${bent.join(', ')}`;
              status.append(row);
            }
          } else {
            const header = new DataView(await blob.slice(0, 20).arrayBuffer());
            const doc = JSON.parse(await blob.slice(20, 20 + header.getUint32(12, true)).text());
            const budget = doc.asset.extras.generated_equipment_bridge.budget;
            const clips = budget.sampled_body_vs_generated_equipment;
            const peak = Math.max(0, ...clips.map(c => c.peak_body_equipment_pairs));
            const capped = budget.capped || clips.some(c => c.capped);
            status.textContent = `Exported ${budget.total} / ${limit} triangles · body ${budget.body} · reduced body/gear pairs: ${budget.rest_body_equipment_pairs} rest, ${peak} peak${capped ? ' (capped)' : ''}. Check all clip samples for layer contacts.`;
          }
          const a = document.createElement('a');
          a.href = URL.createObjectURL(blob);
          a.download = sweep ? 'outfit_clip_sweep.json' : `outfit_${limit}.glb`;
          a.click();
          setTimeout(() => URL.revokeObjectURL(a.href), 30000);
        } catch (e) { status.textContent = e.message; }
        finally { $(id).disabled = false; }
      };
    }
    $('es-fixture-linen-btn').onclick = () => {
      const f = fixtures().dark_elf_linen_tunic;
      if (!f) return;
      $('es-slot-input').value = f.suggested_slot || 'torso';
      $('es-layer-input').value = '';
      $('es-recipe-text').value = f.recipe_text;
      $('es-recipe-file-name').textContent = `${f.label} loaded into editor — click Apply & regenerate piece`;
      state.lastValidation = { ok: true, message: 'Linen tunic fixture loaded into editor (not yet applied).' };
      renderValidation();
    };
    $('es-fixture-tunic-btn').onclick = () => {
      const f = fixtures().plain_fitted_tunic;
      if (!f) return;
      $('es-slot-input').value = f.suggested_slot || 'torso';
      $('es-layer-input').value = '';
      $('es-recipe-text').value = f.recipe_text;
      $('es-recipe-file-name').textContent = `${f.label} loaded into editor — click Apply & regenerate piece`;
      state.lastValidation = { ok: true, message: 'Fixture loaded into editor (not yet applied).' };
      renderValidation();
    };
    $('es-fixture-bracers-btn').onclick = () => {
      const f = fixtures().plain_fitted_bracers;
      if (!f) return;
      $('es-slot-input').value = f.suggested_slot || 'forearms';
      $('es-layer-input').value = '';
      $('es-recipe-text').value = f.recipe_text;
      $('es-recipe-file-name').textContent = `${f.label} loaded into editor — click Apply & regenerate piece`;
      state.lastValidation = { ok: true, message: 'Fixture loaded into editor (not yet applied).' };
      renderValidation();
    };

    // Recipe file import + drop
    const loadRecipeFile = async (file) => {
      try {
        const text = await readFileText(file);
        $('es-recipe-text').value = text;
        $('es-recipe-file-name').textContent = `source file: ${file.name}`;
        try {
          const parsed = JSON.parse(text);
          const id = String(parsed.id || '').replace(/^.*[.:]/, '').replace(/[^a-zA-Z0-9_]/g, '_');
          if (!$('es-slot-input').value.trim()) $('es-slot-input').value = id || 'piece';
        } catch (_) { /* validation handled on apply */ }
        state.lastValidation = { ok: true, message: `Loaded recipe file '${file.name}' into editor (not yet applied).` };
        renderValidation();
      } catch (err) {
        toast(`Recipe file read failed: ${err.message}`, true);
      }
    };
    $('es-recipe-file-btn').onclick = () => $('es-recipe-file').click();
    $('es-recipe-file').onchange = async (ev) => {
      const file = ev.target.files?.[0];
      if (file) await loadRecipeFile(file);
      ev.target.value = '';
    };
    bindDropZone('es-recipe-drop', loadRecipeFile);
    // Also allow drop directly on textarea
    const ta = $('es-recipe-text');
    ta.addEventListener('dragover', (ev) => ev.preventDefault());
    ta.addEventListener('drop', async (ev) => {
      ev.preventDefault();
      const file = ev.dataTransfer?.files?.[0];
      if (file) await loadRecipeFile(file);
    });

    // Character config import + drop
    const loadCharacterFile = async (file) => {
      try {
        const text = await readFileText(file);
        await handleCharacterImportText(text, file.name);
      } catch (err) {
        toast(`Character config read failed: ${err.message}`, true);
      }
    };
    $('es-character-file-btn').onclick = () => $('es-character-file').click();
    $('es-character-file').onchange = async (ev) => {
      const file = ev.target.files?.[0];
      if (file) await loadCharacterFile(file);
      ev.target.value = '';
    };
    bindDropZone('es-character-drop', loadCharacterFile);

    // Assembly save/load
    $('es-save-assembly-btn').onclick = handleSaveAssembly;
    $('es-refresh-assemblies-btn').onclick = refreshAssemblies;
    $('es-load-assembly-btn').onclick = async () => {
      const id = $('es-assembly-list').value;
      if (!id) { toast('No saved assembly selected', true); return; }
      await handleLoadAssemblyBody({ id }, `'${id}'`);
    };
    const loadAssemblyFile = async (file) => {
      try {
        const text = await readFileText(file);
        let body;
        try { body = JSON.parse(text); } catch (err) { throw new Error(`assembly JSON parse failed: ${err.message}`); }
        await handleLoadAssemblyBody(body, `'${file.name}'`);
      } catch (err) {
        $('es-assembly-status').textContent = `Assembly import failed; previous assembly preserved: ${err.message}`;
        toast(`Assembly import failed: ${err.message}`, true);
      }
    };
    $('es-load-assembly-file-btn').onclick = () => $('es-load-assembly-file').click();
    $('es-load-assembly-file').onchange = async (ev) => {
      const file = ev.target.files?.[0];
      if (file) await loadAssemblyFile(file);
      ev.target.value = '';
    };
    bindDropZone('es-assembly-drop', loadAssemblyFile);
  }

  async function main() {
    if (!setupViewer()) return;
    bindUi();
    try {
      await reloadPreview();
      const q = new URLSearchParams(window.location.search);
      if (q.get('clip') && state.clips.some((c) => c.id === q.get('clip'))) await selectClip(q.get('clip'));
      if (q.get('time')) state.time = clamp(Number(q.get('time')) || 0, 0, state.clip?.duration_s || 1);
      if (q.get('paused') === '1') { state.playing = false; $('es-play-btn').textContent = 'Play'; }
      if (q.get('clay') === '1') $('es-clay-btn').click();
      if (q.get('wire') === '1') $('es-wire-btn').click();
      if (q.get('bodymask') === '1') $('es-bodymask-btn').click();
      if (q.get('view')) setView(q.get('view'));
      if (q.get('slot') && state.pieces.has(q.get('slot'))) selectPiece(q.get('slot'));
      refreshOverlays();
      window.__equipmentStudio = {
        state,
        setView,
        selectClip,
        selectPiece,
        applyPieceToScene,
        refreshOverlays,
        reloadPreview,
        focusSelected,
      };
      requestAnimationFrame(loop);
    } catch (err) {
      $('es-loading').hidden = true;
      $('es-webgl-error').hidden = false;
      $('es-webgl-error').textContent = `Failed to load Equipment Studio: ${err.message || err}`;
      toast(String(err.message || err), true);
    }
  }

  window.addEventListener('DOMContentLoaded', main);
})();
