/* Asset Generator — deterministic procedural recipe preview/export.
 * Rust owns recipe resolution, anatomical fitting, geometry, validation and
 * persistence; the browser only renders the generated mesh locally and submits
 * recipe documents to the local structured API. No AI inference or network
 * requests occur outside this localhost Studio origin.
 */
(() => {
  'use strict';
  const $ = (id) => document.getElementById(id);
  const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
  const clone = (v) => JSON.parse(JSON.stringify(v));
  const COLORS = { bg: '#0b0f14', clay: '#a6a8aa', clayRough: 0.72 };

  const state = {
    catalog: null,
    templateId: null,
    recipe: null,
    output: null,
    saved: [],
    busy: false,
    generateTimer: 0,
    viewer: null,
    scene: null,
    camera: null,
    renderer: null,
    group: null,
    meshes: [],
    checker: null,
    showWire: false,
    showClay: false,
    showUv: false,
    showBones: false,
    showPivots: false,
    showWeights: false,
    showAttachments: false,
    rigOverlay: null,
    loadedTextures: new Map(),
    cam: { yaw: 0.45, pitch: 0.12, dist: 3.0, target: new THREE.Vector3(0, 0.95, 0) },
    dragging: null,
    recipeText: '',
    requestSeq: 0,
    ready: false,
  };

  function toast(message, isError = false) {
    const el = $('studio-toast');
    if (!el) return;
    el.textContent = message;
    el.hidden = false;
    el.classList.toggle('error', !!isError);
    clearTimeout(toast._timer);
    toast._timer = setTimeout(() => { el.hidden = true; }, 2800);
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

  function showError(message) {
    $('ag-error').textContent = message || '';
  }

  function formatBytes(bytes) {
    const n = Number(bytes) || 0;
    if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MiB (${n} bytes)`;
    if (n >= 1024) return `${(n / 1024).toFixed(1)} KiB (${n} bytes)`;
    return `${n} bytes`;
  }

  function normalizeImportedText(rawText) {
    const text = String(rawText ?? '');
    // Support re-importing our JSON export wrapper without losing the exact
    // embedded recipe text. Pure recipe JSON is returned byte-for-byte.
    try {
      const parsed = JSON.parse(text);
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        if (typeof parsed.recipe_text === 'string' && parsed.recipe_text.length > 0) {
          return parsed.recipe_text;
        }
        if (parsed.recipe && typeof parsed.recipe === 'object' && !Array.isArray(parsed.recipe) && !('materials' in parsed)) {
          return JSON.stringify(parsed.recipe, null, 2);
        }
      }
    } catch (_) {
      // Keep malformed input untouched so the server returns precise syntax diagnostics.
    }
    return text;
  }

  function clearDiagnostics() {
    const host = $('ag-diagnostics');
    if (host) host.replaceChildren();
    const errEl = $('ag-error');
    if (errEl) errEl.replaceChildren();
  }

  function renderDiagnostics(validation, fallbackMessage = '') {
    const host = $('ag-diagnostics');
    host.replaceChildren();
    const diagnostics = Array.isArray(validation?.diagnostics) ? validation.diagnostics : [];
    const summary = validation?.message || fallbackMessage || '';
    if (!diagnostics.length && summary) {
      const card = document.createElement('div');
      card.className = 'ag-diagnostic';
      const msg = document.createElement('div');
      msg.className = 'ag-diag-message';
      msg.textContent = summary;
      card.appendChild(msg);
      host.appendChild(card);
    }
    for (const d of diagnostics.slice(0, 40)) {
      const card = document.createElement('div');
      card.className = 'ag-diagnostic';
      const head = document.createElement('div');
      head.className = 'ag-diag-head';
      const category = String(d.category || validation?.category || 'validation').replace(/_/g, ' ');
      const parts = [category];
      if (d.component) parts.push(`component ${d.component}`);
      if (d.path) parts.push(d.path);
      head.textContent = parts.join(' · ');
      card.appendChild(head);
      const msg = document.createElement('div');
      msg.className = 'ag-diag-message';
      msg.textContent = d.message || '';
      card.appendChild(msg);
      if (d.line != null) {
        const meta = document.createElement('div');
        meta.className = 'ag-diag-meta';
        meta.textContent = `line ${d.line}, column ${d.column ?? '?'}${d.offset != null ? `, offset ${d.offset}` : ''}`;
        card.appendChild(meta);
      }
      if (d.rejected_value !== undefined && d.rejected_value !== null) {
        const meta = document.createElement('div');
        meta.className = 'ag-diag-meta';
        meta.textContent = `rejected value: ${JSON.stringify(d.rejected_value)}`;
        card.appendChild(meta);
      }
      if (Array.isArray(d.supported_alternatives) && d.supported_alternatives.length) {
        const meta = document.createElement('div');
        meta.className = 'ag-diag-meta';
        meta.textContent = `supported alternatives: ${d.supported_alternatives.join(', ')}`;
        card.appendChild(meta);
      }
      if (d.excerpt) {
        const pre = document.createElement('pre');
        pre.className = 'ag-syntax-excerpt';
        pre.textContent = d.excerpt;
        card.appendChild(pre);
      }
      if (d.hint) {
        const hint = document.createElement('div');
        hint.className = 'ag-diag-hint';
        hint.textContent = d.hint;
        card.appendChild(hint);
      }
      host.appendChild(card);
    }
    if (diagnostics.length > 40) {
      const more = document.createElement('div');
      more.className = 'hint';
      more.textContent = `… ${diagnostics.length - 40} more diagnostic(s) omitted from the editor view.`;
      host.appendChild(more);
    }
    const errEl = $('ag-error');
    errEl.replaceChildren();
    if (summary) {
      const msg = document.createElement('div');
      msg.textContent = summary;
      errEl.appendChild(msg);
    } else if (diagnostics.length) {
      const msg = document.createElement('div');
      msg.textContent = 'Recipe validation failed.';
      errEl.appendChild(msg);
    }
    if (state.output) {
      const note = document.createElement('div');
      note.className = 'ag-error-note';
      note.textContent = 'Previous successfully generated preview retained.';
      errEl.appendChild(note);
    }
  }

  function validationFromError(data, fallbackMessage) {
    if (data?.validation) return data.validation;
    const error = data?.error || {};
    return {
      status: 'invalid',
      category: error.category || null,
      message: error.message || fallbackMessage || 'Recipe validation failed.',
      diagnostics: Array.isArray(error.diagnostics) ? error.diagnostics : [],
    };
  }

  async function ingestText(rawText, opts = {}) {
    const text = normalizeImportedText(rawText);
    const seq = ++state.requestSeq;
    clearDiagnostics();
    $('ag-json-status').textContent = opts.sourceName
      ? `Validating ${opts.sourceName} (${formatBytes(text.length)})…`
      : 'Validating recipe…';
    try {
      const res = await fetch('/api/asset-generator/generate', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: text,
      });
      const raw = await res.text();
      let data = null;
      try { data = raw ? JSON.parse(raw) : null; } catch (_) { data = null; }
      if (seq !== state.requestSeq) return false;
      if (!res.ok) {
        const validation = validationFromError(data, `HTTP ${res.status}`);
        renderDiagnostics(validation, validation.message || `HTTP ${res.status}`);
        if (opts.putInEditorOnError !== false) $('ag-recipe-json').value = text;
        $('ag-json-status').textContent =
          `Rejected (${validation.category || 'validation'})${opts.sourceName ? ` · ${opts.sourceName}` : ''}${state.output ? ' · previous preview retained' : ''}.`;
        return false;
      }
      if (!data || typeof data !== 'object' || !data.validation) {
        throw new Error('server returned an incomplete generation response');
      }
      let recipe = data.recipe;
      if (!recipe) {
        try { recipe = JSON.parse(text); } catch (_) { recipe = null; }
      }
      if (!recipe || typeof recipe !== 'object') throw new Error('generated response did not include a recipe');
      state.recipe = clone(recipe);
      state.recipeText = text;
      state.output = data;
      state.templateId = opts.templateId ?? null;
      if (opts.templateId) $('ag-template-select').value = opts.templateId;
      $('ag-recipe-id').value = state.recipe.id || '';
      $('ag-recipe-json').value = text;
      $('ag-viewport-empty').hidden = true;
      clearDiagnostics();
      buildParameters();
      updateViewerFromOutput();
      renderOutputPanels();
      $('ag-json-status').textContent =
        `Validated & generated${opts.sourceName ? ` from ${opts.sourceName}` : ''} · exact input text preserved (${formatBytes(new Blob([text]).size)}).`;
      return true;
    } catch (err) {
      if (seq === state.requestSeq) {
        renderDiagnostics(null, `Request failed: ${err.message || err}`);
        $('ag-json-status').textContent = `Request failed${state.output ? ' · previous preview retained' : ''}.`;
      }
      return false;
    }
  }

  async function importFile(file) {
    if (!file) return false;
    const maxBytes = Number(state.catalog?.limits?.max_recipe_body_bytes || (4 * 1024 * 1024));
    if (file.size > maxBytes) {
      renderDiagnostics(null, `Import rejected: '${file.name}' is ${formatBytes(file.size)}; maximum supported recipe size is ${formatBytes(maxBytes)}.`);
      $('ag-json-status').textContent = `Import rejected (${file.name}).`;
      return false;
    }
    try {
      const text = await file.text();
      return await ingestText(text, { sourceName: file.name || 'imported JSON file', putInEditorOnError: true });
    } catch (err) {
      renderDiagnostics(null, `Could not read '${file.name}': ${err.message || err}`);
      $('ag-json-status').textContent = `Import failed (${file.name}).`;
      return false;
    }
  }

  function srgbToLinear(v) {
    return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
  }
  function linearToSrgb(v) {
    return v <= 0.0031308 ? v * 12.92 : 1.055 * Math.pow(v, 1 / 2.4) - 0.055;
  }
  function linearToHex(color) {
    return '#' + (color || [0.8, 0.8, 0.8]).slice(0, 3).map((c) => {
      const s = Math.round(clamp(linearToSrgb(Number(c) || 0), 0, 1) * 255);
      return s.toString(16).padStart(2, '0');
    }).join('');
  }
  function hexToLinear(hex) {
    const m = /^#?([0-9a-f]{6})$/i.exec(hex || '');
    if (!m) return [0.8, 0.8, 0.8];
    const n = parseInt(m[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((v) => srgbToLinear(v / 255));
  }

  function makeCheckerTexture() {
    const size = 512;
    const canvas = document.createElement('canvas');
    canvas.width = size; canvas.height = size;
    const ctx = canvas.getContext('2d');
    const tiles = 8;
    for (let y = 0; y < tiles; y++) {
      for (let x = 0; x < tiles; x++) {
        ctx.fillStyle = (x + y) % 2 === 0 ? '#eeeeea' : '#17191d';
        ctx.fillRect(x * size / tiles, y * size / tiles, size / tiles, size / tiles);
      }
    }
    ctx.fillStyle = '#d94a35'; ctx.fillRect(0, 0, 10, size);
    ctx.fillStyle = '#2fb56b'; ctx.fillRect(0, 0, size, 10);
    const tex = new THREE.CanvasTexture(canvas);
    tex.wrapS = THREE.RepeatWrapping;
    tex.wrapT = THREE.RepeatWrapping;
    if ('colorSpace' in tex && THREE.SRGBColorSpace) tex.colorSpace = THREE.SRGBColorSpace;
    tex.needsUpdate = true;
    return tex;
  }

  // Soft procedural sky so metallic maps have something to reflect.
  function makeEnvironment(renderer) {
    const canvas = document.createElement('canvas');
    canvas.width = 256; canvas.height = 128;
    const ctx = canvas.getContext('2d');
    const sky = ctx.createLinearGradient(0, 0, 0, 128);
    sky.addColorStop(0, '#c9d6e4'); sky.addColorStop(0.46, '#8d9aa8');
    sky.addColorStop(0.54, '#4d4a46'); sky.addColorStop(1, '#1c1b1a');
    ctx.fillStyle = sky; ctx.fillRect(0, 0, 256, 128);
    ctx.fillStyle = '#fff4e0'; ctx.fillRect(150, 18, 44, 26);
    ctx.fillStyle = '#dfe9f6'; ctx.fillRect(28, 30, 26, 30);
    const tex = new THREE.CanvasTexture(canvas);
    tex.mapping = THREE.EquirectangularReflectionMapping;
    tex.colorSpace = THREE.SRGBColorSpace;
    const pmrem = new THREE.PMREMGenerator(renderer);
    const env = pmrem.fromEquirectangular(tex).texture;
    pmrem.dispose(); tex.dispose();
    return env;
  }

  function setupViewer() {
    const host = $('ag-viewport');
    if (typeof THREE === 'undefined') {
      $('ag-webgl-error').hidden = false;
      $('ag-webgl-error').textContent = 'Three.js failed to load from the local vendor bundle.';
      return false;
    }
    try {
      const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
      renderer.setClearColor(new THREE.Color(COLORS.bg), 1);
      if ('outputColorSpace' in renderer && THREE.SRGBColorSpace) renderer.outputColorSpace = THREE.SRGBColorSpace;
      if ('toneMapping' in renderer && THREE.ACESFilmicToneMapping) {
        renderer.toneMapping = THREE.ACESFilmicToneMapping;
        renderer.toneMappingExposure = 1.05;
      }
      host.appendChild(renderer.domElement);
      const scene = new THREE.Scene();
      const camera = new THREE.PerspectiveCamera(28, 1, 0.01, 100);
      scene.add(new THREE.HemisphereLight(0xaec7e0, 0x1a1c20, 0.75));
      const key = new THREE.DirectionalLight(0xfff1dc, 2.0);
      key.position.set(2.5, 4.0, 3.5);
      scene.add(key);
      const fill = new THREE.DirectionalLight(0x9bb8e8, 0.85);
      fill.position.set(-3.0, 1.5, 2.5);
      scene.add(fill);
      const rim = new THREE.DirectionalLight(0xffffff, 0.9);
      rim.position.set(0.5, 2.0, -3.0);
      scene.add(rim);
      scene.environment = makeEnvironment(renderer);
      const group = new THREE.Group();
      scene.add(group);
      const rigOverlay = new THREE.Group();
      scene.add(rigOverlay);
      state.rigOverlay = rigOverlay;
      state.renderer = renderer;
      state.scene = scene;
      state.camera = camera;
      state.group = group;
      state.checker = makeCheckerTexture();
      bindViewerPointer(renderer.domElement);
      window.addEventListener('resize', resizeViewer);
      resizeViewer();
      renderViewer();
      return true;
    } catch (err) {
      $('ag-webgl-error').hidden = false;
      $('ag-webgl-error').textContent = `WebGL/Three.js viewer failed: ${err.message || err}`;
      return false;
    }
  }

  function resizeViewer() {
    if (!state.renderer) return;
    const host = $('ag-viewport');
    const w = Math.max(300, host.clientWidth);
    const h = Math.max(240, host.clientHeight);
    state.renderer.setSize(w, h, false);
    state.camera.aspect = w / h;
    state.camera.updateProjectionMatrix();
    renderViewer();
  }

  function bindViewerPointer(dom) {
    dom.addEventListener('pointerdown', (ev) => {
      if (ev.button !== 0) return;
      state.dragging = { x: ev.clientX, y: ev.clientY, yaw: state.cam.yaw, pitch: state.cam.pitch };
      dom.setPointerCapture?.(ev.pointerId);
      dom.classList.add('dragging');
    });
    dom.addEventListener('pointermove', (ev) => {
      if (!state.dragging) return;
      const dx = ev.clientX - state.dragging.x;
      const dy = ev.clientY - state.dragging.y;
      state.cam.yaw = state.dragging.yaw - dx * 0.008;
      state.cam.pitch = clamp(state.dragging.pitch + dy * 0.008, -1.35, 1.35);
      renderViewer();
    });
    const end = (ev) => {
      if (!state.dragging) return;
      state.dragging = null;
      dom.releasePointerCapture?.(ev.pointerId);
      dom.classList.remove('dragging');
    };
    dom.addEventListener('pointerup', end);
    dom.addEventListener('pointercancel', end);
    dom.addEventListener('contextmenu', (ev) => ev.preventDefault());
    dom.addEventListener('wheel', (ev) => {
      ev.preventDefault();
      const factor = Math.exp(ev.deltaY * 0.001);
      state.cam.dist = clamp(state.cam.dist * factor, 0.12, 30);
      renderViewer();
    }, { passive: false });
  }

  function renderViewer() {
    if (!state.renderer) return;
    const { yaw, pitch, dist, target } = state.cam;
    const cp = Math.cos(pitch), sp = Math.sin(pitch);
    const cx = target.x + Math.sin(yaw) * cp * dist;
    const cy = target.y + sp * dist;
    const cz = target.z + Math.cos(yaw) * cp * dist;
    state.camera.position.set(cx, cy, cz);
    state.camera.lookAt(target);
    state.renderer.render(state.scene, state.camera);
  }

  function clearGroup() {
    if (!state.group) return;
    for (const mesh of state.meshes) {
      state.group.remove(mesh);
      mesh.geometry?.dispose?.();
      for (const map of Object.values(mesh.material?.userData?.maps || {})) map?.dispose?.();
      mesh.material?.dispose?.();
    }
    state.meshes = [];
  }

  function makeMaterial(name, def) {
    const material = new THREE.MeshStandardMaterial({
      color: 0xffffff,
      roughness: 0.5,
      metalness: 0.0,
      side: def?.double_sided === false ? THREE.FrontSide : THREE.DoubleSide,
      envMapIntensity: 0.8,
      wireframe: state.showWire,
    });
    material.userData = {
      assetgenMaterial: true,
      name,
      linearColor: (def?.color || [0.8, 0.8, 0.8]).slice(0, 3),
      baseRough: Number(def?.rough ?? 0.5),
      baseMetal: Number(def?.metal ?? 0.0),
      emissive: def?.emissive || null,
      emissiveStrength: Number(def?.emissive_strength ?? 1.0),
      textureSet: def?.texture_set || null,
      maps: null,
    };
    const texDef = def?.texture_set ? state.output?.textures?.[def.texture_set] : null;
    if (texDef && texDef.base_color_data_url) {
      const loader = new THREE.TextureLoader();
      const load = (url, colorSpace) => {
        if (!url) return null;
        // Decoding is asynchronous; redraw as each map arrives.
        const tex = loader.load(url, () => renderViewer());
        tex.flipY = false; // match glTF: V = 0 is the first image row
        tex.anisotropy = 8;
        if (colorSpace && THREE.SRGBColorSpace) tex.colorSpace = colorSpace;
        tex.wrapS = THREE.RepeatWrapping; tex.wrapT = THREE.RepeatWrapping;
        tex.repeat.set(Number(texDef.repeat?.[0] || 1), Number(texDef.repeat?.[1] || 1));
        return tex;
      };
      const maps = {
        base: load(texDef.base_color_data_url, THREE.SRGBColorSpace),
        normal: load(texDef.normal_data_url, null),
        orm: load(texDef.metallic_roughness_data_url, null),
      };
      maps.emission = texDef.masks_emission ? maps.base : null;
      material.userData.maps = maps;
    }
    applyMaterialLook(material);
    return material;
  }

  function applyMaterialLook(material) {
    const info = material.userData || {};
    material.wireframe = state.showWire;
    material.vertexColors = !!state.showWeights;
    material.map = null;
    material.normalMap = null;
    material.roughnessMap = null;
    material.metalnessMap = null;
    material.aoMap = null;
    material.emissiveMap = null;
    material.emissive = new THREE.Color(0x000000);
    material.emissiveIntensity = 1.0;
    if (state.showUv) {
      material.map = state.checker;
      material.color.setRGB(1, 1, 1);
      material.roughness = 0.82;
      material.metalness = 0.0;
    } else if (state.showClay) {
      const c = new THREE.Color(COLORS.clay);
      material.color.copy(c);
      material.roughness = COLORS.clayRough;
      material.metalness = 0.0;
    } else {
      const [r, g, b] = info.linearColor || [0.8, 0.8, 0.8];
      material.color.setRGB(r, g, b);
      material.roughness = Number.isFinite(info.baseRough) ? info.baseRough : 0.5;
      material.metalness = Number.isFinite(info.baseMetal) ? info.baseMetal : 0.0;
      if (info.maps?.base) {
        material.map = info.maps.base;
        material.color.setRGB(1, 1, 1);
        if (info.maps.normal) {
          material.normalMap = info.maps.normal;
          // glTF +Y is image-up while derivative tangents follow +V (as GLTFLoader).
          material.normalScale.set(1, -1);
        }
        if (info.maps.orm) {
          material.roughnessMap = info.maps.orm;
          material.metalnessMap = info.maps.orm;
          material.aoMap = info.maps.orm;
          material.roughness = 1.0;
          material.metalness = 1.0;
        }
      }
      if (info.emissive) {
        material.emissive.setRGB(info.emissive[0], info.emissive[1], info.emissive[2]);
        material.emissiveIntensity = Number.isFinite(info.emissiveStrength) ? info.emissiveStrength : 1.0;
        material.emissiveMap = info.maps?.emission || null;
      }
    }
    material.needsUpdate = true;
  }

  function refreshMaterialLook() {
    for (const mesh of state.meshes) applyMaterialLook(mesh.material);
    renderViewer();
  }

  function clearRigOverlay() {
    const g = state.rigOverlay;
    if (!g) return;
    while (g.children.length) {
      const c = g.children.pop();
      c.geometry?.dispose?.();
      c.material?.dispose?.();
    }
  }

  const JOINT_PALETTE = [0xff595e, 0xffca3a, 0x8ac926, 0x1982c4, 0x6a4c93, 0xff924c, 0x00b4d8, 0xe76f51];

  function rebuildRigOverlays() {
    clearRigOverlay();
    const g = state.rigOverlay;
    const output = state.output;
    const rig = output?.rigging;
    if (!g || !rig) return;
    const joints = rig.joints || [];
    const byName = new Map(joints.map((j) => [j.name, j]));
    if (state.showBones) {
      const pts = [];
      for (const j of joints) {
        if (!j.parent) continue;
        const p = byName.get(j.parent);
        if (!p) continue;
        pts.push(p.rest_m[0], p.rest_m[1], p.rest_m[2], j.rest_m[0], j.rest_m[1], j.rest_m[2]);
      }
      if (pts.length) {
        const geom = new THREE.BufferGeometry();
        geom.setAttribute('position', new THREE.Float32BufferAttribute(pts, 3));
        const mat = new THREE.LineBasicMaterial({ color: 0x39c6ff, depthTest: false, transparent: true, opacity: 0.9 });
        const lines = new THREE.LineSegments(geom, mat);
        lines.renderOrder = 20;
        g.add(lines);
      }
      // Highlight auxiliary joints in amber.
      const auxPts = joints.filter((j) => j.source === 'auxiliary').map((j) => [j.rest_m[0], j.rest_m[1], j.rest_m[2]]);
      if (auxPts.length) {
        const geom = new THREE.BufferGeometry();
        geom.setAttribute('position', new THREE.Float32BufferAttribute(auxPts.flat(), 3));
        const mat = new THREE.PointsMaterial({ color: 0xffa62b, size: 0.045, depthTest: false, sizeAttenuation: true });
        const points = new THREE.Points(geom, mat);
        points.renderOrder = 21;
        g.add(points);
      }
    }
    if (state.showPivots) {
      const pv = (rig.component_rigs || []).filter((c) => Array.isArray(c.pivot_mm)).map((c) => [
        c.pivot_mm[0] * 0.001, c.pivot_mm[1] * 0.001, c.pivot_mm[2] * 0.001,
      ]);
      if (pv.length) {
        const geom = new THREE.BufferGeometry();
        geom.setAttribute('position', new THREE.Float32BufferAttribute(pv.flat(), 3));
        const mat = new THREE.PointsMaterial({ color: 0xff4fd8, size: 0.085, depthTest: false });
        const points = new THREE.Points(geom, mat);
        points.renderOrder = 22;
        g.add(points);
      }
    }
    if (state.showAttachments) {
      for (const comp of output.components || []) {
        const b = comp.bounds_mm;
        if (!Array.isArray(b) || b.length !== 6) continue;
        const dx = (b[3] - b[0]) * 0.001, dy = (b[4] - b[1]) * 0.001, dz = (b[5] - b[2]) * 0.001;
        if (!(dx > 0 && dy > 0 && dz > 0)) continue;
        const box = new THREE.BoxGeometry(dx, dy, dz);
        const edges = new THREE.EdgesGeometry(box);
        box.dispose();
        const line = new THREE.LineSegments(edges, new THREE.LineBasicMaterial({ color: 0x65e572, transparent: true, opacity: 0.45 }));
        line.position.set((b[0] + b[3]) * 0.0005, (b[1] + b[4]) * 0.0005, (b[2] + b[5]) * 0.0005);
        g.add(line);
      }
    }
    renderViewer();
  }

  function fitCameraToOutput() {
    const output = state.output;
    if (!output) return;
    const b = output.validation?.bounds_mm;
    if (!Array.isArray(b) || b.length !== 6 || b.some((v) => !Number.isFinite(v))) {
      state.cam.target.set(0, 0.9, 0);
      state.cam.dist = 3.0;
      return;
    }
    const cx = (b[0] + b[3]) * 0.0005;
    const cy = (b[1] + b[4]) * 0.0005;
    const cz = (b[2] + b[5]) * 0.0005;
    const dx = (b[3] - b[0]) * 0.001;
    const dy = (b[4] - b[1]) * 0.001;
    const dz = (b[5] - b[2]) * 0.001;
    const radius = Math.max(0.05, 0.5 * Math.sqrt(dx * dx + dy * dy + dz * dz));
    state.cam.target.set(cx, cy, cz);
    state.cam.dist = clamp(radius * 4.8 + 0.15, 0.25, 20);
  }

  function updateViewerFromOutput() {
    clearGroup();
    const output = state.output;
    const empty = $('ag-viewport-empty');
    if (!output || !Array.isArray(output.meshes) || output.meshes.length === 0) {
      empty.hidden = false;
      empty.textContent = 'No mesh generated.';
      renderViewer();
      return;
    }
    empty.hidden = true;
    const materials = new Map();
    for (const gm of output.meshes) {
      const positions = new Float32Array(gm.positions_m.length * 3);
      for (let i = 0; i < gm.positions_m.length; i++) {
        positions[i * 3] = gm.positions_m[i][0];
        positions[i * 3 + 1] = gm.positions_m[i][1];
        positions[i * 3 + 2] = gm.positions_m[i][2];
      }
      const normals = new Float32Array(gm.normals.length * 3);
      for (let i = 0; i < gm.normals.length; i++) {
        normals[i * 3] = gm.normals[i][0];
        normals[i * 3 + 1] = gm.normals[i][1];
        normals[i * 3 + 2] = gm.normals[i][2];
      }
      const uvs = new Float32Array(gm.uvs.length * 2);
      for (let i = 0; i < gm.uvs.length; i++) {
        uvs[i * 2] = gm.uvs[i][0];
        uvs[i * 2 + 1] = gm.uvs[i][1];
      }
      const geometry = new THREE.BufferGeometry();
      geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
      geometry.setAttribute('normal', new THREE.BufferAttribute(normals, 3));
      geometry.setAttribute('uv', new THREE.BufferAttribute(uvs, 2));
      geometry.setIndex(new THREE.BufferAttribute(new Uint32Array(gm.indices), 1));
      const mw = output.rigging?.mesh_weights?.[gm.name];
      const colors = new Float32Array(gm.positions_m.length * 3);
      if (mw && Array.isArray(mw.dominant_joints)) {
        for (let i = 0; i < gm.positions_m.length; i++) {
          const j = mw.dominant_joints[i] ?? 0;
          const inf = mw.influence_counts?.[i] ?? 1;
          const base = new THREE.Color(JOINT_PALETTE[j % JOINT_PALETTE.length]);
          if (inf > 1) base.offsetHSL(0, 0, 0.18);
          else base.multiplyScalar(0.8);
          colors[i * 3] = base.r; colors[i * 3 + 1] = base.g; colors[i * 3 + 2] = base.b;
        }
      } else {
        for (let i = 0; i < gm.positions_m.length * 3; i++) colors[i] = 1.0;
      }
      geometry.setAttribute('color', new THREE.BufferAttribute(colors, 3));
      geometry.computeBoundingBox();
      geometry.computeBoundingSphere();
      let material = materials.get(gm.material);
      if (!material) {
        material = makeMaterial(gm.material, output.materials?.[gm.material]);
        materials.set(gm.material, material);
      }
      const mesh = new THREE.Mesh(geometry, material);
      mesh.name = gm.name;
      mesh.frustumCulled = false;
      state.group.add(mesh);
      state.meshes.push(mesh);
    }
    // Keep the user's view while they tweak one recipe; reframe for a new one.
    if (state.framedId !== output.id) {
      state.framedId = output.id;
      fitCameraToOutput();
    }
    rebuildRigOverlays();
    renderViewer();
  }

  function formatNumber(v, digits = 2) {
    return Number.isFinite(Number(v)) ? Number(v).toFixed(digits) : '—';
  }

  function renderOutputPanels() {
    const output = state.output;
    if (!output) return;
    const v = output.validation || {};
    const lines = [];
    lines.push(`status: ${output.status || 'experimental'} · gates pending`);
    lines.push(`triangles: ${v.total_triangles ?? 0} · vertices: ${v.total_vertices ?? 0} · meshes: ${v.meshes ?? 0} · components: ${v.components ?? 0}`);
    if (Array.isArray(v.bounds_mm)) {
      lines.push(`bounds mm: [${v.bounds_mm.map((x) => formatNumber(x, 1)).join(', ')}]`);
    }
    lines.push(`degenerate: ${v.total_degenerate_triangles ?? 0} · nonmanifold edges: ${v.total_nonmanifold_edges ?? 0}`);
    lines.push(`boundary edges: ${v.total_boundary_edges ?? 0} · winding conflicts: ${v.total_winding_conflicts ?? 0}`);
    lines.push(`uv zero-area triangles: ${v.total_uv_zero_area_triangles ?? 0} · nonfinite: ${v.total_nonfinite ?? 0}`);
    if (Array.isArray(v.warnings) && v.warnings.length) {
      lines.push(`warnings: ${v.warnings.slice(0, 8).join(' | ')}${v.warnings.length > 8 ? ' …' : ''}`);
    }
    const valEl = $('ag-validation');
    valEl.textContent = lines.join('\n');
    valEl.classList.toggle('bad', !v.ok);

    const compHost = $('ag-components');
    compHost.replaceChildren();
    for (const comp of output.components || []) {
      const row = document.createElement('div');
      row.className = 'ag-component-row';
      const left = document.createElement('span');
      left.className = 'ag-comp-id';
      const anchor = comp.anchor?.joint || comp.anchor?.region || comp.anchor?.type || 'unbound';
      left.textContent = `${comp.id}${comp.mirrored_from ? ` (mirror ${comp.mirrored_from})` : ''}`;
      left.title = `${comp.geometry_type} · ${anchor} · ${comp.material}`;
      const right = document.createElement('span');
      right.className = 'ag-comp-meta';
      right.textContent = `${comp.triangles} tris · ${comp.vertices} verts · ${anchor}`;
      row.append(left, right);
      compHost.appendChild(row);
    }
    const meta = output.metadata || {};
    const rig = output.rigging;
    const rigLine = rig
      ? `rig: ${rig.contract} · LAS66 ${rig.canonical_joint_count} + aux ${rig.auxiliary_joint_count} · ${rig.component_rigs?.length || 0} components · max ${rig.validation?.max_influences ?? '—'} influences\n`
      : '';
    const texLine = output.textures && Object.keys(output.textures).length
      ? `textures: ${Object.entries(output.textures).map(([k, v]) => `${k}(${v.pattern} ${v.size}px)`).join(', ')}\n`
      : '';
    const prop = meta.prop_report;
    const density = Object.values(prop?.texel_density_px_per_m || {});
    const propLine = prop
      ? `prop budget: ${prop.triangles}/${prop.budget?.max_triangles ?? '∞'} tris · ${formatBytes(prop.texture_bytes)} textures · ${density.length ? `${Math.min(...density)}–${Math.max(...density)} px/m` : 'untextured'}\n`
      : '';
    $('ag-status').textContent =
      `generator: ${meta.generator_version || output.generator_version}\n` +
      `recipe: ${output.id} rev ${output.revision} · sha256 ${(output.recipe_sha256 || '').slice(0, 16)}…\n` +
      `measurements: ${meta.measurements?.asset_pack || '—'} · torso points ${meta.measurements?.torso_points ?? '—'} · topology ${(meta.measurements?.topology_sha256 || '').slice(0, 12)}…\n` +
      texLine + propLine + rigLine;
    $('ag-gates').textContent =
      'Experimental gates pending: MEC fitting / masking / binding · animation · optimization / LOD budget · owner visual acceptance. No promotion to canonical parts.';
    const g = output.gates || {};
    $('ag-summary').textContent =
      `experimental · recipe ${output.id} r${output.revision} · ${v.total_triangles ?? 0} tris · export GLB/OBJ/JSON`;
    const budget = prop?.budget?.max_triangles;
    $('ag-viewport-status').textContent = prop
      ? `${output.name || output.id} · ${prop.triangles}${budget ? ` / ${budget}` : ''} tris · ${prop.textures.length} texture sets, up to ${prop.largest_texture_px} px, ${formatBytes(prop.texture_bytes)}`
      : `${output.name || output.id} · ${output.meshes?.length ?? 0} meshes · ${v.total_triangles ?? 0} tris · bounds in mm (recipe units)`;
    $('ag-status-chip').textContent = `experimental · ${output.category || 'asset'}`;
    $('ag-status-chip').classList.toggle('ag-status-chip-ok', !!v.ok);
  }

  function updateStoreStatus(message) {
    $('ag-store-status').textContent = message || '';
  }

  function renderSavedRecipes() {
    const host = $('ag-recipe-list');
    host.replaceChildren();
    if (!state.saved.length) {
      const empty = document.createElement('p');
      empty.className = 'hint';
      empty.textContent = 'No saved recipes in the local generated store.';
      host.appendChild(empty);
      return;
    }
    for (const item of state.saved) {
      const row = document.createElement('div');
      row.className = 'ag-recipe-item';
      const label = document.createElement('div');
      label.className = 'ag-recipe-name';
      const strong = document.createElement('strong');
      strong.textContent = item.name || item.id;
      const small = document.createElement('small');
      small.textContent = `${item.id} · ${item.category || 'recipe'} · rev ${item.revision ?? '—'}`;
      label.append(strong, small);
      const loadBtn = document.createElement('button');
      loadBtn.type = 'button'; loadBtn.className = 'btn tiny'; loadBtn.textContent = 'Load';
      loadBtn.addEventListener('click', () => loadSavedRecipe(item.id));
      const delBtn = document.createElement('button');
      delBtn.type = 'button'; delBtn.className = 'btn tiny'; delBtn.textContent = 'Delete';
      delBtn.addEventListener('click', () => deleteSavedRecipe(item.id));
      row.append(label, loadBtn, delBtn);
      host.appendChild(row);
    }
  }

  async function reloadStore() {
  try {
    const data = await fetchJson('/api/asset-generator/recipes');
    state.saved = data.recipes || [];
    renderSavedRecipes();
    updateStoreStatus(`${state.saved.length} saved recipe(s) · experimental local store · ${data.store_dir || ''}`);
  } catch (err) {
    updateStoreStatus(`store list failed: ${err.message || err}`);
  }
}

async function loadSavedRecipe(id) {
  try {
    clearDiagnostics();
    showError('');
    const res = await fetch(`/api/asset-generator/recipes/${encodeURIComponent(id)}`);
    const text = await res.text();
    if (!res.ok) {
      let data = null;
      try { data = JSON.parse(text); } catch (_) {}
      throw new Error(data?.error?.message || text || `HTTP ${res.status}`);
    }
    const ok = await ingestText(text, { sourceName: `saved recipe ${id}`, putInEditorOnError: false });
    if (ok) toast(`Loaded saved recipe ${id}`);
  } catch (err) {
    renderDiagnostics(null, `Load failed: ${err.message || err}`);
  }
}

async function deleteSavedRecipe(id) {
  try {
    clearDiagnostics();
    showError('');
    await fetchJson('/api/asset-generator/recipes/delete', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id }),
    });
    toast(`Deleted saved recipe ${id}`);
    await reloadStore();
  } catch (err) {
    renderDiagnostics(null, `Delete failed: ${err.message || err}`);
  }
}

function updateRecipeTextFromObject() {
  if (!state.recipe) return;
  state.recipeText = JSON.stringify(state.recipe, null, 2);
  const editor = $('ag-recipe-json');
  if (document.activeElement !== editor) editor.value = state.recipeText;
  $('ag-recipe-id').value = state.recipe.id || '';
}

function buildParameters() {
  const host = $('ag-params');
  host.replaceChildren();
  const recipe = state.recipe;
  const params = recipe?.parameters || {};
  const values = recipe?.parameter_values || {};
  const entries = Object.entries(params);
  $('ag-variation-btn').disabled = !params.seed;
  if (!entries.length) {
    const p = document.createElement('p');
    p.className = 'hint';
    p.textContent = 'This recipe has no parameter definitions; edit components/sections/boundaries directly in Recipe JSON.';
    host.appendChild(p);
    return;
  }
  const commitParam = (name, value) => {
    if (!state.recipe) return;
    state.recipe.parameter_values = state.recipe.parameter_values || {};
    state.recipe.parameter_values[name] = value;
    updateRecipeTextFromObject();
    $('ag-json-status').textContent = `Parameter '${name}' updated; generating…`;
    scheduleGenerate();
  };
  for (const [name, def] of entries) {
    const row = document.createElement('div');
    row.className = 'ag-param-row';
    const label = document.createElement('label');
    label.textContent = def.label || name;
    label.htmlFor = `ag-param-${name}`;
    const unit = document.createElement('span');
    unit.className = 'ag-param-unit';
    if (def.unit) unit.textContent = `(${def.unit})`;
    label.appendChild(unit);
    let input;
    const current = values[name] ?? def.default;
    if (def.type === 'color') {
      input = document.createElement('input');
      input.type = 'color';
      input.value = linearToHex(current);
      input.addEventListener('input', () => {
        commitParam(name, hexToLinear(input.value));
      });
    } else {
      input = document.createElement('input');
      input.type = 'number';
      input.className = 'text-input';
      if (def.min != null) input.min = def.min;
      if (def.max != null) input.max = def.max;
      input.step = def.step != null ? def.step : (def.type === 'integer' ? 1 : 0.01);
      input.value = Number(current);
      input.addEventListener('input', () => {
        let v = Number(input.value);
        if (!Number.isFinite(v)) return;
        if (def.type === 'integer') v = Math.round(v);
        if (def.min != null) v = Math.max(Number(def.min), v);
        if (def.max != null) v = Math.min(Number(def.max), v);
        commitParam(name, v);
      });
    }
    input.id = `ag-param-${name}`;
    input.title = def.description || '';
    const desc = document.createElement('p');
    desc.className = 'ag-param-desc';
    desc.textContent = def.description || `${name} · default ${JSON.stringify(def.default)}`;
    row.append(label, input, desc);
    host.appendChild(row);
  }
}

function scheduleGenerate() {
  clearTimeout(state.generateTimer);
  state.generateTimer = setTimeout(() => { generate(); }, 180);
}

async function generate() {
  if (!state.recipe) return false;
  const text = state.recipeText || JSON.stringify(state.recipe, null, 2);
  const seq = ++state.requestSeq;
  $('ag-json-status').textContent = 'Generating current recipe…';
  try {
    const res = await fetch('/api/asset-generator/generate', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: text,
    });
    const raw = await res.text();
    let data = null;
    try { data = raw ? JSON.parse(raw) : null; } catch (_) { data = null; }
    if (seq !== state.requestSeq) return false;
    if (!res.ok) {
      const validation = validationFromError(data, `HTTP ${res.status}`);
      renderDiagnostics(validation, validation.message || `HTTP ${res.status}`);
      $('ag-json-status').textContent =
        `Generation rejected (${validation.category || 'validation'})${state.output ? ' · previous preview retained' : ''}.`;
      return false;
    }
    if (!data || typeof data !== 'object' || !data.validation) {
      throw new Error('server returned an incomplete generation response');
    }
    state.output = data;
    $('ag-viewport-empty').hidden = true;
    clearDiagnostics();
    updateViewerFromOutput();
    renderOutputPanels();
    $('ag-json-status').textContent = 'Generated from current recipe.';
    return true;
  } catch (err) {
    if (seq === state.requestSeq) {
      renderDiagnostics(null, `Generation request failed: ${err.message || err}`);
      $('ag-json-status').textContent = `Generation request failed${state.output ? ' · previous preview retained' : ''}.`;
    }
    return false;
  }
}

async function loadTemplate(id) {
  $('ag-load-template-btn').disabled = true;
  try {
    const res = await fetch(`/api/asset-generator/templates/${encodeURIComponent(id)}`);
    const text = await res.text();
    if (!res.ok) {
      let data = null;
      try { data = JSON.parse(text); } catch (_) {}
      throw new Error(data?.error?.message || text || `HTTP ${res.status}`);
    }
    const ok = await ingestText(text, {
      sourceName: `template ${id}`,
      templateId: id,
      putInEditorOnError: false,
    });
    if (ok) toast(`Loaded template ${id}`);
    return ok;
  } catch (err) {
    renderDiagnostics(null, `Template load failed: ${err.message || err}`);
    $('ag-json-status').textContent = `Template load failed${state.output ? ' · previous preview retained' : ''}.`;
    return false;
  } finally {
    $('ag-load-template-btn').disabled = false;
  }
}

async function loadEnvironmentProp(id, route = '/api/asset-generator/environment-props') {
  // Only the latest pick wins when several are made quickly.
  const seq = state.propSeq = (state.propSeq || 0) + 1;
  try {
    const res = await fetch(`${route}/${encodeURIComponent(id)}`);
    const text = await res.text();
    if (seq !== state.propSeq) return false;
    if (!res.ok) {
      let data = null;
      try { data = JSON.parse(text); } catch (_) {}
      throw new Error(data?.error?.message || text || `HTTP ${res.status}`);
    }
    const ok = await ingestText(text, {
      sourceName: `prop ${id}`,
      putInEditorOnError: false,
    });
    if (ok) toast(`Loaded prop ${id}`);
    return ok;
  } catch (err) {
    renderDiagnostics(null, `Environment prop load failed: ${err.message || err}`);
    $('ag-json-status').textContent =
      `Environment prop load failed${state.output ? ' · previous preview retained' : ''}.`;
    return false;
  }
}

async function applyRecipeJson() {
  const text = $('ag-recipe-json').value;
  return ingestText(text, { sourceName: 'editor', putInEditorOnError: false });
}

function formatRecipeJson() {
  const text = $('ag-recipe-json').value;
  try {
    const parsed = JSON.parse(text);
    const pretty = JSON.stringify(parsed, null, 2);
    $('ag-recipe-json').value = pretty;
    $('ag-json-status').textContent = 'Formatted in editor; choose Apply JSON & generate to validate and update the preview.';
    clearDiagnostics();
  } catch (err) {
    $('ag-json-status').textContent = 'Format JSON failed; choose Apply JSON & generate for line/column diagnostics.';
    renderDiagnostics(null, 'Format JSON failed: the editor text is not valid JSON. Use Apply JSON & generate for detailed syntax diagnostics.');
  }
}

async function saveCurrentRecipe() {
  const text = state.recipeText || (state.recipe ? JSON.stringify(state.recipe, null, 2) : '');
  if (!text) return;
  try {
    clearDiagnostics();
    const res = await fetch('/api/asset-generator/recipes', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: text,
    });
    const raw = await res.text();
    let result = null;
    try { result = raw ? JSON.parse(raw) : null; } catch (_) {}
    if (!res.ok) {
      const validation = validationFromError(result, `HTTP ${res.status}`);
      renderDiagnostics(validation, validation.message || `HTTP ${res.status}`);
      return;
    }
    updateStoreStatus(`Saved ${result.id} · ${result.validation_ok ? 'validation ok' : 'validation warnings'} · ${result.recipe_sha256?.slice(0, 12)}…`);
    toast(`Saved ${result.id} locally (experimental)`);
    await reloadStore();
  } catch (err) {
    renderDiagnostics(null, `Save failed: ${err.message || err}`);
  }
}

function downloadBlob(blob, filename) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url; a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

async function exportRecipe(format) {
  if (!state.recipe) return;
  const text = state.recipeText || JSON.stringify(state.recipe, null, 2);
  try {
    clearDiagnostics();
    const res = await fetch(`/api/asset-generator/export?format=${encodeURIComponent(format)}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: text,
    });
    if (!res.ok) {
      const raw = await res.text().catch(() => '');
      let data = null;
      try { data = raw ? JSON.parse(raw) : null; } catch (_) {}
      const validation = validationFromError(data, raw || `export HTTP ${res.status}`);
      renderDiagnostics(validation, validation.message || raw || `export HTTP ${res.status}`);
      return;
    }
    const blob = await res.blob();
    const disposition = res.headers.get('Content-Disposition') || '';
    const match = /filename="([^"]+)"/.exec(disposition);
    const fallback = `${String(state.recipe.id || 'asset').replace(/[^a-zA-Z0-9_.-]/g, '_')}.${format}`;
    downloadBlob(blob, match ? match[1] : fallback);
    toast(`Exported ${format.toUpperCase()} (${blob.size} bytes)`);
  } catch (err) {
    renderDiagnostics(null, `Export failed: ${err.message || err}`);
  }
}

