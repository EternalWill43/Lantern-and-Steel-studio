/* Combat layers panel: LOCOMOTION / ACTION / AIM preview with mouse look.
 *
 * All pose logic lives in pose_compose.js (mirrored from
 * crates/pose-compose/src/layers.rs). This file only feeds input to it and
 * draws the controls. Clips and the model are fetched once; playback makes no
 * network requests and moves no game actor. */
(function () {
  'use strict';
  const Q = window.LASPoseCompose;
  const host = window.animationStudioHost;
  const { studio } = host;
  const $ = (id) => document.getElementById(id);
  const clone = (v) => JSON.parse(JSON.stringify(v));
  const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
  const el = (tag, props = {}, ...children) => {
    const node = document.createElement(tag);
    const { style, ...rest } = props;
    Object.assign(node, rest);
    if (style) node.style.cssText = style;
    node.append(...children);
    return node;
  };
  const COLORS = { locomotion: '#5fb36a', arm_carriage: '#c9c36a', torso: '#d8a24a', off_hand: '#4aa8d8', main_hand: '#d8604a', aim: '#b98be0' };
  const color = (id) => COLORS[id] || '#9fb3c8';
  const KEYS = {
    Digit1: 'attack_light', Digit2: 'attack_heavy', Digit3: 'attack_thrust',
    Digit4: 'shield_bash', Digit5: 'parry', Digit6: 'block_hit',
  };
  const MOVES = { KeyW: [0, 1], KeyS: [0, -1], KeyA: [-1, 0], KeyD: [1, 0] };
  const PREVIEW = '__clip_preview';

  const L = {
    data: null, shipped: null, model: null, active: false,
    rt: null, mode: 'live', speed: 1, camera: 'follow', carry: 0,
    held: new Set(), block: false, stance: true, pending: null, look: [0, 0],
    seq: null, seqTime: 0, seqStep: 0, seqPlaying: false, seqMove: null,
    clip: null, work: null, backup: null, editLayer: 'off_hand', lastUi: 0, dragging: false,
  };
  const view = $('studio-viewport');
  const locked = () => document.pointerLockElement === view;

  /** Masks and buffers, rebuilt when the model or the fitted skeleton changes. */
  function work() {
    // Arm angles measured for this body replace the reference ones, once.
    const arms = studio.armTurns;
    if (arms && L.armsFrom !== arms) {
      L.armsFrom = arms;
      L.model.arm_carriage = clone(arms.arm_carriage);
      L.work = null;
      syncJson();
    }
    if (L.work && L.workBind === studio.bind) return L.work;
    const joints = studio.bind.joints;
    L.workBind = studio.bind;
    L.work = Q.layerWork(L.model, {
      joints: L.data.joints,
      parents: joints.map((j) => (j.parentIndex >= 0 ? j.parentIndex : null)),
      bind_local_rotations: joints.map((j) => j.bindLocalQ),
    });
    const n = joints.length;
    // Fixed views in the nested shape the shared renderer reads.
    L.view = { rotations: Array.from({ length: n }, () => [0, 0, 0, 1]), translations: Array.from({ length: n }, () => [0, 0, 0]) };
    L.claims = new Array(n).fill(null);
    L.owners = L.model.layers.map((l) => ({ layer_id: l.id, priority: l.priority, order: 0, allow_constraints: true }));
    return L.work;
  }

  async function load() {
    if (L.data) return;
    const r = await fetch('/api/studio/layers');
    if (!r.ok) throw new Error(`/api/studio/layers HTTP ${r.status}`);
    L.data = await r.json();
    L.shipped = clone(L.data.model);
    L.model = clone(L.data.model);
    renderAll();
  }

  // ---------- Mode ----------
  async function enter() {
    if (L.active) return;
    await load();
    if (studio.interactive?.active) $('interactive-toggle-btn').click();
    const v = studio.viewer;
    L.backup = {
      parts: [...studio.activeParts], playing: studio.playing,
      cam: { yaw: v.cam.yaw, pitch: v.cam.pitch, dist: v.cam.dist }, target: v.cam.target.clone(),
    };
    studio.playing = false;
    for (const id of ['sword_proxy', 'shield_proxy']) {
      if (studio.partsCatalog.parts.some((p) => p.part_id === id)) host.selectPart(id, true);
    }
    await host.refreshEquipmentAndBind();
    if (!L.grid) {
      L.grid = new THREE.GridHelper(9, 18, 0x4d6478, 0x34465a);
      L.grid.position.y = 0.002;
      v.scene.add(L.grid);
    }
    L.grid.visible = true;
    v.grid.visible = false;
    L.active = true;
    document.body.classList.add('combat-layers');
    restart();
    setCamera(L.camera);
    syncUi(true);
    studio.poseDirty = true;
    host.requestStudioFrame();
  }

  async function exit() {
    if (!L.active) return;
    L.active = false;
    if (document.pointerLockElement) document.exitPointerLock();
    document.body.classList.remove('combat-layers', 'combat-follow');
    const v = studio.viewer;
    L.grid.visible = false;
    v.grid.visible = true;
    Object.assign(v.cam, L.backup.cam);
    v.cam.target.copy(L.backup.target);
    studio.activeParts.clear();
    for (const id of L.backup.parts) studio.activeParts.add(id);
    await host.refreshEquipmentAndBind();
    studio.playing = L.backup.playing;
    host.updateCamera();
    restart();
    renderClips();
    syncUi(true);
    host.evaluateAndRender(true);
  }

  function restart() {
    L.work = null;
    delete L.model.states[PREVIEW];
    L.rt = Q.layerRuntime(L.model);
    L.clip = null;
    L.mode = 'live';
    L.seqPlaying = false;
    L.look = [0, 0];
    L.held.clear();
    L.block = false;
    L.pending = null;
    L.carry = 0;
  }

  // ---------- Input ----------
  function liveInput() {
    const move = [0, 0];
    for (const code of L.held) { move[0] += MOVES[code][0]; move[1] += MOVES[code][1]; }
    const press = L.pending;
    L.pending = null;
    return { move, look: L.look.slice(), block: L.block, stance: L.stance, press };
  }
  function lookBy(dx, dy) {
    const a = L.model.aim;
    L.look[0] += dx * a.sensitivity_deg_per_px;
    L.look[1] = clamp(L.look[1] + dy * a.sensitivity_deg_per_px * (a.invert_pitch ? 1 : -1), -a.max_pitch_down_deg, a.max_pitch_up_deg);
  }
  function goLive() {
    if (L.mode === 'live') return;
    restart();
    renderClips();
    syncUi(true);
  }
  function press(id) { goLive(); L.pending = id; host.requestStudioFrame(); }
  const typing = (e) => {
    const t = e.target;
    return /^(TEXTAREA|SELECT)$/.test(t?.tagName || '') || (t?.tagName === 'INPUT' && !/^(checkbox|range|button)$/.test(t.type));
  };

  window.addEventListener('keydown', (e) => {
    if (!L.active || typing(e) || e.ctrlKey || e.metaKey || e.altKey) return;
    if (MOVES[e.code]) { goLive(); L.held.add(e.code); }
    else if (KEYS[e.code]) { if (!e.repeat) press(KEYS[e.code]); }
    else if (e.code === 'KeyF') { goLive(); L.block = true; }
    else if (e.code === 'KeyC') { if (!e.repeat) { goLive(); L.stance = !L.stance; } }
    else return;
    e.preventDefault();
    e.stopImmediatePropagation();
    syncUi(true);
  }, true);
  window.addEventListener('keyup', (e) => {
    if (!L.active) return;
    if (MOVES[e.code]) L.held.delete(e.code);
    else if (e.code === 'KeyF') L.block = false;
    else return;
    e.stopImmediatePropagation();
    syncUi(true);
  }, true);
  window.addEventListener('blur', () => { L.held.clear(); L.block = false; });
  document.addEventListener('pointerlockchange', () => { if (!locked()) L.block = false; syncUi(true); });

  function bindViewport() {
    // Capture phase on the wrapper, so the orbit controls on the canvas never
    // see events that belong to mouse look.
    view.addEventListener('pointerdown', (e) => {
      if (!L.active || (L.camera === 'orbit' && !locked())) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.button === 2) { goLive(); L.block = true; return; }
      if (e.button !== 0) return;
      if (locked()) { press(e.shiftKey ? 'attack_heavy' : 'attack_light'); return; }
      goLive();
      L.dragging = true;
      // Without pointer lock, dragging still turns the view.
      const lock = view.requestPointerLock?.();
      if (lock?.catch) lock.catch(() => {});
    }, true);
    window.addEventListener('pointermove', (e) => {
      if (!L.active || (!locked() && !L.dragging)) return;
      e.stopPropagation();
      if (L.mode === 'live') lookBy(e.movementX, e.movementY);
    }, true);
    window.addEventListener('pointerup', (e) => {
      if (!L.active) return;
      if (e.button === 2) L.block = false;
      if (e.button === 0) L.dragging = false;
    }, true);
  }

  // ---------- Frame ----------
  function tick(dt) {
    const step = Q.SEQUENCE_DT;
    L.carry = Math.min(L.carry + dt * L.speed, 0.1);
    while (L.carry >= step) {
      L.carry -= step;
      if (L.mode === 'sequence') {
        if (!L.seqPlaying) { L.carry = 0; break; }
        if (L.seqTime >= L.seq.duration_s - 1e-9) seekSequence(0);
        Q.advanceLayers(L.model, L.rt, Q.sequenceInput(L.seq, L.seqStep, L.seqMove), step);
        L.seqStep++;
        L.seqTime = L.seqStep * step;
      } else {
        Q.advanceLayers(L.model, L.rt, liveInput(), step);
        if (L.clip) L.clip.phase = (L.clip.phase + step * L.clip.rate) % 1;
      }
    }
    if (L.camera !== 'orbit') followCamera();
    studio.poseDirty = true;
    host.requestStudioFrame();
  }

  const isNormalGait = (id) => {
    const set = L.model.locomotion.normal;
    return [set.idle_clip_id, set.step_clip_id, ...set.slots.map((s) => s.clip_id)].includes(id);
  };

  /** The pose for this frame, in the shape `solveLocal` expects. */
  function frame() {
    const w = Q.evaluateLayers(work(), L.model, L.data.clips, L.rt);
    if (L.clip?.locomotion) {
      const f = Q.flatClip(L.data.clips, L.clip.id);
      Q.sampleFlat(f, L.clip.phase * f.length, true, w.pose);
      const layer = L.model.layers.find((l) => l.kind === 'carriage' && l.enabled !== false);
      if (layer) {
        const held = isNormalGait(L.clip.id) ? 'arms' : 'guard';
        Q.carryArms(w, L.model.arm_carriage[held], held === 'arms' ? w.carriage : w.guard, layer.weight ?? 1, w.pose.q, 0);
      }
      w.claims.fill(-1);
    }
    for (let j = 0; j < w.n; j++) {
      const q = L.view.rotations[j], t = L.view.translations[j];
      for (let c = 0; c < 4; c++) q[c] = w.pose.q[j * 4 + c];
      for (let c = 0; c < 3; c++) t[c] = w.pose.t[j * 3 + c];
      L.claims[j] = w.claims[j] < 0 ? null : L.owners[w.claims[j]];
    }
    const yaw = L.rt.body_yaw.x;
    const actor = Object.assign(host.actorIdentityJS(), {
      enabled: true, mode: 'mouse_look', yaw_deg: yaw, desired_yaw_deg: yaw, target_source: 'mouse_look',
      rotation_xyzw: Q.quatAxisAngle([0, 0, 1], -yaw * Math.PI / 180), note: 'combat layers preview',
    });
    // Treadmill: the ground slides under a character that stays in view.
    const cell = 0.5, p = L.rt.position;
    L.grid.position.x = p[0] % cell;
    L.grid.position.z = -(p[1] % cell);
    const off = (cfg) => Object.assign({}, cfg, { enabled: false });
    return {
      attention: off(studio.attention), ik: off(studio.ikContact), shield: off(studio.shieldTarget),
      extras: {
        layered: {
          actor,
          comp: {
            pose: L.view, claims: L.claims, conflicts: [], directional: null, locomotion_time_s: L.rt.phase_cycles,
            active_layers: L.model.layers.flatMap((l, i) => (w.activity[i] > 1e-3 ? [{ id: l.id, effective_envelope: w.activity[i] }] : [])),
          },
        },
        contactCorrection: { enabled: false, markers: [] },
        equipmentOverride: Object.assign(host.defaultEquipmentConfig(), { show_sword: true, show_shield: true }),
      },
    };
  }

  /** The authoring gizmos belong to the timeline workflow, not this preview. */
  function afterFrame() {
    const v = studio.viewer;
    for (const g of [v.targetGizmo, v.shieldTargetGizmo, v.wristGizmo, v.jointMarker, v.actorFacingArrow, v.actorFacingAnchor,
      v.movementArrow, v.movementAnchor, v.gazeRay, v.gazeDirectionAnchor]) if (g) g.visible = false;
    syncUi(false);
  }

  function followCamera() {
    const cam = studio.viewer.cam;
    const yaw = L.rt.look_yaw.x * Math.PI / 180, pitch = L.rt.look_pitch.x * Math.PI / 180;
    const front = L.camera === 'front';
    cam.yaw = front ? -yaw : Math.PI - yaw;
    cam.pitch = front ? 0.08 : clamp(0.2 - pitch * 0.75, -0.42, 1.05);
    cam.dist = front ? 3.7 : 4.0;
    const side = front ? 0 : 0.32;
    cam.target.set(-Math.cos(yaw) * side, front ? 0.9 : 1.0, -Math.sin(yaw) * side);
    host.updateCamera();
  }
  function setCamera(mode) {
    L.camera = mode;
    $('cl-camera').value = mode;
    if (mode === 'orbit') {
      const cam = studio.viewer.cam;
      cam.yaw = -0.6; cam.pitch = 0.1; cam.dist = 3.7; cam.target.set(0, 0.9, 0);
      host.updateCamera();
    }
    document.body.classList.toggle('combat-follow', L.active && mode === 'follow');
  }

  // ---------- Sequences and clip preview ----------
  function seekSequence(t) {
    L.seqStep = Math.round(clamp(t, 0, L.seq.duration_s) / Q.SEQUENCE_DT);
    L.seqTime = L.seqStep * Q.SEQUENCE_DT;
    L.rt = Q.runSequence(L.model, L.seq, L.seqMove, L.seqTime);
    studio.poseDirty = true;
    host.requestStudioFrame();
  }
  function selectSequence(id, play, move) {
    const seq = L.model.sequences.find((s) => s.id === id);
    if (!seq) throw new Error(`unknown sequence ${id}`);
    restart();
    L.seq = seq;
    if (move !== undefined) L.seqMove = move;
    L.mode = 'sequence';
    L.seqPlaying = !!play;
    $('cl-sequence').value = id;
    seekSequence(0);
    renderStrip();
    renderClips();
    syncUi(true);
  }
  function previewClip(id) {
    const d = L.data.declarations.find((c) => c.clip_id === id);
    if (!d) throw new Error(`unknown clip ${id}`);
    restart();
    const locomotion = d.drives.includes('locomotion');
    L.mode = 'clip';
    L.clip = { id, locomotion, phase: 0, rate: 1 / d.duration_s };
    const tracks = {};
    if (!locomotion) for (const layer of d.drives) tracks[layer] = { clip_id: id };
    L.model.states[PREVIEW] = { label: `Clip: ${d.label}`, tracks, blend_in_s: 0, stance: 1, move_scale: 1, aim_weight: 1, on: [], next: [] };
    L.rt.history = [{ state: PREVIEW, enter_s: 0, blend_s: 0 }];
    L.rt.stance.x = 1;
    renderClips();
    syncUi(true);
    host.requestStudioFrame();
  }

  // ---------- Panel ----------
  const layerChip = (id) => el('span', { className: 'cl-chip', textContent: id, style: `--chip:${color(id)}` });
  function layerBones(layer) {
    if (layer.kind === 'aim') return L.model.aim.bones.length;
    if (layer.kind === 'carriage') return new Set([...L.model.arm_carriage.arms, ...(L.model.arm_carriage.guard || [])].map((a) => a.joint)).size;
    return Q.layerMask(L.model, layer, L.data.joints).filter((w) => w > 0).length;
  }

  function renderAll() {
    renderLayers(); renderMask(); renderAim(); renderStates(); renderClips(); renderGaits();
    $('cl-sequence').replaceChildren(...L.model.sequences.map((s) => el('option', { value: s.id, textContent: s.label })));
    L.seq = L.model.sequences.find((s) => s.id === L.seq?.id) || L.model.sequences[0] || null;
    if (L.seq) $('cl-sequence').value = L.seq.id;
    renderStrip();
    syncJson();
  }
  function edited() {
    L.work = null;
    syncJson();
    renderStrip();
    studio.poseDirty = true;
    host.requestStudioFrame();
  }

  function renderLayers() {
    const rows = [...L.model.layers].sort((a, b) => b.priority - a.priority).map((layer) => {
      const fixed = layer.kind === 'base';
      const on = el('input', { type: 'checkbox', checked: layer.enabled !== false, disabled: fixed, ariaLabel: `${layer.label} enabled` });
      on.addEventListener('change', () => { layer.enabled = on.checked; edited(); });
      const w = el('input', { type: 'range', min: 0, max: 1, step: 0.01, disabled: fixed, ariaLabel: `${layer.label} weight` });
      w.value = layer.weight ?? 1;
      const label = el('span', { className: 'cl-num', textContent: Number(w.value).toFixed(2) });
      w.addEventListener('input', () => { layer.weight = Number(w.value); label.textContent = layer.weight.toFixed(2); edited(); });
      const live = el('span', { className: 'cl-live mono' });
      live.dataset.layer = layer.id;
      return el('div', { className: 'cl-layer', style: `--chip:${color(layer.id)}`, title: layer.notes || '' },
        el('div', { className: 'cl-layer-head' }, on, el('strong', { textContent: layer.label }),
          el('span', { className: 'cl-kind', textContent: `${layer.kind} · priority ${layer.priority} · ${layerBones(layer)} bones` })),
        el('div', { className: 'cl-layer-row' }, w, label), live);
    });
    $('cl-layers').replaceChildren(...rows);
  }

  function maskRow(name, value, overridden, set) {
    const r = el('input', { type: 'range', min: 0, max: 1, step: 0.05, ariaLabel: `${name} influence` });
    r.value = value;
    const n = el('span', { className: 'cl-num', textContent: Number(value).toFixed(2) + (overridden ? ' *' : '') });
    r.addEventListener('input', () => { n.textContent = Number(r.value).toFixed(2); set(Number(r.value)); edited(); });
    r.addEventListener('change', () => { renderMask(); renderLayers(); });
    return el('div', { className: 'cl-mask-row' }, el('span', { textContent: name }), r, n);
  }
  function renderMask() {
    const layers = L.model.layers.filter((l) => l.kind === 'override' || l.kind === 'additive');
    const pick = $('cl-mask-layer');
    pick.replaceChildren(...layers.map((l) => el('option', { value: l.id, textContent: l.label })));
    const layer = layers.find((l) => l.id === L.editLayer) || layers[0];
    if (!layer) return;
    L.editLayer = pick.value = layer.id;
    $('cl-mask-regions').replaceChildren(...Object.keys(L.model.regions).map((region) =>
      maskRow(region, layer.regions?.[region] ?? 0, false, (v) => { layer.regions = { ...layer.regions, [region]: v }; })));
    const filter = $('cl-mask-filter').value.toLowerCase();
    const mask = Q.layerMask(L.model, layer, L.data.joints);
    $('cl-mask-bones').replaceChildren(...L.data.joints.flatMap((name, j) => {
      const short = name.replace('mixamorig:', '');
      if (filter ? !short.toLowerCase().includes(filter) : /Hand(Thumb|Index|Middle|Ring|Pinky)/.test(short)) return [];
      return [maskRow(short, mask[j], layer.bones?.[name] != null, (v) => { layer.bones = { ...layer.bones, [name]: v }; })];
    }));
  }

  const AIM_FIELDS = [
    ['sensitivity_deg_per_px', 'Degrees per pixel', 0.01], ['look_rate', 'Look smoothing rate (1/s)', 1],
    ['max_yaw_deg', 'Yaw limit (°)', 1], ['max_pitch_up_deg', 'Pitch up limit (°)', 1], ['max_pitch_down_deg', 'Pitch down limit (°)', 1],
    ['turn_start_deg', 'Feet turn after (°)', 1], ['turn_stop_deg', 'Feet stop within (°)', 1], ['turn_rate', 'Turn rate (1/s)', 0.5],
  ];
  function numberInput(obj, key, step, label) {
    const i = el('input', { type: 'number', className: 'text-input', min: 0, step, value: obj[key], ariaLabel: label });
    i.addEventListener('input', () => {
      const v = Number(i.value);
      if (i.value === '' || !Number.isFinite(v) || v < 0) return;
      obj[key] = v;
      edited();
      aimSums();
    });
    return i;
  }
  function aimSums() {
    const sum = (k) => L.model.aim.bones.filter((b) => !b.scale_by_layer).reduce((s, b) => s + b[k], 0);
    $('cl-aim-sum').textContent = `Spine-to-head shares add up to ${(sum('yaw') * 100).toFixed(0)}% of yaw and ${(sum('pitch') * 100).toFixed(0)}% of pitch. At 100% the head turns as far as the mouse look, up to the limits.`;
  }
  function renderAim() {
    const a = L.model.aim;
    const invert = el('input', { type: 'checkbox', checked: !!a.invert_pitch });
    invert.addEventListener('change', () => { a.invert_pitch = invert.checked; edited(); });
    $('cl-aim-fields').replaceChildren(
      ...AIM_FIELDS.map(([k, label, step]) => el('label', { className: 'cl-field' }, el('span', { textContent: label }), numberInput(a, k, step, label))),
      el('label', { className: 'inline-check tight' }, invert, ' Invert pitch'));
    const head = el('tr', {}, ...['Bone', 'Yaw', 'Pitch', 'Max yaw', 'Max pitch', 'Now'].map((t) => el('th', { textContent: t })));
    $('cl-aim-bones').replaceChildren(head, ...a.bones.map((b) => {
      const short = b.joint.replace('mixamorig:', '');
      const now = el('td', { className: 'mono' });
      now.dataset.aim = b.joint;
      const fields = [['yaw', 0.05], ['pitch', 0.05], ['max_yaw_deg', 1], ['max_pitch_deg', 1]];
      return el('tr', { title: b.scale_by_layer ? `Only while the ${b.scale_by_layer} layer is driving` : '' },
        el('td', { textContent: short + (b.scale_by_layer ? ' †' : '') }),
        ...fields.map(([k, step]) => el('td', {}, numberInput(b, k, step, `${short} ${k}`))), now);
    }));
    aimSums();
  }

  function renderStates() {
    $('cl-states').replaceChildren(...Object.entries(L.model.states).filter(([id]) => id !== PREVIEW).map(([id, s]) => {
      const tracks = Object.entries(s.tracks || {}).map(([layer, t]) =>
        el('div', {}, layerChip(layer), el('span', { className: 'mono', textContent: t.clip_id })));
      const go = [...(s.on || []).map((t) => `${t.when}${t.from_s ? ` after ${t.from_s}s` : ''} → ${t.to}`),
        ...(s.next || []).map((t) => `at end, ${t.when} → ${t.to}`)];
      const box = el('details', { className: 'cl-state' },
        el('summary', {}, el('strong', { textContent: id }), ` ${s.label}`),
        ...(tracks.length ? tracks : [el('div', { className: 'hint', textContent: 'No action tracks: locomotion shows through.' })]),
        el('div', { className: 'hint mono', textContent: `${s.duration_s ? `${s.duration_s}s` : 'loops'} · blend in ${s.blend_in_s ?? 0}s · stance ${s.stance ?? 0} · move ×${s.move_scale ?? 1} · aim ×${s.aim_weight ?? 1}${s.face_look ? ' · feet face the look' : ''}` }),
        el('div', { className: 'hint mono cl-pre', textContent: go.join('\n') }));
      box.dataset.state = id;
      return box;
    }));
  }

  function renderClips() {
    if (!L.data) return;
    const groups = new Map();
    for (const d of L.data.declarations) groups.set(d.category, [...(groups.get(d.category) || []), d]);
    $('cl-clips').replaceChildren(...[...groups].flatMap(([name, list]) => [
      el('div', { className: 'field-label rig-gap-6', textContent: name }),
      ...list.map((d) => {
        const playing = L.clip?.id === d.clip_id;
        const b = el('button', { type: 'button', className: 'btn tiny', textContent: playing ? 'Stop' : 'Preview', ariaLabel: `${playing ? 'Stop' : 'Preview'} ${d.label}` });
        b.addEventListener('click', async () => {
          if (L.clip?.id === d.clip_id) { goLive(); return; }
          await enter();
          previewClip(d.clip_id);
        });
        return el('div', { className: 'cl-clip', title: d.notes || '' },
          el('div', {}, el('div', { textContent: d.label }),
            el('div', { className: 'hint mono', textContent: `${d.clip_id} · ${d.duration_s.toFixed(2)}s${d.looped ? ' loop' : ''}` }),
            el('div', {}, ...d.drives.map(layerChip))), b);
      })]));
  }

  function renderGaits() {
    const rows = [el('tr', {}, ...['Set', 'Direction', 'Clip', 'Stride m', 'Speed m/s'].map((t) => el('th', { textContent: t })))];
    for (const set of [L.model.locomotion.normal, L.model.locomotion.guarded]) {
      for (const s of set.slots) {
        rows.push(el('tr', {}, ...[set.label, `${s.angle_deg}°`, s.clip_id, s.stride_m.toFixed(2), s.speed_m_s.toFixed(2)].map((t) => el('td', { textContent: t }))));
      }
    }
    $('cl-gaits').replaceChildren(...rows);
  }

  /** Which state is active across the selected sequence. */
  function renderStrip() {
    if (!L.seq) return;
    const rt = Q.layerRuntime(L.model);
    const steps = Math.round(L.seq.duration_s / Q.SEQUENCE_DT);
    const runs = [];
    for (let i = 0; i < steps; i++) {
      Q.advanceLayers(L.model, rt, Q.sequenceInput(L.seq, i, L.seqMove), Q.SEQUENCE_DT);
      const id = rt.history[rt.history.length - 1].state;
      const last = runs[runs.length - 1];
      if (last?.id === id) last.n++; else runs.push({ id, n: 1 });
    }
    $('cl-strip').replaceChildren(
      ...runs.map((r) => el('span', { textContent: r.id, title: `${r.id}: ${(r.n * Q.SEQUENCE_DT).toFixed(2)}s`, style: `flex:${r.n} 1 0` })),
      el('i', { id: 'cl-strip-head' }));
    $('cl-scrub').max = L.seq.duration_s;
  }

  function cleanModel() {
    const m = clone(L.model);
    delete m.states[PREVIEW];
    return m;
  }
  function syncJson() {
    const t = $('cl-json');
    if (document.activeElement !== t) t.value = JSON.stringify(cleanModel(), null, 2);
  }
  async function applyJson() {
    const status = $('cl-json-status');
    let model;
    try { model = JSON.parse($('cl-json').value); } catch (e) { status.textContent = `Not applied: ${e.message}`; return false; }
    const r = await fetch('/api/studio/layers/validate', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(model) });
    const body = await r.json().catch(() => ({}));
    if (!r.ok || body.errors?.length) {
      status.textContent = `Not applied, the previous model is still running:\n${(body.errors || [body.error?.message || `HTTP ${r.status}`]).join('\n')}`;
      return false;
    }
    L.model = model;
    restart();
    renderAll();
    status.textContent = 'Applied to this session. Download it to keep it.';
    return true;
  }

  const REGION_SHAPES = {
    head: '<circle cx="50" cy="14" r="10"/>',
    spine: '<rect x="37" y="27" width="26" height="36" rx="5"/>',
    pelvis: '<rect x="38" y="65" width="24" height="13" rx="4"/>',
    right_arm: '<path d="M65 29h9l9 42h-9z"/>', left_arm: '<path d="M35 29h-9l-9 42h9z"/>',
    right_leg: '<path d="M51 80h11l2 52h-10z"/>', left_leg: '<path d="M49 80h-11l-2 52h10z"/>',
  };

  function syncUi(force) {
    const now = performance.now();
    if (!force && now - L.lastUi < 90) return;
    L.lastUi = now;
    $('cl-toggle').textContent = L.active ? 'Leave mouse-look preview' : 'Enter mouse-look preview';
    document.querySelectorAll('[data-cl-needs-active]').forEach((n) => { n.disabled = !L.active; });
    $('cl-stance').checked = L.stance;
    $('cl-block').classList.toggle('primary', L.block);
    $('cl-seq-play').textContent = L.mode === 'sequence' && L.seqPlaying ? 'Pause' : 'Play';
    const w = L.work;
    if (!L.active || !w) { $('cl-status').textContent = 'Preview is off.'; return; }
    const doing = {
      live: locked() ? 'mouse captured, Esc to release' : 'click the viewport to capture the mouse',
      sequence: `sequence ${L.seqTime.toFixed(2)}s`,
      clip: `previewing ${L.clip?.id}`,
    }[L.mode];
    const o = w.frame, current = L.rt.history[L.rt.history.length - 1].state;
    const state = L.model.states[current];
    const speed = Math.hypot(L.rt.velocity[0].x, L.rt.velocity[1].x);
    $('cl-status').textContent = [
      doing,
      `state ${current === PREVIEW ? 'clip preview' : current} ${o.state_time_s.toFixed(2)}s · stance ${L.rt.stance.x.toFixed(2)}`,
      `look ${L.rt.look_yaw.x.toFixed(0)}° yaw, ${L.rt.look_pitch.x.toFixed(0)}° pitch · feet ${L.rt.body_yaw.x.toFixed(0)}°`,
      speed > 0.02 ? `travel ${speed.toFixed(2)} m/s toward ${o.travel_direction_deg.toFixed(0)}°` : 'standing',
    ].join('\n');
    L.model.layers.forEach((l, i) => {
      const n = document.querySelector(`[data-layer="${l.id}"]`);
      const clip = state.tracks?.[l.id]?.clip_id;
      const what = clip ? ` · ${clip} ${o.state_time_s.toFixed(2)}s` : l.kind === 'base' ? ` · phase ${L.rt.phase_cycles.toFixed(2)}` : '';
      const arms = l.kind === 'carriage'
        ? L.model.arm_carriage[L.rt.stance.x > 0.5 ? 'guard' : 'arms'].map((a) => ` · ${a.joint.replace('mixamorig:', '')} ${a.out_deg.toFixed(1)}°`).join('') : '';
      if (n) n.textContent = `${(w.activity[i] * 100).toFixed(0)}%${what}${arms}`;
    });
    const aim = {};
    for (const a of w.aim.slice(0, w.aimCount)) aim[L.data.joints[a.joint]] = a;
    document.querySelectorAll('[data-aim]').forEach((n) => {
      const a = aim[n.dataset.aim];
      n.textContent = a ? `${a.yaw_deg.toFixed(0)}/${a.pitch_deg.toFixed(0)}${a.clamped ? ' max' : ''}` : '0/0';
    });
    document.querySelectorAll('[data-state]').forEach((n) => n.classList.toggle('on', n.dataset.state === current));
    // Colour each body region by the layer driving it.
    for (const [region, names] of Object.entries(L.model.regions)) {
      const g = document.querySelector(`[data-region="${region}"]`);
      if (!g) continue;
      const claim = L.claims[L.data.joints.indexOf(names[0])];
      g.style.fill = color(claim ? claim.layer_id : 'locomotion');
    }
    if (L.mode === 'sequence') {
      if (document.activeElement !== $('cl-scrub') || L.seqPlaying) $('cl-scrub').value = L.seqTime;
      const h = $('cl-strip-head');
      if (h) h.style.left = `${(100 * L.seqTime) / L.seq.duration_s}%`;
    }
  }

  function bindPanel() {
    // The fixed views hand the camera over to free orbit.
    document.querySelectorAll('[data-studio-view], #studio-frame-btn').forEach((b) => b.addEventListener('click', () => {
      if (!L.active || L.camera === 'orbit') return;
      const { yaw, pitch, dist } = studio.viewer.cam;
      setCamera('orbit');
      if (b.dataset.studioView) Object.assign(studio.viewer.cam, { yaw, pitch, dist });
      host.updateCamera();
    }));
    $('cl-toggle').addEventListener('click', () => (L.active ? exit() : enter()).catch((e) => { $('cl-status').textContent = e.message; }));
    $('cl-camera').addEventListener('change', (e) => { setCamera(e.target.value); });
    $('cl-speed').addEventListener('input', (e) => { L.speed = Number(e.target.value); $('cl-speed-label').textContent = `${L.speed.toFixed(2)}×`; });
    $('cl-stance').addEventListener('change', (e) => { goLive(); L.stance = e.target.checked; });
    document.querySelectorAll('[data-cl-press]').forEach((b) => b.addEventListener('click', () => press(b.dataset.clPress)));
    $('cl-block').addEventListener('click', () => { goLive(); L.block = !L.block; syncUi(true); });
    $('cl-sequence').addEventListener('change', async (e) => { const id = e.target.value; await enter(); selectSequence(id, true); });
    $('cl-seq-move').addEventListener('change', async (e) => {
      const move = JSON.parse(e.target.value);
      await enter();
      selectSequence($('cl-sequence').value, true, move);
    });
    $('cl-seq-play').addEventListener('click', async () => {
      await enter();
      if (L.mode === 'sequence') { L.seqPlaying = !L.seqPlaying; syncUi(true); } else selectSequence($('cl-sequence').value, true);
    });
    $('cl-scrub').addEventListener('input', async (e) => {
      const t = Number(e.target.value);
      await enter();
      if (L.mode !== 'sequence') selectSequence($('cl-sequence').value, false);
      L.seqPlaying = false;
      seekSequence(t);
      syncUi(true);
    });
    $('cl-mask-layer').addEventListener('change', (e) => { L.editLayer = e.target.value; renderMask(); });
    $('cl-mask-filter').addEventListener('input', renderMask);
    $('cl-mask-clear').addEventListener('click', () => {
      const layer = L.model.layers.find((l) => l.id === L.editLayer);
      if (layer) layer.bones = {};
      renderMask(); renderLayers(); edited();
    });
    $('cl-json-apply').addEventListener('click', applyJson);
    $('cl-json-reset').addEventListener('click', () => {
      L.model = clone(L.shipped);
      L.armsFrom = null;
      restart(); renderAll();
      $('cl-json-status').textContent = 'Back to the shipped model, with the arms measured for this body.';
    });
    $('cl-json-download').addEventListener('click', () => {
      const blob = new Blob([`${JSON.stringify(cleanModel(), null, 2)}\n`], { type: 'application/json' });
      const a = el('a', { href: URL.createObjectURL(blob), download: 'combat_layers_v1.json' });
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    });
  }

  studio.layers = { get active() { return L.active; }, tick, frame, afterFrame };
  $('cl-figure').innerHTML = Object.entries(REGION_SHAPES).map(([id, s]) => `<g data-region="${id}">${s}</g>`).join('');
  bindPanel();
  bindViewport();
  host.waitForReady().then(load).then(() => syncUi(true)).catch((e) => { $('cl-status').textContent = `Combat layers failed to load: ${e.message}`; });

  // Hooks for scripted checks.
  window.combatLayers = {
    load, enter, exit, press, previewClip, selectSequence, seekSequence, goLive, setCamera, applyJson,
    setInput: ({ move, look, block, stance }) => {
      goLive();
      if (move) {
        L.held.clear();
        if (move[1]) L.held.add(move[1] > 0 ? 'KeyW' : 'KeyS');
        if (move[0]) L.held.add(move[0] > 0 ? 'KeyD' : 'KeyA');
      }
      if (look) L.look = look.slice();
      if (block !== undefined) L.block = block;
      if (stance !== undefined) L.stance = stance;
    },
    getState: () => ({
      active: L.active, mode: L.mode, camera: L.camera, look: L.look.slice(), seqTime: L.seqTime,
      runtime: L.rt && clone(L.rt), frame: L.work && clone(L.work.frame),
      aim: L.work && clone(L.work.aim.slice(0, L.work.aimCount)), claims: clone(L.claims || []), pose: clone(L.view || null),
    }),
    getModel: cleanModel,
  };
})();
