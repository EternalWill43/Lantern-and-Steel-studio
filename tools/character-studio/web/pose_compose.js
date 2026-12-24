/* Shared browser-side reference evaluator for the Rust pose-compose crate.
 * Pure math only: no DOM, no network, no per-frame HTTP. Both the Character
 * Studio page and Animation Studio load this file; parity is tested against
 * Rust outputs. Quaternions are xyzw arrays, f64 math, same ordering/tie-break
 * and smoothstep/envelope semantics as crates/pose-compose/src/lib.rs.
 */
(function (root, factory) {
  if (typeof module === 'object' && module.exports) module.exports = factory();
  else root.LASPoseCompose = factory();
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';
  const IDENTITY_Q = [0, 0, 0, 1];
  const ZERO_T = [0, 0, 0];
  const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
  function qnorm(q) { return Math.hypot(q[0], q[1], q[2], q[3]); }
  function quatNormalize(q) {
    const n = qnorm(q);
    return n > 1e-20 ? [q[0] / n, q[1] / n, q[2] / n, q[3] / n] : IDENTITY_Q.slice();
  }
  function quatMul(a, b) {
    return quatNormalize([
      a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
      a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
      a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
      a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]);
  }
  function quatSlerp(a, bIn, tIn) {
    const t = clamp(tIn, 0, 1);
    let b = [bIn[0], bIn[1], bIn[2], bIn[3]];
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if (dot < 0) { b = [-b[0], -b[1], -b[2], -b[3]]; dot = -dot; }
    if (dot > 0.9995) {
      return quatNormalize([
        a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t,
      ]);
    }
    const theta = Math.acos(clamp(dot, -1, 1));
    const sinT = Math.sin(theta);
    const w0 = Math.sin((1 - t) * theta) / sinT;
    const w1 = Math.sin(t * theta) / sinT;
    return quatNormalize([
      a[0] * w0 + b[0] * w1, a[1] * w0 + b[1] * w1,
      a[2] * w0 + b[2] * w1, a[3] * w0 + b[3] * w1,
    ]);
  }
  function lerp3(a, b, t) {
    return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
  }
  function smoothstep(t) { const x = clamp(t, 0, 1); return x * x * (3 - 2 * x); }
  function timelineTime(timeS, durationS, looped) {
    if (!Number.isFinite(timeS)) return 0;
    if (looped && durationS > 0) {
      const r = timeS % durationS;
      return r < 0 ? r + durationS : r;
    }
    return clamp(timeS, 0, Math.max(0, durationS));
  }
  function interpolationAlpha(mode, t) {
    if (mode === 'step') return 0;
    if (mode === 'smoothstep') return smoothstep(t);
    return clamp(t, 0, 1);
  }
  function shortestQuat(q) {
    const n = quatNormalize(q);
    return n[3] < 0 ? [-n[0], -n[1], -n[2], -n[3]] : n;
  }
  function quatAngleDeg(a, b) {
    const an = quatNormalize(a), bn = quatNormalize(b);
    const dot = clamp(Math.abs(an[0] * bn[0] + an[1] * bn[1] + an[2] * bn[2] + an[3] * bn[3]), 0, 1);
    return 2 * Math.acos(dot) * 180 / Math.PI;
  }
  function rotateVecByQuat(q, v) {
    const qn = quatNormalize(q);
    const ux = qn[0], uy = qn[1], uz = qn[2], w = qn[3];
    const cx = uy * v[2] - uz * v[1], cy = uz * v[0] - ux * v[2], cz = ux * v[1] - uy * v[0];
    const ccx = uy * cz - uz * cy, ccy = uz * cx - ux * cz, ccz = ux * cy - uy * cx;
    return [
      v[0] + 2 * (w * cx + ccx),
      v[1] + 2 * (w * cy + ccy),
      v[2] + 2 * (w * cz + ccz),
    ];
  }
  function clampQuatAngle(q, maxDeg) {
    const qs = shortestQuat(q);
    const angle = 2 * Math.acos(clamp(qs[3], -1, 1));
    const maxRad = clamp(maxDeg, 0, 180) * Math.PI / 180;
    if (angle > maxRad + 1e-12 && angle > 1e-12) {
      return { quat: quatSlerp(IDENTITY_Q, qs, maxRad / angle), clamped: true };
    }
    return { quat: qs, clamped: false };
  }
  function quatFromAxes(axes) {
    const m00 = axes[0][0], m01 = axes[1][0], m02 = axes[2][0];
    const m10 = axes[0][1], m11 = axes[1][1], m12 = axes[2][1];
    const m20 = axes[0][2], m21 = axes[1][2], m22 = axes[2][2];
    const trace = m00 + m11 + m22;
    let q;
    if (trace > 0) {
      const s = Math.sqrt(trace + 1) * 2;
      q = [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s];
    } else if (m00 > m11 && m00 > m22) {
      const s = Math.sqrt(1 + m00 - m11 - m22) * 2;
      q = [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s];
    } else if (m11 > m22) {
      const s = Math.sqrt(1 + m11 - m00 - m22) * 2;
      q = [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s];
    } else {
      const s = Math.sqrt(1 + m22 - m00 - m11) * 2;
      q = [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s];
    }
    return quatNormalize(q);
  }
  function quatFromEulerDegXYZ(xDeg, yDeg, zDeg) {
    const x = xDeg * Math.PI / 180 * 0.5, y = yDeg * Math.PI / 180 * 0.5, z = zDeg * Math.PI / 180 * 0.5;
    const sx = Math.sin(x), cx = Math.cos(x), sy = Math.sin(y), cy = Math.cos(y), sz = Math.sin(z), cz = Math.cos(z);
    return quatNormalize([
      sx * cy * cz + cx * sy * sz,
      cx * sy * cz - sx * cy * sz,
      cx * cy * sz + sx * sy * cz,
      cx * cy * cz - sx * sy * sz,
    ]);
  }
  function framePose(frame, jointCount) {
    return {
      rotations: frame.rotations.map((q) => q.slice()),
      translations: frame.translations.map((t) => t.slice()),
    };
  }
  function sampleClip(clip, timeS, looped) {
    const frames = clip.frames || [];
    const n = clip.joint_count;
    if (!frames.length) {
      return { rotations: Array.from({ length: n }, () => IDENTITY_Q.slice()), translations: Array.from({ length: n }, () => ZERO_T.slice()) };
    }
    const duration = Math.max(Number(clip.duration_s) || 0, frames[frames.length - 1].time || 0);
    let t;
    if (looped && duration > 0) { t = timeS % duration; if (t < 0) t += duration; }
    else t = clamp(timeS, 0, duration);
    if (frames.length === 1 || t <= frames[0].time + 1e-12) return framePose(frames[0], n);
    const last = frames[frames.length - 1];
    if (t >= last.time - 1e-12) return framePose(last, n);
    let idx = 0;
    while (idx + 1 < frames.length && frames[idx + 1].time <= t + 1e-12) idx++;
    const a = frames[idx];
    const b = idx + 1 < frames.length ? frames[idx + 1] : a;
    const span = Math.max(1e-12, b.time - a.time);
    const rawAlpha = clamp((t - a.time) / span, 0, 1);
    const alpha = interpolationAlpha(a.interpolation || 'linear', rawAlpha);
    const rotations = new Array(n);
    const translations = new Array(n);
    for (let j = 0; j < n; j++) {
      rotations[j] = quatSlerp(a.rotations[j], b.rotations[j], alpha);
      translations[j] = lerp3(a.translations[j], b.translations[j], alpha);
    }
    return { rotations, translations };
  }
  // Sample a clip with the turns listed for it in config.clip_turns added.
  // Mirrors sample_turned in crates/pose-compose.
  function turnJoint({ joint, axis, keys }, t, weight, rotations) {
    let i = 0;
    while (i < keys.length && keys[i][0] <= t) i++;
    const a = keys[i - 1], b = keys[i];
    const deg = a && b ? a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0]) : (a || b || [0, 0])[1];
    rotations[joint] = quatMul(quatAxisAngle(axis, deg * weight * Math.PI / 180), rotations[joint]);
  }
  /** Turns left for after a clip's own hand targets are solved. */
  function applySolvedTurns(config, clipId, clipTimeS, weight, rotations) {
    for (const turn of config.clip_turns?.[clipId] || []) if (turn.after_ik) turnJoint(turn, clipTimeS, weight, rotations);
  }
  function sampleTurned(turns, id, clip, timeS, looped) {
    const out = sampleClip(clip, timeS, looped);
    const list = turns?.[id];
    if (!list) return out;
    const duration = Math.max(Number(clip.duration_s) || 0, clip.frames[clip.frames.length - 1]?.time || 0);
    const t = timelineTime(timeS, duration, looped);
    for (const turn of list) if (!turn.after_ik) turnJoint(turn, t, 1, out.rotations);
    return out;
  }
  function eventWindow(ev, clips) {
    const clip = clips[ev.clip_id];
    if (!clip) throw new Error(`layer '${ev.id}' references unknown clip '${ev.clip_id}'`);
    const speed = Number.isFinite(ev.speed) && Math.abs(ev.speed) > 1e-9 ? ev.speed : 1;
    const duration = ev.duration_s != null ? Math.max(0, ev.duration_s) : Math.max(0, clip.duration_s / Math.abs(speed));
    return { start: ev.start_time, end: ev.start_time + duration };
  }
  function rawEnvelope(t, start, end, blendIn, blendOut) {
    if (t < start - 1e-12 || t > end + 1e-12) return 0;
    const win = blendIn > 1e-12 ? smoothstep((t - start) / blendIn) : 1;
    const wout = blendOut > 1e-12 ? smoothstep((end - t) / blendOut) : 1;
    return clamp(Math.min(win, wout), 0, 1);
  }
  function interruptionFade(ev, all, t) {
    if (!ev.interrupt_group) return 1;
    let fade = 1;
    for (const other of all) {
      if (other.id === ev.id || !other.interrupt_previous) continue;
      if (other.interrupt_group !== ev.interrupt_group) continue;
      if (other.start_time < ev.start_time - 1e-12 || t < other.start_time) continue;
      const span = Math.max(0, other.interrupt_blend_s || 0);
      const f = span <= 1e-12 ? 0 : 1 - smoothstep((t - other.start_time) / span);
      fade = Math.min(fade, f);
    }
    return clamp(fade, 0, 1);
  }
  function suspendedTimeBefore(t, events, clips) {
    const intervals = [];
    for (const ev of events) {
      if (!ev.suspend_locomotion) continue;
      try {
        const { start, end } = eventWindow(ev, clips);
        const a = Math.max(0, start), b = Math.min(t, end);
        if (b > a) intervals.push([a, b]);
      } catch (_) {}
    }
    intervals.sort((a, b) => a[0] - b[0]);
    let total = 0;
    let curStart = null, curEnd = 0;
    for (const [a, b] of intervals) {
      if (curStart != null) {
        if (a <= curEnd + 1e-12) curEnd = Math.max(curEnd, b);
        else { total += curEnd - curStart; curStart = a; curEnd = b; }
      } else { curStart = a; curEnd = b; }
    }
    if (curStart != null) total += curEnd - curStart;
    return total;
  }
  function validateRetimePoints(points) {
    if (!Array.isArray(points) || points.length < 2) throw new Error('retiming requires at least two points');
    let prevA = -1, prevS = -1;
    points.forEach((p, i) => {
      if (!Number.isFinite(p.attack_time_s) || !Number.isFinite(p.source_time_s)) throw new Error(`retiming point ${i} is non-finite`);
      if (p.attack_time_s < 0 || p.source_time_s < 0) throw new Error(`retiming point ${i} must be non-negative`);
      if (i > 0 && (p.attack_time_s <= prevA + 1e-9 || p.source_time_s <= prevS + 1e-9)) {
        throw new Error('retiming attack/source times must be strictly increasing');
      }
      prevA = p.attack_time_s; prevS = p.source_time_s;
    });
  }
  function retimeSample(points, attackTimeS) {
    if (!points || !points.length) return { source_time_s: attackTimeS, segment_index: 0, source_span_s: 1, attack_span_s: 1, playback_speed: 1 };
    if (points.length === 1 || attackTimeS <= points[0].attack_time_s) {
      return { source_time_s: points[0].source_time_s, segment_index: 0, source_span_s: 0, attack_span_s: 0, playback_speed: 1 };
    }
    const last = points.length - 1;
    if (attackTimeS >= points[last].attack_time_s) {
      return { source_time_s: points[last].source_time_s, segment_index: last, source_span_s: 0, attack_span_s: 0, playback_speed: 1 };
    }
    let idx = 0;
    while (idx + 1 < points.length && points[idx + 1].attack_time_s <= attackTimeS) idx++;
    const a = points[idx], b = points[Math.min(idx + 1, last)];
    const attackSpan = Math.max(1e-12, b.attack_time_s - a.attack_time_s);
    const sourceSpan = b.source_time_s - a.source_time_s;
    const frac = clamp((attackTimeS - a.attack_time_s) / attackSpan, 0, 1);
    return { source_time_s: a.source_time_s + sourceSpan * frac, segment_index: idx, source_span_s: sourceSpan, attack_span_s: attackSpan, playback_speed: sourceSpan / attackSpan };
  }
  function retimeToSource(points, attackTimeS) { return retimeSample(points, attackTimeS).source_time_s; }
  function sourceToRetime(points, sourceTimeS) {
    if (!points || !points.length) return sourceTimeS;
    if (points.length === 1 || sourceTimeS <= points[0].source_time_s) return points[0].attack_time_s;
    const last = points.length - 1;
    if (sourceTimeS >= points[last].source_time_s) return points[last].attack_time_s;
    let idx = 0;
    while (idx + 1 < points.length && points[idx + 1].source_time_s <= sourceTimeS) idx++;
    const a = points[idx], b = points[Math.min(idx + 1, last)];
    const span = Math.max(1e-12, b.source_time_s - a.source_time_s);
    const frac = clamp((sourceTimeS - a.source_time_s) / span, 0, 1);
    return a.attack_time_s + (b.attack_time_s - a.attack_time_s) * frac;
  }
  function speed2(v) { return Math.hypot(v[0], v[1]); }
  function lerp2(a, b, t) { return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]; }
  function integrateSpeed(a, b, dt, linear) {
    if (dt <= 0) return 0;
    if (!linear) return speed2(a) * dt;
    const N = 16; const h = dt / N;
    let sum = speed2(a) + speed2(b);
    for (let i = 1; i < N; i++) {
      const s = i / N; const w = i % 2 === 1 ? 4 : 2;
      sum += w * speed2(lerp2(a, b, s));
    }
    return sum * h / 3;
  }
  function directionalInputVelocityAt(cfg, t) {
    if (!cfg.velocity_keys || cfg.velocity_keys.length === 0) return cfg.velocity.slice();
    const keys = cfg.velocity_keys; const linear = cfg.velocity_interpolation !== 'step';
    if (t <= keys[0].time_s) return [keys[0].vx, keys[0].vy];
    const last = keys[keys.length - 1];
    if (t >= last.time_s) return [last.vx, last.vy];
    for (let i = 0; i < keys.length - 1; i++) {
      const a = keys[i], b = keys[i + 1];
      if (t >= a.time_s && t <= b.time_s) {
        const va = [a.vx, a.vy], vb = [b.vx, b.vy];
        if (!linear) return va;
        const span = Math.max(1e-12, b.time_s - a.time_s);
        return lerp2(va, vb, (t - a.time_s) / span);
      }
    }
    return [last.vx, last.vy];
  }
  function actorLocalToWorldXY(yawDeg, v) {
    const a = yawDeg * Math.PI / 180, s = Math.sin(a), c = Math.cos(a);
    return [v[0] * c + v[1] * s, -v[0] * s + v[1] * c];
  }
  function actorWorldToLocalXY(yawDeg, v) {
    const a = yawDeg * Math.PI / 180, s = Math.sin(a), c = Math.cos(a);
    return [v[0] * c - v[1] * s, v[0] * s + v[1] * c];
  }
  function directionalVelocityAt(cfg, t) {
    const raw = directionalInputVelocityAt(cfg, t);
    if ((cfg.movement_frame || 'actor_local') === 'world') {
      return actorWorldToLocalXY(Number(cfg.actor_yaw_deg || 0), raw);
    }
    return raw;
  }
  function directionalRawVelocityAtTime(config, clips, timeS) {
    if (!config || !config.directional) return [0, 0];
    const suspended = suspendedTimeBefore(timeS, config.events || [], clips);
    const locoTime = Math.max(0, timeS - suspended);
    return directionalInputVelocityAt(config.directional, locoTime);
  }
  function directionalDistanceAt(cfg, t) {
    if (t <= 0) return 0;
    if (!cfg.velocity_keys || cfg.velocity_keys.length === 0) return speed2(cfg.velocity) * t;
    const keys = cfg.velocity_keys; const linear = cfg.velocity_interpolation !== 'step';
    let total = 0, prevT = 0, prevV = [keys[0].vx, keys[0].vy];
    for (let i = 1; i < keys.length; i++) {
      const k = keys[i], nextV = [k.vx, k.vy], segEnd = k.time_s;
      if (t > prevT) {
        const evalT = Math.min(t, segEnd), dt = evalT - prevT;
        if (dt > 0) {
          const span = Math.max(1e-12, segEnd - prevT);
          const frac = dt / span;
          const endV = linear ? lerp2(prevV, nextV, frac) : prevV;
          total += integrateSpeed(prevV, endV, dt, linear);
        }
      }
      if (t <= segEnd) return total;
      prevT = segEnd; prevV = nextV;
    }
    if (t > prevT) total += speed2(prevV) * (t - prevT);
    return total;
  }
  function directionalWeightsFromSlots(slots, directionDeg) {
    const sorted = slots.map((s) => ({ ...s, angle_deg: ((s.angle_deg % 360) + 360) % 360 }))
      .sort((a, b) => a.angle_deg - b.angle_deg);
    const dir = ((directionDeg % 360) + 360) % 360;
    const n = sorted.length;
    if (n === 0) return [];
    if (n === 1) return [{ angle_deg: sorted[0].angle_deg, clip_id: sorted[0].clip_id, weight: 1, phase_offset_cycles: sorted[0].phase_offset_cycles || 0 }];
    for (const s of sorted) {
      const diff = ((dir - s.angle_deg + 540) % 360) - 180;
      if (Math.abs(diff) < 1e-9) return [{ angle_deg: s.angle_deg, clip_id: s.clip_id, weight: 1, phase_offset_cycles: s.phase_offset_cycles || 0 }];
    }
    let prevI = n - 1, nextI = 0;
    for (let i = 0; i < n; i++) {
      const a = sorted[i].angle_deg;
      const next = i + 1 < n ? sorted[i + 1].angle_deg : sorted[0].angle_deg + 360;
      if (dir >= a && dir < next) { prevI = i; nextI = (i + 1) % n; break; }
    }
    const aPrev = prevI === n - 1 && dir < sorted[0].angle_deg ? sorted[n - 1].angle_deg - 360 : sorted[prevI].angle_deg;
    let aNext = sorted[nextI].angle_deg; if (aNext <= aPrev) aNext += 360;
    const span = Math.max(1e-12, aNext - aPrev);
    const t = clamp((dir - aPrev) / span, 0, 1);
    const wNext = smoothstep(t);
    const p = sorted[prevI], q = sorted[nextI];
    const out = [];
    if (1 - wNext > 1e-12) out.push({ angle_deg: p.angle_deg, clip_id: p.clip_id, weight: 1 - wNext, phase_offset_cycles: p.phase_offset_cycles || 0 });
    if (wNext > 1e-12) out.push({ angle_deg: q.angle_deg, clip_id: q.clip_id, weight: wNext, phase_offset_cycles: q.phase_offset_cycles || 0 });
    return out;
  }
  function validateDirectional(cfg, clips, n) {
    if (cfg.mode !== 'four_cardinal' && cfg.mode !== 'eight_directional') throw new Error(`unknown directional locomotion mode '${cfg.mode}'`);
    const expected = cfg.mode === 'four_cardinal' ? 4 : 8;
    if (!cfg.slots || cfg.slots.length !== expected) throw new Error(`directional mode '${cfg.mode}' requires ${expected} slots`);
    if (!Number.isFinite(cfg.stride_length_m) || cfg.stride_length_m <= 1e-6) throw new Error('directional stride_length_m must be > 0');
    if (!cfg.velocity.every(Number.isFinite)) throw new Error('directional velocity must be finite');
    if (!Number.isFinite(cfg.phase_origin_cycles)) throw new Error('directional phase_origin_cycles must be finite');
    const dtms = Number(cfg.direction_transition_ms ?? 100);
    if (!Number.isFinite(dtms) || dtms < 0 || dtms > 2000) throw new Error('directional direction_transition_ms must be finite in 0..2000');
    const frame = cfg.movement_frame || 'actor_local';
    if (frame !== 'actor_local' && frame !== 'world') throw new Error(`unknown directional movement_frame '${frame}'`);
    if (!Number.isFinite(Number(cfg.actor_yaw_deg ?? 0))) throw new Error('directional actor_yaw_deg must be finite');
    if (cfg.velocity_interpolation !== 'linear' && cfg.velocity_interpolation !== 'step') throw new Error(`unknown velocity_interpolation '${cfg.velocity_interpolation}'`);
    if (cfg.velocity_keys && cfg.velocity_keys.length) {
      let prev = -1;
      cfg.velocity_keys.forEach((k, i) => {
        if (![k.time_s, k.vx, k.vy].every(Number.isFinite)) throw new Error(`directional velocity key ${i} non-finite`);
        if (i === 0 && Math.abs(k.time_s) > 1e-9) throw new Error('directional velocity_keys must start at time_s=0');
        if (i > 0 && k.time_s <= prev) throw new Error('directional velocity_keys must be strictly increasing');
        prev = k.time_s;
      });
    }
    const angles = [];
    for (const sl of cfg.slots) {
      const a = ((sl.angle_deg % 360) + 360) % 360;
      if (angles.some((x) => Math.abs(x - a) < 1e-6)) throw new Error(`duplicate directional slot angle ${a}`);
      angles.push(a);
      const clip = clips[sl.clip_id]; if (!clip) throw new Error(`directional slot references unknown clip '${sl.clip_id}'`);
      if (clip.joint_count !== n) throw new Error('directional slot clip joint_count mismatch');
    }
    if (cfg.upper_override) {
      if (!cfg.upper_override.mask || cfg.upper_override.mask.length !== n) throw new Error('directional upper override mask length mismatch');
      const c = clips[cfg.upper_override.clip_id]; if (!c) throw new Error(`directional upper override clip '${cfg.upper_override.clip_id}' missing`);
      if (c.joint_count !== n) throw new Error('directional upper override clip joint_count mismatch');
    }
  }
  function directionalLocoWeight(cfg, speed) {
    const idle = Number.isFinite(cfg.idle_blend_speed_m_s) && cfg.idle_blend_speed_m_s > 0 ? cfg.idle_blend_speed_m_s : 0;
    if (idle > 0) return smoothstep(clamp(speed / idle, 0, 1));
    return speed > 1e-9 ? 1 : 0;
  }
  function directionalTransitionSample(cfg, locoClockTime) {
    const transitionS = Math.max(0, Number(cfg.direction_transition_ms ?? 100) / 1000);
    const currentVel = directionalVelocityAt(cfg, locoClockTime);
    const currentSpeed = speed2(currentVel);
    const rawFor = (vel) => {
      const sp = speed2(vel);
      if (sp <= 1e-9) return [];
      const dir = (((Math.atan2(vel[0], vel[1]) * 180 / Math.PI) % 360) + 360) % 360;
      return directionalWeightsFromSlots(cfg.slots, dir);
    };
    if (transitionS <= 1e-9 || locoClockTime <= 1e-12) return { weights: rawFor(currentVel), smoothedSpeed: currentSpeed, locoWeight: directionalLocoWeight(cfg, currentSpeed) };
    const start = Math.max(0, locoClockTime - transitionS);
    const span = locoClockTime - start;
    if (span <= 1e-12) return { weights: rawFor(currentVel), smoothedSpeed: currentSpeed, locoWeight: directionalLocoWeight(cfg, currentSpeed) };
    const N = 64;
    const acc = [];
    let smoothedSpeed = 0, locoWeight = 0;
    for (let i = 0; i < N; i++) {
      const u = (i + 0.5) / N;
      const sampleT = start + u * span;
      const v = directionalVelocityAt(cfg, sampleT);
      const sp = speed2(v);
      smoothedSpeed += sp / N;
      locoWeight += directionalLocoWeight(cfg, sp) / N;
      if (sp <= 1e-9) continue;
      const dir = (((Math.atan2(v[0], v[1]) * 180 / Math.PI) % 360) + 360) % 360;
      for (const raw of directionalWeightsFromSlots(cfg.slots, dir)) {
        const w = raw.weight / N;
        const ex = acc.find((x) => Math.abs(x.angle_deg - raw.angle_deg) < 1e-7 && x.clip_id === raw.clip_id);
        if (ex) ex.weight += w;
        else acc.push({ angle_deg: raw.angle_deg, clip_id: raw.clip_id, weight: w, phase_offset_cycles: raw.phase_offset_cycles || 0 });
      }
    }
    const total = acc.reduce((a, w) => a + w.weight, 0);
    let weights = [];
    if (total > 1e-12) {
      for (const w of acc) w.weight /= total;
      weights = acc.filter((w) => w.weight > 1e-12);
    }
    return { weights, smoothedSpeed, locoWeight };
  }
  function sampleDirectionalBase(cfg, turns, clips, locoClockTime, timelineTime, n, claims, activeLayers, conflicts) {
    const vel = directionalVelocityAt(cfg, locoClockTime);
    const speed = speed2(vel);
    const distance = directionalDistanceAt(cfg, locoClockTime);
    const phase = (((cfg.phase_origin_cycles + distance / cfg.stride_length_m) % 1) + 1) % 1;
    const dirDeg = speed > 1e-9 ? (((Math.atan2(vel[0], vel[1]) * 180 / Math.PI) % 360) + 360) % 360 : 0;
    const movementFrame = cfg.movement_frame || 'actor_local';
    const worldVelocity = movementFrame === 'world'
      ? directionalInputVelocityAt(cfg, locoClockTime)
      : actorLocalToWorldXY(Number(cfg.actor_yaw_deg || 0), vel);
    const worldDirectionDeg = speed2(worldVelocity) > 1e-9
      ? (((Math.atan2(worldVelocity[0], worldVelocity[1]) * 180 / Math.PI) % 360) + 360) % 360 : 0;
    const transition = directionalTransitionSample(cfg, locoClockTime);
    const smoothedSpeed = transition.smoothedSpeed;
    const locoWeight = transition.locoWeight;
    let weights = transition.weights;
    let pose = { rotations: Array.from({ length: n }, () => IDENTITY_Q.slice()), translations: Array.from({ length: n }, () => ZERO_T.slice()) };
    let clipMs = 0;
    if (weights.length) {
      const ts = (typeof performance !== 'undefined' ? performance.now() : Date.now());
      let blended = null, cumulative = 0;
      for (const w of weights) {
        const clip = clips[w.clip_id]; if (!clip) throw new Error(`directional clip '${w.clip_id}' missing`);
        const p = (((phase + (w.phase_offset_cycles || 0)) % 1) + 1) % 1;
        const sample = sampleTurned(turns, w.clip_id, clip, p * clip.duration_s, true);
        if (blended) {
          cumulative += w.weight;
          const alpha = cumulative > 1e-12 ? w.weight / cumulative : 0;
          for (let j = 0; j < n; j++) {
            blended.rotations[j] = quatSlerp(blended.rotations[j], sample.rotations[j], alpha);
            blended.translations[j] = lerp3(blended.translations[j], sample.translations[j], alpha);
          }
        } else { cumulative = w.weight; blended = sample; }
      }
      clipMs += (typeof performance !== 'undefined' ? performance.now() : Date.now()) - ts;
      if (blended) pose = blended;
      if (locoWeight < 1 - 1e-12) {
        for (let j = 0; j < n; j++) {
          pose.rotations[j] = quatSlerp(IDENTITY_Q, pose.rotations[j], locoWeight);
          for (let k = 0; k < 3; k++) pose.translations[j][k] *= locoWeight;
        }
      }
    }
    weights = weights.filter((w) => w.weight > 1e-12);
    let upperOverrideClip = null, upperOverrideApplied = false;
    if (cfg.upper_override) {
      const ov = cfg.upper_override; upperOverrideClip = ov.clip_id;
      const clip = clips[ov.clip_id]; if (!clip) throw new Error(`directional upper override clip '${ov.clip_id}' missing`);
      const ts = (typeof performance !== 'undefined' ? performance.now() : Date.now());
      const localT = ((timelineTime % Math.max(1e-9, clip.duration_s)) + Math.max(1e-9, clip.duration_s)) % Math.max(1e-9, clip.duration_s);
      const sample = sampleTurned(turns, cfg.upper_override.clip_id, clip, localT, true);
      clipMs += (typeof performance !== 'undefined' ? performance.now() : Date.now()) - ts;
      const layerId = `family:${cfg.family_id || 'locomotion'}`;
      const ta = (typeof performance !== 'undefined' ? performance.now() : Date.now());
      for (let j = 0; j < n; j++) {
        const w = clamp(ov.mask[j], 0, 1); if (w <= 1e-12) continue;
        pose.rotations[j] = quatSlerp(pose.rotations[j], sample.rotations[j], w);
        pose.translations[j] = lerp3(pose.translations[j], sample.translations[j], w);
        if (claims[j] && claims[j].layer_id !== layerId) conflicts.push({ joint: j, existing_layer: claims[j].layer_id, incoming_layer: layerId, winner_layer: layerId });
        claims[j] = { layer_id: layerId, priority: ov.priority != null ? ov.priority : 10, order: 0, allow_constraints: !!ov.allow_constraints };
        upperOverrideApplied = true;
      }
      if (upperOverrideApplied) activeLayers.unshift({ id: layerId, effective_envelope: 1, priority: ov.priority != null ? ov.priority : 10, order: 0 });
      // apply time is part of composition; caller subtracts sampling, so include
      // it in returned clipMs? No: keep clipMs only sampling; add overhead separately via performance in caller.
      void ta;
    }
    return {
      pose, clipMs,
      directional: {
        family_id: cfg.family_id || '', family_label: cfg.family_label || '', status: cfg.status || '', mode: cfg.mode,
        phase_cycles: phase, phase_origin_cycles: cfg.phase_origin_cycles, distance_m: distance, speed_m_s: speed,
        direction_deg: dirDeg, velocity: vel, stride_length_m: cfg.stride_length_m, locomotion_weight: locoWeight,
        smoothed_speed_m_s: smoothedSpeed, direction_transition_ms: Number(cfg.direction_transition_ms ?? 100),
        movement_frame: movementFrame, actor_yaw_deg: Number(cfg.actor_yaw_deg || 0),
        world_velocity: worldVelocity, world_direction_deg: worldDirectionDeg,
        weights, upper_override_clip: upperOverrideClip, upper_override_applied: upperOverrideApplied,
      },
    };
  }

  function compose(config, clips, timeS) {
    if (!Number.isFinite(timeS)) throw new Error('timeline time must be finite');
    const n = config.joint_count;
    const locoClip = clips[config.locomotion_clip_id];
    if (!locoClip) throw new Error(`locomotion references unknown clip '${config.locomotion_clip_id}'`);
    if (locoClip.joint_count !== n) throw new Error('locomotion clip joint_count mismatch');
    const events = config.events || [];
    for (const ev of events) {
      if (!Number.isFinite(ev.start_time)) throw new Error(`layer '${ev.id}' has non-finite start_time`);
      if (!ev.mask || ev.mask.length !== n) throw new Error(`layer '${ev.id}' mask length mismatch`);
      eventWindow(ev, clips);
      if (ev.retiming && ev.retiming.length) validateRetimePoints(ev.retiming);
    }
    if (config.directional) validateDirectional(config.directional, clips, n);
    const startAll = (typeof performance !== 'undefined' ? performance.now() : Date.now());
    const suspended = suspendedTimeBefore(timeS, events, clips);
    const locoSpeed = Number.isFinite(config.locomotion_speed) && Math.abs(config.locomotion_speed) > 1e-9 ? config.locomotion_speed : 1;
    const locoClockRaw = Math.max(0, timeS - suspended);
    const locoTime = locoClockRaw * locoSpeed;
    const claims = new Array(n).fill(null);
    const conflicts = [];
    const activeLayers = [];
    let pose, locoTimeOut, directionalResult = null, clipSamplingMs = 0;
    if (config.directional) {
      const res = sampleDirectionalBase(config.directional, config.clip_turns, clips, locoClockRaw, timeS, n, claims, activeLayers, conflicts);
      pose = res.pose; clipSamplingMs = res.clipMs; directionalResult = res.directional; locoTimeOut = locoClockRaw;
    } else {
      const tSample0 = (typeof performance !== 'undefined' ? performance.now() : Date.now());
      pose = sampleTurned(config.clip_turns, config.locomotion_clip_id, locoClip, locoTime, !!config.locomotion_looped);
      clipSamplingMs = (typeof performance !== 'undefined' ? performance.now() : Date.now()) - tSample0;
      locoTimeOut = locoTime;
    }
    const sorted = events.slice().sort((a, b) => {
      if (a.priority !== b.priority) return a.priority - b.priority;
      const ao = a.order || 0, bo = b.order || 0;
      if (ao !== bo) return ao - bo;
      return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
    });
    const tApply0 = (typeof performance !== 'undefined' ? performance.now() : Date.now());
    for (const ev of sorted) {
      const clip = clips[ev.clip_id];
      if (!clip) throw new Error(`layer '${ev.id}' references unknown clip '${ev.clip_id}'`);
      if (clip.joint_count !== n) throw new Error(`layer '${ev.id}' clip joint_count mismatch`);
      const { start, end } = eventWindow(ev, clips);
      if (timeS < start - 1e-12 || timeS > end + 1e-12) continue;
      const env = rawEnvelope(timeS, start, end, ev.blend_in_s || 0, ev.blend_out_s || 0);
      const fade = interruptionFade(ev, events, timeS);
      const layerWeight = Number.isFinite(ev.weight) ? clamp(ev.weight, 0, 1) : 0;
      const eff = env * fade * layerWeight;
      if (eff <= 1e-12) continue;
      const speed = Number.isFinite(ev.speed) && Math.abs(ev.speed) > 1e-9 ? ev.speed : 1;
      const localTime = (timeS - start) * speed;
      const sourceTime = ev.retiming && ev.retiming.length ? retimeToSource(ev.retiming, localTime) : localTime;
      const ts = (typeof performance !== 'undefined' ? performance.now() : Date.now());
      const layerPose = sampleTurned(config.clip_turns, ev.clip_id, clip, sourceTime, !!ev.looped);
      clipSamplingMs += (typeof performance !== 'undefined' ? performance.now() : Date.now()) - ts;
      activeLayers.push({ id: ev.id, effective_envelope: eff, priority: ev.priority, order: ev.order || 0 });
      for (let j = 0; j < n; j++) {
        const mw = clamp(ev.mask[j], 0, 1) * eff;
        if (mw <= 1e-12) continue;
        if (ev.blend_mode === 'additive') {
          const addQ = quatSlerp(IDENTITY_Q, layerPose.rotations[j], mw);
          pose.rotations[j] = quatMul(addQ, pose.rotations[j]);
          for (let k = 0; k < 3; k++) pose.translations[j][k] += layerPose.translations[j][k] * mw;
        } else {
          pose.rotations[j] = quatSlerp(pose.rotations[j], layerPose.rotations[j], mw);
          pose.translations[j] = lerp3(pose.translations[j], layerPose.translations[j], mw);
        }
        const existing = claims[j];
        if (existing && existing.layer_id !== ev.id) {
          conflicts.push({ joint: j, existing_layer: existing.layer_id, incoming_layer: ev.id, winner_layer: ev.id });
        }
        claims[j] = { layer_id: ev.id, priority: ev.priority, order: ev.order || 0, allow_constraints: !!ev.allow_constraints };
      }
    }
    const totalLoopMs = ((typeof performance !== 'undefined' ? performance.now() : Date.now()) - tApply0);
    const poseCompositionMs = Math.max(0, totalLoopMs - clipSamplingMs);
    return {
      time_s: timeS,
      locomotion_time_s: locoTimeOut,
      pose,
      claims,
      active_layers: activeLayers,
      conflicts,
      directional: directionalResult,
      _timings: { clip_sampling_ms: clipSamplingMs, pose_composition_ms: poseCompositionMs },
    };
  }
  function applyClaimAwareConstraint(composed, request) {
    const n = composed.pose.rotations.length;
    if (request.weights.length !== n) throw new Error(`constraint '${request.id}' length mismatch`);
    const constrained = [];
    const skipped = [];
    for (let j = 0; j < n; j++) {
      const claim = composed.claims[j];
      if (claim && !claim.allow_constraints) {
        if (Math.abs(request.weights[j] || 0) > 1e-12 || request.rotations[j] || request.translations[j]) skipped.push(j);
        continue;
      }
      const w = clamp(request.weights[j] || 0, 0, 1);
      if (!Number.isFinite(w) || w <= 1e-12) continue;
      let changed = false;
      if (request.rotations[j]) { composed.pose.rotations[j] = quatSlerp(composed.pose.rotations[j], request.rotations[j], w); changed = true; }
      if (request.translations[j]) { composed.pose.translations[j] = lerp3(composed.pose.translations[j], request.translations[j], w); changed = true; }
      if (changed) constrained.push(j);
    }
    return { constrained_joints: constrained, skipped_claimed_joints: skipped };
  }
  function quatInv(q) {
    const n = quatNormalize(q);
    return [-n[0], -n[1], -n[2], n[3]];
  }
  function quatAxisAngle(axis, angle) {
    const len = Math.hypot(axis[0], axis[1], axis[2]);
    if (len < 1e-15 || !Number.isFinite(angle)) return IDENTITY_Q.slice();
    const s = Math.sin(angle * 0.5) / len;
    return quatNormalize([axis[0] * s, axis[1] * s, axis[2] * s, Math.cos(angle * 0.5)]);
  }
  function cross3(a, b) { return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]; }
  function norm3(v) { const len = Math.hypot(v[0], v[1], v[2]); return len < 1e-15 ? [0, 0, 0] : [v[0] / len, v[1] / len, v[2] / len]; }
  function quatRotationBetween(from, to) {
    const a = norm3(from), b = norm3(to);
    if (Math.hypot(...a) === 0 || Math.hypot(...b) === 0) return IDENTITY_Q.slice();
    const dot = clamp(a[0] * b[0] + a[1] * b[1] + a[2] * b[2], -1, 1);
    if (dot > 0.9999995) return IDENTITY_Q.slice();
    if (dot < -0.9999995) {
      const axis = Math.abs(a[2]) < 0.9 ? norm3(cross3(a, [0, 0, 1])) : norm3(cross3(a, [1, 0, 0]));
      return quatAxisAngle(axis, Math.PI);
    }
    const c = cross3(a, b);
    return quatNormalize([c[0], c[1], c[2], 1 + dot]);
  }
  function applyWorldDeltaToLocal(delta, world, worldDelta) {
    const w = quatNormalize(world), d = quatNormalize(worldDelta);
    return quatMul(delta, quatMul(quatMul(quatInv(w), d), w));
  }
  function aimYawPitch(direction, deadzoneDeg, coneHalfDeg, maxYawDeg, maxPitchDeg) {
    const len = Math.hypot(direction[0], direction[1], direction[2]);
    if (!Number.isFinite(len) || len < 1e-6) return { valid: false, yaw_rad: 0, pitch_rad: 0, raw_angle_rad: 0, deadzone: false, clamped_to_cone: false, clamped_to_limits: false };
    const d = [direction[0] / len, direction[1] / len, direction[2] / len];
    const rawAngle = Math.acos(clamp(d[1], -1, 1));
    const deadzone = rawAngle <= deadzoneDeg * Math.PI / 180;
    if (deadzone) return { valid: true, yaw_rad: 0, pitch_rad: 0, raw_angle_rad: rawAngle, deadzone: true, clamped_to_cone: false, clamped_to_limits: false };
    let yaw = Math.atan2(-d[0], d[1]);
    let pitch = Math.atan2(d[2], Math.hypot(d[0], d[1]));
    let clampedCone = false, clampedLimits = false;
    const cone = clamp(coneHalfDeg * Math.PI / 180, 0, Math.PI - 1e-6);
    if (rawAngle > cone) { const sc = cone / rawAngle; yaw *= sc; pitch *= sc; clampedCone = true; }
    const maxYaw = Math.max(0, maxYawDeg * Math.PI / 180), maxPitch = Math.max(0, maxPitchDeg * Math.PI / 180);
    if (Math.abs(yaw) > maxYaw) { yaw = Math.sign(yaw) * maxYaw; clampedLimits = true; }
    if (Math.abs(pitch) > maxPitch) { pitch = Math.sign(pitch) * maxPitch; clampedLimits = true; }
    return { valid: true, yaw_rad: yaw, pitch_rad: pitch, raw_angle_rad: rawAngle, deadzone: false, clamped_to_cone: clampedCone, clamped_to_limits: clampedLimits };
  }
  function worldAimQuat(yawRad, pitchRad) {
    return quatMul(quatAxisAngle([0, 0, 1], yawRad), quatAxisAngle([1, 0, 0], pitchRad));
  }
  function twoBoneIk(root, target, pole, l1, l2) {
    const toT = [target[0] - root[0], target[1] - root[1], target[2] - root[2]];
    const requested = Math.hypot(...toT);
    const minD = Math.abs(l1 - l2) + 1e-6;
    const maxD = l1 + l2 - 1e-6;
    const solved = clamp(requested, Math.min(minD, maxD), maxD);
    const clamped = Math.abs(solved - requested) > 1e-9;
    let dir = norm3(toT);
    if (Math.hypot(...dir) < 1e-12) dir = [0, 1, 0];
    const wrist = [root[0] + dir[0] * solved, root[1] + dir[1] * solved, root[2] + dir[2] * solved];
    const dot = pole[0] * dir[0] + pole[1] * dir[1] + pole[2] * dir[2];
    let perp = [pole[0] - dir[0] * dot, pole[1] - dir[1] * dot, pole[2] - dir[2] * dot];
    if (Math.hypot(...perp) < 1e-7) {
      const fb = Math.abs(dir[2]) < 0.9 ? [0, 0, -1] : [1, 0, 0];
      const d2 = fb[0] * dir[0] + fb[1] * dir[1] + fb[2] * dir[2];
      perp = [fb[0] - dir[0] * d2, fb[1] - dir[1] * d2, fb[2] - dir[2] * d2];
    }
    perp = norm3(perp);
    const l1c = Math.max(1e-9, l1), l2c = Math.max(1e-9, l2);
    const a = (l1c * l1c - l2c * l2c + solved * solved) / (2 * Math.max(1e-9, solved));
    const h = Math.sqrt(Math.max(0, l1c * l1c - a * a));
    const elbow = [root[0] + dir[0] * a + perp[0] * h, root[1] + dir[1] * a + perp[1] * h, root[2] + dir[2] * a + perp[2] * h];
    return { elbow, wrist, clamped, reachable: !clamped, requested_distance: requested, solved_distance: solved };
  }

  // Offline collision geometry primitives mirrored from pose-compose Rust.
  const cAdd = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
  const cSub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const cScale = (a, s) => [a[0] * s, a[1] * s, a[2] * s];
  const cDot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const cCross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const cLen = (a) => Math.sqrt(cDot(a, a));
  function collisionRotateVec(qIn, v) {
    const q = quatNormalize(qIn);
    const u = [q[0], q[1], q[2]];
    const uv = cCross(u, v), uuv = cCross(u, uv);
    return [
      v[0] + 2 * (q[3] * uv[0] + uuv[0]),
      v[1] + 2 * (q[3] * uv[1] + uuv[1]),
      v[2] + 2 * (q[3] * uv[2] + uuv[2]),
    ];
  }
  function collisionComposeTransform(parentPosition, parentOrientation, localTranslation, localOrientation) {
    const pq = quatNormalize(parentOrientation);
    const local = collisionRotateVec(pq, localTranslation);
    return {
      position: cAdd(parentPosition, local),
      orientation_xyzw: quatMul(pq, quatNormalize(localOrientation)),
    };
  }
  function collisionTransformPoint(tf, local) {
    return cAdd(tf.position, collisionRotateVec(tf.orientation_xyzw, local));
  }
  function collisionAxes(q) {
    return [collisionRotateVec(q, [1, 0, 0]), collisionRotateVec(q, [0, 1, 0]), collisionRotateVec(q, [0, 0, 1])];
  }
  function collisionPrim(shape) {
    const tf = shape.transform;
    if (shape.shape_type === 'sphere') return { kind: 'sphere', center: tf.position, radius: Math.max(0, shape.dimensions_m[0]) };
    if (shape.shape_type === 'capsule') {
      const h = Math.max(0, shape.dimensions_m[1]) * 0.5;
      return {
        kind: 'capsule',
        a: collisionTransformPoint(tf, [0, -h, 0]),
        b: collisionTransformPoint(tf, [0, h, 0]),
        radius: Math.max(0, shape.dimensions_m[0]),
      };
    }
    return {
      kind: 'box', center: tf.position, axes: collisionAxes(tf.orientation_xyzw),
      half: [Math.abs(shape.dimensions_m[0]) * 0.5, Math.abs(shape.dimensions_m[1]) * 0.5, Math.abs(shape.dimensions_m[2]) * 0.5],
    };
  }
  function closestPointOnSegment(p, a, b) {
    const ab = cSub(b, a); const denom = cDot(ab, ab);
    if (denom <= 1e-18) return a;
    const t = clamp(cDot(cSub(p, a), ab) / denom, 0, 1);
    return cAdd(a, cScale(ab, t));
  }
  function closestBetweenSegments(p1, q1, p2, q2) {
    const d1 = cSub(q1, p1), d2 = cSub(q2, p2), r = cSub(p1, p2);
    const a = cDot(d1, d1), e = cDot(d2, d2), f = cDot(d2, r);
    if (a <= 1e-18 && e <= 1e-18) return [p1, p2];
    if (a <= 1e-18) { const s = clamp(f / e, 0, 1); return [p1, cAdd(p2, cScale(d2, s))]; }
    const c = cDot(d1, r);
    if (e <= 1e-18) { const t = clamp(c / a, 0, 1); return [cAdd(p1, cScale(d1, t)), p2]; }
    const b = cDot(d1, d2), denom = a * e - b * b;
    let s = denom > 1e-15 ? clamp((b * f - c * e) / denom, 0, 1) : 0;
    let t = (b * s + f) / e;
    if (t < 0) { t = 0; s = clamp(-c / a, 0, 1); }
    else if (t > 1) { t = 1; s = clamp((b - c) / a, 0, 1); }
    return [cAdd(p1, cScale(d1, s)), cAdd(p2, cScale(d2, t))];
  }
  function pointBoxClosestLocal(local, half) {
    return [clamp(local[0], -half[0], half[0]), clamp(local[1], -half[1], half[1]), clamp(local[2], -half[2], half[2])];
  }
  function boxLocalPoint(center, axes, p) {
    const d = cSub(p, center);
    return [cDot(d, axes[0]), cDot(d, axes[1]), cDot(d, axes[2])];
  }
  function boxWorldPoint(center, axes, local) {
    return cAdd(center, cAdd(cScale(axes[0], local[0]), cAdd(cScale(axes[1], local[1]), cScale(axes[2], local[2]))));
  }
  function pointBoxDistanceSq(p, center, axes, half) {
    const local = boxLocalPoint(center, axes, p); const cl = pointBoxClosestLocal(local, half);
    const dx = local[0] - cl[0], dy = local[1] - cl[1], dz = local[2] - cl[2];
    return dx * dx + dy * dy + dz * dz;
  }
  function sphereSphere(ca, ra, cb, rb) {
    const delta = cSub(cb, ca); const dist = cLen(delta);
    if (dist > ra + rb + 1e-9) return null;
    const normal = dist > 1e-12 ? cScale(delta, 1 / dist) : [1, 0, 0];
    const point = cScale(cAdd(cAdd(ca, cScale(normal, ra)), cSub(cb, cScale(normal, rb))), 0.5);
    return { point, normal, penetration_m: Math.max(0, ra + rb - dist) };
  }
  function sphereCapsule(center, radius, a, b, capRadius) {
    const closest = closestPointOnSegment(center, a, b); const delta = cSub(closest, center); const dist = cLen(delta);
    if (dist > radius + capRadius + 1e-9) return null;
    const normal = dist > 1e-12 ? cScale(delta, 1 / dist) : [1, 0, 0];
    const point = cScale(cAdd(cAdd(center, cScale(normal, radius)), cSub(closest, cScale(normal, capRadius))), 0.5);
    return { point, normal, penetration_m: Math.max(0, radius + capRadius - dist) };
  }
  function sphereBox(center, radius, boxCenter, axes, half) {
    const local = boxLocalPoint(boxCenter, axes, center); const cl = pointBoxClosestLocal(local, half);
    const outside = local[0] !== cl[0] || local[1] !== cl[1] || local[2] !== cl[2];
    if (outside) {
      const closest = boxWorldPoint(boxCenter, axes, cl); const delta = cSub(closest, center); const dist = cLen(delta);
      if (dist > radius + 1e-9) return null;
      const normal = dist > 1e-12 ? cScale(delta, 1 / dist) : [1, 0, 0];
      const point = cScale(cAdd(cAdd(center, cScale(normal, radius)), closest), 0.5);
      return { point, normal, penetration_m: Math.max(0, radius - dist) };
    }
    let bestAxis = 0, bestFace = Infinity;
    for (let i = 0; i < 3; i++) { const face = half[i] - Math.abs(local[i]); if (face < bestFace) { bestFace = face; bestAxis = i; } }
    const sign = local[bestAxis] >= 0 ? 1 : -1;
    return { point: center, normal: cScale(axes[bestAxis], sign), penetration_m: Math.max(0, radius + Math.max(0, bestFace)) };
  }
  function capsuleCapsule(a0, a1, ra, b0, b1, rb) {
    const [qa, qb] = closestBetweenSegments(a0, a1, b0, b1); const delta = cSub(qb, qa); const dist = cLen(delta);
    if (dist > ra + rb + 1e-9) return null;
    const normal = dist > 1e-12 ? cScale(delta, 1 / dist) : [1, 0, 0];
    const point = cScale(cAdd(cAdd(qa, cScale(normal, ra)), cSub(qb, cScale(normal, rb))), 0.5);
    return { point, normal, penetration_m: Math.max(0, ra + rb - dist) };
  }
  function capsuleBox(a, b, radius, boxCenter, axes, half) {
    const segDir = cSub(b, a);
    const distAt = (t) => pointBoxDistanceSq(cAdd(a, cScale(segDir, t)), boxCenter, axes, half);
    let lo = 0, hi = 1;
    for (let i = 0; i < 48; i++) {
      const m1 = lo + (hi - lo) / 3, m2 = hi - (hi - lo) / 3;
      if (distAt(m1) <= distAt(m2)) hi = m2; else lo = m1;
    }
    const t = (lo + hi) * 0.5; const q = cAdd(a, cScale(segDir, t));
    const local = boxLocalPoint(boxCenter, axes, q); const cl = pointBoxClosestLocal(local, half);
    const inside = local[0] === cl[0] && local[1] === cl[1] && local[2] === cl[2];
    if (inside) {
      let bestAxis = 0, bestFace = Infinity;
      for (let i = 0; i < 3; i++) { const face = half[i] - Math.abs(local[i]); if (face < bestFace) { bestFace = face; bestAxis = i; } }
      const sign = local[bestAxis] >= 0 ? 1 : -1;
      return { point: q, normal: cScale(axes[bestAxis], sign), penetration_m: Math.max(0, radius + Math.max(0, bestFace)) };
    }
    const closest = boxWorldPoint(boxCenter, axes, cl); const delta = cSub(closest, q); const dist = cLen(delta);
    if (dist > radius + 1e-9) return null;
    const normal = dist > 1e-12 ? cScale(delta, 1 / dist) : [1, 0, 0];
    const point = cScale(cAdd(cAdd(q, cScale(normal, radius)), closest), 0.5);
    return { point, normal, penetration_m: Math.max(0, radius - dist) };
  }
  function boxBox(ca, aa, ha, cb, ab, hb) {
    const axes = [...aa, ...ab];
    for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) {
      const c = cCross(aa[i], ab[j]); const l = cLen(c);
      if (l > 1e-9) axes.push(cScale(c, 1 / l));
    }
    const delta = cSub(cb, ca);
    let minOverlap = Infinity, bestAxis = [1, 0, 0];
    for (const n of axes) {
      const ra = ha[0] * Math.abs(cDot(n, aa[0])) + ha[1] * Math.abs(cDot(n, aa[1])) + ha[2] * Math.abs(cDot(n, aa[2]));
      const rb = hb[0] * Math.abs(cDot(n, ab[0])) + hb[1] * Math.abs(cDot(n, ab[1])) + hb[2] * Math.abs(cDot(n, ab[2]));
      const d = cDot(delta, n); const overlap = ra + rb - Math.abs(d);
      if (overlap < -1e-9) return null;
      if (overlap < minOverlap) { minOverlap = overlap; bestAxis = d >= 0 ? n : cScale(n, -1); }
    }
    const sgn = (v) => v >= 0 ? 1 : -1;
    const supportA = cAdd(cAdd(cScale(aa[0], ha[0] * sgn(cDot(bestAxis, aa[0]))), cScale(aa[1], ha[1] * sgn(cDot(bestAxis, aa[1])))), cScale(aa[2], ha[2] * sgn(cDot(bestAxis, aa[2]))));
    const supportB = cAdd(cAdd(cScale(ab[0], hb[0] * sgn(cDot(bestAxis, ab[0]))), cScale(ab[1], hb[1] * sgn(cDot(bestAxis, ab[1])))), cScale(ab[2], hb[2] * sgn(cDot(bestAxis, ab[2]))));
    const point = cScale(cAdd(cAdd(ca, supportA), cSub(cb, supportB)), 0.5);
    return { point, normal: bestAxis, penetration_m: Math.max(0, minOverlap) };
  }
  function collisionShapesIntersect(a, b) {
    const pa = collisionPrim(a), pb = collisionPrim(b);
    if (pa.kind === 'sphere' && pb.kind === 'sphere') return sphereSphere(pa.center, pa.radius, pb.center, pb.radius);
    if (pa.kind === 'sphere' && pb.kind === 'capsule') return sphereCapsule(pa.center, pa.radius, pb.a, pb.b, pb.radius);
    if (pa.kind === 'capsule' && pb.kind === 'sphere') {
      const r = sphereCapsule(pb.center, pb.radius, pa.a, pa.b, pa.radius);
      if (r) r.normal = cScale(r.normal, -1); return r;
    }
    if (pa.kind === 'sphere' && pb.kind === 'box') return sphereBox(pa.center, pa.radius, pb.center, pb.axes, pb.half);
    if (pa.kind === 'box' && pb.kind === 'sphere') {
      const r = sphereBox(pb.center, pb.radius, pa.center, pa.axes, pa.half);
      if (r) r.normal = cScale(r.normal, -1); return r;
    }
    if (pa.kind === 'capsule' && pb.kind === 'capsule') return capsuleCapsule(pa.a, pa.b, pa.radius, pb.a, pb.b, pb.radius);
    if (pa.kind === 'capsule' && pb.kind === 'box') return capsuleBox(pa.a, pa.b, pa.radius, pb.center, pb.axes, pb.half);
    if (pa.kind === 'box' && pb.kind === 'capsule') {
      const r = capsuleBox(pb.a, pb.b, pb.radius, pa.center, pa.axes, pa.half);
      if (r) r.normal = cScale(r.normal, -1); return r;
    }
    return boxBox(pa.center, pa.axes, pa.half, pb.center, pb.axes, pb.half);
  }
  function collisionShapeLocalPoints(shapeType, dims) {
    if (shapeType === 'sphere') return [[0, 0, 0]];
    if (shapeType === 'capsule') { const h = Math.abs(dims[1]) * 0.5; return [[0, -h, 0], [0, h, 0]]; }
    const hx = Math.abs(dims[0]) * 0.5, hy = Math.abs(dims[1]) * 0.5, hz = Math.abs(dims[2]) * 0.5;
    return [[-hx, -hy, -hz], [hx, -hy, -hz], [-hx, hy, -hz], [hx, hy, -hz], [-hx, -hy, hz], [hx, -hy, hz], [-hx, hy, hz], [hx, hy, hz]];
  }
  function collisionShapeSegmentEndpoints(shape) {
    if (shape.shape_type === 'sphere') return [shape.transform.position.slice(), shape.transform.position.slice()];
    if (shape.shape_type === 'capsule') {
      const h = Math.abs(shape.dimensions_m[1]) * 0.5;
      return [collisionTransformPoint(shape.transform, [0, -h, 0]), collisionTransformPoint(shape.transform, [0, h, 0])];
    }
    const h = Math.abs(shape.dimensions_m[2]) * 0.5;
    return [collisionTransformPoint(shape.transform, [0, 0, -h]), collisionTransformPoint(shape.transform, [0, 0, h])];
  }
  function collisionMotionBetween(shapeType, dims, a, b) {
    let maxTranslation = 0;
    for (const pt of collisionShapeLocalPoints(shapeType, dims)) {
      maxTranslation = Math.max(maxTranslation, cLen(cSub(collisionTransformPoint(b, pt), collisionTransformPoint(a, pt))));
    }
    const qa = quatNormalize(a.orientation_xyzw), qb = quatNormalize(b.orientation_xyzw);
    const dot = clamp(Math.abs(qa[0] * qb[0] + qa[1] * qb[1] + qa[2] * qb[2] + qa[3] * qb[3]), 0, 1);
    return { translation_m: maxTranslation, rotation_deg: 2 * Math.acos(dot) * 180 / Math.PI };
  }
  function targetMannequinShapes(cfg, attackTimeS) {
    const root = [
      cfg.position_m[0] + cfg.velocity_m_s[0] * attackTimeS,
      cfg.position_m[1] + cfg.velocity_m_s[1] * attackTimeS,
      cfg.position_m[2],
    ];
    const q = quatFromEulerDegXYZ(0, 0, cfg.yaw_deg);
    const h = cfg.height_scale, w = cfg.width_scale, c = cfg.crouch;
    const out = [];
    const pushShape = (id, role, shapeType, local, dims) => {
      const tf = collisionComposeTransform(root, q, local, [0, 0, 0, 1]);
      out.push({ id, role, shape_type: shapeType, position: tf.position, orientation_xyzw: tf.orientation_xyzw, dimensions_m: dims });
    };
    pushShape('target_lower_box', 'hurtbox', 'box', [0, 0, 0.62 * h - 0.25 * c * h], [0.30 * w, 0.22 * w, 0.40 * h]);
    pushShape('target_torso_box', 'hurtbox', 'box', [0, 0, 1.08 * h - 0.55 * c * h], [0.36 * w, 0.24 * w, 0.52 * h]);
    const headR = 0.12 * Math.min(w, h);
    pushShape('target_head_sphere', 'hurtbox', 'sphere', [0, 0, 1.58 * h - 0.88 * c * h], [headR, headR * 2, headR * 2]);
    if (cfg.shield_blocking) pushShape('target_shield_box', 'block_volume', 'box', [-0.18 * w, 0.30, 1.02 * h - 0.48 * c * h], [0.50 * w, 0.055, 0.62 * h]);
    return out;
  }

  // --- Combat layer model -------------------------------------------------
  // Mirrors `crates/pose-compose/src/layers.rs` step for step; see that file
  // for the rules. `tests/combat_layers.rs` compares the two numerically.
  //
  // Poses here are flat Float64Arrays (rotations 4 per joint, translations 3)
  // owned by a `layerWork`, so evaluating a frame does not allocate.

  const SEQUENCE_DT = 1 / 120;
  const RAD = Math.PI / 180;
  const rem = (v, m) => { const r = v % m; return r < 0 ? r + Math.abs(m) : r; };
  const orOne = (v) => (v == null ? 1 : v);
  const orZero = (v) => (v == null ? 0 : v);

  function layerMask(model, layer, joints) {
    const regionOf = {};
    for (const [region, members] of Object.entries(model.regions)) for (const name of members) regionOf[name] = region;
    return joints.map((name) => {
      const own = layer.bones && layer.bones[name];
      const w = own != null ? own : orZero(layer.regions && layer.regions[regionOf[name]]);
      return clamp(w, 0, 1);
    });
  }

  function spring(x) { return { x, v: 0 }; }
  function springStep(s, target, rate, dt) {
    if (rate <= 0) { s.x = target; s.v = 0; return; }
    const y = s.x - target, j = s.v + y * rate, e = Math.exp(-rate * dt);
    s.x = target + (y + j * dt) * e;
    s.v = (s.v - j * rate * dt) * e;
  }

  function layerRuntime(model) {
    return {
      time_s: 0,
      history: [{ state: model.initial_state, enter_s: 0, blend_s: 0 }],
      buffered: null,
      phase_cycles: model.locomotion.start_phase_cycles,
      velocity: [spring(0), spring(0)],
      stance: spring(orZero(model.states[model.initial_state].stance)),
      step: spring(0),
      look_yaw: spring(0),
      look_pitch: spring(0),
      body_yaw: spring(0),
      turning: false,
      position: [0, 0],
    };
  }

  function rotateYaw(v, yawDeg) {
    const s = Math.sin(yawDeg * RAD), c = Math.cos(yawDeg * RAD);
    return [v[0] * c + v[1] * s, v[1] * c - v[0] * s];
  }

  // Returns a shared object: read it before the next call.
  const MIX = { ia: 0, wa: 1, ib: 0, wb: 0, stride: 0, speed: 0 };
  function gaitMix(set, dirDeg) {
    const slots = set.slots;
    let ia = 0, off = Infinity;
    for (let i = 0; i < slots.length; i++) {
      const d = rem(dirDeg - slots[i].angle_deg, 360);
      if (d < off) { ia = i; off = d; }
    }
    const a = slots[ia];
    let ib = ia, span = Infinity;
    for (let i = 0; i < slots.length; i++) {
      const d = rem(slots[i].angle_deg - a.angle_deg, 360);
      if (i !== ia && d > 0 && d < span) { ib = i; span = d; }
    }
    MIX.ia = ia;
    if (span >= 180) {
      MIX.wa = 1; MIX.ib = ia; MIX.wb = 0; MIX.stride = a.stride_m; MIX.speed = a.speed_m_s;
      return MIX;
    }
    const b = slots[ib];
    off *= RAD; span *= RAD;
    const ca = Math.sin(span - off) / Math.sin(span), cb = Math.sin(off) / Math.sin(span);
    const wa = ca / a.stride_m, wb = cb / b.stride_m, total = wa + wb;
    MIX.wa = wa / total; MIX.ib = ib; MIX.wb = wb / total;
    MIX.stride = 1 / total;
    MIX.speed = 1 / (ca / a.speed_m_s + cb / b.speed_m_s);
    return MIX;
  }

  const GAIT = { direction: 0, stride: 0, nominal: 0, weight: 0 };
  function gaitState(model, rt) {
    const c = Math.cos(-rt.body_yaw.x * RAD), s = Math.sin(-rt.body_yaw.x * RAD);
    const vx = rt.velocity[0].x, vy = rt.velocity[1].x;
    const x = vx * c + vy * s, y = vy * c - vx * s;
    const speed = Math.hypot(x, y);
    const direction = speed > 1e-6 ? Math.atan2(x, y) / RAD : 0;
    const g = clamp(rt.stance.x, 0, 1);
    const n = gaitMix(model.locomotion.normal, direction), strideN = n.stride, speedN = n.speed;
    const m = gaitMix(model.locomotion.guarded, direction);
    const nominal = speedN + (m.speed - speedN) * g;
    const f = clamp(speed / nominal, 0, 1);
    GAIT.direction = direction;
    GAIT.stride = strideN + (m.stride - strideN) * g;
    GAIT.nominal = nominal;
    GAIT.weight = f * (2 - f);
    return GAIT;
  }

  function layerCondition(when, input, buffered) {
    switch (when) {
      case 'always': return true;
      case 'block_held': return !!input.block;
      case 'block_released': return !input.block;
      case 'stance_on': return !!input.stance;
      case 'stance_off': return !input.stance;
      default: return !!buffered && buffered[0] === when;
    }
  }

  /** Step the runtime in place. Input: { move, look, block, stance, press }. */
  function advanceLayers(model, rt, input, dtIn) {
    const dt = Number.isFinite(dtIn) ? clamp(dtIn, 0, 0.1) : 0;
    const move = input.move || [0, 0], look = input.look || [0, 0];
    rt.time_s += dt;
    if (input.press) rt.buffered = [input.press, rt.time_s];
    if (rt.buffered && rt.time_s - rt.buffered[1] > model.input_buffer_s) rt.buffered = null;
    for (let i = 0; i < 4; i++) {
      const cur = rt.history[rt.history.length - 1];
      const state = model.states[cur.state];
      const local = rt.time_s - cur.enter_s;
      let enter = rt.time_s;
      let hit = (state.on || []).find((t) => local >= orZero(t.from_s) && layerCondition(t.when, input, rt.buffered));
      if (!hit && state.duration_s != null && local >= state.duration_s) {
        hit = (state.next || []).find((t) => layerCondition(t.when, input, rt.buffered));
        enter = cur.enter_s + state.duration_s;
      }
      if (!hit) break;
      if (rt.buffered && rt.buffered[0] === hit.when) rt.buffered = null;
      const blend = hit.blend_s != null ? hit.blend_s : orZero(model.states[hit.to].blend_in_s);
      rt.history.push({ state: hit.to, enter_s: enter, blend_s: Math.max(0, blend) });
    }
    for (let i = rt.history.length - 1; i >= 0; i--) {
      if (rt.time_s - rt.history[i].enter_s >= rt.history[i].blend_s) { rt.history.splice(0, i); break; }
    }
    const state = model.states[rt.history[rt.history.length - 1].state];

    const aim = model.aim;
    springStep(rt.look_yaw, look[0], aim.look_rate, dt);
    springStep(rt.look_pitch, clamp(look[1], -aim.max_pitch_down_deg, aim.max_pitch_up_deg), aim.look_rate, dt);
    const g = clamp(rt.stance.x, 0, 1);
    const len = Math.hypot(move[0], move[1]);
    let want = [0, 0];
    if (len > 1e-6) {
      const dir = Math.atan2(move[0], move[1]) / RAD;
      const vn = gaitMix(model.locomotion.normal, dir).speed, vg = gaitMix(model.locomotion.guarded, dir).speed;
      const speed = (vn + (vg - vn) * g) * Math.min(len, 1) * orOne(state.move_scale) / len;
      want = rotateYaw([move[0] * speed, move[1] * speed], rt.look_yaw.x);
    }
    for (let k = 0; k < 2; k++) {
      springStep(rt.velocity[k], want[k], model.locomotion.velocity_rate, dt);
      rt.position[k] += rt.velocity[k].x * dt;
    }
    springStep(rt.stance, orZero(state.stance), model.locomotion.stance_rate, dt);

    const off = Math.abs(rt.look_yaw.x - rt.body_yaw.x);
    if (off > aim.turn_start_deg) rt.turning = true;
    else if (off < aim.turn_stop_deg) rt.turning = false;
    const target = rt.turning || state.face_look || len > 1e-6
      ? rt.look_yaw.x
      : rt.body_yaw.x + rt.body_yaw.v / Math.max(aim.turn_rate, 1e-6);
    springStep(rt.body_yaw, target, aim.turn_rate, dt);

    const gait = gaitState(model, rt);
    const speed = Math.hypot(rt.velocity[0].x, rt.velocity[1].x);
    const shuffle = Math.min(Math.max(Math.abs(rt.body_yaw.v) / 60, Math.abs(rt.stance.v) * 0.5), 1);
    springStep(rt.step, shuffle * (1 - gait.weight), 14, dt);
    let cadence = 0;
    if (speed > 1e-4) {
      cadence = speed < gait.nominal
        ? gait.nominal / gait.stride / (2 - speed / gait.nominal)
        : speed / gait.stride;
    }
    const stepCadence = model.locomotion.step_cadence_hz * clamp(rt.step.x, 0, 1);
    rt.phase_cycles = rem(rt.phase_cycles + Math.max(cadence, stepCadence) * dt, 1);
    if (gait.weight < 1e-3 && rt.step.x < 1e-3) rt.phase_cycles = model.locomotion.start_phase_cycles;
    return rt;
  }

  // --- Flat pose passes ---
  const flatPose = (n) => ({ q: new Float64Array(n * 4), t: new Float64Array(n * 3) });

  /** out[oi] = slerp(a[ai], b[bi], t) on flat quaternions; out may alias a. */
  function slerpAt(out, oi, a, ai, b, bi, t) {
    const ax = a[ai], ay = a[ai + 1], az = a[ai + 2], aw = a[ai + 3];
    let bx = b[bi], by = b[bi + 1], bz = b[bi + 2], bw = b[bi + 3];
    let dot = ax * bx + ay * by + az * bz + aw * bw;
    if (dot < 0) { bx = -bx; by = -by; bz = -bz; bw = -bw; dot = -dot; }
    let w0 = 1 - t, w1 = t;
    if (dot <= 0.9995) {
      const theta = Math.acos(dot), sinT = Math.sin(theta);
      w0 = Math.sin((1 - t) * theta) / sinT;
      w1 = Math.sin(t * theta) / sinT;
    }
    const x = ax * w0 + bx * w1, y = ay * w0 + by * w1, z = az * w0 + bz * w1, w = aw * w0 + bw * w1;
    const len = Math.sqrt(x * x + y * y + z * z + w * w);
    out[oi] = x / len; out[oi + 1] = y / len; out[oi + 2] = z / len; out[oi + 3] = w / len;
  }
  /** out[oi] = a[ai] * b[bi], normalized; out may alias either. */
  function mulAt(out, oi, a, ai, b, bi) {
    const ax = a[ai], ay = a[ai + 1], az = a[ai + 2], aw = a[ai + 3];
    const bx = b[bi], by = b[bi + 1], bz = b[bi + 2], bw = b[bi + 3];
    const x = aw * bx + ax * bw + ay * bz - az * by, y = aw * by - ax * bz + ay * bw + az * bx;
    const z = aw * bz + ax * by - ay * bx + az * bw, w = aw * bw - ax * bx - ay * by - az * bz;
    const len = Math.sqrt(x * x + y * y + z * z + w * w);
    out[oi] = x / len; out[oi + 1] = y / len; out[oi + 2] = z / len; out[oi + 3] = w / len;
  }
  function conjAt(out, oi, a, ai) {
    out[oi] = -a[ai]; out[oi + 1] = -a[ai + 1]; out[oi + 2] = -a[ai + 2]; out[oi + 3] = a[ai + 3];
  }
  function mixAt(t, i, other, w) {
    t[i] += (other[i] - t[i]) * w; t[i + 1] += (other[i + 1] - t[i + 1]) * w; t[i + 2] += (other[i + 2] - t[i + 2]) * w;
  }
  function blendFlat(into, other, w) {
    for (let i = 0; i < into.q.length; i += 4) slerpAt(into.q, i, into.q, i, other.q, i, w);
    for (let i = 0; i < into.t.length; i += 3) mixAt(into.t, i, other.t, w);
  }

  /** Clip frames as contiguous arrays, built once per clip. */
  const FLAT = new WeakMap();
  function flatClip(clips, id) {
    const clip = clips[id];
    if (!clip) throw new Error(`missing clip '${id}'`);
    let f = FLAT.get(clip);
    if (!f) {
      const n = clip.joint_count, m = clip.frames.length;
      f = { n, m, duration: Math.max(clip.duration_s, clip.frames[m - 1].time), length: clip.duration_s,
        times: new Float64Array(m), q: new Float64Array(m * n * 4), t: new Float64Array(m * n * 3), modes: clip.frames.map((x) => x.interpolation || 'linear') };
      clip.frames.forEach((frame, i) => {
        f.times[i] = frame.time;
        for (let j = 0; j < n; j++) {
          f.q.set(frame.rotations[j], (i * n + j) * 4);
          f.t.set(frame.translations[j], (i * n + j) * 3);
        }
      });
      FLAT.set(clip, f);
    }
    return f;
  }
  function sampleFlat(f, timeS, looped, out) {
    const n4 = f.n * 4, n3 = f.n * 3, last = f.m - 1;
    const t = looped && f.duration > 0 ? rem(timeS, f.duration) : clamp(timeS, 0, f.duration);
    let hold = -1;
    if (last === 0 || t <= f.times[0] + 1e-12) hold = 0;
    else if (t >= f.times[last] - 1e-12) hold = last;
    if (hold >= 0) {
      for (let i = 0, o = hold * n4; i < n4; i++) out.q[i] = f.q[o + i];
      for (let i = 0, o = hold * n3; i < n3; i++) out.t[i] = f.t[o + i];
      return;
    }
    let lo = 0, hi = last;
    while (hi - lo > 1) { const mid = (lo + hi) >> 1; if (f.times[mid] <= t + 1e-12) lo = mid; else hi = mid; }
    const span = Math.max(1e-12, f.times[lo + 1] - f.times[lo]);
    const alpha = interpolationAlpha(f.modes[lo], clamp((t - f.times[lo]) / span, 0, 1));
    for (let i = 0, a = lo * n4; i < n4; i += 4) slerpAt(out.q, i, f.q, a + i, f.q, a + n4 + i, alpha);
    for (let i = 0, a = lo * n3; i < n3; i++) out.t[i] = f.t[a + i] + (f.t[a + n3 + i] - f.t[a + i]) * alpha;
  }

  function sampleGaitSet(set, clips, rt, gait, out, sample, travel) {
    sampleFlat(flatClip(clips, set.idle_clip_id), rt.time_s, true, out);
    const stepW = clamp(rt.step.x, 0, 1);
    if (stepW > 1e-6) {
      const f = flatClip(clips, set.step_clip_id);
      sampleFlat(f, rem(rt.phase_cycles, 1) * f.length, true, sample);
      blendFlat(out, sample, stepW);
    }
    if (gait.weight > 1e-6) {
      const { ia, ib, wb } = gaitMix(set, gait.direction);
      const a = set.slots[ia], b = set.slots[ib], fa = flatClip(clips, a.clip_id);
      sampleFlat(fa, rem(rt.phase_cycles + orZero(a.phase_offset_cycles), 1) * fa.length, true, travel);
      if (wb > 1e-9) {
        const fb = flatClip(clips, b.clip_id);
        sampleFlat(fb, rem(rt.phase_cycles + orZero(b.phase_offset_cycles), 1) * fb.length, true, sample);
        blendFlat(travel, sample, wb);
      }
      blendFlat(out, travel, gait.weight);
    }
  }

  /** Local rotation that applies one carriage turn: premultiply the joint's own.
   *  `bind` is the joint's bind orientation in actor space. */
  function carriageTurn(arm, bind, weight, look) {
    const out = arm.out_deg + (arm.look_out_deg || 0) * (look || 0);
    const turn = quatAxisAngle(arm.axis, out * weight * RAD);
    return quatMul(quatInv(bind), quatMul(turn, bind));
  }
  /** How far a look has gone towards its limits: 0 ahead, 1 at any edge. */
  function lookAmount(aim, yawDeg, pitchDeg) {
    const part = (v, max) => (max > 0 ? v / max : 0);
    const y = part(yawDeg, aim.max_yaw_deg), p = part(pitchDeg, pitchDeg > 0 ? aim.max_pitch_up_deg : aim.max_pitch_down_deg);
    return Math.min(y * y + p * p, 1);
  }
  /** Hold the arms of flat pose `q` away from the body. */
  function carryArms(work, arms, prepared, weight, q, look) {
    if (weight <= 0 || !arms) return;
    arms.forEach((arm, i) => {
      const { joint, bind } = prepared[i];
      work.tmp.set(carriageTurn(arm, bind, weight, look));
      mulAt(q, joint * 4, work.tmp, 0, q, joint * 4);
    });
  }

  /** Prepared masks and buffers. `skeleton`: { joints, parents,
   *  bind_local_rotations }. Rebuild after editing masks, layer order or aim
   *  bones; layer weights and aim numbers are read live. */
  function layerWork(model, skeleton) {
    const n = skeleton.joints.length;
    const order = [];
    model.layers.forEach((l, layer) => {
      if (l.kind !== 'override' && l.kind !== 'additive') return;
      const mask = layerMask(model, l, skeleton.joints);
      const joints = Uint16Array.from(mask.keys()).filter((j) => mask[j] > 0);
      order.push({ layer, additive: l.kind === 'additive', joints, weights: Float64Array.from(joints, (j) => mask[j]) });
    });
    order.sort((a, b) => {
      const x = model.layers[a.layer], y = model.layers[b.layer];
      return x.priority - y.priority || (x.id < y.id ? -1 : x.id > y.id ? 1 : 0);
    });
    const bindWorld = (j) => {
      let q = skeleton.bind_local_rotations[j];
      for (let p = skeleton.parents[j]; p != null && p >= 0; p = skeleton.parents[p]) q = quatMul(skeleton.bind_local_rotations[p], q);
      return q;
    };
    const boneOf = skeleton.joints.map((name) => model.aim.bones.findIndex((b) => b.joint === name));
    const wanted = new Set();
    boneOf.forEach((bone, j) => {
      for (let at = bone < 0 ? null : j; at != null && at >= 0; at = skeleton.parents[at]) wanted.add(at);
    });
    const path = [...wanted].sort((a, b) => a - b);
    const m = path.length;
    const prepare = (arms) => (arms || []).map((a) => {
      const joint = skeleton.joints.indexOf(a.joint);
      return { joint, bind: bindWorld(joint) };
    });
    return {
      n, order,
      carriage: prepare(model.arm_carriage && model.arm_carriage.arms),
      guard: prepare(model.arm_carriage && model.arm_carriage.guard),
      aimPath: path.map((joint) => {
        const bone = boneOf[joint], p = skeleton.parents[joint];
        const scale = bone >= 0 ? model.aim.bones[bone].scale_by_layer : null;
        return { joint, parent: p == null ? -1 : path.indexOf(p), bone, scale: scale ? model.layers.findIndex((l) => l.id === scale) : -1 };
      }),
      bind: Float64Array.from(skeleton.bind_local_rotations.flat()),
      before: new Float64Array(m * 4), after: new Float64Array(m * 4), total: new Float64Array(m * 2), tmp: new Float64Array(16),
      base: flatPose(n), target: flatPose(n), sample: flatPose(n), travel: flatPose(n),
      // Results of the last `evaluateLayers`.
      pose: flatPose(n),
      claims: new Int32Array(n),
      activity: new Float64Array(model.layers.length),
      aim: model.aim.bones.map(() => ({ joint: 0, yaw_deg: 0, pitch_deg: 0, total_yaw_deg: 0, total_pitch_deg: 0, clamped: false })),
      aimCount: 0,
      frame: { aim_yaw_deg: 0, aim_pitch_deg: 0, aim_weight: 0, state_time_s: 0, travel_direction_deg: 0, stride_m: 0, stride_weight: 0 },
    };
  }

  /** Evaluate runtime `rt` into `work`. */
  function evaluateLayers(work, model, clips, rt) {
    const gait = gaitState(model, rt);
    const g = clamp(rt.stance.x, 0, 1);
    const loco = model.locomotion;
    if (g <= 1 - 1e-6) {
      sampleGaitSet(loco.normal, clips, rt, gait, work.base, work.sample, work.travel);
      if (g > 1e-6) {
        sampleGaitSet(loco.guarded, clips, rt, gait, work.target, work.sample, work.travel);
        blendFlat(work.base, work.target, g);
      }
    } else sampleGaitSet(loco.guarded, clips, rt, gait, work.base, work.sample, work.travel);

    const { claims, activity } = work;
    claims.fill(-1);
    activity.fill(0);
    const carried = model.layers.findIndex((l) => l.kind === 'carriage' && l.enabled !== false);
    const limit = model.aim.max_yaw_deg;
    const yaw = clamp(rt.look_yaw.x - rt.body_yaw.x, -limit, limit), pitch = rt.look_pitch.x;
    const look = lookAmount(model.aim, yaw, pitch), turns = model.arm_carriage || {};
    let carry = 0;
    if (carried >= 0) {
      carry = clamp(orOne(model.layers[carried].weight), 0, 1);
      activity[carried] = carry * (1 - g);
      carryArms(work, turns.arms, work.carriage, carry * (1 - g), work.base.q, look);
      carryArms(work, turns.guard, work.guard, carry * g, work.base.q, look);
    }
    let aimWeight = 0;
    for (let k = 0; k < rt.history.length; k++) {
      const entered = rt.history[k], state = model.states[entered.state];
      const local = Math.max(0, rt.time_s - entered.enter_s);
      const alpha = k === 0 || entered.blend_s <= 0 ? 1 : smoothstep(local / entered.blend_s);
      const newest = k + 1 === rt.history.length;
      const out = work.target, s = work.sample;
      out.q.set(work.base.q); out.t.set(work.base.t);
      for (const prepared of work.order) {
        const layer = model.layers[prepared.layer];
        const track = layer.enabled !== false && state.tracks ? state.tracks[layer.id] : null;
        const w = track ? clamp(orOne(track.weight) * orOne(layer.weight), 0, 1) : 0;
        activity[prepared.layer] += (w - activity[prepared.layer]) * alpha;
        if (!track || w <= 1e-9) continue;
        sampleFlat(flatClip(clips, track.clip_id), local, state.duration_s == null, s);
        if (!prepared.additive) carryArms(work, turns.guard, work.guard, carry * orZero(track.guard_carry), s.q, look);
        const { joints, weights } = prepared;
        for (let i = 0; i < joints.length; i++) {
          const j = joints[i], mw = weights[i] * w;
          if (prepared.additive) {
            slerpAt(work.tmp, 0, IDENTITY_Q, 0, s.q, j * 4, mw);
            mulAt(out.q, j * 4, out.q, j * 4, work.tmp, 0);
          } else {
            slerpAt(out.q, j * 4, out.q, j * 4, s.q, j * 4, mw);
            mixAt(out.t, j * 3, s.t, mw);
          }
          if (newest) claims[j] = prepared.layer;
        }
      }
      aimWeight += (orOne(state.aim_weight) - aimWeight) * alpha;
      if (alpha >= 1) { work.target = work.pose; work.pose = out; } else blendFlat(work.pose, out, alpha);
    }

    for (let i = 0; i < model.layers.length; i++) {
      const l = model.layers[i];
      if (l.kind === 'base') activity[i] = 1;
      else if (l.kind === 'aim') {
        aimWeight *= l.enabled !== false ? orOne(l.weight) : 0;
        activity[i] = aimWeight;
      }
    }
    applyAim(work, model.aim, yaw * aimWeight, pitch * aimWeight);
    const f = work.frame;
    f.aim_yaw_deg = yaw; f.aim_pitch_deg = pitch; f.aim_weight = aimWeight;
    f.state_time_s = rt.time_s - rt.history[rt.history.length - 1].enter_s;
    f.travel_direction_deg = gait.direction; f.stride_m = gait.stride; f.stride_weight = gait.weight;
    return work;
  }

  /** Spread look yaw (right) and pitch (up) over the configured bones. */
  function applyAim(work, cfg, yawDeg, pitchDeg) {
    work.aimCount = 0;
    if (Math.abs(yawDeg) < 1e-9 && Math.abs(pitchDeg) < 1e-9) return;
    const { aimPath, bind, before, after, total, tmp } = work, q = work.pose.q;
    for (let i = 0; i < aimPath.length; i++) {
      const { joint, parent, bone, scale } = aimPath[i];
      const at = i * 4, up = parent * 4, jq = joint * 4;
      mulAt(tmp, 0, bind, jq, q, jq);
      if (parent < 0) for (let c = 0; c < 4; c++) before[at + c] = tmp[c];
      else mulAt(before, at, before, up, tmp, 0);
      const yaw0 = parent < 0 ? 0 : total[parent * 2], pitch0 = parent < 0 ? 0 : total[parent * 2 + 1];
      if (bone < 0) {
        if (parent < 0) for (let c = 0; c < 4; c++) after[at + c] = tmp[c];
        else mulAt(after, at, after, up, tmp, 0);
        total[i * 2] = yaw0; total[i * 2 + 1] = pitch0;
        continue;
      }
      const b = cfg.bones[bone], k = scale < 0 ? 1 : work.activity[scale];
      const rawYaw = yawDeg * b.yaw * k, rawPitch = pitchDeg * (pitchDeg < 0 && b.pitch_down != null ? b.pitch_down : b.pitch) * k;
      const yaw = clamp(rawYaw, -b.max_yaw_deg, b.max_yaw_deg), pitch = clamp(rawPitch, -b.max_pitch_deg, b.max_pitch_deg);
      const sumYaw = yaw0 + yaw, sumPitch = pitch0 + pitch;
      total[i * 2] = sumYaw; total[i * 2 + 1] = sumPitch;
      // Rz(-yaw) * Rx(pitch), written out.
      const hy = -sumYaw * RAD * 0.5, hp = sumPitch * RAD * 0.5;
      const sy = Math.sin(hy), cy = Math.cos(hy), sp = Math.sin(hp), cp = Math.cos(hp);
      tmp[4] = cy * sp; tmp[5] = sy * sp; tmp[6] = sy * cp; tmp[7] = cy * cp;
      mulAt(after, at, tmp, 4, before, at);
      if (parent < 0) for (let c = 0; c < 4; c++) tmp[8 + c] = after[at + c];
      else { conjAt(tmp, 12, after, up); mulAt(tmp, 8, tmp, 12, after, at); }
      conjAt(tmp, 12, bind, jq);
      mulAt(q, jq, tmp, 12, tmp, 8);
      const o = work.aim[work.aimCount++];
      o.joint = joint; o.yaw_deg = yaw; o.pitch_deg = pitch; o.total_yaw_deg = sumYaw; o.total_pitch_deg = sumPitch;
      o.clamped = yaw !== rawYaw || pitch !== rawPitch;
    }
  }

  function sequenceInput(seq, step, movement) {
    const input = { move: [0, 0], look: [0, 0], block: false, stance: false, press: null };
    for (const key of seq.keys) {
      const at = Math.round(key.t / SEQUENCE_DT);
      if (at > step) continue;
      if (key.block != null) input.block = key.block;
      if (key.stance != null) input.stance = key.stance;
      if (key.move) input.move = key.move;
      if (key.look) input.look = key.look;
      if (at === step && key.press) input.press = key.press;
    }
    if (movement) input.move = movement;
    return input;
  }

  /** Replay a scripted sequence from its start to `timeS`. */
  function runSequence(model, seq, movement, timeS) {
    const rt = layerRuntime(model);
    const steps = Math.round(clamp(timeS, 0, seq.duration_s) / SEQUENCE_DT);
    for (let step = 0; step < steps; step++) advanceLayers(model, rt, sequenceInput(seq, step, movement), SEQUENCE_DT);
    return rt;
  }

  return {
    SEQUENCE_DT, lookAmount, layerMask, layerRuntime, advanceLayers, layerWork, evaluateLayers, carriageTurn, carryArms, applyAim, sampleFlat, flatClip, sequenceInput, runSequence,
    IDENTITY_Q, quatNormalize, quatMul, quatSlerp, smoothstep, timelineTime, sampleClip,
    compose, applySolvedTurns, applyClaimAwareConstraint, quatInv, quatAxisAngle, quatRotationBetween,
    applyWorldDeltaToLocal, aimYawPitch, worldAimQuat, twoBoneIk,
    directionalVelocityAt, directionalInputVelocityAt, directionalRawVelocityAtTime, directionalDistanceAt,
    directionalWeightsFromSlots, integrateSpeed, actorLocalToWorldXY, actorWorldToLocalXY,
    interpolationAlpha, quatFromEulerDegXYZ, shortestQuat, quatAngleDeg, rotateVecByQuat,
    clampQuatAngle, quatFromAxes, validateRetimePoints, retimeSample, retimeToSource, sourceToRetime,
    collisionRotateVec, collisionComposeTransform, collisionTransformPoint, collisionShapesIntersect,
    collisionMotionBetween, collisionShapeSegmentEndpoints, targetMannequinShapes,
  };
});