function downloadRecipeJson() {
  if (!state.recipe) return;
  const text = state.recipeText || JSON.stringify(state.recipe, null, 2);
  const blob = new Blob([text], { type: 'application/json' });
  downloadBlob(blob, `${String(state.recipe.id || 'recipe').replace(/[^a-zA-Z0-9_.-]/g, '_')}.json`);
}

function setCameraPreset(name) {
  if (name === 'front') { state.cam.yaw = 0; state.cam.pitch = 0.07; }
  else if (name === 'side') { state.cam.yaw = Math.PI / 2; state.cam.pitch = 0.07; }
  else if (name === 'back') { state.cam.yaw = Math.PI; state.cam.pitch = 0.07; }
  else if (name === 'three') { state.cam.yaw = 28 * Math.PI / 180; state.cam.pitch = 0.10; }
  else if (name === 'fit') { fitCameraToOutput(); }
  if (name !== 'fit') fitCameraToOutput();
  renderViewer();
}

async function loadCatalog() {
  const catalog = await fetchJson('/api/asset-generator/catalog');
  state.catalog = catalog;
  const select = $('ag-template-select');
  select.replaceChildren();
  for (const tpl of catalog.templates || []) {
    const option = document.createElement('option');
    option.value = tpl.id;
    option.textContent = `${tpl.name || tpl.id} (${tpl.category || 'asset'})`;
    select.appendChild(option);
  }
  const envSelect = $('ag-env-prop-select');
  if (envSelect) {
    envSelect.replaceChildren();
    const placeholder = document.createElement('option');
    placeholder.value = '';
    placeholder.textContent = 'Choose a prop…';
    envSelect.appendChild(placeholder);
    const registered = catalog.collections || [];
    const props = [];
    for (const collection of registered) {
      const route = collection.recipe_endpoint
        ? collection.recipe_endpoint.replace(/\/\{id\}$/, '')
        : `/api/asset-generator/collections/${collection.slug}/recipes`;
      for (const prop of collection.assets || []) {
        props.push({ prop, route, group: collection.label || collection.collection });
      }
    }
    if (!registered.length) {
      for (const prop of catalog.environment_props || []) {
        props.push({ prop, route: '/api/asset-generator/environment-props', group: 'Environment props' });
      }
    }
    let groupEl = null;
    for (const { prop, route, group } of props) {
      if (groupEl?.label !== group) {
        groupEl = document.createElement('optgroup');
        groupEl.label = group;
        envSelect.appendChild(groupEl);
      }
      const option = document.createElement('option');
      option.value = prop.id;
      option.dataset.route = route;
      option.textContent = `${String(prop.asset_number ?? '').padStart(2, '0')} · ${prop.name} (${prop.category_code || prop.category || 'env'})`;
      groupEl.appendChild(option);
    }
    const envCount = props.length;
    const envNote = $('ag-env-prop-note');
    if (envNote) {
      envNote.textContent = envCount
        ? `${envCount} props, experimental. Pick one to load it, then adjust its parameters or JSON and export GLB. The medieval kit is textured and stays under 300 triangles per prop.`
        : 'Environment prop recipes are not available in this checkout.';
    }
  }
  const m = catalog.measurement || {};
  $('ag-measurement-note').textContent =
    `Current canonical body: ${m.asset_pack || '—'} · topology ${(m.topology_sha256 || '').slice(0, 12)}… · torso points ${m.torso_points ?? '—'} · derived from current Studio body`;
  $('ag-gates').textContent =
    'Generated assets remain experimental until MEC fitting/masking/binding, animation, optimization and owner visual acceptance gates pass.';
  if ((catalog.templates || []).length) {
    select.value = catalog.templates[0].id;
    await loadTemplate(select.value);
  }
  await reloadStore();
}

