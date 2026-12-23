/* Character Studio browser panel — presentation client only.
 * Rust owns asset import, morph evaluation, validation and export.
 * This file only handles UI, camera/WebGL presentation and API requests.
 */
(() => {
  'use strict';

  const $ = (id) => document.getElementById(id);
  const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
  const clone = (obj) => JSON.parse(JSON.stringify(obj));
  const HEX_RE = /^#[0-9a-fA-F]{6}$/;
  const IDENTITY_QUAT = [0, 0, 0, 1];

  const RIG_PRESET_DEFS = [
    { id: 'bind', label: 'Bind pose', pose: {}, translations: {} },
    { id: 'shoulder_lift_L', label: 'Shoulder lift L', pose: { 'mixamorig:LeftArm': [-60, 0, 0] } },
    { id: 'elbow_bend_L', label: 'Elbow bend L', pose: { 'mixamorig:LeftForeArm': [-95, 0, 0] } },
    { id: 'wrist_twist_L', label: 'Wrist twist L', pose: { 'mixamorig:LeftHand': [0, 70, 0] } },
    {
      id: 'finger_curl_L',
      label: 'Finger curl L',
      pose: {
        'mixamorig:LeftHandIndex1': [-65, 0, 0], 'mixamorig:LeftHandIndex2': [-70, 0, 0], 'mixamorig:LeftHandIndex3': [-55, 0, 0],
        'mixamorig:LeftHandMiddle1': [-65, 0, 0], 'mixamorig:LeftHandMiddle2': [-70, 0, 0], 'mixamorig:LeftHandMiddle3': [-55, 0, 0],
        'mixamorig:LeftHandRing1': [-65, 0, 0], 'mixamorig:LeftHandRing2': [-70, 0, 0], 'mixamorig:LeftHandRing3': [-55, 0, 0],
        'mixamorig:LeftHandPinky1': [-65, 0, 0], 'mixamorig:LeftHandPinky2': [-70, 0, 0], 'mixamorig:LeftHandPinky3': [-55, 0, 0],
      },
    },
    {
      id: 'thumb_opposition_L',
      label: 'Thumb opposition L',
      pose: {
        'mixamorig:LeftHandThumb1': [0, 0, -45],
        'mixamorig:LeftHandThumb2': [0, 0, -45],
        'mixamorig:LeftHandThumb3': [0, 0, -35],
      },
    },
    { id: 'hip_flex_L', label: 'Hip flex L', pose: { 'mixamorig:LeftUpLeg': [55, 0, 0] } },
    { id: 'knee_bend_L', label: 'Knee bend L', pose: { 'mixamorig:LeftLeg': [-75, 0, 0] } },
    { id: 'ankle_bend_L', label: 'Ankle bend L', pose: { 'mixamorig:LeftFoot': [25, 0, 0] } },
    { id: 'toe_roll_L', label: 'Toe roll L', pose: { 'mixamorig:LeftToeBase': [-35, 0, 0] } },
    {
      id: 'deep_crouch',
      label: 'Deep crouch',
      pose: {
        'mixamorig:LeftUpLeg': [72, 0, 0], 'mixamorig:RightUpLeg': [72, 0, 0],
        'mixamorig:LeftLeg': [-105, 0, 0], 'mixamorig:RightLeg': [-105, 0, 0],
        'mixamorig:LeftFoot': [33, 0, 0], 'mixamorig:RightFoot': [33, 0, 0],
      },
      translations: { 'mixamorig:Hips': [0, -0.30, 0] },
    },
    { id: 'head_turn', label: 'Head turn', pose: { 'mixamorig:Head': [0, 55, 0] } },
  ];

  const ANIM_BODY_PRESET_DEFS = [
    { id: 'human_female', label: 'Human female' },
    { id: 'human_male', label: 'Human male' },
    { id: 'dark_elf_female', label: 'Dark elf female' },
    { id: 'dark_elf_male', label: 'Dark elf male' },
    { id: 'tall_slender', label: 'Tall / slender' },
    { id: 'short_stocky', label: 'Short / stocky' },
  ];

  const app = {
    health: null,
    catalog: null,
    mesh: null,
    state: null,
    controlById: new Map(),
    controlElements: new Map(),
    macroControls: [],
    macroById: new Map(),
    macroElements: new Map(),
    pairByControl: new Map(),
    sectionElements: new Map(),
    partElements: new Map(),
    lookOptions: [],
    materialControls: null,
    rig: null,
    rigJointByName: new Map(),
    rigJointByIndex: new Map(),
    rigChildren: new Map(),
    rigLabelEls: new Map(),
    rigSelectedJoint: 'mixamorig:Hips',
    rigWeightCache: new Map(),
    rigWeightFetchToken: 0,
    lastRig: null,
    partsLibrary: null,
    partAssets: new Map(),
    partsView: { maskOverlay: false },
    equipmentAuthoring: { selectedId: null, gizmoMode: 'translate', overlay: false, presets: [], presetWarnings: [], activeDigit: 'wrist', activeJoint: null, presetStatus: '', gizmoGroup: null, gizmoArrows: null, gizmoRings: null, gizmoLabels: null, overlayGroup: null, overlayLines: null, gizmoScreen: null, drag: null },
    dynamics: { frames: null, diagnostics: null, frameIndex: 0, status: 'disabled', error: '', key: null, pendingKey: null, requestToken: 0, refreshTimer: null, lastResult: null },
    cloth: { frames: null, diagnostics: null, frameIndex: 0, playing: false, settleRafId: null, settleStart: null, status: 'disabled', error: '', detail: '', key: null, pendingKey: null, requestToken: 0, refreshTimer: null, mode: 'static', duration: 0, lastResult: null },
    geometry: { active: false, status: 'canonical', algorithm: 'qem', tier: 5000, data: null, key: null, lastTopologyKey: null, lastRequestKey: null, pendingKey: null, requestToken: 0, controller: null, showCanonicalSide: false, wireframe: false, progressTimer: null, staleTimer: null, error: '', previewTotalMs: 0, startedAt: 0 },
    rigView: {
      meshVisible: true,
      meshOpacity: 1,
      skeletonVisible: true,
      namesVisible: false,
      axesVisible: false,
      heatmapVisible: false,
      socketProxies: false,
    },
    animationList: null,
    animationClips: new Map(),
    animation: {
      clipId: null,
      clip: null,
      variant: 'in_place',
      time: 0,
      duration: 0,
      playing: false,
      loop: true,
      speed: 1.0,
      lastTimestamp: 0,
      rafId: null,
      preparing: false,
      poseFromClip: false,
    },
    studio: {
      key: 1.55,
      fill: 0.32,
      rim: 0.55,
      exposure: 0.95,
    },
    presetById: new Map(),
    undoStack: [],
    redoStack: [],
    lastEditKey: null,
    lastEditAt: 0,
    ready: false,
    pointerDown: false,
    viewer: null,
    lastEval: null,
    appliedRevision: -1,
    latestRevision: 0,
    evalPending: false,
    evalInFlight: false,
    lastDispatch: 0,
    evalTimer: null,
    toastTimer: null,
    linkSides: true,
    localPlayback: {
      weights: null,
      weightsPromise: null,
      bind: null,
      bindKey: null,
      bindInFlight: null,
      bindFetchCount: 0,
      lastBindMs: 0,
      lastSkinMs: 0,
      skinTimes: [],
      lastUiUpdate: 0,
      lastError: null,
      triangles: null,
      visibleVertices: null,
      outputPositions: null,
      outputNormals: null,
      accum: null,
      rigEval: null,
      worldMats: null,
      skinMats: null,
      deltaMat: null,
      localMat: null,
      bounds: { min: [0, 0, 0], max: [0, 0, 0] },
    },
    lastPlaybackMeta: null,
    playbackStats: {
      appliedFrames: 0,
      lastAppliedAt: 0,
      intervals: [],
      lastEvaluationMs: 0,
    },
  };

  let resolveReady;
  const readyPromise = new Promise((resolve) => { resolveReady = resolve; });

  function showToast(message, isError = false) {
    const el = $('toast');
    el.textContent = message;
    el.classList.toggle('error', isError);
    el.hidden = false;
    clearTimeout(app.toastTimer);
    app.toastTimer = setTimeout(() => { el.hidden = true; }, isError ? 6000 : 3200);
  }

  let loadingBadgeTimer = null;
  let loadingBadgeWanted = false;
  function setLoading(loading) {
    const el = $('loading');
    if (!el) return;
    loadingBadgeWanted = !!loading;
    if (loading) {
      // Avoid flashing the badge (and forcing a viewport layout) on the many
      // fast (<100 ms) evaluations during scrubbing/dragging.
      if (el.hidden && !loadingBadgeTimer) {
        loadingBadgeTimer = setTimeout(() => {
          loadingBadgeTimer = null;
          if (loadingBadgeWanted) el.hidden = false;
        }, 100);
      }
    } else {
      if (loadingBadgeTimer) { clearTimeout(loadingBadgeTimer); loadingBadgeTimer = null; }
      if (!el.hidden) el.hidden = true;
    }
  }

  function downloadBlob(blob, filename) {
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  function slugName() {
    const base = (app.state && app.state.name && app.state.name.trim())
      ? app.state.name.trim()
      : (app.state && app.state.preset) || 'character';
    const slug = base.replace(/[^A-Za-z0-9]+/g, '_').replace(/^_+|_+$/g, '').toLowerCase();
    return (slug || 'character').slice(0, 48);
  }

  function detailValue(id) {
    if (!app.state || !app.state.detail) return 0;
    const v = app.state.detail[id];
    return typeof v === 'number' && Number.isFinite(v) ? v : 0;
  }

  function setDetailRaw(id, value) {
    if (!app.state) return;
    if (!app.state.detail) app.state.detail = {};
    if (Math.abs(value) < 5e-5) delete app.state.detail[id];
    else app.state.detail[id] = Number(value.toFixed(4));
  }

  function validateControlState(detail) {
    if (!detail || typeof detail !== 'object' || Array.isArray(detail)) {
      throw new Error('detail must be a JSON object of control id -> number');
    }
    for (const [id, raw] of Object.entries(detail)) {
      const control = app.controlById.get(id);
      if (!control) throw new Error(`unknown detail control '${id}'`);
      if (typeof raw !== 'number' || !Number.isFinite(raw)) {
        throw new Error(`detail.${id} must be a finite number`);
      }
      if (raw < control.min - 1e-9 || raw > control.max + 1e-9) {
        throw new Error(`detail.${id}=${raw} is outside [${control.min}, ${control.max}]`);
      }
    }
  }

  function getMacroValue(path) {
    if (!app.state || !app.state.macro) return 0;
    let obj = app.state.macro;
    for (const part of path.split('.')) {
      if (!obj || typeof obj !== 'object') return 0;
      obj = obj[part];
    }
    return typeof obj === 'number' && Number.isFinite(obj) ? obj : 0;
  }

  function setMacroRaw(path, value) {
    if (!app.state) return;
    if (!app.state.macro) app.state.macro = {};
    const parts = path.split('.');
    if (parts.length === 1) {
      app.state.macro[parts[0]] = value;
    } else {
      if (!app.state.macro[parts[0]] || typeof app.state.macro[parts[0]] !== 'object') {
        app.state.macro[parts[0]] = {};
      }
      app.state.macro[parts[0]][parts[1]] = value;
    }
  }

  function validateMacroObject(obj) {
    const macro = {};
    for (const control of app.catalog.macro_controls.controls) {
      let raw;
      if (obj && typeof obj === 'object') {
        const parts = control.id.split('.');
        raw = parts.length === 1 ? obj[parts[0]] : (obj[parts[0]] && obj[parts[0]][parts[1]]);
      }
      if (raw === undefined) raw = control.default;
      if (typeof raw !== 'number' || !Number.isFinite(raw)) {
        throw new Error(`macro.${control.id} must be a finite number`);
      }
      if (raw < control.min - 1e-9 || raw > control.max + 1e-9) {
        throw new Error(`macro.${control.id}=${raw} is outside supported range [${control.min}, ${control.max}]`);
      }
      const parts = control.id.split('.');
      if (parts.length === 1) macro[parts[0]] = raw;
      else {
        if (!macro[parts[0]]) macro[parts[0]] = {};
        macro[parts[0]][parts[1]] = raw;
      }
    }
    return macro;
  }

  function normalizeMaterials(materials) {
    const mc = app.catalog.material_controls;
    const skin = materials && typeof materials.skin_srgb === 'string'
      ? materials.skin_srgb
      : mc.skin_srgb_default;
    const eyes = materials && typeof materials.eyes_srgb === 'string'
      ? materials.eyes_srgb
      : mc.eyes_srgb_default;
    const look = materials && typeof materials.look === 'string'
      ? materials.look
      : 'skin';
    if (!HEX_RE.test(skin)) throw new Error('materials.skin_srgb must be #RRGGBB');
    if (!HEX_RE.test(eyes)) throw new Error('materials.eyes_srgb must be #RRGGBB');
    if (!mc.modes.some((m) => m.id === look)) {
      throw new Error(`materials.look='${look}' is unsupported`);
    }
    return { skin_srgb: skin.toUpperCase(), eyes_srgb: eyes.toUpperCase(), look };
  }

  function normalizeParts(parts) {
    const out = {};
    if (!parts || typeof parts !== 'object' || Array.isArray(parts)) return out;
    const previewKnown = new Set(app.catalog.preview_parts.map((p) => p.id));
    for (const [id, value] of Object.entries(parts)) {
      if (previewKnown.has(id)) {
        if (typeof value !== 'boolean') throw new Error(`parts.${id} must be a boolean visibility flag`);
        if (value) out[id] = true;
        continue;
      }
      const asset = app.partAssets.get(id);
      if (!asset) throw new Error(`unknown modular part '${id}'`);
      if (!value || typeof value !== 'object' || Array.isArray(value)) {
        throw new Error(`parts.${id} must be an object with visible/version/tint/wireframe/apply_body_mask`);
      }
      const allowed = new Set(['version', 'visible', 'tint', 'hue_shift', 'saturation', 'brightness', 'wireframe', 'apply_body_mask', 'adjustment', 'opacity', 'alpha_cutoff', 'roughness', 'metallic', 'attachment_mode', 'finger_closure', 'pivot_m', 'corrections', 'attachment_parent', 'grip_parameters', 'attachment_params', 'grip_mode', 'grip_manual_pose', 'preset_ref']);
      const profile = asset.attachment?.fit_profile;
      if (profile) allowed.add('fit_profile');
      const legacy = id === 'swept_ponytail' && value.fit_profile === 'swept_ponytail.exposed.v1';
      if ('fit_profile' in value && value.fit_profile !== profile && !legacy) throw Error(`Unsupported fit profile for ${id}`);
      for (const key of Object.keys(value)) {
        if (!allowed.has(key)) throw new Error(`parts.${id} has unknown field '${key}'`);
      }
      const version = value.version == null ? asset.revision : value.version;
      if (!Number.isInteger(version) || version !== asset.revision) {
        throw new Error(`parts.${id}.version must match asset revision ${asset.revision}`);
      }
      if (typeof value.visible !== 'boolean') throw new Error(`parts.${id}.visible must be a boolean`);
      const tint = value.tint == null ? (asset.material.default_tint || '#FFFFFF') : String(value.tint).toUpperCase();
      if (!HEX_RE.test(tint)) throw new Error(`parts.${id}.tint must be #RRGGBB`);
      const hueShift = value.hue_shift == null ? 0 : Number(value.hue_shift);
      if (!Number.isFinite(hueShift) || hueShift < -180 || hueShift > 180) throw new Error(`parts.${id}.hue_shift must be within [-180,180]`);
      const saturation = value.saturation == null ? 1 : Number(value.saturation);
      if (!Number.isFinite(saturation) || saturation < 0 || saturation > 2) throw new Error(`parts.${id}.saturation must be within [0,2]`);
      const brightness = value.brightness == null ? 1 : Number(value.brightness);
      if (!Number.isFinite(brightness) || brightness < 0 || brightness > 2) throw new Error(`parts.${id}.brightness must be within [0,2]`);
      const wireframe = value.wireframe == null ? false : value.wireframe;
      const applyBodyMask = value.apply_body_mask == null ? true : value.apply_body_mask;
      if (typeof wireframe !== 'boolean') throw new Error(`parts.${id}.wireframe must be a boolean`);
      if (typeof applyBodyMask !== 'boolean') throw new Error(`parts.${id}.apply_body_mask must be a boolean`);
      const contract = asset.attachment?.equipment;
      let attachmentMode = value.attachment_mode ?? contract?.default_attachment_type;
      if (attachmentMode != null && (!contract || !(contract.attachment_types || []).includes(attachmentMode))) throw Error(`Unsupported attachment_mode for ${id}`);
      const fingerClosure = value.finger_closure == null ? 1 : Number(value.finger_closure);
      if (!Number.isFinite(fingerClosure) || fingerClosure < 0 || fingerClosure > 1) throw Error(`Invalid ${id}.finger_closure`);
      const pivot = value.pivot_m == null ? [0,0,0] : value.pivot_m;
      if (!Array.isArray(pivot) || pivot.length !== 3 || !pivot.every(v => Number.isFinite(v) && Math.abs(v) <= .2)) throw Error(`Invalid ${id}.pivot_m`);
      const corrections = value.corrections == null ? true : value.corrections;
      if (typeof corrections !== 'boolean') throw Error(`Invalid ${id}.corrections`);
      let attachmentParent = value.attachment_parent == null ? null : value.attachment_parent;
      if (attachmentParent != null) {
        if (typeof attachmentParent !== 'string' || !attachmentParent || attachmentParent === id || !app.partAssets.has(attachmentParent)) throw Error(`Invalid ${id}.attachment_parent`);
      }
      let gripParameters = null;
      if (value.grip_parameters != null) {
        const g = value.grip_parameters;
        if (!g || typeof g !== 'object' || Array.isArray(g)) throw Error(`Invalid ${id}.grip_parameters`);
        if (Object.keys(g).some(k => !['version','thumb_opposition','handle_seat_offset_m'].includes(k))) throw Error(`Unknown ${id}.grip_parameters field`);
        if (g.version != null && g.version !== 1) throw Error(`Unsupported ${id}.grip_parameters.version`);
        const th = g.thumb_opposition == null ? 1 : Number(g.thumb_opposition);
        if (!Number.isFinite(th) || th < 0 || th > 1) throw Error(`Invalid ${id}.grip_parameters.thumb_opposition`);
        const seat = g.handle_seat_offset_m == null ? [0,0,0] : g.handle_seat_offset_m;
        if (!Array.isArray(seat) || seat.length !== 3 || !seat.every(v => Number.isFinite(v) && Math.abs(v) <= .05)) throw Error(`Invalid ${id}.grip_parameters.handle_seat_offset_m`);
        gripParameters = { version: 1, thumb_opposition: th, handle_seat_offset_m: seat.slice() };
      }
      const attachmentParams = value.attachment_params == null ? null : (() => {
        const ap = value.attachment_params;
        if (!ap || typeof ap !== 'object' || Array.isArray(ap)) throw Error(`Invalid ${id}.attachment_params`);
        if (Object.keys(ap).some(k => !['version','mode_offsets'].includes(k))) throw Error(`Unknown ${id}.attachment_params field`);
        if (ap.version != null && ap.version !== 1) throw Error(`Unsupported ${id}.attachment_params.version`);
        const offsets = {};
        if (ap.mode_offsets != null) {
          if (!ap.mode_offsets || typeof ap.mode_offsets !== 'object' || Array.isArray(ap.mode_offsets)) throw Error(`Invalid ${id}.attachment_params.mode_offsets`);
          for (const [mode, off] of Object.entries(ap.mode_offsets)) {
            if (!contract?.modes?.[mode]) throw Error(`Unsupported ${id}.attachment_params mode '${mode}'`);
            if (!off || typeof off !== 'object' || Array.isArray(off)) throw Error(`Invalid ${id}.attachment_params.${mode}`);
            if (Object.keys(off).some(k => !['offset_m','rotation_deg'].includes(k))) throw Error(`Unknown ${id}.attachment_params.${mode} field`);
            const om = off.offset_m == null ? [0,0,0] : off.offset_m;
            const rd = off.rotation_deg == null ? [0,0,0] : off.rotation_deg;
            if (!Array.isArray(om) || om.length !== 3 || !om.every(v => Number.isFinite(v) && Math.abs(v) <= .2)) throw Error(`Invalid ${id}.attachment_params.${mode}.offset_m`);
            if (!Array.isArray(rd) || rd.length !== 3 || !rd.every(v => Number.isFinite(v) && Math.abs(v) <= 180)) throw Error(`Invalid ${id}.attachment_params.${mode}.rotation_deg`);
            offsets[mode] = { offset_m: om.slice(), rotation_deg: rd.slice() };
          }
        }
        return { version: 1, mode_offsets: offsets };
      })();
      const gripMode = value.grip_mode == null ? 'procedural' : value.grip_mode;
      if (!['procedural','manual'].includes(gripMode)) throw Error(`Invalid ${id}.grip_mode`);
      let gripManualPose = null;
      if (value.grip_manual_pose != null) {
        const mp = value.grip_manual_pose;
        if (!mp || typeof mp !== 'object' || Array.isArray(mp)) throw Error(`Invalid ${id}.grip_manual_pose`);
        if (Object.keys(mp).some(k => !['version','joint_rotations_deg'].includes(k))) throw Error(`Unknown ${id}.grip_manual_pose field`);
        if (mp.version != null && mp.version !== 1) throw Error(`Unsupported ${id}.grip_manual_pose.version`);
        const hand = contract?.finger_pose?.hand || contract?.hand_compatibility?.[0];
        if (!hand) throw Error(`Invalid ${id}.grip_manual_pose: equipment has no articulated hand contract`);
        const jr = mp.joint_rotations_deg == null ? {} : mp.joint_rotations_deg;
        if (!jr || typeof jr !== 'object' || Array.isArray(jr)) throw Error(`Invalid ${id}.grip_manual_pose.joint_rotations_deg`);
        const clean = {};
        const editable = new Set([hand, ...['Index','Middle','Ring','Pinky','Thumb'].flatMap(d => [1,2,3].map(i => `${hand}${d}${i}`))]);
        for (const [joint, deg] of Object.entries(jr)) {
          if (!editable.has(joint)) throw Error(`Invalid ${id}.grip_manual_pose joint '${joint}' is not editable for ${hand}`);
          if (!Array.isArray(deg) || deg.length !== 3 || !deg.every(v => Number.isFinite(v) && Math.abs(v) <= 180)) throw Error(`Invalid ${id}.grip_manual_pose.${joint}`);
          clean[joint] = deg.slice();
        }
        gripManualPose = { version: 1, joint_rotations_deg: clean };
      }
      if (gripMode === 'procedural' && gripManualPose && Object.keys(gripManualPose.joint_rotations_deg).length) {
        throw Error(`Invalid ${id}: grip_manual_pose requires grip_mode 'manual'`);
      }
      let presetRef = value.preset_ref == null ? null : value.preset_ref;
      if (presetRef != null) {
        if (typeof presetRef !== 'object' || Array.isArray(presetRef) || Object.keys(presetRef).some(k => !['preset_id','preset_revision'].includes(k))) throw Error(`Invalid ${id}.preset_ref`);
        if (typeof presetRef.preset_id !== 'string' || !/^[A-Za-z0-9_-]{1,96}$/.test(presetRef.preset_id) || !Number.isInteger(presetRef.preset_revision) || presetRef.preset_revision < 1) throw Error(`Invalid ${id}.preset_ref`);
        presetRef = { preset_id: presetRef.preset_id, preset_revision: presetRef.preset_revision };
      }
      out[id] = { version, visible: value.visible, tint, hue_shift: hueShift, saturation, brightness, wireframe, apply_body_mask: applyBodyMask, finger_closure: fingerClosure, pivot_m: pivot.slice(), corrections };
      if (attachmentMode != null) out[id].attachment_mode = attachmentMode;
      if (attachmentParent != null) out[id].attachment_parent = attachmentParent;
      if (gripParameters != null) out[id].grip_parameters = gripParameters;
      if (attachmentParams != null) out[id].attachment_params = attachmentParams;
      if (value.grip_mode != null) out[id].grip_mode = gripMode;
      if (gripManualPose != null) out[id].grip_manual_pose = gripManualPose;
      if (presetRef != null) out[id].preset_ref = presetRef;
      if (profile) out[id].fit_profile = value.fit_profile ?? profile;
      for (const field of ['roughness', 'metallic', 'opacity', 'alpha_cutoff']) {
        if (!(field in value)) continue;
        const v = value[field];
        if (!Number.isFinite(v) || v < 0 || v > 1 ||
            (['opacity','alpha_cutoff'].includes(field) && asset.category !== 'hair')) throw Error(`Invalid ${id}.${field}`);
        out[id][field] = v;
      }
      if ('adjustment' in value) {
        const a = value.adjustment;
        const valid = (v, limit) => Array.isArray(v) && v.length === 3 && v.every(x => Number.isFinite(x) && Math.abs(x) <= limit);
        if (!asset.attachment || asset.attachment.kind === 'scalp' || !a ||
            !valid(a.offset_m, .1) || !valid(a.rotation_deg, 180) || !Number.isFinite(a.scale) || a.scale < .75 || a.scale > 1.25 ||
            Object.keys(a).some(k => !['offset_m','rotation_deg','scale'].includes(k))) throw Error(`Invalid ${id} adjustment`);
        out[id].adjustment = clone(a);
      }
    }
    const occupied = new Set();
    for (const [id, inst] of Object.entries(out)) if (inst.visible) {
      for (const slot of app.partAssets.get(id).slots) {
        if (occupied.has(slot)) throw Error(`Equipment slot conflict: ${slot}`);
        occupied.add(slot);
      }
    }
    return out;
  }

  function rigIsActive() {
    return !!(app.state && app.state.rig && app.rig);
  }

  function defaultRigState() {
    return { rig_id: app.rig.rig_id, pose: {} };
  }

  function normalizeRigObject(rig) {
    if (rig === undefined || rig === null) return null;
    if (!app.rig) throw new Error('rig reference data is not loaded');
    if (typeof rig !== 'object' || Array.isArray(rig)) {
      throw new Error('rig must be null or a rig state object');
    }
    if (rig.rig_id !== app.rig.rig_id) {
      throw new Error(`rig.rig_id '${rig.rig_id}' does not match loaded rig '${app.rig.rig_id}'`);
    }
    const rawPose = rig.pose === undefined ? {} : rig.pose;
    if (!rawPose || typeof rawPose !== 'object' || Array.isArray(rawPose)) {
      throw new Error('rig.pose must be an object mapping joint names to local rotations');
    }
    const rootName = app.rig.joints.find((j) => j.parent === null)?.name || 'las_motion_root';
    const pelvisName = app.rig.semantic_aliases?.pelvis || 'mixamorig:Hips';
    const outPose = {};
    for (const [name, entry] of Object.entries(rawPose)) {
      if (!app.rigJointByName.has(name)) {
        throw new Error(`rig.pose references unknown joint '${name}'`);
      }
      if (!entry || typeof entry !== 'object' || Array.isArray(entry)) {
        throw new Error(`rig.pose.${name} must be an object`);
      }
      const rawRot = entry.rotation === undefined ? IDENTITY_QUAT : entry.rotation;
      if (!Array.isArray(rawRot) || rawRot.length !== 4 || !rawRot.every((v) => typeof v === 'number' && Number.isFinite(v))) {
        throw new Error(`rig.pose.${name}.rotation must be 4 finite numbers xyzw`);
      }
      const norm = Math.hypot(rawRot[0], rawRot[1], rawRot[2], rawRot[3]);
      if (!Number.isFinite(norm) || Math.abs(norm - 1) > 1e-3) {
        throw new Error(`rig.pose.${name}.rotation must be a unit quaternion`);
      }
      const rotation = rawRot.map((v) => v / norm);
      const rawTrans = entry.translation === undefined ? [0, 0, 0] : entry.translation;
      if (!Array.isArray(rawTrans) || rawTrans.length !== 3 || !rawTrans.every((v) => typeof v === 'number' && Number.isFinite(v))) {
        throw new Error(`rig.pose.${name}.translation must be 3 finite numbers`);
      }
      const hasTrans = rawTrans.some((v) => Math.abs(v) > 1e-12);
      if (hasTrans && name !== rootName && name !== pelvisName) {
        throw new Error(`rig.pose.${name}.translation is unsupported; only root/pelvis may translate`);
      }
      if (rawTrans.some((v) => Math.abs(v) > 2.0)) {
        throw new Error(`rig.pose.${name}.translation exceeds prototype safety bounds`);
      }
      const isIdentity = (Math.abs(rotation[0]) + Math.abs(rotation[1]) + Math.abs(rotation[2])) < 1e-12 && rotation[3] > 0;
      if (isIdentity && !hasTrans) continue;
      const clean = { rotation };
      if (hasTrans) clean.translation = rawTrans.slice();
      outPose[name] = clean;
    }
    return { rig_id: app.rig.rig_id, pose: outPose };
  }

  function quatFromEulerDeg(x, y, z) {
    const euler = new THREE.Euler(
      THREE.MathUtils.degToRad(x),
      THREE.MathUtils.degToRad(y),
      THREE.MathUtils.degToRad(z),
      'XYZ'
    );
    const q = new THREE.Quaternion().setFromEuler(euler);
    return [q.x, q.y, q.z, q.w];
  }

  function eulerDegFromQuat(rotation) {
    const q = new THREE.Quaternion(rotation[0], rotation[1], rotation[2], rotation[3]);
    const e = new THREE.Euler().setFromQuaternion(q, 'XYZ');
    return [
      THREE.MathUtils.radToDeg(e.x),
      THREE.MathUtils.radToDeg(e.y),
      THREE.MathUtils.radToDeg(e.z),
    ].map((v) => Math.round(v * 10) / 10);
  }

  function rigPoseEntry(name) {
    return app.state?.rig?.pose?.[name] || null;
  }

  function setRigPoseRotationRaw(name, eulerDeg, pushCoalesced) {
    if (!app.state || !app.rig) return;
    if (app.animation && app.animation.playing) stopAnimationPlayback();
    if (app.animation) app.animation.poseFromClip = false;
    if (!app.state.rig) app.state.rig = defaultRigState();
    if (pushCoalesced) pushUndoCoalesced(`rig:${name}`);
    const q = quatFromEulerDeg(eulerDeg[0], eulerDeg[1], eulerDeg[2]);
    const old = app.state.rig.pose[name] || null;
    const oldTrans = old?.translation || null;
    const isIdentity = Math.abs(q[0]) + Math.abs(q[1]) + Math.abs(q[2]) < 1e-10 && q[3] > 0;
    const hasTrans = !!oldTrans && oldTrans.some((v) => Math.abs(v) > 1e-12);
    if (isIdentity && !hasTrans) {
      delete app.state.rig.pose[name];
    } else {
      const entry = { rotation: q };
      if (hasTrans) entry.translation = oldTrans;
      app.state.rig.pose[name] = entry;
    }
    markEdited();
    updateUndoButtons();
    scheduleDeferredUi();
    requestEvaluation();
  }

  function updateRigSelectedUi() {
    const name = app.rigSelectedJoint;
    const joint = app.rigJointByName.get(name);
    const active = rigIsActive();
    const entry = rigPoseEntry(name);
    const euler = entry ? eulerDegFromQuat(entry.rotation || IDENTITY_QUAT) : [0, 0, 0];
    const vals = [euler[0], euler[1], euler[2]];
    const setText = (id, text) => { const el = $(id); if (el && el.textContent !== text) el.textContent = text; };
    ['x', 'y', 'z'].forEach((axis, i) => {
      const input = $(`rig-rot-${axis}`);
      if (input) {
        const v = String(vals[i]);
        if (document.activeElement !== input && input.value !== v) input.value = v;
        if (input.disabled !== !active) input.disabled = !active;
      }
      setText(`rig-rot-${axis}-val`, `${vals[i].toFixed(1)}°`);
    });
    if (joint) {
      const statusBits = [
        joint.name,
        joint.semantic_alias ? `alias ${joint.semantic_alias}` : null,
        joint.role,
        joint.weighted ? 'weighted' : (joint.leaf_marker ? 'leaf/observation marker' : 'nondeforming'),
        joint.parent ? `parent ${joint.parent}` : 'root',
        entry ? 'posed' : 'bind',
      ].filter(Boolean);
      setText('rig-selected-label', `selected: ${statusBits.join(' · ')}`);
    } else {
      setText('rig-selected-label', 'selected: –');
    }
    const cache = app.rigWeightCache.get(name);
    if (cache) {
      setText('rig-selected-weights', cache.weighted
        ? `weights: ${cache.nonzero_vertex_count} nonzero canonical verts · max ${Number(cache.max_weight).toFixed(3)} · ${cache.role}`
        : `weights: none (${cache.role} is nondeforming/observation only)`);
    } else if (!active) {
      setText('rig-selected-weights', 'weights: enable rig inspection to fetch selected-bone weights');
    } else {
      setText('rig-selected-weights', 'weights: loading…');
    }
    const resetJoint = $('rig-reset-joint-btn'); if (resetJoint && resetJoint.disabled !== (!active || !entry)) resetJoint.disabled = !active || !entry;
    const resetPose = $('rig-reset-pose-btn'); const wantResetDisable = !active || !app.state?.rig || Object.keys(app.state.rig.pose || {}).length === 0;
    if (resetPose && resetPose.disabled !== wantResetDisable) resetPose.disabled = wantResetDisable;
  }

  function updateRigTreeSelection() {
    for (const [name, btn] of app.rigTreeButtons || []) {
      btn.classList.toggle('selected', name === app.rigSelectedJoint);
    }
  }

  function selectRigJoint(name) {
    if (!app.rigJointByName.has(name)) return;
    app.rigSelectedJoint = name;
    updateRigTreeSelection();
    updateRigSelectedUi();
    fetchRigWeights(name);
    updateRigGeometry(app.lastRig);
    if (rigIsActive() && app.rigView.heatmapVisible) updateHeatmapColors();
  }

  async function fetchRigWeights(name) {
    if (!app.rigJointByName.has(name)) return;
    const token = ++app.rigWeightFetchToken;
    if (app.rigWeightCache.has(name)) {
      updateRigSelectedUi();
      updateHeatmapColors();
      return;
    }
    try {
      const res = await fetch(`/api/rig/weights?bone=${encodeURIComponent(name)}`);
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const data = await res.json();
      app.rigWeightCache.set(data.bone, data);
      if (token === app.rigWeightFetchToken && name === app.rigSelectedJoint) {
        updateRigSelectedUi();
        updateHeatmapColors();
      }
    } catch (err) {
      if (name === app.rigSelectedJoint) {
        $('rig-selected-weights').textContent = `weights fetch failed: ${err.message}`;
      }
    }
  }

  function heatColor(w) {
    const t = clamp(w, 0, 1);
    const stops = [
      [0.0, [0.07, 0.11, 0.22]],
      [0.25, [0.10, 0.45, 0.90]],
      [0.60, [1.00, 0.84, 0.18]],
      [1.0, [1.00, 0.12, 0.08]],
    ];
    for (let i = 1; i < stops.length; i++) {
      if (t <= stops[i][0]) {
        const [t0, c0] = stops[i - 1];
        const [t1, c1] = stops[i];
        const f = (t - t0) / Math.max(1e-9, t1 - t0);
        return [c0[0] + (c1[0] - c0[0]) * f, c0[1] + (c1[1] - c0[1]) * f, c0[2] + (c1[2] - c0[2]) * f];
      }
    }
    return stops[stops.length - 1][1];
  }

  function updateHeatmapColors() {
    const viewer = app.viewer;
    if (!viewer || !viewer.geometry) return;
    const attr = viewer.geometry.attributes.color;
    if (!attr) return;
    const active = rigIsActive() && app.rigView.heatmapVisible;
    const cache = active ? app.rigWeightCache.get(app.rigSelectedJoint) : null;
    if (active && cache) {
      const map = app.mesh.render_to_canonical;
      const arr = attr.array;
      const ws = cache.weights;
      for (let r = 0; r < map.length; r++) {
        const c = map[r];
        const col = heatColor(ws[c] || 0);
        arr[r * 3] = col[0];
        arr[r * 3 + 1] = col[1];
        arr[r * 3 + 2] = col[2];
      }
    } else {
      attr.array.fill(1);
    }
    attr.needsUpdate = true;
    applyViewerMaterials();
  }

  function updateRigGeometry(rigData, opts = {}) {
    app.lastRig = rigData || null;
    const viewer = app.viewer;
    if (!viewer || !viewer.rig) return;
    const playback = !!opts.playback;
    const rigViewer = viewer.rig;
    const active = rigIsActive();
    const showSkeleton = active && !!rigData && app.rigView.skeletonVisible;
    const showSocketProxies = active && !!rigData && app.rigView.socketProxies;
    rigViewer.group.visible = showSkeleton;
    rigViewer.lines.visible = showSkeleton;
    rigViewer.dots.visible = showSkeleton;
    rigViewer.axisLines.visible = showSkeleton && app.rigView.axesVisible;
    if (viewer.socketProxies) {
      viewer.socketProxies.group.visible = showSocketProxies;
      if (rigData && viewer.socketProxies.meshes.size) {
        const socketById = new Map((rigData.sockets || []).map((s) => [s.name, s]));
        for (const [name, mesh] of viewer.socketProxies.meshes) {
          const sock = socketById.get(name);
          if (!sock) {
            mesh.visible = false;
            continue;
          }
          const pos = viewerPosition(sock.position[0], sock.position[1], sock.position[2]);
          const axes = sock.axes || [[1,0,0],[0,1,0],[0,0,1]];
          const bx = viewerPosition(axes[0][0], axes[0][1], axes[0][2]);
          const by = viewerPosition(axes[1][0], axes[1][1], axes[1][2]);
          const bz = viewerPosition(axes[2][0], axes[2][1], axes[2][2]);
          const basis = new THREE.Matrix4().makeBasis(
            new THREE.Vector3(...bx), new THREE.Vector3(...by), new THREE.Vector3(...bz)
          );
          const quat = new THREE.Quaternion().setFromRotationMatrix(basis);
          mesh.position.set(pos[0], pos[1], pos[2]);
          mesh.quaternion.copy(quat);
          mesh.visible = showSocketProxies;
        }
      } else if (viewer.socketProxies) {
        for (const mesh of viewer.socketProxies.meshes.values()) mesh.visible = false;
      }
    }
    if (!showSkeleton || !rigData) {
      if (!playback) {
        const statusEl = $('rig-status');
        if (statusEl && rigData) {
          const statusText = `fitted ${(rigData.joints || []).length} joints · ${rigData.skinned_vertex_count} canonical verts skinned · ${Number(rigData.skin_ms || 0).toFixed(2)} ms ${rigData.skin_engine === 'local-lbs' ? 'local LBS' : 'Rust skin'} · pose ${rigData.pose_rotation_count || 0} rotations · ${rigData.weights_diagnostics.weighted_joints} weighted / ${rigData.weights_diagnostics.leaf_marker_joints} leaf markers · unweighted ${rigData.weights_diagnostics.unweighted_vertices}`;
          if (statusEl.textContent !== statusText) statusEl.textContent = statusText;
        }
      }
      return;
    }
    const joints = rigData.joints || [];
    const n = joints.length;
    const linePos = rigViewer.lineGeometry.attributes.position.array;
    const lineCol = rigViewer.lineGeometry.attributes.color.array;
    const dotPos = rigViewer.dotGeometry.attributes.position.array;
    const dotCol = rigViewer.dotGeometry.attributes.color.array;
    const axisPos = rigViewer.axisGeometry.attributes.position.array;
    const axisCol = rigViewer.axisGeometry.attributes.color.array;
    const selected = app.rigSelectedJoint;
    for (let i = 0; i < n && i < 66; i++) {
      const j = joints[i];
      const h = viewerPosition(j.posed_head[0], j.posed_head[1], j.posed_head[2]);
      const t = viewerPosition(j.posed_tail[0], j.posed_tail[1], j.posed_tail[2]);
      linePos[i * 6] = h[0]; linePos[i * 6 + 1] = h[1]; linePos[i * 6 + 2] = h[2];
      linePos[i * 6 + 3] = t[0]; linePos[i * 6 + 4] = t[1]; linePos[i * 6 + 5] = t[2];
      dotPos[i * 3] = h[0]; dotPos[i * 3 + 1] = h[1]; dotPos[i * 3 + 2] = h[2];
      const isSel = j.name === selected;
      const isRoot = j.parent === null;
      const col = isSel ? [1.0, 0.92, 0.25] : (isRoot ? [1.0, 0.58, 0.18] : (j.weighted ? [0.35, 0.86, 1.0] : [0.48, 0.55, 0.65]));
      lineCol[i * 6] = col[0]; lineCol[i * 6 + 1] = col[1]; lineCol[i * 6 + 2] = col[2];
      lineCol[i * 6 + 3] = col[0]; lineCol[i * 6 + 4] = col[1]; lineCol[i * 6 + 5] = col[2];
      dotCol[i * 3] = col[0]; dotCol[i * 3 + 1] = col[1]; dotCol[i * 3 + 2] = col[2];
      // local joint axes: x red, y green, z blue
      const axes = j.axes || [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
      const axisLen = 0.075;
      const axisColors = [[1.0, 0.25, 0.2], [0.25, 1.0, 0.35], [0.25, 0.45, 1.0]];
      for (let a = 0; a < 3; a++) {
        const p0 = i * 18 + a * 6;
        const d = viewerPosition(axes[a][0], axes[a][1], axes[a][2]);
        axisPos[p0] = h[0]; axisPos[p0 + 1] = h[1]; axisPos[p0 + 2] = h[2];
        axisPos[p0 + 3] = h[0] + d[0] * axisLen;
        axisPos[p0 + 4] = h[1] + d[1] * axisLen;
        axisPos[p0 + 5] = h[2] + d[2] * axisLen;
        axisCol[p0] = axisColors[a][0]; axisCol[p0 + 1] = axisColors[a][1]; axisCol[p0 + 2] = axisColors[a][2];
        axisCol[p0 + 3] = axisColors[a][0]; axisCol[p0 + 4] = axisColors[a][1]; axisCol[p0 + 5] = axisColors[a][2];
      }
    }
    rigViewer.lineGeometry.attributes.position.needsUpdate = true;
    rigViewer.lineGeometry.attributes.color.needsUpdate = true;
    rigViewer.dotGeometry.attributes.position.needsUpdate = true;
    rigViewer.dotGeometry.attributes.color.needsUpdate = true;
    rigViewer.axisGeometry.attributes.position.needsUpdate = true;
    rigViewer.axisGeometry.attributes.color.needsUpdate = true;
    for (const [name, el] of app.rigLabelEls) {
      el.classList.toggle('selected', name === selected);
    }
    if (!playback) {
      const statusEl = $('rig-status');
      const statusText = `fitted ${n} joints · ${rigData.skinned_vertex_count} canonical verts skinned · ${Number(rigData.skin_ms || 0).toFixed(2)} ms ${rigData.skin_engine === 'local-lbs' ? 'local LBS' : 'Rust skin'} · pose ${rigData.pose_rotation_count} rotations · ${rigData.weights_diagnostics.weighted_joints} weighted / ${rigData.weights_diagnostics.leaf_marker_joints} leaf markers · unweighted ${rigData.weights_diagnostics.unweighted_vertices}`;
      if (statusEl && statusEl.textContent !== statusText) statusEl.textContent = statusText;
    }
  }

  function applyRigViewerState() {
    const viewer = app.viewer;
    const active = rigIsActive();
    if (viewer) {
      const meshVisible = active ? app.rigView.meshVisible : true;
      const opacity = active ? clamp(Number(app.rigView.meshOpacity), 0.08, 1) : 1;
      viewer.meshObject.visible = meshVisible;
      for (const mat of viewer.materials) {
        if (!mat) continue;
        const wantTransparent = opacity < 0.999;
        if (mat.transparent !== wantTransparent) {
          mat.transparent = wantTransparent;
          mat.needsUpdate = true;
        }
        mat.opacity = opacity;
        mat.depthWrite = !wantTransparent;
      }
      if (viewer.rig) {
        viewer.rig.group.visible = active && app.rigView.skeletonVisible;
        viewer.rig.axisLines.visible = active && app.rigView.axesVisible && app.rigView.skeletonVisible;
        viewer.rig.lines.visible = active && app.rigView.skeletonVisible;
        viewer.rig.dots.visible = active && app.rigView.skeletonVisible;
      }
      if (viewer.socketProxies) {
        viewer.socketProxies.group.visible = active && app.rigView.socketProxies && !!app.lastRig;
      }
      syncPartVisibility();
    }
    const labels = $('rig-labels');
    if (labels) labels.hidden = !(active && app.rigView.namesVisible);
    if (active) {
      updateRigGeometry(app.lastRig);
      if (app.rigView.heatmapVisible) {
        if (!app.rigWeightCache.has(app.rigSelectedJoint)) fetchRigWeights(app.rigSelectedJoint);
        else updateHeatmapColors();
      } else {
        updateHeatmapColors();
      }
    } else {
      updateRigGeometry(null);
      updateHeatmapColors();
    }
  }

  function syncRigUiFromState() {
    if (!app.rig) return;
    const active = rigIsActive();
    $('rig-enabled').checked = active;
    $('rig-mesh-visible').checked = !!app.rigView.meshVisible;
    $('rig-skeleton-visible').checked = !!app.rigView.skeletonVisible;
    $('rig-names-visible').checked = !!app.rigView.namesVisible;
    $('rig-axes-visible').checked = !!app.rigView.axesVisible;
    $('rig-heatmap-visible').checked = !!app.rigView.heatmapVisible;
    $('rig-socket-proxies').checked = !!app.rigView.socketProxies;
    $('rig-mesh-opacity').value = String(app.rigView.meshOpacity);
    $('rig-mesh-opacity-value').textContent = Number(app.rigView.meshOpacity).toFixed(2);
    $('rig-heatmap-visible').disabled = !active;
    for (const btn of app.rigPresetButtons || []) btn.disabled = !active;
    for (const [, btn] of app.rigTreeButtons || []) btn.disabled = !active;
    $('rig-frame-bind-btn').disabled = !active;
    updateRigTreeSelection();
    updateRigSelectedUi();
    applyRigViewerState();
    if (active) {
      const sel = app.rigSelectedJoint;
      if (!app.rigWeightCache.has(sel)) fetchRigWeights(sel);
    }
    updateRigSelectedUi();
  }

  function validateLoadedState(obj) {
    if (!obj || typeof obj !== 'object' || Array.isArray(obj)) {
      throw new Error('character file is not a JSON object');
    }
    if (obj.schema_version !== app.catalog.schema_version) {
      throw new Error(`unsupported schema_version ${obj.schema_version}; expected ${app.catalog.schema_version}`);
    }
    if (obj.asset_pack !== app.catalog.asset_pack) {
      throw new Error(`character asset_pack '${obj.asset_pack}' does not match loaded pack '${app.catalog.asset_pack}'`);
    }
    if (obj.topology_sha256 !== app.catalog.topology_sha256) {
      throw new Error('character topology_sha256 does not match the loaded mesh; refusing to substitute');
    }
    if (typeof obj.name !== 'string' || obj.name.length > 120) {
      throw new Error('name must be a string of at most 120 characters');
    }
    const macro = validateMacroObject(obj.macro);
    const detail = obj.detail || {};
    validateControlState(detail);
    const materials = normalizeMaterials(obj.materials);
    const parts = normalizeParts(obj.parts);
    const rig = normalizeRigObject(obj.rig);
    const dynamics = normalizeDynamics(obj.dynamics);
    const cloth = normalizeCloth(obj.cloth);
    return {
      schema_version: app.catalog.schema_version,
      asset_pack: app.catalog.asset_pack,
      topology_sha256: app.catalog.topology_sha256,
      name: obj.name || 'Character',
      preset: typeof obj.preset === 'string' ? obj.preset : null,
      macro,
      detail: clone(detail),
      materials,
      parts,
      rig,
      ...(dynamics ? { dynamics } : {}),
      ...(cloth ? { cloth } : {}),
    };
  }

  function normalizeCloth(c) {
    if (!c || typeof c !== 'object' || Array.isArray(c)) return null;
    const num = (v, lo, hi, def) => { const x = v == null ? def : Number(v); if (!Number.isFinite(x) || x < lo || x > hi) throw new Error('cloth parameter outside range'); return x; };
    const profile = ['wool','linen','silk','leather'].includes(c.profile) ? c.profile : 'wool';
    const wind = Array.isArray(c.wind) && c.wind.length === 3 ? c.wind.map(v => num(v, -50, 50, 0)) : [0,0,0];
    return { enabled: c.enabled === true, profile, density_g_m2: num(c.density_g_m2, 20, 3000, 260),
      stretch_stiffness: num(c.stretch_stiffness, 0.05, 1, 0.92), bend_stiffness: num(c.bend_stiffness, 0, 1, 0.55),
      damping: num(c.damping, 0, 40, 3.5), gravity: num(c.gravity, -20, 20, 9.81), wind,
      wind_response: num(c.wind_response, 0, 5, 1), friction: num(c.friction, 0, 1, 0.55),
      thickness_m: num(c.thickness_m, 0.0005, 0.05, 0.006), iterations: Math.round(num(c.iterations, 1, 32, 8)),
      substeps: Math.round(num(c.substeps, 1, 8, 2)), collisions: c.collisions !== false };
  }

  function normalizeDynamics(d) {
    if (!d || typeof d !== 'object' || Array.isArray(d)) return null;
    const num = (v, lo, hi, def) => {
      const x = v == null ? def : Number(v);
      if (!Number.isFinite(x) || x < lo || x > hi) throw new Error('dynamics parameter outside supported range');
      return x;
    };
    const chains = Array.isArray(d.chains) ? d.chains.filter(c => c === 'swept_ponytail' || c === 'belt_pouch') : ['swept_ponytail'];
    const wind = Array.isArray(d.wind) && d.wind.length === 3 ? d.wind.map(v => num(v, -50, 50, 0)) : [0, 0, 0];
    return {
      enabled: d.enabled === true,
      stiffness: num(d.stiffness, 0, 1, 0.72), damping: num(d.damping, 0, 40, 5),
      gravity: num(d.gravity, -20, 20, 9.81), wind,
      collisions: d.collisions !== false, iterations: Math.round(num(d.iterations, 1, 32, 6)),
      substeps: Math.round(num(d.substeps, 1, 8, 1)), mass_kg: num(d.mass_kg, 0.01, 10, 0.25),
      collision_radius_m: num(d.collision_radius_m, 0.002, 0.15, 0.018),
      max_bend_rad: num(d.max_bend_rad, 0.15, 3.1, 1.35), chains: chains.length ? chains : ['swept_ponytail'],
    };
  }

  function updateUndoButtons() {
    const u = $('undo-btn'), r = $('redo-btn');
    const ud = app.undoStack.length === 0, rd = app.redoStack.length === 0;
    if (u && u.disabled !== ud) u.disabled = ud;
    if (r && r.disabled !== rd) r.disabled = rd;
  }

  function pushUndo() {
    if (!app.state) return;
    const snap = clone(app.state);
    const last = app.undoStack[app.undoStack.length - 1];
    if (last && JSON.stringify(last) === JSON.stringify(snap)) return;
    app.undoStack.push(snap);
    if (app.undoStack.length > 80) app.undoStack.shift();
    app.redoStack.length = 0;
    updateUndoButtons();
  }

  function pushUndoCoalesced(key) {
    const now = performance.now();
    if (app.lastEditKey === key && now - app.lastEditAt < 650) {
      app.lastEditAt = now;
      return;
    }
    pushUndo();
    app.lastEditKey = key;
    app.lastEditAt = now;
  }

  function markEdited() {
    if (app.state) app.state.preset = null;
  }

  // ---------- Geometry optimization preview (CS-06R): actual Rust-derived derivative meshes ----------
  function geometrySelection() {
    const algorithm = $('geometry-algorithm')?.value || app.geometry.algorithm || 'qem';
    const tier = Number($('geometry-tier')?.value || app.geometry.tier || 5000);
    return { algorithm, tier };
  }

  function geometryTopologyKey(sel = geometrySelection()) {
    const st = app.state || {};
    return JSON.stringify({
      algorithm: sel.algorithm,
      tier: sel.tier,
      macro: st.macro || {},
      detail: st.detail || {},
      parts: st.parts || {},
      preset: st.preset ?? null,
      asset_pack: st.asset_pack || null,
    });
  }

  function geometryRequestKey(sel = geometrySelection()) {
    return `${geometryTopologyKey(sel)}|${JSON.stringify(app.state?.rig || null)}`;
  }

  function geometryShowingReduced() {
    const ge = app.geometry;
    return !!(ge.active && ge.status === 'ready' && ge.data && !ge.showCanonicalSide && app.viewer?.reducedGroup);
  }

  function geometryReadyForCurrent() {
    const ge = app.geometry;
    if (!ge.active || ge.status !== 'ready' || !ge.data) return false;
    const sel = geometrySelection();
    return ge.lastTopologyKey === geometryTopologyKey(sel) &&
      ge.data.algorithm === sel.algorithm && Number(ge.data.tier) === Number(sel.tier);
  }

  function geometryPartCategory(asset) {
    const id = String(asset?.part_id || '');
    const slots = (asset?.slots || []).join(' ').toLowerCase();
    if (id.includes('sword') || slots.includes('weapon') || (slots.includes('hand') && id.includes('proxy') && !id.includes('shield'))) return 'weapon';
    if (id.includes('shield') || slots.includes('shield')) return 'shield';
    if (id.includes('cloak') || slots.includes('torso') || id.includes('blouse')) return 'clothing';
    if (id.includes('bracer') || id.includes('pouch') || slots.includes('armor') || slots.includes('waist') || slots.includes('wrist')) return 'armor_worn';
    if (slots.includes('hair') || id.includes('hair') || id.includes('swept') || id.includes('ponytail')) return 'hair';
    return 'clothing';
  }

  function computeCanonicalCounts() {
    const bodySource = Number(app.mesh?.triangle_count || 0);
    const bodyRV = Number(app.mesh?.render_vertex_count || app.mesh?.render_to_canonical?.length || 0);
    const mask = app.lastEval?.body_mask;
    const masked = mask?.apply ? Number(mask.masked_triangle_count || 0) : 0;
    const bodySubmitted = Math.max(0, bodySource - masked);
    const counts = { hair: 0, clothing: 0, armor_worn: 0, weapon: 0, shield: 0, parts: 0, renderVertices: 0 };
    const hiddenParts = [];
    let hiddenTriangles = 0;
    for (const asset of (app.partsLibrary?.parts || [])) {
      const inst = app.state ? partInstance(asset.part_id) : null;
      const hasState = !!(app.state?.parts && Object.prototype.hasOwnProperty.call(app.state.parts, asset.part_id));
      const tris = Number(asset.mesh?.triangle_count || 0);
      const rv = Number(asset.mesh?.render_to_vertex?.length || asset.mesh?.render_vertex_count || 0);
      if (!inst || !inst.visible) {
        if (hasState) {
          hiddenParts.push(asset.part_id);
          hiddenTriangles += tris;
        }
        continue;
      }
      const cat = geometryPartCategory(asset);
      counts[cat] = (counts[cat] || 0) + tris;
      counts.parts += tris;
      counts.renderVertices += rv;
    }
    return {
      bodySource, bodySubmitted, masked, bodyRV, ...counts, hiddenParts, hiddenTriangles,
      visibleSubmitted: bodySubmitted + counts.parts,
      humanoidSource: bodySource + counts.parts - counts.weapon - counts.shield,
      totalRenderVertices: bodyRV + counts.renderVertices,
    };
  }

  function formatGeometryCounts() {
    const cc = computeCanonicalCounts();
    const lines = [];
    lines.push(
      `Canonical source: body ${cc.bodySource} body render tris (skin + eyes/teeth/lashes; not collision or submitted count) · ${cc.bodyRV} body render verts. Visible parts ${cc.parts} tris / ${cc.renderVertices} render verts: hair ${cc.hair}, clothing ${cc.clothing}, armor/worn ${cc.armor_worn}, weapon ${cc.weapon}, shield ${cc.shield}. Hidden parts ${cc.hiddenParts.length}${cc.hiddenParts.length ? ` (${cc.hiddenParts.join(', ')}; ${cc.hiddenTriangles} tris)` : ''}.`
    );
    lines.push(
      `Canonical visible submitted: ${cc.visibleSubmitted} tris = body ${cc.bodySubmitted} (${cc.masked} of ${cc.bodySource} source body tris masked under stable garment coverage) + ${cc.parts} visible part tris; humanoid excl. weapon/shield source ${cc.humanoidSource}; canonical render vertices ${cc.totalRenderVertices}.`
    );
    const ge = app.geometry;
    if (ge.data && ge.status !== 'error' && ge.lastTopologyKey === geometryTopologyKey(geometrySelection())) {
      const data = ge.data;
      const c = data.counts;
      if (c?.reduced) {
        const r = c.reduced;
        lines.push(
          `Selected derivative ${data.algorithm}@${c.target}: humanoid ${r.humanoid_triangles_excl_weapons} tris (target ${c.target}) = body ${r.body_triangles} (${r.body_render_vertices} render verts) + hair ${r.hair_triangles} + clothing ${r.clothing_triangles} + armor/worn ${r.armor_worn_triangles}; untouched rigid parts ${r.untouched_parts?.length ? r.untouched_parts.join(', ') : 'none'} (${r.untouched_triangles} tris incl. weapon ${r.weapon_triangles}, shield ${r.shield_triangles}); visible submitted ${r.visible_submitted_triangles} tris; render vertices ${r.render_vertices}. Mask/hidden accounting: ${cc.masked} body source tris omitted under stable garment masks; hidden parts ${cc.hiddenParts.length} not submitted. Preview and export use the same ${data.algorithm}@${c.target} derivative; reduced preview does not run live cloth/secondary solvers.`
        );
      }
    } else if (ge.active) {
      lines.push(`Selected derivative ${ge.algorithm}@${ge.tier} is not ready; canonical geometry is shown with explicit status (no silent reduced fallback).`);
    }
    lines.push('Old HUD label "27,596 visible tris" = canonical body render-triangle count from the hm08 render mesh (including eyes/teeth/lashes); it is not physical collision faces, not the equipped/submitted total and not a reduced count.');
    return lines.join('\n');
  }

  function geometryTierGuidance(sel) {
    if (sel.algorithm === 'clustering') return 'REJECTED F6 spatial-clustering comparison baseline (not a production candidate; no preserved face/ear/finger/UV seams or helper shells)';
    if (sel.tier >= 7500) return 'closeup quality candidate (higher-count option; owner selects target/quality)';
    if (sel.tier >= 5000) return 'balanced ~5k candidate (owner selects target/quality; compact preview, not production acceptance)';
    if (sel.tier >= 2500) return 'mid-distance candidate; not a closeup acceptance goal';
    return 'distant experimental tier; not a closeup acceptance goal';
  }

  function formatGeometryQuality() {
    const ge = app.geometry;
    const sel = geometrySelection();
    const guide = geometryTierGuidance(sel);
    if (!ge.data || ge.status === 'error' || ge.lastTopologyKey !== geometryTopologyKey(sel)) {
      if (!ge.active) return `Canonical geometry shown. ${guide}. Click Generate / preview selected.`;
      if (ge.status === 'generating') return `Generating ${sel.algorithm}@${sel.tier} in Rust… canonical shown until ready. ${guide}.`;
      if (ge.status === 'stale') return `STALE — state/selection changed; previous derivative hidden while regeneration is queued. ${guide}.`;
      return `No derivative ready. ${guide}.`;
    }
    const m = ge.data.measurement;
    if (!m) return `Derivative ready (${sel.algorithm}@${sel.tier}); no measurement payload.`;
    const mm = (a) => (Number(a) * 1000).toFixed(3);
    const regions = Object.entries(m.neutral_region_surface_error_m || {}).map(([k, v]) => `${k} ${mm(v[0])}/${mm(v[1])}/${mm(v[2])} mm`).join(' · ');
    const partsErr = Object.entries(m.neutral_part_surface_error_m || {}).map(([k, v]) => `${k} ${mm(v[0])} mm`).join(' · ');
    return [
      `${guide}.`,
      `Surface error vs visible canonical (mean/p95/max mm): body ${mm(m.neutral_body_surface_error_m[0])}/${mm(m.neutral_body_surface_error_m[1])}/${mm(m.neutral_body_surface_error_m[2])} · walking ${mm(m.walking_body_surface_error_m[0])}/${mm(m.walking_body_surface_error_m[1])}/${mm(m.walking_body_surface_error_m[2])}`,
      regions ? `Regions source→derivative (mean/p95/max mm): ${regions}` : '',
      partsErr ? `Garment/part error (mean mm): ${partsErr}` : '',
      `Topology: nonmanifold edges ${m.nonmanifold_edges} · degenerate tris ${m.degenerate_triangles} · folded edge pairs ${m.folded_edge_pairs} · weights normalized ${m.all_weights_normalized ? 'yes' : 'NO'} (max sum error ${Number(m.max_weight_sum_error || 0).toExponential(2)}) · min tri area ${Number(m.min_triangle_area_m2 || 0).toExponential(2)} m² · normal error (unsigned nearest face) ${Number(m.neutral_normal_error_deg?.[0] || 0).toFixed(2)}/${Number(m.neutral_normal_error_deg?.[1] || 0).toFixed(2)}/${Number(m.neutral_normal_error_deg?.[2] || 0).toFixed(2)}° mean/p95/max · UV degenerate ${m.uv_degenerate_triangles ?? 0}/${m.canonical_uv_degenerate_triangles ?? 0} (reduced/source) · UV seam clusters ${m.uv_seam_clusters ?? 0} · UV non-finite ${m.uv_nonfinite_components ?? 0}`,
      `Cost: ${Number(m.generation_ms).toFixed(1)} ms Rust (preview round-trip ${Number(ge.previewTotalMs).toFixed(0)} ms) · topology ${(Number(m.topology_memory_bytes || 0) / 1024).toFixed(0)} KiB · GLB static ${m.glb_static_bytes ? `${(m.glb_static_bytes / 1024).toFixed(0)} KiB` : 'not generated in preview'} / animated ${m.glb_animated_bytes ? `${(m.glb_animated_bytes / 1024).toFixed(0)} KiB` : 'not generated in preview'}`,
    ].filter(Boolean).join('\n');
  }

  function formatGeometryDiagnostics() {
    const ge = app.geometry;
    if (!ge.data || !ge.data.measurement) {
      return 'No reduced topology generated yet. Canonical state remains untouched; no runtime LOD or automatic mesh substitution is performed outside this explicit preview/export.';
    }
    const lines = [...(ge.data.measurement.notes || [])];
    const unsupported = ge.data.counts?.reduced?.untouched_parts || [];
    lines.push(`Reduced preview/export keeps untouched rigid parts: ${unsupported.length ? unsupported.join(', ') : 'none'}. Live cloth/secondary solvers are omitted and reported as unsupported effects in reduced GLB metadata.`);
    if (ge.showCanonicalSide) lines.push('A/B view is currently showing canonical geometry (A); the selected reduced derivative (B) remains staged for toggle/export.');
    if (app.animation.playing && ge.status === 'ready') lines.push(`Reduced animation is skinned locally from Rust-derived reduced topology/weights and the same synchronized pose/skin matrices; t=${app.animation.time.toFixed(2)} s.`);
    return lines.join('\n');
  }

  function updateGeometryUi() {
    if (!$('geometry-status')) return;
    const ge = app.geometry;
    const sel = geometrySelection();
    const statusEl = $('geometry-status');
    let label = 'Geometry: CANONICAL · no derivative selected';
    let statusClass = 'disabled';
    if (ge.active) {
      if (ge.status === 'generating') {
        label = `Geometry: GENERATING · ${sel.algorithm}@${sel.tier} · canonical shown until ready`;
        statusClass = 'generating';
      } else if (ge.status === 'stale') {
        label = `Geometry: STALE · ${sel.algorithm}@${sel.tier} · state/selection changed — regeneration queued`;
        statusClass = 'stale';
      } else if (ge.status === 'error') {
        label = `Geometry: ERROR · ${ge.error || 'reduction failed'} · canonical shown (no reduced fallback)`;
        statusClass = 'error';
      } else if (ge.status === 'ready' && ge.data) {
        if (ge.showCanonicalSide) {
          label = `Geometry: A/B CANONICAL (A) · selected ${sel.algorithm}@${sel.tier} reduced ready`;
          statusClass = 'static_comparison';
        } else {
          label = `Geometry: READY — REDUCED (B) · ${sel.algorithm}@${sel.tier}${app.animation.playing ? ' · animation synced' : ''}`;
          statusClass = 'ready';
        }
      }
    }
    setStatusLine('geometry-status', label, statusClass);
    const ready = !!(ge.active && ge.status === 'ready' && ge.data && ge.lastTopologyKey === geometryTopologyKey(sel));
    const abBtn = $('geometry-ab-btn');
    if (abBtn) {
      if (abBtn.disabled !== !ready) abBtn.disabled = !ready;
      const want = ge.showCanonicalSide ? 'A/B: show reduced (B)' : 'A/B: show canonical (A)';
      if (abBtn.textContent !== want) abBtn.textContent = want;
    }
    const expBtn = $('geometry-export-btn');
    if (expBtn) {
      const wantDisabled = !(ready && geometryReadyForCurrent());
      if (expBtn.disabled !== wantDisabled) expBtn.disabled = wantDisabled;
      const want = `Export selected reduced GLB (${sel.algorithm}@${sel.tier})`;
      if (expBtn.textContent !== want) expBtn.textContent = want;
    }
    const genBtn = $('geometry-generate-btn');
    if (genBtn) {
      const want = ge.active ? 'Regenerate selected' : 'Generate / preview selected';
      if (genBtn.textContent !== want) genBtn.textContent = want;
    }
    const prog = $('geometry-progress');
    const pv = $('geometry-progress-val');
    if (prog && pv) {
      let value = 0, text = 'idle';
      if (ge.status === 'ready' && ge.active) {
        value = 100;
        const rustMs = ge.data?.measurement?.generation_ms;
        text = `ready · ${Number(ge.previewTotalMs || 0).toFixed(0)} ms preview${rustMs != null ? ` (Rust ${Number(rustMs).toFixed(0)} ms)` : ''}`;
      } else if (ge.status === 'generating') {
        if (!ge.progressTimer) {
          const elapsed = Math.max(0, performance.now() - ge.startedAt);
          value = Math.min(92, Math.max(5, (elapsed / 1800) * 85));
          text = `${sel.algorithm}@${sel.tier} · Rust reducing · ${(elapsed / 1000).toFixed(1)} s`;
        } else {
          value = Number(prog.value), text = pv.textContent;
        }
      } else if (ge.status === 'stale') {
        value = 25; text = 'stale — regeneration queued';
      } else if (ge.status === 'error') {
        value = 0; text = 'error';
      }
      if (prog.value !== value) prog.value = value;
      if (pv.textContent !== text) pv.textContent = text;
    }
    const setText = (id, text) => { const el = $(id); if (el && el.textContent !== text) el.textContent = text; };
    setText('geometry-quality', formatGeometryQuality());
    setText('geometry-counts', formatGeometryCounts());
    setText('geometry-diagnostics', formatGeometryDiagnostics());
    if (app.mesh && app.partsLibrary) {
      const cc = computeCanonicalCounts();
      let meshLine = `mesh: canonical visible submitted ${cc.visibleSubmitted} render tris = body ${cc.bodySubmitted} (${cc.masked} masked of ${cc.bodySource} source) + parts ${cc.parts} [hair ${cc.hair}, clothing ${cc.clothing}, armor/worn ${cc.armor_worn}, weapon ${cc.weapon}, shield ${cc.shield}]; canonical render verts ${cc.totalRenderVertices}`;
      if (ge.active && ge.status === 'ready' && ge.data && ge.lastTopologyKey === geometryTopologyKey(sel)) {
        const r = ge.data.counts?.reduced;
        if (r) meshLine += ` · reduced ${sel.algorithm}@${sel.tier}: ${r.humanoid_triangles_excl_weapons} humanoid + ${Number(r.weapon_triangles) + Number(r.shield_triangles)} weapon/shield = ${r.visible_submitted_triangles} submitted render tris / ${r.render_vertices} render verts`;
      }
      setText('status-mesh', meshLine);
    }
  }

  function geometryProgressStart() {
    const ge = app.geometry;
    if (ge.progressTimer) clearInterval(ge.progressTimer);
    ge.progressTimer = setInterval(() => {
      if (ge.status !== 'generating') return;
      const sel = geometrySelection();
      const elapsed = Math.max(0, performance.now() - ge.startedAt);
      const prog = $('geometry-progress');
      const pv = $('geometry-progress-val');
      if (prog) prog.value = Math.min(92, Math.max(5, (elapsed / 1800) * 85));
      if (pv) pv.textContent = `${sel.algorithm}@${sel.tier} · Rust reducing · ${(elapsed / 1000).toFixed(1)} s`;
    }, 80);
  }

  function geometryProgressStop(clearOnly = false) {
    const ge = app.geometry;
    if (ge.progressTimer) {
      clearInterval(ge.progressTimer);
      ge.progressTimer = null;
    }
    if (!clearOnly) updateGeometryUi();
  }

  function geometryDisplayedTransformedPositions(desc, canonicalArr) {
    // canonical -> viewer coordinate transform used by Three geometry.
    const out = new Float32Array(canonicalArr.length);
    for (let i = 0; i < canonicalArr.length; i += 3) {
      out[i] = -canonicalArr[i];
      out[i + 1] = canonicalArr[i + 2];
      out[i + 2] = canonicalArr[i + 1];
    }
    return out;
  }

  function flattenVec3Array(values) {
    if (!values) return new Float32Array(0);
    if (Array.isArray(values[0]) || ArrayBuffer.isView(values[0])) {
      const out = new Float32Array(values.length * 3);
      for (let i = 0; i < values.length; i++) {
        const v = values[i];
        out[i * 3] = Number(v[0]); out[i * 3 + 1] = Number(v[1]); out[i * 3 + 2] = Number(v[2]);
      }
      return out;
    }
    const out = new Float32Array(values.length);
    for (let i = 0; i < values.length; i++) out[i] = Number(values[i]);
    return out;
  }

  function flattenVec2Array(values) {
    if (!values) return new Float32Array(0);
    if (Array.isArray(values[0]) || ArrayBuffer.isView(values[0])) {
      const out = new Float32Array(values.length * 2);
      for (let i = 0; i < values.length; i++) {
        const v = values[i];
        out[i * 2] = Number(v[0]); out[i * 2 + 1] = Number(v[1]);
      }
      return out;
    }
    const out = new Float32Array(values.length);
    for (let i = 0; i < values.length; i++) out[i] = Number(values[i]);
    return out;
  }

  function clearGeometryGroup() {
    const viewer = app.viewer;
    if (!viewer || !viewer.reducedGroup) return;
    for (const child of [...viewer.reducedGroup.children]) {
      viewer.reducedGroup.remove(child);
      child.geometry?.dispose?.();
      if (Array.isArray(child.material)) child.material.forEach((m) => m?.dispose?.());
      else child.material?.dispose?.();
    }
    viewer.reducedGroup.visible = false;
    viewer.reducedMeshes = [];
    viewer.reducedMaterials = [];
  }

  function buildReducedMeshes(data) {
    const viewer = app.viewer;
    if (!viewer || !viewer.reducedGroup) return;
    clearGeometryGroup();
    for (const desc of (data.reduced || [])) {
      const posed = flattenVec3Array(desc.positions);
      const rest = flattenVec3Array(desc.rest_positions || desc.positions);
      const posedNrm = flattenVec3Array(desc.normals);
      if (!posed.length || !rest.length || posed.length !== rest.length) continue;
      const n = posed.length / 3;
      const pos = geometryDisplayedTransformedPositions(desc, posed);
      const nrm = new Float32Array(n * 3);
      for (let i = 0; i < n; i++) {
        nrm[i * 3] = -posedNrm[i * 3]; nrm[i * 3 + 1] = posedNrm[i * 3 + 2]; nrm[i * 3 + 2] = posedNrm[i * 3 + 1];
      }
      const uv = flattenVec2Array(desc.uvs);
      const indices = Uint32Array.from(desc.indices || []);
      const geo = new THREE.BufferGeometry();
      geo.setAttribute('position', new THREE.BufferAttribute(pos, 3));
      geo.setAttribute('normal', new THREE.BufferAttribute(nrm, 3));
      if (uv.length) geo.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
      geo.setIndex(new THREE.BufferAttribute(indices, 1));
      geo.computeBoundingBox();
      geo.computeBoundingSphere();
      const isBody = desc.kind === 'body';
      const mat = new THREE.MeshStandardMaterial({
        color: 0xffffff,
        roughness: isBody ? 0.78 : Number(desc.roughness ?? 0.7),
        metalness: isBody ? 0.0 : Number(desc.metallic ?? 0.0),
        side: isBody ? THREE.FrontSide : (desc.double_sided ? THREE.DoubleSide : THREE.FrontSide),
        transparent: false,
        opacity: 1.0,
      });
      if (desc.texture) mat.map = partDiffuse(viewer.modularParts.get(desc.part_id)?.data);
      const mesh = new THREE.Mesh(geo, mat);
      mesh.userData.characterPart = isBody ? 'reduced_body' : `reduced_${desc.part_id}`;
      mesh.userData.geometryPreview = true;
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      mesh.frustumCulled = false;
      mesh.visible = true;
      viewer.reducedGroup.add(mesh);
      const counts = new Uint8Array(n);
      const jidx = [];
      const wval = [];
      const dominant = new Uint16Array(n);
      (desc.weights || []).forEach((entries, vi) => {
        if (vi >= n) return;
        const e = entries || [];
        const k = Math.min(4, e.length);
        counts[vi] = k;
        let bestW = -1;
        for (let s = 0; s < k; s++) {
          const j = Number(e[s][0]); const w = Number(e[s][1]);
          jidx.push(j); wval.push(w);
          if (w > bestW) { bestW = w; dominant[vi] = j; }
        }
      });
      const entry = {
        desc, mesh, geometry: geo, material: mat,
        rest, posedNormals: posedNrm, indices,
        vertexCount: n,
        weightsTyped: { counts, jointIndices: Uint16Array.from(jidx), weights: Float32Array.from(wval), dominant },
        hasPoseLift: !!desc.part_id && desc.part_id === 'cc0_elegant_blouse',
        skinnedPositions: null,
        normAccum: null,
      };
      viewer.reducedMeshes.push(entry);
      viewer.reducedMaterials.push(mat);
    }
    syncReducedMaterials();
  }

  function syncReducedMaterials() {
    const viewer = app.viewer;
    if (!viewer || !viewer.reducedMeshes) return;
    const wire = !!app.geometry.wireframe || !!$('toggle-wireframe')?.classList.contains('active');
    for (const entry of viewer.reducedMeshes) {
      const desc = entry.desc;
      const mat = entry.material;
      if (!mat) continue;
      if (desc.kind === 'body') {
        const info = (app.mesh?.materials || []).find((m) => m.id === desc.material_id);
        let hex = info?.base_color || desc.color || '#C8A590';
        applyPigment(mat, info?.key, app.state?.materials?.look);
        if (app.state?.materials?.look === 'clay') {
          hex = app.catalog?.material_controls?.clay_srgb || '#B9B4AD';
        } else if (info?.tintable_skin) {
          hex = app.state?.materials?.skin_srgb || hex;
        } else if (info?.key === 'eyes') {
          hex = app.state?.materials?.eyes_srgb || hex;
        }
        mat.color.setStyle(hex, THREE.SRGBColorSpace);
        mat.roughness = info?.roughness ?? 0.78;
        mat.metalness = 0;
      } else {
        const inst = app.state ? partInstance(desc.part_id) : null;
        if (inst) mat.color.setStyle(effectiveTintHex(inst), THREE.SRGBColorSpace);
        mat.roughness = Number(inst?.roughness ?? desc.roughness ?? 0.7);
        mat.metalness = Number(inst?.metallic ?? desc.metallic ?? 0.0);
        const opacity = Number(inst?.opacity ?? desc.opacity ?? 1.0);
        mat.opacity = opacity;
        const blend = opacity < 0.999;
        if (mat.transparent !== blend) { mat.transparent = blend; mat.needsUpdate = true; }
        mat.depthWrite = !blend;
      }
      mat.wireframe = wire;
    }
  }

  function updateReducedPreviewFromLocal(skinMats, pose) {
    const viewer = app.viewer;
    if (!viewer || !geometryShowingReduced() || !skinMats) return;
    const bind = app.localPlayback?.bind;
    const angleOf = (name) => {
      const r = pose?.[name]?.rotation || [0, 0, 0, 1];
      const w = Math.min(1, Math.max(0, Math.abs(r[3])));
      return 2 * Math.acos(w);
    };
    const needLift = viewer.reducedMeshes.some((e) => e.hasPoseLift);
    const shoulder = needLift ? Math.max(angleOf('mixamorig:LeftArm'), angleOf('mixamorig:RightArm')) : 0;
    const elbow = needLift ? Math.max(angleOf('mixamorig:LeftForeArm'), angleOf('mixamorig:RightForeArm')) : 0;
    const neck = needLift ? Math.max(angleOf('mixamorig:Neck'), angleOf('mixamorig:Head')) : 0;
    for (const entry of viewer.reducedMeshes) {
      const n = entry.vertexCount;
      const rest = entry.rest;
      const wd = entry.weightsTyped;
      const out = entry.skinnedPositions || (entry.skinnedPositions = new Float32Array(n * 3));
      const posAttr = entry.geometry.attributes.position;
      const nrmAttr = entry.geometry.attributes.normal;
      const posArr = posAttr.array;
      let wOff = 0;
      for (let vi = 0; vi < n; vi++) {
        const x = rest[vi * 3], y = rest[vi * 3 + 1], z = rest[vi * 3 + 2];
        const cnt = wd.counts[vi];
        let dxr = 0, dyr = 0, dzr = 0;
        if (entry.hasPoseLift && bind && cnt > 0) {
          const jb = bind.joints[wd.dominant[vi]];
          if (jb) {
            const name = jb.name || '';
            const isArm = name.includes('Arm') || name.includes('ForeArm') || name.includes('Hand');
            if (isArm) {
              const s = name.includes('Arm') ? shoulder : elbow;
              if (s > 1e-4) {
                let ax = jb.bind_tail[0] - jb.bind_head[0], ay = jb.bind_tail[1] - jb.bind_head[1], az = jb.bind_tail[2] - jb.bind_head[2];
                const al = Math.hypot(ax, ay, az) || 1; ax /= al; ay /= al; az /= al;
                const vx = x - jb.bind_head[0], vy = y - jb.bind_head[1], vz = z - jb.bind_head[2];
                const dot = vx * ax + vy * ay + vz * az;
                const rx = vx - ax * dot, ry = vy - ay * dot, rz = vz - az * dot;
                const rl = Math.hypot(rx, ry, rz);
                if (rl > 1e-12) {
                  const amount = Math.min(0.004 * Math.sin(s * 0.5), 0.0035);
                  dxr = rx / rl * amount; dyr = ry / rl * amount; dzr = rz / rl * amount;
                }
              }
            } else if (z > 1.30 && neck > 1e-4) {
              const rl = Math.hypot(x, y);
              if (rl > 1e-12) {
                const amount = Math.min(0.003 * Math.sin(neck * 0.5), 0.0025);
                dxr = x / rl * amount; dyr = y / rl * amount;
              }
            }
          }
        }
        let qx = 0, qy = 0, qz = 0;
        const px = x + dxr, py = y + dyr, pz = z + dzr;
        for (let k = 0; k < cnt; k++) {
          const ji = wd.jointIndices[wOff + k];
          const w = wd.weights[wOff + k];
          const m = skinMats[ji];
          if (!m) continue;
          qx += (m[0] * px + m[4] * py + m[8] * pz + m[12]) * w;
          qy += (m[1] * px + m[5] * py + m[9] * pz + m[13]) * w;
          qz += (m[2] * px + m[6] * py + m[10] * pz + m[14]) * w;
        }
        wOff += cnt;
        out[vi * 3] = qx; out[vi * 3 + 1] = qy; out[vi * 3 + 2] = qz;
        posArr[vi * 3] = -qx; posArr[vi * 3 + 1] = qz; posArr[vi * 3 + 2] = qy;
      }
      const accum = entry.normAccum || (entry.normAccum = new Float64Array(n * 3));
      accum.fill(0);
      const tris = entry.indices;
      for (let ti = 0; ti < tris.length; ti += 3) {
        const ia = tris[ti], ib = tris[ti + 1], ic = tris[ti + 2];
        const ax = ia * 3, bx = ib * 3, cx = ic * 3;
        const e1x = out[bx] - out[ax], e1y = out[bx + 1] - out[ax + 1], e1z = out[bx + 2] - out[ax + 2];
        const e2x = out[cx] - out[ax], e2y = out[cx + 1] - out[ax + 1], e2z = out[cx + 2] - out[ax + 2];
        const nx = e1y * e2z - e1z * e2y;
        const ny = e1z * e2x - e1x * e2z;
        const nz = e1x * e2y - e1y * e2x;
        if (nx * nx + ny * ny + nz * nz < 1e-24) continue;
        accum[ax] += nx; accum[ax + 1] += ny; accum[ax + 2] += nz;
        accum[bx] += nx; accum[bx + 1] += ny; accum[bx + 2] += nz;
        accum[cx] += nx; accum[cx + 1] += ny; accum[cx + 2] += nz;
      }
      const nrmArr = nrmAttr.array;
      for (let vi = 0; vi < n; vi++) {
        const nx = accum[vi * 3], ny = accum[vi * 3 + 1], nz = accum[vi * 3 + 2];
        const len = Math.hypot(nx, ny, nz);
        if (len > 1e-12) {
          const x = nx / len, y = ny / len, z = nz / len;
          nrmArr[vi * 3] = -x; nrmArr[vi * 3 + 1] = z; nrmArr[vi * 3 + 2] = y;
        }
      }
      posAttr.needsUpdate = true;
      nrmAttr.needsUpdate = true;
      entry.geometry.computeBoundingBox();
      entry.geometry.computeBoundingSphere();
    }
  }

  function applyGeometryPreview(data, sel, topologyKey, requestKey, elapsedMs) {
    const ge = app.geometry;
    ge.data = data;
    ge.algorithm = sel.algorithm;
    ge.tier = sel.tier;
    ge.lastTopologyKey = topologyKey;
    ge.lastRequestKey = requestKey;
    ge.pendingKey = null;
    ge.error = '';
    ge.status = 'ready';
    ge.previewTotalMs = Number(data.preview_total_ms || elapsedMs || 0);
    buildReducedMeshes(data);
    geometryProgressStop(true);
    updateGeometryUi();
    syncPartVisibility();
    if (app.animation.playing && app.localPlayback?.bind && app.localPlayback?.skinMats) {
      updateReducedPreviewFromLocal(app.localPlayback.skinMats, app.state?.rig?.pose || {});
    }
  }

  async function requestGeometryPreview(opts = {}) {
    const ge = app.geometry;
    if (!ge.active || !app.state) return null;
    const sel = geometrySelection();
    ge.algorithm = sel.algorithm;
    ge.tier = sel.tier;
    const topologyKey = geometryTopologyKey(sel);
    const requestKey = geometryRequestKey(sel);
    if (!opts.force && ge.status === 'ready' && ge.data && ge.lastRequestKey === requestKey && ge.lastTopologyKey === topologyKey) {
      updateGeometryUi();
      return ge.data;
    }
    if (ge.staleTimer) { clearTimeout(ge.staleTimer); ge.staleTimer = null; }
    if (ge.controller) { try { ge.controller.abort(); } catch (_) {} ge.controller = null; }
    const token = ++ge.requestToken;
    const controller = new AbortController();
    ge.controller = controller;
    ge.status = 'generating';
    ge.pendingKey = requestKey;
    ge.error = '';
    ge.startedAt = performance.now();
    updateGeometryUi();
    geometryProgressStart();
    const stateSnapshot = clone(app.state);
    const t0 = performance.now();
    try {
      const res = await fetch('/api/phase-f/reduction', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ state: stateSnapshot, target: sel.tier, algorithm: sel.algorithm, preview: true }),
        signal: controller.signal,
      });
      if (token !== ge.requestToken) return null;
      let data = null;
      try { data = await res.json(); } catch (_) {}
      if (!res.ok) {
        const msg = data?.error?.message || `HTTP ${res.status}`;
        throw new Error(msg);
      }
      if (token !== ge.requestToken) return null;
      applyGeometryPreview(data, sel, topologyKey, requestKey, performance.now() - t0);
      return data;
    } catch (err) {
      if (err?.name === 'AbortError' || token !== ge.requestToken) return null;
      ge.status = 'error';
      ge.error = err?.message || String(err);
      ge.data = null;
      ge.lastTopologyKey = null;
      ge.lastRequestKey = null;
      ge.pendingKey = null;
      geometryProgressStop(true);
      clearGeometryGroup();
      updateGeometryUi();
      syncPartVisibility();
      showToast(`Geometry optimization failed: ${ge.error}`, true);
      return null;
    } finally {
      if (token === ge.requestToken) ge.controller = null;
    }
  }

  function geometryOnStateChanged() {
    const ge = app.geometry;
    if (!ge.active) { updateGeometryUi(); return; }
    if (!app.state) return;
    const sel = geometrySelection();
    ge.algorithm = sel.algorithm;
    ge.tier = sel.tier;
    const topoKey = geometryTopologyKey(sel);
    const reqKey = geometryRequestKey(sel);
    if (ge.status === 'ready' && ge.data && ge.lastTopologyKey === topoKey && ge.lastRequestKey === reqKey) {
      updateGeometryUi();
      return;
    }
    if (ge.status === 'generating' && ge.pendingKey === reqKey) return;
    if (ge.controller) { try { ge.controller.abort(); } catch (_) {} ge.controller = null; }
    ge.requestToken++;
    ge.status = 'stale';
    ge.error = '';
    ge.pendingKey = reqKey;
    geometryProgressStop(true);
    updateGeometryUi();
    syncPartVisibility();
    if (ge.staleTimer) clearTimeout(ge.staleTimer);
    ge.staleTimer = setTimeout(() => {
      ge.staleTimer = null;
      if (ge.active) requestGeometryPreview();
    }, 260);
  }

  function onGeometryGenerate() {
    const ge = app.geometry;
    const sel = geometrySelection();
    ge.active = true;
    ge.algorithm = sel.algorithm;
    ge.tier = sel.tier;
    ge.showCanonicalSide = false;
    if (ge.staleTimer) { clearTimeout(ge.staleTimer); ge.staleTimer = null; }
    updateGeometryUi();
    return requestGeometryPreview({ force: true });
  }

  function resetGeometryPreview() {
    const ge = app.geometry;
    if (ge.controller) { try { ge.controller.abort(); } catch (_) {} ge.controller = null; }
    if (ge.staleTimer) { clearTimeout(ge.staleTimer); ge.staleTimer = null; }
    if (ge.progressTimer) { clearInterval(ge.progressTimer); ge.progressTimer = null; }
    ge.requestToken++;
    ge.active = false;
    ge.status = 'canonical';
    ge.data = null;
    ge.lastTopologyKey = null;
    ge.lastRequestKey = null;
    ge.pendingKey = null;
    ge.showCanonicalSide = false;
    ge.error = '';
    clearGeometryGroup();
    updateGeometryUi();
    syncPartVisibility();
  }

  function toggleGeometryAb() {
    const ge = app.geometry;
    if (!ge.active || ge.status !== 'ready' || !ge.data) return;
    ge.showCanonicalSide = !ge.showCanonicalSide;
    if (!ge.showCanonicalSide && app.localPlayback?.bind && app.localPlayback?.skinMats && app.state?.rig) {
      updateReducedPreviewFromLocal(app.localPlayback.skinMats, app.state.rig.pose || {});
    }
    updateGeometryUi();
    syncPartVisibility();
  }

  function onGeometrySelectionChanged() {
    const ge = app.geometry;
    const sel = geometrySelection();
    ge.algorithm = sel.algorithm;
    ge.tier = sel.tier;
    if (ge.active) {
      geometryOnStateChanged();
    } else {
      updateGeometryUi();
    }
  }

  async function exportSelectedReducedGlb() {
    if (!geometryReadyForCurrent()) {
      showToast('No current reduced derivative preview; generate it first (no silent canonical export)', true);
      return;
    }
    const ge = app.geometry;
    const sel = geometrySelection();
    setLoading(true);
    try {
      const res = await fetch(`/api/export?format=glb_reduced&target=${encodeURIComponent(sel.tier)}&algorithm=${encodeURIComponent(sel.algorithm)}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(clone(app.state)),
      });
      if (!res.ok) {
        let msg = `HTTP ${res.status}`;
        try { const e = await res.json(); if (e?.error?.message) msg = e.error.message; } catch (_) {}
        throw new Error(msg);
      }
      const blob = await res.blob();
      const disposition = res.headers.get('Content-Disposition') || '';
      const match = disposition.match(/filename="([^"]+)"/i);
      const filename = match ? match[1] : `${slugName()}_reduced_${sel.tier}_${sel.algorithm}.glb`;
      downloadBlob(blob, filename);
      showToast(`Exported ${filename} (${sel.algorithm}@${sel.tier}, ${blob.size} bytes)`);
    } catch (err) {
      showToast(`Reduced GLB export failed: ${err.message}`, true);
    } finally {
      setLoading(false);
    }
  }

  function bindGeometryEvents() {
    $('geometry-generate-btn')?.addEventListener('click', () => { onGeometryGenerate(); });
    $('geometry-reset-btn')?.addEventListener('click', resetGeometryPreview);
    $('geometry-ab-btn')?.addEventListener('click', toggleGeometryAb);
    $('geometry-export-btn')?.addEventListener('click', () => { exportSelectedReducedGlb(); });
    $('geometry-algorithm')?.addEventListener('change', onGeometrySelectionChanged);
    $('geometry-tier')?.addEventListener('change', onGeometrySelectionChanged);
    $('geometry-wireframe')?.addEventListener('change', (e) => {
      const on = !!e.target.checked;
      app.geometry.wireframe = on;
      const topBtn = $('toggle-wireframe');
      if (topBtn) topBtn.classList.toggle('active', on);
      for (const mat of app.viewer?.materials || []) if (mat) mat.wireframe = on;
      for (const part of app.viewer?.parts?.values?.() || []) if (part?.mesh?.material) part.mesh.material.wireframe = on;
      for (const mp of app.viewer?.modularParts?.values?.() || []) if (mp?.material) mp.material.wireframe = on;
      syncReducedMaterials();
    });
  }

  function waitForGeometryIdle(maxMs = 12000) {
    const start = performance.now();
    return new Promise((resolve) => {
      const tick = () => {
        const ge = app.geometry;
        if (!ge.active || (ge.status !== 'generating' && ge.status !== 'stale')) { resolve(true); return; }
        if (performance.now() - start >= maxMs) { resolve(false); return; }
        setTimeout(tick, 50);
      };
      tick();
    });
  }

  function getDisplayedReducedPositions(key) {
    const meshes = app.viewer?.reducedMeshes || [];
    const out = [];
    for (const entry of meshes) {
      const desc = entry.desc;
      const matches = key === 'all' || desc.kind === key || desc.part_id === key || desc.name === key;
      if (!matches || !entry.mesh.visible) continue;
      const arr = entry.geometry.attributes.position.array;
      for (let i = 0; i < arr.length; i += 3) {
        out.push(-arr[i], arr[i + 2], arr[i + 1]);
      }
    }
    return out.length ? out : null;
  }

  // ---------- UI construction ----------
  function createControlRow(control, interactive = true) {
    const row = document.createElement('div');
    row.className = 'control-row';
    row.dataset.controlId = control.id;

    const head = document.createElement('div');
    head.className = 'control-head';
    const label = document.createElement('label');
    label.className = 'control-label';
    label.textContent = control.label;
    label.htmlFor = `ctl-${control.id.replace(/[^A-Za-z0-9_-]/g, '_')}`;
    const idLine = document.createElement('span');
    idLine.className = 'control-id';
    idLine.textContent = control.id;
    label.appendChild(idLine);
    const valueEl = document.createElement('span');
    valueEl.className = 'control-value';
    valueEl.textContent = '0.00';
    const resetBtn = document.createElement('button');
    resetBtn.type = 'button';
    resetBtn.className = 'control-reset';
    resetBtn.title = 'Reset this slider';
    resetBtn.textContent = '↺';
    head.append(label, valueEl, resetBtn);

    const input = document.createElement('input');
    input.type = 'range';
    input.min = String(control.min);
    input.max = String(control.max);
    input.step = '0.01';
    input.value = '0';
    input.id = label.htmlFor;
    input.setAttribute('aria-label', control.label);

    row.append(head, input);
    if (!app.controlElements.has(control.id)) app.controlElements.set(control.id, []);
    app.controlElements.get(control.id).push({ row, input, valueEl, resetBtn });

    if (interactive) {
      input.addEventListener('input', () => {
        const value = parseFloat(input.value);
        onSliderInput(control, value, true);
      });
      input.addEventListener('pointerup', () => { app.lastEditKey = null; });
      input.addEventListener('keyup', () => { app.lastEditKey = null; });
      resetBtn.addEventListener('click', () => {
        pushUndo();
        onSliderInput(control, 0, false);
      });
    }
    return row;
  }

  function buildSwatchesFor(wrapId, palette, kind) {
    const wrap = $(wrapId);
    wrap.innerHTML = '';
    for (const sw of palette) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'swatch';
      b.style.background = sw.skin_srgb;
      b.title = `${sw.name} (${sw.skin_srgb})`;
      b.dataset.color = sw.skin_srgb;
      b.dataset.kind = kind;
      b.setAttribute('aria-label', sw.name);
      b.addEventListener('click', () => {
        pushUndo();
        if (kind === 'skin') setSkinColor(sw.skin_srgb, false);
        else setEyeColor(sw.skin_srgb, false);
      });
      wrap.appendChild(b);
    }
  }

  function createMacroRow(control) {
    const row = document.createElement('div');
    row.className = 'control-row macro-row';
    row.dataset.macroId = control.id;
    const head = document.createElement('div');
    head.className = 'control-head';
    const label = document.createElement('label');
    label.className = 'control-label';
    label.textContent = control.label;
    label.title = control.note || control.id;
    label.htmlFor = `macro-${control.id.replace(/[^A-Za-z0-9_-]/g, '_')}`;
    const idLine = document.createElement('span');
    idLine.className = 'control-id';
    idLine.textContent = control.id;
    label.appendChild(idLine);
    const valueEl = document.createElement('span');
    valueEl.className = 'control-value';
    valueEl.textContent = '0.00';
    const resetBtn = document.createElement('button');
    resetBtn.type = 'button';
    resetBtn.className = 'control-reset';
    resetBtn.title = 'Reset this macro value';
    resetBtn.textContent = '↺';
    head.append(label, valueEl, resetBtn);
    const input = document.createElement('input');
    input.type = 'range';
    input.min = String(control.min);
    input.max = String(control.max);
    input.step = '0.01';
    input.value = String(control.default);
    input.id = label.htmlFor;
    input.setAttribute('aria-label', control.label);
    row.append(head, input);
    if (!app.macroElements.has(control.id)) app.macroElements.set(control.id, []);
    app.macroElements.get(control.id).push({ row, input, valueEl });
    input.addEventListener('input', () => {
      onMacroInput(control, parseFloat(input.value), true);
    });
    input.addEventListener('pointerup', () => { app.lastEditKey = null; });
    input.addEventListener('keyup', () => { app.lastEditKey = null; });
    resetBtn.addEventListener('click', () => {
      pushUndo();
      onMacroInput(control, control.default, false);
    });
    return row;
  }

  function setupRigUi() {
    const rig = app.rig;
    if (!rig) return;
    app.rigJointByName = new Map();
    app.rigJointByIndex = new Map();
    app.rigChildren = new Map();
    for (const joint of rig.joints) {
      app.rigJointByName.set(joint.name, joint);
      app.rigJointByIndex.set(joint.index, joint);
      app.rigChildren.set(joint.name, []);
    }
    for (const joint of rig.joints) {
      if (joint.parent && app.rigChildren.has(joint.parent)) {
        app.rigChildren.get(joint.parent).push(joint.name);
      }
    }
    for (const list of app.rigChildren.values()) {
      list.sort((a, b) => app.rigJointByName.get(a).index - app.rigJointByName.get(b).index);
    }
    const root = rig.joints.find((j) => j.parent === null) || rig.joints[0];
    if (!app.rigJointByName.has(app.rigSelectedJoint)) app.rigSelectedJoint = root.name;

    // 3D joint-name DOM labels.
    const labelsHost = $('rig-labels');
    labelsHost.innerHTML = '';
    app.rigLabelEls = new Map();
    for (const joint of rig.joints) {
      const el = document.createElement('div');
      el.className = 'rig-label';
      el.textContent = joint.name.replace(/^mixamorig:/, '');
      el.hidden = true;
      labelsHost.appendChild(el);
      app.rigLabelEls.set(joint.name, el);
    }

    // FK motion preset buttons.
    const presetHost = $('rig-presets');
    presetHost.innerHTML = '';
    app.rigPresetButtons = [];
    for (const def of RIG_PRESET_DEFS) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'btn small';
      btn.dataset.rigPreset = def.id;
      btn.textContent = def.label;
      btn.addEventListener('click', () => applyRigPreset(def.id));
      presetHost.appendChild(btn);
      app.rigPresetButtons.push(btn);
    }

    // Selectable hierarchical joint list.
    const treeHost = $('rig-joint-tree');
    treeHost.innerHTML = '';
    app.rigTreeButtons = new Map();
    const addJoint = (name, depth) => {
      const joint = app.rigJointByName.get(name);
      if (!joint || app.rigTreeButtons.has(name)) return;
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'rig-joint-btn' + (joint.leaf_marker ? ' leaf' : '');
      btn.dataset.jointName = name;
      btn.style.paddingLeft = `${4 + depth * 9}px`;
      btn.title = `${joint.name} · ${joint.role} · ${joint.semantic_alias}${joint.weighted ? ' · weighted deform' : (joint.leaf_marker ? ' · leaf/observation marker' : ' · nondeforming')}`;
      const tag = joint.role;
      btn.textContent = `${joint.name.replace(/^mixamorig:/, '')}  ·  ${tag}`;
      btn.addEventListener('click', () => selectRigJoint(name));
      treeHost.appendChild(btn);
      app.rigTreeButtons.set(name, btn);
      for (const child of app.rigChildren.get(name) || []) addJoint(child, depth + 1);
    };
    addJoint(root.name, 0);

    const diag = rig.weights_diagnostics;
    $('rig-note').textContent =
      `${rig.name}. ${rig.joint_count} joints (${rig.weighted_joint_count} weighted, ${rig.leaf_marker_joint_count} leaf/observation markers, nondeforming ${rig.motion_root} root); ${rig.socket_count ?? rig.sockets.length} authoring sockets; ${rig.semantic_aliases ? Object.keys(rig.semantic_aliases).length : 0} semantic aliases. FK only; IK/controls deferred.`;
    $('rig-status').textContent =
      `rig ready: ${diag.canonical_vertices} canonical verts · max ${diag.max_influences} influences · sum ${Number(diag.weight_sum_min).toFixed(6)}–${Number(diag.weight_sum_max).toFixed(6)} · unweighted ${diag.unweighted_vertices} · weights on root/controls/leaves ${diag.weights_on_root_controls_or_leaf_markers}`;
  }

  function setRigEnabled(enabled) {
    if (!app.state || !app.rig) return;
    const want = !!enabled;
    if (rigIsActive() === want) return;
    pushUndo();
    app.state.rig = want ? defaultRigState() : null;
    if (app.animation) app.animation.poseFromClip = false;
    markEdited();
    syncUiFromState();
    updateUndoButtons();
    requestEvaluation();
  }

  function applyRigPreset(id) {
    if (!app.rig || !app.state) return;
    if (app.animation && app.animation.playing) stopAnimationPlayback();
    if (app.animation) app.animation.poseFromClip = false;
    const def = RIG_PRESET_DEFS.find((p) => p.id === id);
    if (!def) return;
    pushUndo();
    const pose = {};
    for (const [name, euler] of Object.entries(def.pose || {})) {
      if (!app.rigJointByName.has(name)) continue;
      const entry = { rotation: quatFromEulerDeg(euler[0], euler[1], euler[2]) };
      const trans = def.translations && def.translations[name];
      if (trans) entry.translation = trans.slice();
      pose[name] = entry;
    }
    for (const [name, trans] of Object.entries(def.translations || {})) {
      if (!app.rigJointByName.has(name)) continue;
      if (!pose[name]) pose[name] = { rotation: IDENTITY_QUAT.slice() };
      pose[name].translation = trans.slice();
    }
    app.state.rig = { rig_id: app.rig.rig_id, pose };
    markEdited();
    syncUiFromState();
    updateUndoButtons();
    requestEvaluation();
    showToast(`Rig preset: ${def.label}`);
  }

  function resetRigPose() {
    if (!app.state || !app.rig) return;
    if (!app.state.rig) return;
    if (app.animation && app.animation.playing) stopAnimationPlayback();
    if (app.animation) app.animation.poseFromClip = false;
    pushUndo();
    app.state.rig = defaultRigState();
    markEdited();
    syncUiFromState();
    updateUndoButtons();
    requestEvaluation();
    showToast('Rig reset to bind pose');
  }

  function resetRigSelectedJoint() {
    if (!rigIsActive()) return;
    const name = app.rigSelectedJoint;
    if (!app.state.rig.pose[name]) return;
    if (app.animation) app.animation.poseFromClip = false;
    pushUndo();
    delete app.state.rig.pose[name];
    markEdited();
    updateRigSelectedUi();
    updateUndoButtons();
    requestEvaluation();
  }

  function onRigRotationInput(axis, rawValue) {
    if (!rigIsActive() || !Number.isFinite(rawValue)) return;
    const name = app.rigSelectedJoint;
    const euler = ['x', 'y', 'z'].map((a) => parseFloat($(`rig-rot-${a}`).value) || 0);
    euler[axis] = clamp(rawValue, -180, 180);
    setRigPoseRotationRaw(name, euler, true);
  }

  // ---------- Phase E animation playback (presentation only) ----------
  function quatSlerp(a, b, t) {
    let b0 = b[0], b1 = b[1], b2 = b[2], b3 = b[3];
    let dot = a[0]*b0 + a[1]*b1 + a[2]*b2 + a[3]*b3;
    if (dot < 0) {
      b0 = -b0; b1 = -b1; b2 = -b2; b3 = -b3;
      dot = -dot;
    }
    let raw;
    if (dot > 0.9995) {
      raw = [
        a[0] + (b0 - a[0]) * t,
        a[1] + (b1 - a[1]) * t,
        a[2] + (b2 - a[2]) * t,
        a[3] + (b3 - a[3]) * t,
      ];
    } else {
      const theta = Math.acos(clamp(dot, -1, 1));
      const sinT = Math.sin(theta);
      const w0 = Math.sin((1 - t) * theta) / sinT;
      const w1 = Math.sin(t * theta) / sinT;
      raw = [
        a[0]*w0 + b0*w1,
        a[1]*w0 + b1*w1,
        a[2]*w0 + b2*w1,
        a[3]*w0 + b3*w1,
      ];
    }
    const n = Math.hypot(raw[0], raw[1], raw[2], raw[3]);
    return n > 0 ? raw.map(v => v / n) : [0, 0, 0, 1];
  }

  function lerp3Vec(a, b, t) {
    return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
  }

  function animationDuration() {
    const clip = app.animation.clip;
    if (!clip || !clip.frames || !clip.frames.length) return 0;
    return clip.frames[clip.frames.length - 1].time;
  }

  function sampleAnimationPose(clip, variantId, time) {
    const frames = clip.frames;
    const dur = frames[frames.length - 1].time;
    const t = clamp(time, 0, dur);
    let idx = 0;
    while (idx + 1 < frames.length && frames[idx + 1].time <= t + 1e-12) idx++;
    const f0 = frames[idx];
    const f1 = idx + 1 < frames.length ? frames[idx + 1] : frames[idx];
    const span = Math.max(1e-12, f1.time - f0.time);
    const alpha = clamp((t - f0.time) / span, 0, 1);
    const pose = {};
    for (const name of Object.keys(f0.pose)) {
      const e0 = f0.pose[name];
      const e1 = f1.pose[name] || e0;
      const rotation = quatSlerp(e0.rotation, e1.rotation, alpha);
      const t0 = e0.translation || [0, 0, 0];
      const t1 = e1.translation || [0, 0, 0];
      const trans = lerp3Vec(t0, t1, alpha);
      const entry = { rotation };
      if (Math.hypot(trans[0], trans[1], trans[2]) > 1e-10) entry.translation = trans;
      pose[name] = entry;
    }
    const variant = clip.variants.find(v => v.id === variantId) || clip.variants[0];
    if (variant && variant.root_translation_policy === 'frame_root_translation') {
      const rt = lerp3Vec(f0.root_translation || [0,0,0], f1.root_translation || [0,0,0], alpha);
      if (Math.hypot(rt[0], rt[1], rt[2]) > 1e-10) {
        pose['las_motion_root'] = { rotation: [0, 0, 0, 1], translation: rt };
      }
    }
    return pose;
  }

  function animationFrameLabel(t) {
    const clip = app.animation.clip;
    if (!clip) return '—';
    const dur = animationDuration();
    const count = clip.frames.length;
    const f = dur > 0 ? 1 + (clamp(t, 0, dur) / dur) * (count - 1) : 1;
    return `frame ${f.toFixed(2)} / ${count}`;
  }

  function updateAnimationUi() {
    if (!app.animationList) return;
    const clip = app.animation.clip;
    const timeline = $('anim-timeline');
    if (!clip) {
      $('anim-status').textContent = 'No animation clip loaded.';
      return;
    }
    const dur = animationDuration();
    app.animation.duration = dur;
    const maxStr = String(dur);
    if (timeline.max !== maxStr) timeline.max = maxStr;
    const tStr = String(clamp(app.animation.time, 0, dur));
    if (timeline.value !== tStr) timeline.value = tStr;
    const timeText = `${app.animation.time.toFixed(3)} s · ${animationFrameLabel(app.animation.time)}`;
    if ($('anim-time-label').textContent !== timeText) $('anim-time-label').textContent = timeText;
    if ($('anim-loop').checked !== !!app.animation.loop) $('anim-loop').checked = !!app.animation.loop;
    const speedStr = String(app.animation.speed);
    if ($('anim-speed').value !== speedStr) $('anim-speed').value = speedStr;
    const speedLabel = `${Number(app.animation.speed).toFixed(2)}×`;
    if ($('anim-speed-label').textContent !== speedLabel) $('anim-speed-label').textContent = speedLabel;
    const variantSelect = $('anim-variant');
    const optionsKey = clip.animation_id + '|' + clip.variants.map(v => v.id).join(',');
    if (variantSelect.dataset.optionsKey !== optionsKey) {
      variantSelect.innerHTML = '';
      for (const v of clip.variants) {
        const opt = document.createElement('option');
        opt.value = v.id;
        opt.textContent = v.label;
        opt.title = v.description;
        variantSelect.appendChild(opt);
      }
      variantSelect.dataset.optionsKey = optionsKey;
    }
    if (!clip.variants.some(v => v.id === app.animation.variant)) {
      app.animation.variant = clip.variants.find(v => v.id === 'in_place') ? 'in_place' : clip.variants[0].id;
    }
    if (variantSelect.value !== app.animation.variant) variantSelect.value = app.animation.variant;
    if ($('anim-play-btn').disabled !== app.animation.playing) $('anim-play-btn').disabled = app.animation.playing;
    if ($('anim-stop-btn').disabled !== !app.animation.playing) $('anim-stop-btn').disabled = !app.animation.playing;
    const metrics = clip.metrics || {};
    const variantLabel = (clip.variants.find(v => v.id === app.animation.variant) || {}).label || app.animation.variant;
    let liveRate = '';
    if (app.animation.playing && app.playbackStats && app.playbackStats.intervals.length > 2) {
      const recent = app.playbackStats.intervals.slice(-20);
      const mean = recent.reduce((a, b) => a + b, 0) / recent.length;
      if (mean > 0) liveRate = ` · live ${(1000 / mean).toFixed(1)} Hz (local skin ${Number(app.localPlayback.lastSkinMs || 0).toFixed(2)} ms)`;
    }
    const animStatus = `${clip.name} v${clip.version} · ${clip.frames.length} frames @ ${clip.source.fps} fps · ${dur.toFixed(3)} s · ${Object.keys(clip.frames[0].pose).length} animated bones × 2 variants · root stride ${Number(metrics.root_stride_horizontal_m).toFixed(3)} m @ ${Number(metrics.root_average_speed_m_s).toFixed(3)} m/s · in-place bob ${Number(metrics.in_place_vertical_bob_amplitude_m).toFixed(3)} m · active: ${variantLabel}${app.animation.playing ? ' · playing' : ''}${liveRate}`;
    if ($('anim-status').textContent !== animStatus) $('anim-status').textContent = animStatus;
    if (app.cloth && app.dynamics) {
      syncClothButtons();
      syncDynamicsUiLabels();
      if (app.cloth.frames?.length) updateClothStatus();
    }
  }

  // ---------- Local browser playback (Rust-fitted bind + LBS at display rate) ----------
  // Rust remains authoritative for morph evaluation, rig fitting, static/scrub
  // evaluation and export. For live playback the browser fetches the fitted
  // bind skeleton + weights once per appearance change and performs the exact
  // same FK/LBS in display-rate requestAnimationFrame frames, eliminating the
  // per-frame HTTP round-trip that caused staggered playback on real displays.
  function quatXYZWToCols(q) {
    let x = q[0], y = q[1], z = q[2], w = q[3];
    const n = Math.hypot(x, y, z, w) || 1;
    x /= n; y /= n; z /= n; w /= n;
    const xx = x * x, yy = y * y, zz = z * z;
    const xy = x * y, xz = x * z, yz = y * z;
    const wx = w * x, wy = w * y, wz = w * z;
    const m = new Float64Array(16);
    m[0] = 1 - 2 * (yy + zz); m[1] = 2 * (xy + wz); m[2] = 2 * (xz - wy); m[3] = 0;
    m[4] = 2 * (xy - wz); m[5] = 1 - 2 * (xx + zz); m[6] = 2 * (yz + wx); m[7] = 0;
    m[8] = 2 * (xz + wy); m[9] = 2 * (yz - wx); m[10] = 1 - 2 * (xx + yy); m[11] = 0;
    m[12] = 0; m[13] = 0; m[14] = 0; m[15] = 1;
    return m;
  }

  function mat4MulInto(out, a, b) {
    for (let col = 0; col < 4; col++) {
      const b0 = b[col * 4], b1 = b[col * 4 + 1], b2 = b[col * 4 + 2], b3 = b[col * 4 + 3];
      out[col * 4]     = a[0] * b0 + a[4] * b1 + a[8]  * b2 + a[12] * b3;
      out[col * 4 + 1] = a[1] * b0 + a[5] * b1 + a[9]  * b2 + a[13] * b3;
      out[col * 4 + 2] = a[2] * b0 + a[6] * b1 + a[10] * b2 + a[14] * b3;
      out[col * 4 + 3] = a[3] * b0 + a[7] * b1 + a[11] * b2 + a[15] * b3;
    }
  }

  function morphBindKey() {
    if (!app.state) return '';
    const attachments = Object.entries(app.state.parts || {}).filter(([id, v]) => v.visible &&
      (app.partAssets.get(id)?.attachment || id === 'cc0_elegant_blouse'))
      .map(([id, v]) => [id, v.adjustment, v.fit_profile, v.corrections !== false,
        v.attachment_mode, v.attachment_parent, v.finger_closure, v.grip_parameters,
        v.attachment_params, v.grip_mode, v.grip_manual_pose, v.preset_ref]);
    return JSON.stringify({ macro: app.state.macro, detail: app.state.detail, attachments });
  }

  function loadSkinWeights() {
    const lp = app.localPlayback;
    if (lp.weights) return Promise.resolve(lp.weights);
    if (!lp.weightsPromise) {
      lp.weightsPromise = (async () => {
        const res = await fetch('/api/rig/skin-weights');
        if (!res.ok) throw new Error(`skin weights HTTP ${res.status}`);
        const buf = await res.arrayBuffer();
        if (buf.byteLength < 4) throw new Error('skin weights response too small');
        const view = new DataView(buf);
        const metaLen = view.getUint32(0, true);
        if (4 + metaLen > buf.byteLength) throw new Error('skin weights metadata length invalid');
        const meta = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, metaLen)));
        if (meta.format !== 'skin-weights-v1') throw new Error(`unexpected skin weights format ${meta.format}`);
        const base = 4 + ((metaLen + 3) & ~3);
        const weightsOffset = base;
        const jointOffset = weightsOffset + meta.total_influences * 4;
        const countsOffset = jointOffset + meta.total_influences;
        if (countsOffset + meta.vertex_count > buf.byteLength) throw new Error('skin weights payload truncated');
        const weights = new Float32Array(buf, weightsOffset, meta.total_influences);
        const jointIndices = new Uint8Array(buf, jointOffset, meta.total_influences);
        const counts = new Uint8Array(buf, countsOffset, meta.vertex_count);
        lp.weights = { meta, weights, jointIndices, counts };
        return lp.weights;
      })().catch((err) => {
        lp.lastError = err.message;
        lp.weightsPromise = null;
        throw err;
      });
    }
    return lp.weightsPromise;
  }

  async function fetchPlaybackBind(snapshot, key) {
    const res = await fetch('/api/rig/playback-bind', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ revision: app.latestRevision, state: snapshot }),
    });
    if (!res.ok) {
      let message = `HTTP ${res.status}`;
      try {
        const err = await res.json();
        if (err && err.error && err.error.message) message = err.error.message;
      } catch (_) {}
      throw new Error(message);
    }
    const buf = await res.arrayBuffer();
    if (buf.byteLength < 4) throw new Error('bind response too small');
    const view = new DataView(buf);
    const metaLen = view.getUint32(0, true);
    if (4 + metaLen > buf.byteLength) throw new Error('bind metadata length invalid');
    const meta = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, metaLen)));
    if (meta.format !== 'playback-bind-v1') throw new Error(`unexpected bind format ${meta.format}`);
    const base = 4 + ((metaLen + 3) & ~3);
    if (base + meta.base_positions_float_count * 4 > buf.byteLength) throw new Error('bind base positions truncated');
    const basePositions = new Float32Array(buf, base, meta.base_positions_float_count);
    const boundParts = new Map();
    for (const p of (meta.parts || [])) {
      const off = base + Number(p.data_byte_offset || 0);
      const count = Number(p.base_positions_float_count || 0);
      if (off + count * 4 <= buf.byteLength) {
        boundParts.set(p.part_id, {
          hairFit: p.hair_fit,
          basePositions: new Float32Array(buf, off, count),
          vertexCount: Number(p.vertex_count || count / 3),
        });
      }
    }
    const joints = meta.joints.map((j) => ({
      index: j.index,
      name: j.name,
      parent: j.parent,
      parent_index: j.parent_index == null ? -1 : j.parent_index,
      role: j.role,
      semantic_alias: j.semantic_alias,
      weighted: j.weighted,
      deform: j.deform,
      leaf_marker: j.leaf_marker,
      mirror: j.mirror,
      bind_head: j.bind_head,
      bind_tail: j.bind_tail,
      bind_local: Float64Array.from(j.bind_local_cols),
      bind_world_inv: Float64Array.from(j.bind_world_inv_cols),
    }));
    const sockets = meta.sockets.map((sc) => ({
      name: sc.name,
      parent: sc.parent,
      parent_index: sc.parent_index == null ? -1 : sc.parent_index,
      local_translation: Float64Array.from(sc.local_translation),
      local_rotation_cols: quatXYZWToCols(sc.local_rotation_xyzw),
    }));
    const bind = {
      key,
      meta,
      basePositions,
      parts: boundParts,
      joints,
      sockets,
      vertexCount: meta.base_positions_float_count / 3,
      jointCount: joints.length,
      parentIndices: Int32Array.from(joints.map((j) => j.parent_index)),
    };
    return bind;
  }

  function pumpLocalBind() {
    const lp = app.localPlayback;
    if (lp.bindInFlight) return lp.bindInFlight;
    const pump = (async () => {
      try {
        while (true) {
          const key = morphBindKey();
          if (lp.bind && lp.bindKey === key) return lp.bind;
          const snapshot = clone(app.state);
          snapshot.rig = null;
          const start = performance.now();
          lp.bindFetchCount++;
          const bind = await fetchPlaybackBind(snapshot, key);
          lp.lastBindMs = performance.now() - start;
          // Keep latest fetched bind usable immediately (slider drags update
          // progressively), then loop if the state changed during the fetch.
          lp.bind = bind;
          lp.bindKey = key;
          if (morphBindKey() === key) {
            lp.lastError = null;
            return bind;
          }
        }
      } catch (err) {
        lp.lastError = err.message;
        throw err;
      } finally {
        lp.bindInFlight = null;
      }
    })();
    lp.bindInFlight = pump;
    return pump;
  }

  function requestLocalBindRefresh() {
    const lp = app.localPlayback;
    if (!app.state) return;
    if (lp.bind && lp.bindKey === morphBindKey()) return;
    if (!lp.bindInFlight) {
      pumpLocalBind().catch((err) => {
        lp.lastError = err.message;
        showToast(`Local playback bind failed: ${err.message}`, true);
      });
    }
  }

  async function ensureLocalBindCurrent() {
    const lp = app.localPlayback;
    while (!lp.bind || lp.bindKey !== morphBindKey()) {
      await pumpLocalBind();
    }
    return lp.bind;
  }

  function ensureLocalMeshData() {
    const lp = app.localPlayback;
    if (lp.triangles) return;
    const map = app.mesh.render_to_canonical;
    const indices = app.mesh.indices;
    const tris = [];
    const seen = new Set();
    const visible = [];
    for (let i = 0; i < indices.length; i += 3) {
      const a = map[indices[i]], b = map[indices[i + 1]], c = map[indices[i + 2]];
      tris.push(a, b, c);
    }
    for (let i = 0; i < indices.length; i++) {
      const c = map[indices[i]];
      if (!seen.has(c)) { seen.add(c); visible.push(c); }
    }
    for (const part of app.mesh.preview_parts || []) {
      const pmap = part.render_to_canonical;
      const pidx = part.indices;
      for (let i = 0; i < pidx.length; i += 3) {
        tris.push(pmap[pidx[i]], pmap[pidx[i + 1]], pmap[pidx[i + 2]]);
      }
    }
    lp.triangles = new Uint32Array(tris);
    lp.visibleVertices = new Uint32Array(visible);
    const vc = app.mesh.canonical_vertex_count;
    lp.accum = new Float64Array(vc * 3);
    lp.worldMats = Array.from({ length: 66 }, () => new Float64Array(16));
    lp.skinMats = Array.from({ length: 66 }, () => new Float64Array(16));
    lp.deltaMat = new Float64Array(16);
    lp.localMat = new Float64Array(16);
  }

  function createLocalRigEval(bind) {
    const joints = bind.joints.map((j) => ({
      index: j.index,
      name: j.name,
      parent: j.parent,
      role: j.role,
      semantic_alias: j.semantic_alias,
      weighted: j.weighted,
      deform: j.deform,
      leaf_marker: j.leaf_marker,
      mirror: j.mirror,
      bind_head: j.bind_head.slice(),
      bind_tail: j.bind_tail.slice(),
      posed_head: [0, 0, 0],
      posed_tail: [0, 0, 0],
      axes: [[0, 0, 0], [0, 0, 0], [0, 0, 0]],
      local_rotation: [0, 0, 0, 1],
      local_translation: [0, 0, 0],
    }));
    const sockets = bind.sockets.map((s) => ({
      name: s.name,
      parent: s.parent,
      position: [0, 0, 0],
      axes: [[0, 0, 0], [0, 0, 0], [0, 0, 0]],
    }));
    return {
      rig_id: bind.meta.rig_id,
      schema_version: bind.meta.schema_version,
      source_fbx_sha256: bind.meta.source_fbx_sha256,
      skinned_vertex_count: bind.meta.skinned_vertex_count,
      skin_ms: 0,
      pose_rotation_count: 0,
      pose_active: false,
      skin_engine: 'local-lbs',
      joints,
      sockets,
      weights_diagnostics: bind.meta.weights_diagnostics,
      warnings: [],
      _bind: bind,
    };
  }

  const LOCAL_TRANSLATION_WARNING = 'Pelvis/root pose translation is applied in rest-local axes (D3 prototype; no ground-contact IK yet).';

  function localGripPoseMap() {
    const map = new Map();
    const solved = app.localPlayback?.bind?.meta?.grip_pose;
    if (solved) {
      if (!solved.applied) return map;
      for (const [name, q] of Object.entries(solved.joint_rotations_xyzw || {})) {
        map.set(name, q.slice(0, 4));
      }
      return map;
    }
    // Fallback only when no playback bind metadata exists (offline/static paths).
    for (const [id, asset] of (app.partAssets || new Map())) {
      const contract = asset.attachment?.equipment;
      const fp = contract?.finger_pose;
      if (!fp) continue;
      const inst = app.state ? partInstance(id) : null;
      if (!inst || !inst.visible) continue;
      const mode = inst.attachment_mode || contract.default_attachment_type;
      if (contract.semantic === 'shield' && mode !== 'hand_gripped') continue;
      const closure = Math.max(0, Math.min(1, Number(inst.finger_closure ?? 1) * Number(fp.default_closure ?? 1)));
      if (closure <= 1e-6) continue;
      for (const [name, deg] of Object.entries(fp.joint_rotations_deg || {})) {
        map.set(name, quatFromEulerDeg(deg[0] * closure, deg[1] * closure, deg[2] * closure));
      }
      break;
    }
    return map;
  }
  function quatMulXYZW(a, b) {
    const [ax, ay, az, aw] = a, [bx, by, bz, bw] = b;
    return [aw*bx + ax*bw + ay*bz - az*by, aw*by - ax*bz + ay*bw + az*bx, aw*bz + ax*by - ay*bx + az*bw, aw*bw - ax*bx - ay*by - az*bz];
  }
  function applyLocalGripPose(pose) {
    const grip = localGripPoseMap();
    if (!grip.size) return pose;
    const solved = app.localPlayback?.bind?.meta?.grip_pose;
    const solver = solved?.solver || '';
    const replaceAuthored = solver === 'anatomical_handle_v1';
    const manualSet = new Set(solved?.manual_joints || []);
    const out = { ...pose };
    for (const [name, curl] of grip.entries()) {
      const entry = out[name] || { rotation: [0,0,0,1], translation: [0,0,0] };
      const replace = replaceAuthored || manualSet.has(name);
      let q = replace ? curl.slice(0, 4) : quatMulXYZW(entry.rotation || [0,0,0,1], curl);
      const n = Math.hypot(...q) || 1; q = q.map(v => v / n);
      out[name] = { ...entry, rotation: q };
    }
    return out;
  }

  function solveAndSkinLocal(pose, bind, weightsData) {
    pose = applyLocalGripPose(pose);
    const lp = app.localPlayback;
    ensureLocalMeshData();
    if (!lp.rigEval || lp.rigEval._bind !== bind) {
      lp.rigEval = createLocalRigEval(bind);
    }
    const rig = lp.rigEval;
    const nJoints = bind.jointCount;
    const worldMats = lp.worldMats;
    const skinMats = lp.skinMats;
    const delta = lp.deltaMat;
    const localMat = lp.localMat;
    let poseCount = 0;
    let hasTranslation = false;

    for (let i = 0; i < nJoints; i++) {
      const jb = bind.joints[i];
      const entry = pose[jb.name];
      let x = 0, y = 0, z = 0, w = 1, tx = 0, ty = 0, tz = 0;
      if (entry) {
        const r = entry.rotation;
        if (r) {
          x = r[0]; y = r[1]; z = r[2]; w = r[3];
          const qn = Math.hypot(x, y, z, w) || 1;
          x /= qn; y /= qn; z /= qn; w /= qn;
        }
        if (entry.translation) {
          tx = entry.translation[0]; ty = entry.translation[1]; tz = entry.translation[2];
          if (Math.abs(tx) + Math.abs(ty) + Math.abs(tz) > 1e-12) hasTranslation = true;
        }
        const isIdentityRotation = (Math.abs(x) + Math.abs(y) + Math.abs(z)) < 1e-12 && w > 0;
        if (!(isIdentityRotation && Math.abs(tx) + Math.abs(ty) + Math.abs(tz) <= 1e-12)) poseCount++;
      }
      const xx = x * x, yy = y * y, zz = z * z;
      const xy = x * y, xz = x * z, yz = y * z;
      const wx = w * x, wy = w * y, wz = w * z;
      delta[0] = 1 - 2 * (yy + zz); delta[1] = 2 * (xy + wz); delta[2] = 2 * (xz - wy); delta[3] = 0;
      delta[4] = 2 * (xy - wz); delta[5] = 1 - 2 * (xx + zz); delta[6] = 2 * (yz + wx); delta[7] = 0;
      delta[8] = 2 * (xz + wy); delta[9] = 2 * (yz - wx); delta[10] = 1 - 2 * (xx + yy); delta[11] = 0;
      delta[12] = tx; delta[13] = ty; delta[14] = tz; delta[15] = 1;
      mat4MulInto(localMat, jb.bind_local, delta);
      const pidx = bind.parentIndices[i];
      if (pidx >= 0) mat4MulInto(worldMats[i], worldMats[pidx], localMat);
      else worldMats[i].set(localMat);
      mat4MulInto(skinMats[i], worldMats[i], jb.bind_world_inv);

      const j = rig.joints[i];
      j.local_rotation[0] = x; j.local_rotation[1] = y; j.local_rotation[2] = z; j.local_rotation[3] = w;
      j.local_translation[0] = tx; j.local_translation[1] = ty; j.local_translation[2] = tz;
      const bh = jb.bind_head, bt = jb.bind_tail;
      const m = skinMats[i];
      j.posed_head[0] = m[0] * bh[0] + m[4] * bh[1] + m[8] * bh[2] + m[12];
      j.posed_head[1] = m[1] * bh[0] + m[5] * bh[1] + m[9] * bh[2] + m[13];
      j.posed_head[2] = m[2] * bh[0] + m[6] * bh[1] + m[10] * bh[2] + m[14];
      j.posed_tail[0] = m[0] * bt[0] + m[4] * bt[1] + m[8] * bt[2] + m[12];
      j.posed_tail[1] = m[1] * bt[0] + m[5] * bt[1] + m[9] * bt[2] + m[13];
      j.posed_tail[2] = m[2] * bt[0] + m[6] * bt[1] + m[10] * bt[2] + m[14];
      const wm = worldMats[i];
      for (let a = 0; a < 3; a++) {
        const ax = wm[a * 4], ay = wm[a * 4 + 1], az = wm[a * 4 + 2];
        const an = Math.hypot(ax, ay, az) || 1;
        j.axes[a][0] = ax / an; j.axes[a][1] = ay / an; j.axes[a][2] = az / an;
      }
    }

    // Sockets follow their parent joint world transform (same formulas as Rust).
    for (let si = 0; si < bind.sockets.length; si++) {
      const sb = bind.sockets[si];
      const s = rig.sockets[si];
      if (sb.parent_index < 0) continue;
      const wm = worldMats[sb.parent_index];
      const lt = sb.local_translation;
      s.position[0] = wm[0] * lt[0] + wm[4] * lt[1] + wm[8] * lt[2] + wm[12];
      s.position[1] = wm[1] * lt[0] + wm[5] * lt[1] + wm[9] * lt[2] + wm[13];
      s.position[2] = wm[2] * lt[0] + wm[6] * lt[1] + wm[10] * lt[2] + wm[14];
      // parent rotation columns normalized (Rust mat3_from_dmat4_rotation)
      const p0x = wm[0], p0y = wm[1], p0z = wm[2];
      const p1x = wm[4], p1y = wm[5], p1z = wm[6];
      const p2x = wm[8], p2y = wm[9], p2z = wm[10];
      const np0 = Math.hypot(p0x, p0y, p0z) || 1;
      const np1 = Math.hypot(p1x, p1y, p1z) || 1;
      const np2 = Math.hypot(p2x, p2y, p2z) || 1;
      const q0x = p0x / np0, q0y = p0y / np0, q0z = p0z / np0;
      const q1x = p1x / np1, q1y = p1y / np1, q1z = p1z / np1;
      const q2x = p2x / np2, q2y = p2y / np2, q2z = p2z / np2;
      const lr = sb.local_rotation_cols;
      for (let c = 0; c < 3; c++) {
        const lx = lr[c * 4], ly = lr[c * 4 + 1], lz = lr[c * 4 + 2];
        let ax = q0x * lx + q1x * ly + q2x * lz;
        let ay = q0y * lx + q1y * ly + q2y * lz;
        let az = q0z * lx + q1z * ly + q2z * lz;
        const an = Math.hypot(ax, ay, az) || 1;
        s.axes[c][0] = ax / an; s.axes[c][1] = ay / an; s.axes[c][2] = az / an;
      }
    }

    // Linear-blend skinning using the exact Rust canonical weights (f64 math).
    const base = bind.basePositions;
    const pos = lp.outputPositions && lp.outputPositions.length === base.length
      ? lp.outputPositions : (lp.outputPositions = new Float32Array(base.length));
    const norm = lp.outputNormals && lp.outputNormals.length === base.length
      ? lp.outputNormals : (lp.outputNormals = new Float32Array(base.length));
    const counts = weightsData.counts;
    const jointIndices = weightsData.jointIndices;
    const weights = weightsData.weights;
    let wOff = 0;
    for (let vi = 0; vi < bind.vertexCount; vi++) {
      const x = base[vi * 3], y = base[vi * 3 + 1], z = base[vi * 3 + 2];
      const cnt = counts[vi];
      let qx = 0, qy = 0, qz = 0;
      for (let k = 0; k < cnt; k++) {
        const ji = jointIndices[wOff + k];
        const w = weights[wOff + k];
        const m = skinMats[ji];
        qx += (m[0] * x + m[4] * y + m[8] * z + m[12]) * w;
        qy += (m[1] * x + m[5] * y + m[9] * z + m[13]) * w;
        qz += (m[2] * x + m[6] * y + m[10] * z + m[14]) * w;
      }
      wOff += cnt;
      pos[vi * 3] = qx; pos[vi * 3 + 1] = qy; pos[vi * 3 + 2] = qz;
    }

    // Smooth vertex normals across visible triangles (same rule as Rust morph).
    const accum = lp.accum;
    accum.fill(0);
    const tris = lp.triangles;
    for (let ti = 0; ti < tris.length; ti += 3) {
      const a = tris[ti] * 3, b = tris[ti + 1] * 3, c = tris[ti + 2] * 3;
      const p0x = pos[a], p0y = pos[a + 1], p0z = pos[a + 2];
      const e1x = pos[b] - p0x, e1y = pos[b + 1] - p0y, e1z = pos[b + 2] - p0z;
      const e2x = pos[c] - p0x, e2y = pos[c + 1] - p0y, e2z = pos[c + 2] - p0z;
      const nx = e1y * e2z - e1z * e2y;
      const ny = e1z * e2x - e1x * e2z;
      const nz = e1x * e2y - e1y * e2x;
      if (nx * nx + ny * ny + nz * nz < 1e-20) continue;
      accum[a] += nx; accum[a + 1] += ny; accum[a + 2] += nz;
      accum[b] += nx; accum[b + 1] += ny; accum[b + 2] += nz;
      accum[c] += nx; accum[c + 1] += ny; accum[c + 2] += nz;
    }
    for (let vi = 0; vi < bind.vertexCount; vi++) {
      const ax = accum[vi * 3], ay = accum[vi * 3 + 1], az = accum[vi * 3 + 2];
      const len = Math.sqrt(ax * ax + ay * ay + az * az);
      if (len > 1e-12) {
        norm[vi * 3] = ax / len; norm[vi * 3 + 1] = ay / len; norm[vi * 3 + 2] = az / len;
      } else {
        norm[vi * 3] = 0; norm[vi * 3 + 1] = 0; norm[vi * 3 + 2] = 0;
      }
    }

    const bmin = lp.bounds.min, bmax = lp.bounds.max;
    bmin[0] = bmin[1] = bmin[2] = Infinity;
    bmax[0] = bmax[1] = bmax[2] = -Infinity;
    const vis = lp.visibleVertices;
    for (let i = 0; i < vis.length; i++) {
      const vi = vis[i] * 3;
      const x = pos[vi], y = pos[vi + 1], z = pos[vi + 2];
      if (x < bmin[0]) bmin[0] = x; if (y < bmin[1]) bmin[1] = y; if (z < bmin[2]) bmin[2] = z;
      if (x > bmax[0]) bmax[0] = x; if (y > bmax[1]) bmax[1] = y; if (z > bmax[2]) bmax[2] = z;
    }

    rig.pose_rotation_count = poseCount;
    rig.pose_active = poseCount > 0;
    rig.warnings = hasTranslation ? [LOCAL_TRANSLATION_WARNING] : [];
    rig.skin_ms = 0;
    return { positions: pos, normals: norm, rig, bounds: lp.bounds };
  }

  function applyLocalGeometry(out, skinMs) {
    updateGeometryFromCanonical(out.positions, out.normals);
    out.rig.skin_ms = skinMs;
    if (app.animation && app.animation.playing && !rigIsActive()) app.lastRig = out.rig;
    else updateRigGeometry(out.rig, { playback: !!(app.animation && app.animation.playing) });
    if (rigIsActive() && app.rigView.heatmapVisible) updateHeatmapColors();
    if (!app.lastEval || typeof app.lastEval !== 'object') app.lastEval = {};
    app.lastEval.positions = out.positions;
    app.lastEval.normals = out.normals;
    app.lastEval.bounds = out.bounds;
    app.lastEval.rig = out.rig;
    app.lastEval.evaluation_ms = skinMs;
  }

  function solveAndApplyLocalParts(bind, skinMats, pose) {
    const viewer = app.viewer;
    if (!viewer || !viewer.modularParts) return [];
    const lp = app.localPlayback;
    const entries = [];
    for (const [id, mp] of viewer.modularParts) {
      const inst = app.state ? partInstance(id) : { visible: false };
      const bp = bind.parts ? bind.parts.get(id) : null;
      const existing = (app.lastEval && app.lastEval.modular_parts || []).find((p) => p.id === id);
      if (!bp) {
        entries.push(existing || { id, revision: mp.data.revision, visible: false, positions: [], normals: [], bounds: { min: [0,0,0], max: [0,0,0] }, skin_ms: 0 });
        continue;
      }
      if (!inst.visible) {
        const entry = existing || { id, revision: mp.data.revision, visible: false, positions: [], normals: [], bounds: { min: [0,0,0], max: [0,0,0] }, skin_ms: 0 };
        entry.visible = false;
        entries.push(entry);
        continue;
      }
      const start = performance.now();
      const base = bp.basePositions;
      const wd = mp.weightsTyped;
      const gp = mp.garmentPositions;
      const gn = mp.garmentNormals;
      let modeSupportJoint = -1;
      const contract = mp.data.attachment?.equipment;
      if (mp.rigidSingle && contract?.modes && Object.keys(contract.modes).length) {
        const mode = inst.attachment_mode || contract.default_attachment_type;
        const frame = contract.modes[mode];
        if (frame) modeSupportJoint = bind.joints.findIndex((j) => j.name === frame.joint);
      }
      const angleOf = (name) => {
        const r = pose?.[name]?.rotation || [0,0,0,1];
        const w = Math.min(1, Math.max(0, Math.abs(r[3])));
        return 2 * Math.acos(w);
      };
      const shoulder = Math.max(angleOf('mixamorig:LeftArm'), angleOf('mixamorig:RightArm'));
      const elbow = Math.max(angleOf('mixamorig:LeftForeArm'), angleOf('mixamorig:RightForeArm'));
      const neck = Math.max(angleOf('mixamorig:Neck'), angleOf('mixamorig:Head'));
      const poseLift = id === 'cc0_elegant_blouse' && inst.corrections !== false && Math.max(shoulder, elbow, neck) > 1e-4;
      let zmax = -Infinity;
      if (poseLift) for (let vi = 0; vi < bp.vertexCount; vi++) zmax = Math.max(zmax, base[vi * 3 + 2]);
      let wOff = 0;
      for (let vi = 0; vi < bp.vertexCount; vi++) {
        const x = base[vi * 3], y = base[vi * 3 + 1], z = base[vi * 3 + 2];
        const cnt = wd.counts[vi];
        let dxr = 0, dyr = 0, dzr = 0;
        if (poseLift && cnt > 0) {
          let domJi = wd.jointIndices[wOff], domW = wd.weights[wOff];
          for (let k = 1; k < cnt; k++) { if (wd.weights[wOff + k] > domW) { domW = wd.weights[wOff + k]; domJi = wd.jointIndices[wOff + k]; } }
          const jb = bind.joints[domJi], name = jb.name;
          const isArm = name.includes('Arm') || name.includes('ForeArm') || name.includes('Hand');
          if (isArm) {
            const s = name.includes('Arm') ? shoulder : elbow;
            if (s > 1e-4) {
              let ax = jb.bind_tail[0]-jb.bind_head[0], ay = jb.bind_tail[1]-jb.bind_head[1], az = jb.bind_tail[2]-jb.bind_head[2];
              const al = Math.hypot(ax, ay, az) || 1; ax /= al; ay /= al; az /= al;
              const vx = x-jb.bind_head[0], vy = y-jb.bind_head[1], vz = z-jb.bind_head[2];
              const dot = vx*ax + vy*ay + vz*az;
              let rx = vx-ax*dot, ry = vy-ay*dot, rz = vz-az*dot;
              const rl = Math.hypot(rx, ry, rz);
              if (rl > 1e-12) { const amount = Math.min(0.004*Math.sin(s*0.5), 0.0035); dxr = rx/rl*amount; dyr = ry/rl*amount; dzr = rz/rl*amount; }
            }
          } else if (z > zmax - 0.055 && neck > 1e-4) {
            const rl = Math.hypot(x, y);
            if (rl > 1e-12) { const amount = Math.min(0.003*Math.sin(neck*0.5), 0.0025); dxr = x/rl*amount; dyr = y/rl*amount; }
          }
        }
        let qx = 0, qy = 0, qz = 0;
        const px = x + dxr, py = y + dyr, pz = z + dzr;
        if (modeSupportJoint >= 0) {
          const m = skinMats[modeSupportJoint];
          qx = m[0] * px + m[4] * py + m[8] * pz + m[12];
          qy = m[1] * px + m[5] * py + m[9] * pz + m[13];
          qz = m[2] * px + m[6] * py + m[10] * pz + m[14];
        } else {
          for (let k = 0; k < cnt; k++) {
            const ji = wd.jointIndices[wOff + k];
            const w = wd.weights[wOff + k];
            const m = skinMats[ji];
            qx += (m[0] * px + m[4] * py + m[8] * pz + m[12]) * w;
            qy += (m[1] * px + m[5] * py + m[9] * pz + m[13]) * w;
            qz += (m[2] * px + m[6] * py + m[10] * pz + m[14]) * w;
          }
        }
        wOff += cnt;
        gp[vi * 3] = qx; gp[vi * 3 + 1] = qy; gp[vi * 3 + 2] = qz;
      }
      const accum = mp._accum || (mp._accum = new Float64Array(mp.data.mesh.vertex_count * 3));
      accum.fill(0);
      const tris = mp.triangleVertices;
      for (let ti = 0; ti < tris.length; ti += 3) {
        const a = tris[ti] * 3, b = tris[ti + 1] * 3, c = tris[ti + 2] * 3;
        const p0x = gp[a], p0y = gp[a + 1], p0z = gp[a + 2];
        const e1x = gp[b] - p0x, e1y = gp[b + 1] - p0y, e1z = gp[b + 2] - p0z;
        const e2x = gp[c] - p0x, e2y = gp[c + 1] - p0y, e2z = gp[c + 2] - p0z;
        const nx = e1y * e2z - e1z * e2y;
        const ny = e1z * e2x - e1x * e2z;
        const nz = e1x * e2y - e1y * e2x;
        if (nx * nx + ny * ny + nz * nz < 1e-20) continue;
        accum[a] += nx; accum[a + 1] += ny; accum[a + 2] += nz;
        accum[b] += nx; accum[b + 1] += ny; accum[b + 2] += nz;
        accum[c] += nx; accum[c + 1] += ny; accum[c + 2] += nz;
      }
      for (let vi = 0; vi < bp.vertexCount; vi++) {
        const ax = accum[vi * 3], ay = accum[vi * 3 + 1], az = accum[vi * 3 + 2];
        const len = Math.sqrt(ax * ax + ay * ay + az * az);
        if (len > 1e-12) {
          gn[vi * 3] = ax / len; gn[vi * 3 + 1] = ay / len; gn[vi * 3 + 2] = az / len;
        } else {
          gn[vi * 3] = 0; gn[vi * 3 + 1] = 0; gn[vi * 3 + 2] = 0;
        }
      }
      const posAttr = mp.geometry.attributes.position;
      const nrmAttr = mp.geometry.attributes.normal;
      const rmap = mp.data.mesh.render_to_vertex;
      const outPos = posAttr.array;
      const outNrm = nrmAttr.array;
      const canonCount = rmap.length * 3;
      const canonPos = mp.canonicalRenderPositions || (mp.canonicalRenderPositions = new Float32Array(canonCount));
      const canonNrm = mp.canonicalRenderNormals || (mp.canonicalRenderNormals = new Float32Array(canonCount));
      let minx = Infinity, miny = Infinity, minz = Infinity, maxx = -Infinity, maxy = -Infinity, maxz = -Infinity;
      for (let r = 0; r < rmap.length; r++) {
        const vi = rmap[r];
        const px = gp[vi * 3], py = gp[vi * 3 + 1], pz = gp[vi * 3 + 2];
        const nx = gn[vi * 3], ny = gn[vi * 3 + 1], nz = gn[vi * 3 + 2];
        canonPos[r * 3] = px; canonPos[r * 3 + 1] = py; canonPos[r * 3 + 2] = pz;
        canonNrm[r * 3] = nx; canonNrm[r * 3 + 1] = ny; canonNrm[r * 3 + 2] = nz;
        // Viewer basis matches fillViewerGeometry: (-cx, cz, cy).
        outPos[r * 3] = -px; outPos[r * 3 + 1] = pz; outPos[r * 3 + 2] = py;
        outNrm[r * 3] = -nx; outNrm[r * 3 + 1] = nz; outNrm[r * 3 + 2] = ny;
        if (px < minx) minx = px; if (py < miny) miny = py; if (pz < minz) minz = pz;
        if (px > maxx) maxx = px; if (py > maxy) maxy = py; if (pz > maxz) maxz = pz;
      }
      posAttr.needsUpdate = true;
      nrmAttr.needsUpdate = true;
      if (!app.animation.playing) {
        mp.geometry.computeBoundingBox();
        mp.geometry.computeBoundingSphere();
      }
      const skinMs = performance.now() - start;
      const entry = existing || { id, revision: mp.data.revision };
      entry.visible = true;
      entry.positions = canonPos;
      entry.normals = canonNrm;
      entry.bounds = { min: [minx, miny, minz], max: [maxx, maxy, maxz] };
      entry.skin_ms = skinMs;
      if (bp.hairFit) entry.hair_fit = bp.hairFit;
      entries.push(entry);
    }
    return entries;
  }

  function updatePlaybackHud(force = false) {
    const el = $('status-playback');
    if (!el) return;
    const now = performance.now();
    const stats = app.playbackStats;
    if (!force && now - (stats.hudLastWrite || 0) < 100) return;
    const clip = app.animation.clip;
    const dur = animationDuration();
    let hz = 0;
    if (stats.intervals.length >= 2) {
      const recent = stats.intervals.slice(-24);
      const mean = recent.reduce((a, b) => a + b, 0) / recent.length;
      if (mean > 0) hz = 1000 / mean;
    }
    const clothOn = !!(app.state?.cloth?.enabled);
    const cloth = clothOn
      ? `cloak ${app.cloth.status}${app.cloth.frames?.length ? ` ${(app.cloth.frames[app.cloth.frameIndex]?.time_s ?? 0).toFixed(2)}s` : ''}`
      : 'cloak off';
    const dynOn = !!(app.state?.dynamics?.enabled);
    const dyn = dynOn
      ? `secondary ${app.dynamics.status}${app.dynamics.frames?.length ? ` ${(app.dynamics.frames[app.dynamics.frameIndex]?.time_s ?? 0).toFixed(2)}s` : ''}`
      : 'secondary off';
    const geo = geometryShowingReduced()
      ? `geometry ${app.geometry.algorithm}@${app.geometry.tier} reduced`
      : (app.geometry.active ? `geometry ${app.geometry.algorithm}@${app.geometry.tier} ${app.geometry.status}` : 'geometry canonical');
    const state = app.animation.playing ? 'playing' : 'paused';
    const text = `playback: ${state} · ${clip ? clip.animation_id : 'none'} ${app.animation.variant} · t ${app.animation.time.toFixed(2)}/${dur.toFixed(2)} s · ${hz ? `${hz.toFixed(1)} Hz` : '— Hz'} · local skin ${Number(app.localPlayback.lastSkinMs || 0).toFixed(2)} ms · ${cloth} · ${dyn} · ${geo}`;
    if (el.textContent !== text) el.textContent = text;
    stats.hudLastWrite = now;
  }

  function cancelDeferredUi() {
    const d = app.uiDeferred;
    if (!d) return;
    if (d.timer) { clearTimeout(d.timer); d.timer = null; }
    d.pending = false;
  }
  function scheduleDeferredUi(immediate = false) {
    let d = app.uiDeferred;
    if (!d) d = app.uiDeferred = { timer: null, pending: false, lastAt: 0 };
    d.pending = true;
    if (app.animation?.playing) return;
    const now = performance.now();
    const sinceLast = now - (d.lastAt || 0);
    if (d.timer) { clearTimeout(d.timer); d.timer = null; }
    // Trailing debounce for continuous scrub/drag edits: keep the live HUD
    // responsive while deferring expensive left-panel text/layout updates
    // until pointer release + a short settle or an explicit waitForIdle flush.
    if (!app.pointerDown && (immediate || sinceLast >= 350)) {
      flushDeferredUi();
      return;
    }
    const fire = () => {
      if (app.pointerDown) { d.timer = setTimeout(fire, 120); return; }
      d.timer = null;
      flushDeferredUi();
    };
    d.timer = setTimeout(fire, 190);
  }
  function updateSimulationPoseUi() {
    const time = app.animation.time;
    const mode = simulationPoseMode();
    if (app.cloth.frames?.length && app.cloth.key && app.cloth.mode === mode) {
      const frames = app.cloth.frames;
      const modeClip = app.cloth.mode === 'clip';
      const idx = clamp(app.cloth.frameIndex ?? frames.length - 1, 0, frames.length - 1);
      const t = modeClip ? clamp(time, 0, frames[frames.length - 1].time_s) : (frames[idx]?.time_s ?? 0);
      const slider = $('cloth-time');
      if (slider) {
        const max = String(modeClip ? activeClipInfo().duration : frames[frames.length - 1].time_s);
        if (slider.max !== max) slider.max = max;
        if (slider.value !== String(t)) slider.value = String(t);
      }
      const lab = $('cloth-time-val');
      const timeText = `${t.toFixed(2)} s`;
      if (lab && lab.textContent !== timeText) lab.textContent = timeText;
      updateClothStatus();
    }
    if (app.dynamics.frames?.length && app.dynamics.key && mode === 'clip') {
      const t = clamp(time, 0, activeClipInfo().duration);
      const slider = $('dynamics-time');
      if (slider) {
        const max = String(activeClipInfo().duration);
        if (slider.max !== max) slider.max = max;
        if (slider.value !== String(t)) slider.value = String(t);
      }
      const lab = $('dynamics-time-val');
      const timeText = `${t.toFixed(2)} s`;
      if (lab && lab.textContent !== timeText) lab.textContent = timeText;
      syncDynamicsUiLabels();
    }
    syncClothButtons();
  }
  function flushDeferredUi() {
    const d = app.uiDeferred;
    if (d?.timer) { clearTimeout(d.timer); d.timer = null; }
    if (d) { d.pending = false; d.lastAt = performance.now(); }
    if (!app.state || (app.animation && app.animation.playing)) return;
    if (app.lastRig) updateRigGeometry(app.lastRig, { playback: false });
    updatePartsDiagnostics(app.lastEval);
    updateGeometryUi();
    updateAnimationUi();
    updateRigSelectedUi();
    updateSimulationPoseUi();
    updateUndoButtons();
    updatePlaybackHud(true);
    refreshEquipmentAuthoringUi();
  }

  function refreshPlaybackUi(opts = {}) {
    cancelDeferredUi();
    updateAnimationUi();
    updateRigSelectedUi();
    if (!opts.skipDiagnostics) updatePartsDiagnostics(app.lastEval);
    updateUndoButtons();
    updateGeometryUi();
    updateSimulationPoseUi();
    updatePlaybackHud(true);
    if (app.lastRig) updateRigGeometry(app.lastRig, { playback: false });
    refreshEquipmentAuthoringUi();
  }

  function renderLocalPlaybackFrame(time, pose, opts = {}) {
    const lp = app.localPlayback;
    if (!lp.bind || !lp.weights) return false;
    ensureLocalMeshData();
    const start = performance.now();
    const out = solveAndSkinLocal(pose, lp.bind, lp.weights);
    const localParts = solveAndApplyLocalParts(lp.bind, lp.skinMats, pose);
    lp.lastSkinMs = performance.now() - start;
    const playing = !!app.animation.playing;
    applyLocalGeometry(out, lp.lastSkinMs);
    if (app.lastEval) app.lastEval.modular_parts = localParts;
    if (!playing) syncPartVisibility();
    applySimulationGeometryForPose(time, { quiet: playing });
    if (app.geometry.active && app.geometry.status === 'ready') {
      updateReducedPreviewFromLocal(lp.skinMats, pose);
    }
    if (lp.bindKey === morphBindKey()) app.appliedRevision = app.latestRevision;
    const now = performance.now();
    const stats = app.playbackStats;
    stats.appliedFrames++;
    if (stats.lastAppliedAt > 0) {
      stats.intervals.push(now - stats.lastAppliedAt);
      if (stats.intervals.length > 600) stats.intervals.shift();
    }
    stats.lastAppliedAt = now;
    stats.lastEvaluationMs = lp.lastSkinMs;
    lp.skinTimes.push(lp.lastSkinMs);
    if (lp.skinTimes.length > 600) lp.skinTimes.shift();
    app.lastPlaybackMeta = {
      mode: 'local-lbs',
      revision: app.latestRevision,
      animation_id: app.animation.clip ? app.animation.clip.animation_id : null,
      variant: app.animation.variant,
      time,
    };
    if (opts.forceUi) {
      refreshPlaybackUi();
      lp.lastUiUpdate = now;
    } else if (playing) {
      updatePlaybackHud();
      lp.lastUiUpdate = now;
    } else if (now - lp.lastUiUpdate >= 50) {
      refreshPlaybackUi();
      lp.lastUiUpdate = now;
    }
    return true;
  }

  function applyLocalPlaybackAtTime(time, opts = {}) {
    const clip = app.animation.clip;
    if (!clip || !app.state) return;
    const t = clamp(Number(time) || 0, 0, animationDuration());
    app.animation.time = t;
    const pose = sampleAnimationPose(clip, app.animation.variant, t);
    if (!app.state.rig || app.state.rig.rig_id !== clip.rig_id) {
      app.state.rig = { rig_id: clip.rig_id, pose };
    } else {
      app.state.rig.pose = pose;
    }
    markEdited();
    if (!renderLocalPlaybackFrame(t, pose, opts)) {
      // Bind/weights not ready yet; keep loading them in the background.
      if (!app.localPlayback.weightsPromise) loadSkinWeights().catch(() => {});
      requestLocalBindRefresh();
    }
  }

  function applyAnimationPoseAtTime(time, request = true) {
    const clip = app.animation.clip;
    if (!clip || !app.state) return;
    if (!rigIsActive()) {
      app.state.rig = defaultRigState();
      syncUiFromState();
      updateUndoButtons();
    }
    const t = clamp(Number(time) || 0, 0, animationDuration());
    app.animation.time = t;
    app.animation.poseFromClip = true;
    app.state.rig = {
      rig_id: clip.rig_id,
      pose: sampleAnimationPose(clip, app.animation.variant, t),
    };
    markEdited();
    if (app.animation.playing) {
      requestLocalBindRefresh();
      applyLocalPlaybackAtTime(t, { forceUi: true });
      return;
    }
    updateUndoButtons();
    updatePlaybackHud(true);
    scheduleDeferredUi();
    if (request) requestEvaluation();
  }

  function setAnimationTime(time, request = true) {
    if (!app.animation.clip) return;
    applyAnimationPoseAtTime(time, request);
  }

  function stopAnimationPlayback() {
    if (!app.animation.playing && !app.animation.rafId) return;
    app.animation.playing = false;
    if (app.animation.rafId) {
      cancelAnimationFrame(app.animation.rafId);
      app.animation.rafId = null;
    }
    if (app.animation.clip) updateAnimationUi();
    updatePlaybackHud(true);
  }

  function animationFrameTick(now) {
    if (!app.animation.playing || !app.animation.clip) return;
    const dt = Math.min(0.1, Math.max(0, (now - app.animation.lastTimestamp) / 1000)) * app.animation.speed;
    app.animation.lastTimestamp = now;
    const dur = animationDuration();
    let t = app.animation.time + dt;
    if (t >= dur) {
      if (app.animation.loop) {
        t = dur > 0 ? t % dur : 0;
      } else {
        t = dur;
        app.animation.playing = false;
        app.animation.rafId = null;
        applyAnimationPoseAtTime(t, true);
        updateAnimationUi();
        return;
      }
    }
    applyLocalPlaybackAtTime(t, {});
    if (app.animation.playing) {
      app.animation.rafId = requestAnimationFrame(animationFrameTick);
    }
  }

  async function startAnimationPlayback() {
    if (!app.animation.clip || !app.state) return;
    if (app.animation.playing || app.animation.preparing) return;
    if (!rigIsActive()) {
      pushUndo();
      app.state.rig = defaultRigState();
      syncUiFromState();
      updateUndoButtons();
    }
    if (app.animation.time >= animationDuration() - 1e-6) app.animation.time = 0;
    app.evalPending = false;
    if (app.evalTimer) {
      clearTimeout(app.evalTimer);
      app.evalTimer = null;
    }
    app.animation.preparing = true;
    try {
      await Promise.all([loadSkinWeights(), ensureLocalBindCurrent()]);
      await prepareSimulationsForPlayback();
    } catch (err) {
      app.localPlayback.lastError = err.message;
      app.animation.poseFromClip = false;
      showToast(`Playback setup failed: ${err.message}`, true);
      if (app.evalPending) scheduleEvaluation();
      return;
    } finally {
      app.animation.preparing = false;
    }
    if (app.animation.playing) return;
    cancelDeferredUi();
    app.playbackStats = {
      appliedFrames: 0,
      lastAppliedAt: 0,
      intervals: [],
      lastEvaluationMs: 0,
      hudLastWrite: 0,
    };
    syncPartVisibility();
    app.localPlayback.skinTimes = [];
    app.localPlayback.lastUiUpdate = 0;
    app.localPlayback.lastError = null;
    app.animation.playing = true;
    app.animation.lastTimestamp = performance.now();
    applyLocalPlaybackAtTime(app.animation.time, { forceUi: true });
    if (app.animation.playing) {
      app.animation.rafId = requestAnimationFrame(animationFrameTick);
    }
  }

  function pauseAnimationPlayback() {
    stopAnimationPlayback();
    refreshPlaybackUi();
    if (app.state && app.animation.clip && rigIsActive()) {
      app.evalPending = true;
      scheduleEvaluation();
    }
  }

  function resetAnimationBind() {
    stopAnimationPlayback();
    app.animation.time = 0;
    app.animation.poseFromClip = false;
    if (!app.state) return;
    if (app.state.rig) {
      pushUndo();
      app.state.rig = defaultRigState();
      markEdited();
      updateAnimationUi();
      updateRigSelectedUi();
      updateUndoButtons();
      requestEvaluation();
      showToast('Animation reset to bind pose');
    } else {
      updateAnimationUi();
    }
  }

  function applyAnimationVariant(variantId) {
    if (!app.animation.clip || !app.animation.clip.variants.some(v => v.id === variantId)) return;
    app.animation.variant = variantId;
    updateAnimationUi();
    if (rigIsActive()) applyAnimationPoseAtTime(app.animation.time, true);
  }

  function applyAnimationBodyPreset(id) {
    if (!app.state || !app.rig) return;
    const def = ANIM_BODY_PRESET_DEFS.find(p => p.id === id);
    if (!def) return;
    const preset = app.presetById.get(id) ?? app.presetById.get('human_female');
    const baseState = preset ? preset.state : app.catalog.presets[0].state;
    const next = clone(baseState);
    if (id === 'tall_slender') {
      next.macro.height = 1; next.macro.weight = 0; next.macro.muscle = 0;
      next.name = 'Tall slender preview'; next.preset = null;
    } else if (id === 'short_stocky') {
      next.macro.height = 0; next.macro.weight = 1; next.macro.muscle = 0.5;
      next.name = 'Short stocky preview'; next.preset = null;
    }
    pushUndo();
    const wasPlaying = app.animation.playing;
    const keepTime = app.animation.time;
    next.rig = app.state.rig && app.state.rig.rig_id === app.rig.rig_id ? clone(app.state.rig) : defaultRigState();
    // Body preview keeps equipped modular parts; only anatomy/preset changes.
    next.parts = clone(app.state.parts || {});
    app.state = next;
    app.lastEditKey = null;
    syncUiFromState();
    app.animation.time = keepTime;
    if (app.animation.clip) applyAnimationPoseAtTime(keepTime, true);
    else requestEvaluation();
    updateUndoButtons();
    showToast(`Preview body: ${def.label}${wasPlaying ? ' (clip continues)' : ''}`);
  }

  function updateAnimationMappingNote(clip, summary) {
    if (!clip) return;
    const src = clip.source || {};
    const map = clip.rest_space_mapping || {};
    const entry = summary || ((app.animationList && app.animationList.animations) || []).find(a => a.animation_id === clip.animation_id);
    const importedTag = map.mode === 'las_bind_local' ? ` · ${src.provenance || 'LAS local keys'}`
      : (entry && entry.imported) || map.mode === 'world_pose_retarget_from_source_rest'
      ? ` · IMPORTED Mixamo FBX ${src.fbx_filename || src.fbx_path || ''} (SHA-256 ${String(src.fbx_sha256 || '').slice(0, 12)}…)`
      : '';
    const scaleText = src.translation_scale_factor != null
      ? ` · translation scale ${Number(src.translation_scale_factor).toFixed(4)}`
      : '';
    const persistedTag = entry && entry.persisted ? ' · persisted locally' : '';
    $('anim-mapping-note').textContent =
      `Source ${src.action_name || clip.name || 'Mixamo action'} · ${clip.frames.length} keyframes @ ${Number(src.fps || 0).toFixed(2)} fps · ${Number(clip.frames[clip.frames.length - 1].time).toFixed(3)} s${importedTag}${persistedTag} · rest-space mapping: ${map.mode || '—'} (${map.rotation_order || 'xyzw'}, ${map.units || 'metres'})${scaleText} · original root motion on las_motion_root + separate in-place variant.`;
  }

  function rebuildAnimationClipSelect(entries, selectedId) {
    const clipSelect = $('anim-clip');
    clipSelect.innerHTML = '';
    for (const a of entries) {
      const opt = document.createElement('option');
      opt.value = a.animation_id;
      opt.textContent = `${a.name}${a.imported ? ' (imported)' : ''} v${a.version}`;
      clipSelect.appendChild(opt);
    }
    if (selectedId && entries.some(a => a.animation_id === selectedId)) {
      clipSelect.value = selectedId;
    }
  }

  async function importAnimationFile(file) {
    const status = $('anim-import-status');
    const btn = $('anim-import-btn');
    status.textContent = `Importing ${file.name}…`;
    btn.disabled = true;
    try {
      const buffer = await file.arrayBuffer();
      const res = await fetch(`/api/animations/import?filename=${encodeURIComponent(file.name)}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/octet-stream' },
        body: buffer,
      });
      let data = null;
      try { data = await res.json(); } catch (_) {}
      if (!res.ok) {
        const msg = data && data.error && data.error.message ? data.error.message : `HTTP ${res.status}`;
        throw new Error(msg);
      }
      const listRes = await fetch('/api/animations');
      if (!listRes.ok) throw new Error(`animation list HTTP ${listRes.status}`);
      app.animationList = await listRes.json();
      const entries = app.animationList.animations || [];
      rebuildAnimationClipSelect(entries, data.animation_id);
      app.animationClips.delete(data.animation_id);
      await loadAnimationClip(data.animation_id);
      const sum = data.summary || {};
      status.textContent =
        `Imported ${sum.name || data.animation_id}: ${sum.frame_count} frames @ ${Number(sum.fps || 0).toFixed(2)} fps · ${Number(sum.duration_s || 0).toFixed(3)} s · root stride ${Number(sum.root_stride_horizontal_m || 0).toFixed(3)} m · scale ${Number(sum.translation_scale_factor || 1).toFixed(4)}${data.persisted ? ' · saved locally (persists across restart)' : ''}`;
      showToast(`Imported Mixamo FBX: ${sum.name || data.animation_id}${data.already_loaded ? ' (already loaded)' : ''}`);
    } catch (err) {
      status.textContent = `Import failed: ${err.message}`;
      showToast(`Mixamo FBX import failed: ${err.message}`, true);
    } finally {
      btn.disabled = false;
    }
  }

  function setupAnimationUi() {
    const list = app.animationList;
    const clipSelect = $('anim-clip');
    const entries = (list && list.animations) || [];
    rebuildAnimationClipSelect(entries, entries.length ? entries[0].animation_id : null);
    clipSelect.addEventListener('change', () => {
      loadAnimationClip(clipSelect.value).catch(err => showToast(`Animation load failed: ${err.message}`, true));
    });
    const bodyHost = $('anim-body-presets');
    bodyHost.innerHTML = '';
    for (const def of ANIM_BODY_PRESET_DEFS) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'btn small';
      btn.dataset.animBodyPreset = def.id;
      btn.textContent = def.label;
      btn.addEventListener('click', () => applyAnimationBodyPreset(def.id));
      bodyHost.appendChild(btn);
    }
    if (entries.length) {
      const first = entries[0];
      app.animation.clipId = first.animation_id;
      clipSelect.value = first.animation_id;
      const clip = app.animationClips.get(first.animation_id);
      if (clip) {
        app.animation.clip = clip;
        app.animation.duration = animationDuration();
        app.animation.variant = clip.variants.some(v => v.id === 'in_place') ? 'in_place' : clip.variants[0].id;
        updateAnimationMappingNote(clip, first);
      }
    }
    updateAnimationUi();
  }

  async function loadAnimationClip(animationId) {
    if (!animationId) return;
    let clip = app.animationClips.get(animationId);
    if (!clip) {
      const res = await fetch(`/api/animations/${encodeURIComponent(animationId)}`);
      if (!res.ok) throw new Error(`animation HTTP ${res.status}`);
      clip = await res.json();
      app.animationClips.set(animationId, clip);
    }
    stopAnimationPlayback();
    app.animation.clipId = animationId;
    app.animation.clip = clip;
    app.animation.time = 0;
    app.animation.duration = animationDuration();
    app.animation.variant = clip.variants.some(v => v.id === 'in_place') ? 'in_place' : clip.variants[0].id;
    const clipSelect = $('anim-clip');
    if ([...clipSelect.options].some(o => o.value === animationId)) clipSelect.value = animationId;
    updateAnimationMappingNote(clip);
    updateAnimationUi();
    if (rigIsActive()) applyAnimationPoseAtTime(0, true);
  }

  function bindAnimationEvents() {
    $('anim-export-glb-btn').addEventListener('click', () => {
      const clip = app.animation.clip;
      if (!clip) {
        showToast('No animation clip loaded', true);
        return;
      }
      exportViaServer('glb', `animation=${encodeURIComponent(clip.animation_id)}&variant=both`);
    });
    $('anim-play-btn').addEventListener('click', startAnimationPlayback);
    $('anim-stop-btn').addEventListener('click', pauseAnimationPlayback);
    $('anim-bind-btn').addEventListener('click', resetAnimationBind);
    $('anim-variant').addEventListener('change', (e) => applyAnimationVariant(e.target.value));
    $('anim-timeline').addEventListener('input', (e) => {
      if (!app.animation.clip) return;
      const val = parseFloat(e.target.value);
      app.animation.lastTimestamp = performance.now();
      pushUndoCoalesced('anim-scrub');
      setAnimationTime(val, true);
    });
    $('anim-timeline').addEventListener('pointerup', () => { app.lastEditKey = null; });
    $('anim-loop').addEventListener('change', (e) => {
      app.animation.loop = e.target.checked;
      updateAnimationUi();
    });
    $('anim-speed').addEventListener('input', (e) => {
      app.animation.speed = clamp(parseFloat(e.target.value), 0.25, 2);
      app.animation.lastTimestamp = performance.now();
      updateAnimationUi();
    });
    $('anim-import-btn').addEventListener('click', () => $('anim-import-file').click());
    $('anim-import-file').addEventListener('change', (e) => {
      const file = e.target.files && e.target.files[0];
      if (file) importAnimationFile(file);
      e.target.value = '';
    });
  }

  function setupCatalogUi() {
    const catalog = app.catalog;
    app.controlById = new Map(catalog.controls.map((c) => [c.id, c]));
    for (const c of catalog.controls) {
      if (c.id.endsWith(':left')) app.pairByControl.set(c.id, c.id.replace(/:left$/, ':right'));
      else if (c.id.endsWith(':right')) app.pairByControl.set(c.id, c.id.replace(/:right$/, ':left'));
    }
    app.presetById = new Map(catalog.presets.map((p) => [p.id, p]));

    const presetSelect = $('preset-select');
    presetSelect.innerHTML = '';
    for (const p of catalog.presets) {
      const opt = document.createElement('option');
      opt.value = p.id;
      opt.textContent = p.label;
      presetSelect.appendChild(opt);
    }

    app.materialControls = catalog.material_controls;
    app.lookOptions = catalog.material_controls.modes;
    buildSwatchesFor('swatches', catalog.material_controls.skin_palette, 'skin');
    buildSwatchesFor('eye-swatches', catalog.material_controls.eye_palette, 'eyes');
    const lookSelect = $('material-look');
    lookSelect.innerHTML = '';
    for (const mode of app.lookOptions) {
      const opt = document.createElement('option');
      opt.value = mode.id;
      opt.textContent = mode.label;
      lookSelect.appendChild(opt);
    }
    $('hair-note').textContent = catalog.material_controls.hair_note;

    app.macroControls = catalog.macro_controls.controls;
    app.macroById = new Map(app.macroControls.map((c) => [c.id, c]));
    const macroHost = $('macro-controls');
    macroHost.innerHTML = '';
    for (const control of app.macroControls) macroHost.appendChild(createMacroRow(control));
    $('macro-note').textContent = catalog.macro_controls.note;

    const partsHost = $('parts-preview');
    partsHost.innerHTML = '';
    for (const part of catalog.preview_parts) {
      const wrap = document.createElement('label');
      wrap.className = 'inline-check';
      const cb = document.createElement('input');
      cb.type = 'checkbox';
      cb.id = `part-${part.id}`;
      cb.dataset.partId = part.id;
      const span = document.createElement('span');
      span.innerHTML = `<strong>${part.label}</strong><br><span class="hint">${part.description} ${part.scope}</span>`;
      wrap.append(cb, span);
      partsHost.appendChild(wrap);
      app.partElements.set(part.id, cb);
      cb.addEventListener('change', () => onPartToggled(part.id, cb.checked));
    }

    const featureHost = $('featured-controls');
    featureHost.innerHTML = '';
    for (const id of catalog.featured_controls) {
      const c = app.controlById.get(id);
      if (c) featureHost.appendChild(createControlRow(c));
    }
    if (!catalog.featured_controls.length) {
      featureHost.textContent = 'No featured controls resolved; use the full catalog on the right.';
    }

    const catalogHost = $('catalog-controls');
    catalogHost.innerHTML = '';
    for (const section of catalog.sections) {
      const controls = catalog.controls.filter((c) => c.section === section.id);
      if (!controls.length) continue;
      const details = document.createElement('details');
      details.className = 'morph-section';
      details.dataset.sectionId = section.id;
      details.open = !!section.default_open;
      const summary = document.createElement('summary');
      const title = document.createElement('span');
      title.className = 'sec-title';
      title.textContent = section.label;
      const count = document.createElement('span');
      count.className = 'sec-count';
      count.textContent = `${controls.length}`;
      summary.append(title, count);
      const body = document.createElement('div');
      body.className = 'section-body';
      for (const control of controls) body.appendChild(createControlRow(control));
      details.appendChild(summary);
      details.appendChild(body);
      catalogHost.appendChild(details);
      app.sectionElements.set(section.id, { details, body, controls });
    }

    const jointGroups = (app.mesh.groups || []).filter((g) => g.name.startsWith('joint-')).length;
    $('landmark-summary').textContent =
      `${jointGroups} joint-* helper cube groups preserved · primary joints + all fingers/toes exposed in schema v${catalog.landmarks.schema_version}`;
    $('catalog-summary').textContent =
      `${catalog.controls.length} controls · ${catalog.sections.length} regions · ` +
      `${catalog.coverage.resolved_targets}/${catalog.coverage.metadata_targets} metadata targets resolved`;
    $('asset-chip').textContent = catalog.asset_label;
    $('status-asset').textContent =
      `Asset: ${catalog.asset_label} · ${catalog.asset_pack} · topology ${catalog.topology_sha256.slice(0, 12)}…`;
    $('status-mesh').textContent =
      `mesh: ${catalog.mesh.canonical_vertices} canonical verts · ${catalog.mesh.source_faces} source faces · ${catalog.mesh.visible_triangles} body render tris (skin+eyes/teeth/lashes; canonical source, not collision/submitted/reduced)`;
    const initialWarnings = [];
    if (app.health && app.health.warnings) initialWarnings.push(...app.health.warnings);
    if (catalog.warnings && catalog.warnings.length) initialWarnings.push(...catalog.warnings);
    if (catalog.coverage.missing_targets.length) {
      initialWarnings.push(`${catalog.coverage.missing_targets.length} missing targets`);
    }
    if (catalog.coverage.unsupported_categories.length) {
      initialWarnings.push(`${catalog.coverage.unsupported_categories.length} unsupported categories`);
    }
    showWarnings(initialWarnings);
  }

  function showWarnings(list) {
    const el = $('status-warnings');
    const unique = [...new Set((list || []).filter(Boolean))];
    const text = unique.length ? `warnings: ${unique.join(' · ')}` : '';
    if (el.textContent !== text) el.textContent = text;
    if (el.hidden !== !unique.length) el.hidden = !unique.length;
  }

  function updateRowUi(id) {
    const control = app.controlById.get(id);
    if (!control) return;
    const value = detailValue(id);
    const changed = Math.abs(value) >= 5e-5;
    for (const set of app.controlElements.get(id) || []) {
      set.input.value = String(value);
      set.valueEl.textContent = changed ? value.toFixed(2) : '0.00';
      set.row.classList.toggle('changed', changed);
    }
  }

  function updateMacroRowUi(control) {
    const value = getMacroValue(control.id);
    const changed = Math.abs(value - control.default) > 0.005;
    for (const set of app.macroElements.get(control.id) || []) {
      set.input.value = String(value);
      set.valueEl.textContent = value.toFixed(2);
      set.row.classList.toggle('changed', changed);
    }
  }

  function syncUiFromState() {
    if (!app.state) return;
    syncDynamicsUiFromState();
    syncClothUiFromState();
    if (app.animation && app.animation.playing && !rigIsActive()) stopAnimationPlayback();
    $('character-name').value = app.state.name || '';
    const preset = app.state.preset ? app.presetById.get(app.state.preset) : null;
    $('preset-select').value = preset ? preset.id : (app.catalog.presets[0]?.id || '');
    $('preset-chip').textContent = preset ? preset.label : 'custom / edited';
    $('preset-description').textContent = preset
      ? preset.description
      : 'Edited state (preset cleared). Applying a preset resets all macro, detail, material, part and name values after confirmation.';
    const mat = app.state.materials;
    $('material-look').value = mat.look;
    const lookMeta = app.lookOptions.find((m) => m.id === mat.look);
    $('material-look-note').textContent = lookMeta ? lookMeta.description : '';
    const clay = mat.look === 'clay';
    $('skin-color').value = mat.skin_srgb.toLowerCase();
    $('skin-hex').value = mat.skin_srgb.toUpperCase();
    $('skin-hex').classList.remove('invalid');
    $('skin-color').disabled = clay;
    $('skin-hex').disabled = clay;
    $('eye-color').value = mat.eyes_srgb.toLowerCase();
    $('eye-hex').value = mat.eyes_srgb.toUpperCase();
    $('eye-hex').classList.remove('invalid');
    $('eye-color').disabled = clay;
    $('eye-hex').disabled = clay;
    for (const sw of document.querySelectorAll('#swatches .swatch')) {
      sw.classList.toggle('active', sw.dataset.color.toLowerCase() === mat.skin_srgb.toLowerCase());
      sw.disabled = clay;
    }
    for (const sw of document.querySelectorAll('#eye-swatches .swatch')) {
      sw.classList.toggle('active', sw.dataset.color.toLowerCase() === mat.eyes_srgb.toLowerCase());
      sw.disabled = clay;
    }
    for (const control of app.macroControls) updateMacroRowUi(control);
    for (const [id, cb] of app.partElements) cb.checked = !!app.state.parts?.[id];
    for (const id of app.controlById.keys()) updateRowUi(id);
    applyViewerMaterials();
    syncPartVisibility();
    syncPartsUiFromState();
    applyBodyMaskFromState();
    syncRigUiFromState();
    updateUndoButtons();
    applyFilters();
    refreshEquipmentAuthoringUi();
  }

  function applyFilters() {
    const query = $('search-controls').value.trim().toLowerCase();
    const changedOnly = $('changed-only').checked;
    for (const [, section] of app.sectionElements) {
      let visibleCount = 0;
      for (const control of section.controls) {
        const value = detailValue(control.id);
        const changed = Math.abs(value) >= 5e-5;
        const hay = `${control.label} ${control.id} ${control.category} ${control.section_label}`.toLowerCase();
        const match = (!query || hay.includes(query)) && (!changedOnly || changed);
        for (const set of app.controlElements.get(control.id) || []) {
          if (set.row.parentElement === section.body) set.row.classList.toggle('hidden', !match);
        }
        if (match) visibleCount++;
      }
      section.details.classList.toggle('hidden', visibleCount === 0);
      if ((query || changedOnly) && visibleCount > 0) section.details.open = true;
    }
    // Featured panel is not filtered by catalog search; it has its own compact list.
  }

  // ---------- State mutations & evaluation ----------
  function applyViewerMaterials() {
    const viewer = app.viewer;
    if (!viewer || !app.state) return;
    const mat = app.state.materials;
    const mc = app.catalog.material_controls;
    const infos = app.mesh.materials || [];
    const heatmap = rigIsActive() && app.rigView.heatmapVisible;
    for (const info of infos) {
      const material = viewer.materials[info.id];
      if (!material) continue;
      applyPigment(material, info.key, heatmap ? null : mat.look);
      if (heatmap) {
        material.color.setStyle('#FFFFFF', THREE.SRGBColorSpace);
        material.roughness = 0.82;
      } else if (mat.look === 'clay') {
        material.color.setStyle(mc.clay_srgb, THREE.SRGBColorSpace);
        material.roughness = 0.86;
      } else {
        let hex = info.base_color;
        if (info.tintable_skin) hex = mat.skin_srgb;
        else if (info.key === 'eyes') hex = mat.eyes_srgb;
        material.color.setStyle(hex, THREE.SRGBColorSpace);
        material.roughness = info.roughness;
      }
    }
    syncReducedMaterials();
  }

  function rgbToHsv(r, g, b) {
    const max = Math.max(r, g, b), min = Math.min(r, g, b), delta = max - min;
    let h = 0;
    if (delta > 1e-8) {
      if (Math.abs(max - r) <= 1e-8) h = (((g - b) / delta) % 6 + 6) % 6 / 6;
      else if (Math.abs(max - g) <= 1e-8) h = ((b - r) / delta + 2) / 6;
      else h = ((r - g) / delta + 4) / 6;
    }
    return [h, max <= 1e-8 ? 0 : delta / max, max];
  }

  function hsvToRgb(h, s, v) {
    const h6 = ((h % 1) + 1) % 1 * 6;
    const c = v * s;
    const x = c * (1 - Math.abs((h6 % 2) - 1));
    const m = v - c;
    let r = 0, g = 0, b = 0;
    const sector = Math.floor(h6) % 6;
    if (sector === 0) { r = c; g = x; }
    else if (sector === 1) { r = x; g = c; }
    else if (sector === 2) { g = c; b = x; }
    else if (sector === 3) { g = x; b = c; }
    else if (sector === 4) { r = x; b = c; }
    else { r = c; b = x; }
    return [r + m, g + m, b + m];
  }

  function effectiveTintHex(inst) {
    const hex = String(inst?.tint || '#FFFFFF').replace('#', '');
    const r = parseInt(hex.slice(0, 2), 16) / 255;
    const g = parseInt(hex.slice(2, 4), 16) / 255;
    const b = parseInt(hex.slice(4, 6), 16) / 255;
    const [h, s, v] = rgbToHsv(r, g, b);
    const h2 = (((h + (Number(inst?.hue_shift || 0) / 360)) % 1) + 1) % 1;
    const s2 = Math.min(1, Math.max(0, s * Number(inst?.saturation ?? 1)));
    const v2 = Math.min(1, Math.max(0, v * Number(inst?.brightness ?? 1)));
    const [ro, go, bo] = hsvToRgb(h2, s2, v2);
    const toHex = (x) => Math.max(0, Math.min(255, Math.round(x * 255))).toString(16).padStart(2, '0');
    return `#${toHex(ro)}${toHex(go)}${toHex(bo)}`.toUpperCase();
  }

  function partInstance(id) {
    const asset = app.partAssets.get(id);
    if (!asset) return null;
    const raw = app.state && app.state.parts ? app.state.parts[id] : null;
    if (raw && typeof raw === 'object') {
      return {
        ...raw,
        version: raw.version || asset.revision,
        visible: raw.visible === true,
        tint: (raw.tint || asset.material.default_tint || '#FFFFFF').toUpperCase(),
        hue_shift: Number.isFinite(Number(raw.hue_shift)) ? Number(raw.hue_shift) : 0,
        saturation: Number.isFinite(Number(raw.saturation)) ? Number(raw.saturation) : 1,
        brightness: Number.isFinite(Number(raw.brightness)) ? Number(raw.brightness) : 1,
        wireframe: !!raw.wireframe,
        apply_body_mask: raw.apply_body_mask !== false,
        attachment_mode: raw.attachment_mode ?? asset.attachment?.equipment?.default_attachment_type,
        attachment_parent: typeof raw.attachment_parent === 'string' ? raw.attachment_parent : null,
        grip_parameters: raw.grip_parameters && typeof raw.grip_parameters === 'object' ? {
          version: raw.grip_parameters.version ?? 1,
          thumb_opposition: Number.isFinite(Number(raw.grip_parameters.thumb_opposition)) ? Number(raw.grip_parameters.thumb_opposition) : 1,
          handle_seat_offset_m: Array.isArray(raw.grip_parameters.handle_seat_offset_m) ? raw.grip_parameters.handle_seat_offset_m.slice() : [0,0,0],
        } : { version: 1, thumb_opposition: 1, handle_seat_offset_m: [0,0,0] },
        attachment_params: raw.attachment_params && typeof raw.attachment_params === 'object' ? {
          version: raw.attachment_params.version ?? 1,
          mode_offsets: raw.attachment_params.mode_offsets && typeof raw.attachment_params.mode_offsets === 'object' ? clone(raw.attachment_params.mode_offsets) : {},
        } : { version: 1, mode_offsets: {} },
        grip_mode: raw.grip_mode === 'manual' ? 'manual' : 'procedural',
        grip_manual_pose: raw.grip_manual_pose && typeof raw.grip_manual_pose === 'object' ? {
          version: raw.grip_manual_pose.version ?? 1,
          joint_rotations_deg: raw.grip_manual_pose.joint_rotations_deg && typeof raw.grip_manual_pose.joint_rotations_deg === 'object'
            ? clone(raw.grip_manual_pose.joint_rotations_deg) : {},
        } : { version: 1, joint_rotations_deg: {} },
        preset_ref: raw.preset_ref && typeof raw.preset_ref === 'object' ? clone(raw.preset_ref) : null,
        finger_closure: Number.isFinite(Number(raw.finger_closure)) ? Number(raw.finger_closure) : 1,
        pivot_m: Array.isArray(raw.pivot_m) ? raw.pivot_m.slice() : [0,0,0],
        corrections: raw.corrections !== false,
      };
    }
    return {
      version: asset.revision,
      visible: false,
      tint: (asset.material.default_tint || '#FFFFFF').toUpperCase(),
      hue_shift: 0,
      saturation: 1,
      brightness: 1,
      wireframe: false,
      apply_body_mask: true,
      attachment_mode: asset.attachment?.equipment?.default_attachment_type,
      attachment_parent: null,
      grip_parameters: { version: 1, thumb_opposition: 1, handle_seat_offset_m: [0,0,0] },
      attachment_params: { version: 1, mode_offsets: {} },
      grip_mode: 'procedural',
      grip_manual_pose: { version: 1, joint_rotations_deg: {} },
      preset_ref: null,
      finger_closure: 1,
      pivot_m: [0,0,0],
      corrections: true,
    };
  }

  function attachmentControls(asset, row) {
    const id = asset.part_id;
    const details = document.createElement('details');
    const title = document.createElement('summary');
    const rigid = asset.attachment.kind !== 'scalp';
    title.textContent = rigid ? 'Placement & finish' : 'Finish & transparency';
    details.append(title);
    const hint = document.createElement('p');
    hint.className = 'hint';
    hint.textContent = `${asset.attachment.socket} · ${asset.rigid_joint}` +
      (rigid ? ' · local XYZ, uniform scale' : ' · solid mesh, uniform alpha. Cutoff above opacity hides it.');
    details.append(hint);
    const defaults = { roughness: asset.material.roughness, metallic: asset.material.metallic };
    if (rigid) defaults.adjustment = { offset_m: [0,0,0], rotation_deg: [0,0,0], scale: 1 };
    else Object.assign(defaults, { opacity: 1, alpha_cutoff: 0 });
    function slider(key, name, min, max, step, axis = null) {
      const label = document.createElement('label');
      label.className = 'inline-check tight';
      label.style.display = 'flex';
      const input = document.createElement('input');
      input.type = 'range'; input.min = min; input.max = max; input.step = step;
      input.id = `modular-part-${id}-${key}${axis ?? ''}`;
      const output = document.createElement('span');
      const factor = key === 'offset_m' ? 1000 : 1;
      label.append(document.createTextNode(name), input, output);
      details.append(label);
      const nested = axis !== null || key === 'scale';
      input.addEventListener('input', () => {
        const v = Number(input.value) / factor;
        const adjustment = nested ? clone(partInstance(id).adjustment ?? defaults.adjustment) : null;
        if (axis !== null) adjustment[key][axis] = v;
        else if (nested) adjustment[key] = v;
        setModularPart(id, nested ? { adjustment } : { [key]: v }, true);
      });
      input.syncPart = inst => {
        const src = nested ? (inst.adjustment ?? defaults.adjustment) : inst;
        const v = axis !== null ? src[key][axis] : src[key] ?? defaults[key];
        input.value = v * factor;
        output.textContent = (v * factor).toFixed(step < 1 ? 2 : 0);
      };
    }
    if (rigid) {
      for (const [i, axis] of ['X','Y','Z'].entries()) slider('offset_m', `${axis} mm`, -100, 100, 1, i);
      for (const [i, axis] of ['X','Y','Z'].entries()) slider('rotation_deg', `${axis} °`, -180, 180, 1, i);
      slider('scale','Scale',.75,1.25,.01);
      const contract = asset.attachment.equipment;
      if (contract?.attachment_types?.length > 1) {
        const wrap = document.createElement('label'); wrap.className = 'inline-check tight';
        wrap.append(document.createTextNode('Attachment '));
        const sel = document.createElement('select'); sel.id = `modular-part-${id}-attachment_mode`;
        for (const mode of contract.attachment_types) { const o=document.createElement('option'); o.value=mode; o.textContent=mode.replaceAll('_',' '); sel.appendChild(o); }
        sel.addEventListener('change', () => setModularPart(id, { attachment_mode: sel.value }));
        sel.syncPart = inst => { sel.value = inst.attachment_mode || contract.default_attachment_type; };
        wrap.append(sel); details.append(wrap);
      }
      if (contract?.parent_slots?.length) {
        const wrap = document.createElement('label'); wrap.className = 'inline-check tight';
        wrap.append(document.createTextNode('Exterior parent '));
        const sel = document.createElement('select'); sel.id = `modular-part-${id}-attachment_parent`;
        const none = document.createElement('option'); none.value = ''; none.textContent = 'none (bare-body fallback test)'; sel.appendChild(none);
        for (const other of (app.partsLibrary?.parts || [])) {
          if (other.part_id === id || !other.slots?.some(sl => contract.parent_slots.includes(sl))) continue;
          const o = document.createElement('option'); o.value = other.part_id; o.textContent = `${other.part_id} (${other.slots.join('+')})`; sel.appendChild(o);
        }
        sel.addEventListener('change', () => setModularPart(id, { attachment_parent: sel.value || null }));
        sel.syncPart = inst => { sel.value = inst.attachment_parent || ''; };
        wrap.append(sel); details.append(wrap);
        const layerHint = document.createElement('p'); layerHint.className = 'hint';
        layerHint.textContent = `Layer ${contract.wear_layer?.kind || 'worn'} #${contract.wear_layer?.layer_order ?? 20} · ${contract.wear_layer?.fallback_label || 'bare-body fallback test'}; garment/armor anchor requires the parent equipped and visible.`;
        details.append(layerHint);
      }
      if (contract?.finger_pose) {
        const wrap = document.createElement('label'); wrap.className = 'inline-check tight';
        const span = document.createElement('span'); span.id = `modular-part-${id}-finger-val`;
        const input = document.createElement('input'); input.type='range'; input.min='0'; input.max='1'; input.step='.05';
        input.id = `modular-part-${id}-finger_closure`;
        input.addEventListener('input', () => setModularPart(id, { finger_closure: Number(input.value) }, true));
        input.syncPart = inst => { const v = inst.finger_closure ?? 1; input.value=String(v); span.textContent=`Finger closure ${v.toFixed(2)}`; };
        wrap.append(span, input); details.append(wrap);
      }
      if (contract?.grip_profile) {
        const updateGp = (patch) => {
          const cur = clone(partInstance(id).grip_parameters || { version: 1, thumb_opposition: 1, handle_seat_offset_m: [0,0,0] });
          Object.assign(cur, patch);
          setModularPart(id, { grip_parameters: cur }, true);
        };
        const thumbWrap = document.createElement('label'); thumbWrap.className = 'inline-check tight';
        const thumbSpan = document.createElement('span'); thumbSpan.id = `modular-part-${id}-thumb-val`;
        const thumb = document.createElement('input'); thumb.type='range'; thumb.min='0'; thumb.max='1'; thumb.step='.05';
        thumb.id = `modular-part-${id}-thumb_opposition`;
        thumb.addEventListener('input', () => updateGp({ thumb_opposition: Number(thumb.value) }));
        thumb.syncPart = inst => { const v = inst.grip_parameters?.thumb_opposition ?? 1; thumb.value=String(v); thumbSpan.textContent=`Thumb opposition ${v.toFixed(2)}`; };
        thumbWrap.append(thumbSpan, thumb); details.append(thumbWrap);
        const seat = document.createElement('p'); seat.className = 'hint'; seat.textContent = 'Anatomical grip v1 · resolved in Rust from fitted hand + handle radius/length. Handle seat offset (hand-local, ±20 mm):';
        details.append(seat);
        for (const [i, axis] of ['X','Y','Z'].entries()) {
          const w = document.createElement('label'); w.className='inline-check tight';
          const sp = document.createElement('span'); sp.id=`modular-part-${id}-seat-${axis}-val`;
          const inp = document.createElement('input'); inp.type='range'; inp.min='-20'; inp.max='20'; inp.step='1';
          inp.id = `modular-part-${id}-seat${axis}`;
          inp.addEventListener('input', () => { const arr = clone(partInstance(id).grip_parameters?.handle_seat_offset_m || [0,0,0]); arr[i]=Number(inp.value)/1000; updateGp({ handle_seat_offset_m: arr }); });
          inp.syncPart = inst => { const v=(inst.grip_parameters?.handle_seat_offset_m || [0,0,0])[i]; inp.value=String(v*1000); sp.textContent=`Seat ${axis} ${(v*1000).toFixed(0)} mm`; };
          w.append(sp, inp); details.append(w);
        }
      }
      if (contract) {
        for (const [i, axis] of ['X','Y','Z'].entries()) {
          const wrap = document.createElement('label'); wrap.className='inline-check tight';
          const span = document.createElement('span'); const input = document.createElement('input'); input.type='range'; input.min='-200'; input.max='200'; input.step='1';
          input.id = `modular-part-${id}-pivot${axis}`;
          input.addEventListener('input', () => { const cur=clone(partInstance(id).pivot_m || [0,0,0]); cur[i]=Number(input.value)/1000; setModularPart(id,{pivot_m:cur},true); });
          input.syncPart = inst => { const v=(inst.pivot_m||[0,0,0])[i]; input.value=String(v*1000); span.textContent=`Pivot ${axis} ${(v*1000).toFixed(0)} mm`; };
          wrap.append(span, input); details.append(wrap);
        }
      }
      if (asset.part_id === 'cc0_elegant_blouse') {
        const wrap=document.createElement('label'); wrap.className='inline-check tight';
        const cb=document.createElement('input'); cb.type='checkbox'; cb.id=`modular-part-${id}-corrections`;
        cb.addEventListener('change',()=>setModularPart(id,{corrections:cb.checked}));
        cb.syncPart=inst=>{cb.checked=inst.corrections!==false;};
        wrap.append(cb,document.createTextNode(' Local pose corrective morph (blouse.fit.v1)')); details.append(wrap);
      }
    } else {
      slider('opacity','Opacity',0,1,.01);
      slider('alpha_cutoff','Cutoff',0,1,.01);
    }
    slider('roughness','Roughness',0,1,.01);
    slider('metallic','Metallic',0,1,.01);
    const reset = document.createElement('button');
    reset.className = 'btn small'; reset.type = 'button'; reset.textContent = 'Reset adjustments';
    reset.onclick = () => setModularPart(id, { ...clone(defaults), tint: asset.material.default_tint, hue_shift: 0, saturation: 1, brightness: 1, wireframe: false, attachment_mode: asset.attachment?.equipment?.default_attachment_type, attachment_params: { version: 1, mode_offsets: {} }, grip_mode: 'procedural', grip_manual_pose: { version: 1, joint_rotations_deg: {} }, preset_ref: null, finger_closure: 1, pivot_m: [0,0,0], corrections: true, grip_parameters: { version: 1, thumb_opposition: 1, handle_seat_offset_m: [0,0,0] } });
    details.append(reset); row.append(details);
  }

  function setupPartsUi() {
    $('open-animation').addEventListener('click', e => {
      // Tab-local handoff. A plain /animation-studio visit keeps the CA3 demo.
      e.currentTarget.href = '/animation-studio#character=' + encodeURIComponent(JSON.stringify(app.state));
    });
    const listHost = $('modular-parts-list');
    if (!listHost) return;
    listHost.innerHTML = '';
    const assets = app.partsLibrary?.parts || [];
    if (!assets.length) {
      listHost.textContent = 'No modular parts loaded.';
      $('parts-summary').textContent = 'Part library empty.';
      return;
    }
    const approved = assets.filter((a) => a.commercial_status === 'commercial_approved').length;
    const experimental = assets.filter((a) => a.commercial_status === 'experimental').length;
    const libWarnings = app.partsLibrary.warnings || [];
    $('parts-summary').textContent =
      `${assets.length} parts · ${experimental} experimental · ${approved} commercially approved. Equipping replaces the same slot.` +
      (libWarnings.length ? ` · warnings: ${libWarnings.join('; ')}` : '');
    for (const asset of [...assets].sort((a,b) => Number(b.attachment != null) - Number(a.attachment != null))) {
      const row = document.createElement('div');
      row.className = 'part-row';
      row.dataset.partId = asset.part_id;
      const title = document.createElement('div');
      title.className = 'part-title';
      const statusLabel = asset.commercial_status === 'commercial_approved' ? 'commercial approved' : 'experimental — not commercially approved';
      title.innerHTML = `<strong>${asset.display_name}</strong> <span class="hint">${asset.part_id} v${asset.revision} · ${asset.license} · ${(asset.slots || []).join('+')} · ${statusLabel}</span>`;
      if (asset.commercial_notes) title.title = asset.commercial_notes;
      row.appendChild(title);
      const controls = document.createElement('div');
      controls.className = 'part-controls';
      const equipLabel = document.createElement('label');
      equipLabel.className = 'inline-check tight';
      const equip = document.createElement('input');
      equip.type = 'checkbox';
      equip.id = `modular-part-${asset.part_id}-equip`;
      equip.dataset.partControl = 'equip';
      equipLabel.append(equip, document.createTextNode(' Equip'));
      const tintLabel = document.createElement('label');
      tintLabel.className = 'inline-check tight';
      tintLabel.append(document.createTextNode('Tint '));
      const tint = document.createElement('input');
      tint.type = 'color';
      tint.id = `modular-part-${asset.part_id}-tint`;
      tint.dataset.partControl = 'tint';
      tintLabel.appendChild(tint);
      const wireLabel = document.createElement('label');
      wireLabel.className = 'inline-check tight';
      const wire = document.createElement('input');
      wire.type = 'checkbox';
      wire.id = `modular-part-${asset.part_id}-wire`;
      wire.dataset.partControl = 'wire';
      wireLabel.append(wire, document.createTextNode(' Wireframe'));
      const maskLabel = document.createElement('label');
      maskLabel.className = 'inline-check tight';
      const mask = document.createElement('input');
      mask.type = 'checkbox';
      mask.id = `modular-part-${asset.part_id}-mask`;
      mask.dataset.partControl = 'mask';
      maskLabel.append(mask, document.createTextNode(' Apply body mask'));
      controls.append(equipLabel, tintLabel);
      const isHair = asset.category === 'hair' || (asset.slots || []).includes('hair');
      if (isHair) {
        for (const [key, label, min, max, step, def] of [
          ['hue', 'Hue', -180, 180, 1, 0],
          ['sat', 'Sat', 0, 2, 0.05, 1],
          ['bright', 'Bright', 0, 2, 0.05, 1],
        ]) {
          const wrapper = document.createElement('label');
          wrapper.className = 'inline-check tight';
          const span = document.createElement('span');
          span.id = `modular-part-${asset.part_id}-${key}-val`;
          span.textContent = `${label} ${Number(def).toFixed(key === 'hue' ? 0 : 2)}`;
          const input = document.createElement('input');
          input.type = 'range';
          input.min = String(min); input.max = String(max); input.step = String(step); input.value = String(def);
          input.id = `modular-part-${asset.part_id}-${key}`;
          input.dataset.partControl = key;
          input.style.width = '76px';
          wrapper.append(span, input);
          controls.appendChild(wrapper);
          const field = key === 'hue' ? 'hue_shift' : (key === 'sat' ? 'saturation' : 'brightness');
          input.addEventListener('input', () => {
            const val = Number(input.value);
            span.textContent = `${label} ${val.toFixed(key === 'hue' ? 0 : 2)}`;
            setModularPart(asset.part_id, { [field]: val }, true);
          });
        }
      }
      controls.append(wireLabel);
      if (!asset.attachment) controls.append(maskLabel);
      row.appendChild(controls);
      if (asset.attachment) {
        title.textContent = asset.display_name;
        attachmentControls(asset, row);
      }
      listHost.appendChild(row);
      equip.addEventListener('change', () => setModularPart(asset.part_id, { visible: equip.checked }));
      tint.addEventListener('input', () => setModularPart(asset.part_id, { tint: tint.value.toUpperCase() }, true));
      wire.addEventListener('change', () => setModularPart(asset.part_id, { wireframe: wire.checked }));
      mask.addEventListener('change', () => setModularPart(asset.part_id, { apply_body_mask: mask.checked }));
    }
    $('part-mask-overlay').addEventListener('change', (e) => {
      app.partsView.maskOverlay = e.target.checked;
      applyBodyMaskFromState();
    });
    $('parts-reset-btn').addEventListener('click', resetModularParts);
    const f3btn = $('phase-f-diagnose-btn');
    if (f3btn) f3btn.addEventListener('click', runPhaseFDiagnostics);
    setupDynamicsUi();
    setupClothUi();
  }

  // ---------- Shared Phase F simulation state (Rust-authored frames) ----------
  function activeClipInfo() {
    const clip = app.animation.clip;
    return {
      clip,
      clipId: clip ? clip.animation_id : 'mixamo_walking',
      variant: clip ? app.animation.variant : 'in_place',
      duration: clip ? Math.max(0.05, animationDuration()) : 0.9667,
    };
  }
  function simulationPoseMode() {
    return (app.animation.poseFromClip && app.animation.clip && app.state?.rig) ? 'clip' : 'static';
  }
  function simModeSafe() { return simulationPoseMode(); }
  function simulationPartSnapshot() {
    const parts = app.state?.parts || {};
    const out = {};
    for (const id of ['knee_cloak', 'cc0_elegant_blouse', 'swept_ponytail', 'belt_pouch', 'short_swept', 'wrist_bracer', 'shield_proxy', 'sword_proxy']) {
      if (parts[id] !== undefined) out[id] = parts[id];
    }
    return out;
  }
  function simulationBaseKey(extra) {
    return JSON.stringify({
      macro: app.state?.macro,
      detail: app.state?.detail,
      materials: app.state?.materials,
      parts: simulationPartSnapshot(),
      ...extra,
    });
  }
  function simulationStatusColor(status) {
    if (status === 'ready' || status === 'playing') return '#8ef0a8';
    if (status === 'generating') return '#ffd166';
    if (status === 'stale') return '#ffb45e';
    if (status === 'error') return '#ff7a7a';
    if (status === 'static_comparison') return '#79d8ff';
    return '#9aa8b6';
  }
  function setStatusLine(id, text, status) {
    const el = $(id);
    if (!el) return;
    if (el.textContent !== text) el.textContent = text;
    if (el.dataset.status !== status) el.dataset.status = status;
  }

  // ---------- Secondary motion (F4): Rust frames synced to clip playback ----------
  function dynamicsConfigFromUi() {
    const chainSel = $('dynamics-chain')?.value || 'ponytail';
    const chains = chainSel === 'both' ? ['swept_ponytail', 'belt_pouch'] : chainSel === 'pouch' ? ['belt_pouch'] : ['swept_ponytail'];
    return {
      enabled: !!$('dynamics-enabled')?.checked,
      stiffness: Number($('dynamics-stiffness')?.value ?? 0.72),
      damping: Number($('dynamics-damping')?.value ?? 5),
      gravity: Number($('dynamics-gravity')?.value ?? 9.81),
      wind: [Number($('dynamics-wind')?.value ?? 0), 0, 0],
      collisions: !!$('dynamics-collisions')?.checked,
      iterations: Math.max(1, Math.round(Number($('dynamics-iterations')?.value ?? 6))),
      substeps: 1, mass_kg: 0.25, collision_radius_m: 0.018, max_bend_rad: 1.35,
      chains,
    };
  }
  function syncDynamicsUiFromState() {
    const cfg = app.state?.dynamics;
    if ($('dynamics-enabled')) $('dynamics-enabled').checked = !!(cfg && cfg.enabled);
    if (!cfg) return;
    const chains = [...(cfg.chains || [])];
    if ($('dynamics-chain')) {
      $('dynamics-chain').value = chains.includes('belt_pouch') && chains.includes('swept_ponytail') ? 'both'
        : chains.includes('belt_pouch') ? 'pouch' : 'ponytail';
    }
    const map = { 'dynamics-stiffness': 'stiffness', 'dynamics-damping': 'damping', 'dynamics-gravity': 'gravity', 'dynamics-iterations': 'iterations' };
    for (const [id, key] of Object.entries(map)) {
      const el = $(id); if (el && Number.isFinite(cfg[key])) el.value = String(cfg[key]);
      const lab = $(`${id}-val`); if (lab && Number.isFinite(cfg[key])) lab.textContent = key === 'iterations' ? String(cfg[key]) : Number(cfg[key]).toFixed(key === 'stiffness' ? 2 : 1);
    }
    if ($('dynamics-wind')) $('dynamics-wind').value = String(cfg.wind?.[0] ?? 0);
    const wl = $('dynamics-wind-val'); if (wl) wl.textContent = Number(cfg.wind?.[0] ?? 0).toFixed(1);
    if ($('dynamics-collisions')) $('dynamics-collisions').checked = cfg.collisions !== false;
  }
  function dynamicsTargetParts() {
    const cfg = app.state?.dynamics;
    if (!cfg?.enabled) return { enabled: false, visible: [], missing: [] };
    const chains = cfg.chains || ['swept_ponytail'];
    const missing = [];
    const visible = [];
    for (const id of chains) {
      const inst = partInstance(id);
      if (inst?.visible) visible.push(id); else missing.push(id);
    }
    return { enabled: true, visible, missing };
  }
  function dynamicsKey() {
    const clip = activeClipInfo();
    const cfg = dynamicsConfigFromUi();
    return simulationBaseKey({ clipId: clip.clipId, variant: clip.variant, duration: clip.duration, dynamics: cfg });
  }
  function setDynamicsStatus(status, detail = '') {
    app.dynamics.status = status;
    const head = status === 'ready' ? 'READY — DYNAMIC' : status.replaceAll('_', ' ').toUpperCase();
    const text = `Secondary: ${head}${detail ? ` · ${detail}` : ''}`;
    setStatusLine('dynamics-status', text, status);
  }
  function showDynamicsDiagnostics(res) {
    const el = $('dynamics-diagnostics'); if (!el) return;
    if (!res) { if (el.textContent !== 'Secondary motion disabled.') el.textContent = 'Secondary motion disabled.'; return; }
    const d = res.diagnostics;
    const mode = simulationPoseMode() === 'clip' ? 'clip-synced' : 'clip-synced (applies on play / scrub)';
    const text = `Rust 120 Hz · ${d.internal_steps} steps · ${d.chains?.join(' + ') || ''} · max length error ${(d.max_length_error_m*1000).toFixed(3)} mm (final ${(d.final_length_error_m*1000).toFixed(3)} mm) · collision events ${d.collision_events} (max ${(d.max_collision_penetration_m*1000).toFixed(2)} mm) · bend excess ${d.max_bend_excess_rad.toFixed(3)} rad · ${d.base_joint_count} base joints + ${d.extension_joint_count} extension · ${d.cost_ms.toFixed(1)} ms · ${mode} · live solver not in standard GLB`;
    if (el.textContent !== text) el.textContent = text;
    const tv = `${(app.dynamics.frames?.[app.dynamics.frameIndex]?.time_s ?? 0).toFixed(2)} s`;
    if ($('dynamics-time-val')?.textContent !== tv) $('dynamics-time-val').textContent = tv;
  }
  function dynamicsOverlayGroup() {
    const viewer = app.viewer;
    if (!viewer) return null;
    if (!viewer.dynamicsOverlay) {
      const group = new THREE.Group(); group.name = 'secondary_overlay';
      const lineGeo = new THREE.BufferGeometry(); lineGeo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(3 * 64), 3));
      const line = new THREE.Line(lineGeo, new THREE.LineBasicMaterial({ color: 0xffb347, depthTest: false }));
      line.renderOrder = 30; group.add(line);
      const sphereGeo = new THREE.SphereGeometry(1, 8, 6);
      const spheres = []; for (let i=0;i<8;i++){ const m=new THREE.Mesh(sphereGeo,new THREE.MeshBasicMaterial({color:0x66ddff,wireframe:true,transparent:true,opacity:.35,depthTest:false})); m.visible=false; m.renderOrder=29; group.add(m); spheres.push(m); }
      viewer.scene.add(group);
      viewer.dynamicsOverlay = { group, line, spheres };
    }
    return viewer.dynamicsOverlay;
  }
  function updateDynamicsOverlay(frame) {
    const wanted = !!$('dynamics-overlay')?.checked && !$('dynamics-static')?.checked && !!frame && !!app.state?.dynamics?.enabled && simulationPoseMode() === 'clip';
    if (!wanted) {
      const existing = app.viewer?.dynamicsOverlay;
      if (existing) existing.group.visible = false;
      return;
    }
    const ov = dynamicsOverlayGroup(); if (!ov) return;
    const show = true;
    ov.group.visible = show;
    const pts = [];
    for (const chain of Object.values(frame.chain_points || {})) for (const p of chain) pts.push([-p[0], p[2], p[1]]);
    const pos = ov.line.geometry.attributes.position;
    pos.array.fill(0);
    for (let i=0;i<Math.min(pts.length,pos.array.length/3);i++){ pos.array[i*3]=pts[i][0]; pos.array[i*3+1]=pts[i][1]; pos.array[i*3+2]=pts[i][2]; }
    pos.needsUpdate = true;
    ov.line.geometry.setDrawRange(0, Math.min(pts.length, pos.array.length/3));
    let si=0;
    for (const c of (frame.colliders || [])) {
      if (si >= ov.spheres.length) break;
      const m = ov.spheres[si++];
      m.position.set(-c.a[0], c.a[2], c.a[1]); m.scale.setScalar(c.radius_m); m.visible = true;
    }
    for (;si<ov.spheres.length;si++) ov.spheres[si].visible = false;
  }
  function restoreStaticModularPart(id) {
    const mp = app.viewer?.modularParts?.get(id);
    const pe = (app.lastEval?.modular_parts || []).find(p => p.id === id);
    if (!mp || !pe) return;
    const posAttr = mp.geometry.attributes.position, nrmAttr = mp.geometry.attributes.normal;
    if (pe.positions && pe.positions.length === posAttr.array.length) {
      for (let r = 0; r < posAttr.array.length; r += 3) {
        posAttr.array[r] = -pe.positions[r]; posAttr.array[r+1] = pe.positions[r+2]; posAttr.array[r+2] = pe.positions[r+1];
      }
      posAttr.needsUpdate = true;
    }
    if (pe.normals && pe.normals.length === nrmAttr.array.length) {
      for (let r = 0; r < nrmAttr.array.length; r += 3) {
        nrmAttr.array[r] = -pe.normals[r]; nrmAttr.array[r+1] = pe.normals[r+2]; nrmAttr.array[r+2] = pe.normals[r+1];
      }
      nrmAttr.needsUpdate = true;
    }
    mp.geometry.computeBoundingBox(); mp.geometry.computeBoundingSphere();
    mp.mesh.visible = !!pe.visible;
  }
  function applyDynamicsFrame(frame, opts = {}) {
    if (!frame || !app.viewer) return;
    if ($('dynamics-static')?.checked || opts.forceStatic) {
      for (const [id] of Object.entries(frame.dynamic_part_positions || {})) restoreStaticModularPart(id);
      updateDynamicsOverlay(null);
      return;
    }
    for (const [id, positions] of Object.entries(frame.dynamic_part_positions || {})) {
      const mp = app.viewer.modularParts.get(id); if (!mp) continue;
      const posAttr = mp.geometry.attributes.position;
      if (positions.length !== posAttr.array.length) continue;
      for (let r=0;r<posAttr.array.length;r+=3) { posAttr.array[r] = -positions[r]; posAttr.array[r+1] = positions[r+2]; posAttr.array[r+2] = positions[r+1]; }
      posAttr.needsUpdate = true;
      mp.geometry.computeVertexNormals();
      if (!opts.quiet) {
        mp.geometry.computeBoundingBox(); mp.geometry.computeBoundingSphere();
      }
      mp.mesh.visible = !!partInstance(id)?.visible;
    }
    updateDynamicsOverlay(frame);
    if (!opts.quiet) showDynamicsDiagnostics({ frames: app.dynamics.frames, diagnostics: app.dynamics.diagnostics });
  }
  function nearestFrameIndex(frames, time) {
    if (!frames?.length) return 0;
    let best = 0, bestD = Infinity;
    for (let i = 0; i < frames.length; i++) {
      const d = Math.abs(frames[i].time_s - time);
      if (d < bestD) { bestD = d; best = i; }
    }
    return best;
  }
  function applyDynamicsAtTime(time, opts = {}) {
    if (!app.dynamics.frames?.length || !app.dynamics.key) return false;
    if (simulationPoseMode() !== 'clip' && !opts.force) { updateDynamicsOverlay(null); return false; }
    const idx = nearestFrameIndex(app.dynamics.frames, time);
    app.dynamics.frameIndex = idx;
    app.dynamics.displayTime = time;
    const frame = interpolatedDynamicsFrame(app.dynamics.frames, time);
    applyDynamicsFrame(frame, { ...opts, quiet: opts.quiet !== false });
    if (!opts.quiet) {
      const slider = $('dynamics-time');
      const timeText = `${frame.time_s.toFixed(2)} s`;
      if (slider) { const max = String(activeClipInfo().duration); if (slider.max !== max) slider.max = max; if (slider.value !== String(frame.time_s)) slider.value = String(frame.time_s); }
      const lab = $('dynamics-time-val');
      if (lab && lab.textContent !== timeText) lab.textContent = timeText;
    }
    return true;
  }
  function invalidateDynamicsFrames() {
    app.dynamics.requestToken++;
    app.dynamics.frames = null; app.dynamics.diagnostics = null; app.dynamics.key = null; app.dynamics.pendingKey = null;
    for (const id of ['swept_ponytail', 'belt_pouch']) restoreStaticModularPart(id);
    updateDynamicsOverlay(null);
    showDynamicsDiagnostics(null);
  }
  async function prepareDynamicsSimulation(force = false) {
    if (!app.state) return null;
    const cfg = dynamicsConfigFromUi();
    app.state.dynamics = cfg;
    const target = dynamicsTargetParts();
    if (!cfg.enabled) {
      stopDynamicsPlaybackTimer();
      invalidateDynamicsFrames();
      app.dynamics.status = 'disabled'; app.dynamics.error = null;
      setDynamicsStatus('disabled', cfg.enabled ? '' : 'enable checkbox off');
      $('dynamics-diagnostics').textContent = 'Secondary motion disabled.';
      return null;
    }
    if (target.missing.length) {
      stopDynamicsPlaybackTimer();
      invalidateDynamicsFrames();
      app.dynamics.status = 'error';
      app.dynamics.error = `configured chain part(s) not visible/equipped: ${target.missing.join(', ')}`;
      setDynamicsStatus('error', app.dynamics.error);
      $('dynamics-diagnostics').textContent = `Secondary error: ${app.dynamics.error}. Equip the configured chain parts or change Chains.`;
      return null;
    }
    if (!target.visible.length) {
      invalidateDynamicsFrames();
      setDynamicsStatus('disabled', 'no matching chain part visible');
      $('dynamics-diagnostics').textContent = 'Secondary motion inactive: no configured chain part is visible.';
      return null;
    }
    const key = dynamicsKey();
    if (!force && app.dynamics.frames?.length && app.dynamics.key === key) {
      if (simulationPoseMode() === 'clip') applyDynamicsAtTime(app.animation.time);
      return app.dynamics.lastResult;
    }
    if (!force && app.dynamics.pendingKey === key && app.dynamics.status === 'generating') return app.dynamics.lastResult;
    app.dynamics.requestToken++;
    const token = app.dynamics.requestToken;
    app.dynamics.pendingKey = key;
    app.dynamics.key = null;
    app.dynamics.frames = null; app.dynamics.diagnostics = null;
    setDynamicsStatus('generating', `${activeClipInfo().clipId} · ${activeClipInfo().variant}`);
    $('dynamics-diagnostics').textContent = 'Generating Rust secondary frames…';
    try {
      const clip = activeClipInfo();
      const res = await fetch('/api/phase-f/simulate', { method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({ state: clone(app.state), clip_id: clip.clipId, variant: clip.variant, duration_s: clip.duration, fps: 30, dynamics_override: cfg }) });
      const data = await res.json();
      if (token !== app.dynamics.requestToken) return null;
      if (!res.ok) throw Error(data?.error?.message || `HTTP ${res.status}`);
      app.dynamics.frames = data.frames; app.dynamics.diagnostics = data.diagnostics; app.dynamics.lastResult = data;
      app.dynamics.key = key; app.dynamics.pendingKey = null; app.dynamics.error = null;
      app.dynamics.mode = 'clip';
      const slider = $('dynamics-time'); if (slider) slider.max = String(clip.duration);
      if (simulationPoseMode() === 'clip') applyDynamicsAtTime(app.animation.time);
      else {
        updateDynamicsOverlay(null);
        showDynamicsDiagnostics(data);
      }
      setDynamicsStatus('ready', simulationPoseMode() === 'clip' ? `${dynLabel(cfg.chains)} · paused · synced ${app.animation.time.toFixed(2)} s` : `${dynLabel(cfg.chains)} · clip prepared · ready for play/scrub`);
      return data;
    } catch (err) {
      if (token !== app.dynamics.requestToken) return null;
      app.dynamics.frames = null; app.dynamics.key = null; app.dynamics.pendingKey = null; app.dynamics.error = err.message;
      app.dynamics.status = 'error';
      setDynamicsStatus('error', err.message);
      $('dynamics-diagnostics').textContent = `secondary simulation failed: ${err.message}`;
      updateDynamicsOverlay(null);
      return null;
    }
  }
  function dynLabel(chains) {
    const c = chains || [];
    if (c.includes('swept_ponytail') && c.includes('belt_pouch')) return 'ponytail + pouch';
    if (c.includes('belt_pouch')) return 'pouch';
    return 'ponytail';
  }
  function stopDynamicsPlaybackTimer() { /* clip playback owns timing */ }
  function syncDynamicsUiLabels() {
    const btn = $('dynamics-play-btn'); if (!btn) return;
    const label = app.animation.playing ? 'Pause animation' : 'Play with animation';
    if (btn.textContent !== label) btn.textContent = label;
    const st = app.dynamics.status;
    if (st === 'ready') {
      if ($('dynamics-static')?.checked) {
        setDynamicsStatus('static_comparison', 'static skinned-only comparison');
      } else {
        setDynamicsStatus('ready', simulationPoseMode() === 'clip' ? `${dynLabel(app.state?.dynamics?.chains)} · ${app.animation.playing ? 'playing' : 'paused'} · synced ${app.animation.time.toFixed(2)} s` : `${dynLabel(app.state?.dynamics?.chains)} · ${app.animation.playing ? 'playing' : 'clip prepared'} · ready for play/scrub`);
      }
    } else if (st === 'static_comparison' && !$('dynamics-static')?.checked) {
      setDynamicsStatus('ready', `${dynLabel(app.state?.dynamics?.chains)} · ready`);
    }
  }
  function setupDynamicsUi() {
    syncDynamicsUiFromState();
    const onChange = () => {
      const cfg = dynamicsConfigFromUi();
      app.state.dynamics = cfg;
      const map = { 'dynamics-stiffness': 'stiffness', 'dynamics-damping': 'damping', 'dynamics-gravity': 'gravity', 'dynamics-iterations': 'iterations', 'dynamics-wind': 'wind' };
      for (const [id, key] of Object.entries(map)) {
        const lab = $(`${id}-val`); const el = $(id); if (!lab || !el) continue;
        lab.textContent = key === 'iterations' ? String(el.value) : Number(el.value).toFixed(key === 'stiffness' ? 2 : 1);
      }
      scheduleSimulationRefresh('dynamics', 60);
    };
    for (const id of ['dynamics-enabled','dynamics-chain','dynamics-stiffness','dynamics-damping','dynamics-gravity','dynamics-wind','dynamics-iterations','dynamics-collisions']) {
      $(id)?.addEventListener('change', onChange);
    }
    $('dynamics-overlay')?.addEventListener('change', () => { if (app.dynamics.frames?.length) applyDynamicsAtTime(app.animation.time, { force: true }); });
    $('dynamics-static')?.addEventListener('change', () => { if (app.dynamics.frames?.length) applyDynamicsAtTime(app.animation.time, { force: true }); syncDynamicsUiLabels(); });
    $('dynamics-preview-btn')?.addEventListener('click', () => { prepareDynamicsSimulation(true); });
    $('dynamics-play-btn')?.addEventListener('click', async () => { if (app.animation.playing) pauseAnimationPlayback(); else await startAnimationPlayback(); });
    $('dynamics-reset-btn')?.addEventListener('click', () => {
      if (app.animation.playing) pauseAnimationPlayback();
      if (app.animation.clip) setAnimationTime(0, true);
      $('dynamics-time').value = '0';
      $('dynamics-time-val').textContent = '0.00 s';
      if (app.dynamics.frames?.length) applyDynamicsAtTime(0, { force: true });
    });
    $('dynamics-time')?.addEventListener('input', () => {
      const t = Number($('dynamics-time').value);
      if (!app.dynamics.frames?.length) return;
      if (app.animation.playing) pauseAnimationPlayback();
      if (simulationPoseMode() === 'clip' && app.animation.clip) {
        applyAnimationPoseAtTime(t, true);
        applyDynamicsAtTime(t, { force: true });
      } else {
        applyDynamicsAtTime(t, { force: true });
      }
      if ($('dynamics-time-val')) $('dynamics-time-val').textContent = `${t.toFixed(2)} s`;
    });
  }

  // ---------- Cloth simulation (F5): Rust frames synced to static pose / clip ----------
  const CLOTH_PROFILES = {
    wool: { density_g_m2: 260, stretch_stiffness: 0.92, bend_stiffness: 0.55, damping: 3.5, friction: 0.55, thickness_m: 0.006, wind_response: 1.0 },
    linen: { density_g_m2: 180, stretch_stiffness: 0.88, bend_stiffness: 0.38, damping: 4.0, friction: 0.45, thickness_m: 0.004, wind_response: 0.9 },
    silk: { density_g_m2: 95, stretch_stiffness: 0.80, bend_stiffness: 0.22, damping: 5.0, friction: 0.30, thickness_m: 0.002, wind_response: 1.2 },
    leather: { density_g_m2: 620, stretch_stiffness: 0.97, bend_stiffness: 0.82, damping: 6.0, friction: 0.75, thickness_m: 0.008, wind_response: 0.55 },
  };
  function clothConfigFromUi() {
    const profile = $('cloth-profile')?.value || 'wool';
    const d = CLOTH_PROFILES[profile] || CLOTH_PROFILES.wool;
    return { enabled: !!$('cloth-enabled')?.checked, profile,
      density_g_m2: d.density_g_m2, stretch_stiffness: Number($('cloth-stretch')?.value ?? d.stretch_stiffness),
      bend_stiffness: Number($('cloth-bend')?.value ?? d.bend_stiffness), damping: Number($('cloth-damping')?.value ?? d.damping),
      gravity: Number($('cloth-gravity')?.value ?? 9.81), wind: [Number($('cloth-wind')?.value ?? 0), 0, 0],
      wind_response: d.wind_response, friction: Number($('cloth-friction')?.value ?? d.friction),
      thickness_m: Number($('cloth-thickness')?.value ?? d.thickness_m),
      iterations: Math.max(1, Math.round(Number($('cloth-iterations')?.value ?? 8))), substeps: 2,
      collisions: !!$('cloth-collisions')?.checked };
  }
  function syncClothUiFromState() {
    const cfg = app.state?.cloth;
    if ($('cloth-enabled')) $('cloth-enabled').checked = !!(cfg && cfg.enabled);
    if (!cfg) return;
    const map = { 'cloth-profile': 'profile', 'cloth-stretch': 'stretch_stiffness', 'cloth-bend': 'bend_stiffness', 'cloth-damping': 'damping', 'cloth-gravity': 'gravity', 'cloth-friction': 'friction', 'cloth-thickness': 'thickness_m', 'cloth-iterations': 'iterations' };
    for (const [id, key] of Object.entries(map)) { const el = $(id); if (el && cfg[key] != null) el.value = String(cfg[key]); const lab = $(`${id}-val`); if (lab && cfg[key] != null) lab.textContent = key === 'iterations' ? String(cfg[key]) : Number(cfg[key]).toFixed(key === 'stretch_stiffness' || key === 'bend_stiffness' || key === 'friction' || key === 'damping' ? 2 : 3); }
    if ($('cloth-wind')) $('cloth-wind').value = String(cfg.wind?.[0] ?? 0);
    const wl = $('cloth-wind-val'); if (wl) wl.textContent = Number(cfg.wind?.[0] ?? 0).toFixed(1);
    if ($('cloth-collisions')) $('cloth-collisions').checked = cfg.collisions !== false;
  }
  function clothTargetVisible() {
    const cfg = app.state?.cloth;
    const inst = partInstance('knee_cloak');
    return !!(cfg?.enabled && inst?.visible);
  }
  function clothKey(mode) {
    const clip = activeClipInfo();
    const cfg = clothConfigFromUi();
    const rigSig = mode === 'static' ? (app.state?.rig?.pose || null) : null;
    return simulationBaseKey({
      mode,
      clipId: mode === 'clip' ? clip.clipId : null,
      variant: mode === 'clip' ? clip.variant : null,
      duration: mode === 'clip' ? clip.duration : 0.9,
      preroll: mode === 'clip' ? 2 : 0,
      cloth: cfg,
      rig: rigSig,
    });
  }
  function clothStatusDetail() {
    const st = app.cloth;
    if (st.status === 'disabled') return st.error || 'disabled';
    if (st.status === 'generating') return st.detail || 'generating Rust frames…';
    if (st.status === 'error') return st.error || 'error';
    if (st.status === 'stale') return 'state changed — regeneration queued';
    if (st.status === 'static_comparison') return 'static skinned-only comparison';
    const t = (st.frames?.[st.frameIndex]?.time_s ?? 0).toFixed(2);
    if (st.mode === 'clip') {
      return `${app.animation.playing ? 'playing with animation' : 'paused'} · synced ${t} s`;
    }
    return `${st.playing ? 'playing settle' : 'settled frame'} · ${t} s`;
  }
  function updateClothStatus(overrideStatus = null) {
    if (overrideStatus) app.cloth.status = overrideStatus;
    const st = app.cloth;
    if (st.status === 'ready' && $('cloth-static')?.checked) st.status = 'static_comparison';
    if (st.status === 'static_comparison' && !$('cloth-static')?.checked) st.status = 'ready';
    const label = st.status;
    let head = label.replaceAll('_', ' ').toUpperCase();
    if (label === 'ready') head = 'READY — DYNAMIC';
    setStatusLine('cloth-status', `Cloth: ${head}${st.status !== 'disabled' ? ` · ${clothStatusDetail()}` : (st.error ? ` · ${st.error}` : '')}`, label);
  }
  function setClothStatus(status, detail = '') {
    app.cloth.status = status;
    app.cloth.error = status === 'error' ? detail : '';
    app.cloth.detail = detail;
    updateClothStatus();
  }
  function showClothDiagnostics(res) {
    const el = $('cloth-diagnostics'); if (!el) return;
    if (!res) { if (el.textContent !== 'Cloth simulation disabled.') el.textContent = 'Cloth simulation disabled.'; return; }
    const d = res.diagnostics;
    const mode = d.static_pose ? 'static-pose settle' : `clip-synced, ${d.preroll_cycles} pre-roll cycle(s)`;
    const text = `Rust PBD 120 Hz · ${d.profile} · ${d.particle_count} particles / ${d.triangle_count} tris / ${d.pinned_count} pinned · ${d.internal_steps} steps (${d.iterations} iter × ${d.substeps} sub) · stretch ${d.max_stretch_ratio.toFixed(3)} / compression ${d.max_compression_ratio.toFixed(3)} · constraint err ${(d.max_constraint_error_m*1000).toFixed(2)} mm · collisions ${d.collision_events} (max pre-push ${(d.max_collision_penetration_m*1000).toFixed(1)} mm, final proxy ${(d.max_final_proxy_penetration_m*1000).toFixed(2)} mm residual) · visible body penetration ${d.frames_with_visible_penetration}/${res.frames.length} frames, max ${(d.max_visible_body_penetration_m*1000).toFixed(2)} mm (${d.visible_penetration_duration_s.toFixed(2)} s) · ${d.total_mass_kg.toFixed(3)} kg · ${d.cost_ms.toFixed(1)} ms · ${mode} · standard GLB static/offline cache only`;
    if (el.textContent !== text) el.textContent = text;
    const tv = `${(res.frames[app.cloth.frameIndex]?.time_s ?? 0).toFixed(2)} s`;
    if ($('cloth-time-val')?.textContent !== tv) $('cloth-time-val').textContent = tv;
  }
  function lerpInto(out, a, b, alpha) {
    for (let i = 0; i < out.length; i++) out[i] = a[i] + (b[i] - a[i]) * alpha;
    return out;
  }
  function lerpNormalInto(out, a, b, alpha) {
    for (let i = 0; i < out.length; i += 3) {
      const x = a[i] + (b[i] - a[i]) * alpha, y = a[i+1] + (b[i+1] - a[i+1]) * alpha, z = a[i+2] + (b[i+2] - a[i+2]) * alpha;
      const n = Math.hypot(x, y, z) || 1;
      out[i] = x / n; out[i+1] = y / n; out[i+2] = z / n;
    }
    return out;
  }
  function lerpArray(a, b, alpha) { return lerpInto(new Float32Array(a.length), a, b, alpha); }
  function lerpNormalArray(a, b, alpha) { return lerpNormalInto(new Float32Array(a.length), a, b, alpha); }
  function sampleFramePair(frames, time) {
    if (frames.length === 1) return { i0: 0, i1: 0, alpha: 0 };
    if (time <= frames[0].time_s) return { i0: 0, i1: 0, alpha: 0 };
    const last = frames.length - 1;
    if (time >= frames[last].time_s) return { i0: last, i1: last, alpha: 0 };
    let i0 = 0;
    for (let i = 0; i < last; i++) { if (time >= frames[i].time_s && time <= frames[i+1].time_s) { i0 = i; break; } }
    const t0 = frames[i0].time_s, t1 = frames[i0+1].time_s;
    const alpha = t1 > t0 + 1e-9 ? clamp((time - t0) / (t1 - t0), 0, 1) : 0;
    return { i0, i1: i0 + 1, alpha };
  }
  function interpolatedClothFrame(frames, time) {
    const { i0, i1, alpha } = sampleFramePair(frames, time);
    const f0 = frames[i0], f1 = frames[i1];
    if (i0 === i1 || alpha <= 1e-6) return f0;
    if (alpha >= 1 - 1e-6) return f1;
    let scratch = app.cloth.interp;
    if (!scratch) scratch = app.cloth.interp = { positions: null, normals: null, static_positions: null, frame: null };
    if (!scratch.positions || scratch.positions.length !== f0.positions.length) {
      scratch.positions = new Float32Array(f0.positions.length);
      scratch.normals = new Float32Array(f0.normals.length);
      scratch.static_positions = new Float32Array(f0.static_positions.length);
    }
    lerpInto(scratch.positions, f0.positions, f1.positions, alpha);
    lerpNormalInto(scratch.normals, f0.normals, f1.normals, alpha);
    lerpInto(scratch.static_positions, f0.static_positions, f1.static_positions, alpha);
    const out = scratch.frame || (scratch.frame = {});
    out.time_s = time;
    out.positions = scratch.positions;
    out.normals = scratch.normals;
    out.static_positions = scratch.static_positions;
    return out;
  }
  function interpolatedDynamicsFrame(frames, time) {
    const { i0, i1, alpha } = sampleFramePair(frames, time);
    const f0 = frames[i0], f1 = frames[i1];
    if (i0 === i1 || alpha <= 1e-6) return f0;
    if (alpha >= 1 - 1e-6) return f1;
    let scratch = app.dynamics.interp;
    if (!scratch) scratch = app.dynamics.interp = { parts: new Map(), positions: {}, frame: {} };
    const out = scratch.frame;
    out.time_s = time;
    out.chain_points = f0.chain_points;
    out.colliders = f0.colliders;
    out.max_length_error_m = f0.max_length_error_m;
    out.max_bend_excess_rad = f0.max_bend_excess_rad;
    for (const id of Object.keys(f0.dynamic_part_positions || {})) {
      const p0 = f0.dynamic_part_positions[id], p1 = f1.dynamic_part_positions?.[id];
      if (!p1) { scratch.positions[id] = p0; continue; }
      let arr = scratch.parts.get(id);
      if (!arr || arr.length !== p0.length) { arr = new Float32Array(p0.length); scratch.parts.set(id, arr); }
      scratch.positions[id] = lerpInto(arr, p0, p1, alpha);
    }
    out.dynamic_part_positions = scratch.positions;
    return out;
  }
  function applyClothFrame(frame, opts = {}) {
    const mp = app.viewer?.modularParts?.get('knee_cloak');
    if (!mp || !frame) return;
    const posAttr = mp.geometry.attributes.position;
    const staticCmp = !opts.forceStatic && !!$('cloth-static')?.checked;
    const src = staticCmp && frame.static_positions ? frame.static_positions : frame.positions;
    if (src && src.length === posAttr.array.length) {
      for (let r=0;r<src.length;r+=3) { posAttr.array[r]=-src[r]; posAttr.array[r+1]=src[r+2]; posAttr.array[r+2]=src[r+1]; }
      posAttr.needsUpdate = true;
    }
    let nrmAttr = mp.geometry.attributes.normal;
    if (!nrmAttr) { mp.geometry.setAttribute('normal', new THREE.BufferAttribute(new Float32Array(posAttr.array.length), 3)); nrmAttr = mp.geometry.attributes.normal; }
    if (staticCmp || opts.forceStatic || !frame.normals || frame.normals.length !== nrmAttr.array.length) {
      mp.geometry.computeVertexNormals();
    } else {
      for (let r=0;r<frame.normals.length;r+=3) { nrmAttr.array[r]=-frame.normals[r]; nrmAttr.array[r+1]=frame.normals[r+2]; nrmAttr.array[r+2]=frame.normals[r+1]; }
      nrmAttr.needsUpdate = true;
    }
    if (!opts.quiet) {
      mp.geometry.computeBoundingBox(); mp.geometry.computeBoundingSphere();
    }
    mp.mesh.visible = !!partInstance('knee_cloak')?.visible;
  }
  function applyClothAtTime(time, opts = {}) {
    if (!app.cloth.frames?.length) return false;
    const frames = app.cloth.frames;
    const modeClip = app.cloth.mode === 'clip';
    const t = modeClip ? clamp(time, 0, frames[frames.length - 1].time_s)
      : (opts.explicitTime ? clamp(time, 0, frames[frames.length - 1].time_s) : frames[clamp(app.cloth.frameIndex ?? frames.length - 1, 0, frames.length - 1)].time_s);
    const idx = nearestFrameIndex(frames, t);
    app.cloth.frameIndex = idx;
    app.cloth.displayTime = t;
    const frame = interpolatedClothFrame(frames, t);
    applyClothFrame(frame, opts);
    if (!opts.quiet) {
      const slider = $('cloth-time');
      if (slider) {
        const max = String(modeClip ? activeClipInfo().duration : frames[frames.length - 1].time_s);
        if (slider.max !== max) slider.max = max;
        if (slider.value !== String(t)) slider.value = String(t);
      }
      const lab = $('cloth-time-val');
      const timeText = `${t.toFixed(2)} s`;
      if (lab && lab.textContent !== timeText) lab.textContent = timeText;
    }
    return true;
  }
  function stopClothSettlePlayback() {
    app.cloth.playing = false;
    if (app.cloth.settleRafId) cancelAnimationFrame(app.cloth.settleRafId);
    app.cloth.settleRafId = null;
    updateClothStatus();
  }
  function playClothSettle() {
    if (app.cloth.playing) { stopClothSettlePlayback(); return; }
    if (!app.cloth.frames?.length || app.cloth.mode !== 'static') return;
    if ((app.cloth.frameIndex ?? 0) >= app.cloth.frames.length - 1) {
      app.cloth.frameIndex = 0;
      applyClothAtTime(app.cloth.frames[0].time_s);
    }
    app.cloth.playing = true;
    const frames = app.cloth.frames;
    const total = frames[frames.length - 1].time_s || 0.9;
    const loop = (now) => {
      if (!app.cloth.playing || !app.cloth.frames?.length) return;
      if (!app.cloth.settleStart) app.cloth.settleStart = now - (frames[app.cloth.frameIndex]?.time_s || 0) * 1000;
      let t = (now - app.cloth.settleStart) / 1000;
      if (t >= total) { t = total; app.cloth.settleStart = null; app.cloth.frameIndex = frames.length - 1; applyClothAtTime(total, { explicitTime: true }); stopClothSettlePlayback(); return; }
      app.cloth.frameIndex = nearestFrameIndex(frames, t);
      applyClothAtTime(t, { explicitTime: true });
      updateClothStatus();
      app.cloth.settleRafId = requestAnimationFrame(loop);
    };
    app.cloth.settleStart = null;
    app.cloth.settleRafId = requestAnimationFrame(loop);
    updateClothStatus();
  }
  function invalidateClothFrames() {
    app.cloth.requestToken++;
    clearTimeout(app.cloth.refreshTimer); app.cloth.refreshTimer = null;
    stopClothSettlePlayback();
    app.cloth.frames = null; app.cloth.diagnostics = null; app.cloth.key = null; app.cloth.pendingKey = null;
    restoreStaticModularPart('knee_cloak');
  }
  async function prepareClothSimulation(force = false) {
    if (!app.state) return null;
    const cfg = clothConfigFromUi();
    app.state.cloth = cfg;
    const inst = partInstance('knee_cloak');
    if (!cfg.enabled) {
      invalidateClothFrames();
      app.cloth.status = 'disabled'; app.cloth.error = '';
      updateClothStatus(); showClothDiagnostics(null);
      return null;
    }
    if (!inst?.visible) {
      invalidateClothFrames();
      app.cloth.status = 'disabled'; app.cloth.error = 'cloak not equipped';
      updateClothStatus(); $('cloth-diagnostics').textContent = 'Cloth simulation inactive: equip Knee cloak · wool fixture.';
      return null;
    }
    const mode = simulationPoseMode();
    const key = clothKey(mode);
    if (!force && app.cloth.frames?.length && app.cloth.key === key && app.cloth.mode === mode) {
      if (mode === 'clip') applyClothAtTime(app.animation.time); else applyClothAtTime(app.animation.time);
      updateClothStatus();
      return app.cloth.lastResult;
    }
    if (!force && app.cloth.pendingKey === key && app.cloth.status === 'generating') return app.cloth.lastResult;
    app.cloth.requestToken++;
    const token = app.cloth.requestToken;
    stopClothSettlePlayback();
    app.cloth.pendingKey = key; app.cloth.key = null; app.cloth.frames = null; app.cloth.diagnostics = null;
    restoreStaticModularPart('knee_cloak');
    setClothStatus('generating', mode === 'clip' ? `${activeClipInfo().clipId} · ${activeClipInfo().variant}` : 'static-pose settle');
    $('cloth-diagnostics').textContent = 'Generating Rust cloth frames…';
    try {
      const clip = activeClipInfo();
      const duration = mode === 'clip' ? clip.duration : 0.9;
      const body = { state: clone(app.state), pose_mode: mode, duration_s: duration, fps: 30, cloth_override: cfg };
      if (mode === 'clip') { body.clip_id = clip.clipId; body.variant = clip.variant; body.preroll_cycles = 2; }
      const res = await fetch('/api/phase-f/cloth', { method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify(body) });
      const data = await res.json();
      if (token !== app.cloth.requestToken) return null;
      if (!res.ok) throw Error(data?.error?.message || `HTTP ${res.status}`);
      app.cloth.frames = data.frames; app.cloth.diagnostics = data.diagnostics; app.cloth.lastResult = data;
      app.cloth.key = key; app.cloth.pendingKey = null; app.cloth.mode = mode; app.cloth.duration = duration; app.cloth.error = '';
      app.cloth.status = 'ready';
      if (mode === 'static') app.cloth.frameIndex = data.frames.length - 1;
      else app.cloth.frameIndex = nearestFrameIndex(data.frames, app.animation.time);
      if (mode === 'clip') applyClothAtTime(app.animation.time); else applyClothAtTime(data.frames[app.cloth.frameIndex].time_s);
      updateClothStatus();
      showClothDiagnostics(data);
      syncClothButtons();
      return data;
    } catch (err) {
      if (token !== app.cloth.requestToken) return null;
      app.cloth.frames = null; app.cloth.key = null; app.cloth.pendingKey = null; app.cloth.error = err.message;
      app.cloth.status = 'error';
      restoreStaticModularPart('knee_cloak');
      updateClothStatus();
      $('cloth-diagnostics').textContent = `cloth simulation failed: ${err.message}`;
      return null;
    }
  }
  function syncClothButtons() {
    const btn = $('cloth-play-btn'); if (!btn) return;
    const label = app.cloth.mode === 'static'
      ? (app.cloth.playing ? 'Pause settle' : 'Play settle')
      : (app.animation.playing ? 'Pause animation' : 'Play with animation');
    if (btn.textContent !== label) btn.textContent = label;
  }
  function setupClothUi() {
    syncClothUiFromState();
    const syncLabels = () => { for (const [id,key] of [['cloth-stretch','stretch_stiffness'],['cloth-bend','bend_stiffness'],['cloth-damping','damping'],['cloth-gravity','gravity'],['cloth-wind','wind'],['cloth-friction','friction'],['cloth-thickness','thickness_m'],['cloth-iterations','iterations']]) { const el=$(id), lab=$(`${id}-val`); if(el&&lab) lab.textContent = key==='iterations'?String(el.value):Number(el.value).toFixed(key==='thickness_m'||key==='gravity'||key==='damping'?2:2); } };
    const onChange = () => {
      const cfg = clothConfigFromUi(); app.state.cloth = cfg; syncLabels();
      if (!cfg.enabled) { invalidateClothFrames(); setClothStatus('disabled',''); showClothDiagnostics(null); return; }
      scheduleSimulationRefresh('cloth', 120);
    };
    for (const id of ['cloth-enabled','cloth-profile','cloth-stretch','cloth-bend','cloth-damping','cloth-gravity','cloth-wind','cloth-friction','cloth-thickness','cloth-iterations','cloth-collisions']) $(id)?.addEventListener('change', onChange);
    $('cloth-profile')?.addEventListener('change', () => { const prof = CLOTH_PROFILES[$('cloth-profile').value] || CLOTH_PROFILES.wool; for (const [id,key] of [['cloth-stretch','stretch_stiffness'],['cloth-bend','bend_stiffness'],['cloth-damping','damping'],['cloth-friction','friction'],['cloth-thickness','thickness_m']]) if ($(id)) $(id).value = String(prof[key]); onChange(); });
    $('cloth-static')?.addEventListener('change', () => { updateClothStatus(); if (app.cloth.frames?.length) applyClothAtTime(app.animation.time); });
    $('cloth-preview-btn')?.addEventListener('click', () => { prepareClothSimulation(true); });
    $('cloth-play-btn')?.addEventListener('click', async () => {
      if (app.cloth.mode === 'static') { playClothSettle(); return; }
      if (app.animation.playing) pauseAnimationPlayback(); else await startAnimationPlayback();
      syncClothButtons();
    });
    $('cloth-reset-btn')?.addEventListener('click', () => {
      stopClothSettlePlayback();
      if (app.cloth.mode === 'clip' && app.animation.clip) {
        if (app.animation.playing) pauseAnimationPlayback();
        setAnimationTime(0, true);
        applyClothAtTime(0);
      } else if (app.cloth.frames?.length) {
        app.cloth.frameIndex = 0;
        applyClothAtTime(0);
        updateClothStatus();
      }
    });
    $('cloth-time')?.addEventListener('input', () => {
      const t = Number($('cloth-time').value);
      if (!app.cloth.frames?.length) return;
      stopClothSettlePlayback();
      if (app.cloth.mode === 'clip' && app.animation.clip) {
        if (app.animation.playing) pauseAnimationPlayback();
        applyAnimationPoseAtTime(t, true);
        applyClothAtTime(t);
      } else {
        const idx = nearestFrameIndex(app.cloth.frames, t);
        app.cloth.frameIndex = idx;
        applyClothAtTime(t, { explicitTime: true });
        if ($('cloth-time-val')) $('cloth-time-val').textContent = `${t.toFixed(2)} s`;
      }
      updateClothStatus();
    });
  }
  function scheduleSimulationRefresh(kind, delay = 180) {
    if (!app.state) return;
    if (kind === 'cloth') {
      clearTimeout(app.cloth.refreshTimer);
      if (!app.state.cloth?.enabled) {
        if (app.cloth.frames || app.cloth.status !== 'disabled') { invalidateClothFrames(); setClothStatus('disabled',''); showClothDiagnostics(null); }
        return;
      }
      if (!clothTargetVisible()) {
        invalidateClothFrames(); app.cloth.status = 'disabled'; app.cloth.error = 'cloak not equipped'; updateClothStatus();
        $('cloth-diagnostics').textContent = 'Cloth simulation inactive: equip Knee cloak · wool fixture.';
        return;
      }
      const mode = simulationPoseMode();
      const key = clothKey(mode);
      if (app.cloth.frames?.length && app.cloth.key === key && app.cloth.mode === mode) { updateClothStatus(); return; }
      if (app.cloth.pendingKey === key && app.cloth.status === 'generating') return;
      restoreStaticModularPart('knee_cloak');
      app.cloth.pendingKey = key;
      app.cloth.status = 'stale';
      app.cloth.detail = 'state changed — regeneration queued';
      updateClothStatus();
      app.cloth.refreshTimer = setTimeout(() => {
        app.cloth.refreshTimer = null;
        const m = simulationPoseMode();
        if (app.cloth.pendingKey !== clothKey(m)) { scheduleSimulationRefresh('cloth', 40); return; }
        prepareClothSimulation(false);
      }, delay);
      return;
    }
    if (kind === 'dynamics') {
      clearTimeout(app.dynamics.refreshTimer);
      if (!app.state.dynamics?.enabled) {
        if (app.dynamics.frames || app.dynamics.status !== 'disabled') { invalidateDynamicsFrames(); setDynamicsStatus('disabled',''); $('dynamics-diagnostics').textContent = 'Secondary motion disabled.'; }
        return;
      }
      const target = dynamicsTargetParts();
      if (target.missing.length) {
        invalidateDynamicsFrames();
        app.dynamics.status = 'error'; app.dynamics.error = `configured chain part(s) not visible/equipped: ${target.missing.join(', ')}`;
        setDynamicsStatus('error', app.dynamics.error);
        $('dynamics-diagnostics').textContent = `Secondary error: ${app.dynamics.error}. Equip the configured chain parts or change Chains.`;
        return;
      }
      const key = dynamicsKey();
      if (app.dynamics.frames?.length && app.dynamics.key === key) {
        if (simulationPoseMode() === 'clip') applyDynamicsAtTime(app.animation.time);
        syncDynamicsUiLabels();
        return;
      }
      if (app.dynamics.pendingKey === key && app.dynamics.status === 'generating') return;
      app.dynamics.pendingKey = key;
      app.dynamics.status = 'stale';
      setDynamicsStatus('stale', 'state changed — regeneration queued');
      app.dynamics.refreshTimer = setTimeout(() => {
        app.dynamics.refreshTimer = null;
        prepareDynamicsSimulation(false);
      }, delay);
    }
  }
  function simulationStateChanged() {
    if (!app.state) return;
    scheduleSimulationRefresh('cloth', 180);
    scheduleSimulationRefresh('dynamics', 180);
  }
  function applySimulationGeometryForPose(time = app.animation.time, opts = {}) {
    if (!app.viewer) return;
    const playing = !!app.animation.playing;
    const quiet = !!opts.quiet || playing;
    const mode = simulationPoseMode();
    const clothReady = !!(app.cloth.frames?.length && app.cloth.mode === mode &&
      (playing ? (app.cloth.status === 'ready' && !!app.cloth.key) : app.cloth.key === clothKey(app.cloth.mode)));
    if (clothReady) {
      applyClothAtTime(time, { quiet });
      if (!quiet) updateClothStatus();
    }
    const dynamicsReady = !!(app.dynamics.frames?.length && app.dynamics.key &&
      (playing ? app.dynamics.status === 'ready' : app.dynamics.key === dynamicsKey()));
    if (dynamicsReady) {
      if (mode === 'clip') applyDynamicsAtTime(time, { quiet });
      else updateDynamicsOverlay(null);
    }
    if (!quiet) {
      syncClothButtons();
      syncDynamicsUiLabels();
    }
  }
  async function prepareSimulationsForPlayback() {
    app.animation.poseFromClip = true;
    if (app.state?.cloth?.enabled && clothTargetVisible()) {
      const data = await prepareClothSimulation(false);
      if (!data || app.cloth.status === 'error') {
        throw Error(`Cloth generation failed: ${app.cloth.error || 'no frames'}`);
      }
    }
    if (app.state?.dynamics?.enabled) {
      const target = dynamicsTargetParts();
      if (target.missing.length) throw Error(`Secondary chain part(s) not visible: ${target.missing.join(', ')}`);
      if (target.visible.length) {
        const data = await prepareDynamicsSimulation(false);
        if (!data || app.dynamics.status === 'error') {
          throw Error(`Secondary generation failed: ${app.dynamics.error || 'no frames'}`);
        }
      }
    }
  }
  async function waitForSimulationIdle(maxMs = 12000) {
    const start = performance.now();
    while (performance.now() - start < maxMs) {
      const clothBusy = app.state?.cloth?.enabled && clothTargetVisible() && ['generating', 'stale'].includes(app.cloth.status);
      const dynBusy = app.state?.dynamics?.enabled && ['generating', 'stale'].includes(app.dynamics.status);
      if (!clothBusy && !dynBusy) { flushDeferredUi(); return true; }
      await new Promise(r => setTimeout(r, 40));
    }
    return false;
  }

  async function runPhaseFDiagnostics() {
    const el = $('phase-f-diagnostics');
    if (!el || !app.state) return;
    el.textContent = 'Analyzing posed body, garment and equipment geometry…';
    try {
      const r = await fetch('/api/phase-f/diagnose', { method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({ revision: app.latestRevision, state: app.state }) });
      const data = await r.json();
      if (!r.ok) throw Error(data?.error?.message || `HTTP ${r.status}`);
      const lines = [`F3 posed diagnostics · schema ${data.schema_version}`,
        ...data.body_part_contacts.map(c => `${c.part_id} vs body: ${c.penetration_samples}/${c.sample_count} samples inside, max ${(c.max_depth_m*1000).toFixed(2)} mm, ambiguous ${c.ambiguous}, region ${c.region}${c.intended?' (intended)':''}`),
        ...data.part_pair_intersections.map(p => `${p.a} × ${p.b}: ${p.intersecting_pairs} triangle intersections (${p.contact_kind})`),
        ...data.parts.filter(p=>p.degenerate_triangles||p.severe_compression_triangles||p.local_flipped_triangles||p.boundary_edges).map(p=>`${p.part_id}: degenerate ${p.degenerate_triangles}, compression ${p.severe_compression_triangles}, local flips ${p.local_flipped_triangles}, boundary edges ${p.boundary_edges} (${p.boundary_length_m.toFixed(3)} m)${p.correction?' · '+p.correction:''}`),
      ];
      if (app.lastEval?.grip_pose) {
        const gp = app.lastEval.grip_pose;
        lines.push(`grip pose: ${gp.note}`);
        if (gp.fingers?.length) lines.push('grip digits: ' + gp.fingers.map(f => `${f.finger} ${f.angles_deg.map(x => x.toFixed(0)).join('/')}° d=${f.joint_distances_m.map(k => (k*1000).toFixed(1)).join('/')}mm`).join(' · ') + (gp.thumb ? ` · Thumb ${gp.thumb.angles_deg.map(x=>x.toFixed(0)).join('/')}° d=${gp.thumb.joint_distances_m.map(k => (k*1000).toFixed(1)).join('/')}mm` : ''));
      }
      for (const pe of (app.lastEval?.modular_parts || [])) {
        if (pe.wear_anchor) lines.push(`layer ${pe.id}: ${pe.wear_anchor.label} (${pe.wear_anchor.mode})`);
      }
      el.textContent = lines.join('\n');
      return data;
    } catch (err) {
      el.textContent = `diagnostics failed: ${err.message}`;
    }
  }

  function setModularPart(id, patch, coalesced = false) {
    if (!app.state) return;
    const asset = app.partAssets.get(id);
    if (!asset) return;
    if (coalesced) pushUndoCoalesced(`part:${id}:${Object.keys(patch).join(',')}`);
    else pushUndo();
    const cur = app.state.parts[id] && typeof app.state.parts[id] === 'object'
      ? { ...app.state.parts[id] }
      : { version: asset.revision, visible: false, tint: asset.material.default_tint || '#FFFFFF', hue_shift: 0, saturation: 1, brightness: 1, wireframe: false, apply_body_mask: true };
    Object.assign(cur, patch);
    if (asset.attachment?.fit_profile) cur.fit_profile ??= asset.attachment.fit_profile;
    if (cur.visible) for (const [other, instance] of Object.entries(app.state.parts)) {
      if (id !== other && instance.visible && app.partAssets.get(other)?.slots.some(slot => asset.slots.includes(slot))) instance.visible = false;
    }
    if (typeof cur.tint === 'string') cur.tint = cur.tint.toUpperCase();
    app.state.parts[id] = cur;
    markEdited();
    syncPartsUiFromState();
    syncPartVisibility();
    applyBodyMaskFromState();
    updatePartsDiagnostics(app.lastEval);
    updateUndoButtons();
    requestEvaluation();
  }

  function resetModularParts() {
    if (!app.state) return;
    if (![...app.partAssets.keys()].some(id => id in app.state.parts)) return;
    pushUndo();
    let any = false;
    for (const id of app.partAssets.keys()) {
      if (app.state.parts && app.state.parts[id] !== undefined) {
        delete app.state.parts[id];
        any = true;
      }
    }
    if (!any) return;
    markEdited();
    syncPartsUiFromState();
    syncPartVisibility();
    applyBodyMaskFromState();
    updateUndoButtons();
    requestEvaluation();
    showToast('All modular parts unequipped');
  }

  function syncPartsUiFromState() {
    if (!app.state) return;
    for (const id of app.partAssets.keys()) {
      const asset = app.partAssets.get(id);
      const inst = partInstance(id);
      const eq = document.getElementById(`modular-part-${id}-equip`);
      const tint = document.getElementById(`modular-part-${id}-tint`);
      const wire = document.getElementById(`modular-part-${id}-wire`);
      const mask = document.getElementById(`modular-part-${id}-mask`);
      if (eq) eq.checked = inst.visible;
      if (tint) tint.value = (inst.tint || '#FFFFFF').toLowerCase();
      if (wire) wire.checked = inst.wireframe;
      if (mask) mask.checked = inst.apply_body_mask;
      const hue = document.getElementById(`modular-part-${id}-hue`);
      const sat = document.getElementById(`modular-part-${id}-sat`);
      const bright = document.getElementById(`modular-part-${id}-bright`);
      if (hue) {
        hue.value = String(inst.hue_shift);
        const v = document.getElementById(`modular-part-${id}-hue-val`);
        if (v) v.textContent = `Hue ${Number(inst.hue_shift).toFixed(0)}`;
      }
      if (sat) {
        sat.value = String(inst.saturation);
        const v = document.getElementById(`modular-part-${id}-sat-val`);
        if (v) v.textContent = `Sat ${Number(inst.saturation).toFixed(2)}`;
      }
      if (bright) {
        bright.value = String(inst.brightness);
        const v = document.getElementById(`modular-part-${id}-bright-val`);
        if (v) v.textContent = `Bright ${Number(inst.brightness).toFixed(2)}`;
      }
      if (asset) {
        const row = document.querySelector(`.part-row[data-part-id="${id}"]`);
        if (row) row.classList.toggle('equipped', inst.visible);
        row?.querySelectorAll('details input, details select').forEach(input => input.syncPart?.(inst));
      }
    }
    const overlay = $('part-mask-overlay');
    if (overlay) overlay.checked = !!app.partsView.maskOverlay;
  }

  function syncPartVisibility() {
    const viewer = app.viewer;
    if (!viewer) return;
    const showingReduced = geometryShowingReduced();
    const meshVisible = (rigIsActive() ? app.rigView.meshVisible : true) && !showingReduced;
    if (viewer.meshObject) viewer.meshObject.visible = meshVisible;
    if (viewer.reducedGroup) viewer.reducedGroup.visible = showingReduced;
    if (viewer.maskOverlay?.mesh && showingReduced) viewer.maskOverlay.mesh.visible = false;
    if (viewer.parts) {
      for (const [id, part] of viewer.parts) {
        part.mesh.visible = meshVisible && !!(app.state && app.state.parts && app.state.parts[id] === true);
      }
    }
    if (viewer.modularParts) {
      for (const [id, mp] of viewer.modularParts) {
        const inst = app.state ? partInstance(id) : null;
        mp.mesh.visible = meshVisible && !!inst && inst.visible;
        if (inst) {
          mp.material.color.setStyle(effectiveTintHex(inst), THREE.SRGBColorSpace);
          mp.material.wireframe = inst.wireframe;
          mp.material.roughness = inst.roughness ?? mp.data.material.roughness;
          mp.material.metalness = inst.metallic ?? mp.data.material.metallic;
          mp.material.opacity = inst.opacity ?? mp.data.material.opacity;
          mp.material.alphaTest = inst.alpha_cutoff ?? 0;
          const blend = mp.material.opacity < 1 && !mp.material.alphaTest;
          if (blend !== mp.material.transparent) mp.material.needsUpdate = true;
          mp.material.transparent = blend;
          mp.material.depthWrite = !mp.material.transparent;
        }
      }
    }
    syncReducedMaterials();
  }

  function applyBodyMaskFromState() {
    const viewer = app.viewer;
    if (!viewer || !viewer.geometry) return;
    const masked = new Set();
    for (const [id, asset] of app.partAssets) {
      const inst = app.state ? partInstance(id) : null;
      if (inst && inst.visible && inst.apply_body_mask) {
        for (const t of (asset.mask?.masked_body_triangles || [])) masked.add(t);
      }
    }
    const full = app.mesh.indices;
    const submeshes = app.mesh.submeshes || [];
    const sig = [...masked].sort((a, b) => a - b).join(',');
    if (viewer.lastMaskSig !== sig) {
      viewer.lastMaskSig = sig;
      const newIndices = [];
      const groups = [];
      const overlayIndices = [];
      for (const sub of submeshes) {
        const triStart = sub.start / 3;
        const triCount = sub.count / 3;
        const groupStart = newIndices.length;
        for (let t = 0; t < triCount; t++) {
          const tri = triStart + t;
          const i0 = full[tri * 3], i1 = full[tri * 3 + 1], i2 = full[tri * 3 + 2];
          if (masked.has(tri)) {
            overlayIndices.push(i0, i1, i2);
          } else {
            newIndices.push(i0, i1, i2);
          }
        }
        const added = newIndices.length - groupStart;
        if (added > 0) groups.push({ start: groupStart, count: added, material: sub.material });
      }
      viewer.geometry.clearGroups();
      for (const g of groups) viewer.geometry.addGroup(g.start, g.count, g.material);
      viewer.geometry.setIndex(new THREE.BufferAttribute(new Uint32Array(newIndices), 1));
      viewer.bodyMaskedTriangles = masked.size;
      const overlay = viewer.maskOverlay;
      if (overlay) {
        overlay.geometry.setIndex(new THREE.BufferAttribute(new Uint32Array(overlayIndices), 1));
      }
    }
    const overlay = viewer.maskOverlay;
    if (overlay) {
      const idx = overlay.geometry.index;
      overlay.mesh.visible = app.partsView.maskOverlay && !geometryShowingReduced() && !!idx && idx.count > 0;
    }
  }

  function updatePartsDiagnostics(evalData) {
    const el = $('parts-diagnostics');
    if (!el) return;
    const lines = [];
    const partsEval = evalData && evalData.modular_parts ? evalData.modular_parts : [];
    for (const asset of (app.partsLibrary?.parts || [])) {
      const inst = app.state ? partInstance(asset.part_id) : null;
      const pe = partsEval.find((p) => p.id === asset.part_id);
      const wdiag = asset.weight_diagnostics || {};
      const mask = asset.mask || {};
      const mat = asset.material || {};
      const missing = (mat.missing_textures || []).filter((m) => m.includes('texture'));
      const eq = inst && inst.visible ? 'equipped' : 'unequipped';
      let line = `${asset.part_id} [${eq}] (${asset.commercial_status}; slot ${(asset.slots || []).join('+')}; rigid ${asset.rigid_joint || 'weights'}): ${asset.mesh.vertex_count} verts / ${asset.mesh.triangle_count} tris / ${asset.mesh.render_vertex_count} render verts · weights ${wdiag.weighted_vertices}/${wdiag.garment_vertices}, max ${wdiag.max_influences} infl, sum ${Number(wdiag.weight_sum_min).toFixed(5)}..${Number(wdiag.weight_sum_max).toFixed(5)} · mask ${mask.masked_triangle_count}/${evalData?.body_mask?.total_body_triangles ?? '?'} visible body tris (${mask.masked_source_face_count} source faces, ${mask.delete_vert_count} deleted base verts)`;
      if (inst) {
        line += ` · tint ${effectiveTintHex(inst)} (base ${inst.tint}, hue ${inst.hue_shift}°, sat ${inst.saturation.toFixed(2)}, bright ${inst.brightness.toFixed(2)})`;
      }
      if (pe && Array.isArray(pe.bounds?.min)) {
        line += ` · fitted z ${Number(pe.bounds.min[2]).toFixed(3)}..${Number(pe.bounds.max[2]).toFixed(3)} m, skin ${Number(pe.skin_ms).toFixed(2)} ms`;
      }
      if (pe?.wear_anchor) {
        const wa = pe.wear_anchor;
        line += ` · layer ${wa.mode}${wa.parent_part ? ` -> ${wa.parent_part}${wa.parent_joint ? ` (${wa.parent_joint})` : ''}` : ''}${wa.fallback_to_body_socket ? ` [${wa.label}]` : ''}`;
      }
      if (missing.length) line += ` · MISSING TEXTURES: ${missing.join('; ')}`;
      lines.push(line);
      if (inst?.visible && pe?.hair_fit) {
        const fit = pe.hair_fit;
        lines.push(`${fit.profile} · bind only · signed samples (mm), ear triangle pairs checked separately`);
        for (const [name, r] of Object.entries({left_ear: fit.ears[0], right_ear: fit.ears[1], ...fit.scalp})) {
          const span = r.min_mm == null ? 'unknown' : `${r.min_mm.toFixed(2)}…${r.max_mm.toFixed(2)}`;
          lines.push(`${name}: ${span} · ${r.penetrations}/${r.samples} inside unintentionally · ${r.intentional} intended · ${r.gaps} gaps · ${r.ambiguous} ambiguous · ${r.crossings} crossings · ${r.uncertain_pairs} uncertain pairs`);
        }
      }
    }
    if (evalData && evalData.body_mask) {
      lines.push(`Body mask (multi-part union): ${evalData.body_mask.masked_triangle_count} / ${evalData.body_mask.total_body_triangles} body triangles hidden, ${evalData.body_mask.masked_source_face_count ?? 0} source faces covered; mask apply=${evalData.body_mask.apply}; overlays and diagnostics remain available with masks disabled.`);
    }
    const text = lines.join('\n');
    if (el.textContent !== text) el.textContent = text;
  }

  function onSliderInput(control, rawValue, pushCoalesced) {
    if (!app.state) return;
    if (!Number.isFinite(rawValue)) return;
    const value = clamp(rawValue, control.min, control.max);
    if (pushCoalesced) pushUndoCoalesced(`detail:${control.id}`);
    const apply = (id, v) => {
      setDetailRaw(id, v);
      updateRowUi(id);
    };
    if (value !== detailValue(control.id)) {
      markEdited();
      apply(control.id, value);
      if (app.linkSides) {
        const pair = app.pairByControl.get(control.id);
        if (pair && app.controlById.has(pair)) apply(pair, value);
      }
    }
    updateUndoButtons();
    applyFilters();
    requestEvaluation();
  }

  function onMacroInput(control, rawValue, pushCoalesced) {
    if (!app.state || !Number.isFinite(rawValue)) return;
    const value = Number(clamp(rawValue, control.min, control.max).toFixed(4));
    if (pushCoalesced) pushUndoCoalesced(`macro:${control.id}`);
    if (Math.abs(value - getMacroValue(control.id)) > 1e-9) {
      markEdited();
      setMacroRaw(control.id, value);
      updateMacroRowUi(control);
    }
    updateUndoButtons();
    requestEvaluation();
  }

  function setColorField(field, hex, pushCoalesced, key) {
    if (!app.state || !HEX_RE.test(hex)) return false;
    hex = hex.toUpperCase();
    if (pushCoalesced) pushUndoCoalesced(key);
    if (app.state.materials[field].toUpperCase() !== hex) {
      markEdited();
      app.state.materials[field] = hex;
      applyViewerMaterials();
    }
    const kind = field === 'skin_srgb' ? 'skin' : 'eyes';
    const inputId = kind === 'skin' ? 'skin-color' : 'eye-color';
    const hexId = kind === 'skin' ? 'skin-hex' : 'eye-hex';
    const swatchRoot = kind === 'skin' ? '#swatches' : '#eye-swatches';
    $(inputId).value = hex.toLowerCase();
    $(hexId).value = hex;
    $(hexId).classList.remove('invalid');
    for (const sw of document.querySelectorAll(`${swatchRoot} .swatch`)) {
      sw.classList.toggle('active', sw.dataset.color.toLowerCase() === hex.toLowerCase());
    }
    updateUndoButtons();
    requestEvaluation();
    return true;
  }

  function setSkinColor(hex, pushCoalesced) {
    return setColorField('skin_srgb', hex, pushCoalesced, 'skin');
  }

  function setEyeColor(hex, pushCoalesced) {
    return setColorField('eyes_srgb', hex, pushCoalesced, 'eyes');
  }

  function setMaterialLook(look, pushCoalesced) {
    if (!app.state || !app.lookOptions.some((m) => m.id === look)) return false;
    if (pushCoalesced) pushUndoCoalesced('material-look');
    if (app.state.materials.look !== look) {
      markEdited();
      app.state.materials.look = look;
      applyViewerMaterials();
      syncUiFromState();
    }
    updateUndoButtons();
    requestEvaluation();
    return true;
  }

  function onPartToggled(id, checked) {
    if (!app.state) return;
    if (!app.catalog.preview_parts.some((p) => p.id === id)) return;
    pushUndo();
    if (!app.state.parts) app.state.parts = {};
    if (checked) app.state.parts[id] = true;
    else delete app.state.parts[id];
    markEdited();
    syncPartVisibility();
    updateUndoButtons();
    requestEvaluation();
  }

  function resetMacro() {
    if (!app.state) return;
    pushUndo();
    for (const control of app.macroControls) {
      setMacroRaw(control.id, control.default);
      updateMacroRowUi(control);
    }
    markEdited();
    updateUndoButtons();
    requestEvaluation();
  }

  function resetMaterials() {
    if (!app.state) return;
    pushUndo();
    const mc = app.catalog.material_controls;
    app.state.materials = {
      skin_srgb: mc.skin_srgb_default.toUpperCase(),
      eyes_srgb: mc.eyes_srgb_default.toUpperCase(),
      look: 'skin',
    };
    markEdited();
    syncUiFromState();
    requestEvaluation();
  }

  function setState(newState, pushUndoFirst = true) {
    if (app.animation && app.animation.playing) stopAnimationPlayback();
    if (!app.state) {
      app.state = clone(newState);
    } else {
      if (pushUndoFirst) pushUndo();
      app.state = clone(newState);
    }
    app.lastEditKey = null;
    syncUiFromState();
    requestEvaluation();
  }

  function applyPresetDirect(presetId, confirmReset = true) {
    if (app.animation && app.animation.playing) stopAnimationPlayback();
    const preset = app.presetById.get(presetId);
    if (!preset) {
      showToast(`Unknown preset '${presetId}'`, true);
      return false;
    }
    const isSame = app.state && JSON.stringify(app.state) === JSON.stringify(preset.state);
    if (confirmReset && !isSame) {
      if (!window.confirm(`Apply "${preset.label}"? This resets macro, detail sliders, material, parts and name.`)) {
        return false;
      }
    }
    setState(preset.state, true);
    showToast(`Applied preset: ${preset.label}`);
    return true;
  }

  function requestEvaluation() {
    if (!app.state) return;
    app.latestRevision++;
    simulationStateChanged();
    geometryOnStateChanged();
    if (app.animation && app.animation.playing && app.animation.clip) {
      // Local playback owns per-frame geometry; appearance changes only need a
      // fresh fitted bind. Playback continues smoothly on the last bind until
      // the refreshed bind arrives (usually a few milliseconds later).
      requestLocalBindRefresh();
      return;
    }
    app.evalPending = true;
    scheduleEvaluation();
  }

  function scheduleEvaluation() {
    if (app.animation && app.animation.playing && app.animation.clip) return;
    if (app.evalInFlight || !app.evalPending || !app.state) return;
    const now = performance.now();
    const minInterval = 33; // target <= ~30 updates/sec while coalescing latest state
    const wait = Math.max(0, minInterval - (now - app.lastDispatch));
    if (wait > 0) {
      if (!app.evalTimer) {
        app.evalTimer = setTimeout(() => {
          app.evalTimer = null;
          scheduleEvaluation();
        }, wait);
      }
      return;
    }
    app.evalTimer = null;
    runEvaluation();
  }

  async function runEvaluation() {
    if (app.evalInFlight || !app.evalPending || !app.state) return;
    app.evalPending = false;
    app.evalInFlight = true;
    app.lastDispatch = performance.now();
    const revision = app.latestRevision;
    const stateSnapshot = clone(app.state);
    setLoading(true);
    try {
      const start = performance.now();
      const response = await fetch('/api/evaluate', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ revision, state: stateSnapshot }),
      });
      const roundtrip = performance.now() - start;
      if (!response.ok) {
        let message = `HTTP ${response.status}`;
        try {
          const err = await response.json();
          if (err && err.error && err.error.message) message = err.error.message;
        } catch (_) { /* ignore */ }
        throw new Error(message);
      }
      const data = await response.json();
      if (app.animation && app.animation.playing && app.animation.clip) {
        // Local playback owns per-frame geometry; discard an evaluation that
        // was already in flight when playback started so it cannot overwrite
        // the current local pose/part snapshot.
        return;
      }
      if (data.revision >= app.appliedRevision) {
        applyEvaluation(data);
        app.appliedRevision = data.revision;
        updateStatusEval(data, roundtrip);
      }
      if (!app.ready) {
        app.ready = true;
        resolveReady(app);
      }
    } catch (err) {
      showToast(`Evaluation failed: ${err.message}`, true);
      const el = $('status-warnings');
      el.hidden = false;
      el.textContent = `evaluation error: ${err.message}`;
    } finally {
      app.evalInFlight = false;
      setLoading(false);
      if (app.evalPending && !(app.animation && app.animation.playing)) scheduleEvaluation();
    }
  }

  function updateStatusEval(data, roundtripMs) {
    let warnings = app.health?.warnings ? [...app.health.warnings] : [];
    if (data.warnings && data.warnings.length) warnings.push(...data.warnings);
    showWarnings(warnings);
    const setText = (id, text) => { const el = $(id); if (el && el.textContent !== text) el.textContent = text; };
    setText('status-eval', `eval: ${data.evaluation_ms.toFixed(2)} ms Rust · ${roundtripMs.toFixed(1)} ms round-trip`);
    setText('status-targets', `targets: ${data.active_target_count} active`);
    const macroTargets = (data.active_targets || []).filter((t) =>
      t.target.startsWith('macrodetails/') || t.target.startsWith('breast/'));
    const detailCount = (data.active_targets || []).length - macroTargets.length;
    setText('macro-summary', `${macroTargets.length} macro targets · ${detailCount} detail targets active`);
    app.lastEval = data;
    updateGeometryUi();
  }

  // ---------- CS-06U manual equipment / hand authoring ----------
  function authoringSelected() {
    const ea = app.equipmentAuthoring;
    const id = ea.selectedId;
    if (!id) return null;
    const asset = app.partAssets.get(id);
    const inst = app.state ? partInstance(id) : null;
    if (!asset || !inst || !asset.attachment?.equipment) return null;
    return { id, asset, inst, contract: asset.attachment.equipment, report: equipmentReportFor(id) };
  }
  function equipmentReportFor(id) {
    const reports = (app.lastEval && app.lastEval.equipment_reports) || [];
    let r = reports.find((x) => x.part_id === id);
    if (r) return r;
    const bindReports = app.localPlayback?.bind?.meta?.equipment_reports || [];
    r = bindReports.find((x) => x.part_id === id);
    return r || null;
  }
  function equipmentEditableJoints(handName) {
    if (!handName) return [];
    const out = [{ name: handName, digit: 'wrist', joint: 0, label: `Wrist (${handName})` }];
    for (const [digit, title] of [['Index','Index'],['Middle','Middle'],['Ring','Ring'],['Pinky','Pinky'],['Thumb','Thumb']]) {
      for (let j = 1; j <= 3; j++) {
        const name = `${handName}${digit}${j}`;
        out.push({ name, digit: digit.toLowerCase(), joint: j, label: `${title} ${j} (${name})` });
      }
    }
    return out;
  }
  function authoringClipJointClaims() {
    const set = new Set();
    const clip = app.animation?.clip;
    if (clip?.frames?.length) {
      for (const name of Object.keys(clip.frames[0].pose || {})) set.add(name);
    }
    return set;
  }
  function ensureAuthoringSelection() {
    const ea = app.equipmentAuthoring;
    const visibleEquipment = [];
    for (const asset of (app.partsLibrary?.parts || [])) {
      if (!asset.attachment?.equipment) continue;
      const inst = app.state ? partInstance(asset.part_id) : null;
      if (inst?.visible) visibleEquipment.push(asset.part_id);
    }
    if (ea.selectedId && visibleEquipment.includes(ea.selectedId)) return ea.selectedId;
    if (visibleEquipment.includes('sword_proxy')) ea.selectedId = 'sword_proxy';
    else if (visibleEquipment.includes('shield_proxy')) ea.selectedId = 'shield_proxy';
    else ea.selectedId = visibleEquipment[0] || null;
    return ea.selectedId;
  }
  function populateAuthoringItemOptions() {
    const sel = $('authoring-item-select');
    if (!sel) return;
    const opts = [];
    for (const asset of (app.partsLibrary?.parts || [])) {
      if (!asset.attachment?.equipment) continue;
      const inst = app.state ? partInstance(asset.part_id) : null;
      if (!inst?.visible) continue;
      opts.push({ id: asset.part_id, label: `${asset.display_name || asset.part_id} · ${asset.part_id}` });
    }
    const key = opts.map((o) => o.id + ':' + o.label).join('|');
    if (sel.dataset.optionsKey !== key) {
      sel.innerHTML = '';
      if (!opts.length) {
        const o = document.createElement('option');
        o.value = ''; o.textContent = 'No equipped EquipmentContract item';
        sel.appendChild(o);
      } else {
        for (const o of opts) {
          const el = document.createElement('option');
          el.value = o.id; el.textContent = o.label;
          sel.appendChild(el);
        }
      }
      sel.dataset.optionsKey = key;
    }
    if (app.equipmentAuthoring.selectedId && sel.value !== app.equipmentAuthoring.selectedId) {
      sel.value = app.equipmentAuthoring.selectedId;
    }
  }
  function setAuthoringInput(id, value) {
    const el = $(id);
    if (!el) return;
    if (document.activeElement === el) return;
    const v = String(value);
    if (el.value !== v) el.value = v;
  }
  function authoringJointAnglesFromReport(report, jointName) {
    const sel = authoringSelected();
    const inst = sel?.inst;
    const stateManual = inst?.grip_mode === 'manual' ? inst?.grip_manual_pose?.joint_rotations_deg?.[jointName] : null;
    if (stateManual) return stateManual.slice();
    const hj = (report?.hand_joints || []).find((h) => h.name === jointName);
    if (hj) {
      if (hj.manual_deg) return hj.manual_deg.slice();
      if (hj.procedural_deg) return hj.procedural_deg.slice();
      return eulerDegFromQuat(hj.rotation_xyzw || IDENTITY_QUAT);
    }
    const m = inst?.grip_manual_pose?.joint_rotations_deg?.[jointName];
    if (m) return m.slice();
    const gp = app.lastEval?.grip_pose;
    if (gp?.part_id === app.equipmentAuthoring.selectedId) {
      for (const finger of (gp.fingers || [])) {
        if (jointName.includes(finger.finger)) {
          const idx = Number((jointName.match(/(\d+)$/) || [0,0])[1]) - 1;
          if (idx >= 0 && idx < 3) return [finger.angles_deg[idx], 0, 0];
        }
      }
      if (jointName.includes('Thumb') && gp.thumb) {
        const idx = Number((jointName.match(/(\d+)$/) || [0,0])[1]) - 1;
        if (idx >= 0 && idx < 3) {
          const a = gp.thumb.angles_deg;
          if (idx === 0) return [a[0], 0, a[1]];
          if (idx === 1) return [a[2], 0, a[3]];
          return [a[4], 0, 0];
        }
      }
    }
    return [0, 0, 0];
  }
  function authoringHandJointOwner(sel, jointName, clipClaims) {
    const inst = sel.inst;
    const report = sel.report;
    const hj = (report?.hand_joints || []).find((h) => h.name === jointName);
    const manual = inst.grip_mode === 'manual' && inst.grip_manual_pose?.joint_rotations_deg?.[jointName];
    const hand = sel.contract?.finger_pose?.hand || sel.contract?.hand_compatibility?.[0] || null;
    const clipClaimed = !!clipClaims?.has(jointName) || !!hj?.clip_claimed;
    if (manual) return { owner: 'manual_override', clipClaimed, warning: hj?.constraint_warning || null,
      text: `owner: manual override (wins over procedural solver${clipClaimed ? ' and animation clip channel' : ''}${hj?.constraint_warning ? '; constraint warning: ' + hj.constraint_warning : ''})` };
    if (hj?.owner === 'procedural_grip') return { owner: 'procedural_grip', clipClaimed, warning: null,
      text: `owner: procedural grip (${report?.solver || 'solver'}${clipClaimed ? '; overrides animation clip finger channel' : ''}); switch to manual override to author this joint` };
    if (hj?.owner === 'animation_pose' || clipClaimed) return { owner: 'animation_pose', clipClaimed, warning: null,
      text: `owner: animation clip / rig pose${clipClaimed ? ' (clip claims this joint)' : ''}; edit to claim it manually` };
    return { owner: 'rest', clipClaimed, warning: null,
      text: `owner: rest / unclaimed; edit to claim it manually${hand ? ` (hand ${hand})` : ''}` };
  }

  function refreshEquipmentAuthoringUi() {
    if (!$('equipment-authoring-section')) return;
    const ea = app.equipmentAuthoring;
    ensureAuthoringSelection();
    populateAuthoringItemOptions();
    const sel = authoringSelected();
    const has = !!sel;
    const select = $('authoring-item-select');
    if (select && (sel?.id || '') !== select.value) select.value = sel?.id || '';
    // Visibility of blocks is controlled with hidden attributes.
    const setBlock = (id, show) => { const el = $(id); if (el && el.hidden !== !show) el.hidden = !show; };
    setBlock('authoring-support-block', !!(has && sel.contract.modes && Object.keys(sel.contract.modes).length));
    const handAllowed = !!(has && sel.contract.finger_pose);
    setBlock('authoring-hand-block', !!(has && sel.contract.finger_pose));
    const frameLabel = $('authoring-frame-label');
    const adj = has ? (sel.inst.adjustment || { offset_m: [0,0,0], rotation_deg: [0,0,0], scale: 1 }) : null;
    if (frameLabel) {
      const frameText = has
        ? `${sel.report?.support_joint || sel.asset.attachment.rigid_joint || '—'} · ${sel.report?.anchor_kind || 'mount'} · handle Ø${Number(sel.contract.handle_radius_m * 2000).toFixed(1)} × ${Number(sel.contract.handle_length_m * 1000).toFixed(0)} mm`
        : 'No equipped equipment';
      if (frameLabel.textContent !== frameText) frameLabel.textContent = frameText;
    }
    const off = adj?.offset_m || [0,0,0];
    const rot = adj?.rotation_deg || [0,0,0];
    setAuthoringInput('authoring-tx', (off[0] * 1000).toFixed(1));
    setAuthoringInput('authoring-ty', (off[1] * 1000).toFixed(1));
    setAuthoringInput('authoring-tz', (off[2] * 1000).toFixed(1));
    setAuthoringInput('authoring-rx', Number(rot[0]).toFixed(1));
    setAuthoringInput('authoring-ry', Number(rot[1]).toFixed(1));
    setAuthoringInput('authoring-rz', Number(rot[2]).toFixed(1));
    // Mode/support anchor UI
    const modeSel = $('authoring-mode-select');
    const supportAnchor = $('authoring-support-anchor');
    if (modeSel && has && sel.contract.modes) {
      const modes = sel.contract.attachment_types || [];
      const key = modes.join('|');
      if (modeSel.dataset.optionsKey !== key) {
        modeSel.innerHTML = '';
        for (const m of modes) {
          const o = document.createElement('option');
          o.value = m;
          o.textContent = m === 'forearm_strapped' ? 'forearm_strapped — arm-mounted support anchor' : m === 'hand_gripped' ? 'hand_gripped — hand grip anchor' : m.replaceAll('_', ' ');
          modeSel.appendChild(o);
        }
        modeSel.dataset.optionsKey = key;
      }
      const mode = sel.inst.attachment_mode || sel.contract.default_attachment_type;
      if (modeSel.value !== mode) modeSel.value = mode;
      const frame = sel.contract.modes?.[mode];
      const so = sel.inst.attachment_params?.mode_offsets?.[mode] || { offset_m: [0,0,0], rotation_deg: [0,0,0] };
      setAuthoringInput('authoring-sx', (so.offset_m[0] * 1000).toFixed(1));
      setAuthoringInput('authoring-sy', (so.offset_m[1] * 1000).toFixed(1));
      setAuthoringInput('authoring-sz', (so.offset_m[2] * 1000).toFixed(1));
      setAuthoringInput('authoring-srx', Number(so.rotation_deg[0]).toFixed(1));
      setAuthoringInput('authoring-sry', Number(so.rotation_deg[1]).toFixed(1));
      setAuthoringInput('authoring-srz', Number(so.rotation_deg[2]).toFixed(1));
      if (supportAnchor && frame) {
        const supportText = `${mode}: contract anchor @ ${frame.joint} · local t (${(frame.local_translation[0]*1000).toFixed(1)}, ${(frame.local_translation[1]*1000).toFixed(1)}, ${(frame.local_translation[2]*1000).toFixed(1)}) mm · q (${frame.local_rotation_xyzw.map(v => v.toFixed(4)).join(', ')})\n${mode === 'forearm_strapped' ? 'Arm-mounted semantics: follows LeftForeArm; left-hand fingers are not a grip unless switched to hand_gripped.' : 'Hand-grip semantics: follows LeftHand; left fingers may grip the shield handle.'}`;
        if (supportAnchor.textContent !== supportText) supportAnchor.textContent = supportText;
      }
    } else if (supportAnchor) {
      const supportText = has ? 'No named attachment modes; this item uses its named socket / palm-mount contract.' : '';
      if (supportAnchor.textContent !== supportText) supportAnchor.textContent = supportText;
    }
    // Hand editor UI
    const handName = sel?.contract?.finger_pose?.hand || sel?.contract?.hand_compatibility?.[0] || null;
    const editable = equipmentEditableJoints(handName);
    const digitSel = $('authoring-digit-select');
    const jointSel = $('authoring-joint-select');
    const gripModeSel = $('authoring-grip-mode');
    if (gripModeSel) {
      const dis = !has || !handAllowed;
      if (gripModeSel.disabled !== dis) gripModeSel.disabled = dis;
      const gm = sel?.inst?.grip_mode === 'manual' ? 'manual' : 'procedural';
      if (gripModeSel.value !== gm) gripModeSel.value = gm;
    }
    if (digitSel) {
      const digits = [['wrist','Wrist (hand joint)'],['index','Index'],['middle','Middle'],['ring','Ring'],['pinky','Pinky'],['thumb','Thumb']];
      const key = (handName || '') + '|' + digits.map(d => d.join(':')).join(',');
      if (digitSel.dataset.optionsKey !== key) {
        digitSel.innerHTML = '';
        for (const [v, label] of digits) {
          const o = document.createElement('option'); o.value = v; o.textContent = label; digitSel.appendChild(o);
        }
        digitSel.dataset.optionsKey = key;
      }
      const disD = !has || !handAllowed;
      if (digitSel.disabled !== disD) digitSel.disabled = disD;
      if (!['wrist','index','middle','ring','pinky','thumb'].includes(ea.activeDigit)) ea.activeDigit = 'wrist';
      if (digitSel.value !== ea.activeDigit) digitSel.value = ea.activeDigit;
    }
    const digitJoints = editable.filter((j) => j.digit === ea.activeDigit);
    if (jointSel) {
      const key = (digitJoints.map((j) => j.name + ':' + j.label).join('|')) || 'none';
      if (jointSel.dataset.optionsKey !== key) {
        jointSel.innerHTML = '';
        for (const j of digitJoints) {
          const o = document.createElement('option');
          o.value = j.name;
          o.textContent = j.label;
          jointSel.appendChild(o);
        }
        jointSel.dataset.optionsKey = key;
      }
      const disJ = !has || !handAllowed || !digitJoints.length;
      if (jointSel.disabled !== disJ) jointSel.disabled = disJ;
      if (!digitJoints.some((j) => j.name === ea.activeJoint)) {
        ea.activeJoint = digitJoints[0]?.name || null;
      }
      if (ea.activeJoint && jointSel.value !== ea.activeJoint) jointSel.value = ea.activeJoint;
    }
    const activeJoint = ea.activeJoint;
    const jointLabel = $('authoring-joint-label');
    if (jointLabel) {
      const labelText = activeJoint ? `Local joint angles XYZ (deg) — ${activeJoint}` : 'Local joint angles (deg)';
      if (jointLabel.textContent !== labelText) jointLabel.textContent = labelText;
    }
    const jOff = has && activeJoint ? authoringJointAnglesFromReport(sel.report, activeJoint) : [0,0,0];
    setAuthoringInput('authoring-jx', Number(jOff[0]).toFixed(1));
    setAuthoringInput('authoring-jy', Number(jOff[1]).toFixed(1));
    setAuthoringInput('authoring-jz', Number(jOff[2]).toFixed(1));
    for (const id of ['authoring-jx','authoring-jy','authoring-jz','authoring-set-joint-btn','authoring-reset-joint-btn','authoring-seed-hand-btn','authoring-reset-hand-btn']) {
      const el = $(id);
      if (el && el.disabled !== (!has || !handAllowed)) el.disabled = !has || !handAllowed;
    }
    // Ownership / claims
    const clipClaims = authoringClipJointClaims();
    const claimsEl = $('authoring-claims');
    const ownerEl = $('authoring-joint-owner');
    if (claimsEl) {
      let claimsText = 'No equipped EquipmentContract item.';
      if (!has) claimsText = 'No equipped EquipmentContract item.';
      else {
        const hjs = sel.report?.hand_joints || [];
        const counts = { manual_override: 0, procedural_grip: 0, animation_pose: 0, rest: 0 };
        for (const h of hjs) counts[h.owner] = (counts[h.owner] || 0) + 1;
        const manualFromState = sel.inst.grip_mode === 'manual' ? Object.keys(sel.inst.grip_manual_pose?.joint_rotations_deg || {}).length : 0;
        const modeTxt = sel.inst.grip_mode === 'manual'
          ? `manual override (${manualFromState} claimed joint${manualFromState === 1 ? '' : 's'})`
          : `procedural start (${sel.report?.solver || 'no solver'} owns digits; ${sel.inst.finger_closure} closure)`;
        const claimsParts = [];
        if (hjs.length) {
          claimsParts.push(`Ownership: manual ${counts.manual_override} · procedural ${counts.procedural_grip} · animation/pose ${counts.animation_pose} · rest ${counts.rest}`);
        } else if (has) claimsParts.push('Ownership report pending evaluation/bind.');
        if (has) claimsParts.push(`Grip mode: ${modeTxt}`);
        if (sel.inst.preset_ref) claimsParts.push(`Base preset: ${sel.inst.preset_ref.preset_id} rev ${sel.inst.preset_ref.preset_revision} (character edits remain in this recipe)`);
        const warnings = (sel.report?.manual_constraints || []);
        if (warnings.length) claimsParts.push(`Constraint warnings (not clamped):\n  ${warnings.join('\n  ')}`);
        claimsText = claimsParts.join('\n');
      }
      if (claimsEl.textContent !== claimsText) claimsEl.textContent = claimsText;
    }
    if (ownerEl) {
      let ownerText = '';
      if (has && activeJoint) {
        const o = authoringHandJointOwner(sel, activeJoint, clipClaims);
        ownerText = `${activeJoint}: ${o.text}`;
      } else if (has && !handAllowed) ownerText = 'Forearm-strapped mode: left-hand clip animation remains active; switch attachment mode to hand_gripped for left-hand authoring.';
      if (ownerEl.textContent !== ownerText) ownerEl.textContent = ownerText;
    }
    // Diagnostics
    const diag = $('authoring-diagnostics');
    if (diag) {
      if (!has) diag.textContent = '';
      else {
        const r = sel.report;
        const lines = [];
        if (r) {
          lines.push(`Item frame: ${r.support_joint || '—'} (${r.anchor_kind}) · offset (${r.adjustment_offset_m.map(v => (v*1000).toFixed(1)).join(', ')}) mm · rot (${r.adjustment_rotation_deg.map(v => Number(v).toFixed(1)).join(', ')})° · scale ${Number(r.adjustment_scale).toFixed(2)}`);
          lines.push(`Handle frame: anchor (${r.grip_anchor_m.map(v => (v*1000).toFixed(1)).join(', ')}) mm · axis (${(r.grip_axes?.[1] || [0,1,0]).join(', ')}) · Ø${(r.handle_radius_m*2000).toFixed(1)} × ${(r.handle_length_m*1000).toFixed(0)} mm`);
          if (sel.contract.modes && Object.keys(sel.contract.modes).length) {
            const so = r.support_offset || { offset_m: [0,0,0], rotation_deg: [0,0,0] };
            lines.push(`Support anchor: ${r.support_joint} · offset (${so.offset_m.map(v => (v*1000).toFixed(1)).join(', ')}) mm · rot (${so.rotation_deg.map(v => Number(v).toFixed(1)).join(', ')})°`);
            if (r.handle_to_support_segment_m != null) {
              const dmm = r.handle_to_support_segment_m * 1000;
              lines.push(`Support distance: handle center ${dmm.toFixed(1)} mm from ${r.support_joint} segment${r.support_axis_angle_deg != null ? ` · handle/support axis ${r.support_axis_angle_deg.toFixed(1)}°` : ''}`);
              if (sel.contract.semantic === 'shield') lines.push(`Reachable support check: ${dmm <= 180 ? 'within <=180 mm forearm/hand anchor range' : 'outside <=180 mm anchor range'}`);
            }
            if (r.hand_to_handle_m != null) lines.push(`Hand-to-handle center: ${(r.hand_to_handle_m*1000).toFixed(1)} mm (${r.attachment_mode === 'hand_gripped' ? 'hand-gripped; follows hand joint' : 'forearm-strapped; arm-mounted'})`);
          }
          const gp = app.lastEval?.grip_pose;
          if (gp && gp.part_id === sel.id) {
            const fingers = gp.fingers || [];
            const contact = fingers.reduce((n, f) => n + f.contact_joints, 0);
            const pen = fingers.reduce((n, f) => n + f.penetrating_joints, 0) + (gp.thumb?.penetrating_joints || 0);
            const contactsAll = contact + (gp.thumb?.contact_joints || 0);
            const maxDist = Math.max(0, ...fingers.flatMap(f => f.joint_distances_m || []), ...(gp.thumb?.joint_distances_m || []));
            lines.push(`Grip contact: solver ${gp.solver} · ${gp.grip_mode || 'procedural'} · closure ${Number(gp.closure).toFixed(2)} · reachable ${gp.reachable ? 'yes' : 'NO'} · contacts ${contactsAll} · penetrating joints ${pen} · max joint-axis distance ${(maxDist*1000).toFixed(1)} mm`);
            if (gp.unresolved?.length) lines.push(`Grip unresolved: ${gp.unresolved.join('; ')}`);
            if (gp.manual_joints?.length) lines.push(`Manual claimed joints: ${gp.manual_joints.join(', ')}`);
          }
          if (r.manual_constraints?.length) lines.push(`Manual constraint warnings: ${r.manual_constraints.join('; ')}`);
        } else {
          lines.push('Awaiting evaluation report for selected equipment…');
        }
        const text = lines.join('\n');
        if (diag.textContent !== text) diag.textContent = text;
      }
    }
    // Preset selector / status
    const psel = $('equipment-preset-select');
    if (psel) {
      const presets = ea.presets || [];
      const key = presets.map((p) => `${p.preset_id}:${p.preset_revision}`).join('|');
      if (psel.dataset.optionsKey !== key) {
        const prev = psel.value;
        psel.innerHTML = '';
        if (!presets.length) {
          const o = document.createElement('option'); o.value = ''; o.textContent = 'No saved item presets'; psel.appendChild(o);
        } else {
          for (const p of presets) {
            const o = document.createElement('option');
            o.value = p.preset_id;
            o.textContent = `${p.name} · ${p.item.equipment_id} v${p.item.revision} · ${p.grip.mode} · rev ${p.preset_revision}`;
            psel.appendChild(o);
          }
        }
        psel.dataset.optionsKey = key;
        if (prev && presets.some((p) => p.preset_id === prev)) psel.value = prev;
      }
    }
    const pstatus = $('equipment-preset-status');
    if (pstatus) {
      const t = ea.presetWarnings?.length
        ? `Preset store warnings: ${ea.presetWarnings.join('; ')}${ea.presetStatus ? '\n' + ea.presetStatus : ''}`
        : (ea.presetStatus || '');
      if (t && pstatus.textContent !== t) pstatus.textContent = t;
    }
  }

  async function loadEquipmentPresets() {
    try {
      const res = await fetch('/api/equipment-presets');
      if (!res.ok) throw Error(`HTTP ${res.status}`);
      const data = await res.json();
      app.equipmentAuthoring.presets = data.presets || [];
      app.equipmentAuthoring.presetWarnings = data.warnings || [];
      refreshEquipmentAuthoringUi();
      return data;
    } catch (err) {
      app.equipmentAuthoring.presetStatus = `Preset store unavailable: ${err.message}`;
      refreshEquipmentAuthoringUi();
      return null;
    }
  }

  function authoringSetStatus(text, isError = false) {
    app.equipmentAuthoring.presetStatus = text;
    const el = $('equipment-preset-status');
    if (el) {
      if (el.textContent !== text) el.textContent = text;
      const status = isError ? 'error' : 'ok';
      if (el.dataset.status !== status) el.dataset.status = status;
    }
    if (isError) showToast(text, true);
    refreshEquipmentAuthoringUi();
  }
  function authoringSetAdjustment(mutator, coalesced = true) {
    const sel = authoringSelected();
    if (!sel) return false;
    const cur = clone(sel.inst.adjustment || { offset_m: [0,0,0], rotation_deg: [0,0,0], scale: 1 });
    const before = JSON.stringify(cur);
    if (!mutator(cur)) return false;
    if (JSON.stringify(cur) === before) return true;
    if (!Array.isArray(cur.offset_m) || cur.offset_m.length !== 3 || !cur.offset_m.every(v => Number.isFinite(v) && Math.abs(v) <= 0.1)) {
      authoringSetStatus('Item translation outside ±100 mm limit (not applied).', true);
      refreshEquipmentAuthoringUi();
      return false;
    }
    if (!Array.isArray(cur.rotation_deg) || cur.rotation_deg.length !== 3 || !cur.rotation_deg.every(v => Number.isFinite(v) && Math.abs(v) <= 180)) {
      authoringSetStatus('Item rotation outside ±180° limit (not applied).', true);
      refreshEquipmentAuthoringUi();
      return false;
    }
    setModularPart(sel.id, { adjustment: cur }, coalesced);
    syncAuthoringTransformFieldsOnly();
    return true;
  }
  function syncAuthoringTransformFieldsOnly() {
    const sel = authoringSelected();
    if (!sel) return;
    const adj = sel.inst.adjustment || { offset_m: [0,0,0], rotation_deg: [0,0,0], scale: 1 };
    setAuthoringInput('authoring-tx', (adj.offset_m[0] * 1000).toFixed(1));
    setAuthoringInput('authoring-ty', (adj.offset_m[1] * 1000).toFixed(1));
    setAuthoringInput('authoring-tz', (adj.offset_m[2] * 1000).toFixed(1));
    setAuthoringInput('authoring-rx', Number(adj.rotation_deg[0]).toFixed(1));
    setAuthoringInput('authoring-ry', Number(adj.rotation_deg[1]).toFixed(1));
    setAuthoringInput('authoring-rz', Number(adj.rotation_deg[2]).toFixed(1));
  }
  function authoringSetSupportOffset(mutator, coalesced = true) {
    const sel = authoringSelected();
    if (!sel || !sel.contract.modes) return false;
    const mode = sel.inst.attachment_mode || sel.contract.default_attachment_type;
    const cur = clone(sel.inst.attachment_params || { version: 1, mode_offsets: {} });
    cur.version = 1;
    cur.mode_offsets ||= {};
    const off = clone(cur.mode_offsets[mode] || { offset_m: [0,0,0], rotation_deg: [0,0,0] });
    const beforeOff = JSON.stringify(off);
    if (!mutator(off)) return false;
    if (JSON.stringify(off) === beforeOff) return true;
    if (!off.offset_m.every(v => Number.isFinite(v) && Math.abs(v) <= 0.2)) {
      authoringSetStatus('Support anchor offset outside ±200 mm limit (not applied).', true);
      refreshEquipmentAuthoringUi();
      return false;
    }
    if (!off.rotation_deg.every(v => Number.isFinite(v) && Math.abs(v) <= 180)) {
      authoringSetStatus('Support anchor rotation outside ±180° limit (not applied).', true);
      refreshEquipmentAuthoringUi();
      return false;
    }
    cur.mode_offsets[mode] = off;
    setModularPart(sel.id, { attachment_params: cur }, coalesced);
    return true;
  }
  function authoringSetManualJoint(joint, deg, opts = {}) {
    const sel = authoringSelected();
    if (!sel) return false;
    if (!Array.isArray(deg) || deg.length !== 3 || !deg.every(v => Number.isFinite(v) && Math.abs(v) <= 180)) {
      authoringSetStatus('Joint angles must be finite numbers within ±180° (not applied).', true);
      refreshEquipmentAuthoringUi();
      return false;
    }
    const hand = sel.contract.finger_pose?.hand || sel.contract.hand_compatibility?.[0];
    if (!hand) { authoringSetStatus('Selected equipment has no articulated hand contract.', true); return false; }
    const cur = clone(sel.inst.grip_manual_pose || { version: 1, joint_rotations_deg: {} });
    cur.version = 1;
    cur.joint_rotations_deg ||= {};
    const clean = deg.map(v => Math.round(v * 100) / 100);
    const beforeJoint = JSON.stringify(cur.joint_rotations_deg[joint] || null);
    if (sel.inst.grip_mode === 'manual' && beforeJoint === JSON.stringify(clean)) { refreshEquipmentAuthoringUi(); return true; }
    cur.joint_rotations_deg[joint] = clean;
    setModularPart(sel.id, { grip_mode: 'manual', grip_manual_pose: cur }, opts.coalesced !== false);
    scheduleDeferredUi();
    return true;
  }
  function authoringResetHandJoint(joint) {
    const sel = authoringSelected();
    if (!sel) return;
    const cur = clone(sel.inst.grip_manual_pose || { version: 1, joint_rotations_deg: {} });
    cur.version = 1;
    cur.joint_rotations_deg ||= {};
    delete cur.joint_rotations_deg[joint];
    const mode = Object.keys(cur.joint_rotations_deg).length ? 'manual' : 'procedural';
    setModularPart(sel.id, { grip_mode: mode, grip_manual_pose: cur }, false);
    authoringSetStatus(`Reset ${joint} to ${mode === 'manual' ? 'procedural/rest baseline for unclaimed joints' : 'procedural/rest'}.`);
  }
  function authoringResetHand() {
    const sel = authoringSelected();
    if (!sel) return;
    setModularPart(sel.id, { grip_mode: 'procedural', grip_manual_pose: { version: 1, joint_rotations_deg: {} } }, false);
    authoringSetStatus('Hand reset to procedural grip/rest and animation ownership.');
  }
  function authoringSeedManualFromResolved() {
    const sel = authoringSelected();
    if (!sel) return;
    const hand = sel.contract.finger_pose?.hand || sel.contract.hand_compatibility?.[0];
    const hjs = sel.report?.hand_joints || [];
    if (!hand || !hjs.length) {
      authoringSetStatus('Capture resolved hand requires an evaluation/bind report for the selected hand.', true);
      return;
    }
    const map = {};
    for (const h of hjs) {
      const e = h.rotation_xyzw ? eulerDegFromQuat(h.rotation_xyzw) : [0,0,0];
      if (!Array.isArray(e) || !e.every(Number.isFinite) || e.some(v => Math.abs(v) > 180)) {
        authoringSetStatus(`Cannot capture ${h.name}: local rotation exceeds ±180°.`, true);
        return;
      }
      map[h.name] = e;
    }
    setModularPart(sel.id, { grip_mode: 'manual', grip_manual_pose: { version: 1, joint_rotations_deg: map } }, false);
    scheduleDeferredUi();
    authoringSetStatus(`Captured ${Object.keys(map).length} resolved joints as manual overrides (manual owns them across clips).`);
  }
  function authoringResetItemDefaults() {
    const sel = authoringSelected();
    if (!sel) return;
    const contract = sel.contract;
    setModularPart(sel.id, {
      attachment_mode: contract.default_attachment_type,
      adjustment: { offset_m: [0,0,0], rotation_deg: [0,0,0], scale: 1 },
      attachment_params: { version: 1, mode_offsets: {} },
      grip_parameters: { version: 1, thumb_opposition: 1, handle_seat_offset_m: [0,0,0] },
      finger_closure: 1,
      grip_mode: 'procedural',
      grip_manual_pose: { version: 1, joint_rotations_deg: {} },
      preset_ref: null,
    }, false);
    scheduleDeferredUi();
    authoringSetStatus(`Reset ${sel.id} to contract defaults (procedural grip; user adjustment/support/manual overrides cleared).`);
  }
  function authoringResetPlacement() {
    const sel = authoringSelected();
    if (!sel) return;
    setModularPart(sel.id, { adjustment: { offset_m: [0,0,0], rotation_deg: [0,0,0], scale: 1 } }, false);
    scheduleDeferredUi();
    authoringSetStatus('Item local transform reset (support anchor, grip parameters and hand pose retained).');
  }
  function authoringSlug(s) {
    const t = String(s || '').toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 48);
    return t || 'preset';
  }
  function buildAuthoringPresetFromState(sel, name) {
    const contract = sel.contract;
    const hand = contract.finger_pose?.hand || contract.hand_compatibility?.[0] || null;
    const editableNames = equipmentEditableJoints(hand).map((j) => j.name);
    const inst = sel.inst;
    const mode = inst.attachment_mode || contract.default_attachment_type;
    const manual = inst.grip_mode === 'manual'
      ? clone(inst.grip_manual_pose || { version: 1, joint_rotations_deg: {} })
      : { version: 1, joint_rotations_deg: {} };
    manual.version = 1;
    manual.joint_rotations_deg ||= {};
    const adj = clone(inst.adjustment || { offset_m: [0,0,0], rotation_deg: [0,0,0], scale: 1 });
    const pid = `${sel.id}_${authoringSlug(name)}`.slice(0, 96);
    return {
      schema_version: 1,
      preset_id: pid,
      preset_revision: 1,
      name: String(name).trim().slice(0, 120),
      description: `Shared item preset for ${sel.asset.display_name || sel.id} (${sel.id} v${sel.asset.revision}); character tints/visibility and later edits stay in the recipe.`,
      item: {
        equipment_id: sel.id,
        revision: sel.asset.revision,
        contract_version: contract.contract_version,
        semantic: contract.semantic,
      },
      compatibility: {
        rig_id: app.rig.rig_id,
        attachment_mode: mode,
        attachment_types: contract.attachment_types.slice(),
        hand,
        hand_compatibility: (contract.hand_compatibility || []).slice(),
        required_joints: editableNames,
        notes: 'LAS Humanoid v1 named joints; local transform / support offsets / hand angles are rig-local and transfer across compatible proportions.',
      },
      attachment: {
        adjustment: adj,
        attachment_params: clone(inst.attachment_params || { version: 1, mode_offsets: {} }),
        grip_parameters: clone(inst.grip_parameters || { version: 1, thumb_opposition: 1, handle_seat_offset_m: [0,0,0] }),
        finger_closure: Number(inst.finger_closure ?? 1),
      },
      grip: {
        mode: inst.grip_mode === 'manual' ? 'manual' : 'procedural',
        manual_pose: manual,
        constraints: {
          offset_limit_m: 0.10,
          rotation_limit_deg: 180.0,
          support_offset_limit_m: 0.20,
          finger_closure_range: [0, 1],
          hand,
          allowed_joints: editableNames,
          policy: 'authored joints win over procedural and animation claims; anatomical limit warnings are reported and values are never silently clamped; manual overrides require grip_mode manual',
        },
      },
      source: 'character_studio_ui',
    };
  }
  async function saveAuthoringPresetFromUi() {
    const sel = authoringSelected();
    if (!sel) { authoringSetStatus('Select equipped equipment before saving a preset.', true); return; }
    const name = ($('equipment-preset-name')?.value || '').trim();
    if (!name) { authoringSetStatus('Enter a preset name before saving.', true); return; }
    const preset = buildAuthoringPresetFromState(sel, name);
    try {
      const res = await fetch('/api/equipment-presets', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(preset) });
      const data = await res.json().catch(() => ({}));
      if (!res.ok) throw Error(data?.error?.message || `HTTP ${res.status}`);
      await loadEquipmentPresets();
      const psel = $('equipment-preset-select');
      if (psel) psel.value = data.preset.preset_id;
      authoringSetStatus(`Saved shared item preset ${data.preset.preset_id} rev ${data.preset.preset_revision} (${data.preset.item.equipment_id} v${data.preset.item.revision}). Character overrides remain in this recipe.`);
    } catch (err) {
      authoringSetStatus(`Preset save rejected: ${err.message}`, true);
    }
  }
  async function applyAuthoringPresetFromUi() {
    const sel = authoringSelected();
    const psel = $('equipment-preset-select');
    const presetId = psel?.value || '';
    if (!presetId) { authoringSetStatus('Choose a stored item preset to apply.', true); return; }
    if (!sel) { authoringSetStatus('Select compatible equipped equipment before applying a preset.', true); return; }
    try {
      const res = await fetch('/api/equipment-presets/apply', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ preset_id: presetId, equipment_id: sel.id, current_part: app.state.parts[sel.id] || null }),
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok) throw Error(data?.error?.message || `HTTP ${res.status}`);
      pushUndo();
      app.state.parts[sel.id] = clone(data.merged_part);
      markEdited();
      syncPartsUiFromState();
      syncPartVisibility();
      applyBodyMaskFromState();
      updatePartsDiagnostics(app.lastEval);
      updateUndoButtons();
      requestEvaluation();
      scheduleDeferredUi();
      authoringSetStatus(`Applied ${data.preset_id} rev ${data.preset_revision} to ${data.equipment_id}; shared preset unchanged, character-specific edits now stay in the recipe.`);
    } catch (err) {
      authoringSetStatus(`Preset apply rejected: ${err.message}`, true);
    }
  }
  async function deleteAuthoringPresetFromUi() {
    const psel = $('equipment-preset-select');
    const presetId = psel?.value || '';
    if (!presetId) { authoringSetStatus('No stored preset selected.', true); return; }
    try {
      const res = await fetch('/api/equipment-presets/delete', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ preset_id: presetId }) });
      const data = await res.json().catch(() => ({}));
      if (!res.ok) throw Error(data?.error?.message || `HTTP ${res.status}`);
      await loadEquipmentPresets();
      authoringSetStatus(`Deleted stored item preset ${presetId}.`);
    } catch (err) {
      authoringSetStatus(`Preset delete failed: ${err.message}`, true);
    }
  }

  // ---- authoring frame math / gizmo / overlays ----
  function authoringMat4Cols(cols) {
    if (!cols || cols.length !== 16) return null;
    return cols.slice();
  }
  function authoringMat4Mul(a, b) {
    if (!a || !b) return null;
    const out = new Array(16).fill(0);
    for (let c = 0; c < 4; c++) {
      for (let r = 0; r < 4; r++) {
        let v = 0;
        for (let k = 0; k < 4; k++) v += a[k * 4 + r] * b[c * 4 + k];
        out[c * 4 + r] = v;
      }
    }
    return out;
  }
  function authoringMat4FromJoint(j) {
    if (!j) return null;
    const ax = j.axes || [[1,0,0],[0,1,0],[0,0,1]];
    const h = j.posed_head || [0,0,0];
    return [
      ax[0][0], ax[0][1], ax[0][2], 0,
      ax[1][0], ax[1][1], ax[1][2], 0,
      ax[2][0], ax[2][1], ax[2][2], 0,
      h[0], h[1], h[2], 1,
    ];
  }
  function authoringQuatRotateVec(q, v) {
    const [x,y,z,w] = q;
    const [vx,vy,vz] = v;
    const ix = w*vx + y*vz - z*vy;
    const iy = w*vy + z*vx - x*vz;
    const iz = w*vz + x*vy - y*vx;
    const iw = -x*vx - y*vy - z*vz;
    return [
      ix*w + iw*-x + iy*-z - iz*-y,
      iy*w + iw*-y + iz*-x - ix*-z,
      iz*w + iw*-z + ix*-y - iy*-x,
    ];
  }
  function authoringQuatAxisAngle(axis, deg) {
    const r = deg * Math.PI / 180;
    const s = Math.sin(r / 2);
    return [axis[0] * s, axis[1] * s, axis[2] * s, Math.cos(r / 2)];
  }
  function authoringFrameForSelected() {
    const sel = authoringSelected();
    if (!sel) return null;
    const report = sel.report;
    if (!report) return null;
    const playing = !!app.animation?.playing;
    let itemWorld = null;
    if (!playing && report.item_world_matrix_cols) itemWorld = authoringMat4Cols(report.item_world_matrix_cols);
    if (report.item_local_matrix_cols && app.lastRig?.joints) {
      const j = app.lastRig.joints.find((q) => q.name === report.support_joint);
      if (j && (playing || !itemWorld)) {
        itemWorld = authoringMat4Mul(authoringMat4FromJoint(j), authoringMat4Cols(report.item_local_matrix_cols));
      }
    }
    if (!itemWorld && report.item_world_matrix_cols) itemWorld = authoringMat4Cols(report.item_world_matrix_cols);
    if (!itemWorld) return null;
    const contract = sel.contract;
    const handleLocal = [
      contract.grip_axes[0][0], contract.grip_axes[0][1], contract.grip_axes[0][2], 0,
      contract.grip_axes[1][0], contract.grip_axes[1][1], contract.grip_axes[1][2], 0,
      contract.grip_axes[2][0], contract.grip_axes[2][1], contract.grip_axes[2][2], 0,
      contract.grip_anchor_m[0], contract.grip_anchor_m[1], contract.grip_anchor_m[2], 1,
    ];
    const handleWorld = authoringMat4Mul(itemWorld, handleLocal);
    let handWorld = null, supportWorld = null;
    if (report.hand && app.lastRig?.joints) {
      const hj = app.lastRig.joints.find((q) => q.name === report.hand);
      if (hj) handWorld = authoringMat4FromJoint(hj);
    }
    if (report.support_joint && app.lastRig?.joints) {
      const sj = app.lastRig.joints.find((q) => q.name === report.support_joint);
      if (sj) supportWorld = authoringMat4FromJoint(sj);
    }
    return { sel, report, itemWorld, handleWorld, handWorld, supportWorld };
  }
  function authoringCanonVec(v) { return [-v[0], v[2], v[1]]; }
  function authoringCanonToViewerMat(m) {
    if (!m) return null;
    const out = new Array(16).fill(0);
    for (let c = 0; c < 3; c++) {
      const v = authoringCanonVec([m[c * 4], m[c * 4 + 1], m[c * 4 + 2]]);
      out[c * 4] = v[0]; out[c * 4 + 1] = v[1]; out[c * 4 + 2] = v[2]; out[c * 4 + 3] = 0;
    }
    const o = authoringCanonVec([m[12], m[13], m[14]]);
    out[12] = o[0]; out[13] = o[1]; out[14] = o[2]; out[15] = 1;
    return out;
  }
  function authoringEnsureSceneObjects(viewer) {
    const ea = app.equipmentAuthoring;
    if (!viewer || !viewer.scene || typeof THREE === 'undefined') return;
    if (ea.gizmoGroup) return;
    const colors = [0xff5c53, 0x65e884, 0x5b9dff];
    const axes = [new THREE.Vector3(1,0,0), new THREE.Vector3(0,1,0), new THREE.Vector3(0,0,1)];
    const group = new THREE.Group();
    group.name = 'equipment_authoring_gizmo';
    group.matrixAutoUpdate = false;
    group.renderOrder = 24;
    const arrows = [], rings = [];
    for (let i = 0; i < 3; i++) {
      const arrow = new THREE.ArrowHelper(axes[i], new THREE.Vector3(), 1, colors[i], 0.22, 0.12);
      arrow.line.material.depthTest = false; arrow.line.material.transparent = true; arrow.line.material.opacity = 0.95; arrow.line.material.depthWrite = false; arrow.line.renderOrder = 25;
      arrow.cone.material.depthTest = false; arrow.cone.material.transparent = true; arrow.cone.material.opacity = 0.95; arrow.cone.material.depthWrite = false; arrow.cone.renderOrder = 25;
      group.add(arrow); arrows.push(arrow);
      const ring = new THREE.Mesh(
        new THREE.TorusGeometry(0.72, 0.028, 8, 40),
        new THREE.MeshBasicMaterial({ color: colors[i], depthTest: false, transparent: true, opacity: 0.9, depthWrite: false })
      );
      if (i === 0) ring.rotation.y = Math.PI / 2;
      else if (i === 1) ring.rotation.x = Math.PI / 2;
      ring.renderOrder = 25;
      group.add(ring); rings.push(ring);
    }
    group.visible = false;
    viewer.scene.add(group);
    // Overlay group: palm axes, handle axes/segment, support axes, contact markers.
    const overlay = new THREE.Group();
    overlay.name = 'equipment_authoring_overlay';
    overlay.visible = false;
    const mkLines = () => {
      const g = new THREE.BufferGeometry();
      const pos = new Float32Array(3 * 2 * 3);
      const col = new Float32Array(3 * 2 * 3);
      g.setAttribute('position', new THREE.BufferAttribute(pos, 3));
      g.setAttribute('color', new THREE.BufferAttribute(col, 3));
      const m = new THREE.LineBasicMaterial({ vertexColors: true, depthTest: false, transparent: true, opacity: 0.95 });
      const l = new THREE.LineSegments(g, m); l.renderOrder = 26; return l;
    };
    const palmLines = mkLines(), handleLines = mkLines(), supportLines = mkLines();
    const handleSegGeo = new THREE.BufferGeometry(); handleSegGeo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(6), 3));
    const handleSeg = new THREE.LineSegments(handleSegGeo, new THREE.LineBasicMaterial({ color: 0xffe27a, depthTest: false, transparent: true, opacity: 0.95 }));
    handleSeg.renderOrder = 27;
    const markerGeo = new THREE.BufferGeometry(); markerGeo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(4 * 3), 3));
    markerGeo.setAttribute('color', new THREE.BufferAttribute(new Float32Array(4 * 3), 3));
    const markers = new THREE.Points(markerGeo, new THREE.PointsMaterial({ size: 8, sizeAttenuation: false, vertexColors: true, depthTest: false, transparent: true }));
    markers.renderOrder = 28;
    overlay.add(palmLines, handleLines, supportLines, handleSeg, markers);
    viewer.scene.add(overlay);
    const labelsHost = $('authoring-gizmo-labels');
    const labels = {};
    if (labelsHost) {
      labelsHost.innerHTML = '';
      for (const [ax, cls] of [['X','x'],['Y','y'],['Z','z']]) {
        const el = document.createElement('span');
        el.className = `gizmo-axis-label ${cls}`;
        el.textContent = ax;
        el.hidden = true;
        labelsHost.appendChild(el);
        labels[ax] = el;
      }
    }
    ea.gizmoGroup = group; ea.gizmoArrows = arrows; ea.gizmoRings = rings; ea.gizmoLabels = labels;
    ea.overlayGroup = overlay; ea.overlayLines = { palm: palmLines, handle: handleLines, support: supportLines, handleSeg, markers };
  }
  function authoringSetLineAxes(lineObj, origin, axes, length, alpha = 1) {
    const pos = lineObj.geometry.attributes.position.array;
    const col = lineObj.geometry.attributes.color.array;
    const cols = [[1,0.25,0.2],[0.25,1,0.35],[0.25,0.45,1]];
    const o = authoringCanonVec(origin);
    for (let i = 0; i < 3; i++) {
      const d = authoringCanonVec(axes[i]);
      pos[i * 6] = o[0]; pos[i * 6 + 1] = o[1]; pos[i * 6 + 2] = o[2];
      pos[i * 6 + 3] = o[0] + d[0] * length; pos[i * 6 + 4] = o[1] + d[1] * length; pos[i * 6 + 5] = o[2] + d[2] * length;
      const c = cols[i];
      col[i * 6] = c[0]*alpha; col[i * 6 + 1] = c[1]*alpha; col[i * 6 + 2] = c[2]*alpha;
      col[i * 6 + 3] = c[0]*alpha; col[i * 6 + 4] = c[1]*alpha; col[i * 6 + 5] = c[2]*alpha;
    }
    lineObj.geometry.attributes.position.needsUpdate = true;
    lineObj.geometry.attributes.color.needsUpdate = true;
  }
  function authoringUpdateSceneUi(camera, viewer) {
    const ea = app.equipmentAuthoring;
    if (!viewer || !viewer.scene || typeof THREE === 'undefined') return;
    authoringEnsureSceneObjects(viewer);
    if (!ea.gizmoGroup) return;
    const f = authoringFrameForSelected();
    const overlayOn = !!ea.overlay;
    if (ea.overlayGroup) ea.overlayGroup.visible = !!(overlayOn && f);
    if (!f) {
      ea.gizmoGroup.visible = false;
      ea.gizmoScreen = null;
      if (ea.gizmoLabels) for (const el of Object.values(ea.gizmoLabels)) el.hidden = true;
      return;
    }
    const { itemWorld, handleWorld, handWorld, supportWorld, report, sel } = f;
    const viewingMat = authoringCanonToViewerMat(itemWorld);
    const len = clamp((viewer.cam?.orthoHeight || 1.8) * 0.16, 0.08, 0.45);
    for (let c = 0; c < 3; c++) {
      viewingMat[c * 4] *= len; viewingMat[c * 4 + 1] *= len; viewingMat[c * 4 + 2] *= len;
    }
    ea.gizmoGroup.matrix.fromArray(viewingMat);
    ea.gizmoGroup.matrixWorldNeedsUpdate = true;
    ea.gizmoGroup.visible = true;
    const translateMode = ea.gizmoMode !== 'rotate';
    for (const a of ea.gizmoArrows) a.visible = translateMode;
    for (const r of ea.gizmoRings) r.visible = !translateMode;
    // Screen projection for hit-testing and DOM labels.
    const rect = viewer.canvas.getBoundingClientRect();
    const originCanon = [itemWorld[12], itemWorld[13], itemWorld[14]];
    const originV = new THREE.Vector3(...authoringCanonVec(originCanon));
    const proj = (v) => { const p = v.clone().project(camera); return [(p.x * 0.5 + 0.5) * rect.width, (-p.y * 0.5 + 0.5) * rect.height, p.z]; };
    const oPx = proj(originV);
    const axisEndV = [], axisEndPx = [];
    for (let i = 0; i < 3; i++) {
      const dirCanon = [itemWorld[i * 4], itemWorld[i * 4 + 1], itemWorld[i * 4 + 2]];
      const dl = Math.hypot(...dirCanon) || 1;
      const n = authoringCanonVec([dirCanon[0]/dl, dirCanon[1]/dl, dirCanon[2]/dl]);
      const ev = originV.clone().add(new THREE.Vector3(n[0]*len, n[1]*len, n[2]*len));
      axisEndV.push(ev); axisEndPx.push(proj(ev));
      const lab = ea.gizmoLabels?.[['X','Y','Z'][i]];
      if (lab) {
        const ep = axisEndPx[i];
        const visible = ep[2] > -1 && ep[2] < 1 && ep[0] > -40 && ep[0] < rect.width + 40 && ep[1] > -40 && ep[1] < rect.height + 40;
        lab.hidden = !visible;
        if (visible) {
          const tr = `translate(${ep[0].toFixed(1)}px, ${ep[1].toFixed(1)}px) translate(-50%, -50%)`;
          if (lab.style.transform !== tr) lab.style.transform = tr;
        }
      }
    }
    const ringPts = [];
    for (let i = 0; i < 3; i++) {
      const b1 = (i + 1) % 3, b2 = (i + 2) % 3;
      const d1 = [itemWorld[b1*4], itemWorld[b1*4+1], itemWorld[b1*4+2]];
      const d2 = [itemWorld[b2*4], itemWorld[b2*4+1], itemWorld[b2*4+2]];
      const l1 = Math.hypot(...d1) || 1, l2 = Math.hypot(...d2) || 1;
      const v1 = authoringCanonVec([d1[0]/l1, d1[1]/l1, d1[2]/l1]);
      const v2 = authoringCanonVec([d2[0]/l2, d2[1]/l2, d2[2]/l2]);
      const pts = [];
      for (let k = 0; k < 32; k++) {
        const a = k / 32 * Math.PI * 2;
        const p = originV.clone().add(new THREE.Vector3(
          (v1[0]*Math.cos(a) + v2[0]*Math.sin(a)) * len * 0.72,
          (v1[1]*Math.cos(a) + v2[1]*Math.sin(a)) * len * 0.72,
          (v1[2]*Math.cos(a) + v2[2]*Math.sin(a)) * len * 0.72
        ));
        const pr = proj(p);
        pts.push([pr[0], pr[1]]);
      }
      ringPts.push(pts);
    }
    ea.gizmoScreen = {
      visible: true, rect: [rect.left, rect.top, rect.width, rect.height],
      origin: [oPx[0], oPx[1]], ends: axisEndPx.map(e => [e[0], e[1]]),
      rings: ringPts, len, viewerLength: len,
    };
    // Overlay drawing
    if (overlayOn && ea.overlayGroup) {
      const o = ea.overlayLines;
      const axesOf = (m) => [0,1,2].map(c => {
        const v = [m[c*4], m[c*4+1], m[c*4+2]];
        const l = Math.hypot(...v) || 1;
        return [v[0]/l, v[1]/l, v[2]/l];
      });
      const originOf = (m) => [m[12],m[13],m[14]];
      if (supportWorld) authoringSetLineAxes(o.support, originOf(supportWorld), axesOf(supportWorld), 0.10, 0.75);
      if (handWorld) authoringSetLineAxes(o.palm, originOf(handWorld), axesOf(handWorld), 0.10, 0.85);
      authoringSetLineAxes(o.handle, originOf(handleWorld), axesOf(handleWorld), 0.09, 1.0);
      const hc = [handleWorld[12], handleWorld[13], handleWorld[14]];
      const hax = axesOf(handleWorld)[1];
      const half = sel.contract.handle_length_m * 0.5;
      const hp0 = authoringCanonVec([hc[0]-hax[0]*half, hc[1]-hax[1]*half, hc[2]-hax[2]*half]);
      const hp1 = authoringCanonVec([hc[0]+hax[0]*half, hc[1]+hax[1]*half, hc[2]+hax[2]*half]);
      const segPos = o.handleSeg.geometry.attributes.position.array;
      segPos.set([...hp0, ...hp1]);
      o.handleSeg.geometry.attributes.position.needsUpdate = true;
      const mk = o.markers.geometry.attributes.position.array;
      const mcol = o.markers.geometry.attributes.color.array;
      const pts = [hc, handWorld ? originOf(handWorld) : hc, supportWorld ? originOf(supportWorld) : hc, hp1];
      const cols = [[1,0.9,0.35],[0.3,1,0.5],[0.3,0.65,1],[1,0.4,0.35]];
      for (let i = 0; i < 4; i++) {
        const p = authoringCanonVec(pts[i]);
        mk.set(p, i * 3);
        mcol.set(cols[i], i * 3);
      }
      o.markers.geometry.attributes.position.needsUpdate = true;
      o.markers.geometry.attributes.color.needsUpdate = true;
    }
  }
  function authoringGizmoHit(mx, my) {
    const gs = app.equipmentAuthoring.gizmoScreen;
    if (!gs?.visible || !gs.origin) return null;
    const mode = app.equipmentAuthoring.gizmoMode === 'rotate' ? 'rotate' : 'translate';
    const segDist = (px, py, a, b) => {
      const vx = b[0]-a[0], vy = b[1]-a[1];
      const l2 = vx*vx + vy*vy;
      let t = l2 > 1e-9 ? ((px-a[0])*vx + (py-a[1])*vy) / l2 : 0;
      t = Math.max(0, Math.min(1, t));
      return Math.hypot(px - (a[0]+vx*t), py - (a[1]+vy*t));
    };
    let best = null;
    for (let i = 0; i < 3; i++) {
      if (mode === 'translate') {
        const d = segDist(mx, my, gs.origin, gs.ends[i]);
        if (d < 16 && (!best || d < best.dist)) best = { axis: i, mode, dist: d };
      } else {
        const pts = gs.rings[i];
        let dmin = Infinity;
        for (let k = 0; k < pts.length; k++) {
          const d = segDist(mx, my, pts[k], pts[(k + 1) % pts.length]);
          if (d < dmin) dmin = d;
        }
        if (dmin < 14 && (!best || dmin < best.dist)) best = { axis: i, mode, dist: dmin };
      }
    }
    return best;
  }
  function equipmentAuthoringPointerDown(e) {
    const ea = app.equipmentAuthoring;
    if (e.button !== 0 || !ea.gizmoScreen?.visible) return false;
    const canvas = app.viewer?.canvas;
    if (!canvas) return false;
    const rect = canvas.getBoundingClientRect();
    const mx = e.clientX - rect.left, my = e.clientY - rect.top;
    const hit = authoringGizmoHit(mx, my);
    if (!hit) return false;
    const sel = authoringSelected();
    if (!sel) return false;
    const inst = sel.inst;
    const adj = inst.adjustment || { offset_m: [0,0,0], rotation_deg: [0,0,0], scale: 1 };
    const gs = ea.gizmoScreen;
    const center = gs.origin;
    ea.drag = {
      axis: hit.axis, mode: hit.mode, id: sel.id,
      lastX: e.clientX, lastY: e.clientY,
      startOffset: adj.offset_m.slice(),
      startQuat: quatFromEulerDeg(adj.rotation_deg[0], adj.rotation_deg[1], adj.rotation_deg[2]),
      startAngle: Math.atan2(my - center[1], mx - center[0]),
      startRot: adj.rotation_deg.slice(),
      pointerId: e.pointerId,
    };
    try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
    e.preventDefault();
    return true;
  }
  function equipmentAuthoringPointerMove(e) {
    const ea = app.equipmentAuthoring;
    const drag = ea.drag;
    if (!drag) return false;
    if (e.pointerId != null && drag.pointerId != null && e.pointerId !== drag.pointerId) return true;
    const canvas = app.viewer?.canvas;
    const rect = canvas.getBoundingClientRect();
    const mx = e.clientX - rect.left, my = e.clientY - rect.top;
    const gs = ea.gizmoScreen;
    if (!gs) return true;
    if (drag.mode === 'translate') {
      const i = drag.axis;
      const o = gs.origin, ep = gs.ends[i];
      const vx = ep[0]-o[0], vy = ep[1]-o[1];
      const plen = Math.hypot(vx, vy);
      if (plen < 1e-3) return true;
      const ux = vx/plen, uy = vy/plen;
      const dx = e.clientX - drag.lastX, dy = e.clientY - drag.lastY;
      const dpx = dx*ux + dy*uy;
      const worldPerPx = gs.len / plen;
      const worldDelta = dpx * worldPerPx;
      const localAxis = [[1,0,0],[0,1,0],[0,0,1]][i];
      const modelAxis = authoringQuatRotateVec(drag.startQuat, localAxis);
      const next = drag.startOffset.slice();
      // Incremental approach preserves handle under rotation.
      const cur = authoringSelected()?.inst.adjustment?.offset_m || next;
      const target = [cur[0] + modelAxis[0]*worldDelta, cur[1] + modelAxis[1]*worldDelta, cur[2] + modelAxis[2]*worldDelta];
      const clamped = target.map(v => Math.max(-0.1, Math.min(0.1, v)));
      if (clamped.every((v, k) => Math.abs(v - target[k]) < 1e-9)) {
        authoringSetAdjustment((a) => { a.offset_m = clamped; return true; }, true);
      }
      drag.lastX = e.clientX; drag.lastY = e.clientY;
    } else {
      const center = gs.origin;
      let angle = Math.atan2(my - center[1], mx - center[0]);
      let delta = angle - drag.startAngle;
      while (delta > Math.PI) delta -= Math.PI * 2;
      while (delta < -Math.PI) delta += Math.PI * 2;
      const deg = delta * 180 / Math.PI;
      const axis = [[1,0,0],[0,1,0],[0,0,1]][drag.axis];
      const qd = authoringQuatAxisAngle(axis, deg);
      const q = quatMulXYZW(drag.startQuat, qd);
      const e = eulerDegFromQuat(q);
      const rounded = e.map(v => Math.round(v * 10) / 10);
      authoringSetAdjustment((a) => { a.rotation_deg = rounded; return true; }, true);
    }
    return true;
  }
  function equipmentAuthoringPointerUp(e) {
    const ea = app.equipmentAuthoring;
    if (!ea.drag) return false;
    const canvas = app.viewer?.canvas;
    try { if (canvas && ea.drag.pointerId != null) canvas.releasePointerCapture(ea.drag.pointerId); } catch (_) {}
    ea.drag = null;
    app.lastEditKey = null;
    scheduleDeferredUi();
    return true;
  }
  function authoringCanvasClickSelect(e) {
    if (e.button !== 0 || app.equipmentAuthoring.drag) return;
    const viewer = app.viewer;
    if (!viewer || typeof THREE === 'undefined') return;
    const rect = viewer.canvas.getBoundingClientRect();
    const mx = ((e.clientX - rect.left) / Math.max(1, rect.width)) * 2 - 1;
    const my = -((e.clientY - rect.top) / Math.max(1, rect.height)) * 2 + 1;
    const camera = viewer.cam.ortho ? viewer.ortho : viewer.persp;
    camera.updateMatrixWorld();
    const ray = new THREE.Raycaster();
    ray.setFromCamera(new THREE.Vector2(mx, my), camera);
    const meshes = [];
    for (const [id, mp] of viewer.modularParts || []) {
      if (!mp.mesh.visible) continue;
      const asset = app.partAssets.get(id);
      if (!asset?.attachment?.equipment) continue;
      if (!mp.geometry.boundingSphere) mp.geometry.computeBoundingSphere();
      meshes.push(mp.mesh);
    }
    const hits = ray.intersectObjects(meshes, false);
    if (!hits.length) return;
    const id = hits[0].object.userData.characterPart;
    if (!id || id === app.equipmentAuthoring.selectedId) return;
    app.equipmentAuthoring.selectedId = id;
    app.equipmentAuthoring.activeJoint = null;
    refreshEquipmentAuthoringUi();
  }

  function setupEquipmentAuthoringUi() {
    if (!$('equipment-authoring-section')) return;
    const ea = app.equipmentAuthoring;
    const num = (id) => $(id);
    const bindNum = (id, handler, blurClear = true) => {
      const el = num(id);
      if (!el) return;
      el.addEventListener('change', () => {
        const v = Number(el.value);
        if (!Number.isFinite(v)) { authoringSetStatus(`${id}: value must be finite (not applied).`, true); refreshEquipmentAuthoringUi(); return; }
        handler(v);
      });
      el.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); el.blur(); } });
      if (blurClear) el.addEventListener('blur', () => { app.lastEditKey = null; });
    };
    $('authoring-item-select')?.addEventListener('change', (e) => {
      ea.selectedId = e.target.value || null;
      ea.activeJoint = null;
      refreshEquipmentAuthoringUi();
    });
    $('authoring-gizmo-mode')?.addEventListener('change', (e) => { ea.gizmoMode = e.target.value === 'rotate' ? 'rotate' : 'translate'; });
    $('authoring-overlay')?.addEventListener('change', (e) => { ea.overlay = !!e.target.checked; });
    for (const [id, axis] of [['authoring-tx',0],['authoring-ty',1],['authoring-tz',2]]) {
      bindNum(id, (v) => {
        if (Math.abs(v) > 100) { authoringSetStatus('Item translation outside ±100 mm limit (not applied).', true); refreshEquipmentAuthoringUi(); return; }
        authoringSetAdjustment((a) => { a.offset_m[axis] = v / 1000; return true; }, true);
      });
    }
    for (const [id, axis] of [['authoring-rx',0],['authoring-ry',1],['authoring-rz',2]]) {
      bindNum(id, (v) => {
        if (Math.abs(v) > 180) { authoringSetStatus('Item rotation outside ±180° limit (not applied).', true); refreshEquipmentAuthoringUi(); return; }
        authoringSetAdjustment((a) => { a.rotation_deg[axis] = v; return true; }, true);
      });
    }
    $('authoring-reset-placement-btn')?.addEventListener('click', authoringResetPlacement);
    $('authoring-reset-item-btn')?.addEventListener('click', authoringResetItemDefaults);
    $('authoring-mode-select')?.addEventListener('change', (e) => {
      const sel = authoringSelected();
      if (!sel) return;
      const mode = e.target.value;
      if (!sel.contract.attachment_types.includes(mode)) return;
      setModularPart(sel.id, { attachment_mode: mode }, false);
      ea.activeJoint = null;
      scheduleDeferredUi();
      authoringSetStatus(`Attachment mode set to ${mode} (${mode === 'forearm_strapped' ? 'arm-mounted LeftForeArm support anchor; procedural hand grip inactive unless switched to hand_gripped; manual wrist/finger claims still apply' : 'LeftHand grip anchor; left-hand procedural grip active'}).`);
    });
    for (const [id, axis] of [['authoring-sx',0],['authoring-sy',1],['authoring-sz',2]]) {
      bindNum(id, (v) => {
        if (Math.abs(v) > 200) { authoringSetStatus('Support offset outside ±200 mm limit (not applied).', true); refreshEquipmentAuthoringUi(); return; }
        authoringSetSupportOffset((o) => { o.offset_m[axis] = v / 1000; return true; }, true);
      });
    }
    for (const [id, axis] of [['authoring-srx',0],['authoring-sry',1],['authoring-srz',2]]) {
      bindNum(id, (v) => {
        if (Math.abs(v) > 180) { authoringSetStatus('Support rotation outside ±180° limit (not applied).', true); refreshEquipmentAuthoringUi(); return; }
        authoringSetSupportOffset((o) => { o.rotation_deg[axis] = v; return true; }, true);
      });
    }
    $('authoring-reset-support-btn')?.addEventListener('click', () => {
      const sel = authoringSelected();
      if (!sel) return;
      const mode = sel.inst.attachment_mode || sel.contract.default_attachment_type;
      const cur = clone(sel.inst.attachment_params || { version: 1, mode_offsets: {} });
      cur.version = 1; cur.mode_offsets ||= {};
      delete cur.mode_offsets[mode];
      setModularPart(sel.id, { attachment_params: cur }, false);
      scheduleDeferredUi();
      authoringSetStatus(`Reset ${mode} support anchor offset/rotation.`);
    });
    $('authoring-digit-select')?.addEventListener('change', (e) => {
      ea.activeDigit = e.target.value || 'wrist';
      ea.activeJoint = null;
      refreshEquipmentAuthoringUi();
    });
    $('authoring-joint-select')?.addEventListener('change', (e) => {
      ea.activeJoint = e.target.value || null;
      refreshEquipmentAuthoringUi();
    });
    $('authoring-grip-mode')?.addEventListener('change', (e) => {
      const sel = authoringSelected();
      if (!sel) return;
      const want = e.target.value === 'manual' ? 'manual' : 'procedural';
      const patch = { grip_mode: want };
      if (want === 'procedural') patch.grip_manual_pose = { version: 1, joint_rotations_deg: {} };
      else if (!sel.inst.grip_manual_pose) patch.grip_manual_pose = { version: 1, joint_rotations_deg: {} };
      setModularPart(sel.id, patch, false);
      scheduleDeferredUi();
      authoringSetStatus(want === 'manual'
        ? 'Grip mode: manual override. Edit a joint/digit or capture the resolved hand; claimed joints win over procedural and clip channels.'
        : 'Grip mode: procedural start. Manual overrides cleared; anatomical/legacy solver owns digits.');
    });
    const applyJointFromInputs = () => {
      const sel = authoringSelected();
      const joint = ea.activeJoint;
      if (!sel || !joint) return;
      const deg = ['authoring-jx','authoring-jy','authoring-jz'].map((id) => Number($(id)?.value));
      if (!deg.every(v => Number.isFinite(v) && Math.abs(v) <= 180)) {
        authoringSetStatus('Joint local angles must be finite within ±180° (not applied).', true);
        refreshEquipmentAuthoringUi();
        return;
      }
      authoringSetManualJoint(joint, deg, { coalesced: false });
      authoringSetStatus(`Set manual override ${joint} to (${deg.map(v => Number(v).toFixed(1)).join(', ')})°.`);
    };
    $('authoring-set-joint-btn')?.addEventListener('click', applyJointFromInputs);
    $('authoring-jx')?.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); applyJointFromInputs(); } });
    $('authoring-jy')?.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); applyJointFromInputs(); } });
    $('authoring-jz')?.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); applyJointFromInputs(); } });
    for (const id of ['authoring-jx','authoring-jy','authoring-jz']) $(id)?.addEventListener('blur', () => { app.lastEditKey = null; });
    $('authoring-reset-joint-btn')?.addEventListener('click', () => { if (ea.activeJoint) authoringResetHandJoint(ea.activeJoint); });
    $('authoring-reset-hand-btn')?.addEventListener('click', authoringResetHand);
    $('authoring-seed-hand-btn')?.addEventListener('click', authoringSeedManualFromResolved);
    $('equipment-preset-save-btn')?.addEventListener('click', saveAuthoringPresetFromUi);
    $('equipment-preset-apply-btn')?.addEventListener('click', applyAuthoringPresetFromUi);
    $('equipment-preset-delete-btn')?.addEventListener('click', deleteAuthoringPresetFromUi);
    const canvas = app.viewer?.canvas;
    if (canvas) {
      let clickStart = null;
      canvas.addEventListener('pointerdown', (e) => { clickStart = { x: e.clientX, y: e.clientY }; });
      canvas.addEventListener('pointerup', (e) => {
        if (!clickStart || ea.drag) { clickStart = null; return; }
        const moved = Math.hypot(e.clientX - clickStart.x, e.clientY - clickStart.y);
        clickStart = null;
        if (moved < 4) authoringCanvasClickSelect(e);
      });
    }
    loadEquipmentPresets();
    refreshEquipmentAuthoringUi();
  }

  // ---------- Three.js viewer ----------
  function viewerPosition(x, y, z) {
    // canonical LAS (+X right, +Y forward, +Z up) -> Three.js Y-up viewer
    // (-X, +Z, +Y): proper rotation, character faces +Z toward the front camera.
    return [-x, z, y];
  }

  function applyStudioSettings() {
    const viewer = app.viewer;
    if (!viewer || !viewer.lights) return;
    viewer.lights.key.intensity = app.studio.key;
    viewer.lights.fill.intensity = app.studio.fill;
    viewer.lights.rim.intensity = app.studio.rim;
    viewer.renderer.toneMappingExposure = app.studio.exposure;
    const labels = [
      ['light-key', 'light-key-value'],
      ['light-fill', 'light-fill-value'],
      ['light-rim', 'light-rim-value'],
      ['light-exposure', 'light-exposure-value'],
    ];
    for (const [inputId, labelId] of labels) {
      const el = $(inputId);
      if (el) el.value = String(app.studio[inputId.replace('light-', '')]);
      const lab = $(labelId);
      if (lab) lab.textContent = Number(app.studio[inputId.replace('light-', '')]).toFixed(2);
    }
  }

  function setupViewer(mesh) {
    if (typeof THREE === 'undefined') {
      showWebglError('Three.js failed to load from the local vendor bundle. WebGL preview cannot start.');
      return null;
    }
    const host = $('viewport');
    let renderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    } catch (err) {
      showWebglError(`WebGL unavailable: ${err.message}. The morph/API panel still works, but the 3D preview needs WebGL.`);
      return null;
    }
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 0.95;
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    renderer.setClearColor(0x000000, 0);
    host.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    const persp = new THREE.PerspectiveCamera(32, 1, 0.05, 30);
    const ortho = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.05, 30);

    const hemi = new THREE.HemisphereLight(0xdcecff, 0x2b2e35, 0.65);
    scene.add(hemi);
    const key = new THREE.DirectionalLight(0xfff3e2, 1.55);
    key.position.set(2.6, 3.7, 4.2);
    key.target.position.set(0, 0.88, 0);
    key.castShadow = true;
    key.shadow.mapSize.set(1024, 1024);
    key.shadow.camera.left = -1.6;
    key.shadow.camera.right = 1.6;
    key.shadow.camera.top = 2.2;
    key.shadow.camera.bottom = -0.4;
    key.shadow.camera.near = 0.1;
    key.shadow.camera.far = 10;
    key.shadow.bias = -0.0005;
    key.shadow.radius = 2.5;
    scene.add(key, key.target);
    const fill = new THREE.DirectionalLight(0x9fc6ff, 0.32);
    fill.position.set(-3.2, 1.8, 2.8);
    scene.add(fill);
    const rim = new THREE.DirectionalLight(0xcfe4ff, 0.55);
    rim.position.set(-0.5, 3.0, -4.0);
    scene.add(rim);

    const groundMat = new THREE.ShadowMaterial({ color: 0x000000, opacity: 0.24, transparent: true });
    const ground = new THREE.Mesh(new THREE.CircleGeometry(2.6, 72), groundMat);
    ground.rotation.x = -Math.PI / 2;
    ground.position.y = 0;
    ground.receiveShadow = true;
    scene.add(ground);
    const grid = new THREE.GridHelper(4.4, 28, 0x5a7188, 0x2c3948);
    grid.position.y = 0.002;
    grid.material.transparent = true;
    grid.material.opacity = 0.55;
    scene.add(grid);

    const geometry = new THREE.BufferGeometry();
    const renderCount = mesh.render_vertex_count;
    const positions = new Float32Array(renderCount * 3);
    const normals = new Float32Array(renderCount * 3);
    const uvs = new Float32Array(mesh.uvs);
    const indices = new Uint32Array(mesh.indices);
    geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
    geometry.setAttribute('normal', new THREE.BufferAttribute(normals, 3));
    geometry.setAttribute('uv', new THREE.BufferAttribute(uvs, 2));
    const baseColors = new Float32Array(renderCount * 3);
    baseColors.fill(1);
    geometry.setAttribute('color', new THREE.BufferAttribute(baseColors, 3));
    geometry.setIndex(new THREE.BufferAttribute(indices, 1));
    const submeshes = mesh.submeshes || [];
    for (const sub of submeshes) geometry.addGroup(sub.start, sub.count, sub.material);

    const materials = new Array(mesh.materials.length);
    for (const m of mesh.materials) {
      const mat = new THREE.MeshStandardMaterial({
        color: 0xffffff,
        roughness: m.roughness,
        metalness: 0.0,
        side: THREE.FrontSide,
        vertexColors: true,
      });
      mat.color.setStyle(m.base_color, THREE.SRGBColorSpace);
      materials[m.id] = mat;
    }
    const meshObject = new THREE.Mesh(geometry, materials);
    meshObject.userData.characterPart = 'body';
    meshObject.castShadow = true;
    meshObject.receiveShadow = true;
    meshObject.frustumCulled = false;
    scene.add(meshObject);

    const previewParts = new Map();
    for (const partData of mesh.preview_parts || []) {
      const pgeo = new THREE.BufferGeometry();
      const pcount = partData.render_to_canonical.length;
      const ppos = new Float32Array(pcount * 3);
      const pnorm = new Float32Array(pcount * 3);
      pgeo.setAttribute('position', new THREE.BufferAttribute(ppos, 3));
      pgeo.setAttribute('normal', new THREE.BufferAttribute(pnorm, 3));
      pgeo.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(partData.uvs), 2));
      const pcolors = new Float32Array(pcount * 3);
      pcolors.fill(1);
      pgeo.setAttribute('color', new THREE.BufferAttribute(pcolors, 3));
      pgeo.setIndex(new THREE.BufferAttribute(new Uint32Array(partData.indices), 1));
      const pmesh = new THREE.Mesh(pgeo, materials[partData.material_id]);
      pmesh.castShadow = true;
      pmesh.receiveShadow = true;
      pmesh.frustumCulled = false;
      pmesh.visible = false;
      scene.add(pmesh);
      previewParts.set(partData.id, { mesh: pmesh, geometry: pgeo, data: partData });
    }

    const modularParts = new Map();
    for (const partData of (app.partsLibrary?.parts || [])) {
      const pgeo = new THREE.BufferGeometry();
      const rCount = partData.mesh.render_to_vertex.length;
      const ppos = new Float32Array(rCount * 3);
      const pnorm = new Float32Array(rCount * 3);
      pgeo.setAttribute('position', new THREE.BufferAttribute(ppos, 3));
      pgeo.setAttribute('normal', new THREE.BufferAttribute(pnorm, 3));
      pgeo.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(partData.mesh.uvs), 2));
      pgeo.setIndex(new THREE.BufferAttribute(new Uint32Array(partData.mesh.indices), 1));
      const pmat = new THREE.MeshStandardMaterial({
        color: 0xffffff,
        roughness: Number(partData.material.roughness ?? 0.7),
        metalness: Number(partData.material.metallic ?? 0.0),
        side: partData.material.double_sided ? THREE.DoubleSide : THREE.FrontSide,
        transparent: Number(partData.material.opacity ?? 1) < 0.999,
        opacity: Number(partData.material.opacity ?? 1),
      });
      pmat.color.setStyle((partData.material.default_tint || '#FFFFFF'), THREE.SRGBColorSpace);
      pmat.map = partDiffuse(partData, () => {
        const row = document.querySelector(`.part-row[data-part-id="${partData.part_id}"]`);
        if (row) row.classList.add('texture-missing');
      });
      const pmesh = new THREE.Mesh(pgeo, pmat);
      pmesh.userData.characterPart = partData.part_id;
      pmesh.castShadow = true;
      pmesh.receiveShadow = true;
      pmesh.visible = false;
      pmesh.frustumCulled = false;
      scene.add(pmesh);
      // Preprocess transferred weights for display-rate local playback skinning.
      const wRaw = partData.weights || [];
      const counts = new Uint8Array(wRaw.length);
      const jidx = [];
      const wval = [];
      const rigidSingle = wRaw.length > 0 && wRaw.every(entries => entries.length === 1 && Math.abs(entries[0][1] - 1) < 1e-9);
      wRaw.forEach((entries, vi) => {
        counts[vi] = entries.length;
        for (const [j, w] of entries) { jidx.push(j); wval.push(w); }
      });
      const tris = new Uint32Array((partData.mesh.triangle_vertices || []).length * 3);
      (partData.mesh.triangle_vertices || []).forEach((t, i) => { tris[i * 3] = t[0]; tris[i * 3 + 1] = t[1]; tris[i * 3 + 2] = t[2]; });
      modularParts.set(partData.part_id, {
        mesh: pmesh,
        geometry: pgeo,
        material: pmat,
        data: partData,
        weightsTyped: { counts, jointIndices: new Uint16Array(jidx), weights: new Float32Array(wval) },
        rigidSingle,
        triangleVertices: tris,
        garmentPositions: new Float32Array(partData.mesh.vertex_count * 3),
        garmentNormals: new Float32Array(partData.mesh.vertex_count * 3),
      });
    }

    const reducedGroup = new THREE.Group();
    reducedGroup.name = 'ReducedGeometryPreview';
    reducedGroup.visible = false;
    scene.add(reducedGroup);
    const reducedMeshes = [];
    const reducedMaterials = [];

    const maskOverlayGeometry = new THREE.BufferGeometry();
    maskOverlayGeometry.setAttribute('position', geometry.attributes.position);
    maskOverlayGeometry.setAttribute('normal', geometry.attributes.normal);
    maskOverlayGeometry.setIndex(new THREE.BufferAttribute(new Uint32Array(), 1));
    const maskOverlayMaterial = new THREE.MeshBasicMaterial({
      color: 0xff7a3d, wireframe: true, transparent: true, opacity: 0.65, depthTest: false,
    });
    const maskOverlayMesh = new THREE.Mesh(maskOverlayGeometry, maskOverlayMaterial);
    maskOverlayMesh.renderOrder = 7;
    maskOverlayMesh.visible = false;
    maskOverlayMesh.frustumCulled = false;
    scene.add(maskOverlayMesh);

    const rigGroup = new THREE.Group();
    rigGroup.visible = false;
    rigGroup.renderOrder = 10;
    scene.add(rigGroup);
    const lineGeometry = new THREE.BufferGeometry();
    lineGeometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array(66 * 2 * 3), 3));
    lineGeometry.setAttribute('color', new THREE.BufferAttribute(new Float32Array(66 * 2 * 3), 3));
    const rigLines = new THREE.LineSegments(lineGeometry, new THREE.LineBasicMaterial({
      vertexColors: true, depthTest: false, transparent: true, opacity: 0.95,
    }));
    rigLines.renderOrder = 10;
    rigGroup.add(rigLines);
    const dotGeometry = new THREE.BufferGeometry();
    dotGeometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array(66 * 3), 3));
    dotGeometry.setAttribute('color', new THREE.BufferAttribute(new Float32Array(66 * 3), 3));
    const rigDots = new THREE.Points(dotGeometry, new THREE.PointsMaterial({
      size: 0.035, sizeAttenuation: true, vertexColors: true, depthTest: false, transparent: true, opacity: 0.98,
    }));
    rigDots.renderOrder = 11;
    rigGroup.add(rigDots);
    const axisGeometry = new THREE.BufferGeometry();
    axisGeometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array(66 * 3 * 2 * 3), 3));
    axisGeometry.setAttribute('color', new THREE.BufferAttribute(new Float32Array(66 * 3 * 2 * 3), 3));
    const rigAxisLines = new THREE.LineSegments(axisGeometry, new THREE.LineBasicMaterial({
      vertexColors: true, depthTest: false, transparent: true, opacity: 0.9,
    }));
    rigAxisLines.renderOrder = 9;
    rigGroup.add(rigAxisLines);

    const socketProxyGroup = new THREE.Group();
    socketProxyGroup.visible = false;
    scene.add(socketProxyGroup);
    const socketProxyMeshes = new Map();
    const socketDefs = [
      [/^socket_grip\./, () => new THREE.CylinderGeometry(0.016, 0.016, 0.11, 12), 0xffd05a],
      [/^socket_shield\./, () => new THREE.BoxGeometry(0.025, 0.19, 0.14), 0x63b8ff],
      [/^socket_hip\./, () => new THREE.BoxGeometry(0.07, 0.10, 0.07), 0xd18bff],
      [/^socket_back$/, () => new THREE.BoxGeometry(0.20, 0.22, 0.025), 0x76e08b],
      [/^socket_quiver$/, () => new THREE.CylinderGeometry(0.03, 0.03, 0.24, 12), 0xc88b58],
      [/^socket_neck$/, () => new THREE.TorusGeometry(0.05, 0.009, 8, 18), 0xff9c6b],
      [/^socket_headgear$/, () => new THREE.ConeGeometry(0.075, 0.11, 16), 0xe7edf5],
      [/^socket_eye$/, () => new THREE.SphereGeometry(0.022, 16, 12), 0x5ff2ff],
    ];
    for (const socket of (app.rig?.sockets || [])) {
      const def = socketDefs.find(([re]) => re.test(socket.name));
      if (!def) continue;
      const mat = new THREE.MeshBasicMaterial({
        color: def[2], transparent: true, opacity: 0.86, depthTest: false, depthWrite: false,
      });
      const mesh = new THREE.Mesh(def[1](), mat);
      const axes = new THREE.AxesHelper(.09);
      axes.material.depthTest = axes.material.depthWrite = false;
      axes.material.transparent = true;
      axes.renderOrder = 9;
      mesh.add(axes);
      mesh.renderOrder = 8;
      mesh.visible = false;
      mesh.matrixAutoUpdate = true;
      socketProxyGroup.add(mesh);
      socketProxyMeshes.set(socket.name, mesh);
    }

    const cam = {
      target: new THREE.Vector3(0, 0.86, 0),
      yaw: 0,
      pitch: 0.04,
      orthoHeight: 1.92,
      ortho: false,
      fov: 32,
    };
    const viewer = {
      renderer, scene, persp, ortho, geometry, meshObject, materials,
      lights: { hemi, key, fill, rim },
      parts: previewParts,
      modularParts,
      reducedGroup,
      reducedMeshes,
      reducedMaterials,
      maskOverlay: { mesh: maskOverlayMesh, geometry: maskOverlayGeometry, material: maskOverlayMaterial },
      lastMaskSig: null,
      bodyMaskedTriangles: 0,
      rig: {
        group: rigGroup,
        lines: rigLines,
        dots: rigDots,
        axisLines: rigAxisLines,
        lineGeometry,
        dotGeometry,
        axisGeometry,
      },
      socketProxies: {
        group: socketProxyGroup,
        meshes: socketProxyMeshes,
      },
      cam, grid, ground, host,
      canvas: renderer.domElement,
      width: 1, height: 1,
      fps: 0, frameCount: 0, fpsTime: performance.now(),
      lastAppliedPositions: null,
    };
    app.viewer = viewer;
    applyStudioSettings();
    updateGeometryFromCanonical(mesh.initial_positions, mesh.initial_normals);
    geometry.computeBoundingBox();
    geometry.computeBoundingSphere();
    applyViewerMaterials();
    syncPartVisibility();

    const shell = $('webgl-error');
    shell.hidden = true;

    // Pointer camera controls
    let drag = null;
    viewer.canvas.addEventListener('contextmenu', (e) => e.preventDefault());
    viewer.canvas.addEventListener('pointerdown', (e) => {
      if (equipmentAuthoringPointerDown(e)) return;
      const mode = (e.button === 2 || e.button === 1 || e.shiftKey) ? 'pan' : 'rotate';
      drag = { mode, x: e.clientX, y: e.clientY, id: e.pointerId };
      viewer.canvas.setPointerCapture(e.pointerId);
      viewer.canvas.style.cursor = mode === 'pan' ? 'grabbing' : 'move';
    });
    viewer.canvas.addEventListener('pointermove', (e) => {
      if (equipmentAuthoringPointerMove(e)) return;
      if (!drag || drag.id !== e.pointerId) return;
      const dx = e.clientX - drag.x;
      const dy = e.clientY - drag.y;
      drag.x = e.clientX;
      drag.y = e.clientY;
      if (drag.mode === 'rotate') {
        cam.yaw -= dx * 0.006;
        cam.pitch = clamp(cam.pitch + dy * 0.004, -1.2, 1.2);
      } else {
        panCamera(dx, dy);
      }
    });
    const endDrag = (e) => {
      if (equipmentAuthoringPointerUp(e)) return;
      if (drag && drag.id === e.pointerId) {
        drag = null;
        viewer.canvas.style.cursor = '';
        try { viewer.canvas.releasePointerCapture(e.pointerId); } catch (_) {}
      }
    };
    viewer.canvas.addEventListener('pointerup', endDrag);
    viewer.canvas.addEventListener('pointercancel', endDrag);
    viewer.canvas.addEventListener('wheel', (e) => {
      e.preventDefault();
      const factor = Math.exp(clamp(e.deltaY, -300, 300) * 0.0011);
      cam.orthoHeight = clamp(cam.orthoHeight * factor, 0.32, 4.8);
    }, { passive: false });

    const resize = () => {
      const w = Math.max(1, host.clientWidth);
      const h = Math.max(1, host.clientHeight);
      viewer.width = w;
      viewer.height = h;
      renderer.setSize(w, h, false);
      persp.aspect = w / h;
      persp.updateProjectionMatrix();
      updateOrthoProjection(viewer);
    };
    if (window.ResizeObserver) new ResizeObserver(resize).observe(host);
    window.addEventListener('resize', resize);
    resize();

    function updateOrthoProjection(v) {
      const aspect = v.width / Math.max(1, v.height);
      const halfH = v.cam.orthoHeight / 2;
      const halfW = halfH * aspect;
      v.ortho.left = -halfW;
      v.ortho.right = halfW;
      v.ortho.top = halfH;
      v.ortho.bottom = -halfH;
      v.ortho.updateProjectionMatrix();
    }

    function panCamera(dx, dy) {
      const camObj = cam.ortho ? ortho : persp;
      const worldPerPx = cam.orthoHeight / Math.max(1, viewer.height);
      const right = new THREE.Vector3().setFromMatrixColumn(camObj.matrixWorld, 0);
      const up = new THREE.Vector3().setFromMatrixColumn(camObj.matrixWorld, 1);
      cam.target.addScaledVector(right, -dx * worldPerPx);
      cam.target.addScaledVector(up, dy * worldPerPx);
    }
    viewer.panCamera = panCamera;
    viewer.updateOrthoProjection = updateOrthoProjection;
    viewer.resize = resize;

    function updateCameras() {
      const dist = cam.orthoHeight / (2 * Math.tan((cam.fov * Math.PI / 180) / 2));
      const cp = Math.cos(cam.pitch);
      const offset = new THREE.Vector3(
        Math.sin(cam.yaw) * cp * dist,
        Math.sin(cam.pitch) * dist,
        Math.cos(cam.yaw) * cp * dist
      );
      const pos = cam.target.clone().add(offset);
      persp.position.copy(pos);
      persp.lookAt(cam.target);
      ortho.position.copy(pos);
      ortho.lookAt(cam.target);
      persp.updateMatrixWorld();
      ortho.updateMatrixWorld();
      updateOrthoProjection(viewer);
    }

    function animate(now) {
      requestAnimationFrame(animate);
      updateCameras();
      const active = cam.ortho ? ortho : persp;
      updateRigLabels(active, viewer);
      authoringUpdateSceneUi(active, viewer);
      renderer.render(scene, active);
      viewer.frameCount++;
      if (now - viewer.fpsTime >= 500) {
        viewer.fps = Math.round(viewer.frameCount * 1000 / (now - viewer.fpsTime));
        viewer.frameCount = 0;
        viewer.fpsTime = now;
        $('status-fps').textContent = `fps: ${viewer.fps}`;
      }
    }
    requestAnimationFrame(animate);
    return viewer;
  }

  function updateRigLabels(camera, viewer) {
    if (!app.rig || !app.lastEval || !app.lastEval.rig) return;
    const active = rigIsActive() && app.rigView.namesVisible;
    if (!active) return;
    for (const [name, el] of app.rigLabelEls) {
      const j = app.lastEval.rig.joints.find((q) => q.name === name);
      if (!j) {
        el.hidden = true;
        continue;
      }
      const v = new THREE.Vector3(...viewerPosition(j.posed_head[0], j.posed_head[1], j.posed_head[2]));
      v.project(camera);
      if (v.z < -1 || v.z > 1 || v.x < -1.15 || v.x > 1.15 || v.y < -1.15 || v.y > 1.15) {
        el.hidden = true;
        continue;
      }
      const x = (v.x * 0.5 + 0.5) * viewer.width;
      const y = (-v.y * 0.5 + 0.5) * viewer.height;
      el.hidden = false;
      el.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px) translate(-50%, -100%)`;
    }
  }

  function showWebglError(message) {
    const el = $('webgl-error');
    el.textContent = message;
    el.hidden = false;
  }

  function fillViewerGeometry(geometry, canonicalMap, canonicalPositions, canonicalNormals) {
    const posAttr = geometry.attributes.position;
    const normAttr = geometry.attributes.normal;
    const pos = posAttr.array;
    const norm = normAttr.array;
    for (let r = 0; r < canonicalMap.length; r++) {
      const c = canonicalMap[r];
      const cx = canonicalPositions[c * 3];
      const cy = canonicalPositions[c * 3 + 1];
      const cz = canonicalPositions[c * 3 + 2];
      pos[r * 3] = -cx;
      pos[r * 3 + 1] = cz;
      pos[r * 3 + 2] = cy;
      const nx = canonicalNormals[c * 3];
      const ny = canonicalNormals[c * 3 + 1];
      const nz = canonicalNormals[c * 3 + 2];
      norm[r * 3] = -nx;
      norm[r * 3 + 1] = nz;
      norm[r * 3 + 2] = ny;
    }
    posAttr.needsUpdate = true;
    normAttr.needsUpdate = true;
  }

  function updateGeometryFromCanonical(canonicalPositions, canonicalNormals) {
    const viewer = app.viewer;
    if (!viewer) return;
    fillViewerGeometry(viewer.geometry, app.mesh.render_to_canonical, canonicalPositions, canonicalNormals);
    for (const [, part] of viewer.parts || []) {
      fillViewerGeometry(part.geometry, part.data.render_to_canonical, canonicalPositions, canonicalNormals);
    }
    viewer.lastAppliedPositions = canonicalPositions;
  }

  function updateModularPartGeometryFromEval(data) {
    const viewer = app.viewer;
    if (!viewer || !viewer.modularParts) return;
    for (const pe of (data.modular_parts || [])) {
      const mp = viewer.modularParts.get(pe.id);
      if (!mp) continue;
      const posAttr = mp.geometry.attributes.position;
      const nrmAttr = mp.geometry.attributes.normal;
      const hasPos = pe.positions && pe.positions.length === posAttr.array.length;
      const hasNrm = pe.normals && pe.normals.length === nrmAttr.array.length;
      if (hasPos) {
        const pos = posAttr.array;
        const src = pe.positions;
        // Rust canonical basis (+X right, +Y forward, +Z up) -> viewer
        // coordinates (-X, +Z, +Y), matching the canonical body geometry.
        for (let r = 0; r < pos.length; r += 3) {
          pos[r] = -src[r];
          pos[r + 1] = src[r + 2];
          pos[r + 2] = src[r + 1];
        }
        posAttr.needsUpdate = true;
      }
      if (hasNrm) {
        const nrm = nrmAttr.array;
        const src = pe.normals;
        for (let r = 0; r < nrm.length; r += 3) {
          nrm[r] = -src[r];
          nrm[r + 1] = src[r + 2];
          nrm[r + 2] = src[r + 1];
        }
        nrmAttr.needsUpdate = true;
      }
      if (hasPos) {
        mp.geometry.computeBoundingBox();
        mp.geometry.computeBoundingSphere();
      }
      mp.mesh.visible = !!pe.visible;
    }
  }

  function applyEvaluation(data) {
    updateGeometryFromCanonical(data.positions, data.normals);
    app.lastRig = data.rig || null;
    // Skeleton buffers update every evaluation, but panel text/layout is
    // coalesced below so rapid scrub / drag evaluations do not relayout the
    // full left panel 10+ times per second.
    updateRigGeometry(app.lastRig, { playback: true });
    if (rigIsActive() && app.rigView.heatmapVisible) updateHeatmapColors();
    updateModularPartGeometryFromEval(data);
    syncPartVisibility();
    applyBodyMaskFromState();
    app.lastEval = data;
    applySimulationGeometryForPose(undefined, { quiet: true });
    scheduleDeferredUi();
  }

  function setView(viewName) {
    if (!app.viewer) return;
    const cam = app.viewer.cam;
    if (viewName === 'front') { cam.yaw = 0; cam.pitch = 0.04; }
    else if (viewName === 'side') { cam.yaw = -Math.PI / 2; cam.pitch = 0.04; }
    else if (viewName === 'back') { cam.yaw = Math.PI; cam.pitch = 0.04; }
    else if (viewName === 'threeq') { cam.yaw = -0.68; cam.pitch = 0.06; }
    for (const b of document.querySelectorAll('[data-view]')) {
      b.classList.toggle('active', b.dataset.view === viewName);
    }
  }

  function frameBody() {
    if (!app.viewer) return;
    const b = app.lastEval && app.lastEval.bounds;
    const low = b ? b.min[2] : -0.02;
    const high = b ? b.max[2] : 1.60;
    const height = Math.max(0.8, high - low);
    const cx = b ? (b.min[0] + b.max[0]) / 2 : 0;
    const cy = b ? (b.min[1] + b.max[1]) / 2 : 0;
    app.viewer.cam.target.set(-cx, (low + high) / 2, cy);
    app.viewer.cam.orthoHeight = Math.max(1.2, height * 1.18);
  }

  function frameFace() {
    if (!app.viewer) return;
    const b = app.lastEval && app.lastEval.bounds;
    const top = b ? b.max[2] : 1.60;
    app.viewer.cam.target.set(0, top - 0.16, 0.06);
    app.viewer.cam.orthoHeight = 0.64;
  }

  function resetCamera() {
    if (!app.viewer) return;
    const cam = app.viewer.cam;
    frameBody();
    cam.yaw = 0;
    cam.pitch = 0.04;
    setView('front');
  }

  // ---------- Actions ----------
  async function saveJsonFile() {
    if (!app.state) return;
    const content = JSON.stringify(app.state, null, 2);
    downloadBlob(new Blob([content], { type: 'application/json' }), `${slugName()}.json`);
    showToast(`Saved ${slugName()}.json`);
  }

  async function loadJsonFile(file) {
    try {
      if (app.animation && app.animation.playing) stopAnimationPlayback();
      const text = await file.text();
      const obj = JSON.parse(text);
      const loaded = validateLoadedState(obj);
      pushUndo();
      app.state = loaded;
      syncUiFromState();
      requestEvaluation();
      showToast(`Loaded ${file.name}`);
    } catch (err) {
      showToast(`Load rejected: ${err.message}`, true);
    } finally {
      $('load-file-input').value = '';
    }
  }

  async function exportViaServer(format, extraQuery = '') {
    if (!app.state) return;
    setLoading(true);
    try {
      const url = `/api/export?format=${encodeURIComponent(format)}${extraQuery ? `&${extraQuery}` : ''}`;
      const response = await fetch(url, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(app.state),
      });
      if (!response.ok) {
        let message = `HTTP ${response.status}`;
        try {
          const err = await response.json();
          if (err && err.error && err.error.message) message = err.error.message;
        } catch (_) {}
        throw new Error(message);
      }
      const disposition = response.headers.get('Content-Disposition') || '';
      const match = disposition.match(/filename="([^"]+)"/i);
      const filename = match ? match[1] : `${slugName()}.${format}`;
      const blob = await response.blob();
      downloadBlob(blob, filename);
      const animNames = response.headers.get('X-Character-Studio-Animation-Names');
      showToast(`Exported ${filename}${animNames ? ` (${animNames})` : ''}`);
    } catch (err) {
      showToast(`Export failed: ${err.message}`, true);
    } finally {
      setLoading(false);
    }
  }

  function undo() {
    if (!app.undoStack.length) return;
    const current = clone(app.state);
    app.redoStack.push(current);
    const prev = app.undoStack.pop();
    app.state = prev;
    app.lastEditKey = null;
    syncUiFromState();
    requestEvaluation();
  }

  function redo() {
    if (!app.redoStack.length) return;
    const current = clone(app.state);
    app.undoStack.push(current);
    const next = app.redoStack.pop();
    app.state = next;
    app.lastEditKey = null;
    syncUiFromState();
    requestEvaluation();
  }

  function resetSliders() {
    if (!app.state) return;
    pushUndo();
    app.state.detail = {};
    markEdited();
    syncUiFromState();
    requestEvaluation();
    showToast('Detail sliders reset');
  }

  function resetAll() {
    if (!app.state) return;
    const base = app.presetById.get('human_female') || app.catalog.presets[0];
    if (!window.confirm('Reset all macro, detail sliders, materials, parts, rig pose and name to the Human female preset?')) return;
    setState(base.state, true);
    showToast('Reset to Human female');
  }

  function bindUiEvents() {
    const presetSelect = $('preset-select');
    $('apply-preset').addEventListener('click', () => applyPresetDirect(presetSelect.value, true));
    presetSelect.addEventListener('change', () => {
      const p = app.presetById.get(presetSelect.value);
      if (p) $('preset-description').textContent = p.description;
    });
    $('undo-btn').addEventListener('click', undo);
    $('redo-btn').addEventListener('click', redo);
    $('reset-all-btn').addEventListener('click', resetAll);
    $('reset-details-btn').addEventListener('click', resetSliders);
    $('reset-materials-btn').addEventListener('click', resetMaterials);
    $('reset-macro-btn').addEventListener('click', resetMacro);
    $('reset-lighting-btn').addEventListener('click', () => {
      app.studio = { key: 1.55, fill: 0.32, rim: 0.55, exposure: 0.95 };
      applyStudioSettings();
    });
    $('export-landmarks-btn').addEventListener('click', () => exportViaServer('landmarks'));
    $('save-json-btn').addEventListener('click', saveJsonFile);
    $('load-json-btn').addEventListener('click', () => $('load-file-input').click());
    $('load-file-input').addEventListener('change', (e) => {
      const file = e.target.files?.[0];
      if (file) loadJsonFile(file);
    });
    $('export-obj-btn').addEventListener('click', () => exportViaServer('obj'));
    $('export-json-btn').addEventListener('click', () => exportViaServer('json'));
    $('export-glb-btn').addEventListener('click', () => exportViaServer('glb'));

    $('rig-enabled').addEventListener('change', (e) => setRigEnabled(e.target.checked));
    $('rig-mesh-visible').addEventListener('change', (e) => { app.rigView.meshVisible = e.target.checked; applyRigViewerState(); });
    $('rig-skeleton-visible').addEventListener('change', (e) => { app.rigView.skeletonVisible = e.target.checked; applyRigViewerState(); });
    $('rig-names-visible').addEventListener('change', (e) => { app.rigView.namesVisible = e.target.checked; applyRigViewerState(); });
    $('rig-axes-visible').addEventListener('change', (e) => { app.rigView.axesVisible = e.target.checked; applyRigViewerState(); });
    $('rig-heatmap-visible').addEventListener('change', (e) => {
      app.rigView.heatmapVisible = e.target.checked;
      applyRigViewerState();
      if (e.target.checked) fetchRigWeights(app.rigSelectedJoint);
      else updateHeatmapColors();
    });
    bindAnimationEvents();
    $('rig-socket-proxies').addEventListener('change', (e) => {
      app.rigView.socketProxies = e.target.checked;
      applyRigViewerState();
    });
    $('rig-mesh-opacity').addEventListener('input', (e) => {
      app.rigView.meshOpacity = parseFloat(e.target.value);
      $('rig-mesh-opacity-value').textContent = Number(app.rigView.meshOpacity).toFixed(2);
      applyRigViewerState();
    });
    $('rig-reset-pose-btn').addEventListener('click', resetRigPose);
    $('rig-reset-joint-btn').addEventListener('click', resetRigSelectedJoint);
    $('rig-frame-bind-btn').addEventListener('click', () => { frameBody(); });
    ['x', 'y', 'z'].forEach((axis) => {
      const attr = axis.toUpperCase();
      $(`rig-rot-${axis}`).addEventListener('input', (e) => onRigRotationInput(axis, parseFloat(e.target.value)));
      $(`rig-rot-${axis}`).addEventListener('pointerup', () => { app.lastEditKey = null; });
      $(`rig-rot-${axis}`).addEventListener('keyup', () => { app.lastEditKey = null; });
    });

    $('character-name').addEventListener('input', (e) => {
      if (!app.state) return;
      pushUndoCoalesced('name');
      app.state.name = e.target.value.slice(0, 120);
    });
    $('character-name').addEventListener('blur', () => { app.lastEditKey = null; });

    $('skin-color').addEventListener('input', (e) => {
      setSkinColor(e.target.value, true);
    });
    $('skin-color').addEventListener('blur', () => { app.lastEditKey = null; });
    $('skin-hex').addEventListener('input', (e) => {
      const val = e.target.value.trim();
      if (!HEX_RE.test(val)) {
        e.target.classList.add('invalid');
        return;
      }
      e.target.classList.remove('invalid');
      setSkinColor(val, true);
    });
    $('skin-hex').addEventListener('blur', () => { app.lastEditKey = null; });
    $('eye-color').addEventListener('input', (e) => {
      setEyeColor(e.target.value, true);
    });
    $('eye-color').addEventListener('blur', () => { app.lastEditKey = null; });
    $('eye-hex').addEventListener('input', (e) => {
      const val = e.target.value.trim();
      if (!HEX_RE.test(val)) {
        e.target.classList.add('invalid');
        return;
      }
      e.target.classList.remove('invalid');
      setEyeColor(val, true);
    });
    $('eye-hex').addEventListener('blur', () => { app.lastEditKey = null; });
    $('material-look').addEventListener('change', (e) => {
      setMaterialLook(e.target.value, true);
    });
    for (const [inputId, key] of [['light-key', 'key'], ['light-fill', 'fill'], ['light-rim', 'rim'], ['light-exposure', 'exposure']]) {
      $(inputId).addEventListener('input', (e) => {
        app.studio[key] = parseFloat(e.target.value);
        applyStudioSettings();
      });
    }

    const linkLeft = $('link-sides');
    const linkRight = $('link-sides-right');
    const syncLink = (on) => {
      app.linkSides = on;
      linkLeft.checked = on;
      linkRight.checked = on;
    };
    linkLeft.addEventListener('change', () => syncLink(linkLeft.checked));
    linkRight.addEventListener('change', () => syncLink(linkRight.checked));

    $('search-controls').addEventListener('input', applyFilters);
    $('changed-only').addEventListener('change', applyFilters);
    $('expand-all').addEventListener('click', () => {
      for (const [, sec] of app.sectionElements) sec.details.open = true;
    });
    $('collapse-all').addEventListener('click', () => {
      for (const [, sec] of app.sectionElements) sec.details.open = false;
    });

    for (const b of document.querySelectorAll('[data-view]')) {
      b.addEventListener('click', () => setView(b.dataset.view));
    }
    $('frame-face').addEventListener('click', frameFace);
    $('frame-body').addEventListener('click', frameBody);
    $('reset-camera').addEventListener('click', resetCamera);
    $('toggle-projection').addEventListener('click', () => {
      if (!app.viewer) return;
      app.viewer.cam.ortho = !app.viewer.cam.ortho;
      $('toggle-projection').textContent = app.viewer.cam.ortho ? 'Perspective' : 'Orthographic';
      $('toggle-projection').classList.toggle('active', app.viewer.cam.ortho);
    });
    $('toggle-wireframe').addEventListener('click', () => {
      if (!app.viewer) return;
      const active = !$('toggle-wireframe').classList.contains('active');
      $('toggle-wireframe').classList.toggle('active', active);
      for (const mat of app.viewer.materials) if (mat) mat.wireframe = active;
      const gcb = $('geometry-wireframe');
      if (gcb) gcb.checked = active;
      app.geometry.wireframe = active;
      syncReducedMaterials();
    });

    const togglePanel = (panelId, buttonId, collapsedClass, glyphIdle, glyphCollapsed) => {
      const panel = $(panelId);
      const btn = $(buttonId);
      btn.addEventListener('click', () => {
        const collapsed = panel.classList.toggle('collapsed');
        btn.textContent = collapsed ? glyphCollapsed : glyphIdle;
        btn.title = collapsed ? 'Expand panel' : 'Collapse panel';
        if (app.viewer) setTimeout(() => app.viewer.resize(), 180);
      });
    };
    togglePanel('left-panel', 'toggle-left', 'collapsed', '‹', '›');
    togglePanel('right-panel', 'toggle-right', 'collapsed', '›', '‹');

    window.addEventListener('pointerdown', () => { app.pointerDown = true; }, true);
    const releasePointer = () => {
      app.pointerDown = false;
      if (app.uiDeferred?.pending) scheduleDeferredUi();
    };
    window.addEventListener('pointerup', releasePointer, true);
    window.addEventListener('pointercancel', releasePointer, true);
    window.addEventListener('keydown', (e) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && !e.shiftKey) {
        e.preventDefault();
        undo();
      } else if ((e.ctrlKey || e.metaKey) && (e.key.toLowerCase() === 'y' || (e.shiftKey && e.key.toLowerCase() === 'z'))) {
        e.preventDefault();
        redo();
      }
    });
  }

  // ---------- Boot ----------
  async function boot() {
    bindUiEvents();
    try {
      const responses = await Promise.all([
        fetch('/api/health'),
        fetch('/api/catalog'),
        fetch('/api/mesh'),
        fetch('/api/rig'),
        fetch('/api/animations'),
        fetch('/api/parts'),
      ]);
      for (const r of responses) {
        if (!r.ok) throw new Error(`HTTP ${r.status} while loading Character Studio data`);
      }
      app.health = await responses[0].json();
      app.catalog = await responses[1].json();
      app.mesh = await responses[2].json();
      app.rig = await responses[3].json();
      app.animationList = await responses[4].json();
      app.partsLibrary = await responses[5].json();
      app.partAssets = new Map((app.partsLibrary.parts || []).map((p) => [p.part_id, p]));
      const animEntries = app.animationList.animations || [];
      if (animEntries.length) {
        const animRes = await fetch(`/api/animations/${encodeURIComponent(animEntries[0].animation_id)}`);
        if (!animRes.ok) throw new Error(`HTTP ${animRes.status} while loading animation clip`);
        const clip = await animRes.json();
        if (clip.rig_id !== app.rig.rig_id) {
          throw new Error('animation rig_id does not match loaded rig');
        }
        app.animationClips.set(clip.animation_id, clip);
      }
      if (app.catalog.asset_pack !== app.health.asset_pack ||
          app.mesh.asset_pack !== app.catalog.asset_pack ||
          app.catalog.topology_sha256 !== app.mesh.topology_sha256) {
        throw new Error('API asset identity mismatch; refusing to mix asset packs');
      }
      const preset = app.catalog.presets.find((p) => p.id === 'human_female') || app.catalog.presets[0];
      if (!preset) throw new Error('catalog has no presets');
      app.state = clone(preset.state);
      setupRigUi();
      setupAnimationUi();
      setupCatalogUi();
      setupPartsUi();
      setupViewer(app.mesh);
      setupEquipmentAuthoringUi();
      bindGeometryEvents();
      syncUiFromState();
      updateGeometryUi();
      requestEvaluation();
      window.characterStudio = {
        getState: () => clone(app.state),
        getCatalog: () => app.catalog,
        getMesh: () => app.mesh,
        getHealth: () => app.health,
        getLastEvaluation: () => app.lastEval,
        getDynamicsState: () => ({ config: app.state?.dynamics || null, status: app.dynamics.status, error: app.dynamics.error, key: app.dynamics.key, mode: 'clip', frames: app.dynamics.frames?.length || 0, frameIndex: app.dynamics.frameIndex, diagnostics: app.dynamics.diagnostics }),
        simulateDynamics: () => prepareDynamicsSimulation(true),
        setDynamicsTime: (t) => {
          if (!app.dynamics.frames?.length) return null;
          if (simulationPoseMode() === 'clip' && app.animation.clip) {
            if (app.animation.playing) pauseAnimationPlayback();
            applyAnimationPoseAtTime(Number(t), true);
            applyDynamicsAtTime(Number(t), { force: true });
            return app.dynamics.frames[app.dynamics.frameIndex];
          }
          return null;
        },
        getClothState: () => ({ config: app.state?.cloth || null, status: app.cloth.status, error: app.cloth.error, key: app.cloth.key, poseMode: simModeSafe(), mode: app.cloth.mode, duration: app.cloth.duration, playing: app.cloth.playing, staticCompare: !!$('cloth-static')?.checked, settled: app.cloth.mode === 'static' && app.cloth.frameIndex === (app.cloth.frames?.length || 1) - 1, frames: app.cloth.frames?.length || 0, frameIndex: app.cloth.frameIndex, diagnostics: app.cloth.diagnostics, frameTime: app.cloth.frames?.[app.cloth.frameIndex]?.time_s ?? 0 }),
        simulateCloth: () => prepareClothSimulation(true),
        setClothTime: (t) => {
          if (!app.cloth.frames?.length) return null;
          if (app.cloth.mode === 'clip' && app.animation.clip) {
            if (app.animation.playing) pauseAnimationPlayback();
            applyAnimationPoseAtTime(Number(t), true);
            applyClothAtTime(Number(t));
            return app.cloth.frames[app.cloth.frameIndex];
          }
          const idx = nearestFrameIndex(app.cloth.frames, Number(t));
          app.cloth.frameIndex = idx;
          app.cloth.displayTime = Number(t);
          applyClothAtTime(Number(t), { explicitTime: true });
          updateClothStatus();
          return app.cloth.frames[idx];
        },
        waitForSimulationIdle: (maxMs) => waitForSimulationIdle(maxMs),
        getGeometryState: () => {
          const ge = app.geometry;
          const sel = geometrySelection();
          const data = ge.data;
          return {
            active: ge.active, status: ge.status, algorithm: ge.algorithm, tier: ge.tier,
            selection: sel, ready: !!(ge.active && ge.status === 'ready' && data),
            stale: !!(ge.active && data && ge.lastTopologyKey !== geometryTopologyKey(sel)),
            showCanonicalSide: ge.showCanonicalSide, wireframe: ge.wireframe, error: ge.error,
            previewTotalMs: ge.previewTotalMs,
            counts: data?.counts || null,
            measurement: data ? {
              tier: data.measurement?.tier, algorithm: data.measurement?.algorithm,
              reduced_triangles_excl_weapons: data.measurement?.reduced_triangles_excl_weapons,
              reduced_visible_submitted_triangles: data.measurement?.reduced_visible_submitted_triangles,
              neutral_body_surface_error_m: data.measurement?.neutral_body_surface_error_m,
              walking_body_surface_error_m: data.measurement?.walking_body_surface_error_m,
              neutral_region_surface_error_m: data.measurement?.neutral_region_surface_error_m,
              neutral_part_surface_error_m: data.measurement?.neutral_part_surface_error_m,
              neutral_normal_error_deg: data.measurement?.neutral_normal_error_deg,
              uv_degenerate_triangles: data.measurement?.uv_degenerate_triangles,
              uv_min_triangle_area: data.measurement?.uv_min_triangle_area,
              uv_seam_clusters: data.measurement?.uv_seam_clusters,
              uv_nonfinite_components: data.measurement?.uv_nonfinite_components,
              nonmanifold_edges: data.measurement?.nonmanifold_edges,
              degenerate_triangles: data.measurement?.degenerate_triangles,
              folded_edge_pairs: data.measurement?.folded_edge_pairs,
              all_weights_normalized: data.measurement?.all_weights_normalized,
              max_weight_sum_error: data.measurement?.max_weight_sum_error,
              generation_ms: data.measurement?.generation_ms,
              glb_static_bytes: data.measurement?.glb_static_bytes,
              glb_animated_bytes: data.measurement?.glb_animated_bytes,
            } : null,
            meshes: (app.viewer?.reducedMeshes || []).map((e) => ({
              kind: e.desc.kind, part_id: e.desc.part_id || null, material_id: e.desc.material_id,
              triangles: e.desc.triangle_count, render_vertices: e.desc.render_vertex_count,
              visible: e.mesh.visible,
            })),
            displayedTriangleCount: (app.viewer?.reducedMeshes || []).reduce((n, e) => n + (e.mesh.visible ? e.desc.triangle_count : 0), 0),
            reducedGroupVisible: !!app.viewer?.reducedGroup?.visible,
            canonicalMeshVisible: !!app.viewer?.meshObject?.visible,
          };
        },
        waitForGeometryIdle: (maxMs = 12000) => waitForGeometryIdle(maxMs),
        getDisplayedReducedPositions: (key) => getDisplayedReducedPositions(key),
        getDisplayedPartPositions: (id) => {
          const mp = app.viewer?.modularParts?.get(id);
          if (!mp) return null;
          const arr = mp.geometry.attributes.position.array;
          const out = new Array(arr.length);
          for (let i = 0; i < arr.length; i += 3) {
            out[i] = -arr[i]; out[i + 1] = arr[i + 2]; out[i + 2] = arr[i + 1];
          }
          return out;
        },
        getAppliedRevision: () => app.appliedRevision,
        getViewerMaterialColors: () => {
          if (!app.viewer) return null;
          return app.viewer.materials.map((m, i) => m ? {
            id: i,
            key: app.mesh.materials.find((info) => info.id === i)?.key || null,
            hex: '#' + m.color.getHexString().toUpperCase(),
            wireframe: m.wireframe,
          } : null).filter(Boolean);
        },
        getViewerParts: () => {
          if (!app.viewer) return null;
          return [...app.viewer.parts].map(([id, p]) => ({ id, visible: p.mesh.visible, triangle_count: p.data.triangle_count }));
        },
        getStudio: () => clone(app.studio),
        getRig: () => app.rig,
        getParts: () => app.partsLibrary,
        getPartViewState: () => ({
          parts: [...(app.viewer?.modularParts || new Map())].map(([id, mp]) => {
            const inst = app.state ? partInstance(id) : null;
            return {
              id,
              visible: mp.mesh.visible,
              triangles: mp.data.mesh.triangle_count,
              renderVertices: mp.geometry.attributes.position.count,
              finite: [...mp.geometry.attributes.position.array].every(Number.isFinite),
              tint: '#' + mp.material.color.getHexString().toUpperCase(),
              baseTint: inst ? inst.tint : mp.data.material.default_tint,
              hueShift: inst ? inst.hue_shift : 0,
              saturation: inst ? inst.saturation : 1,
              brightness: inst ? inst.brightness : 1,
              commercialStatus: mp.data.commercial_status,
              slots: mp.data.slots,
              rigidJoint: mp.data.rigid_joint || null,
              wireframe: mp.material.wireframe,
              textureLoaded: !!mp.material.map,
              samplePosition: Array.from(mp.geometry.attributes.position.array.slice(0, 3)),
              bounds: mp.geometry.boundingBox ? {
                min: mp.geometry.boundingBox.min.toArray(),
                max: mp.geometry.boundingBox.max.toArray(),
              } : null,
            };
          }),
          maskOverlayVisible: !!app.viewer?.maskOverlay?.mesh?.visible,
          bodyMaskedTriangles: app.viewer?.bodyMaskedTriangles ?? 0,
          bodyIndexTriangles: app.viewer?.geometry?.index ? app.viewer.geometry.index.count / 3 : null,
          diagnostics: document.querySelector('#parts-diagnostics')?.textContent || '',
        }),
        getAnimations: () => app.animationList,
        getAnimationState: () => {
          const clip = app.animation.clip;
          const pose = app.state?.rig?.pose || {};
          return {
            clipId: app.animation.clipId,
            variant: app.animation.variant,
            time: app.animation.time,
            duration: animationDuration(),
            playing: app.animation.playing,
            loop: app.animation.loop,
            speed: app.animation.speed,
            frameCount: clip ? clip.frames.length : 0,
            poseKeys: Object.keys(pose).length,
            rootTranslation: pose['las_motion_root']?.translation || [0, 0, 0],
            hipsTranslation: pose['mixamorig:Hips']?.translation || [0, 0, 0],
            statusText: $('anim-status')?.textContent || '',
            timeLabel: $('anim-time-label')?.textContent || '',
            hasClip: !!clip,
          };
        },
        getLastPlaybackMeta: () => app.lastPlaybackMeta ? clone(app.lastPlaybackMeta) : null,
        getPlaybackStats: () => {
          const st = app.playbackStats;
          const lp = app.localPlayback;
          const intervals = [...st.intervals].sort((a, b) => a - b);
          const skins = [...lp.skinTimes].sort((a, b) => a - b);
          const pct = (arr, p) => arr.length ? arr[Math.min(arr.length - 1, Math.floor((arr.length - 1) * p))] : 0;
          const mean = st.intervals.length ? st.intervals.reduce((a, b) => a + b, 0) / st.intervals.length : 0;
          return {
            appliedFrames: st.appliedFrames,
            intervalCount: st.intervals.length,
            p50_ms: pct(intervals, 0.5),
            p95_ms: pct(intervals, 0.95),
            mean_ms: mean,
            applied_hz: mean > 0 ? 1000 / mean : 0,
            lastRoundtripMs: 0,
            lastEvaluationMs: st.lastEvaluationMs,
            lastLocalSkinMs: lp.lastSkinMs,
            local_p50_ms: pct(skins, 0.5),
            local_p95_ms: pct(skins, 0.95),
            localSkinFrames: lp.skinTimes.length,
            playbackInFlight: false,
            endpoint: 'local-lbs',
            mode: 'local-lbs',
            bindFetchCount: lp.bindFetchCount,
            lastBindMs: lp.lastBindMs,
            bindReady: !!(lp.bind && lp.weights),
            bindKeyMatches: !!(lp.bind && lp.bindKey === morphBindKey()),
            lastError: lp.lastError,
          };
        },
        getAnimationPoseAt: (variantId, time) => {
          const clip = app.animation.clip;
          if (!clip) return null;
          return sampleAnimationPose(clip, variantId, time);
        },
        playAnimation: () => startAnimationPlayback(),
        pauseAnimation: () => pauseAnimationPlayback(),
        setAnimationVariant: (id) => applyAnimationVariant(id),
        setAnimationTime: (t) => setAnimationTime(t, true),
        setAnimationLoop: (on) => { app.animation.loop = !!on; updateAnimationUi(); },
        setAnimationSpeed: (v) => { app.animation.speed = clamp(Number(v), 0.25, 2); updateAnimationUi(); },
        applyAnimationBodyPreset: (id) => applyAnimationBodyPreset(id),
        exportAnimatedGlb: async (variant = 'both') => {
          const clip = app.animation.clip;
          if (!clip) throw new Error('no animation clip loaded');
          await exportViaServer('glb', `animation=${encodeURIComponent(clip.animation_id)}&variant=${encodeURIComponent(variant)}`);
          return { animation_id: clip.animation_id, variant };
        },
        resetAnimationBind: () => resetAnimationBind(),
        getSocketProxyPositions: () => {
          if (!app.viewer?.socketProxies) return [];
          return [...app.viewer.socketProxies.meshes].map(([name, mesh]) => {
            mesh.updateMatrixWorld(true);
            const p = new THREE.Vector3().setFromMatrixPosition(mesh.matrixWorld);
            return { name, visible: mesh.visible, position: [p.x, p.y, p.z] };
          });
        },
        getRigViewState: () => ({
          active: rigIsActive(),
          selectedJoint: app.rigSelectedJoint,
          meshVisible: app.rigView.meshVisible,
          meshOpacity: app.rigView.meshOpacity,
          skeletonOption: app.rigView.skeletonVisible,
          skeletonVisible: !!(app.viewer?.rig?.group?.visible),
          namesOption: app.rigView.namesVisible,
          axesOption: app.rigView.axesVisible,
          axesVisible: !!(app.viewer?.rig?.axisLines?.visible),
          heatmapVisible: !!(rigIsActive() && app.rigView.heatmapVisible),
          heatmapBone: app.rigView.heatmapVisible ? app.rigSelectedJoint : null,
          socketProxiesOption: app.rigView.socketProxies,
          socketProxiesVisible: !!(rigIsActive() && app.rigView.socketProxies && app.viewer?.socketProxies?.group?.visible),
          socketProxyMeshCount: app.viewer?.socketProxies?.meshes?.size || 0,
          labelsHidden: $('rig-labels').hidden,
          labelCount: app.rigLabelEls.size,
          skeletonJointCount: app.lastRig?.joints?.length || 0,
          socketCount: app.lastRig?.sockets?.length || 0,
          weightCacheKeys: [...app.rigWeightCache.keys()],
          lastRigSkinMs: app.lastRig?.skin_ms ?? null,
          poseRotationCount: app.lastRig?.pose_rotation_count ?? null,
          unweightedVertices: app.lastRig?.weights_diagnostics?.unweighted_vertices ?? null,
          maxInfluences: app.lastRig?.weights_diagnostics?.max_influences ?? null,
          meshObjectVisible: !!app.viewer?.meshObject?.visible,
          materialOpacity: app.viewer?.materials?.[0]?.opacity ?? null,
          materialTransparent: !!app.viewer?.materials?.[0]?.transparent,
          materialWireframe: !!app.viewer?.materials?.[0]?.wireframe,
          selectedWeightsLabel: $('rig-selected-weights')?.textContent || '',
          selectedJointLabel: $('rig-selected-label')?.textContent || '',
          toolbarDisabled: !!$('rig-rot-x')?.disabled,
        }),
        getRigHeatmapStats: () => {
          const attr = app.viewer?.geometry?.attributes?.color;
          if (!attr) return null;
          let min = 1, max = 0, sum = 0;
          const seen = new Set();
          for (let i = 0; i < attr.array.length; i += 3) {
            const r = attr.array[i], g = attr.array[i + 1], b = attr.array[i + 2];
            max = Math.max(max, r, g, b);
            min = Math.min(min, r, g, b);
            sum += r + g + b;
            if (seen.size < 64) seen.add(`${r.toFixed(2)},${g.toFixed(2)},${b.toFixed(2)}`);
          }
          return { min, max, mean: sum / attr.array.length, distinctSample: seen.size };
        },
        getRigWeights: async (bone) => {
          const res = await fetch(`/api/rig/weights?bone=${encodeURIComponent(bone)}`);
          if (!res.ok) throw new Error(`rig weights HTTP ${res.status}`);
          return await res.json();
        },
        setRigEnabled: (enabled) => setRigEnabled(enabled),
        selectRigJoint: (name) => selectRigJoint(name),
        setRigJointRotation: (name, eulerDeg) => {
          if (!app.rigJointByName.has(name)) throw new Error(`unknown rig joint ${name}`);
          if (!app.state.rig) app.state.rig = defaultRigState();
          pushUndo();
          setRigPoseRotationRaw(name, eulerDeg, false);
        },
        applyRigPreset: (id) => applyRigPreset(id),
        resetRigPose: () => resetRigPose(),
        setRigViewOption: (key, value) => {
          if (!(key in app.rigView)) throw new Error(`unknown rig view option ${key}`);
          app.rigView[key] = value;
          if (key === 'heatmapVisible' && value) fetchRigWeights(app.rigSelectedJoint);
          const map = {
            meshVisible: 'rig-mesh-visible',
            skeletonVisible: 'rig-skeleton-visible',
            namesVisible: 'rig-names-visible',
            axesVisible: 'rig-axes-visible',
            heatmapVisible: 'rig-heatmap-visible',
          };
          const el = $(map[key]);
          if (el) el.checked = !!value;
          applyRigViewerState();
        },
        getLandmarks: async () => {
          const res = await fetch('/api/landmarks', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(app.state),
          });
          if (!res.ok) throw new Error(`landmarks HTTP ${res.status}`);
          return await res.json();
        },
        isReady: () => app.ready,
        waitForReady: () => readyPromise,
        waitForIdle: async () => {
          for (let i = 0; i < 400; i++) {
            if (!app.evalInFlight && !app.evalPending && app.latestRevision === app.appliedRevision) {
              flushDeferredUi();
              return true;
            }
            await new Promise((r) => setTimeout(r, 25));
          }
          return false;
        },
        setDetail: (id, value) => {
          const c = app.controlById.get(id);
          if (!c) throw new Error(`unknown control ${id}`);
          pushUndo();
          onSliderInput(c, value, false);
        },
        setMacro: (id, value) => {
          const c = app.macroById.get(id);
          if (!c) throw new Error(`unknown macro control ${id}`);
          pushUndo();
          onMacroInput(c, value, false);
        },
        setSkin: (hex) => setSkinColor(hex, true),
        setEyes: (hex) => setEyeColor(hex, true),
        setLook: (look) => setMaterialLook(look, true),
        setPart: (id, visible) => {
          const cb = app.partElements.get(id);
          if (!cb) throw new Error(`unknown preview part ${id}`);
          cb.checked = !!visible;
          onPartToggled(id, !!visible);
        },
        applyPresetDirect: (id, confirmReset = false) => applyPresetDirect(id, confirmReset),
        getEquipmentAuthoringState: () => {
          const sel = authoringSelected();
          const ea = app.equipmentAuthoring;
          return {
            selectedId: sel?.id || null,
            gizmoMode: ea.gizmoMode,
            overlay: ea.overlay,
            adjustment: sel ? (sel.inst.adjustment || { offset_m: [0,0,0], rotation_deg: [0,0,0], scale: 1 }) : null,
            attachmentMode: sel ? (sel.inst.attachment_mode || sel.contract.default_attachment_type) : null,
            attachmentParams: sel ? (sel.inst.attachment_params || { version: 1, mode_offsets: {} }) : null,
            gripMode: sel ? (sel.inst.grip_mode || 'procedural') : null,
            gripManualPose: sel ? (sel.inst.grip_manual_pose || { version: 1, joint_rotations_deg: {} }) : null,
            presetRef: sel ? (sel.inst.preset_ref || null) : null,
            activeDigit: ea.activeDigit,
            activeJoint: ea.activeJoint,
            report: sel?.report ? clone(sel.report) : null,
            claimsText: $('authoring-claims')?.textContent || '',
            ownerText: $('authoring-joint-owner')?.textContent || '',
            diagnosticsText: $('authoring-diagnostics')?.textContent || '',
            presetStatus: $('equipment-preset-status')?.textContent || '',
            presets: (ea.presets || []).map((p) => ({ preset_id: p.preset_id, preset_revision: p.preset_revision, name: p.name, equipment_id: p.item.equipment_id, mode: p.grip.mode })),
            gizmoScreen: ea.gizmoScreen ? clone(ea.gizmoScreen) : null,
            gizmoVisible: !!ea.gizmoGroup?.visible,
            overlayVisible: !!ea.overlayGroup?.visible,
          };
        },
        selectEquipment: (id) => {
          const asset = app.partAssets.get(id);
          if (!asset?.attachment?.equipment) return false;
          app.equipmentAuthoring.selectedId = id;
          app.equipmentAuthoring.activeJoint = null;
          refreshEquipmentAuthoringUi();
          return true;
        },
        getEquipmentScreenPoint: (id) => {
          const viewer = app.viewer;
          const report = equipmentReportFor(id);
          if (!viewer || !report?.handle_center_world_m || typeof THREE === 'undefined') return null;
          const camera = viewer.cam.ortho ? viewer.ortho : viewer.persp;
          const p = new THREE.Vector3(...authoringCanonVec(report.handle_center_world_m)).project(camera);
          const rect = viewer.canvas.getBoundingClientRect();
          return { x: (p.x * 0.5 + 0.5) * rect.width, y: (-p.y * 0.5 + 0.5) * rect.height, width: rect.width, height: rect.height };
        },
        refreshEquipmentAuthoring: () => { refreshEquipmentAuthoringUi(); return true; },
        loadEquipmentPresets: () => loadEquipmentPresets(),
        requestEvaluation: () => requestEvaluation(),
        setView: (name) => setView(name),
        frameFace: () => frameFace(),
        frameBody: () => frameBody(),
      };
    } catch (err) {
      showToast(`Character Studio failed to load: ${err.message}`, true);
      showWebglError(`Character Studio failed to load: ${err.message}`);
    }
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot);
  } else {
    boot();
  }
})();
