#!/usr/bin/env node
/* Animation Studio layered experiment verification:
 * - workspace load/interactions/no per-frame HTTP
 * - Rust/JS evaluator parity at demo + custom configs
 * - world-space foot/pelvis/root trajectory invariance (incl. root motion & body shapes)
 * - deterministic timeline scrubbing/looping/pausing/replay
 * - layered gesture/shield/interruption + equipment/shield proxy
 * - separate stage instrumentation
 * Writes local evidence JSON + screenshots; no source assets modified.
 */
const fs = require('fs');
const path = require('path');
const pw = require(process.env.PLAYWRIGHT_MODULE || '/home/zach/.bun/install/cache/playwright@1.59.1@@@1');
const BASE = process.env.CHARACTER_STUDIO_URL || 'http://127.0.0.1:8788';
const ROOT = process.env.LAS_ROOT || '/run/media/zach/Games/lantern-and-steel';
const CHROMIUM_PATH = process.env.CHROMIUM_PATH || '/home/zach/.cache/ms-playwright/chromium-1228/chrome-linux64/chrome';
const REVIEW = path.join(ROOT, 'art/lab/character-studio/out/review');
const PREVIEW = path.join(ROOT, 'art/preview/character-studio');
const TRACKED = path.join(ROOT, 'art/lab/character-studio/animation-studio-verification.json');
fs.mkdirSync(REVIEW, { recursive: true }); fs.mkdirSync(PREVIEW, { recursive: true });
const results = { checks: [], metrics: {} };
function check(name, cond, detail = '') {
  results.checks.push({ name, ok: !!cond, detail });
  if (!cond) throw new Error(`CHECK FAILED: ${name} ${detail}`);
  console.log('PASS', name, detail);
}
const clone = (v) => JSON.parse(JSON.stringify(v));
function maxDiff(a, b, idxs = null) {
  let m = 0; const n = idxs ? idxs.length : a.length;
  for (let i = 0; i < n; i++) { const k = idxs ? idxs[i] : i; m = Math.max(m, Math.abs(a[k] - b[k])); }
  return m;
}

async function main() {
  const browser = await pw.chromium.launch({
    headless: true, executablePath: CHROMIUM_PATH,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--use-gl=angle', '--use-angle=swiftshader', '--enable-webgl', '--ignore-gpu-blocklist'],
  });
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  const consoleErrors = [], requests = [];
  page.on('console', (m) => { if (m.type() === 'error') consoleErrors.push(m.text()); });
  page.on('pageerror', (e) => consoleErrors.push('PAGEERROR: ' + e.message + '\n' + (e.stack || '')));
  page.on('request', (r) => requests.push({ url: r.url(), method: r.method() }));
  await page.goto(BASE + '/animation-studio', { waitUntil: 'load' });
  await page.waitForFunction(() => window.animationStudio && window.animationStudio.isReady(), null, { timeout: 30000 });
  await page.waitForTimeout(300);
  check('Animation Studio workspace loads same-origin with no console/page errors',
    consoleErrors.length === 0 && requests.every((r) => r.url.startsWith(BASE)), JSON.stringify({ requests: requests.length, errs: consoleErrors }));

  // Workspace sections and demo payload.
  const layout = await page.evaluate(() => ({
    sections: ['studio-locomotion-section', 'studio-actions-section', 'studio-masks-section', 'studio-inspect-section', 'studio-equipment-section', 'studio-attention-section', 'studio-perf-section'].map((id) => !!document.getElementById(id)),
    timeline: !!document.getElementById('studio-timeline-range') && !!document.getElementById('studio-timeline-tracks'),
    attention: document.getElementById('studio-attention-section')?.textContent || '',
    payload: (() => { const p = window.animationStudio.getPayload(); return { scenario: p.scenario_id, clips: Object.keys(p.clips).sort(), events: p.config.events.map((e) => [e.id, e.priority, e.order, e.blend_mode]) }; })(),
    viewport: (() => { const r = document.getElementById('studio-viewport').getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height)]; })(),
  }));
  check('dedicated workspace has locomotion/actions/masks/timeline/inspection/equipment/attention-IK/performance sections',
    layout.sections.every(Boolean) && layout.timeline && layout.attention.includes('Enable procedural attention') && layout.attention.includes('Hand-relative contact IK') &&
    layout.payload.scenario === 'walk_gesture_shield_v1' &&
    ['manual_shield_raise_hold_lower_v1', 'manual_upper_gesture_reach_v1', 'mixamo_walking__in_place', 'mixamo_walking__root_motion'].every((c) => layout.payload.clips.includes(c)) &&
    layout.payload.events.length === 2 && layout.viewport[0] > 500 && layout.viewport[1] > 300,
    JSON.stringify(layout.payload));

  // Default masks must not include root/pelvis/legs; world-space foot trajectories verified below.
  const payload = await page.evaluate(() => window.animationStudio.getPayload());
  const jidx = (name) => payload.joints.indexOf(name);
  const forbidden = ['las_motion_root', 'mixamorig:Hips', 'mixamorig:LeftUpLeg', 'mixamorig:RightUpLeg', 'mixamorig:LeftLeg', 'mixamorig:RightLeg', 'mixamorig:LeftFoot', 'mixamorig:RightFoot', 'mixamorig:LeftToeBase', 'mixamorig:RightToeBase'];
  check('default upper-body masks leave root, pelvis and leg/foot bones unclaimed',
    payload.config.events.every((ev) => forbidden.every((n) => ev.mask[jidx(n)] === 0)),
    JSON.stringify(payload.config.events.map((ev) => ({ id: ev.id, nonzero: ev.mask.map((v, i) => v > 0 ? payload.joints[i] : null).filter(Boolean).length }))));

  // Instrumentation + no per-frame HTTP during playback.
  const beforePlayReqs = requests.length;
  await page.evaluate(() => window.animationStudio.setTimelineTime(3.85));
  await page.evaluate(() => window.animationStudio.setPlaying(true));
  await page.waitForTimeout(650);
  await page.evaluate(() => window.animationStudio.setPlaying(false));
  const playback = await page.evaluate(() => {
    const tl = window.animationStudio.getTimeline();
    const tA = tl.time;
    return { tl, tA, prof: window.animationStudio.getProfileStats() };
  });
  await page.waitForTimeout(180);
  const afterPause = await page.evaluate(() => ({ tl: window.animationStudio.getTimeline(), eval: window.animationStudio.getEvaluation() }));
  await page.waitForTimeout(180);
  const afterPause2 = await page.evaluate(() => ({ tl: window.animationStudio.getTimeline() }));
  const playRequests = requests.slice(beforePlayReqs).filter((r) => r.url.startsWith(BASE));
  check('local playback wraps when looping with zero per-frame HTTP requests',
    playback.tl.time < 3.0 && playback.tl.playing === false && playRequests.length === 0,
    JSON.stringify({ timeAfterWrap: playback.tl.time, requests: playRequests.length }));
  check('pause holds timeline time and composed evaluation steady',
    Math.abs(afterPause.tl.time - afterPause2.tl.time) < 1e-12 && afterPause.tl.playing === false,
    JSON.stringify({ t1: afterPause.tl.time, t2: afterPause2.tl.time }));
  const ks = ['clip_sampling', 'pose_composition', 'constraints', 'fk', 'skinning', 'socket_updates', 'total'];
  check('clip sampling, pose composition, FK, skinning and socket updates are timed separately every frame',
    ks.every((k) => playback.prof.stats[k] && Number.isFinite(playback.prof.stats[k].p50) && Number.isFinite(playback.prof.stats[k].p95)) &&
    ks.every((k) => Number.isFinite(playback.prof.current[k]) && playback.prof.current[k] >= 0) && playback.prof.frameCount > 5,
    JSON.stringify({ fps: playback.prof.fps, current: playback.prof.current, stats: playback.prof.stats }));

  // Rust/JS parity helper.
  async function parityAt(t, cfgOverride = null, attOverride = null, ikOverride = null, shieldOverride = null, extrasOverride = null, timelineOpts = null, actorFacingOverride = undefined) {
    return await page.evaluate(async ({ t, cfgOverride, attOverride, ikOverride, shieldOverride, extrasOverride, timelineOpts, actorFacingOverride }) => {
      const liveExtras = window.animationStudio.getParityExtras();
      const ex = extrasOverride || liveExtras;
      const actor = actorFacingOverride !== undefined ? actorFacingOverride : (ex.actor_facing || window.animationStudio.getActorFacingConfig());
      const jsExtras = { authoredClips: ex.authored_clips, contactCorrection: ex.contact_correction, equipment: ex.equipment, equipmentOverride: ex.equipment_override, attack: ex.attack || null, actorFacing: actor };
      const js = window.animationStudio.evaluateAtForParity(t, cfgOverride, attOverride, ikOverride, shieldOverride, jsExtras);
      const cfg = cfgOverride || window.animationStudio.getConfig();
      const st = window.animationStudio.getState();
      const tl = timelineOpts || { duration: 4.0, looped: true };
      const body = { state: st, timeline_time: t, config_override: cfg, timeline_duration_s: tl.duration, timeline_looped: tl.looped,
        authored_clips_override: ex.authored_clips, contact_correction_override: ex.contact_correction, equipment_override: ex.equipment_override };
      if (ex.attack) body.attack_override = ex.attack;
      if (attOverride) body.attention_override = attOverride;
      if (ikOverride) body.ik_override = ikOverride;
      if (shieldOverride) body.shield_target_override = shieldOverride;
      if (actor != null) body.actor_facing_override = actor;
      const r = await fetch('/api/studio/evaluate', {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body),
      });
      if (!r.ok) throw new Error('rust studio evaluate HTTP ' + r.status + ': ' + await r.text());
      const rust = await r.json();
      let maxQAngle = 0, maxT = 0, maxHead = 0, maxSock = 0, maxPos = 0, maxPart = 0, claimDiff = 0;
      for (let i = 0; i < js.composed.rotations.length; i++) {
        const a = js.composed.rotations[i], b = rust.composed.rotations[i];
        let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
        if (dot < 0) dot = -dot;
        maxQAngle = Math.max(maxQAngle, Math.acos(Math.min(1, dot)) * 2);
        for (let k = 0; k < 3; k++) maxT = Math.max(maxT, Math.abs(js.composed.translations[i][k] - rust.composed.translations[i][k]));
      }
      for (let i = 0; i < js.joint_heads.length; i++) for (let k = 0; k < 3; k++) maxHead = Math.max(maxHead, Math.abs(js.joint_heads[i][k] - rust.joint_heads[i][k]));
      for (const s of js.sockets) { const rs = rust.sockets.find((x) => x.name === s.name); for (let k = 0; k < 3; k++) maxSock = Math.max(maxSock, Math.abs(s.position[k] - rs.position[k])); }
      for (let i = 0; i < js.positions.length; i++) maxPos = Math.max(maxPos, Math.abs(js.positions[i] - rust.positions[i]));
      for (let i = 0; i < js.claims.length; i++) { if ((js.claims[i]?.layer_id || null) !== (rust.claims[i]?.layer_id || null)) claimDiff++; }
      let partCount = 0;
      for (const jp of (js.part_render_positions || [])) {
        const rp = (rust.modular_parts || []).find((p) => p.id === jp.id);
        if (!rp) continue; partCount++;
        const rpos = Array.isArray(rp.positions) ? rp.positions : [];
        const len = Math.min(jp.positions.length, rpos.length);
        if (len > 0) for (let i = 0; i < len; i++) maxPart = Math.max(maxPart, Math.abs(jp.positions[i] - rpos[i]));
      }
      const ja = js.attention || {}, ra = rust.attention || {};
      const jk = js.ik_contact || {}, rk = rust.ik_contact || {};
      const jst = js.shield_target || {}, rst = rust.shield_target || {};
      const vecDiff = (a, b) => {
        if (!a && !b) return 0;
        if (!a || !b || a.length !== b.length) return 999;
        let m = 0; for (let i = 0; i < a.length; i++) m = Math.max(m, Math.abs(a[i] - b[i]));
        return m;
      };
      const attListSame = (a, b) => JSON.stringify(a || []) === JSON.stringify(b || []);
      const attOk = ja.enabled === ra.enabled && ja.profile === ra.profile && ja.available === ra.available &&
        ja.clamped_to_cone === ra.clamped_to_cone && ja.clamped_to_limits === ra.clamped_to_limits && ja.deadzone === ra.deadzone &&
        attListSame(ja.applied_joints, ra.applied_joints) && attListSame(ja.skipped_claimed_joints, ra.skipped_claimed_joints) &&
        ja.note === ra.note && Math.abs(ja.yaw_deg - ra.yaw_deg) < 1e-6 && Math.abs(ja.pitch_deg - ra.pitch_deg) < 1e-6 &&
        Math.abs(ja.raw_angle_deg - ra.raw_angle_deg) < 1e-6 && vecDiff(ja.target_position, ra.target_position) < 1e-6;
      const qDiff = (a, b) => {
        if (!a && !b) return 0;
        if (!a || !b) return 999;
        const an = Math.hypot(...a) || 1, bn = Math.hypot(...b) || 1;
        let dot = 0; for (let i = 0; i < Math.min(a.length, b.length); i++) dot += (a[i] / an) * (b[i] / bn);
        return Math.acos(Math.min(1, Math.abs(dot))) * 2;
      };
      const numEq = (a, b, tol = 1e-5) => (a == null && b == null) || Math.abs((a ?? 0) - (b ?? 0)) < tol;
      const ikOk = jk.enabled === rk.enabled && jk.available === rk.available && jk.chain === rk.chain && jk.target_mode === rk.target_mode &&
        (jk.anchor_parent || null) === (rk.anchor_parent || null) && jk.reachable === rk.reachable && jk.clamped === rk.clamped &&
        attListSame(jk.applied_joints, rk.applied_joints) && attListSame(jk.skipped_claimed_joints, rk.skipped_claimed_joints) &&
        jk.note === rk.note && vecDiff(jk.target_position, rk.target_position) < 1e-5 && vecDiff(jk.wrist_position, rk.wrist_position) < 1e-5 &&
        numEq(jk.target_error_m, rk.target_error_m) && qDiff(jk.target_orientation_xyzw, rk.target_orientation_xyzw) < 1e-5 &&
        qDiff(jk.wrist_orientation_xyzw, rk.wrist_orientation_xyzw) < 1e-5 && numEq(jk.rotational_error_deg, rk.rotational_error_deg, 1e-4) &&
        jk.rotation_applied === rk.rotation_applied && (jk.rotation_clamped ?? null) === (rk.rotation_clamped ?? null);
      const shieldOk = jst.enabled === rst.enabled && jst.available === rst.available &&
        (jst.target_mode || '') === (rst.target_mode || '') && (jst.anchor_parent || null) === (rst.anchor_parent || null) &&
        jst.reachable === rst.reachable && jst.clamped === rst.clamped &&
        attListSame(jst.applied_joints, rst.applied_joints) && attListSame(jst.skipped_claimed_joints, rst.skipped_claimed_joints) &&
        jst.note === rst.note && vecDiff(jst.target_position, rst.target_position) < 1e-5 && vecDiff(jst.wrist_position, rst.wrist_position) < 1e-5 &&
        numEq(jst.target_error_m, rst.target_error_m) && vecDiff(jst.facing_target, rst.facing_target) < 1e-5 &&
        vecDiff(jst.blocking_normal, rst.blocking_normal) < 1e-5 && numEq(jst.rotational_error_deg, rst.rotational_error_deg, 1e-4) &&
        jst.rotation_applied === rst.rotation_applied && (jst.rotation_clamped ?? null) === (rst.rotation_clamped ?? null) &&
        qDiff(jst.equipment_orientation_delta_xyzw, rst.equipment_orientation_delta_xyzw) < 1e-5;
      const jau = js.authored || null, rau = rust.authored || null;
      let authoredOk = (jau === null) === (rau === null);
      if (jau && rau) {
        authoredOk = jau.clip_id === rau.clip_id && jau.event_id === rau.event_id &&
          Math.abs(jau.local_time_s - rau.local_time_s) < 1e-9 && jau.frame === rau.frame &&
          jau.nearest_keyframe_frame === rau.nearest_keyframe_frame && jau.label === rau.label &&
          jau.interpolation === rau.interpolation && jau.keyframe_count === rau.keyframe_count &&
          JSON.stringify(jau.contacts || {}) === JSON.stringify(rau.contacts || {}) &&
          (jau.right_hand === null) === (rau.right_hand === null) && (jau.left_shield === null) === (rau.left_shield === null);
        if (authoredOk && jau.right_hand && rau.right_hand) {
          authoredOk = jau.right_hand.note === rau.right_hand.note && vecDiff(jau.right_hand.wrist_position, rau.right_hand.wrist_position) < 1e-4 &&
            numEq(jau.right_hand.target_error_m, rau.right_hand.target_error_m, 1e-4) &&
            numEq(jau.right_hand.rotational_error_deg, rau.right_hand.rotational_error_deg, 1e-3) &&
            attListSame(jau.right_hand.applied_joints, rau.right_hand.applied_joints);
        }
        if (authoredOk && jau.left_shield && rau.left_shield) {
          authoredOk = jau.left_shield.note === rau.left_shield.note && vecDiff(jau.left_shield.wrist_position, rau.left_shield.wrist_position) < 1e-4 &&
            numEq(jau.left_shield.target_error_m, rau.left_shield.target_error_m, 1e-4) &&
            numEq(jau.left_shield.rotational_error_deg, rau.left_shield.rotational_error_deg, 1e-3) &&
            vecDiff(jau.left_shield.blocking_normal, rau.left_shield.blocking_normal) < 1e-4 &&
            attListSame(jau.left_shield.applied_joints, rau.left_shield.applied_joints);
        }
      }
      const jc = js.contact_correction || {}, rc = rust.contact_correction || {};
      let contactOk = jc.enabled === rc.enabled && jc.note === rc.note && vecDiff(jc.hips_offset_m, rc.hips_offset_m) < 1e-5 &&
        (jc.applied_feet || []).length === (rc.applied_feet || []).length;
      if (contactOk) {
        for (let i = 0; i < (jc.applied_feet || []).length; i++) {
          const a = jc.applied_feet[i], b = rc.applied_feet[i];
          contactOk = contactOk && a.foot === b.foot && a.marker_id === b.marker_id && a.applied === b.applied &&
            (a.skipped_claim || null) === (b.skipped_claim || null) && attListSame(a.applied_joints, b.applied_joints) &&
            vecDiff(a.after_toe_position, b.after_toe_position) < 1e-4 &&
            numEq(a.vertical_correction_m, b.vertical_correction_m, 1e-4) &&
            numEq(a.horizontal_correction_m, b.horizontal_correction_m, 1e-4) && a.clamped === b.clamped;
        }
      }
      const je = js.equipment || {}, re = rust.equipment || {};
      const proxyEq = (a, b) => a && b && a.name === b.name && a.socket === b.socket && a.visible === b.visible &&
        vecDiff(a.grip_local_translation, b.grip_local_translation) < 1e-9 && qDiff(a.grip_local_rotation_xyzw, b.grip_local_rotation_xyzw) < 1e-6 &&
        vecDiff(a.position, b.position) < 1e-4 && qDiff(a.orientation_xyzw, b.orientation_xyzw) < 1e-4 &&
        vecDiff(a.forward, b.forward) < 1e-4 && vecDiff(a.tip, b.tip) < 1e-4 && numEq(a.facing_error_deg, b.facing_error_deg, 1e-3);
      const equipmentOk = proxyEq(je.sword, re.sword) && proxyEq(je.shield, re.shield) && vecDiff(je.shield_facing_target, re.shield_facing_target) < 1e-5;
      const jat = js.attack || null, rat = rust.attack || null;
      let attackOk = (jat === null) === (rat === null);
      if (jat && rat) {
        attackOk = jat.attack_id === rat.attack_id && jat.status === rat.status && jat.source_clip_id === rat.source_clip_id &&
          numEq(jat.total_duration_s, rat.total_duration_s, 1e-9) && numEq(jat.baseline_duration_s, rat.baseline_duration_s, 1e-9) &&
          numEq(jat.attack_time_s, rat.attack_time_s, 1e-9) && numEq(jat.source_time_s, rat.source_time_s, 1e-9) &&
          numEq(jat.attack_frame, rat.attack_frame, 1e-6) && numEq(jat.source_frame, rat.source_frame, 1e-6) &&
          jat.segment_index === rat.segment_index && jat.segment_label === rat.segment_label &&
          jat.segment_role === rat.segment_role && numEq(jat.playback_speed, rat.playback_speed, 1e-9) &&
          jat.in_windup === rat.in_windup && jat.in_strike === rat.in_strike && jat.in_recovery === rat.in_recovery &&
          jat.can_cancel === rat.can_cancel && jat.canceled === rat.canceled && jat.events_enabled === rat.events_enabled &&
          jat.collision_eligible === rat.collision_eligible && jat.active_window_semantics === rat.active_window_semantics &&
          jat.collision_evaluation_implemented === rat.collision_evaluation_implemented &&
          (jat.segments || []).length === (rat.segments || []).length;
        if (attackOk) for (let i = 0; i < jat.segments.length; i++) {
          const a = jat.segments[i], b = rat.segments[i];
          attackOk = attackOk && a.index === b.index && a.marker_id === b.marker_id && a.role === b.role &&
            numEq(a.source_start_s, b.source_start_s, 1e-9) && numEq(a.source_end_s, b.source_end_s, 1e-9) &&
            numEq(a.attack_start_s, b.attack_start_s, 1e-9) && numEq(a.attack_end_s, b.attack_end_s, 1e-9) &&
            numEq(a.playback_speed, b.playback_speed, 1e-9);
        }
        const winKey = (ws) => (ws || []).map((w) => [w.id, w.active, +w.attack_start_s.toFixed(9), +w.attack_end_s.toFixed(9)]);
        attackOk = attackOk && JSON.stringify(winKey(jat.active_windows)) === JSON.stringify(winKey(rat.active_windows)) &&
          JSON.stringify(winKey(jat.cancel_windows)) === JSON.stringify(winKey(rat.cancel_windows)) &&
          JSON.stringify(winKey(jat.recovery_windows)) === JSON.stringify(winKey(rat.recovery_windows)) &&
          (jat.events || []).map((e) => [e.id, e.kind, e.one_shot, e.state, +e.source_time_s.toFixed(9), +e.attack_time_s.toFixed(9)]).join('|') ===
          (rat.events || []).map((e) => [e.id, e.kind, e.one_shot, e.state, +e.source_time_s.toFixed(9), +e.attack_time_s.toFixed(9)]).join('|') &&
          (jat.collision_shapes || []).length === (rat.collision_shapes || []).length &&
          (jat.collision_shapes || []).every((sh, i) => {
            const r = rat.collision_shapes[i];
            const worldOk = (sh.world_position === null) === (r.world_position === null) &&
              (sh.world_position === null || vecDiff(sh.world_position, r.world_position) < 1e-4) &&
              (sh.world_orientation_xyzw === null || qDiff(sh.world_orientation_xyzw, r.world_orientation_xyzw) < 1e-4);
            return sh.id === r.id && sh.enabled === r.enabled && sh.role === r.role && sh.shape_type === r.shape_type &&
              sh.attachment_kind === r.attachment_kind && (sh.socket || null) === (r.socket || null) &&
              vecDiff(sh.local_translation, r.local_translation) < 1e-9 && vecDiff(sh.dimensions_m, r.dimensions_m) < 1e-9 &&
              sh.event_mode === r.event_mode && sh.one_shot === r.one_shot && sh.solver_evaluated === false && r.solver_evaluated === false &&
              worldOk;
          }) &&
          (jat.target_shapes || []).length === (rat.target_shapes || []).length &&
          (jat.target_shapes || []).every((sh, i) => {
            const r = rat.target_shapes[i];
            return sh.id === r.id && sh.role === r.role && sh.shape_type === r.shape_type &&
              vecDiff(sh.dimensions_m, r.dimensions_m) < 1e-9 && vecDiff(sh.position, r.position) < 1e-4 &&
              qDiff(sh.orientation_xyzw, r.orientation_xyzw) < 1e-4;
          });
      }
      const angDiff = (a, b) => Math.abs((((Number(a ?? 0) - Number(b ?? 0)) % 360) + 540) % 360 - 180);
      const jd = js.directional || null, rd = rust.directional || null;
      let dirOk = (jd === null) === (rd === null);
      let dirDiff = 0;
      if (jd && rd) {
        dirOk = jd.family_id === rd.family_id && jd.mode === rd.mode && jd.status === rd.status &&
          jd.upper_override_clip === rd.upper_override_clip && jd.upper_override_applied === rd.upper_override_applied &&
          (jd.movement_frame || 'actor_local') === (rd.movement_frame || 'actor_local') &&
          attListSame(jd.weights.map((w) => [w.clip_id, w.angle_deg]), rd.weights.map((w) => [w.clip_id, w.angle_deg])) &&
          Math.abs(jd.phase_cycles - rd.phase_cycles) < 1e-9 && Math.abs(jd.distance_m - rd.distance_m) < 1e-6 &&
          Math.abs(jd.speed_m_s - rd.speed_m_s) < 1e-9 && angDiff(jd.direction_deg, rd.direction_deg) < 1e-6 &&
          Math.abs(jd.locomotion_weight - rd.locomotion_weight) < 1e-9 &&
          angDiff(jd.actor_yaw_deg, rd.actor_yaw_deg) < 1e-6 &&
          angDiff(jd.world_direction_deg, rd.world_direction_deg) < 1e-5;
        for (let i = 0; i < Math.min(jd.weights.length, rd.weights.length); i++) dirDiff = Math.max(dirDiff, Math.abs(jd.weights[i].weight - rd.weights[i].weight));
        for (let k = 0; k < 2; k++) dirDiff = Math.max(dirDiff, Math.abs(jd.velocity[k] - rd.velocity[k]));
        for (let k = 0; k < 2; k++) dirDiff = Math.max(dirDiff, Math.abs((jd.world_velocity?.[k] ?? 0) - (rd.world_velocity?.[k] ?? 0)));
        dirOk = dirOk && dirDiff < 1e-9;
      }
      const jaf = js.actor_facing || null, raf = rust.actor_facing || null;
      let actorOk = (jaf === null) === (raf === null);
      let actorDiff = 0;
      if (jaf && raf) {
        actorOk = jaf.enabled === raf.enabled && jaf.mode === raf.mode && jaf.turn_style === raf.turn_style &&
          jaf.target_source === raf.target_source && jaf.target_lost === raf.target_lost &&
          jaf.coincident_target === raf.coincident_target && jaf.movement_active === raf.movement_active &&
          jaf.movement_frame === raf.movement_frame && jaf.note === raf.note &&
          ((jaf.body_facing_target == null && raf.body_facing_target == null) || vecDiff(jaf.body_facing_target, raf.body_facing_target) < 1e-6) &&
          Math.abs(jaf.yaw_deg - raf.yaw_deg) < 1e-6 && Math.abs(jaf.desired_yaw_deg - raf.desired_yaw_deg) < 1e-6 &&
          Math.abs(jaf.yaw_delta_deg - raf.yaw_delta_deg) < 1e-6 && Math.abs(jaf.base_yaw_deg - raf.base_yaw_deg) < 1e-9 &&
          angDiff(jaf.movement_world_direction_deg, raf.movement_world_direction_deg) < 1e-5 &&
          qDiff(jaf.rotation_xyzw, raf.rotation_xyzw) < 1e-6 &&
          vecDiff(jaf.world_forward, raf.world_forward) < 1e-6 && vecDiff(jaf.world_right, raf.world_right) < 1e-6 &&
          vecDiff(jaf.actor_position, raf.actor_position) < 1e-6 &&
          vecDiff(jaf.movement_local_velocity, raf.movement_local_velocity) < 1e-6 &&
          vecDiff(jaf.movement_world_velocity, raf.movement_world_velocity) < 1e-6;
        actorDiff = Math.max(
          Math.abs(jaf.yaw_deg - raf.yaw_deg), Math.abs(raf.desired_yaw_deg - jaf.desired_yaw_deg),
          Math.abs(jaf.yaw_delta_deg - raf.yaw_delta_deg),
          vecDiff(jaf.movement_world_velocity, raf.movement_world_velocity) || 0);
      }
      return {
        jsTime: js.timeline_time_s, rustTime: rust.timeline_time_s,
        jsLoco: js.locomotion_time_s, rustLoco: rust.locomotion_time_s,
        maxQAngle, maxT, maxHead, maxSock, maxPos, maxPart, partCount, claimDiff, attOk, ikOk, shieldOk,
        authoredOk, attackOk, contactOk, equipmentOk, actorOk, actorDiff,
        dirOk, dirDiff, jsActorFacing: jaf, rustActorFacing: raf, jsDirectional: jd, rustDirectional: rd, jsAttack: jat, rustAttack: rat,
        jsAuthored: jau, rustAuthored: rau, jsContact: jc, rustContact: rc, jsEquipment: je, rustEquipment: re,
        jsShield: jst, rustShield: rst,
        jsAtt: ja, rustAtt: ra, jsIk: jk, rustIk: rk,
        jsActive: js.active_layers.map((l) => l.id), rustActive: rust.active_layers.map((l) => l.id),
        jsConflicts: js.conflicts.length, rustConflicts: rust.conflicts.length,
        jsPartLens: (js.part_render_positions || []).map((p) => [p.id, p.positions.length]),
        rustPartLens: (rust.modular_parts || []).filter((p) => p.visible).map((p) => [p.id, p.positions.length]),
        rustTimings: rust.timings_ms,
      };
    }, { t, cfgOverride, attOverride, ikOverride, shieldOverride, extrasOverride, timelineOpts, actorFacingOverride });
  }
  const parityTimes = [0.0, 0.25, 0.62, 0.98, 1.8, 2.85, 3.9, 4.62];
  const parityResults = [];
  for (const t of parityTimes) {
    const p = await parityAt(t);
    parityResults.push({ t, ...p });
    check(`Rust and browser evaluators agree at t=${t}`,
      Math.abs(p.jsTime - p.rustTime) < 1e-9 && Math.abs(p.jsLoco - p.rustLoco) < 1e-7 &&
      p.maxQAngle < 1e-6 && p.maxT < 1e-9 && p.maxHead < 1e-5 && p.maxSock < 1e-5 &&
      p.maxPos < 1e-4 && p.claimDiff === 0 && JSON.stringify(p.jsActive) === JSON.stringify(p.rustActive) &&
      p.jsConflicts === p.rustConflicts && p.partCount === p.jsPartLens.length &&
      p.maxPart < 1e-4 && p.attOk && p.ikOk && p.shieldOk && p.dirOk && p.authoredOk && p.attackOk && p.contactOk && p.equipmentOk,
      JSON.stringify({ q: p.maxQAngle, t: p.maxT, head: p.maxHead, sock: p.maxSock, pos: p.maxPos, part: p.maxPart, claimDiff: p.claimDiff, attOk: p.attOk, ikOk: p.ikOk, shieldOk: p.shieldOk, dirOk: p.dirOk, dirDiff: p.dirDiff, authoredOk: p.authoredOk, attackOk: p.attackOk, contactOk: p.contactOk, equipmentOk: p.equipmentOk, active: p.jsActive, partCount: p.partCount }));
  }
  results.metrics.parity = parityResults.map((p) => ({ t: p.t, maxQAngle: p.maxQAngle, maxT: p.maxT, maxHead: p.maxHead, maxSock: p.maxSock, maxPos: p.maxPos, maxPart: p.maxPart, jsActive: p.jsActive, jsConflicts: p.jsConflicts }));
  check('Rust /api/studio/evaluate reports separate stage timings',
    ['clip_sampling_ms', 'pose_composition_ms', 'constraints_ms', 'contact_correction_ms', 'equipment_ms', 'fk_ms', 'skinning_ms', 'socket_updates_ms', 'total_ms'].every((k) => Number.isFinite(parityResults[0].rustTimings[k])),
    JSON.stringify(parityResults[0].rustTimings));

  // Custom config parity: additive, deterministic priority tie, full-body suspend override.
  const baseConfig = await page.evaluate(() => window.animationStudio.getConfig());
  const additiveCfg = clone(baseConfig);
  additiveCfg.events[1].blend_mode = 'additive';
  additiveCfg.events[1].weight = 0.8;
  additiveCfg.events[1].priority = 30;
  const pAdd = await parityAt(1.8, additiveCfg);
  check('additive layer mode agrees between Rust and browser',
    pAdd.maxQAngle < 1e-6 && pAdd.maxPos < 1e-4 && pAdd.claimDiff === 0 && JSON.stringify(pAdd.jsActive) === JSON.stringify(pAdd.rustActive),
    JSON.stringify({ q: pAdd.maxQAngle, pos: pAdd.maxPos, active: pAdd.jsActive }));
  const tieCfg = clone(baseConfig);
  tieCfg.events[0].priority = 40; tieCfg.events[0].order = 5;
  tieCfg.events[1].priority = 40; tieCfg.events[1].order = 2;
  const tieResult = await page.evaluate((cfg) => {
    const r = window.animationStudio.evaluateAtForParity(0.98, cfg);
    return { spine2: r.claims[32].layer_id, conflicts: r.conflicts.length, active: r.active_layers.map((l) => l.id) };
  }, tieCfg);
  const pTie = await parityAt(0.98, tieCfg);
  check('equal-priority tie resolves deterministically by order and agrees with Rust',
    tieResult.spine2 === 'gesture' && pTie.maxQAngle < 1e-6 && pTie.claimDiff === 0 && pTie.jsConflicts === tieResult.conflicts,
    JSON.stringify(tieResult));
  const fullCfg = clone(baseConfig);
  fullCfg.events = [{
    ...clone(baseConfig.events[1]), id: 'full_body_test', start_time: 1.0, duration_s: 0.5,
    priority: 60, order: 10, mask: new Array(payload.joints.length).fill(1.0),
    blend_in_s: 0, blend_out_s: 0, interrupt_previous: false, interrupt_group: null,
    suspend_locomotion: true, allow_constraints: false,
  }];
  const pFull1 = await parityAt(1.25, fullCfg);
  const pFull2 = await parityAt(2.0, fullCfg);
  check('full-body override suspends locomotion phase, resumes without reset and agrees with Rust',
    Math.abs(pFull1.jsLoco - 1.0) < 1e-9 && Math.abs(pFull2.jsLoco - 1.5) < 1e-9 &&
    Math.abs(pFull1.rustLoco - 1.0) < 1e-9 && Math.abs(pFull2.rustLoco - 1.5) < 1e-9 &&
    pFull1.maxQAngle < 1e-6 && pFull2.maxQAngle < 1e-6 && pFull1.claimDiff === 0 && pFull2.claimDiff === 0,
    JSON.stringify({ loco1: [pFull1.jsLoco, pFull1.rustLoco], loco2: [pFull2.jsLoco, pFull2.rustLoco], q: [pFull1.maxQAngle, pFull2.maxQAngle] }));

  // World-space foot trajectories vs locomotion-only config (incl. root motion and body shapes).
  const baseOnly = clone(baseConfig); baseOnly.events = [];
  const legacyBase = clone(baseOnly); legacyBase.directional = null;
  const rootMotionCfg = clone(legacyBase); rootMotionCfg.locomotion_clip_id = 'mixamo_walking__root_motion';
  const rootMotionBase = clone(rootMotionCfg); rootMotionBase.events = [];
  const footChecks = await page.evaluate(({ baseConfig, baseOnly, legacyBase, rootMotionCfg, rootMotionBase }) => {
    const out = { times: {}, rootMotion: {}, rootMove: 0 };
    for (const t of [0.62, 0.98, 1.8, 2.85]) {
      const r = window.animationStudio.getCacheFootComparison(t, baseConfig, baseOnly);
      out.times[t] = r;
      if (r.jointMax > 1e-9 || r.skinMax > 1e-6 || r.checked < 200) throw new Error('foot drift at ' + t + ': ' + JSON.stringify(r));
    }
    for (const t of [0.5, 0.62, 0.98]) {
      const r = window.animationStudio.getCacheFootComparison(t, rootMotionCfg, rootMotionBase);
      out.rootMotion[t] = r;
      if (r.jointMax > 1e-9 || r.skinMax > 1e-6) throw new Error('root-motion foot drift at ' + t + ': ' + JSON.stringify(r));
    }
    // Confirm root-motion actually differs in world space from in-place at a non-wrap phase.
    const a = window.animationStudio.evaluateAtForParity(0.5, { ...legacyBase, locomotion_clip_id: 'mixamo_walking__root_motion' });
    const b = window.animationStudio.evaluateAtForParity(0.5, legacyBase);
    const ri = window.animationStudio.getPayload().joints.indexOf('las_motion_root');
    for (let k = 0; k < 3; k++) out.rootMove = Math.max(out.rootMove, Math.abs(a.joint_heads[ri][k] - b.joint_heads[ri][k]));
    return out;
  }, { baseConfig, baseOnly, legacyBase, rootMotionCfg, rootMotionBase });
  check('masked upper-body actions preserve world-space feet/root/pelvis (joints + lower-body skinned vertices) in place and root-motion variants',
    Object.values(footChecks.times).every((r) => r.jointMax < 1e-9 && r.skinMax < 1e-6) &&
    Object.values(footChecks.rootMotion).every((r) => r.jointMax < 1e-9 && r.skinMax < 1e-6) && footChecks.rootMove > 0.5,
    JSON.stringify({ inPlace: footChecks.times, rootMotion: footChecks.rootMotion, rootMove: footChecks.rootMove }));

  // Deterministic timeline: backward scrub, loop wrap, event replay.
  const determinism = await page.evaluate(() => {
    const cmp = (a, b) => {
      let mq = 0, mp = 0;
      for (let i = 0; i < a.composed.rotations.length; i++) for (let k = 0; k < 4; k++) mq = Math.max(mq, Math.abs(a.composed.rotations[i][k] - b.composed.rotations[i][k]));
      for (let i = 0; i < a.positions.length; i++) mp = Math.max(mp, Math.abs(a.positions[i] - b.positions[i]));
      let claimsSame = true;
      for (let i = 0; i < a.claims.length; i++) if ((a.claims[i]?.layer_id || null) !== (b.claims[i]?.layer_id || null)) claimsSame = false;
      return { mq, mp, claimsSame };
    };
    const a = window.animationStudio.evaluateAtForParity(0.62);
    const c = window.animationStudio.evaluateAtForParity(1.8);
    const d = window.animationStudio.evaluateAtForParity(0.98);
    const b = window.animationStudio.evaluateAtForParity(0.62);
    const backFwd = cmp(a, b);
    const loop1 = window.animationStudio.evaluateAtForParity(0.62);
    const loop2 = window.animationStudio.evaluateAtForParity(4.62);
    const loop3 = window.animationStudio.evaluateAtForParity(8.62);
    const loopCmp1 = cmp(loop1, loop2), loopCmp2 = cmp(loop1, loop3);
    const d2 = window.animationStudio.evaluateAtForParity(0.98);
    const replay = cmp(d, d2);
    return { backFwd, loopCmp1, loopCmp2, replay, mid: c.active_layers.map((l) => l.id), times: [a.timeline_time_s, loop2.timeline_time_s, loop3.timeline_time_s] };
  });
  check('scrubbing backward, replaying and timeline loop wrap are deterministic',
    determinism.backFwd.mq < 1e-12 && determinism.backFwd.mp < 1e-12 && determinism.backFwd.claimsSame &&
    determinism.loopCmp1.mq < 1e-9 && determinism.loopCmp1.mp < 1e-9 && determinism.loopCmp2.mq < 1e-9 &&
    determinism.replay.mq < 1e-12 && determinism.replay.mp < 1e-12 && determinism.replay.claimsSame,
    JSON.stringify(determinism));

  // UI scrub backward via timeline range, trigger/replay identical event start.
  await page.locator('#studio-timeline-range').evaluate((el) => { el.value = '0.98'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  const uiA = await page.evaluate(() => window.animationStudio.getComposedSummary());
  await page.locator('#studio-timeline-range').evaluate((el) => { el.value = '2.2'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#studio-timeline-range').evaluate((el) => { el.value = '0.98'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  const uiB = await page.evaluate(() => window.animationStudio.getComposedSummary());
  check('UI timeline scrub backward restores identical composed state',
    maxDiff(uiA.composed.rotations.flat(), uiB.composed.rotations.flat()) < 1e-12 &&
    uiA.claims.map((c) => c?.layer_id || null).join() === uiB.claims.map((c) => c?.layer_id || null).join(),
    JSON.stringify({ time: uiB.time, active: uiB.activeLayers.map((l) => l.id) }));

  await page.evaluate(() => window.animationStudio.setTimelineTime(0.3));
  const trigger1 = await page.evaluate(() => window.animationStudio.triggerEvent('gesture'));
  const ev1 = await page.evaluate(() => window.animationStudio.evaluateAtForParity(0.62));
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.3));
  const trigger2 = await page.evaluate(() => window.animationStudio.triggerEvent('gesture'));
  const ev2 = await page.evaluate(() => window.animationStudio.evaluateAtForParity(0.62));
  check('replaying identical trigger event at the same timeline time gives identical pose',
    Math.abs(trigger1 - 0.3) < 1e-9 && Math.abs(trigger2 - 0.3) < 1e-9 &&
    maxDiff(ev1.composed.rotations.flat(), ev2.composed.rotations.flat()) < 1e-12 &&
    ev1.active_layers.map((l) => l.id).join() === ev2.active_layers.map((l) => l.id).join(),
    JSON.stringify({ start: trigger1, active: ev1.active_layers.map((l) => l.id) }));
  // Restore demo configuration.
  await page.evaluate(() => { window.animationStudio.updateEvent('gesture', { start_time: 0.15 }); window.animationStudio.updateEvent('shield_guard', { start_time: 0.85 }); });

  // Layered demo phases + screenshots + records.
  await page.evaluate(() => { const t = document.getElementById('studio-toast'); if (t) t.style.display = 'none'; });
  async function shot(name, t, view = 'threeq') {
    await page.evaluate((t) => window.animationStudio.setTimelineTime(t), t);
    if (view) await page.click(`[data-studio-view="${view}"]`);
    await page.waitForTimeout(260);
    const file = path.join(REVIEW, `animation_studio_${name}.png`);
    await page.screenshot({ path: file });
    fs.copyFileSync(file, path.join(PREVIEW, `animation_studio_${name}.png`));
    return file;
  }
  const restSummary = await page.evaluate(() => { window.animationStudio.setTimelineTime(0); return window.animationStudio.getComposedSummary(); });
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.62));
  await shot('gesture', 0.62, 'threeq');
  const gesture = await page.evaluate(() => { const s = window.animationStudio.getComposedSummary(); const e = window.animationStudio.getEvaluation(); return { time: s.time, loco: s.locomotionTime, active: s.activeLayers.map((l) => l.id), rightArm: s.claims[window.animationStudio.getPayload().joints.indexOf('mixamorig:RightArm')]?.layer_id, shell: s.claims[window.animationStudio.getPayload().joints.indexOf('mixamorig:Spine2')]?.layer_id, part: s.partPositions, socket: s.sockets.find((x) => x.name === 'socket_shield.L'), shield: window.animationStudio.getShieldProxyTransform() }; });
  await shot('interrupt', 0.98, 'threeq');
  const interrupt = await page.evaluate(() => { const s = window.animationStudio.getComposedSummary(); const j = window.animationStudio.getPayload().joints; return { time: s.time, active: s.activeLayers.map((l) => [l.id, l.effective_envelope]), claims: { spine2: s.claims[j.indexOf('mixamorig:Spine2')]?.layer_id, rightArm: s.claims[j.indexOf('mixamorig:RightArm')]?.layer_id, leftArm: s.claims[j.indexOf('mixamorig:LeftArm')]?.layer_id }, conflicts: s.conflicts.map((c) => [c.joint, c.winner_layer]) }; });
  await shot('shield_hold', 1.8, 'threeq');
  const shieldHold = await page.evaluate(() => { const s = window.animationStudio.getComposedSummary(); const e = window.animationStudio.getEvaluation(); return { time: s.time, loco: s.locomotionTime, active: s.activeLayers.map((l) => l.id), socket: s.sockets.find((x) => x.name === 'socket_shield.L'), shield: window.animationStudio.getShieldProxyTransform(), part: s.partPositions }; });
  await shot('shield_lower', 2.85, 'threeq');
  const shieldLower = await page.evaluate(() => { const s = window.animationStudio.getComposedSummary(); return { time: s.time, active: s.activeLayers.map((l) => [l.id, l.effective_envelope]), socket: s.sockets.find((x) => x.name === 'socket_shield.L') }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(3.5));
  const between = await page.evaluate(() => { const s = window.animationStudio.getComposedSummary(); return { active: s.activeLayers.map((l) => l.id), loco: s.locomotionTime }; });
  const blouseRest = restSummary.partPositions.find((p) => p.id === 'cc0_elegant_blouse')?.positions || [];
  const blouseGesture = gesture.part.find((p) => p.id === 'cc0_elegant_blouse')?.positions || [];
  const blouseHold = shieldHold.part.find((p) => p.id === 'cc0_elegant_blouse')?.positions || [];
  const blouseMoved = maxDiff(blouseRest, blouseGesture);
  const blouseHoldVsGesture = maxDiff(blouseGesture, blouseHold);
  const sockRest = restSummary.sockets.find((x) => x.name === 'socket_shield.L').position;
  const sockHold = shieldHold.socket.position;
  const sockMove = Math.hypot(sockHold[0] - sockRest[0], sockHold[1] - sockRest[1], sockHold[2] - sockRest[2]);
  // Compare viewer proxy vs canonical socket transform: viewerPos = (-x, z, y).
  const proxyDiff = Math.max(
    Math.abs(shieldHold.shield.position[0] - (-sockHold[0])),
    Math.abs(shieldHold.shield.position[1] - sockHold[2]),
    Math.abs(shieldHold.shield.position[2] - sockHold[1]),
  );
  check('gesture layer overrides only its claimed bones during uninterrupted walking',
    gesture.active.length === 1 && gesture.active[0] === 'gesture' && gesture.rightArm === 'gesture' && gesture.loco > 0.5 && blouseMoved > 0.05,
    JSON.stringify({ time: gesture.time, loco: gesture.loco, active: gesture.active, rightArm: gesture.rightArm, blouseMoved }));
  check('shield guard interrupts the gesture smoothly and priority resolves overlapping Spine1/Spine2 claims',
    interrupt.active.map((x) => x[0]).join() === 'gesture,shield_guard' && interrupt.claims.spine2 === 'shield_guard' &&
    interrupt.claims.rightArm === 'gesture' && interrupt.claims.leftArm === 'shield_guard' && interrupt.conflicts.length === 2 &&
    Math.abs(interrupt.active[0][1] - 0.35) < 0.2,
    JSON.stringify(interrupt));
  check('shield raise/hold/lower follows socket_shield.L, moves the procedural proxy and deforms existing blouse',
    shieldHold.active.join() === 'shield_guard' && sockMove > 0.3 && shieldHold.shield.visible &&
    proxyDiff < 1e-5 && blouseHoldVsGesture > 0.02 && shieldLower.socket.position[2] < sockHold[2] - 0.05,
    JSON.stringify({ sockMove, proxyDiff, blouseHoldVsGesture, hookZ: sockHold[2], lowerZ: shieldLower.socket.position[2], shieldVisible: shieldHold.shield.visible }));
  check('actions release cleanly and return to base locomotion without resetting gait phase',
    between.active.length === 0 && Math.abs(between.loco - 3.5) < 1e-9,
    JSON.stringify(between));

  // ---------- Attention/focus + hand-relative contact IK ----------
  const defaultAtt = await page.evaluate(() => window.animationStudio.getAttentionConfig());
  const defaultIk = await page.evaluate(() => window.animationStudio.getIkConfig());
  const ikOff = { ...defaultIk, enabled: false };
  const attOff = { ...defaultAtt, enabled: false };
  await page.evaluate(({ att, ik }) => {
    window.animationStudio.setAttention(att);
    window.animationStudio.setIkContact(ik);
    window.animationStudio.setTimelineTime(0);
  }, { att: defaultAtt, ik: ikOff });
  const attStart = await page.evaluate(() => {
    const p = window.animationStudio.getPayload(); const j = p.joints.indexOf('mixamorig:Head');
    const e = window.animationStudio.getEvaluation();
    return { att: e.attention, gizmo: window.animationStudio.getAttentionGizmoTransform(), head: e.joint_heads[j],
      expectedGizmo: [-e.attention.target_position[0], e.attention.target_position[2], e.attention.target_position[1]] };
  });
  check('focus target gizmo is visible at the canonical target and attention aims upper-body chain',
    attStart.gizmo.visible && maxDiff(attStart.gizmo.position, attStart.expectedGizmo) < 1e-5 &&
    attStart.att.enabled && attStart.att.available && attStart.att.applied_joints.length === 4 &&
    Math.abs(attStart.att.yaw_deg) > 5 && attStart.att.skipped_claimed_joints.length === 0,
    JSON.stringify({ gizmo: attStart.gizmo, att: attStart.att }));
  await page.evaluate(() => { const t = document.getElementById('studio-toast'); if (t) t.style.display = 'none'; });
  await page.click('[data-studio-view="threeq"]');
  await page.waitForTimeout(260);
  await page.screenshot({ path: path.join(REVIEW, 'animation_studio_attention_target.png') });
  fs.copyFileSync(path.join(REVIEW, 'animation_studio_attention_target.png'), path.join(PREVIEW, 'animation_studio_attention_target.png'));

  // Gesture claims all attention joints and the right arm; attention/IK must not override it.
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.62));
  const attGesture = await page.evaluate(({ ik }) => {
    const e = window.animationStudio.getEvaluation();
    const withIk = window.animationStudio.solveLocalForParity(0.62, null, window.animationStudio.getAttentionConfig(), { ...ik, enabled: true });
    const noIk = window.animationStudio.solveLocalForParity(0.62, null, window.animationStudio.getAttentionConfig(), { ...ik, enabled: false });
    let poseDiff = 0; for (let i = 0; i < withIk.positions.length; i++) poseDiff = Math.max(poseDiff, Math.abs(withIk.positions[i] - noIk.positions[i]));
    return { att: e.attention, withIk: withIk.ik_contact, poseDiff, out: withIk.ik_contact.applied_joints.length };
  }, { ik: defaultIk });
  check('attention and hand IK respect gesture claims on spine/neck/head and right arm',
    attGesture.att.applied_joints.length === 0 && attGesture.att.skipped_claimed_joints.length === 4 &&
    attGesture.att.note.includes('claimed') && attGesture.withIk.applied_joints.length === 0 &&
    attGesture.withIk.skipped_claimed_joints.length === 3 && attGesture.poseDiff < 1e-12,
    JSON.stringify(attGesture));

  // Shield claims spine only: attention is partial (neck/head), IK contact reaches head-relative anchor.
  await page.evaluate(() => window.animationStudio.setTimelineTime(1.8));
  const attShield = await page.evaluate(() => window.animationStudio.getEvaluation().attention);
  check('attention skips spine claims during shield guard while aiming neck/head',
    attShield.applied_joints.join() === 'mixamorig:Neck,mixamorig:Head' &&
    attShield.skipped_claimed_joints.join() === 'mixamorig:Spine1,mixamorig:Spine2' &&
    Math.abs(attShield.yaw_deg) > 5,
    JSON.stringify(attShield));
  await page.evaluate((ik) => { window.animationStudio.setIkContact({ ...ik, enabled: true }); window.animationStudio.setTimelineTime(1.8); }, defaultIk);
  await page.evaluate(() => { const t = document.getElementById('studio-toast'); if (t) t.style.display = 'none'; });
  await page.click('[data-studio-view="threeq"]');
  await page.waitForTimeout(260);
  await page.screenshot({ path: path.join(REVIEW, 'animation_studio_shield_attention_ik.png') });
  fs.copyFileSync(path.join(REVIEW, 'animation_studio_shield_attention_ik.png'), path.join(PREVIEW, 'animation_studio_shield_attention_ik.png'));
  const ikHold = await page.evaluate(({ baseConfig, baseOnly }) => {
    const e = window.animationStudio.getEvaluation();
    const feet = window.animationStudio.getCacheFootComparison(1.8, baseConfig, baseOnly);
    const parts = window.animationStudio.getPartPositions();
    return { attention: e.attention, ik: e.ik_contact, feet, finite: e.positions.every(Number.isFinite),
      partFinite: parts.length > 0 && parts.every((p) => p.positions.length > 0 && p.positions.every(Number.isFinite)) };
  }, { baseConfig, baseOnly });
  const wristTargetDiff = ikHold.ik.wrist_position ? Math.hypot(...ikHold.ik.wrist_position.map((v, i) => v - ikHold.ik.target_position[i])) : 999;
  check('hand-relative contact IK reaches the head anchor during shield hold while neck/head attention remains active',
    ikHold.attention.applied_joints.join() === 'mixamorig:Neck,mixamorig:Head' &&
    ikHold.ik.enabled && ikHold.ik.available && ikHold.ik.applied_joints.join() === 'mixamorig:RightArm,mixamorig:RightForeArm' &&
    ikHold.ik.skipped_claimed_joints.length === 0 && ikHold.ik.reachable === true && ikHold.ik.clamped === false &&
    ikHold.ik.target_error_m < 1e-4 && wristTargetDiff < 1e-5 && ikHold.ik.anchor_parent === 'mixamorig:Head' &&
    ikHold.finite && ikHold.partFinite && ikHold.feet.jointMax < 1e-9 && ikHold.feet.skinMax < 1e-6,
    JSON.stringify({ ik: ikHold.ik, wristTargetDiff, feet: ikHold.feet }));

  // Parity with attention + IK (moving target, reaction delay, head/neck profile).
  const attAuto = { ...defaultAtt, auto_orbit: true, reaction_delay_s: 0.2, profile: 'head_neck', enabled: true };
  const pAttIk = await parityAt(1.8, baseConfig, attAuto, { ...defaultIk, enabled: true });
  check('Rust and browser agree with attention, moving focus target, reaction delay and hand IK',
    pAttIk.maxQAngle < 1e-6 && pAttIk.maxHead < 1e-5 && pAttIk.maxPos < 1e-4 && pAttIk.attOk && pAttIk.ikOk,
    JSON.stringify({ q: pAttIk.maxQAngle, head: pAttIk.maxHead, pos: pAttIk.maxPos, attOk: pAttIk.attOk, ikOk: pAttIk.ikOk }));
  const pAttAuto1 = await parityAt(0.62, baseConfig, attAuto, ikOff);
  const pAttAuto2 = await parityAt(4.62, baseConfig, attAuto, ikOff);
  const pAttNoDelay = await parityAt(0.62, baseConfig, { ...attAuto, reaction_delay_s: 0 }, ikOff);
  const targetDiffDelay = Math.hypot(...pAttAuto1.jsAtt.target_position.map((v, i) => v - pAttNoDelay.jsAtt.target_position[i]));
  const targetDiffLoop = Math.hypot(...pAttAuto1.jsAtt.target_position.map((v, i) => v - pAttAuto2.jsAtt.target_position[i]));
  check('moving focus target, reaction delay and loop wrap are deterministic and agree with Rust',
    targetDiffDelay > 0.03 && targetDiffLoop < 1e-9 && pAttAuto1.attOk && pAttAuto2.attOk &&
    pAttAuto1.maxQAngle < 1e-6 && pAttAuto2.maxQAngle < 1e-6,
    JSON.stringify({ targetDiffDelay, targetDiffLoop, t1: pAttAuto1.jsAtt.target_position, t2: pAttAuto2.jsAtt.target_position }));

  // Limits: dead zone, coincident target, cone/axis clamp, eyes-only unavailable.
  const neutralHead = await page.evaluate(({ att, ik }) => {
    const p = window.animationStudio.getPayload(); const j = p.joints.indexOf('mixamorig:Head');
    return window.animationStudio.evaluateAtForParity(0, null, att, ik).joint_heads[j];
  }, { att: attOff, ik: ikOff });
  const attDead = { ...defaultAtt, enabled: true, target: [neutralHead[0], neutralHead[1] + 0.6, neutralHead[2]] };
  const deadR = await page.evaluate(({ att, ik }) => window.animationStudio.evaluateAtForParity(0, null, att, ik), { att: attDead, ik: ikOff });
  check('target straight ahead enters dead zone and produces neutral attention',
    deadR.attention.deadzone === true && deadR.attention.applied_joints.length === 0 && Math.abs(deadR.attention.yaw_deg) < 1e-9,
    JSON.stringify(deadR.attention));
  const attCoincident = { ...defaultAtt, enabled: true, target: neutralHead.slice() };
  const coinR = await page.evaluate(({ att, ik }) => window.animationStudio.evaluateAtForParity(0, null, att, ik), { att: attCoincident, ik: ikOff });
  check('target coincident with head pivot returns safe neutral attention',
    coinR.attention.applied_joints.length === 0 && coinR.attention.note.includes('coincides') && coinR.attention.available === true,
    JSON.stringify(coinR.attention));
  const attBehind = { ...defaultAtt, enabled: true, target: [neutralHead[0] + 0.15, neutralHead[1] - 0.8, neutralHead[2] + 0.1] };
  const behindR = await page.evaluate(({ att, ik }) => window.animationStudio.evaluateAtForParity(0, null, att, ik), { att: attBehind, ik: ikOff });
  const pBehind = await parityAt(0, baseConfig, attBehind, ikOff);
  check('target behind character clamps to cone and per-axis limits deterministically, agreeing with Rust',
    behindR.attention.clamped_to_cone === true && behindR.attention.clamped_to_limits === true &&
    Math.abs(behindR.attention.yaw_deg) <= 70.0001 && Math.abs(behindR.attention.pitch_deg) <= 45.0001 &&
    behindR.attention.applied_joints.length === 4 && pBehind.attOk && pBehind.maxQAngle < 1e-6,
    JSON.stringify({ yaw: behindR.attention.yaw_deg, pitch: behindR.attention.pitch_deg, raw: behindR.attention.raw_angle_deg, flags: [behindR.attention.clamped_to_cone, behindR.attention.clamped_to_limits] }));
  const attEyes = { ...defaultAtt, enabled: true, profile: 'eyes_only' };
  const eyesR = await page.evaluate(({ att, ik }) => window.animationStudio.evaluateAtForParity(0, null, att, ik), { att: attEyes, ik: ikOff });
  const pEyes = await parityAt(0, baseConfig, attEyes, ikOff);
  check('eyes-only attention reports missing eye-bone coverage honestly without fabricating joints',
    eyesR.attention.available === false && eyesR.attention.applied_joints.length === 0 &&
    eyesR.attention.note.includes('no eye bones') && pEyes.attOk && pEyes.maxQAngle < 1e-6,
    JSON.stringify(eyesR.attention));
  const attHeadNeck = { ...defaultAtt, enabled: true, profile: 'head_neck' };
  const pHeadNeck = await parityAt(0, baseConfig, attHeadNeck, ikOff);
  check('head/neck attention profile applies only Neck+Head and agrees with Rust',
    pHeadNeck.jsAtt.applied_joints.join() === 'mixamorig:Neck,mixamorig:Head' && pHeadNeck.attOk && pHeadNeck.maxQAngle < 1e-6,
    JSON.stringify(pHeadNeck.jsAtt.applied_joints));

  // Out-of-reach IK clamps to reachable ray and reports the miss.
  const ikFar = { ...defaultIk, enabled: true, target_mode: 'world', world_target: [0.0, 2.5, 1.5], weight: 1.0 };
  const farIk = await page.evaluate(({ att, ik }) => window.animationStudio.evaluateAtForParity(0, null, att, ik), { att: attOff, ik: ikFar });
  const pFar = await parityAt(0, baseConfig, attOff, ikFar);
  check('out-of-reach hand IK clamps to reachable ray and reports error, agreeing with Rust',
    farIk.ik_contact.clamped === true && farIk.ik_contact.reachable === false &&
    farIk.ik_contact.target_error_m > 0.5 && pFar.ikOk && pFar.maxQAngle < 1e-6,
    JSON.stringify({ error: farIk.ik_contact.target_error_m, clamped: farIk.ik_contact.clamped, target: farIk.ik_contact.target_position, wrist: farIk.ik_contact.wrist_position }));

  // Enabling allow_constraints on the claiming layer lets IK/attention respond.
  await page.evaluate(() => window.animationStudio.updateEvent('gesture', { allow_constraints: true }));
  await page.evaluate((ik) => window.animationStudio.setIkContact({ ...ik, enabled: true }), defaultIk);
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.62));
  const allowR = await page.evaluate(() => {
    const e = window.animationStudio.getEvaluation();
    return { attention: e.attention, ik: e.ik_contact };
  });
  const pAllow = await parityAt(0.62, baseConfig, defaultAtt, { ...defaultIk, enabled: true });
  check('explicit allow_constraints on a claiming layer permits attention/IK with Rust parity',
    allowR.attention.applied_joints.length === 4 && allowR.ik.applied_joints.length === 2 &&
    pAllow.attOk && pAllow.ikOk && pAllow.maxQAngle < 1e-6,
    JSON.stringify({ att: allowR.attention.applied_joints, ik: allowR.ik.applied_joints, attOk: pAllow.attOk, ikOk: pAllow.ikOk }));
  await page.evaluate(() => window.animationStudio.updateEvent('gesture', { allow_constraints: false }));
  await page.evaluate(({ att, ik }) => { window.animationStudio.setAttention(att); window.animationStudio.setIkContact(ik); window.animationStudio.setTimelineTime(0); }, { att: defaultAtt, ik: ikOff });

  // Camera orbit/view changes never alter target placement or composed evaluation.
  const preView = await page.evaluate(() => ({ t: window.animationStudio.getAttentionConfig().target, gizmo: window.animationStudio.getAttentionGizmoTransform(), p: window.animationStudio.evaluateAtForParity(0.62) }));
  await page.click('[data-studio-view="side"]');
  await page.waitForTimeout(150);
  const postView = await page.evaluate(() => ({ t: window.animationStudio.getAttentionConfig().target, gizmo: window.animationStudio.getAttentionGizmoTransform(), p: window.animationStudio.evaluateAtForParity(0.62) }));
  check('focus target and composed pose are independent of camera view/orbit',
    maxDiff(preView.t, postView.t) < 1e-12 && maxDiff(preView.gizmo.position, postView.gizmo.position) < 1e-6 &&
    maxDiff(preView.p.composed.rotations.flat(), postView.p.composed.rotations.flat()) < 1e-12,
    JSON.stringify({ target: preView.t, gizmo: preView.gizmo.position }));
  results.metrics.attention_ik = { attStart, attGesture, attShield, ikHold, attAuto, behind: behindR.attention, eyes: eyesR.attention, allow: allowR, farIk: farIk.ik_contact };

  // ---------- Directional locomotion families, 360° controls, contacts & independent shield target ----------
  const dirMeta = await page.evaluate(() => {
    const p = window.animationStudio.getPayload();
    const c = window.animationStudio.getDirectionalConfig();
    return {
      clipSet: p.directional_clip_set,
      families: p.locomotion_families,
      templates: window.animationStudio.getDirectionalTemplates(),
      clipKeys: Object.keys(p.clips).filter((k) => k.startsWith('locomotion_walk_')).sort(),
      summaries: p.clip_summaries.filter((x) => x.kind === 'directional_derived').map((x) => ({ key: x.clip_key, label: x.label, variant: x.variant })),
      config: c,
      ui: {
        family: !!document.getElementById('loco-family') && document.getElementById('loco-family').options.length,
        mode: document.getElementById('loco-mode')?.value,
        dial: !!document.getElementById('movement-dial'),
        direction: !!document.getElementById('movement-direction'),
        speed: !!document.getElementById('movement-speed'),
        weights: document.getElementById('loco-weights')?.textContent || '',
        phase: document.getElementById('loco-phase')?.textContent || '',
        velocity: document.getElementById('loco-velocity')?.textContent || '',
        weapons: document.getElementById('loco-weapons')?.textContent || '',
        setStatus: document.getElementById('loco-set-status')?.textContent || '',
        status: document.getElementById('loco-status')?.textContent || '',
        sectionText: document.getElementById('studio-locomotion-section')?.textContent || '',
      },
    };
  });
  check('locomotion section exposes circular direction dial, speed control, family/mode selectors and placeholder provenance',
    dirMeta.config && dirMeta.config.mode === 'eight_directional' && dirMeta.config.family_id === 'civilian' &&
    dirMeta.ui.family === 5 && dirMeta.ui.mode === 'eight_directional' && dirMeta.ui.dial && dirMeta.ui.direction && dirMeta.ui.speed &&
    dirMeta.ui.setStatus.includes('derived_placeholder_validation') && dirMeta.ui.sectionText.includes('actual actor-local velocity') &&
    dirMeta.ui.sectionText.includes('Derived directional cycles for the old containment families are validation placeholders') &&
    dirMeta.ui.sectionText.includes('Shielded combat (authored)') &&
    dirMeta.clipSet.status === 'derived_placeholder_validation' && dirMeta.clipSet.clip_count === 8 &&
    dirMeta.clipKeys.length === 8 && dirMeta.summaries.length === 8 &&
    dirMeta.summaries.every((x) => x.label.includes('derived validation cycle')) &&
    dirMeta.families.map((f) => f.family_id).join() === 'civilian,shielded,two_handed,dual_wielding,shielded_combat' &&
    dirMeta.families.slice(0, 4).every((f) => f.status === 'derived_placeholder_validation' && f.modes.length === 2) &&
    dirMeta.families[4].status === 'original_authored_combat_locomotion_v1' && dirMeta.families[4].modes.join() === 'four_cardinal' &&
    dirMeta.templates.civilian && dirMeta.templates.civilian.four_cardinal.slots.length === 4 &&
    dirMeta.templates.shielded.eight_directional.upper_override?.clip_id === 'manual_family_shield_hold_v1' &&
    dirMeta.templates.two_handed.eight_directional.proxies.includes('staff_proxy') &&
    dirMeta.templates.dual_wielding.eight_directional.proxies.includes('dual_dagger_proxy') &&
    dirMeta.templates.shielded_combat.four_cardinal.slots.length === 4 && !dirMeta.templates.shielded_combat.eight_directional,
    JSON.stringify({ keys: dirMeta.clipKeys, families: dirMeta.families.map((f) => f.family_id), config: dirMeta.config }));

  // Circular dial pointer drag + numeric/speed input events (actor-local velocity independent of camera/gaze).
  await page.evaluate(() => { window.animationStudio.setMovementDirection(0); window.animationStudio.setMovementSpeed(1.2); window.animationStudio.setTimelineTime(0.37); });
  const dialBox = await page.locator('#movement-dial').boundingBox();
  const dcx = dialBox.x + dialBox.width / 2, dcy = dialBox.y + dialBox.height / 2;
  await page.mouse.move(dcx, dcy - 34);
  await page.mouse.down();
  await page.mouse.move(dcx + 34, dcy, { steps: 8 });
  await page.mouse.up();
  const afterDial = await page.evaluate(() => {
    const c = window.animationStudio.getDirectionalConfig();
    const d = window.animationStudio.getEvaluation().directional;
    return { cfg: c, d, arrow: document.getElementById('movement-dial-arrow').style.transform,
      readout: document.getElementById('movement-dir-readout').textContent,
      directionInput: document.getElementById('movement-direction').value,
      speedLabel: document.getElementById('movement-speed-label').textContent,
      weights: document.getElementById('loco-weights').textContent, phaseText: document.getElementById('loco-phase').textContent };
  });
  check('circular movement dial drag sets actor-local velocity direction continuously (right = 90°)',
    Math.abs(afterDial.d.direction_deg - 90) < 2.0 && Math.abs(afterDial.cfg.velocity[0] - 1.2) < 0.05 && Math.abs(afterDial.cfg.velocity[1]) < 0.05 &&
    afterDial.weights.includes('right') && afterDial.readout.includes('right') && afterDial.arrow.includes('rotate(') && afterDial.phaseText.includes('phase'),
    JSON.stringify({ velocity: afterDial.cfg.velocity, dir: afterDial.d.direction_deg, weights: afterDial.weights, arrow: afterDial.arrow, readout: afterDial.readout }));
  await page.locator('#movement-direction').evaluate((el) => { el.value = '225'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#movement-speed').evaluate((el) => { el.value = '0.9'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  const afterInputs = await page.evaluate(() => {
    const c = window.animationStudio.getDirectionalConfig();
    const d = window.animationStudio.getEvaluation().directional;
    return { cfg: c, d, speedLabel: document.getElementById('movement-speed-label').textContent,
      velText: document.getElementById('loco-velocity').textContent, sectionText: document.getElementById('studio-locomotion-section').textContent };
  });
  check('movement direction and speed input events drive integrated velocity and phase, independent of gaze/camera',
    Math.abs(afterInputs.d.direction_deg - 225) < 1e-6 && Math.abs(afterInputs.d.speed_m_s - 0.9) < 1e-9 &&
    Math.abs(afterInputs.cfg.velocity[0] - (-0.9 * Math.SQRT1_2)) < 1e-6 && Math.abs(afterInputs.cfg.velocity[1] - (-0.9 * Math.SQRT1_2)) < 1e-6 &&
    afterInputs.speedLabel.includes('0.90') && afterInputs.velText.includes('actor-local velocity') && afterInputs.sectionText.includes('90=right'),
    JSON.stringify({ dir: afterInputs.d.direction_deg, speed: afterInputs.d.speed_m_s, v: afterInputs.cfg.velocity, label: afterInputs.speedLabel }));

  // User-facing family/mode selectors (then reset to civilian/eight for subsequent API checks).
  await page.locator('#loco-family').selectOption('shielded');
  await page.locator('#loco-mode').selectOption('four_cardinal');
  const afterSelect = await page.evaluate(() => {
    const c = window.animationStudio.getDirectionalConfig();
    const d = window.animationStudio.getEvaluation().directional;
    return { family: c.family_id, mode: c.mode, slots: c.slots.length, proxies: c.proxies, override: c.upper_override?.clip_id, d };
  });
  check('family and directional-mode selectors swap templates while preserving actor-local velocity',
    afterSelect.family === 'shielded' && afterSelect.mode === 'four_cardinal' && afterSelect.slots === 4 &&
    afterSelect.proxies.includes('shield_proxy') && afterSelect.override === 'manual_family_shield_hold_v1' &&
    afterSelect.d.mode === 'four_cardinal' && Math.abs(afterSelect.d.direction_deg - 225) < 1e-6 &&
    Math.abs(afterSelect.d.speed_m_s - 0.9) < 1e-9 && afterSelect.d.weights.length === 2 &&
    Math.abs(afterSelect.d.weights.reduce((a, w) => a + w.weight, 0) - 1) < 1e-12,
    JSON.stringify(afterSelect));
  await page.evaluate(() => { window.animationStudio.setLocomotionFamily('civilian', 'eight_directional'); window.animationStudio.setMovementDirection(0); window.animationStudio.setMovementSpeed(1.2); });

  const templates = dirMeta.templates;
  const makeDirCfg = (base, family, mode, deg, speed, extra = {}) => {
    const cfg = clone(base);
    const tpl = clone(templates[family][mode]);
    cfg.directional = Object.assign({}, clone(cfg.directional), tpl, {
      velocity: [Math.sin(deg * Math.PI / 180) * speed, Math.cos(deg * Math.PI / 180) * speed],
      velocity_keys: [], velocity_interpolation: 'linear', phase_origin_cycles: 0, idle_blend_speed_m_s: 0.2,
    }, extra);
    return cfg;
  };
  const stride = dirMeta.clipSet.stride_length_m;
  const cycle = dirMeta.clipSet.cycle_duration_s;
  const matchSpeed = stride / cycle;

  // Cardinal validation first (4 clips) vs 8 clips at exact cardinals, plus blended sectors and Rust/JS parity.
  const cardinalParity = [];
  for (const deg of [0, 90, 180, 270]) {
    const cfg8 = makeDirCfg(baseConfig, 'civilian', 'eight_directional', deg, 1.3);
    const cfg4 = makeDirCfg(baseConfig, 'civilian', 'four_cardinal', deg, 1.3);
    const p = await parityAt(0.37, cfg8, attOff, ikOff);
    const both = await page.evaluate(({ cfg8, cfg4 }) => {
      const a = window.animationStudio.evaluateAtForParity(0.37, cfg8, window.animationStudio.getAttentionConfig(), { ...window.animationStudio.getIkConfig(), enabled: false });
      const b = window.animationStudio.evaluateAtForParity(0.37, cfg4, window.animationStudio.getAttentionConfig(), { ...window.animationStudio.getIkConfig(), enabled: false });
      const maxQ = Math.max(...a.composed.rotations.map((q, i) => {
        let dot = 0; for (let k = 0; k < 4; k++) dot += q[k] * b.composed.rotations[i][k];
        return Math.acos(Math.min(1, Math.abs(dot))) * 2;
      }));
      return { maxQ, w8: a.directional.weights.map((w) => [w.angle_deg, w.weight]), w4: b.directional.weights.map((w) => [w.angle_deg, w.weight]) };
    }, { cfg8, cfg4 });
    cardinalParity.push({ deg, maxQAngle: p.maxQAngle, dirOk: p.dirOk, both });
    check(`cardinal ${deg}° matches between 4-slot and 8-slot templates and Rust/JS agree`,
      p.maxQAngle < 1e-6 && p.dirOk && p.shieldOk && both.maxQ < 1e-6 &&
      both.w8.length === 1 && Math.abs(both.w8[0][0] - deg) < 1e-6 && Math.abs(both.w8[0][1] - 1) < 1e-12 &&
      both.w4.length === 1 && Math.abs(both.w4[0][0] - deg) < 1e-6 &&
      Math.abs(p.jsDirectional.phase_cycles - (1.3 * 0.37 / stride % 1)) < 1e-6 &&
      Math.abs(p.jsDirectional.phase_cycles - p.rustDirectional.phase_cycles) < 1e-9,
      JSON.stringify({ deg, w8: both.w8, w4: both.w4, dirDiff: p.dirDiff, phase: p.jsDirectional.phase_cycles }));
  }
  const blendParity = [];
  for (const deg of [22.5, 67.5, 135, 247.5, 315]) {
    const cfg = makeDirCfg(baseConfig, 'civilian', 'eight_directional', deg, 1.1);
    const p = await parityAt(0.37, cfg, attOff, ikOff);
    const d = p.jsDirectional;
    blendParity.push({ deg, weights: d.weights, maxQAngle: p.maxQAngle, dirDiff: p.dirDiff });
    check(`blended direction ${deg}° shares one gait phase across active slots and agrees with Rust`,
      p.maxQAngle < 1e-6 && p.dirOk && p.dirDiff < 1e-9 &&
      Math.abs(d.phase_cycles - ((1.1 * 0.37 / stride) % 1)) < 1e-6 &&
      d.weights.reduce((a, w) => a + w.weight, 0) > 0.999999 && d.weights.reduce((a, w) => a + w.weight, 0) < 1.000001 &&
      d.weights.length <= 2 && Math.abs(d.direction_deg - deg) < 1e-6,
      JSON.stringify({ deg, phase: d.phase_cycles, weights: d.weights, q: p.maxQAngle, dirDiff: p.dirDiff }));
  }
  check('directional clip metadata preserves shared cycle duration and stride length across template families',
    Math.abs(cycle - 29 / 30) < 1e-9 && Math.abs(stride - 1.46370554) < 1e-6 &&
    ['civilian', 'shielded', 'two_handed', 'dual_wielding'].every((f) => ['four_cardinal', 'eight_directional'].every((m) =>
      Math.abs(templates[f][m].stride_length_m - stride) < 1e-9 && templates[f][m].status === 'derived_placeholder_validation')),
    JSON.stringify({ cycle, stride }));

  // Angular wrap seam (359° ↔ 1°) and keyed speed/direction transitions.
  const cfg359 = makeDirCfg(baseConfig, 'civilian', 'eight_directional', 359, matchSpeed);
  const cfg1 = makeDirCfg(baseConfig, 'civilian', 'eight_directional', 1, matchSpeed);
  const p359 = await parityAt(0.31, cfg359, attOff, ikOff);
  const p1 = await parityAt(0.31, cfg1, attOff, ikOff);
  const wrapMetrics = await page.evaluate(({ cfg359, cfg1, attOff, ikOff }) => {
    const a = window.animationStudio.evaluateAtForParity(0.31, cfg359, attOff, ikOff);
    const b = window.animationStudio.evaluateAtForParity(0.31, cfg1, attOff, ikOff);
    let maxQ = 0;
    a.composed.rotations.forEach((q, i) => {
      const r = b.composed.rotations[i]; let dot = 0; for (let k = 0; k < 4; k++) dot += q[k] * r[k];
      maxQ = Math.max(maxQ, Math.acos(Math.min(1, Math.abs(dot))) * 2);
    });
    return { maxQ, wa: a.directional.weights, wb: b.directional.weights, phaseDiff: Math.abs(a.directional.phase_cycles - b.directional.phase_cycles) };
  }, { cfg359, cfg1, attOff, ikOff });
  check('360° wrap seam has continuous weights, phase and pose and agrees with Rust',
    p359.maxQAngle < 1e-6 && p1.maxQAngle < 1e-6 && p359.dirOk && p1.dirOk &&
    wrapMetrics.maxQ < 0.02 && wrapMetrics.phaseDiff < 1e-12 &&
    wrapMetrics.wa.some((w) => Math.abs(w.angle_deg - 315) < 1e-6) && wrapMetrics.wa.some((w) => Math.abs(w.angle_deg) < 1e-6) &&
    wrapMetrics.wb.some((w) => Math.abs(w.angle_deg) < 1e-6) && wrapMetrics.wb.some((w) => Math.abs(w.angle_deg - 45) < 1e-6),
    JSON.stringify({ maxQ: wrapMetrics.maxQ, wa: wrapMetrics.wa, wb: wrapMetrics.wb, q: [p359.maxQAngle, p1.maxQAngle], phaseDiff: wrapMetrics.phaseDiff }));

  const keyedCfg = makeDirCfg(baseConfig, 'civilian', 'eight_directional', 0, 0.8, {
    velocity_keys: [
      { time_s: 0, vx: 0, vy: 0.8 },
      { time_s: 0.5, vx: 0, vy: 1.6 },
      { time_s: 1.0, vx: 1.2, vy: 1.6 },
    ],
  });
  const pBefore = await parityAt(0.499, keyedCfg, attOff, ikOff);
  const pAfter = await parityAt(0.501, keyedCfg, attOff, ikOff);
  const expectedPhaseStep = ((0.8 + 0.8 * 0.998) + (0.8 + 0.8 * 1.002)) * 0.5 / stride * 0.002;
  const phaseStep = (pAfter.jsDirectional.phase_cycles - pBefore.jsDirectional.phase_cycles + 1) % 1;
  const pMid = await parityAt(0.75, keyedCfg, attOff, ikOff);
  const turnCfg = makeDirCfg(baseConfig, 'civilian', 'eight_directional', 0, matchSpeed, {
    velocity_keys: Array.from({ length: 81 }, (_, i) => {
      const tt = i * 0.05, a = (tt * 180) * Math.PI / 180;
      return { time_s: tt, vx: Math.sin(a) * matchSpeed, vy: Math.cos(a) * matchSpeed };
    }),
  });
  turnCfg.events = [];
  const turnMetrics = await page.evaluate(({ turnCfg, attOff, ikOff }) => {
    let prev = null, maxStep = 0, finite = true;
    for (let i = 1; i < 160; i++) {
      const r = window.animationStudio.evaluateAtForParity(i * 0.0125, turnCfg, attOff, ikOff);
      const qs = r.composed.rotations;
      if (!qs.flat().every(Number.isFinite)) finite = false;
      if (prev) qs.forEach((q, j) => {
        const p = prev[j]; let dot = 0; for (let k = 0; k < 4; k++) dot += q[k] * p[k];
        maxStep = Math.max(maxStep, Math.acos(Math.min(1, Math.abs(dot))) * 2);
      });
      prev = qs;
      if (!r.directional.weights.reduce((a, w) => a + w.weight, 0) || Math.abs(r.directional.weights.reduce((a, w) => a + w.weight, 0) - 1) > 1e-9) finite = false;
    }
    return { maxStep, finite };
  }, { turnCfg, attOff, ikOff });
  check('integrated actor-local velocity keeps phase continuous across speed keys and smooth 360° turns',
    Math.abs(phaseStep - expectedPhaseStep) < 2e-5 && pBefore.dirOk && pAfter.dirOk &&
    pMid.jsDirectional.direction_deg > 10 && pMid.jsDirectional.direction_deg < 25 && pMid.dirOk &&
    turnMetrics.finite && turnMetrics.maxStep < 0.25 &&
    pMid.maxQAngle < 1e-6 && pBefore.maxQAngle < 1e-6 && pAfter.maxQAngle < 1e-6,
    JSON.stringify({ phaseStep, expectedPhaseStep, midDir: pMid.jsDirectional.direction_deg, turnMaxStep: turnMetrics.maxStep }));

  // Contact stability + foot sliding metrics (forward matched stride speed, all 8 headings contact coverage).
  const footMetrics = await page.evaluate(({ baseConfig, templates, attOff, ikOff, stride, cycle, matchSpeed }) => {
    const p = window.animationStudio.getPayload();
    const j = p.joints;
    const left = j.indexOf('mixamorig:LeftToeBase'), right = j.indexOf('mixamorig:RightToeBase');
    const make = (deg) => {
      const cfg = JSON.parse(JSON.stringify(baseConfig));
      const tpl = JSON.parse(JSON.stringify(templates.civilian.eight_directional));
      Object.assign(cfg.directional, tpl, {
        velocity: [Math.sin(deg * Math.PI / 180) * matchSpeed, Math.cos(deg * Math.PI / 180) * matchSpeed],
        velocity_keys: [], velocity_interpolation: 'linear', phase_origin_cycles: 0, idle_blend_speed_m_s: 0.2,
      });
      cfg.events = [];
      return cfg;
    };
    const measure = (deg, nsamples) => {
      const cfg = make(deg);
      const dir = [Math.sin(deg * Math.PI / 180), Math.cos(deg * Math.PI / 180)];
      const samples = []; let minH = Infinity;
      for (let k = 0; k < nsamples; k++) {
        const t = k * cycle / nsamples;
        const r = window.animationStudio.evaluateAtForParity(t, cfg, attOff, ikOff);
        const l = r.joint_heads[left], rt = r.joint_heads[right];
        const h = Math.min(l[2], rt[2]); minH = Math.min(minH, h);
        samples.push({ dist: r.directional.distance_m, l, r: rt });
      }
      const thresh = minH + 0.03;
      let contactFrames = 0, stance = 0, slideSum = 0, slideN = 0;
      const prev = [null, null];
      for (const smp of samples) {
        const feet = [smp.l, smp.r]; let any = false;
        for (let side = 0; side < 2; side++) {
          const foot = feet[side];
          if (foot[2] <= thresh) {
            any = true; stance++;
            const adj = [foot[0] + dir[0] * smp.dist, foot[1] + dir[1] * smp.dist];
            if (prev[side]) { slideSum += Math.hypot(adj[0] - prev[side][0], adj[1] - prev[side][1]); slideN++; }
            prev[side] = adj;
          } else prev[side] = null;
        }
        if (any) contactFrames++;
      }
      return { deg, minHeight: minH, contactFrames, samples: nsamples, contactCoverage: contactFrames / nsamples,
        stanceSamples: stance, meanStanceSlidePerSample: slideSum / Math.max(1, slideN) };
    };
    const forward = measure(0, 60);
    const directions = [0, 45, 90, 135, 180, 225, 270, 315].map((d) => measure(d, 24));
    return { forward, directions };
  }, { baseConfig, templates, attOff, ikOff, stride, cycle, matchSpeed });
  check('foot contacts stay grounded through the cycle with bounded derived-forward stance sliding',
    footMetrics.forward.contactCoverage >= 0.98 && footMetrics.forward.meanStanceSlidePerSample < 0.02 &&
    footMetrics.directions.every((d) => d.contactCoverage >= 0.95) &&
    footMetrics.forward.stanceSamples >= 40,
    JSON.stringify({ forward: footMetrics.forward, coverage: footMetrics.directions.map((d) => [d.deg, +d.contactCoverage.toFixed(3)]), slide: footMetrics.directions.map((d) => [d.deg, +d.meanStanceSlidePerSample.toFixed(4)]) }));

  // Families: containment claims, upper-body action override, proxies, Rust/JS parity.
  const familyChecks = {};
  for (const fam of ['civilian', 'shielded', 'two_handed', 'dual_wielding']) {
    await page.evaluate((fam) => { window.animationStudio.setLocomotionFamily(fam, 'eight_directional'); window.animationStudio.setTimelineTime(0.0); }, fam);
    const f = await page.evaluate(() => {
      const e = window.animationStudio.getEvaluation();
      const j = window.animationStudio.getPayload().joints;
      const d = e.directional;
      return {
        family: d.family_id, mode: d.mode, status: d.status, overrideApplied: d.upper_override_applied,
        leftClaim: e.claims[j.indexOf('mixamorig:LeftArm')]?.layer_id || null,
        rightClaim: e.claims[j.indexOf('mixamorig:RightArm')]?.layer_id || null,
        leftPriority: e.claims[j.indexOf('mixamorig:LeftArm')]?.priority || null,
        active: e.active_layers.map((l) => l.id),
        proxiesVisible: window.animationStudio.getProxyTransforms(),
      };
    });
    familyChecks[fam] = f;
    if (fam === 'civilian') {
      check('civilian family leaves arms unclaimed and hides weapon proxies',
        f.family === 'civilian' && !f.overrideApplied && f.leftClaim === null && f.rightClaim === null &&
        !f.proxiesVisible.staff.visible && !f.proxiesVisible.daggerL.visible && !f.proxiesVisible.daggerR.visible,
        JSON.stringify(f));
    } else if (fam === 'shielded') {
      check('shielded family claims left arm at priority 10 with family layer and shield proxy',
        f.overrideApplied && f.leftClaim === 'family:shielded' && f.rightClaim === null && f.leftPriority === 10 &&
        f.active.includes('family:shielded') && !f.proxiesVisible.staff.visible,
        JSON.stringify(f));
    } else {
      check(`${fam} family claims both arms and displays procedural ${fam === 'two_handed' ? 'staff' : 'dual dagger'} proxy`,
        f.overrideApplied && f.leftClaim === `family:${fam}` && f.rightClaim === `family:${fam}` && f.leftPriority === 10 &&
        (fam === 'two_handed' ? f.proxiesVisible.staff.visible && !f.proxiesVisible.daggerL.visible
          : f.proxiesVisible.daggerL.visible && f.proxiesVisible.daggerR.visible && !f.proxiesVisible.staff.visible),
        JSON.stringify({ claims: [f.leftClaim, f.rightClaim], staff: f.proxiesVisible.staff.visible, daggers: [f.proxiesVisible.daggerL.visible, f.proxiesVisible.daggerR.visible] }));
    }
  }
  await page.evaluate(() => { window.animationStudio.setLocomotionFamily('two_handed', 'eight_directional'); window.animationStudio.setTimelineTime(0.62); });
  const famAction = await page.evaluate(() => {
    const e = window.animationStudio.getEvaluation();
    const j = window.animationStudio.getPayload().joints;
    return { claims: { right: e.claims[j.indexOf('mixamorig:RightArm')]?.layer_id, left: e.claims[j.indexOf('mixamorig:LeftArm')]?.layer_id },
      conflicts: e.conflicts.map((c) => [c.existing_layer, c.winner_layer]), active: e.active_layers.map((l) => l.id) };
  });
  const famCfg = makeDirCfg(baseConfig, 'two_handed', 'eight_directional', 0, 1.2);
  const pFam = await parityAt(0.62, famCfg, attOff, ikOff);
  check('upper-body gesture overrides two-handed family on its claimed right arm only and agrees with Rust',
    famAction.claims.right === 'gesture' && famAction.claims.left === 'family:two_handed' &&
    famAction.conflicts.some((c) => c[0] === 'family:two_handed' && c[1] === 'gesture') &&
    pFam.maxQAngle < 1e-6 && pFam.dirOk && pFam.claimDiff === 0 &&
    JSON.stringify(pFam.jsActive) === JSON.stringify(pFam.rustActive),
    JSON.stringify({ famAction, q: pFam.maxQAngle, dirOk: pFam.dirOk, claimDiff: pFam.claimDiff, active: pFam.jsActive }));

  // Independent gaze / right-hand contact IK / shield-hand target across sideways & diagonal movement.
  const defaultShield = await page.evaluate(() => window.animationStudio.getShieldTargetConfig());
  const shieldOn = { ...defaultShield, enabled: true, target_mode: 'world', world_target: [-0.40, 0.34, 1.16], weight: 1.0 };
  await page.evaluate(() => { window.animationStudio.setLocomotionFamily('civilian', 'eight_directional'); window.animationStudio.setMovementDirection(225); window.animationStudio.setMovementSpeed(1.2); });
  await page.evaluate((sh) => window.animationStudio.setShieldTarget(sh), shieldOn);
  await page.evaluate((ik) => window.animationStudio.setIkContact({ ...ik, enabled: true }), defaultIk);
  await page.evaluate((att) => window.animationStudio.setAttention({ ...att, enabled: true }), defaultAtt);
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.10));
  const indep = await page.evaluate(() => {
    const e = window.animationStudio.getEvaluation();
    const st = e.shield_target, ik = e.ik_contact, at = e.attention;
    const d = e.directional;
    return { d, at, ik, st, gizmo: window.animationStudio.getShieldTargetGizmoTransform(),
      attGizmo: window.animationStudio.getAttentionGizmoTransform(),
      expectedGizmo: st.target_position ? [-st.target_position[0], st.target_position[2], st.target_position[1]] : null,
      finite: e.positions.every(Number.isFinite), legs: e.joint_heads.every((p) => p.every(Number.isFinite)) };
  });
  check('independent gaze, right-hand contact IK and shield-hand target solve together during diagonal movement',
    Math.abs(indep.d.direction_deg - 225) < 1e-6 && indep.at.applied_joints.length === 4 &&
    indep.ik.enabled && indep.ik.applied_joints.length === 2 && indep.ik.target_error_m < 1e-4 &&
    indep.st.enabled && indep.st.available && indep.st.applied_joints.length === 2 && indep.st.target_error_m < 1e-4 &&
    indep.st.skipped_claimed_joints.length === 0 && indep.gizmo.visible && indep.attGizmo.visible &&
    maxDiff(indep.gizmo.position, indep.expectedGizmo) < 1e-6 && indep.finite && indep.legs,
    JSON.stringify({ dir: indep.d.direction_deg, att: indep.at.applied_joints, ikErr: indep.ik.target_error_m, shieldErr: indep.st.target_error_m, shieldTarget: indep.st.target_position, gizmo: indep.gizmo }));
  const indepCfg = makeDirCfg(baseConfig, 'civilian', 'eight_directional', 225, 1.2);
  indepCfg.events = [];
  const pIndep = await parityAt(0.10, indepCfg, { ...defaultAtt, enabled: true }, { ...defaultIk, enabled: true }, shieldOn);
  check('Rust and browser agree with independent shield target, hand IK and attention during diagonal movement',
    pIndep.maxQAngle < 1e-6 && pIndep.maxHead < 1e-5 && pIndep.maxPos < 1e-4 &&
    pIndep.attOk && pIndep.ikOk && pIndep.shieldOk && pIndep.dirOk,
    JSON.stringify({ q: pIndep.maxQAngle, pos: pIndep.maxPos, attOk: pIndep.attOk, ikOk: pIndep.ikOk, shieldOk: pIndep.shieldOk, dirOk: pIndep.dirOk }));

  // Claim independence: gesture blocks right IK/attention (left shield free); shield guard blocks shield target (right IK free).
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.62));
  const atGesture = await page.evaluate(() => { const e = window.animationStudio.getEvaluation(); return { att: e.attention, ik: e.ik_contact, st: e.shield_target }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(1.8));
  const atShield = await page.evaluate(() => { const e = window.animationStudio.getEvaluation(); return { att: e.attention, ik: e.ik_contact, st: e.shield_target }; });
  check('gaze, hand IK and shield target independently respect claims from upper-body actions',
    atGesture.att.applied_joints.length === 0 && atGesture.ik.applied_joints.length === 0 && atGesture.ik.skipped_claimed_joints.length === 3 &&
    atGesture.st.applied_joints.length === 2 && atGesture.st.target_error_m < 1e-4 &&
    atShield.att.applied_joints.join() === 'mixamorig:Neck,mixamorig:Head' &&
    atShield.st.applied_joints.length === 0 && atShield.st.skipped_claimed_joints.length === 3 &&
    atShield.ik.applied_joints.length === 2 && atShield.ik.target_error_m < 1e-4,
    JSON.stringify({ gesture: { att: atGesture.att.applied_joints, ik: atGesture.ik.skipped_claimed_joints, st: atGesture.st.applied_joints }, shield: { att: atShield.att.applied_joints, st: atShield.st.skipped_claimed_joints, ik: atShield.ik.applied_joints } }));
  // Screenshot with action layers muted so all independent targets visibly solve together.
  await page.evaluate(() => {
    window.animationStudio.setEventMuted('gesture', true);
    window.animationStudio.setEventMuted('shield_guard', true);
    window.animationStudio.setTimelineTime(0.62);
  });
  await page.click('[data-studio-view="threeq"]');
  await page.waitForTimeout(200);
  const shieldFile = path.join(REVIEW, 'animation_studio_independent_shield_target.png');
  await page.screenshot({ path: shieldFile });
  fs.copyFileSync(shieldFile, path.join(PREVIEW, 'animation_studio_independent_shield_target.png'));
  await page.evaluate(() => {
    window.animationStudio.setEventMuted('gesture', false);
    window.animationStudio.setEventMuted('shield_guard', false);
  });

  // Shielded family blocks shield target unless allow_constraints is enabled.
  const shieldedCfg = makeDirCfg(baseConfig, 'shielded', 'eight_directional', 45, 1.2);
  shieldedCfg.events = [];
  const blockedShield = await page.evaluate(async ({ cfg, att, ik, sh }) => {
    const r = await fetch('/api/studio/evaluate', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({
      state: window.animationStudio.getState(), timeline_time: 0.5, config_override: cfg, timeline_duration_s: 4.0, timeline_looped: true,
      attention_override: att, ik_override: ik, shield_target_override: sh }) });
    const rust = await r.json();
    const js = window.animationStudio.evaluateAtForParity(0.5, cfg, att, ik, sh);
    return { rustSkipped: rust.shield_target.skipped_claimed_joints, jsSkipped: js.shield_target.skipped_claimed_joints, jsApplied: js.shield_target.applied_joints };
  }, { cfg: shieldedCfg, att: attOff, ik: ikOff, sh: shieldOn });
  check('shielded family claims block shield target consistently in Rust and browser',
    blockedShield.rustSkipped.length === 3 && blockedShield.jsSkipped.length === 3 && blockedShield.jsApplied.length === 0,
    JSON.stringify(blockedShield));

  // Deterministic attention smoothing + angular continuity (no jump at orbit seam; scrub/loop parity).
  await page.evaluate((sh) => window.animationStudio.setShieldTarget({ ...sh, enabled: false }), defaultShield);
  const smoothCfg = clone(baseConfig); smoothCfg.events = [];
  const orbitRaw = { ...defaultAtt, enabled: true, auto_orbit: true, reaction_delay_s: 0.15, smoothing_tau_s: 0, smoothing_samples: 12, profile: 'upper_body' };
  const orbitSmooth = { ...orbitRaw, smoothing_tau_s: 0.18 };
  const smooth = await page.evaluate(({ cfg, raw, sm, ik }) => {
    const a0 = window.animationStudio.evaluateAtForParity(0.62, cfg, raw, ik);
    const a1 = window.animationStudio.evaluateAtForParity(0.62, cfg, sm, ik);
    const loop = window.animationStudio.evaluateAtForParity(4.62, cfg, sm, ik);
    const staticAtt = { ...sm, auto_orbit: false };
    const st = window.animationStudio.evaluateAtForParity(0.62, cfg, staticAtt, ik);
    let maxRaw = 0, maxSm = 0, prevR = null, prevS = null;
    for (let i = 0; i < 60; i++) {
      const t = i * 4 / 60;
      const r = window.animationStudio.evaluateAtForParity(t, cfg, raw, ik).attention.yaw_deg;
      const s = window.animationStudio.evaluateAtForParity(t, cfg, sm, ik).attention.yaw_deg;
      if (prevR != null) { maxRaw = Math.max(maxRaw, Math.abs(r - prevR)); maxSm = Math.max(maxSm, Math.abs(s - prevS)); }
      prevR = r; prevS = s;
    }
    let poseLoop = 0;
    a1.composed.rotations.forEach((q, i) => { for (let k = 0; k < 4; k++) poseLoop = Math.max(poseLoop, Math.abs(q[k] - loop.composed.rotations[i][k])); });
    return {
      rawTarget: a0.attention.target_position, smTarget: a1.attention.target_position,
      lag: Math.hypot(a1.attention.target_position[0] - a0.attention.target_position[0], a1.attention.target_position[1] - a0.attention.target_position[1]),
      rawApplied: a0.attention.smoothing_applied, smApplied: a1.attention.smoothing_applied,
      loopTargetDiff: Math.hypot(...a1.attention.target_position.map((v, i) => v - loop.attention.target_position[i])),
      poseLoop, maxRaw, maxSm, staticApplied: st.attention.smoothing_applied,
      staticTargetDiff: Math.max(...st.attention.target_position.map((v, i) => Math.abs(v - staticAtt.target[i]))),
    };
  }, { cfg: smoothCfg, raw: orbitRaw, sm: orbitSmooth, ik: ikOff });
  const pSmooth = await parityAt(0.62, smoothCfg, orbitSmooth, ikOff);
  const pSmoothLoop = await parityAt(4.62, smoothCfg, orbitSmooth, ikOff);
  check('attention smoothing is deterministic across loop/scrub, angularly continuous, and agrees with Rust',
    !smooth.rawApplied && smooth.smApplied && smooth.lag > 0.02 && smooth.loopTargetDiff < 1e-9 && smooth.poseLoop < 1e-9 &&
    smooth.maxRaw < 15 && smooth.maxSm < 15 && smooth.maxSm <= smooth.maxRaw + 0.5 &&
    !smooth.staticApplied && smooth.staticTargetDiff < 1e-12 &&
    pSmooth.attOk && pSmoothLoop.attOk && pSmooth.maxQAngle < 1e-6 && pSmoothLoop.maxQAngle < 1e-6 &&
    pSmooth.shieldOk && pSmooth.dirOk,
    JSON.stringify({ lag: smooth.lag, loopTargetDiff: smooth.loopTargetDiff, poseLoop: smooth.poseLoop, maxRaw: smooth.maxRaw, maxSm: smooth.maxSm, staticApplied: smooth.staticApplied, attOk: pSmooth.attOk, q: [pSmooth.maxQAngle, pSmoothLoop.maxQAngle] }));

  // Evaluation performance for directional + constraints path.
  const perf = await page.evaluate(({ cfg }) => {
    const times = [];
    for (let i = 0; i < 24; i++) {
      const t0 = performance.now();
      window.animationStudio.evaluateAtForParity(0.1 + i * 0.08, cfg, window.animationStudio.getAttentionConfig(), window.animationStudio.getIkConfig());
      times.push(performance.now() - t0);
    }
    times.sort((a, b) => a - b);
    const r = window.animationStudio.evaluateAtForParity(0.62, cfg, window.animationStudio.getAttentionConfig(), window.animationStudio.getIkConfig());
    return { p50: times[Math.floor(times.length * 0.5)], p95: times[Math.floor(times.length * 0.95)], timings: r.timings_ms };
  }, { cfg: makeDirCfg(baseConfig, 'shielded', 'eight_directional', 45, 1.2) });
  check('directional sampling + family override + attention/IK evaluation reports separate timings and bounded cost',
    ['clip_sampling', 'pose_composition', 'constraints', 'fk', 'skinning', 'socket_updates', 'total'].every((k) => Number.isFinite(perf.timings[k]) && perf.timings[k] >= 0) &&
    Number.isFinite(perf.p50) && perf.p50 < 120 && perf.p95 < 200,
    JSON.stringify(perf));

  // Directional screenshot for visual review, then restore defaults before remaining body/proxy checks.
  await page.evaluate(() => {
    window.animationStudio.setLocomotionFamily('shielded', 'eight_directional');
    window.animationStudio.setMovementDirection(45);
    window.animationStudio.setMovementSpeed(1.2);
    window.animationStudio.setTimelineTime(0.62);
    window.animationStudio.setShieldTarget({ enabled: false });
    window.animationStudio.setIkContact({ ...window.animationStudio.getIkConfig(), enabled: false });
  });
  await page.click('[data-studio-view="threeq"]');
  await page.waitForTimeout(240);
  const dirShot = path.join(REVIEW, 'animation_studio_directional_diagonal.png');
  await page.screenshot({ path: dirShot });
  fs.copyFileSync(dirShot, path.join(PREVIEW, 'animation_studio_directional_diagonal.png'));
  await page.evaluate(({ att, ik, sm }) => {
    window.animationStudio.setLocomotionFamily('civilian', 'eight_directional');
    window.animationStudio.setMovementDirection(0);
    window.animationStudio.setMovementSpeed(1.2);
    window.animationStudio.setTimelineTime(0);
    window.animationStudio.setAttention(att);
    window.animationStudio.setIkContact({ ...ik, enabled: false });
    window.animationStudio.setShieldTarget({ ...sm, enabled: false });
  }, { att: defaultAtt, ik: defaultIk, sm: defaultShield });

  results.metrics.directional = { meta: { clipSet: dirMeta.clipSet, families: dirMeta.families.map((f) => f.family_id) },
    afterDial: { velocity: afterDial.cfg.velocity, dir: afterDial.d.direction_deg, weights: afterDial.d.weights },
    cardinalParity, blendParity, wrap: wrapMetrics,
    keyed: { phaseStep, expectedPhaseStep, pBeforeDir: pBefore.dirDiff, pAfterDir: pAfter.dirDiff, turnMaxStep: turnMetrics.maxStep },
    feet: footMetrics, families: familyChecks, famAction,
    independent: { dir: indep.d, attention: indep.at, ik: indep.ik, shieldTarget: indep.st, gizmo: indep.gizmo },
    claims: { gesture: atGesture, shield: atShield, blockedShield },
    smoothing: smooth, performance: perf };

  // ---------- Manual animation authoring, equipment orientation, contact correction & sword attack ----------
  const authorUi = await page.evaluate(() => {
    const p = window.animationStudio.getPayload();
    const auth = p.authored_clips?.authored_sword_attack_v1;
    return {
      authSections: !!document.getElementById('studio-authoring-section') && !!document.getElementById('studio-equipment-pose-section'),
      elements: ['authoring-clip', 'authoring-preview-toggle', 'authoring-frame', 'authoring-keyframe', 'authoring-interpolation',
        'authoring-insert-key', 'authoring-duplicate-key', 'authoring-delete-key', 'authoring-undo-btn', 'authoring-redo-btn',
        'authoring-save-btn', 'authoring-reload-btn', 'authoring-fk-x', 'authoring-target', 'authoring-target-x',
        'authoring-contact-left', 'authoring-anchor-left', 'equipment-sword-tx', 'equipment-shield-rx', 'equipment-shield-facing-enabled',
        'contact-correction-enabled', 'contact-add-marker'].every((id) => !!document.getElementById(id)),
      clip: auth, clipSummary: p.clip_summaries.find((c) => c.clip_key === 'authored_sword_attack_v1'),
      clipKeys: p.clip_summaries.filter((c) => c.kind === 'authored_original').map((c) => c.clip_key),
      sourceText: document.getElementById('studio-authoring-section')?.textContent || '',
    };
  });
  check('Animation Studio exposes focused manual authoring, equipment orientation and contact-correction controls',
    authorUi.authSections && authorUi.elements &&
    authorUi.clip?.status === 'original_authored_validation' && authorUi.clip?.source === 'authored_in_animation_studio' &&
    authorUi.clipSummary?.kind === 'authored_original' && authorUi.clipKeys.includes('authored_sword_attack_v1') &&
    authorUi.sourceText.includes('Imported/source animations are never modified') &&
    authorUi.clip.keyframes.length === 6 &&
    authorUi.clip.keyframes.map((k) => k.label).join('|') === 'ready|windup peak|strike|follow-through|recovery|ready end' &&
    authorUi.clip.keyframes.map((k) => k.frame).join(',') === '0,8,14,18,24,30' &&
    ['windup', 'strike', 'recovery'].every((phase) => authorUi.clip.keyframes.some((k) => k.label.includes(phase))),
    JSON.stringify({ status: authorUi.clip?.status, labels: authorUi.clip?.keyframes.map((k) => k.label), summary: authorUi.clipSummary }));

  const previewState = await page.evaluate(() => {
    const api = window.animationStudio;
    api.enterAuthoringPreview('authored_sword_attack_v1');
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setAuthoringFrame(8);
    const tl = api.getTimeline();
    const cfg = api.getConfig();
    const st = api.getAuthoringState();
    const e = api.getEvaluation();
    api.setAuthoringFrame(14);
    const eStrike = api.getEvaluation();
    api.setAuthoringFrame(24);
    const eRecover = api.getEvaluation();
    return { tl, cfgEvents: cfg.events.map((ev) => ({ id: ev.id, clip_id: ev.clip_id, mask: ev.mask.length, suspend: ev.suspend_locomotion, priority: ev.priority })),
      st, e: { authored: e.authored, equip: e.equipment, contact: e.contact_correction, root: e.joint_heads[api.getPayload().joints.indexOf('las_motion_root')] },
      strike: { authored: eStrike.authored, equip: eStrike.equipment, contact: eStrike.contact_correction },
      recover: { authored: eRecover.authored, equip: eRecover.equipment, contact: eRecover.contact_correction } };
  });
  check('authoring preview applies the original sword attack as an independent keyed layer over preserved root policy',
    previewState.tl.authoringActive && previewState.tl.authoringClipId === 'authored_sword_attack_v1' &&
    Math.abs(previewState.tl.duration - 1.0) < 1e-9 && previewState.tl.loopedLocomotion === previewState.tl.loopedLocomotion &&
    previewState.cfgEvents.length === 1 && previewState.cfgEvents[0].clip_id === 'authored_sword_attack_v1' &&
    previewState.cfgEvents[0].mask === 66 && previewState.cfgEvents[0].suspend === true && previewState.cfgEvents[0].priority === 60 &&
    previewState.e.authored.clip_id === 'authored_sword_attack_v1' && previewState.e.authored.frame === 8 &&
    previewState.e.authored.label === 'windup peak' && previewState.e.authored.interpolation === 'smoothstep' &&
    previewState.strike.authored.frame === 14 && previewState.strike.authored.label === 'strike' && previewState.strike.authored.interpolation === 'linear' &&
    previewState.recover.authored.frame === 24 && previewState.recover.authored.label === 'recovery' &&
    Math.max(...previewState.e.root.map(Math.abs)) < 1e-9,
    JSON.stringify({ tl: previewState.tl, cfgEvents: previewState.cfgEvents, labels: [previewState.e.authored?.label, previewState.strike.authored?.label, previewState.recover.authored?.label], root: previewState.e.root }));

  // Viewport bone selection, anatomical-region selection and viewport IK gizmo drag.
  await page.evaluate(() => { window.animationStudio.setAuthoringFrame(8); });
  await page.click('[data-authoring-region="head"]');
  const regionSel = await page.evaluate(() => ({ joint: window.animationStudio.getSelectedJoint(), marker: window.animationStudio.getJointMarkerTransform() }));
  const clickPos = await page.evaluate(() => window.animationStudio.getJointScreenPosition('mixamorig:RightUpLeg'));
  await page.mouse.click(clickPos[0], clickPos[1]);
  await page.waitForTimeout(80);
  const picked = await page.evaluate(() => ({ joint: window.animationStudio.getSelectedJoint(), marker: window.animationStudio.getJointMarkerTransform() }));
  check('anatomical region buttons and viewport joint picking select individual bones with a visible marker',
    regionSel.joint === 'mixamorig:Head' && regionSel.marker?.visible &&
    picked.joint === 'mixamorig:RightUpLeg' && picked.marker?.visible,
    JSON.stringify({ regionSel, picked, clickPos }));

  await page.evaluate(() => { window.animationStudio.setAuthoringFrame(8); window.animationStudio.setAuthoringTargetName('right_hand'); });
  const wristBefore = await page.evaluate(() => ({
    target: window.animationStudio.getAuthoringState().keyframe.targets.right_hand.position.slice(),
    gizmo: window.animationStudio.getGizmoScreenPosition('wrist'),
  }));
  await page.mouse.move(wristBefore.gizmo[0], wristBefore.gizmo[1]);
  await page.mouse.down();
  await page.mouse.move(wristBefore.gizmo[0] + 18, wristBefore.gizmo[1] + 8, { steps: 5 });
  await page.mouse.up();
  const wristAfter = await page.evaluate(() => ({
    target: window.animationStudio.getAuthoringState().keyframe.targets.right_hand.position.slice(),
    authored: window.animationStudio.getEvaluation().authored.right_hand,
  }));
  await page.evaluate(() => window.animationStudio.undoAuthoring());
  const wristUndo = await page.evaluate(() => window.animationStudio.getAuthoringState().keyframe.targets.right_hand.position.slice());
  check('dragging the viewport wrist target gizmo edits the authored IK keyframe and undo restores it',
    wristBefore.gizmo && Math.hypot(...wristAfter.target.map((v, i) => v - wristBefore.target[i])) > 0.005 &&
    Math.hypot(...wristAfter.target.map((v, i) => v - wristAfter.authored.target_position[i])) < 1e-6 &&
    Math.hypot(...wristUndo.map((v, i) => v - wristBefore.target[i])) < 1e-9,
    JSON.stringify({ before: wristBefore.target, after: wristAfter.target, undo: wristUndo }));

  await page.evaluate(() => { window.animationStudio.setAuthoringFrame(8); window.animationStudio.setAuthoringTargetName('left_shield'); });
  const shieldBefore = await page.evaluate(() => ({
    target: window.animationStudio.getAuthoringState().keyframe.targets.left_shield.position.slice(),
    gizmo: window.animationStudio.getGizmoScreenPosition('shield'),
  }));
  await page.mouse.move(shieldBefore.gizmo[0], shieldBefore.gizmo[1]);
  await page.mouse.down();
  await page.mouse.move(shieldBefore.gizmo[0] - 16, shieldBefore.gizmo[1] + 7, { steps: 5 });
  await page.mouse.up();
  const shieldAfter = await page.evaluate(() => ({
    target: window.animationStudio.getAuthoringState().keyframe.targets.left_shield.position.slice(),
    authored: window.animationStudio.getEvaluation().authored.left_shield,
  }));
  await page.evaluate(() => window.animationStudio.undoAuthoring());
  const shieldUndo = await page.evaluate(() => window.animationStudio.getAuthoringState().keyframe.targets.left_shield.position.slice());
  check('dragging the viewport shield target gizmo edits the authored IK keyframe and undo restores it',
    shieldBefore.gizmo && Math.hypot(...shieldAfter.target.map((v, i) => v - shieldBefore.target[i])) > 0.005 &&
    Math.hypot(...shieldAfter.target.map((v, i) => v - shieldAfter.authored.target_position[i])) < 1e-6 &&
    Math.hypot(...shieldUndo.map((v, i) => v - shieldBefore.target[i])) < 1e-9,
    JSON.stringify({ before: shieldBefore.target, after: shieldAfter.target, undo: shieldUndo }));

  // IK orientation, shield facing, equipment proxies and contact correction on the authored strike/windup/recovery.
  const attackEval = previewState.strike;
  const shieldTargetVec = attackEval.equip.shield_facing_target;
  const shieldNormal = attackEval.equip.shield.forward;
  const shieldPos = attackEval.equip.shield.position;
  const desiredShield = [shieldTargetVec[0] - shieldPos[0], shieldTargetVec[1] - shieldPos[1], shieldTargetVec[2] - shieldPos[2]];
  const desiredLen = Math.hypot(...desiredShield);
  const shieldDot = (shieldNormal[0] * desiredShield[0] + shieldNormal[1] * desiredShield[1] + shieldNormal[2] * desiredShield[2]) / desiredLen;
  const authoredFeet = attackEval.contact.applied_feet;
  check('authored sword attack solves positional and rotational wrist/shield targets with procedural sword and shield equipment',
    attackEval.authored.right_hand.enabled && attackEval.authored.right_hand.target_error_m < 1e-4 &&
    attackEval.authored.right_hand.rotational_error_deg < 0.1 &&
    attackEval.authored.left_shield.enabled && attackEval.authored.left_shield.target_error_m < 1e-4 &&
    attackEval.authored.left_shield.rotational_error_deg < 0.1 && attackEval.authored.left_shield.rotation_clamped === false &&
    attackEval.contact.enabled && authoredFeet.length === 2 && authoredFeet.every((f) => f.applied && Math.abs(f.after_toe_position[2]) < 0.01) &&
    Math.abs(attackEval.contact.hips_offset_m[2]) > 0.005 && Math.abs(attackEval.contact.hips_offset_m[2]) <= 0.15 &&
    attackEval.equip.sword.visible && attackEval.equip.sword.tip && attackEval.equip.sword.tip.every(Number.isFinite) &&
    attackEval.equip.shield.visible && attackEval.equip.shield.facing_error_deg < 0.1 && shieldDot > 0.999999 &&
    Math.abs(shieldTargetVec[0] - 0.12) < 1e-9 && Math.abs(shieldTargetVec[1] - 0.68) < 1e-9,
    JSON.stringify({ right: { pos: attackEval.authored.right_hand.target_error_m, rot: attackEval.authored.right_hand.rotational_error_deg },
      shield: { pos: attackEval.authored.left_shield.target_error_m, rot: attackEval.authored.left_shield.rotational_error_deg, equipErr: attackEval.equip.shield.facing_error_deg },
      feet: authoredFeet.map((f) => [f.foot, f.after_toe_position[2], f.applied]), hips: attackEval.contact.hips_offset_m }));

  const pAttack14 = await parityAt(14 / 30, null, attOff, ikOff, null, null, { duration: 1.0, looped: false });
  const pAttack24 = await parityAt(24 / 30, null, attOff, ikOff, null, null, { duration: 1.0, looped: false });
  check('Rust and browser agree on authored targets, contact correction, equipment transforms and poses',
    pAttack14.maxQAngle < 1e-6 && pAttack14.maxHead < 1e-5 && pAttack14.maxPos < 1e-4 &&
    pAttack14.authoredOk && pAttack14.contactOk && pAttack14.equipmentOk &&
    pAttack24.maxQAngle < 1e-6 && pAttack24.authoredOk && pAttack24.contactOk && pAttack24.equipmentOk,
    JSON.stringify({ q14: pAttack14.maxQAngle, head14: pAttack14.maxHead, pos14: pAttack14.maxPos,
      ok14: [pAttack14.authoredOk, pAttack14.contactOk, pAttack14.equipmentOk],
      ok24: [pAttack24.authoredOk, pAttack24.contactOk, pAttack24.equipmentOk],
      equip14: [pAttack14.jsEquipment.sword.position, pAttack14.rustEquipment.sword.position] }));

  // Frame stepping via real controls.
  await page.evaluate(() => window.animationStudio.setAuthoringFrame(8));
  await page.click('#authoring-next-frame');
  const stepState = await page.evaluate(() => ({ frame: window.animationStudio.getAuthoringState().frame, tl: window.animationStudio.getTimeline(),
    label: document.getElementById('authoring-frame-label').textContent }));
  await page.locator('#authoring-frame').evaluate((el) => { el.value = '14'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  const scrubState = await page.evaluate(() => ({ frame: window.animationStudio.getAuthoringState().frame, t: window.animationStudio.getTimeline().time,
    label: document.getElementById('authoring-frame-label').textContent }));
  check('authoring frame step and scrub controls move deterministically to integer frames',
    stepState.frame === 9 && Math.abs(stepState.tl.time - 9 / 30) < 1e-9 && stepState.label.includes('9 / 30') &&
    scrubState.frame === 14 && Math.abs(scrubState.t - 14 / 30) < 1e-9 && scrubState.label.includes('14 / 30'),
    JSON.stringify({ stepState, scrubState }));

  // Keyframe insert/copy/delete + local FK edit + undo/redo.
  const fkEdit = await page.evaluate(() => {
    const api = window.animationStudio;
    const spine = api.getPayload().joints.indexOf('mixamorig:Spine2');
    api.setAuthoringFrame(14);
    const before = api.getAuthoringState().keyframe.rotations[spine].slice();
    const beforePose = api.evaluateAtForParity(14 / 30, null, api.getAttentionConfig(), { ...api.getIkConfig(), enabled: false }, null, null).composed.rotations[spine].slice();
    api.setSelectedJoint('mixamorig:Spine2');
    api.setAuthoringLocalRotation([34, 21, 7]);
    const edited = api.getAuthoringState().keyframe.rotations[spine].slice();
    const editedPose = api.evaluateAtForParity(14 / 30, null, api.getAttentionConfig(), { ...api.getIkConfig(), enabled: false }, null, null).composed.rotations[spine].slice();
    const undone = api.undoAuthoring();
    const afterUndo = api.getAuthoringState().keyframe.rotations[spine].slice();
    const redone = api.redoAuthoring();
    const afterRedo = api.getAuthoringState().keyframe.rotations[spine].slice();
    api.setAuthoringFrame(10);
    const k10 = api.insertAuthoringKeyframe();
    const countAfterInsert = api.getAuthoringState().keyframeCount;
    api.duplicateAuthoringKeyframe();
    const dupState = api.getAuthoringState();
    const dupFrame = dupState.frame;
    const countAfterDup = dupState.keyframeCount;
    api.setAuthoringFrame(11); api.deleteAuthoringKeyframe();
    const countAfterDelDup = api.getAuthoringState().keyframeCount;
    api.setAuthoringFrame(10); api.deleteAuthoringKeyframe();
    const countAfterDel10 = api.getAuthoringState().keyframeCount;
    return { before, edited, editedPose, beforePose, undone, redone, afterUndo, afterRedo,
      k10Frame: k10?.frame, countAfterInsert, dupFrame, countAfterDup, countAfterDelDup, countAfterDel10,
      maxUndoDiff: Math.max(...before.map((v, i) => Math.abs(v - afterUndo[i]))),
      maxRedoDiff: Math.max(...edited.map((v, i) => Math.abs(v - afterRedo[i]))),
      poseChanged: Math.max(...beforePose.map((v, i) => Math.abs(v - editedPose[i]))) };
  });
  check('keyframes can be inserted, duplicated, deleted and locally FK-edited with deterministic undo/redo',
    fkEdit.k10Frame === 10 && fkEdit.countAfterInsert === 7 && fkEdit.dupFrame === 11 && fkEdit.countAfterDup === 8 &&
    fkEdit.countAfterDelDup === 7 && fkEdit.countAfterDel10 === 6 &&
    fkEdit.undone && fkEdit.redone && fkEdit.maxUndoDiff < 1e-12 && fkEdit.maxRedoDiff < 1e-12 &&
    fkEdit.poseChanged > 0.01,
    JSON.stringify({ counts: [fkEdit.countAfterInsert, fkEdit.countAfterDup, fkEdit.countAfterDelDup, fkEdit.countAfterDel10],
      undoDiff: fkEdit.maxUndoDiff, redoDiff: fkEdit.maxRedoDiff, poseChanged: fkEdit.poseChanged }));

  // Interpolation mode changes sampled segment.
  const interp = await page.evaluate(() => {
    const api = window.animationStudio;
    api.setAuthoringFrame(14);
    const atKey14 = api.evaluateAtForParity(14 / 30, null, api.getAttentionConfig(), { ...api.getIkConfig(), enabled: false }, null, null).composed.rotations;
    api.setAuthoringKeyframeField('interpolation', 'step');
    const step16 = api.evaluateAtForParity(16 / 30, null, api.getAttentionConfig(), { ...api.getIkConfig(), enabled: false }, null, null).composed.rotations;
    api.setAuthoringKeyframeField('interpolation', 'linear');
    const linear16 = api.evaluateAtForParity(16 / 30, null, api.getAttentionConfig(), { ...api.getIkConfig(), enabled: false }, null, null).composed.rotations;
    let stepMax = 0, linearDiff = 0;
    for (let i = 0; i < atKey14.length; i++) for (let k = 0; k < 4; k++) {
      stepMax = Math.max(stepMax, Math.abs(step16[i][k] - atKey14[i][k]));
      linearDiff = Math.max(linearDiff, Math.abs(linear16[i][k] - atKey14[i][k]));
    }
    api.setAuthoringKeyframeField('interpolation', 'smoothstep');
    return { stepMax, linearDiff };
  });
  check('keyframe interpolation modes change in-between pose sampling (step holds, linear interpolates)',
    interp.stepMax < 1e-9 && interp.linearDiff > 1e-3,
    JSON.stringify(interp));

  // IK target manipulation via fields, rotation clamp separation and shield-facing changes.
  await page.evaluate(() => { window.animationStudio.setAuthoringFrame(14); window.animationStudio.setAuthoringTargetName('right_hand'); });
  await page.locator('#authoring-target-x').evaluate((el) => { el.value = '0.16'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#authoring-target-y').evaluate((el) => { el.value = '0.50'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#authoring-target-z').evaluate((el) => { el.value = '1.25'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#authoring-target-rx').evaluate((el) => { el.value = '12'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#authoring-target-ry').evaluate((el) => { el.value = '18'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#authoring-target-rz').evaluate((el) => { el.value = '24'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  const targetEdit = await page.evaluate(() => {
    const api = window.animationStudio;
    api.setAuthoringFrame(14);
    const e = api.getEvaluation();
    const d = e.authored.right_hand;
    return { auth: e.authored, rh: d, pose: api.evaluateAtForParity(14 / 30, null, api.getAttentionConfig(), { ...api.getIkConfig(), enabled: false }, null, null).composed.rotations[api.getPayload().joints.indexOf('mixamorig:RightHand')] };
  });
  check('editing authored right-hand target position/orientation drives live IK and reports separate positional/rotational errors',
    Math.abs(targetEdit.auth.right_hand.target_position[0] - 0.16) < 1e-6 &&
    Math.abs(targetEdit.auth.right_hand.target_position[1] - 0.50) < 1e-6 &&
    Math.abs(targetEdit.auth.right_hand.target_position[2] - 1.25) < 1e-6 &&
    targetEdit.rh.target_error_m < 1e-4 && targetEdit.rh.rotational_error_deg < 0.2 && targetEdit.rh.rotation_applied,
    JSON.stringify({ pos: targetEdit.auth.right_hand.target_position, posErr: targetEdit.rh.target_error_m, rotErr: targetEdit.rh.rotational_error_deg }));
  await page.locator('#authoring-target-maxrot').evaluate((el) => { el.value = '5'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#authoring-target-rx').evaluate((el) => { el.value = '170'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#authoring-target-ry').evaluate((el) => { el.value = '0'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#authoring-target-rz').evaluate((el) => { el.value = '0'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  const clampEdit = await page.evaluate(() => {
    const api = window.animationStudio; api.setAuthoringFrame(14);
    const d = api.getEvaluation().authored.right_hand;
    return { posErr: d.target_error_m, rotErr: d.rotational_error_deg, clamped: d.rotation_clamped, applied: d.rotation_applied };
  });
  check('wrist orientation target anatomically clamps without corrupting positional IK (distinct rotational error)',
    clampEdit.posErr < 1e-4 && clampEdit.rotErr > 20 && clampEdit.clamped === true && clampEdit.applied === true,
    JSON.stringify(clampEdit));
  // Restore right-hand target orientation/limit and leave changed shield-facing/grips for edit checks.
  await page.locator('#authoring-target-maxrot').evaluate((el) => { el.value = '150'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#authoring-target-rx').evaluate((el) => { el.value = '12'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#authoring-target-ry').evaluate((el) => { el.value = '18'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#authoring-target-rz').evaluate((el) => { el.value = '24'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  // Shield facing target edited through equipment controls (authored shield target uses equipment facing).
  await page.evaluate(() => window.animationStudio.setAuthoringFrame(14));
  await page.locator('#equipment-shield-facing-enabled').check();
  await page.locator('#equipment-facing-x').evaluate((el) => { el.value = '0.14'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#equipment-facing-y').evaluate((el) => { el.value = '0.62'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#equipment-facing-z').evaluate((el) => { el.value = '1.30'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  // Grip transforms via UI fields.
  await page.locator('#equipment-sword-tx').evaluate((el) => { el.value = '0.01'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#equipment-sword-ty').evaluate((el) => { el.value = '0.04'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#equipment-sword-rz').evaluate((el) => { el.value = '25'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#equipment-shield-tx').evaluate((el) => { el.value = '0.015'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.locator('#equipment-shield-rz').evaluate((el) => { el.value = '15'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  const equipEdit = await page.evaluate(() => {
    const api = window.animationStudio; api.setAuthoringFrame(14);
    const e = api.getEvaluation();
    const eq = api.getEquipmentConfig();
    const p = api.getPayload();
    const sockSword = e.sockets.find((s) => s.name === 'socket_grip.R');
    const sockShield = e.sockets.find((s) => s.name === 'socket_shield.L');
    const viewer = api.getProxyTransforms();
    const Q = window.LASPoseCompose;
    const swordSockQ = Q.quatFromAxes(sockSword.axes);
    const expSwordPos = (() => { const off = Q.rotateVecByQuat(swordSockQ, eq.sword_grip.local_translation); return [sockSword.position[0] + off[0], sockSword.position[1] + off[1], sockSword.position[2] + off[2]]; })();
    const shieldSockQ = Q.quatFromAxes(sockShield.axes);
    const expShieldPos = (() => { const off = Q.rotateVecByQuat(shieldSockQ, eq.shield_grip.local_translation); return [sockShield.position[0] + off[0], sockShield.position[1] + off[1], sockShield.position[2] + off[2]]; })();
    const desired = [e.authored.left_shield.facing_target[0] - e.equipment.shield.position[0], e.authored.left_shield.facing_target[1] - e.equipment.shield.position[1], e.authored.left_shield.facing_target[2] - e.equipment.shield.position[2]];
    const dl = Math.hypot(...desired);
    const dot = (e.equipment.shield.forward[0] * desired[0] + e.equipment.shield.forward[1] * desired[1] + e.equipment.shield.forward[2] * desired[2]) / dl;
    return { eq, authored: e.authored, equip: e.equipment, sockSword, sockShield, expSwordPos, expShieldPos, viewer, shieldDot: dot };
  });
  check('editable grip transforms and shield-facing target drive procedural proxy transforms and orient the blocking face',
    Math.abs(equipEdit.authored.left_shield.facing_target[0] - 0.14) < 1e-6 &&
    Math.abs(equipEdit.authored.left_shield.facing_target[1] - 0.62) < 1e-6 &&
    Math.abs(equipEdit.authored.left_shield.facing_target[2] - 1.30) < 1e-6 &&
    equipEdit.authored.left_shield.rotational_error_deg < 0.1 && equipEdit.shieldDot > 0.999 &&
    equipEdit.equip.sword.visible && equipEdit.viewer.sword.visible &&
    Math.max(...equipEdit.equip.sword.position.map((v, i) => Math.abs(v - equipEdit.expSwordPos[i]))) < 1e-5 &&
    Math.max(...equipEdit.equip.shield.position.map((v, i) => Math.abs(v - equipEdit.expShieldPos[i]))) < 1e-5 &&
    Math.max(...equipEdit.viewer.sword.position.map((v, i) => Math.abs(v - [-equipEdit.equip.sword.position[0], equipEdit.equip.sword.position[2], equipEdit.equip.sword.position[1]][i]))) < 1e-4 &&
    Math.max(...equipEdit.viewer.shield.position.map((v, i) => Math.abs(v - [-equipEdit.equip.shield.position[0], equipEdit.equip.shield.position[2], equipEdit.equip.shield.position[1]][i]))) < 1e-4,
    JSON.stringify({ eq: equipEdit.eq, shieldTarget: equipEdit.authored.left_shield.facing_target, shieldRotErr: equipEdit.authored.left_shield.rotational_error_deg,
      swordPos: equipEdit.equip.sword.position, shieldPos: equipEdit.equip.shield.position,
      shieldDot: equipEdit.shieldDot, viewer: equipEdit.viewer, expSwordPos: equipEdit.expSwordPos, expShieldPos: equipEdit.expShieldPos }));

  // Anchor keyframe foot contacts via UI buttons + edit planted/ground fields.
  // Foot-contact anchors live in the collapsible advanced authoring details.
  await page.evaluate(() => { const d = document.querySelector('#authoring-anchor-left')?.closest('details'); if (d) d.open = true; });
  await page.click('#authoring-anchor-left');
  await page.click('#authoring-anchor-right');
  const contactKey = await page.evaluate(() => {
    const api = window.animationStudio; api.setAuthoringFrame(14);
    const st = api.getAuthoringState();
    const e = api.getEvaluation();
    return { contacts: st.keyframe.contacts, result: e.contact_correction };
  });
  check('manual keyframe foot-contact markers store anchors and leg IK/contact correction is applied deterministically',
    contactKey.contacts.left.planted && contactKey.contacts.right.planted &&
    contactKey.contacts.left.anchor_position && contactKey.contacts.right.anchor_position &&
    contactKey.result.enabled && contactKey.result.applied_feet.length === 2 &&
    contactKey.result.applied_feet.every((f) => f.applied && Math.abs(f.after_toe_position[2]) < 0.02),
    JSON.stringify({ anchors: [contactKey.contacts.left.anchor_position, contactKey.contacts.right.anchor_position],
      feet: contactKey.result.applied_feet.map((f) => [f.foot, f.after_toe_position[2], f.horizontal_correction_m, f.applied_joints]) }));

  // Foot sliding measurement with manual anchor markers on planted authored stance frames.
  const slideMetrics = await page.evaluate(() => {
    const api = window.animationStudio;
    const draft = api.getAuthoringState().draft;
    const extrasLive = api.getParityExtras();
    const cfg = api.getConfig();
    const att = { ...api.getAttentionConfig(), enabled: false };
    const ik = { ...api.getIkConfig(), enabled: false };
    const lToe = api.getPayload().joints.indexOf('mixamorig:LeftToeBase');
    const rToe = api.getPayload().joints.indexOf('mixamorig:RightToeBase');
    const root = api.getPayload().joints.indexOf('las_motion_root');
    const upper = ['mixamorig:Spine1', 'mixamorig:Spine2', 'mixamorig:Neck', 'mixamorig:Head']
      .map((n) => api.getPayload().joints.indexOf(n));
    const metaBase = JSON.parse(JSON.stringify(draft));
    metaBase.contact_correction.enabled = false;
    for (const k of metaBase.keyframes) {
      k.contacts.left.anchor_position = null; k.contacts.right.anchor_position = null;
    }
    const exOff = { authoredClips: { [metaBase.clip_id]: metaBase }, contactCorrection: { ...extrasLive.contact_correction, enabled: false }, equipment: extrasLive.equipment, equipmentOverride: extrasLive.equipment_override };
    const zero = api.evaluateAtForParity(0, cfg, att, ik, null, exOff);
    // Deliberately offset the manual anchors slightly so the locking mechanism
    // is measurable; the raw authored stance itself already has low slide.
    const anchors = {
      left: [zero.joint_heads[lToe][0] + 0.02, zero.joint_heads[lToe][1] + 0.015, 0],
      right: [zero.joint_heads[rToe][0] + 0.02, zero.joint_heads[rToe][1] + 0.015, 0],
    };
    const metaOff = JSON.parse(JSON.stringify(metaBase));
    for (const k of metaOff.keyframes) {
      k.contacts.left.anchor_position = anchors.left.slice();
      k.contacts.right.anchor_position = anchors.right.slice();
    }
    const metaOn = JSON.parse(JSON.stringify(metaOff));
    metaOn.contact_correction.enabled = true;
    const exSlideOff = { authoredClips: { [metaOff.clip_id]: metaOff }, contactCorrection: { ...extrasLive.contact_correction, enabled: false }, equipment: extrasLive.equipment, equipmentOverride: extrasLive.equipment_override };
    const exSlideOn = { authoredClips: { [metaOn.clip_id]: metaOn }, contactCorrection: { ...extrasLive.contact_correction, enabled: false }, equipment: extrasLive.equipment, equipmentOverride: extrasLive.equipment_override };
    const frames = [0, 8, 14, 18, 24, 30];
    const rows = [];
    for (const f of frames) {
      const t = f / draft.fps;
      const a = api.evaluateAtForParity(t, cfg, att, ik, null, exSlideOff);
      const b = api.evaluateAtForParity(t, cfg, att, ik, null, exSlideOn);
      const slide = (r) => Math.max(
        Math.hypot(r.joint_heads[lToe][0] - anchors.left[0], r.joint_heads[lToe][1] - anchors.left[1]),
        Math.hypot(r.joint_heads[rToe][0] - anchors.right[0], r.joint_heads[rToe][1] - anchors.right[1]));
      const groundErr = (r) => Math.max(Math.abs(r.joint_heads[lToe][2]), Math.abs(r.joint_heads[rToe][2]));
      let upperDiff = 0;
      for (const idx of upper) for (let k = 0; k < 4; k++) upperDiff = Math.max(upperDiff, Math.abs(a.composed.rotations[idx][k] - b.composed.rotations[idx][k]));
      const rootDiff = Math.max(...a.joint_heads[root].map((v, i) => Math.abs(v - b.joint_heads[root][i])));
      rows.push({ frame: f, slideBefore: slide(a), slideAfter: slide(b), groundBefore: groundErr(a), groundAfter: groundErr(b), upperDiff, rootDiff,
        feetApplied: b.contact_correction.applied_feet.map((x) => ({ foot: x.foot, applied: x.applied, clamped: x.clamped, h: x.horizontal_correction_m, joints: x.applied_joints })) });
    }
    return { anchors, rows };
  });
  const slideMeanBefore = slideMetrics.rows.reduce((a, r) => a + r.slideBefore, 0) / slideMetrics.rows.length;
  const slideMeanAfter = slideMetrics.rows.reduce((a, r) => a + r.slideAfter, 0) / slideMetrics.rows.length;
  check('anchored manual foot-contact markers reduce planted foot sliding and ground error without changing upper-body rotations or root',
    slideMeanAfter < slideMeanBefore * 0.5 && slideMeanBefore > 0.005 && slideMetrics.rows.every((r) => r.rootDiff < 1e-9 && r.upperDiff < 1e-9 && r.groundAfter < 0.01),
    JSON.stringify({ meanBefore: slideMeanBefore, meanAfter: slideMeanAfter, anchors: slideMetrics.anchors, rows: slideMetrics.rows.map((r) => [r.frame, +r.slideBefore.toFixed(4), +r.slideAfter.toFixed(4), +r.groundAfter.toFixed(4), r.feetApplied]) }));

  // Contact correction on differing body proportions + directional gait/root/upper-body preservation.
  const contactMetrics = await page.evaluate(async ({ dirCfg, markersCfg, gestureEvent }) => {
    const api = window.animationStudio;
    const stride = api.getPayload().directional_clip_set.stride_length_m;
    const cycle = api.getPayload().directional_clip_set.cycle_duration_s;
    const speed = stride / cycle;
    const cfg = JSON.parse(JSON.stringify(dirCfg));
    cfg.events = [gestureEvent];
    cfg.directional.velocity = [0, speed];
    cfg.directional.velocity_keys = [];
    const markers = JSON.parse(JSON.stringify(markersCfg));
    const exOff = { authoredClips: {}, contactCorrection: { ...markers, enabled: false }, equipment: api.getEquipmentConfig(), equipmentOverride: api.getEquipmentConfig() };
    const exOn = { authoredClips: {}, contactCorrection: { ...markers, enabled: true }, equipment: api.getEquipmentConfig(), equipmentOverride: api.getEquipmentConfig() };
    const jointIdx = (n) => api.getPayload().joints.indexOf(n);
    const lToe = jointIdx('mixamorig:LeftToeBase'), rToe = jointIdx('mixamorig:RightToeBase'), root = jointIdx('las_motion_root');
    const upperIdx = ['mixamorig:Spine1', 'mixamorig:Spine2', 'mixamorig:Neck', 'mixamorig:Head', 'mixamorig:RightArm', 'mixamorig:RightForeArm']
      .map(jointIdx);
    const att = { ...api.getAttentionConfig(), enabled: false };
    const ik = { ...api.getIkConfig(), enabled: false };
    const out = {};
    for (const preset of ['human_female', 'dark_elf_female', 'tall_slender', 'short_stocky']) {
      await api.setBodyPreset(preset);
      const rows = [];
      for (const [label, t, footIdx] of [['left_stance', 0.4 * cycle, lToe], ['right_stance', 1.0 * cycle - 0.002, rToe], ['right_early', 0.18, rToe]]) {
        const a = api.evaluateAtForParity(t, cfg, att, ik, null, exOff);
        const b = api.evaluateAtForParity(t, cfg, att, ik, null, exOn);
        const zBefore = a.joint_heads[footIdx][2], zAfter = b.joint_heads[footIdx][2];
        const rootDiff = Math.max(...a.joint_heads[root].map((v, i) => Math.abs(v - b.joint_heads[root][i])));
        const phaseDiff = Math.abs(a.directional.phase_cycles - b.directional.phase_cycles);
        let upperDiff = 0;
        for (const idx of upperIdx) for (let k = 0; k < 4; k++) upperDiff = Math.max(upperDiff, Math.abs(a.composed.rotations[idx][k] - b.composed.rotations[idx][k]));
        const layersSame = JSON.stringify(a.active_layers.map((l) => l.id)) === JSON.stringify(b.active_layers.map((l) => l.id));
        const claimsSame = JSON.stringify(a.claims.map((c) => c?.layer_id || null)) === JSON.stringify(b.claims.map((c) => c?.layer_id || null));
        rows.push({ label, t, groundErrBefore: Math.abs(zBefore), groundErrAfter: Math.abs(zAfter), rootDiff, phaseDiff, upperDiff, layersSame, claimsSame,
          correctedFeet: b.contact_correction.applied_feet.map((f) => f.foot), hipsOffset: b.contact_correction.hips_offset_m[2], gestureClaim: b.claims[jointIdx('mixamorig:RightArm')]?.layer_id || null });
      }
      out[preset] = rows;
    }
    await api.setBodyPreset('human_female');
    return out;
  }, {
    dirCfg: clone(baseConfig),
    gestureEvent: clone(baseConfig.events[0]),
    markersCfg: {
      enabled: false, weight: 1.0, max_vertical_correction_m: 0.15, max_horizontal_correction_m: 0.25,
      markers: [
        { id: 'stance_left', foot: 'left', start_time_s: 0.33 * (29 / 30), end_time_s: 0.74 * (29 / 30), anchor_position: null, ground_z: 0, weight: 1.0 },
        { id: 'stance_right_end', foot: 'right', start_time_s: 0.84 * (29 / 30), end_time_s: 1.0 * (29 / 30), anchor_position: null, ground_z: 0, weight: 1.0 },
        { id: 'stance_right_start', foot: 'right', start_time_s: 0.0, end_time_s: 0.24 * (29 / 30), anchor_position: null, ground_z: 0, weight: 1.0 },
      ],
    },
  });
  const allContactRows = Object.values(contactMetrics).flat();
  const meanBefore = allContactRows.reduce((a, r) => a + r.groundErrBefore, 0) / allContactRows.length;
  const meanAfter = allContactRows.reduce((a, r) => a + r.groundErrAfter, 0) / allContactRows.length;
  check('contact correction reduces ground float/penetration across body proportions while preserving directional phase, root and upper-body action',
    meanAfter < meanBefore && meanAfter < 0.008 &&
    allContactRows.every((r) => r.rootDiff < 1e-9 && r.phaseDiff < 1e-12 && r.upperDiff < 1e-12 && r.layersSame && r.claimsSame && r.gestureClaim === 'gesture' && Math.abs(r.hipsOffset) > 0) &&
    ['tall_slender', 'short_stocky'].every((p) => contactMetrics[p].some((r) => r.groundErrAfter < r.groundErrBefore - 0.005)),
    JSON.stringify({ meanBefore, meanAfter, perBody: Object.fromEntries(Object.entries(contactMetrics).map(([k, rows]) => [k, rows.map((r) => [r.label, +r.groundErrBefore.toFixed(4), +r.groundErrAfter.toFixed(4), r.hipsOffset])])) }));

  // Save original authored clip, reload page to prove persistence, then delete override and restore tracked original.
  await page.evaluate(() => {
    const api = window.animationStudio;
    api.setAuthoringFrame(14);
    api.setAuthoringKeyframeField('label', 'strike edited');
    api.setAuthoringKeyframeField('interpolation', 'linear');
  });
  const saved = await page.evaluate(() => window.animationStudio.saveAuthoringClip());
  const storeAfterSave = await page.evaluate(async () => {
    const list = await (await fetch('/api/studio/authored-clips')).json();
    const anims = await (await fetch('/api/animations')).json();
    return { listCount: list.clips.length, hasClip: list.clips.some((c) => c.clip_id === 'authored_sword_attack_v1'),
      storeDir: list.store_dir, immutable: list.source_animations_immutable,
      animCount: anims.animations.length, importedCount: anims.imported_count,
      saved: list.clips.find((c) => c.clip_id === 'authored_sword_attack_v1') };
  });
  check('saving authored clip writes only the separate authored store and leaves imported/source animation library untouched',
    saved.saved === true && saved.source_animations_immutable === true &&
    storeAfterSave.listCount === 1 && storeAfterSave.hasClip && storeAfterSave.immutable === true &&
    !storeAfterSave.storeDir.includes('imported_animations') &&
    storeAfterSave.animCount === 1 && storeAfterSave.importedCount === 0 &&
    storeAfterSave.saved.keyframes.find((k) => k.frame === 14).label === 'strike edited' &&
    storeAfterSave.saved.equipment.sword_grip.local_translation[1] === 0.04,
    JSON.stringify({ saved: { clip: saved.clip_id, keys: saved.keyframe_count }, store: { dir: storeAfterSave.storeDir, listCount: storeAfterSave.listCount, animCount: storeAfterSave.animCount, imported: storeAfterSave.importedCount } }));

  await page.reload({ waitUntil: 'load' });
  await page.waitForFunction(() => window.animationStudio && window.animationStudio.isReady(), null, { timeout: 30000 });
  await page.waitForTimeout(200);
  const reloaded = await page.evaluate(() => {
    const api = window.animationStudio;
    const savedClip = api.getAuthoringClips().authored_sword_attack_v1;
    api.enterAuthoringPreview('authored_sword_attack_v1');
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setAuthoringFrame(14);
    const e = api.getEvaluation();
    return { savedClip, frame14: savedClip?.keyframes.find((k) => k.frame === 14),
      authoring: e.authored, equipment: e.equipment,
      eq: savedClip?.equipment, contactAnchors: savedClip?.keyframes.find((k) => k.frame === 14)?.contacts };
  });
  check('saved original authored clip reloads with edited keyframe, targets, contacts and grips intact',
    reloaded.frame14?.label === 'strike edited' && reloaded.frame14?.interpolation === 'linear' &&
    Math.abs(reloaded.eq.sword_grip.local_translation[1] - 0.04) < 1e-9 &&
    Math.abs(reloaded.eq.shield_grip.local_translation[0] - 0.015) < 1e-9 &&
    reloaded.contactAnchors.left.anchor_position && reloaded.contactAnchors.right.anchor_position &&
    reloaded.authoring.clip_id === 'authored_sword_attack_v1' && reloaded.authoring.label === 'strike edited' &&
    reloaded.equipment.sword.visible && reloaded.equipment.shield.visible,
    JSON.stringify({ label: reloaded.frame14?.label, interp: reloaded.frame14?.interpolation, eq: reloaded.eq, anchors: reloaded.contactAnchors }));

  // Restore original tracked clip by deleting only the local authored-store override and reloading.
  const cleanup = await page.evaluate(async () => {
    const del = await (await fetch('/api/studio/authored-clips/delete', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ clip_id: 'authored_sword_attack_v1' }) })).json();
    const list = await (await fetch('/api/studio/authored-clips')).json();
    return { del, listCount: list.clips.length };
  });
  await page.reload({ waitUntil: 'load' });
  await page.waitForFunction(() => window.animationStudio && window.animationStudio.isReady(), null, { timeout: 30000 });
  await page.waitForTimeout(200);
  const restored = await page.evaluate(() => {
    const api = window.animationStudio;
    const clip = api.getAuthoringClips().authored_sword_attack_v1;
    return { label14: clip?.keyframes.find((k) => k.frame === 14)?.label,
      interp14: clip?.keyframes.find((k) => k.frame === 14)?.interpolation,
      swordY: clip?.equipment.sword_grip.local_translation[1],
      status: clip?.status, listCount: Object.keys(api.getAuthoringClips()).length };
  });
  check('authored-store override can be removed without touching the tracked original clip',
    cleanup.del.deleted === true && cleanup.listCount === 0 &&
    restored.label14 === 'strike' && restored.interp14 === 'linear' && restored.swordY === 0 && restored.status === 'original_authored_validation' && restored.listCount === 1,
    JSON.stringify({ cleanup, restored }));

  // Visual evidence: authored attack phases in preview with procedural sword/shield.
  await page.evaluate(() => {
    const api = window.animationStudio;
    api.enterAuthoringPreview('authored_sword_attack_v1');
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
  });
  await page.click('[data-studio-view="threeq"]');
  for (const [name, frame] of [['windup', 8], ['strike', 14], ['recovery', 24]]) {
    await page.evaluate((f) => { window.animationStudio.setAuthoringFrame(f); const t = document.getElementById('studio-toast'); if (t) t.style.display = 'none'; }, frame);
    await page.waitForTimeout(220);
    const file = path.join(REVIEW, `animation_studio_authored_${name}.png`);
    await page.screenshot({ path: file });
    fs.copyFileSync(file, path.join(PREVIEW, `animation_studio_authored_${name}.png`));
  }
  await page.evaluate(() => {
    const sc = document.querySelector('#studio-authoring-section');
    if (sc) sc.scrollIntoView({ block: 'start' });
    window.animationStudio.setAuthoringFrame(14);
  });
  await page.waitForTimeout(220);
  const panelFile = path.join(REVIEW, 'animation_studio_authoring_panel.png');
  await page.screenshot({ path: panelFile });
  fs.copyFileSync(panelFile, path.join(PREVIEW, 'animation_studio_authoring_panel.png'));

  // Global positional IK extension: wrist orientation and shield-facing with distinct rotational errors + parity.
  const globalIk = await page.evaluate(() => {
    const api = window.animationStudio;
    const base = api.getConfig();
    const attOff = { ...api.getAttentionConfig(), enabled: false };
    const ikOrient = { ...api.getIkConfig(), enabled: true, chain: 'right_arm', target_mode: 'world', weight: 1.0,
      world_target: [0.18, 0.34, 1.24], target_orientation_xyzw: window.LASPoseCompose.quatFromEulerDegXYZ(15, 25, -10),
      rotation_weight: 1.0, max_rotation_deg: 180 };
    const shieldFace = { ...api.getShieldTargetConfig(), enabled: true, target_mode: 'world', weight: 1.0,
      world_target: [-0.26, 0.28, 1.21], facing_target: [0.18, 0.62, 1.26], rotation_weight: 1.0, max_rotation_deg: 110 };
    const libs = ['mixamorig:Spine1', 'mixamorig:Spine2', 'mixamorig:Neck', 'mixamorig:Head'];
    const freeCfg = JSON.parse(JSON.stringify(base)); freeCfg.events = [];
    const ex = api.getParityExtras();
    const jsExtras = { authoredClips: ex.authored_clips, contactCorrection: ex.contact_correction, equipment: ex.equipment, equipmentOverride: ex.equipment_override };
    const a = api.evaluateAtForParity(0, freeCfg, attOff, ikOrient, shieldFace, jsExtras);
    const ikClamp = { ...ikOrient, target_orientation_xyzw: window.LASPoseCompose.quatFromEulerDegXYZ(170, 0, 0), max_rotation_deg: 5 };
    const shClamp = { ...shieldFace, max_rotation_deg: 5 };
    const b = api.evaluateAtForParity(0, freeCfg, attOff, ikClamp, shClamp, jsExtras);
    return { a: { ik: a.ik_contact, sh: a.shield_target }, b: { ik: b.ik_contact, sh: b.shield_target }, ikOrient, ikClamp, shieldFace, shClamp, cfg: freeCfg };
  });
  const pGlobalIk = await parityAt(0, globalIk.cfg, attOff, globalIk.ikOrient, globalIk.shieldFace);
  const pGlobalClamp = await parityAt(0, globalIk.cfg, attOff, globalIk.ikClamp, globalIk.shClamp);
  check('global positional IK supports bounded wrist orientation and shield facing with distinct positional/rotational errors and Rust parity',
    globalIk.a.ik.target_error_m < 1e-4 && globalIk.a.ik.rotational_error_deg < 0.2 && globalIk.a.ik.rotation_applied &&
    globalIk.a.sh.target_error_m < 1e-4 && globalIk.a.sh.facing_target && globalIk.a.sh.blocking_normal && globalIk.a.sh.rotational_error_deg < 0.2 &&
    globalIk.b.ik.target_error_m < 1e-4 && globalIk.b.ik.rotational_error_deg > 20 && globalIk.b.ik.rotation_clamped === true &&
    globalIk.b.sh.target_error_m < 1e-4 && globalIk.b.sh.rotational_error_deg > 5 && globalIk.b.sh.rotation_clamped === true &&
    pGlobalIk.maxQAngle < 1e-6 && pGlobalIk.ikOk && pGlobalIk.shieldOk && pGlobalClamp.maxQAngle < 1e-6 && pGlobalClamp.ikOk && pGlobalClamp.shieldOk,
    JSON.stringify({ a: { ikPos: globalIk.a.ik.target_error_m, ikRot: globalIk.a.ik.rotational_error_deg, shPos: globalIk.a.sh.target_error_m, shRot: globalIk.a.sh.rotational_error_deg },
      b: { ikPos: globalIk.b.ik.target_error_m, ikRot: globalIk.b.ik.rotational_error_deg, ikClamp: globalIk.b.ik.rotation_clamped, shPos: globalIk.b.sh.target_error_m, shRot: globalIk.b.sh.rotational_error_deg, shClamp: globalIk.b.sh.rotation_clamped },
      parity: [pGlobalIk.maxQAngle, pGlobalIk.ikOk, pGlobalIk.shieldOk, pGlobalClamp.maxQAngle, pGlobalClamp.ikOk, pGlobalClamp.shieldOk] }));

  // Exit preview and restore default demo state before remaining checks.
  await page.evaluate(() => {
    const api = window.animationStudio;
    api.exitAuthoringPreview();
    api.setTimelineTime(0);
  });

  // ---------- Bounded manual-authoring usability feedback ----------
  await page.evaluate(() => {
    const api = window.animationStudio;
    api.enterAuthoringPreview('authored_sword_attack_v1');
    api.setAuthoringFrame(14);
    api.setSelectedJoint('mixamorig:RightForeArm');
  });
  await page.waitForTimeout(250);
  const usability = await page.evaluate(() => {
    const api = window.animationStudio;
    const stripCells = [...document.querySelectorAll('#authoring-key-strip .key-cell')];
    const authoredCells = stripCells.filter((c) => c.classList.contains('authored'));
    const interpCells = stripCells.filter((c) => c.classList.contains('interpolated'));
    const keySelOptions = [...document.querySelectorAll('#authoring-keyframe option')];
    const quickBones = [...document.querySelectorAll('[data-authoring-bone]')].map((b) => ({ text: b.textContent, bone: b.dataset.authoringBone }));
    const details = [...document.querySelectorAll('.studio-details')];
    const labelInfo = {};
    for (const id of ['gizmo-label-gaze', 'gizmo-label-shield', 'gizmo-label-wrist', 'gizmo-label-joint', 'gizmo-label-sword']) {
      const el = document.getElementById(id);
      const cs = el ? getComputedStyle(el) : null;
      labelInfo[id] = el ? { exists: true, visible: !el.hidden, text: el.textContent, cls: el.className, borderStyle: cs.borderStyle, left: el.style.left, top: el.style.top } : { exists: false };
    }
    return {
      strip: { total: stripCells.length, authored: authoredCells.length, interpolated: interpCells.length,
        authoredFrames: authoredCells.map((c) => Number(c.dataset.frame)), summary: document.getElementById('authoring-frame-summary')?.textContent || '' },
      keySelOptions: keySelOptions.length,
      quickBones, quickVisible: quickBones.every((b) => { const el = document.querySelector(`[data-authoring-bone="${b.bone}"]`); return el && el.offsetParent !== null; }),
      detailsCount: details.length,
      commonOutsideDetails: !document.getElementById('authoring-insert-key')?.closest('details') &&
        !document.getElementById('authoring-replace-key')?.closest('details') && !document.getElementById('authoring-delete-key')?.closest('details') &&
        !document.getElementById('authoring-frame')?.closest('details') && !document.getElementById('authoring-target')?.closest('details'),
      advancedInsideDetails: !!document.getElementById('authoring-anchor-left')?.closest('details') &&
        !!document.getElementById('ik-weight')?.closest('details') && !!document.getElementById('equipment-sword-tx')?.closest('details') &&
        !!document.getElementById('attack-ca2-interface')?.closest('details'),
      hint: document.querySelector('.studio-viewport-hint')?.textContent || '',
      labels: labelInfo,
      selectedJoint: api.getSelectedJoint(),
    };
  });
  await page.click('[data-authoring-bone="mixamorig:RightArm"]');
  const quickBoneSel = await page.evaluate(() => ({ joint: window.animationStudio.getSelectedJoint(), label: document.getElementById('gizmo-label-joint')?.textContent }));
  const replaceState = await page.evaluate(() => {
    const api = window.animationStudio;
    api.setAuthoringFrame(11);
    const before = api.getAuthoringState().keyframeCount;
    const inserted = api.insertAuthoringKeyframe();
    const afterInsert = api.getAuthoringState().keyframeCount;
    const label = api.getAuthoringState().keyframe.label;
    const replaced = api.replaceAuthoringKeyframe();
    const afterReplace = api.getAuthoringState().keyframeCount;
    const deleted = api.deleteAuthoringKeyframe();
    const afterDelete = api.getAuthoringState().keyframeCount;
    api.setAuthoringFrame(14);
    return { before, inserted: !!inserted, afterInsert, label, replaced: !!replaced, replaceLabel: replaced?.label,
      afterReplace, deleted, afterDelete, framesAfter: api.getAuthoringState().draft.keyframes.map((k) => k.frame) };
  });
  check('direct FK selection includes shoulder/elbow/wrist quick bones and selecting updates the selected-bone marker label',
    usability.quickVisible && ['LeftArm', 'LeftForeArm', 'LeftHand', 'RightArm', 'RightForeArm', 'RightHand'].every((b) => usability.quickBones.some((q) => q.bone === `mixamorig:${b}`)) &&
    usability.quickBones.some((q) => /L Shoulder/i.test(q.text)) && usability.quickBones.some((q) => /R Elbow/i.test(q.text)) && usability.quickBones.some((q) => /Wrist/i.test(q.text)) &&
    quickBoneSel.joint === 'mixamorig:RightArm' && /Selected bone: RightArm/.test(quickBoneSel.label || ''),
    JSON.stringify({ usability: usability.quickBones, quickBoneSel }));
  check('authored keyframes are visually distinguished from interpolated samples and the 30-frame confusion is resolved in the UI',
    usability.strip.total === 31 && usability.strip.authored === 6 && usability.strip.interpolated === 25 &&
    usability.strip.authoredFrames.join(',') === '0,8,14,18,24,30' && usability.keySelOptions === 6 &&
    /6 authored keyframes/.test(usability.strip.summary) && /25 interpolated sample frames/.test(usability.strip.summary) &&
    /NOT authored keys/.test(usability.strip.summary),
    JSON.stringify({ strip: usability.strip, keySelOptions: usability.keySelOptions }));
  check('common authoring controls stay visible while advanced settings and diagnostics are collapsible',
    usability.detailsCount >= 4 && usability.commonOutsideDetails && usability.advancedInsideDetails,
    JSON.stringify({ detailsCount: usability.detailsCount, common: usability.commonOutsideDetails, advanced: usability.advancedInsideDetails }));
  check('viewport gizmo labels identify interactive DRAG targets versus dashed informational markers',
    usability.hint.includes('interactive gizmos you can drag') && usability.hint.includes('informational markers') &&
    usability.labels['gizmo-label-wrist']?.visible && usability.labels['gizmo-label-shield']?.visible &&
    usability.labels['gizmo-label-joint']?.visible && usability.labels['gizmo-label-sword']?.visible &&
    usability.labels['gizmo-label-gaze']?.exists &&
    ['gizmo-label-wrist', 'gizmo-label-shield', 'gizmo-label-gaze'].every((id) => usability.labels[id].cls.includes('interactive') && usability.labels[id].text.includes('DRAG') && usability.labels[id].borderStyle === 'solid') &&
    ['gizmo-label-joint', 'gizmo-label-sword'].every((id) => usability.labels[id].cls.includes('info') && usability.labels[id].text.includes('INFO') && usability.labels[id].borderStyle === 'dashed' && usability.labels[id].left && usability.labels[id].top),
    JSON.stringify(usability.labels));
  check('Replace key updates the actual key at the playhead and Insert/Replace/Delete keep only authored keys',
    replaceState.before === 6 && replaceState.inserted && replaceState.afterInsert === 7 && replaceState.replaced &&
    replaceState.afterReplace === 7 && replaceState.deleted && replaceState.afterDelete === 6 &&
    replaceState.framesAfter.join(',') === '0,8,14,18,24,30',
    JSON.stringify(replaceState));

  // ---------- CA1 review fixes + CA2 collision authoring / offline sweep ----------
  await page.evaluate(() => { const api = window.animationStudio; api.exitAuthoringPreview(); api.setCollisionAuto(false); });
  const preCa2Configs = await page.evaluate(() => {
    const api = window.animationStudio;
    return { att: api.getAttentionConfig(), ik: api.getIkConfig(), sh: api.getShieldTargetConfig() };
  });
  const ca1Ui = await page.evaluate(() => {
    const api = window.animationStudio;
    api.exitAttackPreview();
    api.setCollisionAuto(false);
    const p = api.getPayload();
    const sec = document.getElementById('studio-attack-section');
    const missingIds = ['attack-definition', 'attack-preview-toggle', 'attack-windup-duration', 'attack-strike-duration', 'attack-recovery-duration',
      'attack-add-recovery-btn', 'attack-time-range', 'attack-timeline', 'attack-add-marker-btn', 'attack-add-active-btn', 'attack-add-impact-btn',
      'attack-add-sound-btn', 'attack-add-cancel-btn', 'attack-add-recovery-window-btn', 'attack-save-btn', 'attack-reload-btn',
      'attack-reset-example-btn', 'attack-play-btn', 'attack-pause-btn', 'attack-prev-frame', 'attack-next-frame', 'attack-cancel-btn']
      .filter((id) => !document.getElementById(id));
    const def = api.getAttackDraft();
    const ev0 = api.getAttackEvaluation();
    const sourceClipBefore = JSON.stringify(p.clips.authored_sword_attack_v1?.frames || p.clips.authored_sword_attack_v1 || null);
    const sourceKeysBefore = JSON.stringify(p.authored_clips.authored_sword_attack_v1.keyframes);
    api.setAttackDurations(0.7, 0.4, 0);
    const baseline = api.getAttackDraft();
    const baseAt04 = api.evaluateAttackAt(0.4);
    const baseAt08 = api.evaluateAttackAt(0.8);
    const baseAtEnd = api.evaluateAttackAt(0.7 + (0.1 / 0.3) * 0.4);
    const baseWindow = api.evaluateAttackAt(0).active_windows;
    const baseEval = api.getAttackEvaluation();
    api.setAttackDurations(0.7, 0.3, 0);
    const retimed = api.getAttackDraft();
    const retAt03 = api.evaluateAttackAt(0.3);
    const retAt04 = api.evaluateAttackAt(0.4);
    const retAt075 = api.evaluateAttackAt(0.75);
    const retAt079 = api.evaluateAttackAt(0.7999);
    const retAt08 = api.evaluateAttackAt(0.8);
    const retEval = api.getAttackEvaluation();
    const sourceClipAfter = JSON.stringify(p.clips.authored_sword_attack_v1?.frames || p.clips.authored_sword_attack_v1 || null);
    const sourceKeysAfter = JSON.stringify(p.authored_clips.authored_sword_attack_v1.keyframes);
    const badMap = JSON.parse(JSON.stringify(retimed));
    badMap.markers[1].attack_time_s = 0.8; badMap.markers[2].attack_time_s = 0.8;
    const badMapValidation = api.validateAttackDefinition(badMap);
    const badSource = JSON.parse(JSON.stringify(retimed)); badSource.source_end_s = 1.25;
    const badSourceValidation = api.validateAttackDefinition(badSource);
    const badFp = JSON.parse(JSON.stringify(retimed)); badFp.source_content_fingerprint = 'fnv1a64:0000000000000000';
    const badFpValidation = api.validateAttackDefinition(badFp);
    const badRev = JSON.parse(JSON.stringify(retimed)); badRev.source_revision = 99;
    const badRevValidation = api.validateAttackDefinition(badRev);
    const badInstant = JSON.parse(JSON.stringify(retimed));
    badInstant.collision_shapes.find((s) => s.id === 'sword_impact_sphere').instant_source_time_s = 0.9;
    const badInstantValidation = api.validateAttackDefinition(badInstant);
    const badSocket = JSON.parse(JSON.stringify(retimed));
    badSocket.collision_shapes[0].socket = 'socket_missing';
    const badSocketValidation = api.validateAttackDefinition(badSocket);
    // Exact boundary events, adjacent intervals, duplicate prevention and cancel.
    const edge = JSON.parse(JSON.stringify(retimed));
    edge.events = [
      { id: 'ev_start', label: 'start', kind: 'impact', source_time_s: 0.0, one_shot: true, payload: 'start' },
      { id: 'ev_mid', label: 'mid', kind: 'sound', source_time_s: 0.5, one_shot: true, payload: 'mid' },
      { id: 'ev_end', label: 'end', kind: 'sound', source_time_s: 1.0, one_shot: true, payload: 'end' },
    ];
    const edgeValidation = api.validateAttackDefinition(edge);
    const ledger = api.simulateAttackEventLedger(edge, 0, [0.25, 0.25, 0.5, 1.0, 0.0], -1);
    const ledgerOverlap = api.simulateAttackEventLedger(edge, 0, [0.25, 0.5, 0.5, 1.0], -1);
    const ledgerStartMid = api.simulateAttackEventLedger(edge, 0.5, [1.0], -1);
    const ledgerCancel = api.simulateAttackEventLedger(edge, 0, [0.25, 0.5, 1.0], 1);
    return {
      missingIds, sectionText: sec?.textContent || '', def, ev0, baseline, retimed,
      baseEval, baseAt04, baseAt08, baseAtEnd, baseWindow,
      retEval, retAt03, retAt04, retAt075, retAt079, retAt08,
      sourceKeysBefore, sourceKeysAfter, sourceClipBefore, sourceClipAfter,
      validation: api.validateAttackDefinition(retimed), tamperValidation: { fp: badFpValidation, rev: badRevValidation, instant: badInstantValidation, socket: badSocketValidation },
      badMapValidation, badSourceValidation,
      edgeValidation, ledger, ledgerOverlap, ledgerStartMid, ledgerCancel,
      shapes: retimed.collision_shapes?.map((sh) => ({ id: sh.id, enabled: sh.enabled, role: sh.role, shape_type: sh.shape_type, attachment_kind: sh.attachment_kind, joint: sh.attachment_joint, socket: sh.socket, dims: sh.dimensions_m, mode: sh.event_mode, one_shot: sh.one_shot, instant: sh.instant_source_time_s })) || [],
      sweep: retimed.sweep_interface,
      uiText: { validation: document.getElementById('attack-validation')?.textContent || '', display: document.getElementById('attack-display')?.textContent || '', note: document.getElementById('attack-example-note')?.textContent || '', ca2: document.getElementById('attack-ca2-interface')?.textContent || '', diag: document.getElementById('attack-diagnostics')?.textContent || '' },
      timelineChildren: document.querySelectorAll('#attack-timeline > *').length,
    };
  });
  const ca1TimingOk = ca1Ui.missingIds.length === 0 && ca1Ui.validation.ok &&
    Math.abs(ca1Ui.def.source_end_s - 1.0) < 1e-9 &&
    ca1Ui.ev0.segments.length === 2 && Math.abs(ca1Ui.ev0.total_duration_s - 1.0) < 1e-9 &&
    Math.abs(ca1Ui.baseEval.total_duration_s - 1.1) < 1e-9 && Math.abs(ca1Ui.baseEval.segments[0].attack_span_s - 0.7) < 1e-9 &&
    Math.abs(ca1Ui.baseEval.segments[1].attack_span_s - 0.4) < 1e-9 && Math.abs(ca1Ui.baseEval.segments[1].source_span_s - 0.3) < 1e-9 &&
    Math.abs(ca1Ui.baseEval.segments[1].playback_speed - 0.75) < 1e-9 &&
    Math.abs(ca1Ui.retEval.total_duration_s - 1.0) < 1e-9 && Math.abs(ca1Ui.retEval.segments[0].attack_span_s - 0.7) < 1e-9 &&
    Math.abs(ca1Ui.retEval.segments[1].attack_span_s - 0.3) < 1e-9 && Math.abs(ca1Ui.retEval.segments[1].source_span_s - 0.3) < 1e-9 &&
    Math.abs(ca1Ui.retEval.segments[1].playback_speed - 1.0) < 1e-9 &&
    Math.abs(ca1Ui.baseEval.segments[1].source_end_frame - 30) < 1e-9 && Math.abs(ca1Ui.baseEval.segments[1].attack_end_frame - 33) < 1e-9 &&
    Math.abs(ca1Ui.retEval.segments[1].attack_end_frame - 30) < 1e-9 &&
    ca1Ui.uiText.validation.includes('Validation OK') && ca1Ui.uiText.validation.includes(ca1Ui.def.source_content_fingerprint) &&
    ca1Ui.uiText.display.includes('speed') && ca1Ui.uiText.note.includes('1.100') && ca1Ui.uiText.note.includes('1.000');
  check('CA1 attack controls retime independently adjustable windup/strike durations, demonstrating 0.7+0.4=1.1 s to 0.7+0.3=1.0 s with source frames, retimed frames and per-segment speed',
    ca1TimingOk,
    JSON.stringify({ missing: ca1Ui.missingIds, base: { total: ca1Ui.baseEval.total_duration_s, seg: ca1Ui.baseEval.segments.map((s) => [s.role, s.source_span_s, s.attack_span_s, s.playback_speed]) }, retimed: { total: ca1Ui.retEval.total_duration_s, seg: ca1Ui.retEval.segments.map((s) => [s.role, s.source_span_s, s.attack_span_s, s.playback_speed]) } }));

  const baseWindowEnd = 0.7 + (0.1 / 0.3) * 0.4;
  const baseFollowTime = 0.7 + (0.05 / 0.3) * 0.4;
  const baseFollow = ca1Ui.baseAt08.events.find((e) => e.id === 'sound_follow_through');
  const retFollow = ca1Ui.retAt04.events.find((e) => e.id === 'sound_follow_through');
  check('CA1 uses consistent half-open active-window semantics [start,end), source-anchored remapped events/windows, and rejects stale fingerprints, non-monotonic maps, out-of-clip ranges and invalid instant/socket definitions',
    ca1Ui.validation.ok && ca1Ui.badMapValidation.ok === false && ca1Ui.badSourceValidation.ok === false &&
    ca1Ui.tamperValidation.fp.ok === false && ca1Ui.tamperValidation.rev.ok === false &&
    ca1Ui.tamperValidation.instant.ok === false && ca1Ui.tamperValidation.socket.ok === false &&
    ca1Ui.retAt03.active_windows[0].active === true && ca1Ui.retAt079.active_windows[0].active === true &&
    ca1Ui.retAt08.active_windows[0].active === false && ca1Ui.retAt08.can_cancel === false &&
    Math.abs(ca1Ui.baseWindow[0].attack_start_s - 0.3) < 1e-9 && Math.abs(ca1Ui.baseWindow[0].attack_end_s - baseWindowEnd) < 1e-9 &&
    Math.abs(ca1Ui.baseAt08.active_windows[0].attack_end_s - baseWindowEnd) < 1e-9 && ca1Ui.baseAt08.active_windows[0].active === true &&
    ca1Ui.baseAtEnd.active_windows[0].active === false &&
    ca1Ui.retAt075.can_cancel === true && ca1Ui.retAt075.in_recovery === true && ca1Ui.retAt075.collision_eligible === true &&
    Math.abs(ca1Ui.retAt04.events.find((e) => e.id === 'impact_blade').attack_time_s - 0.4) < 1e-9 &&
    Math.abs(baseFollow.attack_time_s - baseFollowTime) < 1e-9 && Math.abs(retFollow.attack_time_s - 0.75) < 1e-9 &&
    ca1Ui.retEval.events.every((e) => e.one_shot) && ca1Ui.retEval.events.some((e) => e.kind === 'impact') && ca1Ui.retEval.events.filter((e) => e.kind === 'sound').length >= 3 &&
    ca1Ui.baseAt04.active_window_semantics === 'half_open_start_inclusive_end_exclusive' &&
    ca1Ui.sourceKeysBefore === ca1Ui.sourceKeysAfter && ca1Ui.sourceClipBefore === ca1Ui.sourceClipAfter,
    JSON.stringify({ baseWindows: ca1Ui.baseWindow, retAt08: ca1Ui.retAt08.active_windows, follow: [baseFollow.attack_time_s, retFollow.attack_time_s], tamper: ca1Ui.tamperValidation, badMap: ca1Ui.badMapValidation.errors, badSource: ca1Ui.badSourceValidation.errors, immutable: ca1Ui.sourceKeysBefore === ca1Ui.sourceKeysAfter }));
  check('CA1 one-shot events at exact beginning/end and across adjacent intervals fire once, never duplicate on overlap/replay, and cancellation disables future events',
    ca1Ui.edgeValidation.ok &&
    ca1Ui.ledger.events.map((e) => e.id).join(',') === 'ev_start,ev_mid,ev_end' &&
    ca1Ui.ledgerOverlap.events.map((e) => e.id).join(',') === 'ev_start,ev_mid,ev_end' &&
    ca1Ui.ledgerStartMid.events.map((e) => e.id).join(',') === 'ev_mid,ev_end' &&
    ca1Ui.ledgerCancel.events.map((e) => e.id).join(',') === 'ev_start' && ca1Ui.ledgerCancel.canceled === true,
    JSON.stringify({ ledger: ca1Ui.ledger, overlap: ca1Ui.ledgerOverlap, startMid: ca1Ui.ledgerStartMid, cancel: ca1Ui.ledgerCancel }));
  check('CA1/CA2 validation attack exposes editable sphere/capsule/oriented-box collision volumes resolved through final FK/IK + equipment sockets, with offline CA2 sweep status and no production combat',
    ca1Ui.shapes.length === 3 && ca1Ui.shapes.some((s) => s.shape_type === 'capsule' && s.role === 'attack_volume' && s.enabled && s.attachment_kind === 'equipment_socket' && s.socket === 'socket_grip.R') &&
    ca1Ui.shapes.some((s) => s.shape_type === 'sphere' && s.role === 'attack_volume' && s.mode === 'instant' && s.one_shot) &&
    ca1Ui.shapes.some((s) => s.shape_type === 'box' && s.role === 'block_volume' && s.attachment_kind === 'equipment_socket' && s.socket === 'socket_shield.L') &&
    ca1Ui.sweep.implementation_status === 'ca2_offline_sweep' && ca1Ui.sweep.max_substeps === 512 &&
    ca1Ui.retEval.collision_evaluation_implemented === true && ca1Ui.retEval.target_shapes.length === 3 &&
    ca1Ui.sectionText.includes('no hit detection, damage or GAS') && ca1Ui.sectionText.includes('CA2') && ca1Ui.timelineChildren > 5,
    JSON.stringify({ shapes: ca1Ui.shapes, sweep: ca1Ui.sweep, targetShapes: ca1Ui.retEval.target_shapes.length, timelineChildren: ca1Ui.timelineChildren }));

  // Attack preview: retiming drives composed pose, windows/events; deterministic scrub/step/play/pause/cancel; Rust parity.
  const attackPreview = await page.evaluate(() => {
    const api = window.animationStudio;
    api.setAttackDurations(0.7, 0.4, 0);
    api.enterAttackPreview('attack_sword_slash_ca1_v1');
    api.setAttackTime(0.75);
    const tl = api.getTimeline();
    const cfg = api.getConfig();
    const e75 = api.getEvaluation();
    const st75 = api.getAttackState();
    api.setAttackTime(0.85);
    const e85 = api.getEvaluation();
    api.setAttackTime(0.425);
    const a = api.getEvaluation();
    api.setAttackTime(0.8);
    const mid = api.getEvaluation();
    api.setAttackTime(0.425);
    const b = api.getEvaluation();
    const scrubLog = api.getAttackState().eventLog.slice();
    api.setAttackTime(0);
    api.stepAttackFrame(1);
    const stepped = api.getAttackState().attackTime;
    api.stepAttackFrame(-1);
    const steppedBack = api.getAttackState().attackTime;
    return {
      tl, cfgEvent: cfg.events[0], e75: { attack: e75.attack, authored: e75.authored, pose: e75.composed.rotations },
      e85: { attack: e85.attack, authored: e85.authored },
      aPose: a.composed.rotations, bPose: b.composed.rotations,
      aAttack: a.attack, bAttack: b.attack, midAttack: mid.attack,
      scrubLog, stepped, steppedBack, ev75: st75.evaluation,
    };
  });
  check('CA1 attack preview synchronizes retimed pose sampling, half-open windows and event states at the same attack time without touching source keyframes',
    attackPreview.tl.authoringActive === false && attackPreview.tl.duration === 1.1 &&
    attackPreview.cfgEvent.clip_id === 'authored_sword_attack_v1' && attackPreview.cfgEvent.priority === 65 &&
    attackPreview.cfgEvent.retiming.length === 3 && Math.abs(attackPreview.cfgEvent.retiming[2].attack_time_s - 1.1) < 1e-9 &&
    attackPreview.e75.authored.clip_id === 'authored_sword_attack_v1' &&
    Math.abs(attackPreview.e75.authored.attack_time_s - 0.75) < 1e-9 && Math.abs(attackPreview.e75.authored.source_time_s - 0.7375) < 1e-9 &&
    Math.abs(attackPreview.e75.attack.source_time_s - 0.7375) < 1e-9 &&
    attackPreview.e75.attack.in_strike === true && attackPreview.e75.attack.active_windows[0].active === true &&
    attackPreview.e75.attack.collision_eligible === true &&
    attackPreview.e75.attack.collision_shapes.every((s) => s.world_position && s.world_position.every(Number.isFinite)) &&
    attackPreview.e75.attack.target_shapes.length === 3 &&
    Math.abs(attackPreview.e85.authored.attack_time_s - 0.85) < 1e-9 && Math.abs(attackPreview.e85.authored.source_time_s - 0.8125) < 1e-9 &&
    Math.abs(attackPreview.e85.attack.source_time_s - 0.8125) < 1e-9 && Math.abs(attackPreview.e85.authored.source_frame - 24.375) < 1e-6 &&
    Math.abs(attackPreview.e85.attack.source_frame - 24.375) < 1e-6 && attackPreview.e85.authored.frame === 24 && attackPreview.e85.attack.in_strike === true &&
    attackPreview.e85.attack.active_windows[0].active === false && attackPreview.e85.attack.collision_eligible === false &&
    attackPreview.midAttack.active_windows[0].active === true && attackPreview.midAttack.can_cancel === true && attackPreview.midAttack.in_recovery === true &&
    attackPreview.scrubLog.length === 0 && Math.abs(attackPreview.stepped - 1 / 30) < 1e-9 && Math.abs(attackPreview.steppedBack) < 1e-9 &&
    JSON.stringify(attackPreview.aPose) === JSON.stringify(attackPreview.bPose) &&
    Math.abs(attackPreview.aAttack.source_time_s - attackPreview.bAttack.source_time_s) < 1e-12,
    JSON.stringify({ tl: attackPreview.tl, cfgRetiming: attackPreview.cfgEvent.retiming, e75: { source: attackPreview.e75.attack.source_time_s, active: attackPreview.e75.attack.active_windows, inStrike: attackPreview.e75.attack.in_strike }, e85: { source: attackPreview.e85.attack.source_time_s, active: attackPreview.e85.attack.active_windows, collision: attackPreview.e85.attack.collision_eligible }, mid: attackPreview.midAttack.active_windows, scrubLog: attackPreview.scrubLog.length, stepped: attackPreview.stepped }));

  const extrasForParity = await page.evaluate(() => window.animationStudio.getParityExtras());
  const attackCfgForParity = await page.evaluate(() => window.animationStudio.getConfig());
  const ikOffForParity = await page.evaluate(() => ({ ...window.animationStudio.getIkConfig(), enabled: false }));
  const pCa1 = await parityAt(0.75, attackCfgForParity, attOff, ikOffForParity, null, extrasForParity, { duration: 1.1, looped: false });
  check('Rust and browser agree on CA1 retimed sampling, half-open windows, one-shot events, target shapes and collision-shape world transforms',
    pCa1.maxQAngle < 1e-6 && pCa1.attackOk && pCa1.jsAttack && pCa1.rustAttack &&
    Math.abs(pCa1.jsAttack.total_duration_s - 1.1) < 1e-9 && Math.abs(pCa1.jsAttack.source_time_s - 0.7375) < 1e-9 &&
    pCa1.jsAttack.active_windows[0].active === true && pCa1.jsAttack.collision_eligible === true &&
    pCa1.jsAttack.events.length === 4 && pCa1.jsAttack.target_shapes.length === 3 &&
    pCa1.jsAttack.collision_shapes.every((s) => s.world_position && s.world_position.every(Number.isFinite)),
    JSON.stringify({ maxQ: pCa1.maxQAngle, attackOk: pCa1.attackOk, js: pCa1.jsAttack && { source: pCa1.jsAttack.source_time_s, active: pCa1.jsAttack.active_windows, events: pCa1.jsAttack.events.length, shapes: pCa1.jsAttack.collision_shapes.map((s) => [s.id, s.world_position]), targets: pCa1.jsAttack.target_shapes.length } }));

  // Deterministic playback: one-shot events fire once across start/advance/end; replay resets; pause holds.
  await page.evaluate(() => { const api = window.animationStudio; api.setAttackDurations(0.7, 0.3, 0); api.setAttackTime(0); api.playAttack(); });
  await page.waitForFunction(() => !window.animationStudio.getAttackState().playing, null, { timeout: 10000 });
  await page.waitForTimeout(120);
  const play1 = await page.evaluate(() => ({ st: window.animationStudio.getAttackState(), tl: window.animationStudio.getTimeline() }));
  await page.evaluate(() => { const api = window.animationStudio; api.playAttack(); });
  await page.waitForFunction(() => !window.animationStudio.getAttackState().playing, null, { timeout: 10000 });
  await page.waitForTimeout(120);
  const play2 = await page.evaluate(() => ({ st: window.animationStudio.getAttackState(), tl: window.animationStudio.getTimeline() }));
  await page.evaluate(() => { const api = window.animationStudio; api.setAttackTime(0.1); api.playAttack(); });
  await page.waitForTimeout(70);
  await page.evaluate(() => { window.animationStudio.pauseAttack(); });
  const pause1 = await page.evaluate(() => ({ st: window.animationStudio.getAttackState(), tl: window.animationStudio.getTimeline() }));
  await page.waitForTimeout(180);
  const pause2 = await page.evaluate(() => ({ st: window.animationStudio.getAttackState(), tl: window.animationStudio.getTimeline() }));
  const logIds = (st) => st.eventLog.map((e) => `${e.id}:${e.kind}:${e.one_shot}:${e.attack_time_s.toFixed(3)}`).join('|');
  check('CA1 playback fires all one-shot markers exactly once on forward crossing (including end), replay is deterministic and scrubbing/pausing emit nothing',
    play1.st.eventLog.length === 4 && play2.st.eventLog.length === 4 && logIds(play1.st) === logIds(play2.st) &&
    play1.st.eventLog.map((e) => e.id).join(',') === 'sound_whoosh,impact_blade,sound_impact,sound_follow_through' &&
    play1.tl.playing === false && Math.abs(play1.st.attackTime - 1.0) < 1e-6 && Math.abs(play2.tl.time - 1.0) < 1e-6 &&
    Math.abs(pause1.tl.time - pause2.tl.time) < 1e-12 && pause1.st.playing === false &&
    pause1.st.eventLog.length === 0 && pause2.st.eventLog.length === 0 && play1.st.ledger?.canceled === false,
    JSON.stringify({ log1: logIds(play1.st), log2: logIds(play2.st), end1: play1.st.attackTime, pause: [pause1.tl.time, pause2.tl.time, pause1.st.eventLog.length] }));

  // Cancellation/interruption window checks + events/collision disabled.
  const cancelRes = await page.evaluate(() => {
    const api = window.animationStudio;
    api.setAttackTime(0.5);
    const rejected = api.cancelAttack();
    api.setAttackTime(0.75);
    const accepted = api.cancelAttack();
    const st = api.getAttackState();
    const recoveryPreview = api.evaluateAttackAt(0.78);
    const def = api.getAttackDraft(); const target = def.target_mannequin; const acc = api.getCollisionState().accuracy;
    const canceledCollision = api.evaluateAttackCollisionForParity(def, target, acc, { canceled: true, instanceId: 'cancel-check' });
    return { rejected, accepted, st: { canceled: st.canceled, status: st.status, playing: st.playing, attackTime: st.attackTime, ev: st.evaluation, ledger: st.ledger },
      recoveryPreview: { inRecovery: recoveryPreview.in_recovery, canCancel: recoveryPreview.can_cancel, recoveryActive: recoveryPreview.recovery_windows[0].active },
      canceledCollision: { canceled: canceledCollision.canceled, collision_eligible: canceledCollision.collision_eligible, contacts: canceledCollision.contacts.length, samples: canceledCollision.samples_evaluated, queries: canceledCollision.queries } };
  });
  check('CA1 cancel/recovery windows gate deterministic interruption; cancellation disables future events, collision eligibility and sweep queries',
    cancelRes.rejected.canceled === false && cancelRes.rejected.reason === 'outside_cancel_recovery_window' &&
    cancelRes.accepted.canceled === true && Math.abs(cancelRes.accepted.attack_time_s - 0.75) < 1e-9 &&
    cancelRes.accepted.in_recovery === true && cancelRes.accepted.can_cancel === true &&
    cancelRes.accepted.active_windows.includes('active_strike') && cancelRes.accepted.events_enabled === false && cancelRes.accepted.collision_eligible === false &&
    cancelRes.st.canceled?.canceled === true && cancelRes.st.playing === false && cancelRes.st.ledger?.canceled === true &&
    cancelRes.st.ev.canceled === true && cancelRes.st.ev.events_enabled === false && cancelRes.st.ev.collision_eligible === false &&
    cancelRes.recoveryPreview.inRecovery === true && cancelRes.recoveryPreview.canCancel === true && cancelRes.recoveryPreview.recoveryActive === true &&
    cancelRes.canceledCollision.canceled === true && cancelRes.canceledCollision.collision_eligible === false &&
    cancelRes.canceledCollision.contacts === 0 && cancelRes.canceledCollision.samples === 0 && cancelRes.canceledCollision.queries === 0,
    JSON.stringify(cancelRes));

  // Optional recovery phase control + arbitrary custom marker editing.
  const recoveryState = await page.evaluate(() => {
    const api = window.animationStudio;
    api.setAttackDurations(0.7, 0.3, 0);
    const added = api.addAttackRecoveryPhase();
    const draft = api.getAttackDraft();
    const ev = api.getAttackEvaluation();
    const beforeMarkers = draft.markers.length;
    api.setAttackTime(0.75);
    const custom = api.addAttackMarkerAtPlayhead();
    const afterCustom = api.getAttackDraft();
    const deleted = custom ? api.deleteAttackItem('markers', custom.id) : false;
    const win = api.addAttackWindow('recovery_windows');
    api.setAttackDurations(0.7, 0.2, 0.1);
    const recEval = api.getAttackEvaluation();
    return { added, draftMarkers: draft.markers.map((m) => [m.id, m.role, m.source_time_s, m.attack_time_s]), ev: { total: ev.total_duration_s, segments: ev.segments.map((s) => [s.role, s.attack_span_s]) }, beforeMarkers, custom, afterCustomLen: afterCustom.markers.length, afterDeleteLen: api.getAttackDraft().markers.length, deleted, win, recEval: { total: recEval.total_duration_s, inRecoveryAt95: api.evaluateAttackAt(0.95).in_recovery, segments: recEval.segments.map((s) => [s.role, s.attack_span_s]) } };
  });
  check('CA1 supports arbitrary retiming markers and an independent optional recovery phase with its own duration and preview segment',
    recoveryState.added && recoveryState.beforeMarkers === 4 && recoveryState.draftMarkers.some((m) => m[1] === 'recovery') &&
    recoveryState.ev.segments.length === 3 && recoveryState.ev.segments[2][0] === 'recovery' &&
    recoveryState.custom && recoveryState.afterCustomLen === 5 && recoveryState.deleted && recoveryState.afterDeleteLen === 4 &&
    Math.abs(recoveryState.recEval.total - 1.0) < 1e-9 && recoveryState.recEval.segments.length === 3 && Math.abs(recoveryState.recEval.segments[2][1] - 0.1) < 1e-9,
    JSON.stringify(recoveryState));

  // Versioned attack-definition persistence remains separate from source animation.
  const ca1Saved = await page.evaluate(async () => {
    const api = window.animationStudio;
    api.setAttackDurations(0.7, 0.3, 0);
    api.exitAttackPreview();
    await api.resetAttackExample();
    const def = api.getAttackDraft();
    const edit = JSON.parse(JSON.stringify(def));
    edit.events.find((e) => e.id === 'impact_blade').label = 'impact edited CA2';
    edit.target_mannequin.crouch = 0.25;
    api.setAttackDraft(edit);
    const saved = await api.saveAttackDefinition();
    const list = await (await fetch('/api/studio/attack-definitions')).json();
    const anims = await (await fetch('/api/animations')).json();
    const authoredList = await (await fetch('/api/studio/authored-clips')).json();
    return { saved: { saved: saved.saved, immutable: saved.source_animations_immutable, attack_id: saved.attack_id, schema: saved.schema_version, total: saved.definition.markers[saved.definition.markers.length - 1].attack_time_s },
      store: { dir: list.store_dir, keys: Object.keys(list.definitions || {}), label: list.definitions?.attack_sword_slash_ca1_v1?.events.find((e) => e.id === 'impact_blade')?.label, crouch: list.definitions?.attack_sword_slash_ca1_v1?.target_mannequin?.crouch, warnings: list.warnings, immutable: list.source_animations_immutable, trackedLabel: list.tracked_example?.events.find((e) => e.id === 'impact_blade')?.label, trackedFp: list.tracked_example?.source_content_fingerprint, savedFp: list.definitions?.attack_sword_slash_ca1_v1?.source_content_fingerprint },
      animCount: anims.animations.length, importedCount: anims.imported_count, authoredList: authoredList.clips.length };
  });
  check('CA1/CA2 versioned attack definitions save only to the separate attack store with source fingerprint and target/shape data intact',
    ca1Saved.saved.saved && ca1Saved.saved.immutable && ca1Saved.saved.schema === 1 && Math.abs(ca1Saved.saved.total - 1.0) < 1e-9 &&
    ca1Saved.store.immutable && ca1Saved.store.dir.includes('attack_definitions') && !ca1Saved.store.dir.includes('imported_animations') &&
    ca1Saved.store.keys.includes('attack_sword_slash_ca1_v1') && ca1Saved.store.label === 'impact edited CA2' &&
    Math.abs(ca1Saved.store.crouch - 0.25) < 1e-9 && ca1Saved.store.trackedLabel === 'Blade impact' &&
    ca1Saved.store.trackedFp === ca1Saved.store.savedFp && /^fnv1a64:[0-9a-f]{16}$/.test(ca1Saved.store.savedFp) &&
    ca1Saved.store.warnings.length === 0 && ca1Saved.animCount === 1 && ca1Saved.importedCount === 0 && ca1Saved.authoredList === 0,
    JSON.stringify(ca1Saved));

  await page.reload({ waitUntil: 'load' });
  await page.waitForFunction(() => window.animationStudio && window.animationStudio.isReady(), null, { timeout: 30000 });
  await page.waitForTimeout(200);
  const ca1Reloaded = await page.evaluate(async () => {
    const api = window.animationStudio;
    api.setCollisionAuto(false);
    const def = api.getAttackDraft();
    const beforeReset = { label: def.events.find((e) => e.id === 'impact_blade')?.label, crouch: def.target_mannequin?.crouch, total: api.getAttackEvaluation().total_duration_s };
    const restored = await api.resetAttackExample();
    const after = api.getAttackDraft();
    const list = await (await fetch('/api/studio/attack-definitions')).json();
    const authored = api.getAuthoringClips().authored_sword_attack_v1;
    return { beforeReset, restored: { label: restored.events.find((e) => e.id === 'impact_blade')?.label, crouch: restored.target_mannequin?.crouch, total: restored.markers[restored.markers.length - 1].attack_time_s },
      after: { label: after.events.find((e) => e.id === 'impact_blade')?.label, total: api.getAttackEvaluation().total_duration_s, validation: api.validateAttackDefinition(after) },
      storeLabel: list.definitions?.attack_sword_slash_ca1_v1?.events.find((e) => e.id === 'impact_blade')?.label,
      warnings: list.warnings, authoredKeys: authored?.keyframes?.length, authoredFrames: authored?.keyframes?.map((k) => k.frame) };
  });
  check('CA1 saved attack definition reloads from the versioned store and Reset restores the tracked example without changing the source clip',
    ca1Reloaded.beforeReset.label === 'impact edited CA2' && Math.abs(ca1Reloaded.beforeReset.crouch - 0.25) < 1e-9 &&
    Math.abs(ca1Reloaded.beforeReset.total - 1.0) < 1e-9 && ca1Reloaded.restored.label === 'Blade impact' &&
    Math.abs(ca1Reloaded.restored.crouch) < 1e-9 && Math.abs(ca1Reloaded.after.total - 1.0) < 1e-9 &&
    ca1Reloaded.after.validation.ok && ca1Reloaded.storeLabel === 'Blade impact' &&
    ca1Reloaded.warnings.length === 0 && ca1Reloaded.authoredKeys === 6 && ca1Reloaded.authoredFrames.join(',') === '0,8,14,18,24,30',
    JSON.stringify(ca1Reloaded));

  // CA1 visual evidence panel.
  await page.evaluate(() => { const sc = document.querySelector('#studio-attack-section'); if (sc) sc.scrollIntoView({ block: 'start' }); });
  await page.waitForTimeout(220);
  const ca1PanelFile = path.join(REVIEW, 'animation_studio_combat_authoring_ca1.png');
  await page.screenshot({ path: ca1PanelFile });
  fs.copyFileSync(ca1PanelFile, path.join(PREVIEW, 'animation_studio_combat_authoring_ca1.png'));

  // ---------- CA2 collision shape authoring, sweep scenarios, target mannequin & parity ----------
  const ca2UiStatic = await page.evaluate(() => {
    const api = window.animationStudio;
    api.setCollisionAuto(false);
    const ids = ['studio-collision-section', 'collision-eval-btn', 'collision-repeat-btn', 'collision-auto-toggle', 'collision-reference-toggle',
      'collision-scenario', 'collision-apply-scenario-btn', 'collision-target-x', 'collision-target-y', 'collision-target-z', 'collision-target-yaw',
      'collision-target-height', 'collision-target-width', 'collision-target-crouch', 'collision-target-shield', 'collision-target-vx', 'collision-target-vy',
      'collision-add-sphere-btn', 'collision-add-capsule-btn', 'collision-add-box-btn', 'collision-shape-list', 'collision-sample-spacing',
      'collision-max-rotation', 'collision-max-substeps', 'collision-summary', 'collision-contacts', 'collision-reference', 'collision-diagnostics',
      'collision-overlay-shapes', 'collision-overlay-ghosts', 'collision-overlay-paths', 'collision-overlay-contacts', 'collision-overlay-target'];
    const missing = ids.filter((id) => !document.getElementById(id));
    const cards = document.querySelectorAll('#collision-shape-list .collision-shape-card').length;
    const draft = api.getAttackDraft();
    api.enterAttackPreview('attack_sword_slash_ca1_v1');
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    const st = api.getAttackState();
    const val = st.validation;
    api.exitAttackPreview();
    return { missing, cards, shapeCount: draft.collision_shapes.length, targetKeys: Object.keys(draft.target_mannequin || {}), sweep: draft.sweep_interface, val, sectionText: document.getElementById('studio-collision-section')?.textContent || '' };
  });
  check('CA2 exposes editable sphere/capsule/oriented-box shape cards, target mannequin controls, sweep accuracy, overlays and offline diagnostics',
    ca2UiStatic.missing.length === 0 && ca2UiStatic.cards === 3 && ca2UiStatic.shapeCount === 3 &&
    ['position_m', 'yaw_deg', 'height_scale', 'width_scale', 'crouch', 'shield_blocking', 'velocity_m_s'].every((k) => ca2UiStatic.targetKeys.includes(k)) &&
    ca2UiStatic.sweep.implementation_status === 'ca2_offline_sweep' && ca2UiStatic.val.ok &&
    ['sphere', 'capsule', 'box'].every((t) => ca2UiStatic.sectionText.includes(t)) &&
    ca2UiStatic.sectionText.includes('Target mannequin') && ca2UiStatic.sectionText.includes('half-open'),
    JSON.stringify({ missing: ca2UiStatic.missing, cards: ca2UiStatic.cards, targetKeys: ca2UiStatic.targetKeys, sweep: ca2UiStatic.sweep }));

  // Shape/target editing through actual DOM controls + joint attachment world transform + delete.
  const ca2Edit = await page.evaluate(() => {
    const api = window.animationStudio;
    api.setCollisionAuto(false);
    const before = api.getAttackDraft();
    const beforeCount = before.collision_shapes.length;
    const fire = (el, type) => el.dispatchEvent(new Event(type, { bubbles: true }));
    document.getElementById('collision-add-box-btn').click();
    let draft = api.getAttackDraft();
    const added = draft.collision_shapes[draft.collision_shapes.length - 1];
    const addedId = added.id;
    let card = document.querySelector(`[data-collision-shape-card="${addedId}"]`);
    const localY = card.querySelector('[data-collision-shape-field="local_y"]');
    localY.value = '0.55'; fire(localY, 'input');
    const dimX = card.querySelector('[data-collision-shape-field="dim_x"]');
    dimX.value = '0.22'; fire(dimX, 'input');
    const kindSel = card.querySelector('[data-collision-shape-field="attachment_kind"]');
    kindSel.value = 'joint'; fire(kindSel, 'change');
    card = document.querySelector(`[data-collision-shape-card="${addedId}"]`);
    const jointInput = card.querySelector('[data-collision-shape-field="attachment_joint"]');
    jointInput.value = 'mixamorig:Spine2'; fire(jointInput, 'input');
    const orientZ = card.querySelector('[data-collision-shape-field="orient_z"]');
    orientZ.value = '30'; fire(orientZ, 'input');
    const roleSel = card.querySelector('[data-collision-shape-field="role"]');
    roleSel.value = 'hurtbox'; fire(roleSel, 'change');
    draft = api.getAttackDraft();
    const edited = draft.collision_shapes.find((s) => s.id === addedId);
    // Target controls via DOM.
    const tx = document.getElementById('collision-target-x'); tx.value = '0.12'; fire(tx, 'input');
    const ty = document.getElementById('collision-target-y'); ty.value = '1.35'; fire(ty, 'input');
    const yaw = document.getElementById('collision-target-yaw'); yaw.value = '150'; fire(yaw, 'input');
    const crouch = document.getElementById('collision-target-crouch'); crouch.value = '0.4'; fire(crouch, 'input');
    const shield = document.getElementById('collision-target-shield'); shield.checked = true; fire(shield, 'change');
    const height = document.getElementById('collision-target-height'); height.value = '1.1'; fire(height, 'input');
    const acc = document.getElementById('collision-sample-spacing'); acc.value = '0.05'; fire(acc, 'input');
    const targetNow = api.getAttackDraft().target_mannequin;
    const accNow = api.getAttackDraft().sweep_interface;
    // Reset local offset to zero before comparing joint-attached world transform to the posed joint head.
    const zeroCard = document.querySelector(`[data-collision-shape-card="${addedId}"]`);
    for (const field of ['local_x', 'local_y', 'local_z']) {
      const el = zeroCard.querySelector(`[data-collision-shape-field="${field}"]`);
      el.value = '0'; fire(el, 'input');
    }
    // Evaluate live shape world transform and compare to final FK joint head.
    api.enterAttackPreview('attack_sword_slash_ca1_v1');
    api.setAttackTime(0.4);
    const ev = api.getEvaluation();
    const shapeNow = ev.attack.collision_shapes.find((s) => s.id === addedId);
    const spineIdx = api.getPayload().joints.indexOf('mixamorig:Spine2');
    const jointHead = ev.joint_heads[spineIdx];
    const jointErr = shapeNow?.world_position ? Math.hypot(...shapeNow.world_position.map((v, i) => v - jointHead[i])) : 999;
    // Add and delete a shape window on the blade capsule.
    const blade = draft.collision_shapes.find((s) => s.id === 'sword_blade_capsule');
    const winCountBefore = blade.source_windows.length;
    const newWin = api.addCollisionShapeWindow('sword_blade_capsule');
    const winCountAfter = api.getAttackDraft().collision_shapes.find((s) => s.id === 'sword_blade_capsule').source_windows.length;
    const deletedWin = api.deleteCollisionShapeWindow('sword_blade_capsule', newWin.id);
    const delCardBtn = document.querySelector(`[data-collision-shape-card="${addedId}"] [data-collision-shape-action="delete"]`);
    delCardBtn.click();
    const countAfterDelete = api.getAttackDraft().collision_shapes.length;
    api.exitAttackPreview();
    return { beforeCount, addedId, edited: { local_translation: edited?.local_translation, dimensions_m: edited?.dimensions_m, attachment_kind: edited?.attachment_kind, attachment_joint: edited?.attachment_joint, local_rotation_xyzw: edited?.local_rotation_xyzw, role: edited?.role }, targetNow, accNow, shapeNow: { position: shapeNow?.world_position, attachment_kind: shapeNow?.attachment_kind, joint: shapeNow?.attachment_joint }, jointHead, jointErr, winCountBefore, newWin, winCountAfter, deletedWin, countAfterDelete };
  });
  check('CA2 shape editor edits dimensions, local position, orientation, role, attachment kind/joint, windows and target mannequin controls; joint-attached world transform matches final composed FK/IK',
    ca2Edit.edited.local_translation[1] === 0.55 && ca2Edit.edited.dimensions_m[0] === 0.22 &&
    ca2Edit.edited.attachment_kind === 'joint' && ca2Edit.edited.attachment_joint === 'mixamorig:Spine2' && ca2Edit.edited.role === 'hurtbox' &&
    Math.abs(ca2Edit.edited.local_rotation_xyzw[2]) > 0.1 &&
    Math.abs(ca2Edit.targetNow.position_m[0] - 0.12) < 1e-9 && Math.abs(ca2Edit.targetNow.position_m[1] - 1.35) < 1e-9 &&
    Math.abs(ca2Edit.targetNow.yaw_deg - 150) < 1e-9 && Math.abs(ca2Edit.targetNow.crouch - 0.4) < 1e-9 &&
    ca2Edit.targetNow.shield_blocking === true && Math.abs(ca2Edit.targetNow.height_scale - 1.1) < 1e-9 &&
    Math.abs(ca2Edit.accNow.sample_spacing_m - 0.05) < 1e-9 &&
    ca2Edit.shapeNow.attachment_kind === 'joint' && ca2Edit.jointErr < 1e-3 &&
    ca2Edit.winCountBefore === 1 && ca2Edit.winCountAfter === 2 && ca2Edit.deletedWin && ca2Edit.countAfterDelete === ca2Edit.beforeCount,
    JSON.stringify(ca2Edit));

  // Reset tracked example/target/accuracy before deterministic CA2 scenarios.
  await page.evaluate(async () => {
    const api = window.animationStudio;
    api.setCollisionAuto(false);
    api.setCollisionCompareReference(true);
    await api.resetAttackExample();
    // CA2 offline sweep scenarios remain authored against the standalone
    // full-body attack pose; CA3's tracked default is upper-body + locomotion.
    const ca2Def = JSON.parse(JSON.stringify(api.getAttackDraft()));
    ca2Def.locomotion_policy = 'full_body_override';
    api.setAttackDraft(ca2Def);
    api.enterAttackPreview('attack_sword_slash_ca1_v1');
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
  });
  const ca2ScenarioData = await page.evaluate(async () => {
    const api = window.animationStudio;
    const names = ['contact', 'reach_miss', 'crouch_miss', 'shield_block', 'moving_target', 'narrow_fast', 'instant_impact'];
    const out = {};
    const state = api.getState();
    for (const name of names) {
      const scenarioRust = await api.applyCollisionScenario(name);
      const def = api.getAttackDraft();
      const cfg = api.getConfig();
      const extras = api.getParityExtras();
      const att = { ...api.getAttentionConfig(), enabled: false };
      const ik = { ...api.getIkConfig(), enabled: false };
      const sh = { ...api.getShieldTargetConfig(), enabled: false };
      const acc = JSON.parse(JSON.stringify(api.getCollisionState().accuracy));
      const localJs = api.evaluateAttackCollisionForParity(def, JSON.parse(JSON.stringify(def.target_mannequin)), acc, {
        instanceId: `verify-${name}`, compareReference: true, renderFps: 30, config: cfg,
        attentionOverride: att, ikOverride: ik, shieldOverride: sh,
        authoredClips: extras.authored_clips, contactCorrection: extras.contact_correction, equipment: extras.equipment, equipmentOverride: extras.equipment_override,
      });
      const rust = scenarioRust || api.getCollisionState().result;
      out[name] = { local: JSON.parse(JSON.stringify(localJs)), rust: JSON.parse(JSON.stringify(rust)), def: JSON.parse(JSON.stringify(def)), cfg: JSON.parse(JSON.stringify(cfg)), extras, state, err: scenarioRust ? null : 'async sweep failed' };
    }
    // Repeated-hit ledger on the contact scenario (local parity + async Rust UI result).
    await api.applyCollisionScenario('contact');
    const first = api.getCollisionState().result;
    const def = api.getAttackDraft(); const cfg = api.getConfig(); const extras = api.getParityExtras();
    const att = { ...api.getAttentionConfig(), enabled: false }, ik = { ...api.getIkConfig(), enabled: false }, sh = { ...api.getShieldTargetConfig(), enabled: false };
    const accRepeat = JSON.parse(JSON.stringify(api.getCollisionState().accuracy));
    const repeatLocal = api.evaluateAttackCollisionForParity(def, JSON.parse(JSON.stringify(def.target_mannequin)), accRepeat, {
      instanceId: first.instance_id, alreadyHitKeys: first.ledger_keys, compareReference: false, config: cfg,
      attentionOverride: att, ikOverride: ik, shieldOverride: sh,
      authoredClips: extras.authored_clips, contactCorrection: extras.contact_correction, equipment: extras.equipment, equipmentOverride: extras.equipment_override,
    });
    const repeatRust = await api.runCollisionSweep({ alreadyHitKeys: first.ledger_keys, instanceId: first.instance_id });
    const repeatBody = { state, revision: 12, timeline_time: 0.4, config_override: cfg, attention_override: att, ik_override: ik, shield_target_override: sh,
      attack_override: def, authored_clips_override: extras.authored_clips, contact_correction_override: extras.contact_correction,
      equipment_override: extras.equipment_override, compare_reference: false, render_fps: 30, instance_id: first.instance_id, already_hit_keys: first.ledger_keys };
    // Budget saturation via accuracy override (local parity + direct Rust endpoint).
    const satLocal = api.evaluateAttackCollisionForParity(def, def.target_mannequin, { sample_spacing_m: 0.001, max_rotation_per_step_deg: 1, max_substeps: 2 }, { instanceId: 'budget-check', compareReference: false });
    const satBody = { ...repeatBody, instance_id: 'budget-check', already_hit_keys: [], accuracy_override: { sample_spacing_m: 0.001, max_rotation_per_step_deg: 1, max_substeps: 2 } };
    const satRustResp = await (await fetch('/api/studio/collision/evaluate', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(satBody) })).json();
    // Render FPS independence (presentation fps echoed only).
    const fpsResults = [];
    for (const fps of [15, 30, 60, 144]) {
      const r = api.evaluateAttackCollisionForParity(def, def.target_mannequin, api.getCollisionState().accuracy, { instanceId: fps === 15 ? 'fps-independent' : 'other-instance', compareReference: false, renderFps: fps });
      fpsResults.push({ fps, contacts: r.contacts.length, samples: r.samples_evaluated, queries: r.queries, substeps: r.substeps_evaluated, time: r.contacts[0]?.attack_time_s, pos: r.contacts[0]?.position, ignored: r.presentation_fps_ignored, independent: r.sampling_independent_of_render_fps });
    }
    out.__repeat = { local: repeatLocal, rust: repeatRust, err: repeatRust ? null : 'repeat sweep failed' };
    out.__budget = { local: satLocal, rust: satRustResp.evaluation || satRustResp, err: satRustResp.error || null };
    out.__fps = fpsResults;
    return out;
  });
  const ca2ContactsKey = (r) => (r?.contacts || []).map((c) => `${c.outcome}:${c.shape_id}:${c.target_shape_id}:${c.event_mode}`).join('|');
  const maxDelta = (a, b) => Math.max(0, ...a.map((v, i) => Math.abs(v - b[i])));
  let ca2ParityOk = true; const ca2ParityDetail = {};
  for (const name of ['contact', 'reach_miss', 'crouch_miss', 'shield_block', 'moving_target', 'narrow_fast', 'instant_impact']) {
    const d = ca2ScenarioData[name];
    const loc = d.local, rust = d.rust;
    let ok = !d.err && loc && rust && ca2ContactsKey(loc) === ca2ContactsKey(rust) &&
      loc.samples_evaluated === rust.samples_evaluated && loc.queries === rust.queries &&
      loc.substeps_evaluated === rust.substeps_evaluated && loc.canceled === rust.canceled &&
      loc.collision_eligible === rust.collision_eligible && loc.miss === rust.miss &&
      loc.duplicate_contacts_suppressed === rust.duplicate_contacts_suppressed &&
      loc.reference?.agreement === true && rust.reference?.agreement === true &&
      loc.reference?.contact_presence_match === true && loc.reference?.outcome_match === true &&
      loc.reference?.samples_evaluated === rust.reference?.samples_evaluated && loc.reference?.queries === rust.reference?.queries &&
      loc.sweep_paths.length === rust.sweep_paths.length && loc.sweep_samples.length === rust.sweep_samples.length;
    let maxPos = 0, maxTime = 0;
    if (ok) for (let i = 0; i < loc.contacts.length; i++) {
      maxPos = Math.max(maxPos, maxDelta(loc.contacts[i].position, rust.contacts[i].position));
      maxTime = Math.max(maxTime, Math.abs(loc.contacts[i].attack_time_s - rust.contacts[i].attack_time_s));
      ok = ok && maxPos < 1e-3 && maxTime < 1e-4 && loc.contacts[i].event_mode === rust.contacts[i].event_mode && loc.contacts[i].one_shot === rust.contacts[i].one_shot;
    }
    ca2ParityOk = ca2ParityOk && ok;
    ca2ParityDetail[name] = { ok, contacts: ca2ContactsKey(loc), samples: [loc.samples_evaluated, rust.samples_evaluated], queries: [loc.queries, rust.queries], substeps: [loc.substeps_evaluated, rust.substeps_evaluated], ref: [loc.reference?.agreement, rust.reference?.agreement], maxPos, maxTime, err: d.err };
  }
  check('CA2 offline sweep matches dense reference and Rust evaluator across contact, reach miss, crouch pass-over, shield block, moving target, narrow fast swing and instant one-shot scenarios',
    ca2ParityOk && Object.values(ca2ParityDetail).every((d) => d.ok),
    JSON.stringify(ca2ParityDetail));
  check('CA2 scenarios demonstrate contact, insufficient-reach miss, crouch pass-over, shield interception, moving target, narrow fast swing and one-shot impact volume semantics',
    ca2ContactsKey(ca2ScenarioData.contact.local) === 'hit:sword_blade_capsule:target_torso_box:swept' &&
    ca2ScenarioData.reach_miss.local.miss === true && ca2ScenarioData.reach_miss.local.contacts.length === 0 &&
    ca2ScenarioData.crouch_miss.local.miss === true && ca2ScenarioData.crouch_miss.local.contacts.length === 0 &&
    ca2ContactsKey(ca2ScenarioData.shield_block.local) === 'blocked:sword_blade_capsule:target_shield_box:swept' &&
    ca2ScenarioData.shield_block.local.contacts[0].attack_time_s < ca2ScenarioData.contact.local.contacts[0].attack_time_s &&
    ca2ContactsKey(ca2ScenarioData.moving_target.local) === 'hit:sword_blade_capsule:target_torso_box:swept' &&
    Math.abs(ca2ScenarioData.moving_target.local.contacts[0].attack_time_s - ca2ScenarioData.contact.local.contacts[0].attack_time_s) > 5e-5 &&
    ca2ContactsKey(ca2ScenarioData.narrow_fast.local) === 'hit:sword_blade_capsule:target_torso_box:swept' &&
    ca2ScenarioData.narrow_fast.local.contacts[0].attack_time_s > ca2ScenarioData.contact.local.contacts[0].attack_time_s &&
    ca2ContactsKey(ca2ScenarioData.instant_impact.local) === 'hit:sword_impact_sphere:target_lower_box:instant' &&
    ca2ScenarioData.instant_impact.local.contacts[0].one_shot === true &&
    ca2ScenarioData.instant_impact.local.samples_evaluated <= 3 && ca2ScenarioData.instant_impact.local.queries === 3,
    JSON.stringify(Object.fromEntries(Object.entries(ca2ScenarioData).filter(([k]) => k[0] !== '_').map(([k, v]) => [k, { contacts: ca2ContactsKey(v.local), miss: v.local?.miss, samples: v.local?.samples_evaluated, queries: v.local?.queries }]))));

  const repeatLocal = ca2ScenarioData.__repeat.local, repeatRust = ca2ScenarioData.__repeat.rust;
  check('CA2 prevents repeated hits from the same attack instance within a sweep and via the per-instance target hit ledger',
    repeatLocal.contacts.length === 0 && repeatRust.contacts.length === 0 &&
    repeatLocal.previously_hit_suppressed >= 1 && repeatRust.previously_hit_suppressed >= 1 &&
    ca2ScenarioData.contact.local.duplicate_contacts_suppressed >= 1 && ca2ScenarioData.contact.rust.duplicate_contacts_suppressed >= 1 &&
    repeatLocal.collision_eligible === true && repeatRust.collision_eligible === true && !ca2ScenarioData.__repeat.err,
    JSON.stringify({ local: { contacts: repeatLocal.contacts.length, prev: repeatLocal.previously_hit_suppressed }, rust: { contacts: repeatRust.contacts.length, prev: repeatRust.previously_hit_suppressed }, contactDuplicate: [ca2ScenarioData.contact.local.duplicate_contacts_suppressed, ca2ScenarioData.contact.rust.duplicate_contacts_suppressed] }));

  const satLocal = ca2ScenarioData.__budget.local, satRust = ca2ScenarioData.__budget.rust;
  check('CA2 reports bounded adaptive subdivision budget exhaustion honestly and agrees between Rust and browser',
    satLocal.subdivision_budget_exhausted === true && satRust.subdivision_budget_exhausted === true &&
    satLocal.budget_exhausted_windows.length > 0 && satRust.budget_exhausted_windows.length > 0 &&
    satLocal.max_substeps === 2 && satRust.max_substeps === 2 &&
    satLocal.samples_evaluated === satRust.samples_evaluated && satLocal.queries === satRust.queries &&
    satLocal.substeps_evaluated >= 2 && satRust.substeps_evaluated >= 2 &&
    satLocal.result_status === 'uncertain_incomplete' && satRust.result_status === 'uncertain_incomplete' &&
    satLocal.uncertain === true && satRust.uncertain === true && satLocal.incomplete === true && satRust.incomplete === true &&
    (satLocal.warnings || []).length > 0 && (satRust.warnings || []).length > 0 && !ca2ScenarioData.__budget.err,
    JSON.stringify({ local: { samples: satLocal.samples_evaluated, queries: satLocal.queries, substeps: satLocal.substeps_evaluated, budget: satLocal.subdivision_budget_exhausted }, rust: { samples: satRust.samples_evaluated, queries: satRust.queries, substeps: satRust.substeps_evaluated, budget: satRust.subdivision_budget_exhausted } }));

  const fpsRuns = ca2ScenarioData.__fps;
  check('CA2 offline sweep outcomes, contacts, sample/query counts and costs are independent of rendering frame rate',
    fpsRuns.every((r) => r.ignored === r.fps && r.independent === true) &&
    fpsRuns.every((r) => r.contacts === fpsRuns[0].contacts && r.samples === fpsRuns[0].samples && r.queries === fpsRuns[0].queries &&
      r.substeps === fpsRuns[0].substeps && Math.abs(r.time - fpsRuns[0].time) < 1e-12 && maxDelta(r.pos, fpsRuns[0].pos) < 1e-12),
    JSON.stringify(fpsRuns));

  // CA2 code-review regression checks (JS mirror matches Rust unit tests).
  const ca2Review = await page.evaluate(() => {
    const api = window.animationStudio;
    const target = { id: 'target_mannequin_v1', position_m: [0, 0, 0], yaw_deg: 0, height_scale: 1, width_scale: 1, crouch: 0, shield_blocking: false, velocity_m_s: [0, 0] };
    const shape = (id, mode, instant = null) => ({ id, shape_type: 'sphere', dimensions_m: [0.05, 0.05, 0.05], event_mode: mode, one_shot: mode === 'instant', instant_attack_time_s: instant, source_windows: [] });
    const win = (id, s, e) => ({ id, attack_start_s: s, attack_end_s: e, source_start_s: s, source_end_s: e });
    const mkSpec = (shapes, active = win('active', 0, 1)) => ({ attack_id: 'attack_synthetic', active_windows: [active], shapes, retime_points: [], source_keyframe_times_s: [] });
    const acc = (patch = {}) => ({ sample_spacing_m: 10, max_rotation_per_step_deg: 180, max_substeps: 512, max_time_step_s: 10, ...patch });
    const samplerFor = (ids, posFn) => (t) => ids.map((id) => ({ id, position: posFn(t, id), orientation_xyzw: [0, 0, 0, 1] }));
    const out = {};

    // Out-and-back trajectory: source-keyframe seed catches it; time cap catches it without seed; both-off misses.
    const path = (t) => { const x = t <= 0.5 ? -1 + 2 * t : -2 * (t - 0.5); return [x, 0, 1.08]; };
    const shoot = (t) => [{ id: 'weapon', position: path(t), orientation_xyzw: [0, 0, 0, 1] }];
    const specSeed = mkSpec([shape('weapon', 'swept')]); specSeed.source_keyframe_times_s = [0.5];
    out.keyframeSeed = api.solveCollisionCoreForParity(specSeed, target, acc(), {}, false, null, shoot);
    const specNoSeed = mkSpec([shape('weapon', 'swept')]);
    out.noSeedMiss = api.solveCollisionCoreForParity(specNoSeed, target, acc(), {}, false, null, shoot);
    out.timeCap = api.solveCollisionCoreForParity(specNoSeed, target, acc({ max_time_step_s: 0.05 }), {}, false, null, shoot);

    // Fast target crossing stationary weapon driven by relative target motion.
    const fastTarget = { ...target, position_m: [-2, 0, 0], velocity_m_s: [4, 0] };
    out.fastTarget = api.solveCollisionCoreForParity(mkSpec([shape('weapon', 'swept')]), fastTarget, acc({ sample_spacing_m: 0.5 }), {}, false, null, samplerFor(['weapon'], () => [0, 0, 1.08]));

    // Short shape-specific window seeded at its boundaries.
    const shortShape = shape('weapon', 'swept'); shortShape.source_windows = [win('short_window', 0.4, 0.45)];
    out.shortWindow = api.solveCollisionCoreForParity(mkSpec([shortShape]), target, acc(), {}, false, null, samplerFor(['weapon'], (t, _id) => Math.abs(t - 0.4) < 1e-6 ? [0, 0, 1.08] : [5, 0, 5]));

    // Instant candidate at 0.2 precedes swept candidate at 0.3; ledger resolves globally.
    const swept = shape('weapon_swept', 'swept'); swept.source_windows = [win('swept_window', 0.3, 0.5)];
    const inst = shape('weapon_instant', 'instant', 0.2);
    const instSpec = mkSpec([swept, inst], win('active', 0.1, 0.6));
    out.instantBeforeSwept = api.solveCollisionCoreForParity(instSpec, target, acc({ sample_spacing_m: 0.025, max_rotation_per_step_deg: 15, max_time_step_s: 0.05 }), {}, false, null, samplerFor(['weapon_swept', 'weapon_instant'], () => [0, 0, 1.08]));

    // Budget exhaustion marks result uncertain/incomplete.
    out.exhausted = api.solveCollisionCoreForParity(mkSpec([shape('weapon', 'swept')]), target, acc({ sample_spacing_m: 0.001, max_rotation_per_step_deg: 1, max_substeps: 2, max_time_step_s: 0.05 }), { compareReference: true }, false, null, samplerFor(['weapon'], (t, _id) => [-(t - 0.5) * (t - 0.5) * 4, 0, 1.08]));

    // Dense reference is independently uniform-sampled and catches a 0.25 s pulse the coarse adaptive grid misses.
    const pulse = (t) => { const x = t <= 0.25 ? -1 + 4 * t : -(4 / 3) * (t - 0.25); return [x, 0, 1.08]; };
    out.denseIndependent = api.solveCollisionCoreForParity(mkSpec([shape('weapon', 'swept')]), target, acc({ max_time_step_s: 0.5 }), { compareReference: true }, false, null, samplerFor(['weapon'], pulse));
    return out;
  });
  check('CA2 review: source-keyframe/time-cap/window seeding, relative target motion, chronological candidate resolution and uncertain budget reporting work in browser parity solver',
    !ca2Review.keyframeSeed.miss && ca2Review.keyframeSeed.contacts[0].outcome === 'hit' &&
    ca2Review.noSeedMiss.miss && !ca2Review.timeCap.miss && ca2Review.timeCap.contacts[0].outcome === 'hit' &&
    !ca2Review.fastTarget.miss && Math.abs(ca2Review.fastTarget.contacts[0].attack_time_s - 0.5) < 0.06 && ca2Review.fastTarget.samples_evaluated > 3 &&
    !ca2Review.shortWindow.miss && ca2Review.shortWindow.sweep_samples.some((s) => Math.abs(s.attack_time_s - 0.4) < 1e-9) &&
    ca2Review.instantBeforeSwept.contacts.length === 1 && ca2Review.instantBeforeSwept.contacts[0].event_mode === 'instant' &&
    ca2Review.instantBeforeSwept.contacts[0].shape_id === 'weapon_instant' && Math.abs(ca2Review.instantBeforeSwept.contacts[0].attack_time_s - 0.2) < 1e-9 &&
    ca2Review.instantBeforeSwept.instant_shapes.find((x) => x.shape_id === 'weapon_instant').status === 'contact' &&
    ca2Review.instantBeforeSwept.duplicate_contacts_suppressed >= 1 &&
    ca2Review.exhausted.subdivision_budget_exhausted === true && ca2Review.exhausted.result_status === 'uncertain_incomplete' &&
    ca2Review.exhausted.uncertain === true && ca2Review.exhausted.incomplete === true && ca2Review.exhausted.warnings.length > 0 &&
    ca2Review.exhausted.reference.agreement === false,
    JSON.stringify({ keyframeSeed: ca2Review.keyframeSeed.contacts, noSeed: ca2Review.noSeedMiss.miss, timeCap: ca2Review.timeCap.contacts, fast: ca2Review.fastTarget.contacts, short: ca2Review.shortWindow.contacts, instant: ca2Review.instantBeforeSwept.contacts, exhausted: { status: ca2Review.exhausted.result_status, warnings: ca2Review.exhausted.warnings } }));
  check('CA2 review: dense reference is independently time-sampled and detects an adaptive-grid endpoint blind spot',
    ca2Review.denseIndependent.miss === true && ca2Review.denseIndependent.reference.contacts === 1 &&
    ca2Review.denseIndependent.reference.contact_presence_match === false && ca2Review.denseIndependent.reference.agreement === false,
    JSON.stringify({ primaryMiss: ca2Review.denseIndependent.miss, reference: ca2Review.denseIndependent.reference }));

  // Performance regression guards: validation/fingerprint cache, pose dirty tracking, async sweep + stale rejection, overlay stability.
  const perfChecks = await page.evaluate(async () => {
    const api = window.animationStudio;
    api.setCollisionAuto(false);
    await api.resetAttackExample();
    api.enterAttackPreview('attack_sword_slash_ca1_v1');
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    // Cache validation/fingerprint across repeated syncs and draft edits.
    api.getAttackState();
    api.resetPerfCounters();
    for (let i = 0; i < 25; i++) api.getAttackState();
    const cacheBeforeEdit = api.getPerfCounters();
    api.setTargetMannequin({ crouch: 0.07 });
    for (let i = 0; i < 25; i++) api.getAttackState();
    const cacheAfterDraftEdit = api.getPerfCounters();
    api.invalidateSourceContentCache();
    api.getAttackState();
    const cacheAfterSourceInvalidate = api.getPerfCounters();
    await api.resetAttackExample();
    api.enterAttackPreview('attack_sword_slash_ca1_v1');
    // Camera-only change must not solve pose or upload geometry.
    api.setTimelineTime(0.62);
    await new Promise((r) => setTimeout(r, 140));
    api.resetPerfCounters();
    document.querySelector('[data-studio-view="side"]').click();
    await new Promise((r) => setTimeout(r, 180));
    const cameraOnly = api.getPerfCounters();
    // Paused idle after settling should do zero evaluations/renders and schedule zero frames.
    api.resetPerfCounters();
    await new Promise((r) => setTimeout(r, 260));
    const pausedIdle = api.getPerfCounters();
    const pausedIdleProfile = api.getProfileStats();
    // One evaluated pose request should render exactly one frame and be counted once.
    api.resetPerfCounters();
    api.setTimelineTime(0.63);
    await new Promise((r) => setTimeout(r, 180));
    const oneFrame = api.getPerfCounters();
    const oneFrameProfile = api.getProfileStats();
    // Playing advances pose dirty and evaluates/renders each frame; rAF/eval/render counters stay distinct and exact.
    api.setTimelineTime(0);
    api.setLoop(true);
    api.resetPerfCounters();
    api.setPlaying(true);
    await new Promise((r) => setTimeout(r, 260));
    api.setPlaying(false);
    await new Promise((r) => setTimeout(r, 60));
    const playing = api.getPerfCounters();
    const playingProfile = api.getProfileStats();
    // Async full sweep must not block the main thread; compare with raster frames.
    api.setCollisionCompareReference(true);
    api.resetPerfCounters();
    const frameDeltas = []; let active = true; let last = performance.now();
    const tick = (now) => { if (!active) return; frameDeltas.push(now - last); last = now; requestAnimationFrame(tick); };
    requestAnimationFrame(tick);
    const t0 = performance.now();
    const sweepPromise = api.runCollisionSweep({ compareReference: true });
    const sweepIsPromise = !!(sweepPromise && typeof sweepPromise.then === 'function');
    const sweepResult = await sweepPromise;
    const sweepElapsed = performance.now() - t0;
    await new Promise((r) => setTimeout(r, 120));
    active = false;
    const sweepCounters = api.getPerfCounters();
    const maxRafGap = Math.max(0, ...frameDeltas);
    // Stale sweep rejection: mutate target while request is in flight.
    api.resetPerfCounters();
    const stalePromise = api.runCollisionSweep({ compareReference: true });
    api.setTargetMannequin({ crouch: 0.11 });
    const staleRet = await stalePromise.catch(() => null);
    const staleState = api.getCollisionState();
    const staleCounters = api.getPerfCounters();
    // Overlay object stability across playback.
    await api.resetAttackExample();
    api.enterAttackPreview('attack_sword_slash_ca1_v1');
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setCollisionCompareReference(false);
    await api.applyCollisionScenario('contact');
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    const overlayBefore = JSON.parse(JSON.stringify(api.getCollisionState().overlayCounts));
    api.setLoop(true); api.setAttackTime(0); api.playAttack();
    await new Promise((r) => setTimeout(r, 900));
    api.pauseAttack();
    const overlayAfter = JSON.parse(JSON.stringify(api.getCollisionState().overlayCounts));
    return {
      cacheBeforeEdit, cacheAfterDraftEdit, cacheAfterSourceInvalidate,
      cameraOnly, pausedIdle, pausedIdleProfile, oneFrame, oneFrameProfile, playing, playingProfile,
      sweep: { isPromise: sweepIsPromise, elapsed_ms: sweepElapsed, max_raf_gap_ms: maxRafGap, raf_frames: frameDeltas.length, transport: sweepResult?.solver_transport, contacts: sweepResult?.contacts?.length, reference_agreement: sweepResult?.reference?.agreement, counters: sweepCounters },
      stale: { ret_null: staleRet === null, result_null: staleState.result === null, staleRejected: staleCounters.collisionStaleRejected, target_crouch: staleState.target?.crouch },
      overlayStable: { before: overlayBefore, after: overlayAfter, same: JSON.stringify(overlayBefore) === JSON.stringify(overlayAfter) },
    };
  });
  check('Performance: validation/fingerprint caches avoid repeated hashing and invalidate on draft/source changes',
    perfChecks.cacheBeforeEdit.validationComputations === 0 && perfChecks.cacheBeforeEdit.fingerprintComputations === 0 &&
    perfChecks.cacheAfterDraftEdit.validationComputations === 1 && perfChecks.cacheAfterDraftEdit.fingerprintComputations === 0 &&
    perfChecks.cacheAfterSourceInvalidate.validationComputations === 2 && perfChecks.cacheAfterSourceInvalidate.fingerprintComputations === 1,
    JSON.stringify(perfChecks));
  check('Performance: pose dirty tracking skips solveLocal/upload on camera-only and idle paused frames while playback still evaluates',
    perfChecks.cameraOnly.solveLocalCalls === 0 && perfChecks.cameraOnly.evaluateCalls === 0 && perfChecks.cameraOnly.geometryUploads === 0 && perfChecks.cameraOnly.renders >= 1 &&
    perfChecks.pausedIdle.solveLocalCalls === 0 && perfChecks.pausedIdle.evaluateCalls === 0 && perfChecks.pausedIdle.renders === 0 &&
    perfChecks.playing.solveLocalCalls > 0 && perfChecks.playing.evaluateCalls > 0 && perfChecks.playing.geometryUploads > 0 && perfChecks.playing.renders > 0,
    JSON.stringify({ cameraOnly: perfChecks.cameraOnly, pausedIdle: perfChecks.pausedIdle, playing: perfChecks.playing }));
  check('Performance: truly idle paused page stops scheduling animation frames (zero rAF ticks, renders, evals)',
    perfChecks.pausedIdle.rafTicks === 0 && perfChecks.pausedIdle.rafPending === false && perfChecks.pausedIdle.renders === 0 && perfChecks.pausedIdle.evaluateCalls === 0 &&
    perfChecks.pausedIdleProfile.rafTicks === 0 && perfChecks.pausedIdleProfile.evaluatedPoses === 0 && perfChecks.pausedIdleProfile.renderedFrames === 0,
    JSON.stringify({ pausedIdle: perfChecks.pausedIdle, profile: perfChecks.pausedIdleProfile }));
  check('Performance: rendered-frame instrumentation counts each renderer.render once and distinguishes rAF/evaluated poses/rendered frames',
    perfChecks.cameraOnly.rafTicks === 1 && perfChecks.cameraOnly.renders === 1 && perfChecks.cameraOnly.evaluateCalls === 0 &&
    perfChecks.oneFrame.evaluateCalls === 1 && perfChecks.oneFrame.geometryUploads === 1 && perfChecks.oneFrame.renders === 1 && perfChecks.oneFrame.rafTicks === 1 &&
    perfChecks.oneFrameProfile.rafTicks === 1 && perfChecks.oneFrameProfile.evaluatedPoses === 1 && perfChecks.oneFrameProfile.renderedFrames === 1 &&
    perfChecks.playing.rafTicks > 0 && perfChecks.playing.evaluateCalls > 0 && perfChecks.playing.renders === perfChecks.playing.evaluateCalls &&
    perfChecks.playing.rafTicks >= perfChecks.playing.renders && perfChecks.playing.rafTicks <= perfChecks.playing.renders + 1 &&
    perfChecks.playingProfile.rafTicks === perfChecks.playing.rafTicks && perfChecks.playingProfile.evaluatedPoses === perfChecks.playing.evaluateCalls && perfChecks.playingProfile.renderedFrames === perfChecks.playing.renders,
    JSON.stringify({ cameraOnly: perfChecks.cameraOnly, oneFrame: perfChecks.oneFrame, oneFrameProfile: perfChecks.oneFrameProfile, playing: perfChecks.playing, playingProfile: perfChecks.playingProfile }));
  check('Performance: collision sweep runs asynchronously off the main thread without blocking rAF, and stale in-flight results are rejected',
    perfChecks.sweep.isPromise && perfChecks.sweep.transport === 'rust_async_endpoint' &&
    perfChecks.sweep.elapsed_ms < 1500 && perfChecks.sweep.max_raf_gap_ms < 400 && perfChecks.sweep.raf_frames > 2 &&
    perfChecks.sweep.contacts === 1 && perfChecks.sweep.reference_agreement === true &&
    perfChecks.stale.ret_null === true && perfChecks.stale.result_null === true && perfChecks.stale.staleRejected >= 1,
    JSON.stringify(perfChecks.sweep));
  check('Performance: collision overlay object counts stay stable during playback without per-frame geometry churn',
    perfChecks.overlayStable.same && perfChecks.overlayStable.before.attackShapes >= 2 && perfChecks.overlayStable.before.ghosts >= 1,
    JSON.stringify(perfChecks.overlayStable));

  // Overlay/render evidence + panel screenshots after scenarios.
  await page.evaluate(async () => { const api = window.animationStudio; api.setCollisionAuto(false); api.setCollisionCompareReference(true); await api.applyCollisionScenario('contact'); });
  await page.waitForTimeout(260);
  const ca2ContactState = await page.evaluate(() => window.animationStudio.getCollisionState());
  await page.click('[data-studio-view="threeq"]');
  await page.waitForTimeout(220);
  const ca2ContactShot = path.join(REVIEW, 'animation_studio_ca2_contact_sweep.png');
  await page.screenshot({ path: ca2ContactShot });
  fs.copyFileSync(ca2ContactShot, path.join(PREVIEW, 'animation_studio_ca2_contact_sweep.png'));
  await page.evaluate(() => { const sc = document.querySelector('#studio-collision-section'); if (sc) sc.scrollIntoView({ block: 'start' }); });
  await page.waitForTimeout(220);
  const ca2PanelFile = path.join(REVIEW, 'animation_studio_combat_authoring_ca2.png');
  await page.screenshot({ path: ca2PanelFile });
  fs.copyFileSync(ca2PanelFile, path.join(PREVIEW, 'animation_studio_combat_authoring_ca2.png'));
  for (const [name, file] of [['crouch_miss', 'animation_studio_ca2_crouch_miss.png'], ['shield_block', 'animation_studio_ca2_shield_block.png']]) {
    await page.evaluate(async (n) => { const api = window.animationStudio; await api.applyCollisionScenario(n); }, name);
    await page.waitForTimeout(260);
    const shot = path.join(REVIEW, file);
    await page.screenshot({ path: shot });
    fs.copyFileSync(shot, path.join(PREVIEW, file));
  }
  check('CA2 renders evaluated shapes, target mannequin proxies, sweep sample ghosts, sweep paths and contact points in the viewport',
    ca2ContactState.overlayCounts && ca2ContactState.overlayCounts.attackShapes >= 2 && ca2ContactState.overlayCounts.targetShapes >= 3 &&
    ca2ContactState.overlayCounts.ghosts >= 1 && ca2ContactState.overlayCounts.paths >= 2 && ca2ContactState.overlayCounts.contacts >= 2 &&
    Object.values(ca2ContactState.overlayCounts.visible).every(Boolean),
    JSON.stringify(ca2ContactState.overlayCounts));

  // Restore demo state/configs before remaining body/equipment checks.
  await page.evaluate(async ({ att, ik, sh }) => {
    const api = window.animationStudio;
    api.setCollisionAuto(false);
    api.exitAttackPreview();
    await api.resetAttackExample();
    api.setAttention(att); api.setIkContact(ik); api.setShieldTarget(sh);
    api.setTimelineTime(0);
  }, preCa2Configs);

  results.metrics.authoring = {
    usability: { strip: usability.strip, labels: usability.labels, quickBoneSel, replaceState },
    ca1: { timing: { baseline: ca1Ui.baseEval.total_duration_s, retimed: ca1Ui.retEval.total_duration_s, baseSegments: ca1Ui.baseEval.segments, retimedSegments: ca1Ui.retEval.segments },
      windows: { semantics: ca1Ui.retEval.active_window_semantics, baseActive: ca1Ui.baseWindow, retAt08: ca1Ui.retAt08.active_windows, baseFollowTime, retFollowTime: retFollow.attack_time_s },
      ledger: { exact: ca1Ui.ledger, overlap: ca1Ui.ledgerOverlap, startMid: ca1Ui.ledgerStartMid, cancel: ca1Ui.ledgerCancel },
      fingerprint: { source_revision: ca1Ui.def.source_revision, source_content_fingerprint: ca1Ui.def.source_content_fingerprint },
      preview: { tl: attackPreview.tl, sourceTime75: attackPreview.e75.attack.source_time_s, sourceTime85: attackPreview.e85.attack.source_time_s, parity: { maxQ: pCa1.maxQAngle, attackOk: pCa1.attackOk } },
      playback: { log1: logIds(play1.st), log2: logIds(play2.st) }, cancel: cancelRes, recovery: recoveryState, saveReload: { saved: ca1Saved, reloaded: ca1Reloaded } },
    ca2: { staticUi: ca2UiStatic, edit: ca2Edit,
      scenarios: Object.fromEntries(Object.entries(ca2ScenarioData).filter(([k]) => k[0] !== '_').map(([k, v]) => [k, { contacts: v.local?.contacts, miss: v.local?.miss, samples: v.local?.samples_evaluated, queries: v.local?.queries, substeps: v.local?.substeps_evaluated, reference: v.local?.reference, paths: v.local?.sweep_paths.length, sweepSamples: v.local?.sweep_samples.length, parity: ca2ParityDetail[k] }])),
      repeated: { local: { contacts: repeatLocal.contacts.length, prev: repeatLocal.previously_hit_suppressed }, rust: { contacts: repeatRust.contacts.length, prev: repeatRust.previously_hit_suppressed } },
      budget: { local: { samples: satLocal.samples_evaluated, queries: satLocal.queries, substeps: satLocal.substeps_evaluated, exhausted: satLocal.subdivision_budget_exhausted }, rust: { samples: satRust.samples_evaluated, queries: satRust.queries, substeps: satRust.substeps_evaluated, exhausted: satRust.subdivision_budget_exhausted } },
      fpsIndependent: fpsRuns, overlays: ca2ContactState.overlayCounts },
    preview: { labels: [previewState.e.authored?.label, previewState.strike.authored?.label, previewState.recover.authored?.label], cfgEvents: previewState.cfgEvents },
    attackEval, keyedges: { fkEdit: { counts: [fkEdit.countAfterInsert, fkEdit.countAfterDup, fkEdit.countAfterDelDup, fkEdit.countAfterDel10], undoDiff: fkEdit.maxUndoDiff, redoDiff: fkEdit.maxRedoDiff, poseChanged: fkEdit.poseChanged }, interp },
    targetEdit: { pos: targetEdit.auth.right_hand.target_position, posError: targetEdit.rh.target_error_m, rotError: targetEdit.rh.rotational_error_deg },
    clampEdit, equipEdit: { eq: equipEdit.eq, shieldTarget: equipEdit.authored.left_shield.facing_target, shieldRotErr: equipEdit.authored.left_shield.rotational_error_deg, swordPos: equipEdit.equip.sword.position, shieldPos: equipEdit.equip.shield.position },
    viewport: { regionSel, picked, wristDrag: { before: wristBefore.target, after: wristAfter.target, undo: wristUndo }, shieldDrag: { before: shieldBefore.target, after: shieldAfter.target, undo: shieldUndo } },
    contactKey, slideMetrics, contactMetrics, globalIk: { noClamp: { ikPos: globalIk.a.ik.target_error_m, ikRot: globalIk.a.ik.rotational_error_deg, shPos: globalIk.a.sh.target_error_m, shRot: globalIk.a.sh.rotational_error_deg }, clamped: { ikPos: globalIk.b.ik.target_error_m, ikRot: globalIk.b.ik.rotational_error_deg, shPos: globalIk.b.sh.target_error_m, shRot: globalIk.b.sh.rotational_error_deg } }, saveReload: { saved: saved.saved, listCount: storeAfterSave.listCount, animCount: storeAfterSave.animCount, imported: storeAfterSave.importedCount, restored }, parityAttack: { t14: { maxQ: pAttack14.maxQAngle, ok: [pAttack14.authoredOk, pAttack14.contactOk, pAttack14.equipmentOk] }, t24: { maxQ: pAttack24.maxQAngle, ok: [pAttack24.authoredOk, pAttack24.contactOk, pAttack24.equipmentOk] } },
  };


  // Body shapes and existing equipment.
  await page.evaluate(() => window.animationStudio.setBodyPreset('dark_elf_female'));
  await page.evaluate(() => window.animationStudio.setTimelineTime(1.8));
  await page.click('[data-studio-view="front"]');
  await page.waitForTimeout(260);
  await page.screenshot({ path: path.join(REVIEW, 'animation_studio_dark_elf_shield.png') });
  fs.copyFileSync(path.join(REVIEW, 'animation_studio_dark_elf_shield.png'), path.join(PREVIEW, 'animation_studio_dark_elf_shield.png'));
  const dark = await page.evaluate(({ baseConfig, baseOnly }) => {
    const e = window.animationStudio.getEvaluation();
    const feet = window.animationStudio.getCacheFootComparison(0.98, baseConfig, baseOnly);
    return { joints: window.animationStudio.getPayload().joints.length, finite: e.positions.every(Number.isFinite), feet, state: window.animationStudio.getState().materials.skin_srgb };
  }, { baseConfig, baseOnly });
  await page.evaluate(() => window.animationStudio.setBodyPreset('tall_slender'));
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.62));
  await page.waitForTimeout(200);
  const tall = await page.evaluate(({ baseConfig, baseOnly }) => {
    const feet = window.animationStudio.getCacheFootComparison(0.98, baseConfig, baseOnly);
    const e = window.animationStudio.getEvaluation();
    return { feet, finite: e.positions.every(Number.isFinite), height: window.animationStudio.getState().macro.height };
  }, { baseConfig, baseOnly });
  await page.evaluate(() => window.animationStudio.setBodyPreset('short_stocky'));
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.98));
  await page.waitForTimeout(200);
  const short = await page.evaluate(({ baseConfig, baseOnly }) => {
    const feet = window.animationStudio.getCacheFootComparison(1.8, baseConfig, baseOnly);
    const e = window.animationStudio.getEvaluation();
    return { feet, finite: e.positions.every(Number.isFinite), height: window.animationStudio.getState().macro.height };
  }, { baseConfig, baseOnly });
  check('layered composition preserves world-space feet on dark-elf, tall/slender and short/stocky bodies',
    dark.joints === 66 && dark.finite && dark.feet.jointMax < 1e-9 && dark.feet.skinMax < 1e-6 &&
    tall.finite && tall.height === 1 && tall.feet.jointMax < 1e-9 && tall.feet.skinMax < 1e-6 &&
    short.finite && short.height === 0 && short.feet.jointMax < 1e-9 && short.feet.skinMax < 1e-6,
    JSON.stringify({ dark: dark.feet, tall: tall.feet, short: short.feet }));

  // Existing hair part (rigid Head) follows composed pose too; preserve experimental part check.
  await page.evaluate(() => window.animationStudio.setBodyPreset('dark_elf_female'));
  await page.evaluate(() => window.animationStudio.setPart('harvested_platinum_bob', true));
  await page.evaluate(() => window.animationStudio.setTimelineTime(1.8));
  const withHair = await page.evaluate(() => {
    const parts = window.animationStudio.getPartPositions();
    const hair = parts.find((p) => p.id === 'harvested_platinum_bob');
    return { ids: parts.map((p) => p.id), hairFinite: !!hair && hair.positions.every(Number.isFinite), hairLen: hair?.positions.length || 0 };
  });
  check('existing skinned blouse and rigid experimental hair parts both follow composed pose',
    withHair.ids.includes('cc0_elegant_blouse') && withHair.ids.includes('harvested_platinum_bob') && withHair.hairFinite && withHair.hairLen > 1000,
    JSON.stringify(withHair));
  await page.evaluate(() => window.animationStudio.setPart('harvested_platinum_bob', false));

  // CA3 integrated interactive preview: WASD, mouse aim, independent targets,
  // target mannequin, attack during locomotion, claims/cancel/recovery, sweep separation.
  await page.evaluate(async () => {
    const api = window.animationStudio;
    api.setCollisionAuto(false);
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    api.exitAttackPreview();
    await api.setBodyPreset('human_female');
    await api.resetAttackExample();
    api.setCollisionCompareReference(true);
    api.setTargetMannequin({ position_m: [0, 1.25, 0], yaw_deg: 180, height_scale: 1, width_scale: 1, crouch: 0, shield_blocking: false, velocity_m_s: [0, 0] });
    api.setAttention({ ...api.getAttentionConfig(), enabled: true, target: [0.45, 0.55, 1.62], auto_orbit: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setTimelineTime(0);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
    api.enterInteractivePreview();
  });
  await page.waitForFunction(() => { const api = window.animationStudio; const o = api.getCollisionState().overlayCounts; return api.getInteractiveState().active && o && o.visible.targetShapes && o.targetShapes >= 3; }, null, { timeout: 5000 });
  await page.waitForTimeout(120);
  const iaUi = await page.evaluate(() => {
    const api = window.animationStudio;
    const st = api.getInteractiveState();
    const ids = ['studio-interactive-section', 'interactive-toggle-btn', 'interactive-attack-btn', 'interactive-shield-btn', 'interactive-cancel-btn',
      'interactive-family', 'interactive-mode', 'interactive-mouse-target', 'interactive-policy', 'interactive-root-policy',
      'interactive-target-gaze', 'interactive-target-shield', 'interactive-target-weapon', 'interactive-target-x', 'interactive-target-y',
      'interactive-target-yaw', 'interactive-target-vx', 'interactive-target-vy', 'interactive-target-crouch', 'interactive-overlay-shapes', 'interactive-overlay-target', 'interactive-sweep-btn'];
    const fam = document.getElementById('interactive-family');
    const beforeAim = cloneNo(api.getAttentionConfig().target);
    function cloneNo(v) { return JSON.parse(JSON.stringify(v)); }
    return { active: st.active, idsMissing: ids.filter((id) => !document.getElementById(id)), bodyClass: document.body.classList.contains('interactive-preview'),
      toggleText: document.getElementById('interactive-toggle-btn').textContent, configEvents: api.getConfig().events.length,
      timeline: api.getTimeline(), familyOptions: fam ? fam.options.length : 0, overlay: api.getCollisionState().overlayCounts,
      status: document.getElementById('interactive-status').textContent, awareness: api.getAttentionConfig().enabled };
  });
  await page.keyboard.down('w');
  await page.waitForTimeout(360);
  const wMove = await page.evaluate(() => { const api = window.animationStudio; const s = api.getInteractiveState(); const e = api.getEvaluation(); return { state: s, loco: e.locomotion_time, finite: e.positions.every(Number.isFinite) }; });
  await page.keyboard.up('w');
  await page.waitForTimeout(150);
  const wStop = await page.evaluate(() => { const api = window.animationStudio; const s = api.getInteractiveState(); const e = api.getEvaluation(); return { state: s, loco: e.locomotion_time, finite: e.positions.every(Number.isFinite) }; });
  // Mouse aim controls selected independent target; changing target selection does not move other targets.
  const cv = await page.locator('#studio-viewport canvas').boundingBox();
  const beforeAim = await page.evaluate(() => { const api = window.animationStudio; return { attention: JSON.parse(JSON.stringify(api.getAttentionConfig())), shield: JSON.parse(JSON.stringify(api.getShieldTargetConfig())), ik: JSON.parse(JSON.stringify(api.getIkConfig())) }; });
  await page.mouse.move(cv.x + cv.width * 0.74, cv.y + cv.height * 0.34, { steps: 4 });
  await page.waitForTimeout(120);
  const aimGaze = await page.evaluate(() => { const api = window.animationStudio; return { attention: JSON.parse(JSON.stringify(api.getAttentionConfig())), shield: JSON.parse(JSON.stringify(api.getShieldTargetConfig())), ik: JSON.parse(JSON.stringify(api.getIkConfig())), st: api.getInteractiveState() }; });
  await page.selectOption('#interactive-mouse-target', 'shield');
  await page.mouse.move(cv.x + cv.width * 0.30, cv.y + cv.height * 0.58, { steps: 4 });
  await page.waitForTimeout(120);
  const aimShield = await page.evaluate(() => { const api = window.animationStudio; return { attention: JSON.parse(JSON.stringify(api.getAttentionConfig())), shield: JSON.parse(JSON.stringify(api.getShieldTargetConfig())), ik: JSON.parse(JSON.stringify(api.getIkConfig())), st: api.getInteractiveState() }; });
  await page.selectOption('#interactive-mouse-target', 'weapon');
  await page.mouse.move(cv.x + cv.width * 0.58, cv.y + cv.height * 0.46, { steps: 4 });
  await page.waitForTimeout(120);
  const aimWeapon = await page.evaluate(() => { const api = window.animationStudio; return { attention: JSON.parse(JSON.stringify(api.getAttentionConfig())), shield: JSON.parse(JSON.stringify(api.getShieldTargetConfig())), ik: JSON.parse(JSON.stringify(api.getIkConfig())), st: api.getInteractiveState() }; });
  // Adjust target mannequin via dedicated preview controls; current target overlay remains live without attack.
  await page.fill('#interactive-target-x', '0.12');
  await page.fill('#interactive-target-y', '1.35');
  await page.fill('#interactive-target-yaw', '150');
  await page.fill('#interactive-target-vx', '0.25');
  await page.evaluate(() => { const el = document.getElementById('interactive-target-crouch'); el.value = '0.3'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.waitForTimeout(180);
  const targetUi = await page.evaluate(() => { const api = window.animationStudio; return { target: api.getInteractiveState().target, overlay: api.getCollisionState().overlayCounts }; });
  check('CA3 interactive preview exposes a clear mode indicator, concise controls, WASD movement, mouse-aimed independent gaze/shield/weapon targets and live target mannequin controls',
    iaUi.active && iaUi.idsMissing.length === 0 && iaUi.bodyClass && iaUi.toggleText.includes('Exit') && iaUi.configEvents === 0 &&
    iaUi.timeline.duration === 600 && iaUi.familyOptions >= 4 && iaUi.overlay.targetShapes >= 3 && iaUi.overlay.visible.targetShapes &&
    wMove.state.active && Math.hypot(...(wMove.state.directional.velocity || [0, 0])) > 0.5 && wMove.state.directional.velocity[1] > 0.5 &&
    wMove.loco > 0.05 && wMove.finite && Math.hypot(...(wStop.state.directional.velocity || [0, 0])) < 1e-6 && wStop.finite &&
    beforeAim.attention.target.some((v, i) => Math.abs(v - aimGaze.attention.target[i]) > 0.02) &&
    aimShield.shield.enabled && aimShield.shield.world_target.some((v, i) => Math.abs(v - beforeAim.shield.world_target[i]) > 0.02) &&
    Math.abs(aimGaze.attention.target[0] - aimShield.attention.target[0]) < 1e-9 &&
    aimWeapon.ik.enabled && aimWeapon.ik.world_target.some((v, i) => Math.abs(v - beforeAim.ik.world_target[i]) > 0.02) &&
    Math.abs(aimGaze.attention.target[0] - aimWeapon.attention.target[0]) < 1e-9 &&
    Math.abs(aimShield.shield.world_target[0] - aimWeapon.shield.world_target[0]) < 1e-9 &&
    Math.abs(targetUi.target.position_m[0] - 0.12) < 1e-9 && Math.abs(targetUi.target.position_m[1] - 1.35) < 1e-9 &&
    Math.abs(targetUi.target.yaw_deg - 150) < 1e-9 && Math.abs(targetUi.target.velocity_m_s[0] - 0.25) < 1e-9 && Math.abs(targetUi.target.crouch - 0.3) < 1e-9,
    JSON.stringify({ iaUi, wMove: { vel: wMove.state.directional.velocity, loco: wMove.loco }, aimTargets: [aimGaze.attention.target, aimShield.shield.world_target, aimWeapon.ik.world_target], target: targetUi.target }));

  // Reset target/configs for deterministic attack checks; movement policy allows
  // locomotion during attack because the authored action is upper-body only.
  await page.selectOption('#interactive-policy', 'upper_body_with_locomotion');
  await page.evaluate(() => {
    const api = window.animationStudio;
    api.setInteractiveTargetField('position_x', 0); api.setInteractiveTargetField('position_y', 1.25);
    api.setInteractiveTargetField('yaw_deg', 180); api.setInteractiveTargetField('velocity_x', 0); api.setInteractiveTargetField('crouch', 0);
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setTimelineTime(0); api.resetPerfCounters(); api.setPlaying(false);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  });
  const policyOk = await page.evaluate(() => { const api = window.animationStudio; return { def: api.getAttackDraft().locomotion_policy, val: api.validateAttackDefinition(api.getAttackDraft()) }; });
  const attackTrigger = await page.evaluate(() => { const api = window.animationStudio; const r = api.triggerInteractiveAttack(); const s = api.getInteractiveState(); return { r, attack: s.attack }; });
  await page.evaluate(() => window.animationStudio.setPlaying(true));
  await page.keyboard.down('w');
  await page.waitForTimeout(360);
  const attackMove = await page.evaluate(() => {
    const api = window.animationStudio;
    const s = api.getInteractiveState(); const e = api.getEvaluation();
    const joints = api.getPayload().joints;
    const leftUp = joints.indexOf('mixamorig:LeftUpLeg'), leftFoot = joints.indexOf('mixamorig:LeftFoot');
    return {
      s, loco: e.locomotion_time, activeLayers: e.active_layers.map((l) => l.id), attackPhase: e.attack ? { role: e.attack.segment_role, windup: e.attack.in_windup, strike: e.attack.in_strike, recovery: e.attack.in_recovery, can_cancel: e.attack.can_cancel, eligible: e.attack.collision_eligible, shapes: e.attack.collision_shapes.filter((x) => x.enabled && x.world_position).length } : null,
      leftUpClaim: e.claims[leftUp]?.layer_id || null, leftFootClaim: e.claims[leftFoot]?.layer_id || null,
      overlay: api.getCollisionState().overlayCounts, perf: api.getPerfCounters(),
    };
  });
  await page.keyboard.up('w');
  const earlyShield = await page.evaluate(() => { const api = window.animationStudio; const r = api.triggerInteractiveShield(); return { r, s: api.getInteractiveState() }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.403));
  await page.waitForTimeout(80);
  const atContact = await page.evaluate(() => { const api = window.animationStudio; const s = api.getInteractiveState(); const e = api.getEvaluation(); return { live: s.liveContact, attack: s.evaluationAttack, eventLog: s.attack?.eventLog?.map((x) => x.id), layers: e.active_layers.map((l) => l.id) }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.7));
  const atCancel = await page.evaluate(() => { const api = window.animationStudio; const s = api.getInteractiveState(); return { attack: s.attack, eval: s.evaluationAttack }; });
  const shieldInterrupt = await page.evaluate(() => { const api = window.animationStudio; const r = api.triggerInteractiveShield(); const s = api.getInteractiveState(); return { r, s, layers: api.getEvaluation().active_layers.map((l) => l.id) }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(1.5));
  const shieldRaised = await page.evaluate(() => { const api = window.animationStudio; const s = api.getInteractiveState(); const e = api.getEvaluation(); return { shield: s.shield, layers: e.active_layers.map((l) => l.id) }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(3.2));
  const shieldLowered = await page.evaluate(() => { const api = window.animationStudio; const s = api.getInteractiveState(); const e = api.getEvaluation(); return { shield: s.shield, layers: e.active_layers.map((l) => l.id) }; });
  // Cancel in recovery window and recover into ordinary locomotion; then natural completion.
  const cancelCheck = await page.evaluate(() => {
    const api = window.animationStudio;
    api.setTimelineTime(3.2); api.triggerInteractiveAttack(); api.setTimelineTime(3.93);
    const before = api.getInteractiveState().attack;
    const beforeEval = api.getInteractiveState().evaluationAttack;
    const res = api.cancelInteractiveAttack('ca3_regression');
    const after = api.getInteractiveState();
    const e = api.getEvaluation();
    api.setTimelineTime(3.95); api.triggerInteractiveAttack(); api.setTimelineTime(5.1);
    const ended = api.getInteractiveState();
    const e2 = api.getEvaluation();
    return { before: { active: before?.active, time: before?.attack_time_s, can_cancel: beforeEval?.can_cancel, in_recovery: beforeEval?.in_recovery }, res, after: { active: after.attack?.active, recovered: after.attack?.recovered, canceled: after.attack?.canceled, layers: e.active_layers.map((l) => l.id), loco: e.locomotion_time }, ended: { active: ended.attack?.active, completed: ended.attack?.completed, recovered: ended.attack?.recovered, log: ended.attack?.eventLog?.map((x) => x.id), layers: e2.active_layers.map((l) => l.id), loco: e2.locomotion_time } };
  });
  // Separate interactive visualization from async full sweep/dense reference.
  await page.evaluate(() => window.animationStudio.resetPerfCounters());
  const sweepInteractive = await page.evaluate(async () => {
    const api = window.animationStudio;
    const before = api.getPerfCounters();
    const r = await api.runCollisionSweep({ compareReference: true });
    await new Promise((res) => setTimeout(res, 180));
    const s = api.getInteractiveState();
    return { before, r, active: s.active, perf: api.getPerfCounters(), overlay: api.getCollisionState().overlayCounts };
  });
  const exitInteractive = await page.evaluate(() => { const api = window.animationStudio; const ok = api.exitInteractivePreview(); return { ok, st: api.getInteractiveState(), tl: api.getTimeline(), events: api.getConfig().events.length, bodyClass: document.body.classList.contains('interactive-preview'), layers: api.getEvaluation().active_layers.map((l) => l.id) }; });
  check('CA3 interactive attack permits locomotion per authored policy, visualizes phases/volumes/current-frame contact, enforces claim-aware interruption/cancellation and recovers into ordinary locomotion while full sweeps stay explicit/async',
    policyOk.def === 'upper_body_with_locomotion' && policyOk.val.ok && attackTrigger.r.started && attackTrigger.attack.policy === 'upper_body_with_locomotion' &&
    attackMove.s.attack?.active && attackMove.attackPhase?.windup === true && attackMove.attackPhase?.eligible === true && attackMove.attackPhase?.shapes >= 1 &&
    Math.hypot(...(attackMove.s.directional.velocity || [0, 0])) > 0.5 && attackMove.loco > 0.05 &&
    attackMove.activeLayers.some((id) => id.startsWith('interactive_attack_')) &&
    attackMove.leftUpClaim !== 'interactive_attack_attack_sword_slash_ca1_v1' && attackMove.leftFootClaim !== 'interactive_attack_attack_sword_slash_ca1_v1' &&
    attackMove.overlay.attackShapes >= 2 && attackMove.overlay.targetShapes >= 3 && attackMove.overlay.visible.attackShapes && attackMove.overlay.visible.targetShapes &&
    attackMove.perf.collisionAsyncRequests === 0 &&
    earlyShield.r.triggered === false && earlyShield.r.reason === 'attack_claim_priority' && earlyShield.r.claims_retained === true && earlyShield.s.attack?.active === true && earlyShield.s.attack?.lastRejected?.reason === 'attack_claim_priority' &&
    atContact.live.outcome === 'hit' && atContact.live.shape_id === 'sword_blade_capsule' && atContact.attack?.in_windup === true && atContact.attack?.collision_eligible === true &&
    atContact.eventLog.includes('impact_blade') && atContact.eventLog.includes('sound_impact') &&
    atCancel.attack?.active === true && atCancel.eval?.can_cancel === true && atCancel.eval?.in_strike === true &&
    shieldInterrupt.r.triggered === true && shieldInterrupt.s.attack?.active === false && shieldInterrupt.s.attack?.canceled?.canceled === true &&
    shieldInterrupt.s.attack?.canceled?.reason === 'shield_guard_interrupt' && shieldInterrupt.s.attack?.recovered === true &&
    shieldInterrupt.s.shield?.active === true && shieldRaised.shield?.active === true && shieldRaised.layers.includes('shield_guard') && !shieldRaised.layers.some((l) => l.startsWith('interactive_attack_')) &&
    shieldLowered.shield?.active === false && shieldLowered.shield?.completed === true && !shieldLowered.layers.includes('shield_guard') &&
    cancelCheck.before.active && cancelCheck.before.can_cancel && cancelCheck.before.in_recovery && cancelCheck.res.canceled === true &&
    cancelCheck.after.active === false && cancelCheck.after.recovered === true && cancelCheck.after.canceled?.reason === 'ca3_regression' &&
    !cancelCheck.after.layers.some((l) => l.startsWith('interactive_attack_')) && !cancelCheck.ended.active && cancelCheck.ended.completed && cancelCheck.ended.recovered && !cancelCheck.ended.layers.some((l) => l.startsWith('interactive_attack_')) &&
    cancelCheck.ended.log.includes('sound_follow_through') &&
    sweepInteractive.before.collisionAsyncRequests === 0 && sweepInteractive.active === true &&
    sweepInteractive.r?.contacts?.length === 1 && sweepInteractive.r?.result_status === 'complete' && sweepInteractive.r?.reference?.agreement === true &&
    sweepInteractive.perf.collisionAsyncRequests === 1 && sweepInteractive.overlay.ghosts >= 1 && sweepInteractive.overlay.paths >= 2 && sweepInteractive.overlay.contacts >= 2 &&
    exitInteractive.ok && exitInteractive.st.active === false && exitInteractive.events === 2 && exitInteractive.tl.duration === 4 && exitInteractive.tl.playing === false && !exitInteractive.bodyClass,
    JSON.stringify({ policyOk, attackTrigger, attackMove: { phase: attackMove.attackPhase, vel: attackMove.s.directional.velocity, loco: attackMove.loco, layers: attackMove.activeLayers, claims: [attackMove.leftUpClaim, attackMove.leftFootClaim], overlay: attackMove.overlay, perf: attackMove.perf }, earlyShield: earlyShield.r, atContact, shieldInterrupt: { r: shieldInterrupt.r, attack: shieldInterrupt.s.attack, shield: shieldInterrupt.s.shield, layers: shieldInterrupt.layers }, shieldRaised, shieldLowered, live: atContact.live, cancel: cancelCheck, sweep: { before: sweepInteractive.before.collisionAsyncRequests, contacts: sweepInteractive.r?.contacts?.length, status: sweepInteractive.r?.result_status, ref: sweepInteractive.r?.reference?.agreement, async: sweepInteractive.perf.collisionAsyncRequests, overlay: sweepInteractive.overlay }, exit: exitInteractive }));

  // CA3 visual evidence: interactive combat preview with phase/volumes/sweep paths/outcomes visible.
  await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    api.setCollisionAuto(false); api.setCollisionCompareReference(true);
    await api.resetAttackExample();
    api.setAttention({ ...api.getAttentionConfig(), enabled: true, target: [0.45, 0.55, 1.62], auto_orbit: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setInteractiveTargetField('position_x', 0); api.setInteractiveTargetField('position_y', 1.25);
    api.setInteractiveTargetField('yaw_deg', 180); api.setInteractiveTargetField('velocity_x', 0); api.setInteractiveTargetField('crouch', 0);
    api.enterInteractivePreview();
    api.setTimelineTime(0); api.triggerInteractiveAttack(); api.setTimelineTime(0.403);
    await api.runCollisionSweep({ compareReference: true });
  });
  await page.click('[data-studio-view="threeq"]');
  await page.waitForTimeout(260);
  const ca3PreviewShot = path.join(REVIEW, 'animation_studio_ca3_interactive_preview.png');
  await page.screenshot({ path: ca3PreviewShot });
  fs.copyFileSync(ca3PreviewShot, path.join(PREVIEW, 'animation_studio_ca3_interactive_preview.png'));
  await page.evaluate(() => { window.animationStudio.exitAttackPreview(); window.animationStudio.setTimelineTime(0); });

  // CA3 reproducible export + pose/event/attachment/collision parity + versioned save/reload.
  const exportData = await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    api.exitAttackPreview();
    api.setCollisionAuto(false); api.setCollisionCompareReference(true);
    await api.resetAttackExample();
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setInteractiveTargetField('position_x', 0.0); api.setInteractiveTargetField('position_y', 1.25);
    api.setInteractiveTargetField('yaw_deg', 180); api.setInteractiveTargetField('velocity_x', 0); api.setInteractiveTargetField('crouch', 0);
    const bundle = await api.exportCombatAuthoring('bundle', { download: false, sampleFps: 30, rootMotionPolicy: 'preserve_source', includeCollision: true, compareReference: true });
    const composedOnly = await api.exportCombatAuthoring('composed_animation', { download: false, sampleFps: 10, rootMotionPolicy: 'in_place', includeCollision: false });
    const attackOnly = await api.exportCombatAuthoring('attack_definition', { download: false });
    // Local JS parity at multiple exported times using canonical attack preview.
    api.enterAttackPreview('attack_sword_slash_ca1_v1');
    const frameIdx = [0, 12, 22, 30];
    const parity = [];
    for (const i of frameIdx) {
      const t = bundle.composed_animation.frames[i].timeline_time_s;
      api.setTimelineTime(t);
      const ev = api.getEvaluation();
      const s = api.getInteractiveState();
      const out = { i, t, ev, att: api.evaluateAttackAt(t), state: api.getState() };
      parity.push(out);
    }
    const def = api.getAttackDraft();
    const cfg = api.getConfig(); const extras = api.getParityExtras();
    const localSweep = api.evaluateAttackCollisionForParity(def, JSON.parse(JSON.stringify(def.target_mannequin)), api.getCollisionState().accuracy, {
      instanceId: 'export_0', compareReference: false, config: cfg,
      attentionOverride: { ...api.getAttentionConfig(), enabled: false }, ikOverride: { ...api.getIkConfig(), enabled: false },
      shieldOverride: { ...api.getShieldTargetConfig(), enabled: false },
      authoredClips: extras.authored_clips, contactCorrection: extras.contact_correction, equipment: extras.equipment, equipmentOverride: extras.equipment_override,
    });
    // Explicit root motion policy via direct endpoint (preserve vs in_place).
    const rootDef = JSON.parse(JSON.stringify(def)); rootDef.locomotion_policy = 'upper_body_with_locomotion';
    const rootCfg = JSON.parse(JSON.stringify(cfg)); rootCfg.directional = null; rootCfg.locomotion_clip_id = 'mixamo_walking__root_motion'; rootCfg.events = [];
    const rootBody = {
      revision: 0, state: api.getState(), mode: 'composed_animation', sample_fps: 4, include_collision: false,
      config_override: rootCfg, attention_override: { ...api.getAttentionConfig(), enabled: false }, ik_override: { ...api.getIkConfig(), enabled: false },
      shield_target_override: { ...api.getShieldTargetConfig(), enabled: false }, equipment_override: extras.equipment,
      contact_correction_override: extras.contact_correction, authored_clips_override: extras.authored_clips, attack_override: rootDef,
      target_mannequin_override: rootDef.target_mannequin,
    };
    const postRoot = async (policy) => {
      const r = await fetch('/api/studio/export', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ ...rootBody, root_motion_policy: policy }) });
      return { status: r.status, json: await r.json() };
    };
    let preserve = await postRoot('preserve_source'); let inplace = await postRoot('in_place');
    inplace = inplace.json; preserve = preserve.json;
    // Save/reload metadata.
    api.exitAttackPreview();
    await api.resetAttackExample();
    const edit = JSON.parse(JSON.stringify(api.getAttackDraft()));
    edit.locomotion_policy = 'upper_body_with_locomotion'; edit.root_motion_policy = 'in_place';
    edit.sweep_interface.max_time_step_s = 0.06;
    api.setAttackDraft(edit);
    const saved = await api.saveAttackDefinition();
    const list = await (await fetch('/api/studio/attack-definitions')).json();
    const stored = list.definitions?.attack_sword_slash_ca1_v1;
    const reloaded = await api.reloadAttackDefinition();
    await api.resetAttackExample();
    return { bundle, composedOnly, attackOnly, parity, localSweep, preserve, inplace, saved: { saved: saved.saved, schema: saved.schema_version }, stored: { locomotion_policy: stored?.locomotion_policy, root_motion_policy: stored?.root_motion_policy, max_time_step_s: stored?.sweep_interface?.max_time_step_s, source_fp: stored?.source_content_fingerprint }, reloaded: { locomotion_policy: reloaded?.locomotion_policy, root_motion_policy: reloaded?.root_motion_policy, max_time_step_s: reloaded?.sweep_interface?.max_time_step_s }, warnings: list.warnings };
  });
  const qAngleJ = (a, b) => { const na = Math.hypot(...a), nb = Math.hypot(...b); const d = Math.min(1, Math.abs((a[0]*b[0]+a[1]*b[1]+a[2]*b[2]+a[3]*b[3])/(na*nb))); return 2*Math.acos(d); };
  const maxArrDiff = (a, b) => Math.max(0, ...a.map((v, i) => Math.abs(v - b[i])));
  const expParity = exportData.parity.map((p) => {
    const f = exportData.bundle.composed_animation.frames[p.i];
    const rq = p.ev.composed.rotations, tq = f.composed_pose.rotations;
    let maxQ = 0; for (let j = 0; j < rq.length; j++) maxQ = Math.max(maxQ, qAngleJ(rq[j], tq[j]));
    let maxT = 0; for (let j = 0; j < p.ev.composed.translations.length; j++) maxT = Math.max(maxT, maxArrDiff(p.ev.composed.translations[j], f.composed_pose.translations[j]));
    let maxSock = 0, maxEquip = 0, maxShape = 0;
    const expSock = f.sockets || [], locSock = p.ev.sockets || [];
    if (expSock.length !== locSock.length) maxSock = 999;
    else for (let j = 0; j < expSock.length; j++) {
      maxSock = Math.max(maxSock, maxArrDiff(expSock[j].position, locSock[j].position));
      for (let a = 0; a < 3; a++) maxSock = Math.max(maxSock, maxArrDiff(expSock[j].axes[a], locSock[j].axes[a]));
    }
    const es = f.equipment?.sword, ls = p.ev.equipment?.sword, ehp = f.equipment?.shield, lhp = p.ev.equipment?.shield;
    if (es && ls) { maxEquip = Math.max(maxEquip, maxArrDiff(es.position, ls.position), maxArrDiff(es.orientation_xyzw, ls.orientation_xyzw)); }
    if (ehp && lhp) { maxEquip = Math.max(maxEquip, maxArrDiff(ehp.position, lhp.position), maxArrDiff(ehp.orientation_xyzw, lhp.orientation_xyzw)); }
    const expShapes = f.attack?.collision_shapes || [], locShapes = p.ev.attack?.collision_shapes || [];
    if (expShapes.length !== locShapes.length) maxShape = 999;
    else for (let j = 0; j < expShapes.length; j++) {
      if (expShapes[j].world_position && locShapes[j].world_position) maxShape = Math.max(maxShape, maxArrDiff(expShapes[j].world_position, locShapes[j].world_position));
      if (expShapes[j].world_orientation_xyzw && locShapes[j].world_orientation_xyzw) maxShape = Math.max(maxShape, maxArrDiff(expShapes[j].world_orientation_xyzw, locShapes[j].world_orientation_xyzw));
    }
    const expLayerIds = (f.active_layers || []).map((l) => l.id).join(','), locLayerIds = (p.ev.active_layers || []).map((l) => l.id).join(',');
    return { i: p.i, maxQ, maxT, maxSock, maxEquip, maxShape, layersMatch: expLayerIds === locLayerIds, claimsMatch: JSON.stringify((f.claims || []).map((c) => c?.layer_id || null)) === JSON.stringify((p.ev.claims || []).map((c) => c?.layer_id || null)), eventStatesMatch: (f.attack?.events || []).map((e) => `${e.id}:${e.state}`).join(',') === (p.att.events || []).map((e) => `${e.id}:${e.state}`).join(',') };
  });
  const bExp = exportData.bundle, cExp = exportData.composedOnly, aExp = exportData.attackOnly;
  const lc = exportData.localSweep.contacts?.[0], ec = bExp.collision_evaluation?.contacts?.[0];
  const rootIdx = bExp.rig.joint_names.indexOf('las_motion_root');
  const pRoot = exportData.preserve?.frames?.[1]?.composed_pose?.translations?.[rootIdx] || [0, 0, 0];
  const iRoot = exportData.inplace?.frames?.[1]?.composed_pose?.translations?.[rootIdx] || [0, 0, 0];
  const exportEventsMatch = JSON.stringify((bExp.composed_animation.events || []).map((e) => [e.id, e.kind, Number(e.attack_time_s.toFixed(9))])) === JSON.stringify(exportData.parity[0].att.events.map((e) => [e.id, e.kind, Number(e.attack_time_s.toFixed(9))]));
  check('CA3 export produces reproducible composed animation + separate versioned attack definition with retime/layers/constraints/equipment/sockets/windows/events/fingerprints/root policy and exact pose/event/attachment/collision parity',
    bExp.format === 'gon.combat_authoring_export.v1' && bExp.schema_version === 1 && bExp.reproducible === true &&
    bExp.rig.rig_id === 'las_mixamo_female_v1' && /^sha256:[0-9a-f]{64}$/.test(bExp.rig.content_fingerprint) && bExp.rig.joint_count === 66 && bExp.rig.socket_names.length === 11 &&
    bExp.source_animation.clip_id === 'authored_sword_attack_v1' && bExp.source_animation.content_fingerprint === 'fnv1a64:16efe12129aaa253' && bExp.source_animation.preserved_immutable === true &&
    bExp.attack_definition.attack_id === 'attack_sword_slash_ca1_v1' && bExp.attack_definition.collision_shapes.length === 3 &&
    bExp.attack_definition.active_windows.length >= 1 && bExp.attack_definition.cancel_windows[0].id === 'cancel_late_strike' && bExp.attack_definition.recovery_windows[0].id === 'recovery_tail' &&
    bExp.attack_definition.events.length === 4 && bExp.attack_definition.events.some((e) => e.kind === 'impact' && e.one_shot) &&
    bExp.composed_animation.frames.length === 31 && bExp.composed_animation.frames[0].timeline_time_s === 0 && bExp.composed_animation.frames[30].timeline_time_s === 1 &&
    bExp.composed_animation.events.length === 4 && exportEventsMatch &&
    bExp.composed_animation.windows.active[0].id === 'active_strike' && bExp.composed_animation.windows.cancel[0].id === 'cancel_late_strike' &&
    bExp.composed_animation.frames.every((f) => f.constraints && f.equipment?.sword && f.equipment?.shield && f.sockets.length === 11 && f.joint_heads.length === 66 && f.attack?.collision_shapes?.length >= 1) &&
    bExp.collision_evaluation.result_status === 'complete' && bExp.collision_evaluation.uncertain === false && bExp.collision_evaluation.incomplete === false &&
    lc && ec && lc.outcome === ec.outcome && lc.shape_id === ec.shape_id && lc.target_shape_id === ec.target_shape_id &&
    Math.abs(lc.attack_time_s - ec.attack_time_s) < 1e-4 && maxArrDiff(lc.position, ec.position) < 1e-4 &&
    bExp.collision_evaluation.reference?.agreement === true && bExp.collision_evaluation.sweep_sample_count > 0 && !('sweep_samples' in bExp.collision_evaluation) &&
    expParity.every((p) => p.maxQ < 1e-4 && p.maxT < 1e-4 && p.maxSock < 1e-4 && p.maxEquip < 1e-4 && p.maxShape < 1e-4 && p.layersMatch && p.claimsMatch && p.eventStatesMatch) &&
    cExp.format === 'gon.composed_animation.v1' && cExp.schema_version === 1 && cExp.sample_count === 11 && cExp.frames.length === 11 && cExp.attack_definition_id === 'attack_sword_slash_ca1_v1' && /^sha256:[0-9a-f]{64}$/.test(cExp.attack_definition_fingerprint) &&
    aExp.format === 'gon.attack_definition_export.v1' && aExp.schema_version === 1 && aExp.attack_definition.attack_id === 'attack_sword_slash_ca1_v1' &&
    /^sha256:[0-9a-f]{64}$/.test(aExp.definition_fingerprint) && aExp.attack_definition.source_content_fingerprint === 'fnv1a64:16efe12129aaa253' &&
    exportData.preserve.root_motion_policy === 'preserve_source' && exportData.inplace.root_motion_policy === 'in_place' &&
    pRoot.some((v) => Math.abs(v) > 1e-5) && iRoot.every((v) => Math.abs(v) < 1e-12) &&
    JSON.stringify(exportData.preserve.frames[1].composed_pose.rotations) === JSON.stringify(exportData.inplace.frames[1].composed_pose.rotations),
    JSON.stringify({ bundle: { fmt: bExp.format, frames: bExp.composed_animation.frames.length, contact: ec, sweepStatus: bExp.collision_evaluation.result_status, ref: bExp.collision_evaluation.reference?.agreement }, parity: expParity, root: { pRoot, iRoot }, composed: { fmt: cExp.format, frames: cExp.frames?.length }, attack: { fmt: aExp.format, fp: aExp.definition_fingerprint } }));
  check('CA3 versioned attack definition save/reload preserves locomotion policy, root-motion policy and bounded sweep time-step metadata without touching source clips',
    exportData.saved.saved === true && exportData.saved.schema === 1 &&
    exportData.stored.locomotion_policy === 'upper_body_with_locomotion' && exportData.stored.root_motion_policy === 'in_place' &&
    Math.abs(exportData.stored.max_time_step_s - 0.06) < 1e-9 && exportData.stored.source_fp === 'fnv1a64:16efe12129aaa253' &&
    exportData.reloaded.locomotion_policy === 'upper_body_with_locomotion' && exportData.reloaded.root_motion_policy === 'in_place' &&
    Math.abs(exportData.reloaded.max_time_step_s - 0.06) < 1e-9 && exportData.warnings.length === 0,
    JSON.stringify({ saved: exportData.saved, stored: exportData.stored, reloaded: exportData.reloaded, warnings: exportData.warnings }));
  await page.evaluate(() => { const sc = document.getElementById('studio-export-section'); if (sc) sc.scrollIntoView({ block: 'start' }); });
  await page.waitForTimeout(220);
  const ca3ExportShot = path.join(REVIEW, 'animation_studio_ca3_export.png');
  await page.screenshot({ path: ca3ExportShot });
  fs.copyFileSync(ca3ExportShot, path.join(PREVIEW, 'animation_studio_ca3_export.png'));
  results.metrics.ca2_review = {
    keyframeSeed: ca2Review.keyframeSeed.contacts, noSeedMiss: ca2Review.noSeedMiss.miss, timeCap: ca2Review.timeCap.contacts,
    fastTarget: ca2Review.fastTarget.contacts, shortWindow: ca2Review.shortWindow.contacts,
    instantBeforeSwept: ca2Review.instantBeforeSwept.contacts, exhausted: { status: ca2Review.exhausted.result_status, warnings: ca2Review.exhausted.warnings },
    denseIndependent: ca2Review.denseIndependent.reference,
  };
  results.metrics.ca3 = {
    interactive: {
      ui: { active: iaUi.active, bodyClass: iaUi.bodyClass, controlIds: 22, familyOptions: iaUi.familyOptions },
      wasd: { moveVelocity: wMove.state.directional.velocity, loco: wMove.loco, stopVelocity: wStop.state.directional.velocity },
      mouseTargets: { gaze: aimGaze.attention.target, shield: aimShield.shield.world_target, weapon: aimWeapon.ik.world_target },
      target: targetUi.target, policy: policyOk, attackTrigger, attackMove: { phase: attackMove.attackPhase, vel: attackMove.s.directional.velocity, loco: attackMove.loco, layers: attackMove.activeLayers, claims: [attackMove.leftUpClaim, attackMove.leftFootClaim], overlay: attackMove.overlay },
      earlyShieldReject: earlyShield.r, atContact: { live: atContact.live, attack: atContact.attack, eventLog: atContact.eventLog },
      atCancel: { attackActive: atCancel.attack?.active, eval: atCancel.eval },
      shieldInterrupt: { result: shieldInterrupt.r, attack: shieldInterrupt.s.attack?.canceled, shield: shieldInterrupt.s.shield, raisedLayers: shieldRaised.layers, lowered: shieldLowered },
      cancelRecovery: cancelCheck, sweep: { before: sweepInteractive.before.collisionAsyncRequests, contacts: sweepInteractive.r?.contacts?.length, status: sweepInteractive.r?.result_status, ref: sweepInteractive.r?.reference?.agreement, async: sweepInteractive.perf.collisionAsyncRequests, overlay: sweepInteractive.overlay },
      exit: { ok: exitInteractive.ok, active: exitInteractive.st.active, events: exitInteractive.events, timeline: exitInteractive.tl },
    },
    export: {
      bundle: { format: bExp.format, schema_version: bExp.schema_version, reproducible: bExp.reproducible, rig_fingerprint: bExp.rig.content_fingerprint, source_fingerprint: bExp.source_animation.content_fingerprint, sample_count: bExp.composed_animation.frames.length, event_count: bExp.composed_animation.events.length, contact: ec, result_status: bExp.collision_evaluation.result_status, reference: bExp.collision_evaluation.reference },
      composed: { format: cExp.format, sample_count: cExp.sample_count, definition_fingerprint: cExp.attack_definition_fingerprint },
      attack_definition: { format: aExp.format, definition_fingerprint: aExp.definition_fingerprint },
      pose_event_attachment_collision_parity: expParity,
      root_motion: { preserve: pRoot, in_place: iRoot },
      save_reload: { saved: exportData.saved, stored: exportData.stored, reloaded: exportData.reloaded, warnings: exportData.warnings },
      artifacts: ['animation_studio_ca3_interactive_preview.png', 'animation_studio_ca3_export.png'],
    },
  };

  // ---------- CA3 follow-up owner review fixes: real-UI upper-body attack, authored shielded combat locomotion, transitions, live-contact/wrap corrections ----------
  await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    api.exitAttackPreview(); api.exitAuthoringPreview();
    api.setCollisionAuto(false); api.setCollisionCompareReference(true);
    await api.resetAttackExample();
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setTimelineTime(0); api.setPlaying(false);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  });
  await page.locator('#studio-interactive-section').scrollIntoViewIfNeeded();
  await page.waitForTimeout(150);
  const followupDefaultUi = await page.evaluate(() => {
    const api = window.animationStudio;
    return {
      draftPolicy: api.getAttackDraft().locomotion_policy,
      validation: api.validateAttackDefinition(api.getAttackDraft()),
      selector: document.getElementById('interactive-policy')?.value,
      sectionText: document.getElementById('studio-interactive-section')?.textContent || '',
      transitionInput: !!document.getElementById('interactive-transition-ms') && !!document.getElementById('interactive-transition-ms-label'),
      speedInput: !!document.getElementById('interactive-speed'),
    };
  });
  // Enter preview through the real UI button.
  await page.click('#interactive-toggle-btn');
  await page.waitForFunction(() => window.animationStudio.getInteractiveState().active, null, { timeout: 5000 });
  await page.waitForTimeout(120);
  const followupEnteredUi = await page.evaluate(() => {
    const api = window.animationStudio;
    const st = api.getInteractiveState();
    return {
      family: document.getElementById('interactive-family')?.value,
      mode: document.getElementById('interactive-mode')?.value,
      policy: document.getElementById('interactive-policy')?.value,
      familyOptions: document.getElementById('interactive-family')?.options.length || 0,
      modeDisabled: !!document.getElementById('interactive-mode')?.disabled,
      baseSpeed: st.directional?.velocity ? Math.hypot(...st.directional.velocity) : 0,
      configuredSpeed: Number(api.getInteractiveState().directional?.stride_length_m || 0),
      st,
      toggled: document.getElementById('interactive-toggle-btn')?.textContent || '',
    };
  });
  const qAngleJS = (a, b) => {
    let dot = 0; for (let k = 0; k < 4; k++) dot += a[k] * b[k];
    return 2 * Math.acos(Math.min(1, Math.abs(dot)));
  };
  // Real UI: hold W, press Space to attack; verify default upper-body policy,
  // lower-body locomotion continuity and direction change during attack.
  await page.evaluate(() => { document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur(); });
  await page.keyboard.down('w');
  await page.waitForTimeout(150);
  const upperBefore = await page.evaluate(() => {
    const api = window.animationStudio; const e = api.getEvaluation(); const st = api.getInteractiveState();
    return { time: e.timeline_time, loco: e.locomotion_time, distance: e.directional?.distance_m, phase: e.directional?.phase_cycles, vel: st.directional?.velocity, attack: st.attack };
  });
  await page.keyboard.press('Space');
  await page.waitForTimeout(180);
  const upperSample = async () => page.evaluate(() => {
    const api = window.animationStudio; const e = api.getEvaluation(); const st = api.getInteractiveState();
    const j = api.getPayload().joints;
    const cfg = api.getConfig();
    const baseCfg = JSON.parse(JSON.stringify(cfg));
    baseCfg.events = (baseCfg.events || []).filter((ev) => !String(ev.id).startsWith('interactive_attack_'));
    const base = api.evaluateAtForParity(e.timeline_time, baseCfg, api.getAttentionConfig(), api.getIkConfig(), api.getShieldTargetConfig());
    const lowerNames = ['las_motion_root', 'mixamorig:Hips', 'mixamorig:LeftUpLeg', 'mixamorig:RightUpLeg', 'mixamorig:LeftLeg', 'mixamorig:RightLeg', 'mixamorig:LeftFoot', 'mixamorig:RightFoot', 'mixamorig:LeftToeBase', 'mixamorig:RightToeBase'];
    const qAng = (a, b) => { let dot = 0; for (let k = 0; k < 4; k++) dot += a[k] * b[k]; return 2 * Math.acos(Math.min(1, Math.abs(dot))); };
    let lowerQ = 0, lowerH = 0;
    for (const name of lowerNames) {
      const idx = j.indexOf(name);
      lowerQ = Math.max(lowerQ, qAng(e.composed.rotations[idx], base.composed.rotations[idx]));
      for (let k = 0; k < 3; k++) lowerH = Math.max(lowerH, Math.abs(e.joint_heads[idx][k] - base.joint_heads[idx][k]));
    }
    let allQ = 0, allH = 0;
    for (let idx = 0; idx < j.length; idx++) {
      allQ = Math.max(allQ, qAng(e.composed.rotations[idx], base.composed.rotations[idx]));
      for (let k = 0; k < 3; k++) allH = Math.max(allH, Math.abs(e.joint_heads[idx][k] - base.joint_heads[idx][k]));
    }
    return {
      time: e.timeline_time, loco: e.locomotion_time, distance: e.directional?.distance_m, phase: e.directional?.phase_cycles,
      vel: st.directional?.velocity, dirDeg: e.directional?.direction_deg, weights: e.directional?.weights,
      attack: st.attack, evalAttack: st.evaluationAttack, live: st.liveContact,
      activeLayers: e.active_layers.map((l) => l.id),
      lowerClaims: lowerNames.map((n) => e.claims[j.indexOf(n)]?.layer_id || null),
      lowerQ, lowerH, allQ, allH,
      bodyFinite: e.positions.every(Number.isFinite), status: document.getElementById('interactive-status')?.textContent || '',
    };
  });
  const upperWindup = await upperSample();
  // Switch forward input to right input during the active attack via real keys.
  await page.keyboard.up('w');
  await page.keyboard.down('d');
  await page.waitForTimeout(160);
  const upperDirectionChange = await upperSample();
  // Deterministically inspect windup/strike/recovery phases of the same real-UI attack.
  const upperPhaseSamples = [];
  for (const targetAtk of [0.22, 0.74]) {
    const one = await page.evaluate((targetAtk) => {
      const api = window.animationStudio;
      const st = api.getInteractiveState();
      api.setTimelineTime(st.attack.startTime + targetAtk);
      const e = api.getEvaluation(); const st2 = api.getInteractiveState();
      const j = api.getPayload().joints;
      const cfg = api.getConfig(); const baseCfg = JSON.parse(JSON.stringify(cfg));
      baseCfg.events = (baseCfg.events || []).filter((ev) => !String(ev.id).startsWith('interactive_attack_'));
      const base = api.evaluateAtForParity(e.timeline_time, baseCfg, api.getAttentionConfig(), api.getIkConfig(), api.getShieldTargetConfig());
      const lowerNames = ['las_motion_root', 'mixamorig:Hips', 'mixamorig:LeftUpLeg', 'mixamorig:RightUpLeg', 'mixamorig:LeftLeg', 'mixamorig:RightLeg', 'mixamorig:LeftFoot', 'mixamorig:RightFoot', 'mixamorig:LeftToeBase', 'mixamorig:RightToeBase'];
      const qAng = (a, b) => { let dot = 0; for (let k = 0; k < 4; k++) dot += a[k] * b[k]; return 2 * Math.acos(Math.min(1, Math.abs(dot))); };
      let lowerQ = 0, lowerH = 0;
      for (const name of lowerNames) { const idx = j.indexOf(name); lowerQ = Math.max(lowerQ, qAng(e.composed.rotations[idx], base.composed.rotations[idx])); for (let k = 0; k < 3; k++) lowerH = Math.max(lowerH, Math.abs(e.joint_heads[idx][k] - base.joint_heads[idx][k])); }
      return { targetAtk, attackTime: st2.attack?.attack_time_s, loco: e.locomotion_time, lowerQ, lowerH, evalAttack: st2.evaluationAttack, live: st2.liveContact, activeLayers: e.active_layers.map((l) => l.id) };
    }, targetAtk);
    upperPhaseSamples.push(one);
  }
  // Let the attack finish naturally via timeline advance; compare full pose to ordinary locomotion.
  const upperCompleted = await page.evaluate(() => {
    const api = window.animationStudio;
    const st = api.getInteractiveState();
    const start = st.attack.startTime;
    api.setTimelineTime(start + 1.05);
    const st2 = api.getInteractiveState(); const e = api.getEvaluation();
    const cfg = api.getConfig(); const baseCfg = JSON.parse(JSON.stringify(cfg));
    baseCfg.events = (baseCfg.events || []).filter((ev) => !String(ev.id).startsWith('interactive_attack_'));
    const base = api.evaluateAtForParity(e.timeline_time, baseCfg, api.getAttentionConfig(), api.getIkConfig(), api.getShieldTargetConfig());
    const qAng = (a, b) => { let dot = 0; for (let k = 0; k < 4; k++) dot += a[k] * b[k]; return 2 * Math.acos(Math.min(1, Math.abs(dot))); };
    let maxQ = 0, maxH = 0;
    for (let idx = 0; idx < e.composed.rotations.length; idx++) {
      maxQ = Math.max(maxQ, qAng(e.composed.rotations[idx], base.composed.rotations[idx]));
      for (let k = 0; k < 3; k++) maxH = Math.max(maxH, Math.abs(e.joint_heads[idx][k] - base.joint_heads[idx][k]));
    }
    return { attack: st2.attack, layers: e.active_layers.map((l) => l.id), loco: e.locomotion_time, maxQ, maxH, live: st2.liveContact, bodyFinite: e.positions.every(Number.isFinite) };
  });
  await page.keyboard.up('d');
  // Full-body override remains available through the real selector for committed actions.
  await page.selectOption('#interactive-policy', 'full_body_override');
  await page.keyboard.down('w');
  await page.waitForTimeout(120);
  await page.keyboard.press('Space');
  await page.waitForTimeout(80);
  const fullBodyBefore = await page.evaluate(() => {
    const api = window.animationStudio; const e = api.getEvaluation(); const st = api.getInteractiveState(); const j = api.getPayload().joints;
    return { policy: st.attack?.policy, selector: document.getElementById('interactive-policy')?.value, loco: e.locomotion_time,
      leftUpClaim: e.claims[j.indexOf('mixamorig:LeftUpLeg')]?.layer_id || null,
      leftArmClaim: e.claims[j.indexOf('mixamorig:LeftArm')]?.layer_id || null,
      activeLayers: e.active_layers.map((l) => l.id) };
  });
  await page.waitForTimeout(150);
  const fullBodyAfter = await page.evaluate(() => {
    const api = window.animationStudio; const e = api.getEvaluation(); const st = api.getInteractiveState(); const j = api.getPayload().joints;
    return { policy: st.attack?.policy, active: st.attack?.active, loco: e.locomotion_time,
      leftUpClaim: e.claims[j.indexOf('mixamorig:LeftUpLeg')]?.layer_id || null,
      leftArmClaim: e.claims[j.indexOf('mixamorig:LeftArm')]?.layer_id || null,
      activeLayers: e.active_layers.map((l) => l.id) };
  });
  await page.keyboard.up('w');
  await page.evaluate(() => window.animationStudio.setPlaying(false));
  await page.click('#interactive-toggle-btn');
  await page.waitForFunction(() => !window.animationStudio.getInteractiveState().active, null, { timeout: 5000 });
  await page.selectOption('#interactive-policy', 'upper_body_with_locomotion');
  check('CA3 follow-up: tracked sword slash defaults to upper_body_with_locomotion and real UI preview defaults accordingly; upper-body attack preserves hips/leg locomotion through windup/strike/recovery, allows direction change, returns coherently to locomotion; full-body override remains available',
    followupDefaultUi.draftPolicy === 'upper_body_with_locomotion' && followupDefaultUi.validation.ok && followupDefaultUi.selector === 'upper_body_with_locomotion' &&
    followupDefaultUi.transitionInput && followupDefaultUi.speedInput &&
    followupEnteredUi.family === 'shielded_combat' && followupEnteredUi.mode === 'four_cardinal' && followupEnteredUi.modeDisabled && followupEnteredUi.familyOptions >= 5 &&
    followupEnteredUi.policy === 'upper_body_with_locomotion' && followupEnteredUi.toggled.includes('Exit') &&
    upperBefore.attack === null && upperWindup.attack?.active && upperWindup.attack?.policy === 'upper_body_with_locomotion' &&
    upperWindup.evalAttack?.in_windup === true && upperWindup.loco > upperBefore.loco + 0.05 &&
    Math.hypot(...(upperWindup.vel || [0, 0])) > 0.5 && upperWindup.vel[1] > 0.5 &&
    upperWindup.lowerQ < 1e-6 && upperWindup.lowerH < 1e-5 &&
    upperWindup.lowerClaims.every((c) => !c || !String(c).startsWith('interactive_attack_')) &&
    upperWindup.activeLayers.some((id) => id.startsWith('interactive_attack_')) && upperWindup.bodyFinite &&
    upperDirectionChange.attack?.active && upperDirectionChange.vel[0] > 0.5 && Math.abs(upperDirectionChange.vel[1]) < 1e-6 &&
    upperDirectionChange.dirDeg > 80 && upperDirectionChange.dirDeg < 100 &&
    upperDirectionChange.distance > upperWindup.distance + 0.05 && upperDirectionChange.loco > upperWindup.loco &&
    upperDirectionChange.lowerQ < 1e-6 && upperDirectionChange.lowerH < 1e-5 &&
    upperDirectionChange.lowerClaims.every((c) => !c || !String(c).startsWith('interactive_attack_')) &&
    upperDirectionChange.weights.reduce((a, w) => a + w.weight, 0) > 0.999999 &&
    upperPhaseSamples.length === 2 &&
    upperPhaseSamples[0].targetAtk === 0.22 && upperPhaseSamples[0].evalAttack?.in_windup === true && upperPhaseSamples[0].lowerQ < 1e-6 && upperPhaseSamples[0].lowerH < 1e-5 &&
    upperPhaseSamples[1].targetAtk === 0.74 && upperPhaseSamples[1].evalAttack?.in_strike === true && upperPhaseSamples[1].evalAttack?.in_recovery === true &&
    upperPhaseSamples[1].lowerQ < 1e-6 && upperPhaseSamples[1].lowerH < 1e-5 &&
    Math.abs((upperPhaseSamples[1].loco || 0) - (upperPhaseSamples[0].loco || 0)) > 0.05 &&
    upperCompleted.attack && !upperCompleted.attack.active && upperCompleted.attack.completed === true && upperCompleted.attack.recovered === true &&
    !upperCompleted.layers.some((id) => id.startsWith('interactive_attack_')) &&
    upperCompleted.maxQ < 1e-6 && upperCompleted.maxH < 1e-5 && upperCompleted.bodyFinite &&
    fullBodyBefore.selector === 'full_body_override' && fullBodyBefore.policy === 'full_body_override' && fullBodyAfter.active === true &&
    String(fullBodyBefore.leftUpClaim || '').startsWith('interactive_attack_') && String(fullBodyBefore.leftArmClaim || '').startsWith('interactive_attack_') &&
    String(fullBodyAfter.leftUpClaim || '').startsWith('interactive_attack_') &&
    Math.abs(fullBodyAfter.loco - fullBodyBefore.loco) < 1e-6 &&
    fullBodyBefore.activeLayers.some((id) => id.startsWith('interactive_attack_')),
    JSON.stringify({ followupDefaultUi, followupEnteredUi: { family: followupEnteredUi.family, mode: followupEnteredUi.mode, policy: followupEnteredUi.policy, modeDisabled: followupEnteredUi.modeDisabled }, upperBefore, upperWindup, upperDirectionChange, upperPhaseSamples, upperCompleted, fullBodyBefore, fullBodyAfter }));

  // Authored four-direction shielded combat locomotion: genuine foot placement,
  // forward facing, independent upper-body targets, mirrored strafes, and
  // evaluation of four-cardinal blending before adding authored diagonals.
  const combatMetrics = await page.evaluate(() => {
    const api = window.animationStudio; const p = api.getPayload(); const j = p.joints; const base = api.getConfig();
    const tpl = p.locomotion_templates.shielded_combat.four_cardinal;
    const stride = tpl.stride_length_m, cycle = tpl.cycle_duration_s, speed = tpl.recommended_speed_m_s;
    const attOff = { ...api.getAttentionConfig(), enabled: false }, ikOff = { ...api.getIkConfig(), enabled: false }, shOff = { ...api.getShieldTargetConfig(), enabled: false };
    const make = (deg) => {
      const cfg = JSON.parse(JSON.stringify(base));
      cfg.directional = Object.assign({}, JSON.parse(JSON.stringify(cfg.directional)), JSON.parse(JSON.stringify(tpl)), {
        velocity: [Math.sin(deg * Math.PI / 180) * speed, Math.cos(deg * Math.PI / 180) * speed],
        velocity_keys: [], velocity_interpolation: 'linear', phase_origin_cycles: 0, idle_blend_speed_m_s: 0.2, direction_transition_ms: 100,
      });
      cfg.events = [];
      return cfg;
    };
    const ltoe = j.indexOf('mixamorig:LeftToeBase'), rtoe = j.indexOf('mixamorig:RightToeBase');
    const lsh = j.indexOf('mixamorig:LeftShoulder'), rsh = j.indexOf('mixamorig:RightShoulder');
    const lup = j.indexOf('mixamorig:LeftUpLeg'), rup = j.indexOf('mixamorig:RightUpLeg');
    const perDir = {};
    const poseByDir = {};
    for (const deg of [0, 90, 180, 270]) {
      const cfg = make(deg); const dir = [Math.sin(deg * Math.PI / 180), Math.cos(deg * Math.PI / 180)];
      const N = 34; const samples = []; let minH = 99;
      for (let k = 0; k < N; k++) {
        const t = k * cycle / N;
        const r = api.evaluateAtForParity(t, cfg, attOff, ikOff, shOff);
        const l = r.joint_heads[ltoe], rr = r.joint_heads[rtoe]; const h = Math.min(l[2], rr[2]); minH = Math.min(minH, h);
        const rv = r.joint_heads[rsh].map((v, i) => v - r.joint_heads[lsh][i]);
        const hvec = r.joint_heads[rup].map((v, i) => v - r.joint_heads[lup][i]);
        const fy = Math.atan2(-rv[1], rv[0]) * 180 / Math.PI;
        const hy = Math.atan2(-hvec[1], hvec[0]) * 180 / Math.PI;
        samples.push({ t, dist: r.directional.distance_m, l, r: rr, fy, hy, q: r.composed.rotations });
      }
      const poseBase = samples[0];
      poseByDir[deg] = { t0: poseBase, q0: poseBase.q };
      const thresh = minH + 0.025; let slideSum = 0, slideN = 0, contact = 0; const prev = [null, null];
      for (const s of samples) {
        const body = [dir[0] * s.dist, dir[1] * s.dist, 0]; const feet = [s.l, s.r]; let any = false;
        for (const side of [0, 1]) {
          const f = feet[side];
          if (f[2] <= thresh) {
            any = true; const adj = [f[0] + body[0], f[1] + body[1]];
            if (prev[side]) { slideSum += Math.hypot(adj[0] - prev[side][0], adj[1] - prev[side][1]); slideN++; }
            prev[side] = adj;
          } else prev[side] = null;
        }
        if (any) contact++;
      }
      perDir[deg] = {
        minHeight: minH, maxSwingHeight: Math.max(...samples.flatMap((s) => [s.l[2], s.r[2]])),
        contactCoverage: contact / N, meanStanceSlide: slideSum / Math.max(1, slideN),
        shoulderYawMin: Math.min(...samples.map((s) => s.fy)), shoulderYawMax: Math.max(...samples.map((s) => s.fy)),
        pelvisYawMin: Math.min(...samples.map((s) => s.hy)), pelvisYawMax: Math.max(...samples.map((s) => s.hy)),
      };
    }
    // Independent upper-body action targets on the authored right strafe.
    const indepCfg = make(90);
    const attOn = { ...attOff, enabled: true, target: [0.45, 0.55, 1.62] };
    const ikOn = { ...ikOff, enabled: true, target_mode: 'world', world_target: [0.25, 0.35, 1.1] };
    const shOn = { ...shOff, enabled: true, target_mode: 'world', world_target: [-0.35, 0.35, 1.15] };
    const ie = api.evaluateAtForParity(0.13, indepCfg, attOn, ikOn, shOn);
    // Four-direction blending at diagonals (no authored diagonal cycles).
    const diagonal = {};
    for (const deg of [45, 135, 225, 315]) {
      const cfg = make(deg); const r = api.evaluateAtForParity(0.13, cfg, attOff, ikOff, shOff);
      diagonal[deg] = { dir: r.directional.direction_deg, weights: r.directional.weights, phase: r.directional.phase_cycles, finite: r.positions.every(Number.isFinite) };
    }
    // Mirror relationship check between right and left strafe at the same phase:
    // lateral foot placement/timing is mirrored exactly; the shield-left forward
    // stagger is deliberately preserved (so y differs only by that stagger).
    const mirrorDiffs = [];
    for (const k of [0, 4, 8, 16, 24]) {
      const t = k * cycle / 34;
      const rr = api.evaluateAtForParity(t, make(90), attOff, ikOff, shOff);
      const ll = api.evaluateAtForParity(t, make(270), attOff, ikOff, shOff);
      const xDiff = Math.abs(rr.joint_heads[ltoe][0] + ll.joint_heads[rtoe][0]) + Math.abs(rr.joint_heads[rtoe][0] + ll.joint_heads[ltoe][0]);
      const yDiff = Math.abs(rr.joint_heads[ltoe][1] - ll.joint_heads[rtoe][1]) + Math.abs(rr.joint_heads[rtoe][1] - ll.joint_heads[ltoe][1]);
      const zDiff = Math.abs(rr.joint_heads[ltoe][2] - ll.joint_heads[rtoe][2]) + Math.abs(rr.joint_heads[rtoe][2] - ll.joint_heads[ltoe][2]);
      mirrorDiffs.push({ xDiff, yDiff, zDiff });
    }
    return {
      metadata: {
        clipSet: p.combat_locomotion_clip_set, template: tpl,
        authoredSummaries: p.clip_summaries.filter((c) => c.kind === 'authored_combat_locomotion').map((c) => c.clip_key).sort(),
        combatInfo: p.locomotion_families.find((f) => f.family_id === 'shielded_combat'),
      },
      perDir, indep: { att: ie.attention.applied_joints.length, ik: ie.ik_contact.applied_joints.length, sh: ie.shield_target.applied_joints.length, ikErr: ie.ik_contact.target_error_m, shErr: ie.shield_target.target_error_m, claims: ie.claims.filter(Boolean).length, conflicts: ie.conflicts.length },
      diagonal, mirrorDiffs,
    };
  });
  // Rust parity on authored combat diagonal blend.
  const shieldOffCombat = await page.evaluate(() => ({ ...window.animationStudio.getShieldTargetConfig(), enabled: false }));
  const combatParity = await parityAt(0.13, (() => {
    const cfg = clone(baseConfig);
    const tpl = clone(dirMeta.templates.shielded_combat.four_cardinal);
    cfg.directional = Object.assign({}, clone(cfg.directional), tpl, {
      velocity: [Math.sin(45 * Math.PI / 180) * 0.8, Math.cos(45 * Math.PI / 180) * 0.8],
      velocity_keys: [], velocity_interpolation: 'linear', phase_origin_cycles: 0, idle_blend_speed_m_s: 0.2, direction_transition_ms: 100,
    });
    cfg.events = [];
    return cfg;
  })(), { ...attOff, enabled: false }, { ...ikOff, enabled: false }, shieldOffCombat);
  check('CA3 follow-up: original authored four-direction shielded combat locomotion has grounded planted-foot contacts, forward facing without 90° pelvis yaw, independent gaze/shield/weapon targets, mirrored strafes and continuous four-cardinal diagonal blending with Rust parity',
    combatMetrics.metadata.clipSet.clip_set_id === 'shielded_combat_locomotion_authored_v1' &&
    combatMetrics.metadata.clipSet.status === 'original_authored_combat_locomotion_v1' &&
    combatMetrics.metadata.clipSet.source_provenance.uses_v2bm === false && combatMetrics.metadata.clipSet.source_provenance.uses_mixamo_clip_data === false &&
    combatMetrics.metadata.clipSet.max_ik_reach_clamp_m < 1e-9 &&
    combatMetrics.metadata.combatInfo.status === 'original_authored_combat_locomotion_v1' && combatMetrics.metadata.combatInfo.modes.join() === 'four_cardinal' &&
    Math.abs(combatMetrics.metadata.template.stride_length_m - 0.4) < 1e-9 && Math.abs(combatMetrics.metadata.template.cycle_duration_s - 0.5) < 1e-9 &&
    Math.abs(combatMetrics.metadata.template.recommended_speed_m_s - 0.8) < 1e-9 &&
    combatMetrics.metadata.template.upper_override === null &&
    combatMetrics.metadata.authoredSummaries.join() === 'authored_combat_shielded_back_v1,authored_combat_shielded_fwd_v1,authored_combat_shielded_left_v1,authored_combat_shielded_right_v1' &&
    ['forward', 'backward', 'right', 'left'].every((d) => {
      const g = combatMetrics.metadata.clipSet.diagnostics[d];
      return Math.abs(g.min_toe_height_m) < 1e-6 && g.mean_planted_stance_slide_m_per_frame < 1e-9 &&
        Math.abs(g.shoulder_facing_yaw_deg_min + 6.5) < 3 && Math.abs(g.shoulder_facing_yaw_deg_max + 6.5) < 3 &&
        Math.abs(g.pelvis_facing_yaw_deg_min) < 4 && Math.abs(g.pelvis_facing_yaw_deg_max) < 4 &&
        g.loop_seam_max_quat_angle_rad < 1e-6;
    }) &&
    [0, 90, 180, 270].every((deg) => {
      const m = combatMetrics.perDir[deg];
      return m.minHeight > -0.01 && m.maxSwingHeight > 0.05 && m.contactCoverage >= 0.99 && m.meanStanceSlide < 0.01 &&
        m.shoulderYawMin > -15 && m.shoulderYawMax < 5 && m.pelvisYawMin > -10 && m.pelvisYawMax < 10 &&
        (m.pelvisYawMax - m.pelvisYawMin) < 10;
    }) &&
    combatMetrics.indep.att === 4 && combatMetrics.indep.ik === 2 && combatMetrics.indep.sh === 2 &&
    combatMetrics.indep.ikErr < 1e-4 && combatMetrics.indep.shErr < 1e-4 &&
    combatMetrics.indep.claims === 0 && combatMetrics.indep.conflicts === 0 &&
    [45, 135, 225, 315].every((deg) => combatMetrics.diagonal[deg].finite && combatMetrics.diagonal[deg].weights.length === 2 &&
      Math.abs(combatMetrics.diagonal[deg].weights.reduce((a, w) => a + w.weight, 0) - 1) < 1e-9) &&
    combatMetrics.mirrorDiffs.every((m) => m.xDiff < 0.02 && m.yDiff < 0.16 && m.zDiff < 0.02) &&
    combatParity.maxQAngle < 1e-6 && combatParity.dirOk && combatParity.dirDiff < 1e-9 &&
    combatParity.rustDirectional?.smoothed_speed_m_s != null && combatParity.rustDirectional?.direction_transition_ms != null,
    JSON.stringify({ metadata: { clipSet: { id: combatMetrics.metadata.clipSet.clip_set_id, status: combatMetrics.metadata.clipSet.status, provenance: combatMetrics.metadata.clipSet.source_provenance, diagnostics: combatMetrics.metadata.clipSet.diagnostics }, template: { slots: combatMetrics.metadata.template.slots, stride: combatMetrics.metadata.template.stride_length_m, cycle: combatMetrics.metadata.template.cycle_duration_s }, authoredSummaries: combatMetrics.metadata.authoredSummaries }, perDir: combatMetrics.perDir, indep: combatMetrics.indep, diagonal: combatMetrics.diagonal, mirror: combatMetrics.mirrorDiffs, parity: { q: combatParity.maxQAngle, dirOk: combatParity.dirOk, dirDiff: combatParity.dirDiff } }));

  // Deterministic directional transition demonstrations: D -> W+D -> W -> W+A -> A,
  // direct lateral reversal, movement-to-idle and opposing-input cancellation.
  const transitionDemo = await page.evaluate(() => {
    const api = window.animationStudio; const p = api.getPayload(); const base = api.getConfig();
    const tpl = p.locomotion_templates.shielded_combat.four_cardinal; const speed = tpl.recommended_speed_m_s;
    const attOff = { ...api.getAttentionConfig(), enabled: false }, ikOff = { ...api.getIkConfig(), enabled: false }, shOff = { ...api.getShieldTargetConfig(), enabled: false };
    const cfgKeys = (keys, transitionMs, idleBlend = 0.2) => {
      const cfg = JSON.parse(JSON.stringify(base));
      cfg.directional = Object.assign({}, JSON.parse(JSON.stringify(cfg.directional)), JSON.parse(JSON.stringify(tpl)), {
        velocity: [keys[keys.length - 1].vx, keys[keys.length - 1].vy], velocity_keys: keys, velocity_interpolation: 'step',
        phase_origin_cycles: 0, idle_blend_speed_m_s: idleBlend, direction_transition_ms: transitionMs,
      });
      cfg.events = [];
      return cfg;
    };
    const qAng = (a, b) => { let dot = 0; for (let k = 0; k < 4; k++) dot += a[k] * b[k]; return 2 * Math.acos(Math.min(1, Math.abs(dot))); };
    const scan = (cfg, dt = 0.0125, tmax = 1.75) => {
      let prev = null, maxStep = 0, finite = true; const rows = [];
      for (let i = 0; i <= Math.round(tmax / dt); i++) {
        const t = i * dt;
        const r = api.evaluateAtForParity(t, cfg, attOff, ikOff, shOff);
        const qs = r.composed.rotations;
        if (!qs.flat().every(Number.isFinite) || !r.joint_heads.flat().every(Number.isFinite)) finite = false;
        if (prev) for (let j = 0; j < qs.length; j++) maxStep = Math.max(maxStep, qAng(qs[j], prev[j]));
        prev = qs;
        const ltoe = p.joints.indexOf('mixamorig:LeftToeBase'), rtoe = p.joints.indexOf('mixamorig:RightToeBase');
        const lsh = p.joints.indexOf('mixamorig:LeftShoulder'), rsh = p.joints.indexOf('mixamorig:RightShoulder');
        const lup = p.joints.indexOf('mixamorig:LeftUpLeg'), rup = p.joints.indexOf('mixamorig:RightUpLeg');
        const rv = r.joint_heads[rsh].map((v, k) => v - r.joint_heads[lsh][k]);
        const hv = r.joint_heads[rup].map((v, k) => v - r.joint_heads[lup][k]);
        rows.push({
          t, dir: r.directional.direction_deg, dist: r.directional.distance_m, phase: r.directional.phase_cycles,
          speed: r.directional.speed_m_s, smooth: r.directional.smoothed_speed_m_s, loco: r.directional.locomotion_weight,
          weights: r.directional.weights.map((w) => [Math.round(w.angle_deg), +w.weight.toFixed(4)]),
          shoulderYaw: Math.atan2(-rv[1], rv[0]) * 180 / Math.PI, pelvisYaw: Math.atan2(-hv[1], hv[0]) * 180 / Math.PI,
          toeL: r.joint_heads[ltoe].slice(), toeR: r.joint_heads[rtoe].slice(), phaseDelta: 0,
        });
      }
      for (let i = 1; i < rows.length; i++) rows[i].phaseDelta = ((rows[i].phase - rows[i - 1].phase + 1) % 1);
      return { maxStep, finite, rows };
    };
    const d = speed * Math.SQRT1_2;
    const keys = [
      { time_s: 0.00, vx: speed, vy: 0 }, { time_s: 0.35, vx: d, vy: d }, { time_s: 0.70, vx: 0, vy: speed },
      { time_s: 1.05, vx: -d, vy: d }, { time_s: 1.40, vx: -speed, vy: 0 }, { time_s: 1.75, vx: -speed, vy: 0 },
    ];
    const seq100 = scan(cfgKeys(keys, 100));
    const seq0 = scan(cfgKeys(keys, 0));
    const at = (scanRes, t) => scanRes.rows[Math.round(t / 0.0125)];
    const seqSamples = [0.34, 0.375, 0.4, 0.45, 0.69, 0.75, 1.04, 1.1, 1.15, 1.39, 1.45, 1.5].map((t) => {
      const row = at(seq100, t); return { t, dir: row.dir, dist: row.dist, phase: row.phase, weights: row.weights };
    });
    const phaseExpected = (t) => ((speed * t / tpl.stride_length_m) % 1 + 1) % 1;
    const seqPhaseOk = seq100.rows.every((row) => Math.abs(row.phase - phaseExpected(row.t)) < 1e-9);
    // Direct lateral reversal D -> A with smooth crossfade.
    const revKeys = [{ time_s: 0, vx: speed, vy: 0 }, { time_s: 0.4, vx: -speed, vy: 0 }, { time_s: 0.8, vx: -speed, vy: 0 }, { time_s: 1.2, vx: 0, vy: 0 }];
    const rev100 = scan(cfgKeys(revKeys, 100), 0.0125, 1.4);
    const rev0 = scan(cfgKeys(revKeys, 0), 0.0125, 1.4);
    const revSamples = [0.39, 0.4, 0.425, 0.45, 0.5, 0.8, 1.15, 1.25, 1.3].map((t) => {
      const row = at(rev100, t); return { t, dir: row.dir, dist: row.dist, phase: row.phase, weights: row.weights, loco: row.loco, smooth: row.smooth };
    });
    // Movement-to-idle: phase stops immediately (no reset) while pose fades smoothly.
    const stopKeys = [{ time_s: 0, vx: speed, vy: 0 }, { time_s: 0.4, vx: 0, vy: 0 }, { time_s: 1.0, vx: 0, vy: 0 }];
    const stop100 = scan(cfgKeys(stopKeys, 100), 0.0125, 0.65);
    const stop0 = scan(cfgKeys(stopKeys, 0), 0.0125, 0.65);
    const stopRows = [0.39, 0.4, 0.425, 0.45, 0.475, 0.5, 0.55, 0.6, 0.625].map((t) => {
      const row = at(stop100, t); return { t, dist: row.dist, phase: row.phase, loco: row.loco, smooth: row.smooth, weights: row.weights };
    });
    const stopEnd = stop100.rows[Math.round(0.63 / 0.0125)];
    const finalPoseIdentity = (() => { const r = api.evaluateAtForParity(0.63, cfgKeys(stopKeys, 100), attOff, ikOff, shOff); return r.composed.rotations.every((q) => Math.abs(q[0]) + Math.abs(q[1]) + Math.abs(q[2]) < 1e-9 && Math.abs(Math.abs(q[3]) - 1) < 1e-9); })();
    // Adjustable values.
    const adj50 = scan(cfgKeys(keys, 50), 0.0125, 0.5);
    const adj150 = scan(cfgKeys(keys, 150), 0.0125, 0.6);
    const w50 = at(adj50, 0.4).weights, w150 = at(adj150, 0.4).weights;
    return {
      seq100: { maxStep: seq100.maxStep, finite: seq100.finite, phaseOk: seqPhaseOk, samples: seqSamples, maxAbsShoulder: Math.max(...seq100.rows.map((r) => Math.abs(r.shoulderYaw))), maxAbsPelvis: Math.max(...seq100.rows.map((r) => Math.abs(r.pelvisYaw))) },
      seq0: { maxStep: seq0.maxStep, finite: seq0.finite },
      rev100: { maxStep: rev100.maxStep, finite: rev100.finite, samples: revSamples, maxAbsShoulder: Math.max(...rev100.rows.map((r) => Math.abs(r.shoulderYaw))), maxAbsPelvis: Math.max(...rev100.rows.map((r) => Math.abs(r.pelvisYaw))) },
      rev0: { maxStep: rev0.maxStep, finite: rev0.finite },
      stop100: { maxStep: stop100.maxStep, finite: stop100.finite, rows: stopRows, phaseStable: stopRows.filter((r) => r.t >= 0.4).every((r) => Math.abs(r.phase - 0.8) < 1e-9 && Math.abs(r.dist - 0.32) < 1e-9), endLoco: stopEnd.loco, endWeights: stopEnd.weights, finalIdentity: finalPoseIdentity },
      stop0: { maxStep: stop0.maxStep, finite: stop0.finite },
      adjustable: { w50, w150, transition50: 50, transition150: 150 },
    };
  });
  check('CA3 follow-up: adjustable 80–150 ms animation-only directional transitions preserve accumulated gait phase across D→W+D→W→W+A→A, direct lateral reversal and movement-to-idle, crossfade smoothly with no snapping/unintended body rotation, and cancel simultaneous opposing inputs',
    transitionDemo.seq100.finite && transitionDemo.seq100.phaseOk &&
    transitionDemo.seq100.maxStep < 0.2 && transitionDemo.seq0.maxStep > transitionDemo.seq100.maxStep * 1.5 &&
    transitionDemo.seq100.maxAbsShoulder < 15 && transitionDemo.seq100.maxAbsPelvis < 10 &&
    transitionDemo.seq100.samples.some((s) => Math.abs(s.dir - 45) < 1e-6 && s.dist > 0.27 && s.dist < 0.36) &&
    transitionDemo.seq100.samples.some((s) => Math.abs(s.dir - 0) < 1e-6) &&
    transitionDemo.seq100.samples.some((s) => Math.abs(s.dir - 315) < 1e-6) &&
    transitionDemo.seq100.samples.every((s) => s.weights.reduce((a, w) => a + w[1], 0) > 0.999 && s.weights.reduce((a, w) => a + w[1], 0) < 1.001) &&
    transitionDemo.rev100.finite && transitionDemo.rev100.maxStep < 0.36 &&
    transitionDemo.rev100.maxStep < transitionDemo.rev0.maxStep &&
    transitionDemo.rev100.maxAbsShoulder < 15 && transitionDemo.rev100.maxAbsPelvis < 10 &&
    transitionDemo.rev100.samples.some((s) => s.t === 0.4 && s.dir === 90) &&
    transitionDemo.rev100.samples.some((s) => s.t === 0.45 && s.weights.length === 2 && s.weights.some((w) => w[0] === 90) && s.weights.some((w) => w[0] === 270)) &&
    transitionDemo.rev100.samples.some((s) => s.t === 0.5 && s.dir === 270) &&
    transitionDemo.stop100.finite && transitionDemo.stop100.maxStep < 0.36 &&
    transitionDemo.stop100.maxStep < transitionDemo.stop0.maxStep * 0.35 &&
    transitionDemo.stop100.phaseStable && transitionDemo.stop100.finalIdentity &&
    transitionDemo.stop100.rows.every((r, i, a) => i === 0 || r.loco <= a[i - 1].loco + 1e-9) &&
    transitionDemo.stop100.rows.some((r) => r.loco > 0.05 && r.loco < 0.95) &&
    transitionDemo.stop100.endLoco === 0 && transitionDemo.stop100.endWeights.length === 0 &&
    transitionDemo.adjustable.w50.length > 0 && transitionDemo.adjustable.w150.length > 0 &&
    transitionDemo.adjustable.w50[0][1] !== transitionDemo.adjustable.w150[0][1],
    JSON.stringify(transitionDemo));

  // Real interactive keyboard sequence: D -> W+D -> W -> W+A -> A and simultaneous opposing inputs.
  await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    await api.resetAttackExample();
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setTimelineTime(0); api.setPlaying(false);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  });
  await page.click('#interactive-toggle-btn');
  await page.waitForFunction(() => window.animationStudio.getInteractiveState().active, null, { timeout: 5000 });
  await page.waitForTimeout(80);
  const keyState = async (label) => page.evaluate((label) => {
    const api = window.animationStudio; const e = api.getEvaluation(); const st = api.getInteractiveState();
    return { label, keys: st.keys, time: e.timeline_time, loco: e.locomotion_time, vel: st.directional?.velocity || [0, 0],
      dirDeg: e.directional?.direction_deg ?? null, dist: e.directional?.distance_m ?? null, phase: e.directional?.phase_cycles ?? null,
      weights: e.directional?.weights || [], finite: e.positions.every(Number.isFinite),
      status: document.getElementById('interactive-status')?.textContent || '' };
  }, label);
  const realSeq = [];
  await page.keyboard.down('d'); await page.waitForTimeout(170); realSeq.push(await keyState('D'));
  await page.keyboard.down('w'); await page.waitForTimeout(170); realSeq.push(await keyState('W+D'));
  await page.keyboard.up('d'); await page.waitForTimeout(170); realSeq.push(await keyState('W'));
  await page.keyboard.down('a'); await page.waitForTimeout(170); realSeq.push(await keyState('W+A'));
  await page.keyboard.up('w'); await page.waitForTimeout(170); realSeq.push(await keyState('A'));
  await page.keyboard.up('a'); await page.waitForTimeout(120); realSeq.push(await keyState('idle'));
  // Opposing inputs: A+D and W+S cancel velocity with no NaN/phase reset.
  await page.keyboard.down('a'); await page.keyboard.down('d'); await page.waitForTimeout(150);
  const oppAD = await keyState('A+D');
  await page.keyboard.up('a'); await page.keyboard.up('d'); await page.waitForTimeout(100);
  await page.keyboard.down('w'); await page.keyboard.down('s'); await page.waitForTimeout(150);
  const oppWS = await keyState('W+S');
  await page.keyboard.up('w'); await page.keyboard.up('s'); await page.waitForTimeout(100);
  // Adjustable transition slider through the real UI and exit via real button.
  await page.locator('#interactive-transition-ms').evaluate((el) => { el.value = '150'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  const transUi150 = await page.evaluate(() => ({ ms: window.animationStudio.getDirectionalConfig().direction_transition_ms, label: document.getElementById('interactive-transition-ms-label')?.textContent, value: document.getElementById('interactive-transition-ms')?.value }));
  await page.locator('#interactive-transition-ms').evaluate((el) => { el.value = '80'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  const transUi80 = await page.evaluate(() => ({ ms: window.animationStudio.getDirectionalConfig().direction_transition_ms, label: document.getElementById('interactive-transition-ms-label')?.textContent }));
  await page.locator('#interactive-transition-ms').evaluate((el) => { el.value = '100'; el.dispatchEvent(new Event('input', { bubbles: true })); });
  await page.click('#interactive-toggle-btn');
  await page.waitForFunction(() => !window.animationStudio.getInteractiveState().active, null, { timeout: 5000 });
  const contOf = (deg) => seg => {
    const v = seg.vel; const sp = Math.hypot(...v); if (sp < 1e-6) return false;
    const d = ((Math.atan2(v[0], v[1]) * 180 / Math.PI) % 360 + 360) % 360;
    const diff = Math.abs(((d - deg + 540) % 360) - 180); return diff < 2 && seg.finite && seg.weights.reduce((a, w) => a + w.weight, 0) > 0.999;
  };
  check('CA3 follow-up: interactive real keyboard D→W+D→W→W+A→A preserves accumulated phase with immediate direction intent, movement-to-idle settles, opposing inputs cancel cleanly, and the transition duration is adjustable in the UI',
    realSeq.length === 6 &&
    contOf(90)(realSeq[0]) && contOf(45)(realSeq[1]) && contOf(0)(realSeq[2]) && contOf(315)(realSeq[3]) && contOf(270)(realSeq[4]) &&
    Math.hypot(...realSeq[5].vel) < 1e-6 &&
    realSeq.every((s, i) => i === 0 || s.dist >= realSeq[i - 1].dist - 1e-9) &&
    realSeq[4].dist > realSeq[0].dist + 0.15 &&
    realSeq.every((s) => s.finite && (s.dist == null || Number.isFinite(s.dist))) &&
    oppAD.keys.includes('KeyA') && oppAD.keys.includes('KeyD') && Math.hypot(...oppAD.vel) < 1e-9 && oppAD.finite &&
    oppWS.keys.includes('KeyW') && oppWS.keys.includes('KeyS') && Math.hypot(...oppWS.vel) < 1e-9 && oppWS.finite &&
    Math.abs((oppAD.phase ?? 0) - (oppWS.phase ?? 100)) < 0.2 &&
    transUi150.ms === 150 && transUi150.label.includes('150') && transUi80.ms === 80 && transUi80.label.includes('80'),
    JSON.stringify({ realSeq, oppAD, oppWS, transUi150, transUi80 }));

  // Bounded CA3 corrections: live contact eligibility and timeline-wrap timing.
  await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    api.exitAttackPreview();
    await api.resetAttackExample();
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setTimelineTime(0); api.setPlaying(false);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  });
  await page.click('#interactive-toggle-btn');
  await page.waitForFunction(() => window.animationStudio.getInteractiveState().active, null, { timeout: 5000 });
  await page.evaluate(() => { window.animationStudio.setPlaying(false); window.animationStudio.setTimelineTime(0); });
  await page.click('#interactive-attack-btn');
  await page.waitForTimeout(60);
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.15));
  const liveInactiveWindow = await page.evaluate(() => { const s = window.animationStudio.getInteractiveState(); return { live: s.liveContact, evalAttack: s.evaluationAttack, attackTime: s.attack?.attack_time_s }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.403));
  const liveActiveHit = await page.evaluate(() => { const s = window.animationStudio.getInteractiveState(); return { live: s.liveContact, evalAttack: s.evaluationAttack, attackTime: s.attack?.attack_time_s, layers: window.animationStudio.getEvaluation().active_layers.map((l) => l.id) }; });
  // Disable the active attack shape via the real collision shape card UI.
  await page.locator('#studio-collision-section').scrollIntoViewIfNeeded();
  await page.waitForTimeout(80);
  await page.locator('[data-collision-shape-toggle="sword_blade_capsule"]').click();
  await page.waitForTimeout(120);
  const liveShapeDisabled = await page.evaluate(() => { const api = window.animationStudio; api.setTimelineTime(0.403); const s = api.getInteractiveState(); return { live: s.liveContact, attackTime: s.attack?.attack_time_s, shapeEnabled: api.getAttackDraft().collision_shapes.find((x) => x.id === 'sword_blade_capsule')?.enabled }; });
  await page.locator('[data-collision-shape-toggle="sword_blade_capsule"]').click();
  await page.waitForTimeout(120);
  const liveShapeRestored = await page.evaluate(() => { const api = window.animationStudio; api.setTimelineTime(0.403); const s = api.getInteractiveState(); return { live: s.liveContact, shapeEnabled: api.getAttackDraft().collision_shapes.find((x) => x.id === 'sword_blade_capsule')?.enabled }; });
  // Inactive shape-specific window at an otherwise active attack time.
  const liveInactiveShapeWindow = await page.evaluate(() => {
    const api = window.animationStudio; const def = api.getAttackDraft();
    const blade = def.collision_shapes.find((x) => x.id === 'sword_blade_capsule');
    const original = JSON.parse(JSON.stringify(blade.source_windows));
    blade.source_windows = [{ id: 'shifted_window', label: 'shifted', source_start_s: 0.58, source_end_s: 0.70 }];
    api.setAttackDraft(def);
    api.setTimelineTime(0.403);
    const s = api.getInteractiveState();
    const out = { live: s.liveContact, evalAttack: s.evaluationAttack, attackTime: s.attack?.attack_time_s };
    const restore = api.getAttackDraft(); restore.collision_shapes.find((x) => x.id === 'sword_blade_capsule').source_windows = original; api.setAttackDraft(restore);
    return out;
  });
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.74));
  await page.click('#interactive-cancel-btn');
  await page.waitForTimeout(60);
  const liveCanceled = await page.evaluate(() => { const s = window.animationStudio.getInteractiveState(); return { live: s.liveContact, attack: s.attack }; });

  // Timeline wrap boundary: start attack near 600 s, cross 0, then complete; start shield near wrap and hold across 0.
  await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    await api.resetAttackExample();
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setTimelineTime(0); api.setPlaying(false);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  });
  await page.click('#interactive-toggle-btn');
  await page.waitForFunction(() => window.animationStudio.getInteractiveState().active, null, { timeout: 5000 });
  await page.evaluate(() => { window.animationStudio.setPlaying(false); window.animationStudio.setTimelineTime(599.85); });
  await page.click('#interactive-attack-btn');
  await page.waitForTimeout(50);
  const wrapAttackStart = await page.evaluate(() => { const s = window.animationStudio.getInteractiveState(); return { attack: s.attack, timeline: s.timeline, layers: window.animationStudio.getEvaluation().active_layers.map((l) => l.id) }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(600));
  const wrapAttackCrossed = await page.evaluate(() => { const api = window.animationStudio; const s = api.getInteractiveState(); const e = api.getEvaluation(); return { attack: s.attack, timeline: s.timeline, evalAttack: s.evaluationAttack, layers: e.active_layers.map((l) => l.id), live: s.liveContact, eventLog: s.attack?.eventLog?.map((x) => x.id) }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.58));
  const wrapAttackStrike = await page.evaluate(() => { const api = window.animationStudio; const s = api.getInteractiveState(); const e = api.getEvaluation(); return { attack: s.attack, timeline: s.timeline, evalAttack: s.evaluationAttack, layers: e.active_layers.map((l) => l.id), eventLog: s.attack?.eventLog?.map((x) => x.id) }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.95));
  const wrapAttackDone = await page.evaluate(() => { const api = window.animationStudio; const s = api.getInteractiveState(); const e = api.getEvaluation(); return { attack: s.attack, timeline: s.timeline, layers: e.active_layers.map((l) => l.id), eventLog: s.attack?.eventLog?.map((x) => x.id), live: s.liveContact }; });
  // Shield wrap via real F key.
  await page.evaluate(() => { const api = window.animationStudio; api.setTimelineTime(599.9); document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur(); });
  await page.keyboard.press('f');
  await page.waitForTimeout(80);
  const wrapShieldStart = await page.evaluate(() => { const s = window.animationStudio.getInteractiveState(); return { shield: s.shield, layers: window.animationStudio.getEvaluation().active_layers.map((l) => l.id) }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(600));
  const wrapShieldCrossed = await page.evaluate(() => { const s = window.animationStudio.getInteractiveState(); const e = window.animationStudio.getEvaluation(); return { shield: s.shield, layers: e.active_layers.map((l) => l.id) }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(1.0));
  const wrapShieldHeld = await page.evaluate(() => { const s = window.animationStudio.getInteractiveState(); const e = window.animationStudio.getEvaluation(); return { shield: s.shield, layers: e.active_layers.map((l) => l.id) }; });
  await page.evaluate(() => window.animationStudio.setTimelineTime(2.3));
  const wrapShieldLowered = await page.evaluate(() => { const s = window.animationStudio.getInteractiveState(); const e = window.animationStudio.getEvaluation(); return { shield: s.shield, layers: e.active_layers.map((l) => l.id) }; });
  await page.click('#interactive-toggle-btn');
  await page.waitForFunction(() => !window.animationStudio.getInteractiveState().active, null, { timeout: 5000 });
  check('CA3 follow-up: live contact never reports hits outside active attack windows or from disabled/inactive collision shapes, and attack/shield timing remains continuous across the interactive timeline wrap boundary',
    liveInactiveWindow.live?.status === 'inactive_attack_window' && liveInactiveWindow.live?.outcome == null && liveInactiveWindow.evalAttack?.collision_eligible === false &&
    liveActiveHit.live?.outcome === 'hit' && liveActiveHit.live?.shape_id === 'sword_blade_capsule' && liveActiveHit.evalAttack?.collision_eligible === true &&
    liveActiveHit.layers.some((id) => id.startsWith('interactive_attack_')) &&
    liveShapeDisabled.shapeEnabled === false && liveShapeDisabled.live?.outcome == null &&
    (liveShapeDisabled.live?.status === 'inactive_collision_shape' || liveShapeDisabled.live?.status === 'inactive_shape_window') &&
    liveShapeRestored.shapeEnabled === true && liveShapeRestored.live?.outcome === 'hit' &&
    liveInactiveShapeWindow.live?.outcome == null && liveInactiveShapeWindow.live?.status === 'inactive_shape_window' && liveInactiveShapeWindow.evalAttack?.collision_eligible === true &&
    liveCanceled.attack?.active === false && liveCanceled.live?.status === 'no_active_attack' && liveCanceled.live?.outcome == null &&
    wrapAttackStart.attack?.active === true && Math.abs(wrapAttackStart.attack.startTime - 599.85) < 1e-6 &&
    wrapAttackCrossed.attack?.active === true && wrapAttackCrossed.timeline.time < 1 && Math.abs(wrapAttackCrossed.attack.attack_time_s - 0.15) < 1e-6 &&
    wrapAttackCrossed.evalAttack?.in_windup === true && wrapAttackCrossed.layers.some((id) => id.startsWith('interactive_attack_')) &&
    wrapAttackStrike.attack?.active === true && Math.abs(wrapAttackStrike.attack.attack_time_s - 0.73) < 1e-6 &&
    wrapAttackStrike.evalAttack?.in_strike === true && wrapAttackStrike.evalAttack?.in_recovery === true && wrapAttackStrike.evalAttack?.can_cancel === true &&
    ['sound_whoosh', 'impact_blade', 'sound_impact'].every((id) => (wrapAttackStrike.eventLog || []).includes(id)) &&
    wrapAttackDone.attack?.active === false && wrapAttackDone.attack?.completed === true && wrapAttackDone.attack?.recovered === true &&
    !wrapAttackDone.layers.some((id) => id.startsWith('interactive_attack_')) &&
    (wrapAttackDone.eventLog || []).includes('sound_follow_through') && wrapAttackDone.live?.outcome == null &&
    wrapShieldStart.shield?.active === true && Math.abs(wrapShieldStart.shield.startTime - 599.9) < 1e-6 &&
    wrapShieldCrossed.shield?.active === true && wrapShieldCrossed.layers.includes('shield_guard') &&
    wrapShieldHeld.shield?.active === true && wrapShieldHeld.layers.includes('shield_guard') &&
    wrapShieldLowered.shield?.active === false && wrapShieldLowered.shield?.completed === true && !wrapShieldLowered.layers.includes('shield_guard'),
    JSON.stringify({ liveInactiveWindow, liveActiveHit: { live: liveActiveHit.live, eval: liveActiveHit.evalAttack, layers: liveActiveHit.layers }, liveShapeDisabled, liveShapeRestored, liveInactiveShapeWindow, liveCanceled, wrapAttackStart: { attack: wrapAttackStart.attack, timeline: wrapAttackStart.timeline }, wrapAttackCrossed, wrapAttackStrike, wrapAttackDone, wrapShieldStart, wrapShieldCrossed, wrapShieldHeld, wrapShieldLowered }));

  // ---------- Follow-up visual evidence: original placeholder vs authored strafes, authored directions, and transients ----------
  await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    api.exitAttackPreview(); api.exitAuthoringPreview();
    api.setCollisionAuto(false);
    await api.resetAttackExample();
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setEventMuted('gesture', true); api.setEventMuted('shield_guard', true);
    api.setEquipment({ show_shield: true, show_sword: true });
    api.setTimelineTime(0); api.setPlaying(false);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  });
  await page.click('[data-studio-view="front"]');
  await page.waitForTimeout(220);
  const followupShots = [];
  const captureViewport = async (filename) => {
    const outPath = path.join(REVIEW, filename);
    await page.locator('#studio-viewport').screenshot({ path: outPath });
    await page.waitForTimeout(60);
    followupShots.push({ filename, path: outPath });
    return outPath;
  };
  // Old derived placeholder shielded right strafe at 4 phases.
  const oldStrafePhases = ['0', '25', '50', '75'];
  const oldStrafeFiles = [];
  await page.evaluate(() => {
    const api = window.animationStudio;
    api.setLocomotionFamily('shielded', 'four_cardinal');
    const tpl = api.getPayload().locomotion_templates.shielded.four_cardinal;
    const speed = tpl.recommended_speed_m_s || (tpl.stride_length_m / (api.getPayload().directional_clip_set.cycle_duration_s || 0.9666667));
    api.setMovementDirection(90); api.setMovementSpeed(speed);
  });
  for (let i = 0; i < 4; i++) {
    await page.evaluate((i) => {
      const api = window.animationStudio;
      const tpl = api.getPayload().locomotion_templates.shielded.four_cardinal;
      const cycle = api.getPayload().directional_clip_set.cycle_duration_s || 0.9666667;
      api.setTimelineTime((i / 4) * cycle);
    }, i);
    await page.waitForTimeout(170);
    oldStrafeFiles.push(await captureViewport(`ca3f_old_strafe_${oldStrafePhases[i]}.png`));
  }
  // Authored shielded combat right strafe at same phases.
  const newStrafeFiles = [];
  await page.evaluate(() => {
    const api = window.animationStudio;
    api.setLocomotionFamily('shielded_combat', 'four_cardinal');
    const tpl = api.getPayload().locomotion_templates.shielded_combat.four_cardinal;
    api.setMovementDirection(90); api.setMovementSpeed(tpl.recommended_speed_m_s);
  });
  for (let i = 0; i < 4; i++) {
    await page.evaluate((i) => {
      const api = window.animationStudio;
      const tpl = api.getPayload().locomotion_templates.shielded_combat.four_cardinal;
      api.setTimelineTime((i / 4) * tpl.cycle_duration_s);
    }, i);
    await page.waitForTimeout(170);
    newStrafeFiles.push(await captureViewport(`ca3f_new_strafe_${oldStrafePhases[i]}.png`));
  }
  // Authored four directions at phase 0.25 (same view/zoom).
  const authoredDirFiles = [];
  for (const [label, deg] of [['forward', 0], ['right', 90], ['backward', 180], ['left', 270]]) {
    await page.evaluate(({ deg }) => {
      const api = window.animationStudio;
      const tpl = api.getPayload().locomotion_templates.shielded_combat.four_cardinal;
      api.setLocomotionFamily('shielded_combat', 'four_cardinal');
      api.setMovementDirection(deg); api.setMovementSpeed(tpl.recommended_speed_m_s);
      api.setTimelineTime(0.25 * tpl.cycle_duration_s);
    }, { deg });
    await page.waitForTimeout(170);
    authoredDirFiles.push({ label, path: await captureViewport(`ca3f_dir_${label}.png`) });
  }
  // Compose review sheets with captions in a lightweight browser page.
  const sheetPage = await browser.newPage({ viewport: { width: 1560, height: 900 } });
  const b64 = (file) => fs.readFileSync(file).toString('base64');
  const cellHtml = (file, caption) => `<figure><img src="data:image/png;base64,${b64(file)}"><figcaption>${caption}</figcaption></figure>`;
  const sheetHtml = (title, rows) => `<!doctype html><html><head><meta charset="utf-8"><style>
    body{margin:0;background:#14181e;color:#e8e3d8;font-family:system-ui,sans-serif;padding:18px 20px 22px}
    h1{font-size:19px;margin:0 0 4px;color:#f2eadb}p.sub{margin:0 0 14px;color:#9db0c2;font-size:12px}
    .row{display:grid;grid-template-columns:110px repeat(4,1fr);gap:10px;align-items:center;margin-bottom:12px}
    .row .label{font-weight:700;font-size:13px;color:#ffd28a;line-height:1.3}
    figure{margin:0;background:#1e252d;border:1px solid #33414d;border-radius:5px;overflow:hidden}
    figure img{display:block;width:100%;height:auto}
    figcaption{padding:5px 7px;font-size:11px;color:#c9d5df;text-align:center}
  </style></head><body><h1>${title}</h1><p class="sub">Animation Studio — same fitted rig, front view, procedural sword/shield. Original derived placeholders vs original authored shielded combat set.</p>
    ${rows}</body></html>`;
  const makeRow = (label, files, prefix) => `<div class="row"><div class="label">${label}</div>${files.map((f, i) => cellHtml(f, `${prefix} · phase ${oldStrafePhases[i]}%`)).join('')}</div>`;
  const cmpPath = path.join(REVIEW, 'animation_studio_ca3_followup_strafe_comparison.png');
  await sheetPage.setViewportSize({ width: 1560, height: 660 });
  await sheetPage.setContent(sheetHtml('Right strafe comparison — old rotated-walk placeholder vs authored shielded combat strafe', makeRow('Original\nplaceholder', oldStrafeFiles, 'old shielded placeholder') + makeRow('Authored\nshielded combat', newStrafeFiles, 'authored shielded_combat')), { waitUntil: 'load' });
  await sheetPage.screenshot({ path: cmpPath, fullPage: true });
  fs.copyFileSync(cmpPath, path.join(PREVIEW, 'animation_studio_ca3_followup_strafe_comparison.png'));
  const dirPath = path.join(REVIEW, 'animation_studio_ca3_followup_authored_directions.png');
  await sheetPage.setViewportSize({ width: 1560, height: 450 });
  const dirRow = `<div class="row"><div class="label">Authored\nfour directions</div>${authoredDirFiles.map((x) => cellHtml(x.path, x.label === 'right' ? 'right strafe · phase 25%' : x.label === 'left' ? 'left strafe · phase 25%' : `${x.label} · phase 25%`)).join('')}</div>`;
  await sheetPage.setContent(sheetHtml('Authored shielded combat locomotion — forward, right strafe, backward, left strafe', dirRow), { waitUntil: 'load' });
  await sheetPage.screenshot({ path: dirPath, fullPage: true });
  fs.copyFileSync(dirPath, path.join(PREVIEW, 'animation_studio_ca3_followup_authored_directions.png'));
  await sheetPage.close();
  // Copy representative single frames to preview too.
  fs.copyFileSync(oldStrafeFiles[1], path.join(PREVIEW, 'animation_studio_ca3_followup_old_strafe_placeholder.png'));
  fs.copyFileSync(newStrafeFiles[1], path.join(PREVIEW, 'animation_studio_ca3_followup_authored_strafe_right.png'));
  fs.copyFileSync(oldStrafeFiles[1], path.join(REVIEW, 'animation_studio_ca3_followup_old_strafe_placeholder.png'));
  fs.copyFileSync(newStrafeFiles[1], path.join(REVIEW, 'animation_studio_ca3_followup_authored_strafe_right.png'));
  // Restore default family/direction/timeline state.
  await page.evaluate(() => { const api = window.animationStudio; api.setLocomotionFamily('civilian', 'eight_directional'); api.setMovementDirection(0); api.setMovementSpeed(1.2); api.setTimelineTime(0); api.setPlaying(false); });
  results.metrics.ca3_followup = {
    default_attack_policy: followupDefaultUi,
    upper_attack_review: { followupEnteredUi: { family: followupEnteredUi.family, mode: followupEnteredUi.mode, policy: followupEnteredUi.policy, baseSpeed: followupEnteredUi.baseSpeed }, before: upperBefore, windup: upperWindup, directionChange: upperDirectionChange, phases: upperPhaseSamples, completed: upperCompleted, fullBody: { before: fullBodyBefore, after: fullBodyAfter } },
    combat_locomotion: { metadata: { clip_set: combatMetrics.metadata.clipSet.clip_set_id, status: combatMetrics.metadata.clipSet.status, provenance: combatMetrics.metadata.clipSet.source_provenance, stride_length_m: combatMetrics.metadata.template.stride_length_m, cycle_duration_s: combatMetrics.metadata.template.cycle_duration_s, recommended_speed_m_s: combatMetrics.metadata.template.recommended_speed_m_s, diagnostics: combatMetrics.metadata.clipSet.diagnostics, authored_clips: combatMetrics.metadata.authoredSummaries }, per_direction: combatMetrics.perDir, independent_targets: combatMetrics.indep, diagonal_blending: combatMetrics.diagonal, mirror_diffs: combatMetrics.mirrorDiffs, rust_parity: { maxQAngle: combatParity.maxQAngle, dirOk: combatParity.dirOk, dirDiff: combatParity.dirDiff } },
    transitions: transitionDemo,
    real_keyboard_sequence: realSeq,
    opposing_inputs: { a_plus_d: oppAD, w_plus_s: oppWS },
    transition_ui: { ms150: transUi150, ms80: transUi80 },
    live_contact: { inactive_window: liveInactiveWindow, active_hit: liveActiveHit, shape_disabled: liveShapeDisabled, shape_restored: liveShapeRestored, inactive_shape_window: liveInactiveShapeWindow, canceled: liveCanceled },
    wrap_timing: { attack_start: wrapAttackStart, attack_crossed: wrapAttackCrossed, attack_strike: wrapAttackStrike, attack_done: wrapAttackDone, shield_start: wrapShieldStart, shield_crossed: wrapShieldCrossed, shield_held: wrapShieldHeld, shield_lowered: wrapShieldLowered },
    artifacts: ['animation_studio_ca3_followup_strafe_comparison.png', 'animation_studio_ca3_followup_authored_directions.png', 'animation_studio_ca3_followup_old_strafe_placeholder.png', 'animation_studio_ca3_followup_authored_strafe_right.png'],
  };

  // ---------- CA3 follow-up: independent actor facing (target / gaze / travel) ----------
  const actorMetrics = {};
  await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    api.exitAttackPreview(); api.exitAuthoringPreview();
    api.setCollisionAuto(false);
    await api.resetAttackExample();
    api.setPlaying(false);
    api.setActorFacing({ enabled: true, mode: 'target_facing', body_facing_target: [0, 1.0, 1.0], turn_style: 'immediate', max_turn_rate_deg_s: 360, previous_yaw_deg: null, turn_dt_s: null, actor_position: [0, 0, 0], base_yaw_deg: 0, shared_target: false });
    api.setAttention({ ...api.getAttentionConfig(), enabled: true, target: [0.35, 0.8, 1.55], auto_orbit: false, reaction_delay_s: 0, smoothing_tau_s: 0 });
    api.setIkContact({ ...api.getIkConfig(), enabled: true, target_mode: 'world', world_target: [0.22, 0.28, 1.28], target_orientation_xyzw: null });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: true, target_mode: 'world', world_target: [-0.25, 0.32, 1.15], facing_target: [0.18, 0.62, 1.30] });
    api.setEventMuted('gesture', true); api.setEventMuted('shield_guard', true);
    api.setEquipment({ show_shield: true, show_sword: true });
    api.setLocomotionFamily('shielded_combat', 'four_cardinal');
    api.setMovementDirection(90); api.setMovementSpeed(0.8);
    api.setTimelineTime(0.37);
    api.setActorFacing({ enabled: true, mode: 'target_facing', body_facing_target: [1.0 * Math.sin(0.8), 1.0 * Math.cos(0.8), 1.0], turn_style: 'immediate', previous_yaw_deg: null, turn_dt_s: null });
  });
  await page.waitForTimeout(180);
  const actorUi = await page.evaluate(() => {
    const api = window.animationStudio;
    const ids = ['actor-facing-enabled', 'actor-facing-mode', 'actor-facing-target-x', 'actor-facing-target-y', 'actor-facing-target-z',
      'shared-target-enabled', 'shared-target-x', 'shared-target-y', 'shared-target-z', 'actor-turn-style', 'actor-turn-rate', 'actor-facing-status',
      'gizmo-label-actor-facing', 'gizmo-label-movement', 'gizmo-label-gaze-direction',
      'interactive-facing-enabled', 'interactive-facing-mode', 'interactive-turn-style', 'ik-target-mode', 'ik-world-x', 'ik-world-y', 'ik-world-z'];
    const cfg = api.getActorFacingConfig(); const ev = api.getEvaluation();
    const ind = api.getActorFacingIndicators();
    return {
      missing: ids.filter((id) => !document.getElementById(id)),
      cfg, status: document.getElementById('actor-facing-status')?.textContent || '',
      statusLine: document.getElementById('interactive-status')?.textContent || '',
      ind, yaw: ev.actor_facing.yaw_deg, desired: ev.actor_facing.desired_yaw_deg,
      indicatorYaw: ev.actor_facing.yaw_deg, dir: ev.directional, att: ev.attention,
      bodyText: document.getElementById('studio-attention-section')?.textContent || '',
      labelsHidden: { actor: document.getElementById('gizmo-label-actor-facing')?.hidden, movement: document.getElementById('gizmo-label-movement')?.hidden, gaze: document.getElementById('gizmo-label-gaze-direction')?.hidden },
    };
  });
  const actorYawExpected = 0.8 * 180 / Math.PI;
  check('CA3 follow-up: actor-facing controls expose three behaviors, independent body/gaze/shield/weapon targets, shared-target convenience, NPC/player turn styles and viewport facing/movement/gaze indicators',
    actorUi.missing.length === 0 && actorUi.cfg.enabled === true && actorUi.cfg.mode === 'target_facing' &&
    actorUi.cfg.turn_style === 'immediate' && actorUi.bodyText.includes('Independent actor facing') &&
    actorUi.bodyText.includes('Shared target convenience') && actorUi.bodyText.includes('World position') &&
    Math.abs(actorUi.yaw - actorYawExpected) < 1e-5 && Math.abs(actorUi.desired - actorYawExpected) < 1e-5 &&
    actorUi.status.includes('actor yaw') && actorUi.status.includes('gait phase') &&
    actorUi.ind.actorFacingVisible && actorUi.ind.movementVisible && actorUi.ind.gazeRayVisible &&
    actorUi.ind.labels.actorFacing && !actorUi.ind.labels.actorFacing.hidden &&
    actorUi.ind.labels.actorFacing.text.includes('Actor facing') &&
    actorUi.ind.labels.movement && !actorUi.ind.labels.movement.hidden &&
    actorUi.ind.labels.movement.text.includes('World movement') &&
    actorUi.ind.labels.gazeDirection && !actorUi.ind.labels.gazeDirection.hidden &&
    actorUi.ind.labels.gazeDirection.text.includes('Gaze ray') &&
    actorUi.ind.actorFacingDirection && Math.abs(actorUi.ind.actorFacingDirection[0] - (-Math.sin(actorUi.yaw * Math.PI / 180))) < 1e-3 &&
    Math.abs(actorUi.ind.actorFacingDirection[2] - Math.cos(actorUi.yaw * Math.PI / 180)) < 1e-3 &&
    actorUi.ind.gazeRayStart.every(Number.isFinite) && actorUi.ind.gazeRayEnd.every(Number.isFinite),
    JSON.stringify({ missing: actorUi.missing, cfg: actorUi.cfg, yaw: actorUi.yaw, expected: actorYawExpected, status: actorUi.status, ind: actorUi.ind }));

  // Shared-target convenience mirrors all four targets; unchecking restores independence.
  await page.locator('#shared-target-enabled').check();
  await page.fill('#shared-target-x', '0.42');
  await page.fill('#shared-target-y', '0.91');
  await page.fill('#shared-target-z', '1.37');
  await page.waitForTimeout(60);
  const sharedOn = await page.evaluate(() => {
    const api = window.animationStudio;
    return { af: api.getActorFacingConfig(), att: api.getAttentionConfig(), sh: api.getShieldTargetConfig(), ik: api.getIkConfig(), shared: api.getSharedTarget(),
      checkbox: document.getElementById('shared-target-enabled')?.checked };
  });
  await page.locator('#shared-target-enabled').uncheck();
  await page.fill('#actor-facing-target-x', '0.20');
  await page.fill('#attention-target-x', '0.52');
  await page.fill('#shield-target-x', '0.33');
  await page.fill('#ik-world-x', '0.61');
  await page.waitForTimeout(60);
  const sharedOff = await page.evaluate(() => {
    const api = window.animationStudio;
    return { af: api.getActorFacingConfig(), att: api.getAttentionConfig(), sh: api.getShieldTargetConfig(), ik: api.getIkConfig() };
  });
  check('CA3 follow-up: shared target convenience mirrors body/gaze/shield/weapon targets and does not lock them once disabled',
    sharedOn.checkbox === true && sharedOn.af.shared_target === true &&
    Math.abs(sharedOn.af.body_facing_target[0] - 0.42) < 1e-9 && Math.abs(sharedOn.af.body_facing_target[1] - 0.91) < 1e-9 &&
    Math.abs(sharedOn.att.target[0] - 0.42) < 1e-9 && Math.abs(sharedOn.att.target[1] - 0.91) < 1e-9 &&
    Math.abs(sharedOn.sh.world_target[0] - 0.42) < 1e-9 && sharedOn.sh.target_mode === 'world' &&
    Math.abs(sharedOn.ik.world_target[0] - 0.42) < 1e-9 && sharedOn.ik.target_mode === 'world' &&
    sharedOff.af.shared_target === false &&
    Math.abs(sharedOff.af.body_facing_target[0] - 0.20) < 1e-9 &&
    Math.abs(sharedOff.att.target[0] - 0.52) < 1e-9 &&
    Math.abs(sharedOff.sh.world_target[0] - 0.33) < 1e-9 &&
    Math.abs(sharedOff.ik.world_target[0] - 0.61) < 1e-9,
    JSON.stringify({ sharedOn: { af: sharedOn.af.body_facing_target, att: sharedOn.att.target, sh: sharedOn.sh.world_target, ik: sharedOn.ik.world_target }, off: { body: sharedOff.af.body_facing_target[0], att: sharedOff.att.target[0], sh: sharedOff.sh.world_target[0], ik: sharedOff.ik.world_target[0] } }));

  // Rust/browser parity at eight target-facing angles with independent world targets.
  const actorBase = await page.evaluate(() => {
    const api = window.animationStudio; const p = api.getPayload();
    const cfg = JSON.parse(JSON.stringify(p.config));
    cfg.events = [];
    cfg.directional = Object.assign(JSON.parse(JSON.stringify(cfg.directional)), JSON.parse(JSON.stringify(p.locomotion_templates.shielded_combat.four_cardinal)), {
      velocity: [0.8, 0], velocity_keys: [], velocity_interpolation: 'step', phase_origin_cycles: 0,
      movement_frame: 'actor_local', actor_yaw_deg: 0, idle_blend_speed_m_s: 0.2, direction_transition_ms: 100,
    });
    const attBase = { ...api.getAttentionConfig(), enabled: true, profile: 'upper_body', target: [0.28, 0.72, 1.52],
      deadzone_deg: 0, cone_half_angle_deg: 179, max_yaw_deg: 80, max_pitch_deg: 60, reaction_delay_s: 0, auto_orbit: false, smoothing_tau_s: 0 };
    const ikBase = { ...api.getIkConfig(), enabled: true, chain: 'right_arm', target_mode: 'world', world_target: [0.22, 0.28, 1.28],
      weight: 1, target_orientation_xyzw: null, max_rotation_deg: 180 };
    const shBase = { ...api.getShieldTargetConfig(), enabled: true, target_mode: 'world', world_target: [-0.25, 0.32, 1.15],
      facing_target: [0.18, 0.62, 1.30], weight: 1, max_rotation_deg: 120 };
    return { cfg, attBase, ikBase, shBase, ex: api.getParityExtras(), attLocal: [0.28, 0.72, 1.52], ikLocal: [0.22, 0.28, 1.28], shLocal: [-0.25, 0.32, 1.15], shFaceLocal: [0.18, 0.62, 1.30] };
  });
  const actorBaseCfg = actorBase.cfg, attBase = actorBase.attBase, ikBase = actorBase.ikBase, shBase = actorBase.shBase;
  const offAtt = { ...attBase, enabled: false }, offIk = { ...ikBase, enabled: false }, offSh = { ...shBase, enabled: false };
  const actorRotLocalToWorld = (yawDeg, p) => { const a = yawDeg * Math.PI / 180, c = Math.cos(a), s = Math.sin(a); return [p[0] * c + p[1] * s, -p[0] * s + p[1] * c, p[2]]; };
  const actorParityAngles = [];
  let actorParityMaxQ = 0, actorParityMaxHead = 0, actorParityMaxSock = 0, actorParityMaxPos = 0;
  const angleMetrics = [];
  for (const yaw of [0, 45, 90, 135, 180, 225, 270, 315]) {
    const a = yaw * Math.PI / 180;
    const actor = { enabled: true, mode: 'target_facing', body_facing_target: [1.25 * Math.sin(a), 1.25 * Math.cos(a), 1.0], turn_style: 'immediate', max_turn_rate_deg_s: 360, previous_yaw_deg: null, turn_dt_s: null, actor_position: [0, 0, 0], base_yaw_deg: 0, shared_target: false };
    const att = { ...attBase, target: actorRotLocalToWorld(yaw, actorBase.attLocal) };
    const ik = { ...ikBase, world_target: actorRotLocalToWorld(yaw, actorBase.ikLocal) };
    const sh = { ...shBase, world_target: actorRotLocalToWorld(yaw, actorBase.shLocal), facing_target: actorRotLocalToWorld(yaw, actorBase.shFaceLocal) };
    const p = await parityAt(0.37, actorBaseCfg, att, ik, sh, null, { duration: 4.0, looped: true }, actor);
    actorParityMaxQ = Math.max(actorParityMaxQ, p.maxQAngle); actorParityMaxHead = Math.max(actorParityMaxHead, p.maxHead);
    actorParityMaxSock = Math.max(actorParityMaxSock, p.maxSock); actorParityMaxPos = Math.max(actorParityMaxPos, p.maxPos);
    actorParityAngles.push({ yaw, q: p.maxQAngle, head: p.maxHead, sock: p.maxSock, pos: p.maxPos, actorOk: p.actorOk, attOk: p.attOk, ikOk: p.ikOk, shieldOk: p.shieldOk, equipmentOk: p.equipmentOk, dirOk: p.dirOk, actorYaw: p.jsActorFacing?.yaw_deg, desired: p.jsActorFacing?.desired_yaw_deg, ikErr: p.jsIk?.target_error_m, shErr: p.jsShield?.target_error_m, target: p.jsShield?.target_position });
  }
  // JS-side invariant check: local anatomical pose unchanged across angles, world joints/sockets rotated exactly once.
  const actorInvariant = await page.evaluate(({ cfg, attBase, ikBase, shBase, ex }) => {
    const api = window.animationStudio; const p = api.getPayload(); const jsEx = { authoredClips: ex.authored_clips, contactCorrection: ex.contact_correction, equipment: ex.equipment, equipmentOverride: ex.equipment_override, attack: ex.attack || null };
    const rot = (yaw, pt) => { const a = yaw * Math.PI / 180, c = Math.cos(a), s = Math.sin(a); return [pt[0] * c + pt[1] * s, -pt[0] * s + pt[1] * c, pt[2]]; };
    const cfgFor = (yaw) => ({ ...cfg });
    const actorFor = (yaw) => ({ enabled: true, mode: 'target_facing', body_facing_target: [1.25 * Math.sin(yaw * Math.PI / 180), 1.25 * Math.cos(yaw * Math.PI / 180), 1.0], turn_style: 'immediate', max_turn_rate_deg_s: 360, previous_yaw_deg: null, turn_dt_s: null, actor_position: [0, 0, 0], base_yaw_deg: 0, shared_target: false });
    const attFor = (yaw) => ({ ...attBase, target: rot(yaw, [0.28, 0.72, 1.52]) });
    const ikFor = (yaw) => ({ ...ikBase, world_target: rot(yaw, [0.22, 0.28, 1.28]) });
    const shFor = (yaw) => ({ ...shBase, world_target: rot(yaw, [-0.25, 0.32, 1.15]), facing_target: rot(yaw, [0.18, 0.62, 1.30]) });
    const evAt = (yaw) => api.evaluateAtForParity(0.37, cfgFor(yaw), attFor(yaw), ikFor(yaw), shFor(yaw), { ...jsEx, actorFacing: actorFor(yaw) });
    const base = evAt(0);
    const qAng = (a, b) => { let dot = 0; for (let k = 0; k < 4; k++) dot += a[k] * b[k]; return 2 * Math.acos(Math.min(1, Math.abs(dot))); };
    const out = [];
    for (const yaw of [45, 90, 135, 180, 225, 270, 315]) {
      const ev = evAt(yaw);
      let maxLocalQ = 0, maxHead = 0, maxSock = 0, maxEquip = 0;
      for (let i = 0; i < ev.composed.rotations.length; i++) maxLocalQ = Math.max(maxLocalQ, qAng(ev.composed.rotations[i], base.composed.rotations[i]));
      for (let i = 0; i < ev.joint_heads.length; i++) {
        const exp = rot(yaw, base.joint_heads[i]);
        for (let k = 0; k < 3; k++) maxHead = Math.max(maxHead, Math.abs(ev.joint_heads[i][k] - exp[k]));
      }
      for (const s of ev.sockets) { const s0 = base.sockets.find((x) => x.name === s.name); const exp = rot(yaw, s0.position); for (let k = 0; k < 3; k++) maxSock = Math.max(maxSock, Math.abs(s.position[k] - exp[k])); for (let ax = 0; ax < 3; ax++) { const ea = rot(yaw, s0.axes[ax]); for (let k = 0; k < 3; k++) maxSock = Math.max(maxSock, Math.abs(s.axes[ax][k] - ea[k])); } }
      for (const key of ['sword', 'shield']) { const a = ev.equipment[key], b = base.equipment[key]; const ep = rot(yaw, b.position); for (let k = 0; k < 3; k++) maxEquip = Math.max(maxEquip, Math.abs(a.position[k] - ep[k])); const ef = rot(yaw, b.forward); for (let k = 0; k < 3; k++) maxEquip = Math.max(maxEquip, Math.abs(a.forward[k] - ef[k])); }
      out.push({ yaw, maxLocalQ, maxHead, maxSock, maxEquip, yawDeg: ev.actor_facing.yaw_deg, ikErr: ev.ik_contact.target_error_m, shErr: ev.shield_target.target_error_m });
    }
    return out;
  }, { cfg: actorBaseCfg, attBase, ikBase, shBase, ex: actorBase.ex });
  check('CA3 follow-up: target-facing at eight world angles agrees with Rust/JS parity while local anatomical pose stays invariant and world joints/sockets/equipment/targets rotate exactly once without double rotation',
    actorParityAngles.length === 8 && actorParityAngles.every((r) => r.actorOk && r.attOk && r.ikOk && r.shieldOk && r.equipmentOk && r.dirOk && Math.abs(r.actorYaw - r.yaw) < 1e-5 && Math.abs(r.desired - r.yaw) < 1e-5 && r.ikErr < 0.02 && r.shErr < 0.02) &&
    actorParityMaxQ < 1e-6 && actorParityMaxHead < 1e-5 && actorParityMaxSock < 1e-5 && actorParityMaxPos < 1e-4 &&
    actorInvariant.every((r) => r.maxLocalQ < 2e-6 && r.maxHead < 1e-5 && r.maxSock < 1e-5 && r.maxEquip < 1e-4 && Math.abs(r.yawDeg - r.yaw) < 1e-5 && r.ikErr < 0.02 && r.shErr < 0.02),
    JSON.stringify({ parity: actorParityAngles, max: { q: actorParityMaxQ, head: actorParityMaxHead, sock: actorParityMaxSock, pos: actorParityMaxPos }, invariant: actorInvariant }));

  // Gaze-only parity: attention still solves, actor facing unchanged.
  const actorGaze = { enabled: true, mode: 'gaze_only', body_facing_target: [1, 1, 1], turn_style: 'immediate', max_turn_rate_deg_s: 360, previous_yaw_deg: null, turn_dt_s: null, actor_position: [0, 0, 0], base_yaw_deg: 0, shared_target: false };
  const gazeAtt = { ...attBase, target: [0.35, 0.55, 1.5] };
  const pGaze = await parityAt(0.37, actorBaseCfg, gazeAtt, ikBase, shBase, null, { duration: 4.0, looped: true }, actorGaze);
  check('CA3 follow-up: gaze-only mode keeps actor facing unchanged while independent attention/IK/shield still solve with Rust parity',
    pGaze.actorOk && pGaze.attOk && pGaze.ikOk && pGaze.shieldOk && pGaze.equipmentOk && pGaze.dirOk &&
    pGaze.maxQAngle < 1e-6 && pGaze.maxHead < 1e-5 && pGaze.maxSock < 1e-5 && pGaze.maxPos < 1e-4 &&
    pGaze.jsActorFacing.mode === 'gaze_only' && pGaze.jsActorFacing.target_source === 'gaze_only' &&
    Math.abs(pGaze.jsActorFacing.yaw_deg) < 1e-9 && Math.abs(pGaze.jsAtt.yaw_deg) > 1e-2,
    JSON.stringify({ actor: pGaze.jsActorFacing, att: { yaw: pGaze.jsAtt.yaw_deg, applied: pGaze.jsAtt.applied_joints }, q: pGaze.maxQAngle, head: pGaze.maxHead, actorOk: pGaze.actorOk }));

  // Travel-facing: yaw follows world movement, smooth NPC turn rate-limit, 360 wrap, coincident/lost fallback, phase preserved.
  const travelCfg = JSON.parse(JSON.stringify(actorBaseCfg));
  travelCfg.directional.velocity = [0.8, 0.0]; travelCfg.directional.velocity_keys = [];
  const travelSmooth = { enabled: true, mode: 'travel_facing', body_facing_target: null, turn_style: 'smooth', max_turn_rate_deg_s: 120, previous_yaw_deg: 0, turn_dt_s: 0.1, actor_position: [0, 0, 0], base_yaw_deg: 0, shared_target: false };
  const pTravelSmooth = await parityAt(0.25, travelCfg, offAtt, offIk, offSh, null, { duration: 4.0, looped: true }, travelSmooth);
  const travelImmediate = { ...travelSmooth, turn_style: 'immediate' };
  const pTravelImmediate = await parityAt(0.25, travelCfg, offAtt, offIk, offSh, null, { duration: 4.0, looped: true }, travelImmediate);
  const travelWrap = JSON.parse(JSON.stringify(travelCfg));
  travelWrap.directional.velocity = [0.8 * Math.sin(10 * Math.PI / 180), 0.8 * Math.cos(10 * Math.PI / 180)];
  const actorWrap = { ...travelSmooth, previous_yaw_deg: 350 };
  const pTravelWrap = await parityAt(0.25, travelWrap, offAtt, offIk, offSh, null, { duration: 4.0, looped: true }, actorWrap);
  const actorCoin = { enabled: true, mode: 'target_facing', body_facing_target: [0.0, 0.0, 1.0], turn_style: 'immediate', max_turn_rate_deg_s: 360, previous_yaw_deg: null, turn_dt_s: null, actor_position: [0, 0, 0], base_yaw_deg: 15, shared_target: false };
  const pCoin = await parityAt(0.25, actorBaseCfg, offAtt, offIk, offSh, null, { duration: 4.0, looped: true }, actorCoin);
  const actorLost = { ...actorCoin, body_facing_target: null };
  const pLost = await parityAt(0.25, actorBaseCfg, offAtt, offIk, offSh, null, { duration: 4.0, looped: true }, actorLost);
  const actorPos = { ...actorCoin, actor_position: [0.5, -0.25, 0], body_facing_target: [0.5 + 1.0 * Math.sin(90 * Math.PI / 180), -0.25 + 1.0 * Math.cos(90 * Math.PI / 180), 1.0], base_yaw_deg: 0 };
  const pActorPos = await parityAt(0.25, actorBaseCfg, offAtt, offIk, offSh, null, { duration: 4.0, looped: true }, actorPos);
  check('CA3 follow-up: travel-facing orients actor toward world movement while preserving independent gaze and gait phase, smooth NPC turning rate-limits the shortest 360° arc, and coincident/lost targets fall back with flags in Rust/browser parity',
    pTravelSmooth.actorOk && pTravelSmooth.dirOk && pTravelSmooth.maxQAngle < 1e-6 && pTravelSmooth.maxHead < 1e-5 &&
    Math.abs(pTravelSmooth.jsActorFacing.yaw_deg - 12.0) < 1e-6 && Math.abs(pTravelSmooth.jsActorFacing.desired_yaw_deg - 90.0) < 1e-6 &&
    Math.abs(pTravelSmooth.jsActorFacing.yaw_delta_deg - 78.0) < 1e-6 && pTravelSmooth.jsActorFacing.movement_frame === 'world' &&
    pTravelSmooth.jsActorFacing.movement_active === true &&
    Math.abs(pTravelSmooth.jsDirectional.phase_cycles - pTravelImmediate.jsDirectional.phase_cycles) < 1e-12 &&
    Math.abs(pTravelImmediate.jsActorFacing.yaw_deg - 90.0) < 1e-6 &&
    Math.abs(pTravelSmooth.jsDirectional.direction_deg - 78.0) < 1e-5 && Math.abs(pTravelImmediate.jsDirectional.direction_deg) < 1e-6 &&
    Math.abs(pTravelWrap.jsActorFacing.yaw_deg - 2.0) < 1e-6 && Math.abs(pTravelWrap.jsActorFacing.desired_yaw_deg - 10.0) < 1e-5 &&
    pTravelWrap.actorOk && pTravelWrap.dirOk && pTravelWrap.maxHead < 1e-5 &&
    pCoin.actorOk && pCoin.jsActorFacing.coincident_target === true && pCoin.jsActorFacing.target_source === 'coincident_target' && Math.abs(pCoin.jsActorFacing.yaw_deg - 15.0) < 1e-9 &&
    pLost.actorOk && pLost.jsActorFacing.target_lost === true && pLost.jsActorFacing.target_source === 'target_lost' && Math.abs(pLost.jsActorFacing.yaw_deg - 15.0) < 1e-9 &&
    pActorPos.actorOk && Math.abs(pActorPos.jsActorFacing.yaw_deg - 90.0) < 1e-5 && pActorPos.maxHead < 1e-5,
    JSON.stringify({ flags: { sA: pTravelSmooth.actorOk, sD: pTravelSmooth.dirOk, sQ: pTravelSmooth.maxQAngle, sH: pTravelSmooth.maxHead, iY: Math.abs(pTravelImmediate.jsDirectional.direction_deg), sDir: pTravelSmooth.jsDirectional.direction_deg, pE: Math.abs(pTravelSmooth.jsDirectional.phase_cycles - pTravelImmediate.jsDirectional.phase_cycles), wA: pTravelWrap.actorOk, wD: pTravelWrap.dirOk, wQ: pTravelWrap.maxQAngle, wH: pTravelWrap.maxHead, cA: pCoin.actorOk, lA: pLost.actorOk, pA: pActorPos.actorOk, pH: pActorPos.maxHead, sFrame: pTravelSmooth.jsActorFacing.movement_frame, sAct: pTravelSmooth.jsActorFacing.movement_active }, smooth: { yaw: pTravelSmooth.jsActorFacing.yaw_deg, desired: pTravelSmooth.jsActorFacing.desired_yaw_deg, delta: pTravelSmooth.jsActorFacing.yaw_delta_deg, phase: pTravelSmooth.jsDirectional.phase_cycles, localDir: pTravelSmooth.jsDirectional.direction_deg }, immediate: { yaw: pTravelImmediate.jsActorFacing.yaw_deg, localDir: pTravelImmediate.jsDirectional.direction_deg, phase: pTravelImmediate.jsDirectional.phase_cycles }, wrap: { yaw: pTravelWrap.jsActorFacing.yaw_deg, desired: pTravelWrap.jsActorFacing.desired_yaw_deg, phase: pTravelWrap.jsDirectional.phase_cycles }, coin: pCoin.jsActorFacing, lost: pLost.jsActorFacing, pos: pActorPos.jsActorFacing }));

  // Real UI interactive preview defaults to target-facing; off-center target => actor faces it;
  // upper-body attack while strafing around off-center target keeps lower-body locomotion,
  // hits the world target mannequin, matches Rust parity, and both local/remote sweeps hit.
  await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    api.exitAttackPreview();
    api.setPlaying(false);
    await api.resetAttackExample();
    api.setAttention({ ...api.getAttentionConfig(), enabled: true, target: [0.35, 0.55, 1.55], auto_orbit: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setActorFacing({ enabled: true, mode: 'target_facing', body_facing_target: [0, 1.25, 1], turn_style: 'immediate', max_turn_rate_deg_s: 360, previous_yaw_deg: null, turn_dt_s: null, actor_position: [0, 0, 0], base_yaw_deg: 0, shared_target: false });
    api.setInteractiveTargetField('position_x', 0); api.setInteractiveTargetField('position_y', 1.25);
    api.setInteractiveTargetField('yaw_deg', 180); api.setInteractiveTargetField('velocity_x', 0); api.setInteractiveTargetField('crouch', 0);
    api.setTimelineTime(0);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  });
  await page.click('#interactive-toggle-btn');
  await page.waitForFunction(() => window.animationStudio.getInteractiveState().active, null, { timeout: 5000 });
  await page.waitForTimeout(100);
  const interactiveDefault = await page.evaluate(() => {
    const api = window.animationStudio; const e = api.getEvaluation(); const cfg = api.getActorFacingConfig();
    return { active: api.getInteractiveState().active, cfg, yaw: e.actor_facing.yaw_deg, mode: e.actor_facing.mode,
      facingModeUi: document.getElementById('interactive-facing-mode')?.value,
      facingEnabledUi: document.getElementById('interactive-facing-enabled')?.checked,
      bodyTarget: cfg.body_facing_target, target: api.getInteractiveState().target,
      ind: api.getActorFacingIndicators() };
  });
  await page.locator('#interactive-target-x').fill('0.5283');
  await page.locator('#interactive-target-y').fill('1.1332');
  await page.waitForTimeout(120);
  await page.selectOption('#interactive-policy', 'upper_body_with_locomotion');
  await page.evaluate(() => { const api = window.animationStudio; api.setPlaying(false); api.setTimelineTime(0); document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur(); });
  await page.keyboard.down('d');
  await page.waitForTimeout(140);
  const offcenterStrafe = await page.evaluate(() => {
    const api = window.animationStudio; const e = api.getEvaluation(); const st = api.getInteractiveState();
    return { cfg: api.getActorFacingConfig(), yaw: e.actor_facing.yaw_deg, desired: e.actor_facing.desired_yaw_deg,
      vel: e.directional?.velocity, worldVel: e.directional?.world_velocity, localDir: e.directional?.direction_deg,
      worldDir: e.directional?.world_direction_deg, phase: e.directional?.phase_cycles, target: st.target,
      keys: st.keys, status: document.getElementById('interactive-status')?.textContent || '', ind: api.getActorFacingIndicators() };
  });
  const atkTriggerOff = await page.evaluate(() => window.animationStudio.triggerInteractiveAttack());
  await page.evaluate(() => window.animationStudio.setTimelineTime(0.4));
  await page.waitForTimeout(100);
  const offcenterAttackMove = await page.evaluate(() => {
    const api = window.animationStudio; const e = api.getEvaluation(); const st = api.getInteractiveState();
    const j = api.getPayload().joints; const cfg = api.getConfig(); const baseCfg = JSON.parse(JSON.stringify(cfg));
    baseCfg.events = (baseCfg.events || []).filter((ev) => !String(ev.id).startsWith('interactive_attack_'));
    const att = api.getAttentionConfig(), ik = api.getIkConfig(), sh = api.getShieldTargetConfig(), ex = api.getParityExtras();
    const base = api.evaluateAtForParity(e.timeline_time, baseCfg, att, ik, sh, { authoredClips: ex.authored_clips, contactCorrection: ex.contact_correction, equipment: ex.equipment, equipmentOverride: ex.equipment_override, attack: ex.attack || null, actorFacing: api.getActorFacingConfig() });
    const lowerNames = ['las_motion_root', 'mixamorig:Hips', 'mixamorig:LeftUpLeg', 'mixamorig:RightUpLeg', 'mixamorig:LeftLeg', 'mixamorig:RightLeg', 'mixamorig:LeftFoot', 'mixamorig:RightFoot', 'mixamorig:LeftToeBase', 'mixamorig:RightToeBase'];
    const qAng = (a, b) => { let dot = 0; for (let k = 0; k < 4; k++) dot += a[k] * b[k]; return 2 * Math.acos(Math.min(1, Math.abs(dot))); };
    let lowerQ = 0, lowerH = 0;
    for (const name of lowerNames) { const idx = j.indexOf(name); lowerQ = Math.max(lowerQ, qAng(e.composed.rotations[idx], base.composed.rotations[idx])); for (let k = 0; k < 3; k++) lowerH = Math.max(lowerH, Math.abs(e.joint_heads[idx][k] - base.joint_heads[idx][k])); }
    return { yaw: e.actor_facing.yaw_deg, attack: st.attack, evalAttack: st.evaluationAttack, dir: e.directional, lowerQ, lowerH,
      lowerClaims: lowerNames.map((n) => e.claims[j.indexOf(n)]?.layer_id || null), layers: e.active_layers.map((l) => l.id), phase: e.directional?.phase_cycles,
      active: st.attack?.active };
  });
  await page.keyboard.up('d');
  // Freeze at contact and check live contact + base-vs-attack lower-body + Rust/browser parity + sweeps.
  const offcenterContact = await page.evaluate(() => {
    const api = window.animationStudio; const st = api.getInteractiveState();
    const start = st.attack?.startTime ?? 0;
    api.setTimelineTime(start + 0.403);
    const st2 = api.getInteractiveState(); const e = api.getEvaluation();
    return { live: st2.liveContact, evalAttack: st2.evaluationAttack, yaw: e.actor_facing.yaw_deg, phase: e.directional?.phase_cycles,
      layers: e.active_layers.map((l) => l.id), target: api.getInteractiveState().target };
  });
  const offcenterCfg = await page.evaluate(() => window.animationStudio.getConfig());
  const offcenterAtt = await page.evaluate(() => window.animationStudio.getAttentionConfig());
  const offcenterIk = await page.evaluate(() => window.animationStudio.getIkConfig());
  const offcenterSh = await page.evaluate(() => window.animationStudio.getShieldTargetConfig());
  const offcenterActor = await page.evaluate(() => { const a = window.animationStudio.getActorFacingConfig(); return { ...a, previous_yaw_deg: null, turn_dt_s: null }; });
  const offcenterT = await page.evaluate(() => window.animationStudio.getTimeline().time);
  const pOffcenter = await parityAt(offcenterT, offcenterCfg, offcenterAtt, offcenterIk, offcenterSh, null, { duration: 600.0, looped: true }, offcenterActor);
  const offcenterSweeps = await page.evaluate(async () => {
    const api = window.animationStudio;
    const local = api.runCollisionSweepLocal({ canceled: false, alreadyHitKeys: [] });
    const remote = await api.runCollisionSweep({ canceled: false, alreadyHitKeys: [], compareReference: false });
    return { local: local ? { contacts: local.contacts?.map((c) => [c.shape_id, c.target_shape_id, c.outcome, c.attack_time_s, c.position]), status: local.result_status } : null,
      remote: remote ? { contacts: remote.contacts?.map((c) => [c.shape_id, c.target_shape_id, c.outcome, c.attack_time_s, c.position]), status: remote.result_status, transport: remote.solver_transport } : null };
  });
  check('CA3 follow-up: interactive preview defaults to target-facing, follows an off-center target mannequin, keeps WASD actor-relative, and preserves upper-body attack over target-relative strafing with world-correct rotated collision hit and Rust parity',
    interactiveDefault.active && interactiveDefault.cfg.enabled === true && interactiveDefault.cfg.mode === 'target_facing' &&
    interactiveDefault.facingEnabledUi === true && interactiveDefault.facingModeUi === 'target_facing' &&
    Math.abs(interactiveDefault.yaw) < 1e-6 && Math.abs(interactiveDefault.bodyTarget[0] - 0) < 1e-9 && Math.abs(interactiveDefault.bodyTarget[1] - 1.25) < 1e-9 &&
    Math.abs(offcenterStrafe.yaw - 24.99502285338477) < 1e-3 && Math.abs(offcenterStrafe.desired - 24.99502285338477) < 1e-3 &&
    Math.abs(offcenterStrafe.cfg.body_facing_target[0] - 0.5283) < 1e-9 && Math.abs(offcenterStrafe.cfg.body_facing_target[1] - 1.1332) < 1e-9 &&
    Math.hypot(...offcenterStrafe.vel) > 0.5 && offcenterStrafe.vel[1] < 1e-6 && offcenterStrafe.localDir > 89.999 && offcenterStrafe.localDir < 90.001 &&
    Math.abs(offcenterStrafe.worldDir - (90 + offcenterStrafe.yaw)) < 1e-4 &&
    Math.abs(offcenterStrafe.worldVel[0] - 0.8 * Math.cos(offcenterStrafe.yaw * Math.PI / 180)) < 1e-4 &&
    Math.abs(offcenterStrafe.worldVel[1] + 0.8 * Math.sin(offcenterStrafe.yaw * Math.PI / 180)) < 1e-4 &&
    offcenterStrafe.ind.actorFacingVisible && offcenterStrafe.ind.movementVisible &&
    atkTriggerOff.started === true && atkTriggerOff.policy === 'upper_body_with_locomotion' &&
    offcenterAttackMove.active && offcenterAttackMove.attack.policy === 'upper_body_with_locomotion' &&
    offcenterAttackMove.evalAttack?.collision_eligible === true &&
    offcenterAttackMove.lowerQ < 1e-5 && offcenterAttackMove.lowerH < 1e-4 &&
    offcenterAttackMove.lowerClaims.every((c) => !c || !String(c).startsWith('interactive_attack_')) &&
    offcenterAttackMove.layers.some((id) => id.startsWith('interactive_attack_')) &&
    Math.abs(offcenterAttackMove.yaw - offcenterStrafe.yaw) < 1e-5 &&
    offcenterContact.live?.outcome === 'hit' && offcenterContact.live?.shape_id === 'sword_blade_capsule' && offcenterContact.live?.target_shape_id === 'target_torso_box' &&
    Math.abs(offcenterContact.yaw - offcenterStrafe.yaw) < 1e-5 &&
    pOffcenter.maxQAngle < 1e-6 && pOffcenter.maxHead < 1e-5 && pOffcenter.maxSock < 1e-5 && pOffcenter.maxPos < 1e-4 &&
    pOffcenter.actorOk && pOffcenter.dirOk && pOffcenter.attOk && pOffcenter.ikOk && pOffcenter.shieldOk && pOffcenter.equipmentOk && pOffcenter.attackOk && pOffcenter.contactOk && pOffcenter.authoredOk &&
    offcenterSweeps.local && offcenterSweeps.local.contacts?.length >= 1 &&
    offcenterSweeps.local.contacts?.some((c) => c[0] === 'sword_blade_capsule' && c[1] === 'target_torso_box' && c[2] === 'hit') &&
    offcenterSweeps.remote && offcenterSweeps.remote.transport === 'rust_async_endpoint' &&
    offcenterSweeps.remote.contacts?.some((c) => c[0] === 'sword_blade_capsule' && c[1] === 'target_torso_box' && c[2] === 'hit'),
    JSON.stringify({ flags: { idef: interactiveDefault.active && interactiveDefault.cfg.enabled === true && interactiveDefault.cfg.mode === 'target_facing' && interactiveDefault.facingEnabledUi === true && interactiveDefault.facingModeUi === 'target_facing' && Math.abs(interactiveDefault.yaw) < 1e-6 && Math.abs(interactiveDefault.bodyTarget[0]) < 1e-9 && Math.abs(interactiveDefault.bodyTarget[1]-1.25) < 1e-9, yawMatch: Math.abs(offcenterStrafe.yaw - 24.99502285338477) < 1e-3, desMatch: Math.abs(offcenterStrafe.desired - 24.99502285338477) < 1e-3, bt: Math.abs(offcenterStrafe.cfg.body_facing_target[0]-0.5283)<1e-9 && Math.abs(offcenterStrafe.cfg.body_facing_target[1]-1.1332)<1e-9, vel: Math.hypot(...offcenterStrafe.vel)>0.5 && offcenterStrafe.vel[1]<1e-6 && offcenterStrafe.localDir>89.999 && offcenterStrafe.localDir<90.001, wdir: Math.abs(offcenterStrafe.worldDir-(90+offcenterStrafe.yaw))<1e-4, wvx: Math.abs(offcenterStrafe.worldVel[0]-0.8*Math.cos(offcenterStrafe.yaw*Math.PI/180))<1e-4, wvy: Math.abs(offcenterStrafe.worldVel[1]+0.8*Math.sin(offcenterStrafe.yaw*Math.PI/180))<1e-4, ind: offcenterStrafe.ind.actorFacingVisible && offcenterStrafe.ind.movementVisible, atk: atkTriggerOff.started===true && atkTriggerOff.policy==='upper_body_with_locomotion', mv: offcenterAttackMove.active && offcenterAttackMove.attack.policy==='upper_body_with_locomotion' && offcenterAttackMove.evalAttack?.collision_eligible===true && offcenterAttackMove.lowerQ<1e-5 && offcenterAttackMove.lowerH<1e-4 && offcenterAttackMove.lowerClaims.every((c)=>!c||!String(c).startsWith('interactive_attack_')) && offcenterAttackMove.layers.some((id)=>id.startsWith('interactive_attack_')) && Math.abs(offcenterAttackMove.yaw-offcenterStrafe.yaw)<1e-5, contact: offcenterContact.live?.outcome==='hit' && offcenterContact.live?.shape_id==='sword_blade_capsule' && offcenterContact.live?.target_shape_id==='target_torso_box' && Math.abs(offcenterContact.yaw-offcenterStrafe.yaw)<1e-5, par: pOffcenter.maxQAngle<1e-6 && pOffcenter.maxHead<1e-5 && pOffcenter.maxSock<1e-5 && pOffcenter.maxPos<1e-4, parOk: pOffcenter.actorOk && pOffcenter.dirOk && pOffcenter.attOk && pOffcenter.ikOk && pOffcenter.shieldOk && pOffcenter.equipmentOk && pOffcenter.attackOk && pOffcenter.contactOk && pOffcenter.authoredOk, sweep: offcenterSweeps.local && offcenterSweeps.local.contacts?.length>=1 && offcenterSweeps.local.contacts?.some((c)=>c[0]==='sword_blade_capsule'&&c[1]==='target_torso_box'&&c[2]==='hit') && offcenterSweeps.remote && offcenterSweeps.remote.transport==='rust_async_endpoint' && offcenterSweeps.remote.contacts?.some((c)=>c[0]==='sword_blade_capsule'&&c[1]==='target_torso_box'&&c[2]==='hit') }, interactiveDefault: { active: interactiveDefault.active, cfg: interactiveDefault.cfg, yaw: interactiveDefault.yaw, bodyTarget: interactiveDefault.bodyTarget, facingEnabledUi: interactiveDefault.facingEnabledUi, facingModeUi: interactiveDefault.facingModeUi }, offcenterStrafe: { yaw: offcenterStrafe.yaw, desired: offcenterStrafe.desired, cfgTarget: offcenterStrafe.cfg.body_facing_target, vel: offcenterStrafe.vel, wvel: offcenterStrafe.worldVel, localDir: offcenterStrafe.localDir, worldDir: offcenterStrafe.worldDir, phase: offcenterStrafe.phase, ind: offcenterStrafe.ind }, attack: { active: offcenterAttackMove.active, policy: offcenterAttackMove.attack.policy, eval: offcenterAttackMove.evalAttack, yaw: offcenterAttackMove.yaw, lowerQ: offcenterAttackMove.lowerQ, lowerH: offcenterAttackMove.lowerH, lowerClaims: offcenterAttackMove.lowerClaims, layers: offcenterAttackMove.layers }, atkTriggerOff, contact: offcenterContact.live, parity: { q: pOffcenter.maxQAngle, head: pOffcenter.maxHead, sock: pOffcenter.maxSock, actorOk: pOffcenter.actorOk, dirOk: pOffcenter.dirOk, attOk: pOffcenter.attOk, ikOk: pOffcenter.ikOk, shieldOk: pOffcenter.shieldOk, equipmentOk: pOffcenter.equipmentOk, attackOk: pOffcenter.attackOk, contactOk: pOffcenter.contactOk, authoredOk: pOffcenter.authoredOk }, sweeps: offcenterSweeps }));

  // Smooth NPC turning in interactive travel-facing: gradual yaw, shortest-arc wrap, continuous gait phase.
  await page.evaluate(() => {
    const api = window.animationStudio;
    api.cancelInteractiveAttack('actor_facing_smooth_test');
    api.setInteractiveTargetField('position_x', 0); api.setInteractiveTargetField('position_y', 1.25);
    api.setActorFacing({ enabled: true, mode: 'travel_facing', body_facing_target: null, turn_style: 'smooth', max_turn_rate_deg_s: 120, previous_yaw_deg: null, turn_dt_s: null, actor_position: [0, 0, 0], base_yaw_deg: 0, shared_target: false });
    api.setAttention({ ...api.getAttentionConfig(), enabled: true, target: [0.25, 0.85, 1.55] });
    api.setTimelineTime(0); api.setPlaying(true);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  });
  await page.keyboard.down('d');
  const smoothTravelSamples = [];
  for (let i = 0; i < 8; i++) {
    await page.waitForTimeout(75);
    smoothTravelSamples.push(await page.evaluate(() => {
      const api = window.animationStudio; const e = api.getEvaluation(); const st = api.getInteractiveState();
      return { t: e.timeline_time, yaw: e.actor_facing.yaw_deg, desired: e.actor_facing.desired_yaw_deg, delta: e.actor_facing.yaw_delta_deg,
        phase: e.directional?.phase_cycles, dist: e.directional?.distance_m, localDir: e.directional?.direction_deg,
        worldDir: e.directional?.world_direction_deg, wvel: e.directional?.world_velocity, turnStyle: e.actor_facing.turn_style,
        mode: e.actor_facing.mode, movementFrame: e.directional?.movement_frame, attYaw: e.attention?.yaw_deg };
    }));
  }
  await page.keyboard.up('d');
  await page.evaluate(() => window.animationStudio.setPlaying(false));
  const smoothTravelOk = smoothTravelSamples.length === 8 &&
    smoothTravelSamples.every((s) => s.turnStyle === 'smooth' && s.mode === 'travel_facing' && Math.abs(s.desired - 90) < 1e-5) &&
    smoothTravelSamples[0].yaw > 0 && smoothTravelSamples[0].yaw < 90 &&
    smoothTravelSamples.some((s) => s.yaw > smoothTravelSamples[0].yaw + 10) &&
    smoothTravelSamples.every((s, i) => i === 0 || s.yaw >= smoothTravelSamples[i - 1].yaw - 1e-6) &&
    smoothTravelSamples.every((s, i) => i === 0 || s.yaw - smoothTravelSamples[i - 1].yaw <= 120 * ((s.t - smoothTravelSamples[i - 1].t) + 0.08) + 2) &&
    smoothTravelSamples.every((s) => Math.abs(s.worldDir - 90) < 1e-4 && s.movementFrame === 'world') &&
    smoothTravelSamples.every((s, i) => i === 0 || s.dist >= smoothTravelSamples[i - 1].dist - 1e-9) &&
    smoothTravelSamples.every((s) => s.phase != null && Number.isFinite(s.phase)) &&
    Math.abs(smoothTravelSamples[smoothTravelSamples.length - 1].localDir) < Math.abs(smoothTravelSamples[0].localDir) + 1e-6;
  check('CA3 follow-up: smooth NPC travel-facing turns gradually toward world movement without resetting gait phase while the body follows travel and gaze remains independent',
    smoothTravelOk,
    JSON.stringify({ samples: smoothTravelSamples }));

  // Visual evidence: target-facing angles with action indicators + interactive off-center strafe attack contact.
  const actorShots = [];
  const actorCapture = async (filename) => {
    const outPath = path.join(REVIEW, filename);
    await page.locator('#studio-viewport').screenshot({ path: outPath });
    await page.waitForTimeout(60);
    actorShots.push({ filename, path: outPath });
    return outPath;
  };
  await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    api.exitAttackPreview();
    await api.resetAttackExample();
    api.setCollisionAuto(false);
    api.setEventMuted('gesture', true); api.setEventMuted('shield_guard', true);
    api.setEquipment({ show_shield: true, show_sword: true });
    api.setAttention({ ...api.getAttentionConfig(), enabled: true, target: [0.35, 0.8, 1.55], auto_orbit: false, reaction_delay_s: 0, smoothing_tau_s: 0 });
    api.setIkContact({ ...api.getIkConfig(), enabled: true, target_mode: 'world', world_target: [0.22, 0.28, 1.28], target_orientation_xyzw: null });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: true, target_mode: 'world', world_target: [-0.25, 0.32, 1.15], facing_target: [0.18, 0.62, 1.30] });
    api.setLocomotionFamily('shielded_combat', 'four_cardinal');
    api.setMovementDirection(90); api.setMovementSpeed(0.8);
    api.setPlaying(false); api.setTimelineTime(0.25);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  });
  await page.click('[data-studio-view="threeq"]');
  for (const yaw of [0, 45, 90, 180, 270]) {
    const a = yaw * Math.PI / 180;
    await page.evaluate(({ yaw, a }) => {
      const api = window.animationStudio;
      api.setActorFacing({ enabled: true, mode: 'target_facing', body_facing_target: [1.25 * Math.sin(a), 1.25 * Math.cos(a), 1.0], turn_style: 'immediate', max_turn_rate_deg_s: 360, previous_yaw_deg: null, turn_dt_s: null, actor_position: [0, 0, 0], base_yaw_deg: 0, shared_target: false });
      const gaze = [1.15 * Math.sin(a + 25 * Math.PI / 180), 1.15 * Math.cos(a + 25 * Math.PI / 180), 1.55];
      api.setAttention({ ...api.getAttentionConfig(), enabled: true, target: gaze });
      api.setIkContact({ ...api.getIkConfig(), enabled: true, target_mode: 'world', world_target: [0.22 * Math.cos(a) + 0.28 * Math.sin(a), -0.22 * Math.sin(a) + 0.28 * Math.cos(a), 1.28] });
      api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: true, target_mode: 'world', world_target: [-0.25 * Math.cos(a) + 0.32 * Math.sin(a), 0.25 * Math.sin(a) + 0.32 * Math.cos(a), 1.15], facing_target: [0.18 * Math.cos(a) + 0.62 * Math.sin(a), -0.18 * Math.sin(a) + 0.62 * Math.cos(a), 1.30] });
      api.setTimelineTime(0.25);
    }, { yaw, a });
    await page.waitForTimeout(200);
    actorShots.push({ yaw, path: await actorCapture(`ca3f_actor_facing_${String(yaw).padStart(3, '0')}.png`) });
  }
  // Interactive off-center strafing attack contact screenshot.
  await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    api.exitAttackPreview();
    await api.resetAttackExample();
    api.setAttention({ ...api.getAttentionConfig(), enabled: true, target: [0.9, 0.9, 1.55], auto_orbit: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setInteractiveTargetField('position_x', 0.5283); api.setInteractiveTargetField('position_y', 1.1332);
    api.setInteractiveTargetField('yaw_deg', 180); api.setInteractiveTargetField('velocity_x', 0); api.setInteractiveTargetField('crouch', 0);
    api.enterInteractivePreview();
    api.setPlaying(false);
    api.setTimelineTime(0);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  });
  await page.waitForTimeout(100);
  const attackShotPrep = await page.evaluate(() => {
    const api = window.animationStudio;
    api.setPlaying(false); api.setTimelineTime(0);
    document.body.focus(); if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
    return { yaw: api.getEvaluation().actor_facing.yaw_deg };
  });
  await page.keyboard.down('d');
  await page.waitForTimeout(120);
  await page.keyboard.press('Space');
  await page.waitForTimeout(80);
  await page.keyboard.up('d');
  await page.evaluate(() => { const api = window.animationStudio; const st = api.getInteractiveState(); const start = st.attack?.startTime ?? 0; api.setTimelineTime(start + 0.403); });
  await page.waitForTimeout(200);
  const attackShotFile = path.join(REVIEW, 'animation_studio_ca3_followup_actor_facing_strafe_attack.png');
  await page.locator('#studio-viewport').screenshot({ path: attackShotFile });
  fs.copyFileSync(attackShotFile, path.join(PREVIEW, 'animation_studio_ca3_followup_actor_facing_strafe_attack.png'));
  actorShots.push({ path: attackShotFile });
  // Compose review sheet for angles.
  const actorSheet = await browser.newPage({ viewport: { width: 1560, height: 900 } });
  const actorB64 = (file) => fs.readFileSync(file).toString('base64');
  const cards = actorShots.filter((x) => x.yaw != null).map((x) => `<figure><img src="data:image/png;base64,${actorB64(x.path)}"><figcaption>${x.yaw}° target-facing</figcaption></figure>`).join('');
  await actorSheet.setContent(`<!doctype html><html><head><meta charset="utf-8"><style>
    body{margin:0;background:#14181e;color:#e8e3d8;font-family:system-ui,sans-serif;padding:18px 20px 22px}
    h1{font-size:19px;margin:0 0 4px;color:#f2eadb}p.sub{margin:0 0 14px;color:#9db0c2;font-size:12px}
    .row{display:grid;grid-template-columns:repeat(5,1fr);gap:10px}
    figure{margin:0;background:#1e252d;border:1px solid #33414d;border-radius:5px;overflow:hidden}
    figure img{display:block;width:100%;height:auto}
    figcaption{padding:5px 7px;font-size:11px;color:#c9d5df;text-align:center}
  </style></head><body><h1>Independent actor facing — target-facing at five world angles</h1><p class="sub">Blue arrow = actor facing (+Y actor forward); green arrow = world movement direction (actor-local right strafe); orange ray = independent gaze from head to world target. Off-center target/mannequin remains world-space.</p><div class="row">${cards}</div></body></html>`, { waitUntil: 'load' });
  const actorSheetPath = path.join(REVIEW, 'animation_studio_ca3_followup_actor_facing_angles.png');
  await actorSheet.screenshot({ path: actorSheetPath, fullPage: true });
  fs.copyFileSync(actorSheetPath, path.join(PREVIEW, 'animation_studio_ca3_followup_actor_facing_angles.png'));
  await actorSheet.close();
  for (const card of actorShots.filter((x) => x.yaw != null)) fs.copyFileSync(card.path, path.join(PREVIEW, path.basename(card.path)));

  // Restore defaults after actor-facing checks.
  await page.evaluate(async () => {
    const api = window.animationStudio;
    if (api.getInteractiveState().active) api.exitInteractivePreview();
    api.exitAttackPreview();
    await api.resetAttackExample();
    api.setPlaying(false);
    api.setActorFacing({ enabled: true, mode: 'target_facing', body_facing_target: [0, 1.0, 1.0], turn_style: 'immediate', max_turn_rate_deg_s: 360, previous_yaw_deg: null, turn_dt_s: null, actor_position: [0, 0, 0], base_yaw_deg: 0, shared_target: false });
    api.setAttention({ ...api.getAttentionConfig(), enabled: false });
    api.setIkContact({ ...api.getIkConfig(), enabled: false });
    api.setShieldTarget({ ...api.getShieldTargetConfig(), enabled: false });
    api.setEventMuted('gesture', false); api.setEventMuted('shield_guard', false);
    api.setLocomotionFamily('civilian', 'eight_directional');
    api.setTimelineTime(0);
  });
  results.metrics.ca3_followup_actor_facing = {
    ui: { cfg: actorUi.cfg, yaw: actorUi.yaw, expected_yaw: actorYawExpected, indicators: { actor: actorUi.ind.actorFacingVisible, movement: actorUi.ind.movementVisible, gaze: actorUi.ind.gazeRayVisible } },
    shared_target: { on: { body: sharedOn.af.body_facing_target, gaze: sharedOn.att.target, shield: sharedOn.sh.world_target, weapon: sharedOn.ik.world_target }, off_x: { body: sharedOff.af.body_facing_target[0], gaze: sharedOff.att.target[0], shield: sharedOff.sh.world_target[0], weapon: sharedOff.ik.world_target[0] } },
    parity_angles: actorParityAngles, max_parity: { q: actorParityMaxQ, head: actorParityMaxHead, sock: actorParityMaxSock, pos: actorParityMaxPos },
    invariant: actorInvariant,
    gaze_only: { actor: pGaze.jsActorFacing, attention_yaw: pGaze.jsAtt.yaw_deg, attOk: pGaze.attOk, actorOk: pGaze.actorOk },
    travel: { smooth: { yaw: pTravelSmooth.jsActorFacing.yaw_deg, desired: pTravelSmooth.jsActorFacing.desired_yaw_deg, delta: pTravelSmooth.jsActorFacing.yaw_delta_deg, phase: pTravelSmooth.jsDirectional.phase_cycles, local_dir: pTravelSmooth.jsDirectional.direction_deg }, immediate: { yaw: pTravelImmediate.jsActorFacing.yaw_deg, phase: pTravelImmediate.jsDirectional.phase_cycles }, wrap: { yaw: pTravelWrap.jsActorFacing.yaw_deg, desired: pTravelWrap.jsActorFacing.desired_yaw_deg }, coincident: pCoin.jsActorFacing, lost: pLost.jsActorFacing, offset_origin: pActorPos.jsActorFacing },
    interactive_default: { cfg: interactiveDefault.cfg, yaw: interactiveDefault.yaw, facing_mode_ui: interactiveDefault.facingModeUi, body_target: interactiveDefault.bodyTarget },
    interactive_offcenter_attack: { strafe: { yaw: offcenterStrafe.yaw, local_dir: offcenterStrafe.localDir, world_dir: offcenterStrafe.worldDir, world_velocity: offcenterStrafe.worldVel, phase: offcenterStrafe.phase }, move: { active: offcenterAttackMove.active, lowerQ: offcenterAttackMove.lowerQ, lowerH: offcenterAttackMove.lowerH, lowerClaims: offcenterAttackMove.lowerClaims, layers: offcenterAttackMove.layers }, contact: offcenterContact.live, parity: { q: pOffcenter.maxQAngle, head: pOffcenter.maxHead, sock: pOffcenter.maxSock, pos: pOffcenter.maxPos, actorOk: pOffcenter.actorOk, dirOk: pOffcenter.dirOk, attOk: pOffcenter.attOk, ikOk: pOffcenter.ikOk, shieldOk: pOffcenter.shieldOk, equipmentOk: pOffcenter.equipmentOk, attackOk: pOffcenter.attackOk, contactOk: pOffcenter.contactOk, authoredOk: pOffcenter.authoredOk }, sweeps: offcenterSweeps },
    smooth_travel_samples: smoothTravelSamples,
    artifacts: ['animation_studio_ca3_followup_actor_facing_angles.png', 'animation_studio_ca3_followup_actor_facing_strafe_attack.png', ...actorShots.filter((x) => x.yaw != null).map((x) => path.basename(x.path))],
  };

  // Lifecycle: pagehide disposes WebGL resources, clears the scene and cancels pending frames.
  const lifePage = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  await lifePage.goto(BASE + '/animation-studio', { waitUntil: 'load' });
  await lifePage.waitForFunction(() => window.animationStudio && window.animationStudio.isReady(), null, { timeout: 30000 });
  await lifePage.waitForTimeout(150);
  const beforeDispose = await lifePage.evaluate(() => ({ diag: window.animationStudio.getRenderDiagnostics(), perf: window.animationStudio.getPerfCounters() }));
  await lifePage.evaluate(() => {
    window.dispatchEvent(new PageTransitionEvent('pagehide', { persisted: false }));
    window.animationStudio.resetPerfCounters();
  });
  await lifePage.waitForTimeout(180);
  const afterDispose = await lifePage.evaluate(() => ({ diag: window.animationStudio.getRenderDiagnostics(), perf: window.animationStudio.getPerfCounters() }));
  await lifePage.close();
  check('Lifecycle: pagehide disposes WebGL resources, clears scene and cancels pending animation frames',
    beforeDispose.diag.disposed === false && beforeDispose.diag.geometries > 0 && beforeDispose.diag.sceneChildren > 0 &&
    afterDispose.diag.disposed === true && afterDispose.diag.disposeReason === 'pagehide' && afterDispose.diag.contextLost === true &&
    afterDispose.diag.sceneChildren === 0 && afterDispose.diag.geometries === 0 && afterDispose.diag.rafPending === false &&
    afterDispose.diag.canvasClient[0] === 0 && afterDispose.perf.rafTicks === 0 && afterDispose.perf.renders === 0,
    JSON.stringify({ before: beforeDispose, after: afterDispose }));

  // Final profile + errors.
  const finalProfile = await page.evaluate(() => window.animationStudio.getProfileStats());
  results.metrics.profile = finalProfile;
  check('separate stage profiling remains available after interactions',
    ['clip_sampling', 'pose_composition', 'constraints', 'contact_correction', 'equipment', 'fk', 'skinning', 'socket_updates', 'total'].every((k) => finalProfile.stats[k] && finalProfile.stats[k].p50 >= 0),
    JSON.stringify(finalProfile.stats));
  const gestureLite = { time: gesture.time, loco: gesture.loco, active: gesture.active, rightArm: gesture.rightArm, shell: gesture.shell, socket: gesture.socket, shield: gesture.shield };
  results.metrics.demo = { gesture: gestureLite, interrupt, shieldHold: { active: shieldHold.active, sockMove, proxyDiff, blouseHoldVsGesture, socket: shieldHold.socket, shield: shieldHold.shield }, shieldLower, between, dark, tall, short, withHair };
  results.metrics.parity_samples = parityResults;
  results.metrics.directional_locomotion = results.metrics.directional;
  results.metrics.world_feet = footChecks;
  results.metrics.determinism = determinism;
  check('no console/page errors across Animation Studio verification', consoleErrors.length === 0, consoleErrors.join('; '));

  const out = { status: 'pass', generated_at: new Date().toISOString(), ...results };
  fs.writeFileSync(path.join(REVIEW, 'animation_studio_verification.json'), JSON.stringify(out, null, 2) + '\n');
  fs.writeFileSync(TRACKED, JSON.stringify(out, null, 2) + '\n');
  console.log('ANIMATION_STUDIO_ALL_PASSED', results.checks.length, 'checks');
  await browser.close();
}
main().catch((err) => { console.error(err); process.exit(1); });