function bindRecipeImport() {
  const fileInput = $('ag-import-file');
  $('ag-import-file-btn').addEventListener('click', () => {
    fileInput.value = '';
    fileInput.click();
  });
  fileInput.addEventListener('change', () => {
    const files = fileInput.files ? Array.from(fileInput.files) : [];
    const file = files[0];
    fileInput.value = '';
    if (file) importFile(file);
  });
  const app = $('ag-app');
  const zone = $('ag-recipe-drop');
  const hasFiles = (ev) => Array.from(ev.dataTransfer?.types || []).includes('Files');
  const dragOver = (ev) => {
    if (!hasFiles(ev)) return;
    ev.preventDefault();
    if (ev.dataTransfer) ev.dataTransfer.dropEffect = 'copy';
    zone.classList.add('ag-drop-active');
  };
  const dragLeave = (ev) => {
    if (!hasFiles(ev)) return;
    const target = ev.relatedTarget;
    if (target && app.contains(target)) return;
    zone.classList.remove('ag-drop-active');
  };
  const drop = (ev) => {
    if (!hasFiles(ev)) return;
    ev.preventDefault();
    ev.stopPropagation();
    zone.classList.remove('ag-drop-active');
    const files = ev.dataTransfer?.files ? Array.from(ev.dataTransfer.files) : [];
    if (!files.length) return;
    const file = files.find((f) => /\.json$/i.test(f.name) || (f.type || '').toLowerCase().includes('json')) || files[0];
    importFile(file);
  };
  app.addEventListener('dragenter', dragOver);
  app.addEventListener('dragover', dragOver);
  app.addEventListener('dragleave', dragLeave);
  app.addEventListener('drop', drop);
}

function bindUi() {
  $('ag-template-select').addEventListener('change', (ev) => {
    if (ev.target.value) loadTemplate(ev.target.value);
  });
  $('ag-load-template-btn').addEventListener('click', () => {
    const id = $('ag-template-select').value;
    if (id) loadTemplate(id);
  });
  const loadSelectedProp = () => {
    const select = $('ag-env-prop-select');
    const id = select.value;
    if (!id) return;
    const route = select.selectedOptions[0]?.dataset.route || '/api/asset-generator/environment-props';
    loadEnvironmentProp(id, route);
  };
  $('ag-env-prop-select').addEventListener('change', loadSelectedProp);
  $('ag-load-env-btn').addEventListener('click', loadSelectedProp);
  $('ag-variation-btn').addEventListener('click', () => {
    const seed = $('ag-param-seed');
    if (!seed) return;
    seed.value = Number(seed.value) >= Number(seed.max || Infinity) ? seed.min || 1 : Number(seed.value) + 1;
    seed.dispatchEvent(new Event('input'));
  });
  $('ag-generate-btn').addEventListener('click', () => generate());
  $('ag-recipe-id').addEventListener('input', (ev) => {
    if (!state.recipe) return;
    state.recipe.id = ev.target.value.trim();
    state.recipeText = JSON.stringify(state.recipe, null, 2);
  });
  $('ag-apply-json-btn').addEventListener('click', applyRecipeJson);
  $('ag-refresh-json-btn').addEventListener('click', formatRecipeJson);
  $('ag-download-recipe-btn').addEventListener('click', downloadRecipeJson);
  $('ag-save-btn').addEventListener('click', saveCurrentRecipe);
  $('ag-reload-store-btn').addEventListener('click', reloadStore);
  $('ag-export-glb-btn').addEventListener('click', () => exportRecipe('glb'));
  $('ag-export-obj-btn').addEventListener('click', () => exportRecipe('obj'));
  $('ag-export-json-btn').addEventListener('click', () => exportRecipe('json'));
  $('ag-show-wire').addEventListener('change', (ev) => { state.showWire = ev.target.checked; refreshMaterialLook(); });
  $('ag-show-clay').addEventListener('change', (ev) => { state.showClay = ev.target.checked; refreshMaterialLook(); });
  $('ag-show-uv').addEventListener('change', (ev) => { state.showUv = ev.target.checked; refreshMaterialLook(); });
  $('ag-show-bones').addEventListener('change', (ev) => { state.showBones = ev.target.checked; rebuildRigOverlays(); });
  $('ag-show-pivots').addEventListener('change', (ev) => { state.showPivots = ev.target.checked; rebuildRigOverlays(); });
  $('ag-show-weights').addEventListener('change', (ev) => { state.showWeights = ev.target.checked; refreshMaterialLook(); });
  $('ag-show-attachments').addEventListener('change', (ev) => { state.showAttachments = ev.target.checked; rebuildRigOverlays(); });
  document.querySelectorAll('[data-ag-camera]').forEach((btn) => {
    btn.addEventListener('click', () => setCameraPreset(btn.dataset.agCamera));
  });
  bindRecipeImport();
}

async function init() {
  bindUi();
  if (setupViewer()) {
    renderViewer();
  }
  try {
    await loadCatalog();
    state.ready = true;
  } catch (err) {
    renderDiagnostics(null, `Asset Generator initialization failed: ${err.message || err}`);
    $('ag-viewport-empty').textContent = 'Asset Generator failed to initialize.';
  }
  if (state.output) updateViewerFromOutput();
  renderViewer();
}

window.assetGenerator = {
  isReady: () => !!state.ready,
  getState: () => ({
    templateId: state.templateId,
    recipe: state.recipe,
    recipeText: state.recipeText,
    outputSummary: state.output ? {
      id: state.output.id,
      triangles: state.output.validation?.total_triangles,
      vertices: state.output.validation?.total_vertices,
      valid: state.output.validation?.ok,
    } : null,
    diagnostics: Array.from(document.querySelectorAll('#ag-diagnostics .ag-diagnostic')).map((el) => el.textContent),
    rigging: state.output?.rigging ? {
      contract: state.output.rigging.contract,
      canonical_joints: state.output.rigging.canonical_joint_count,
      auxiliary_joints: state.output.rigging.auxiliary_joint_count,
      components: state.output.rigging.component_rigs?.length,
      max_influences: state.output.rigging.validation?.max_influences,
    } : null,
    textures: state.output?.textures ? Object.keys(state.output.textures) : [],
    saved: state.saved,
  }),
  getOutput: () => state.output,
  loadTemplate: (id) => loadTemplate(id),
  importText: (text, opts) => ingestText(text, opts || {}),
  generate: () => generate(),
  setCamera: (name) => setCameraPreset(name),
};

if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
else init();

})();
