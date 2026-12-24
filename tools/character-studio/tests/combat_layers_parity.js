// Replays Rust reference cases through the browser's pose_compose.js.
// Usage: node combat_layers_parity.js <pose_compose.js> <cases.json>
'use strict';
const fs = require('fs');
const path = require('path');
const Q = require(path.resolve(process.argv[2]));
const { model, clips, skeleton, cases } = JSON.parse(fs.readFileSync(process.argv[3], 'utf8'));

const work = Q.layerWork(model, skeleton);
const worst = { rotation: 0, translation: 0, runtime: 0, frame: 0, aim: 0 };
let samples = 0;
const track = (key, a, b, where) => {
  const d = Math.abs(a - b);
  if (!(d < 1e-6)) throw new Error(`${where}: ${key} ${a} (js) vs ${b} (rust)`);
  worst[key] = Math.max(worst[key], d);
};
/** Compare every number of the Rust runtime with the JS one. */
function compare(js, rust, where) {
  if (typeof rust === 'number') return track('runtime', js, rust, where);
  if (rust && typeof rust === 'object') {
    for (const k of Object.keys(rust)) compare(js[k], rust[k], `${where}.${k}`);
    return undefined;
  }
  if (js !== rust) throw new Error(`${where}: ${js} (js) vs ${rust} (rust)`);
  return undefined;
}
for (const c of cases) {
  const seq = model.sequences.find((s) => s.id === c.expected.sequence_id);
  for (const s of c.expected.samples) {
    const where = `${seq.id} move ${JSON.stringify(c.move)} t ${s.t.toFixed(3)}`;
    const rt = Q.runSequence(model, seq, c.move, s.t);
    compare(rt, s.runtime, where);
    Q.evaluateLayers(work, model, clips, rt);
    s.pose.rotations.flat().forEach((v, i) => track('rotation', work.pose.q[i], v, `${where} joint ${i >> 2}`));
    s.pose.translations.flat().forEach((v, i) => track('translation', work.pose.t[i], v, where));
    s.claims.forEach((v, i) => { if (work.claims[i] !== v) throw new Error(`${where}: claim ${i}`); });
    s.activity.forEach((v, i) => track('frame', work.activity[i], v, where));
    for (const k of Object.keys(s.frame)) track('frame', work.frame[k], s.frame[k], `${where} ${k}`);
    if (work.aimCount !== s.aim.length) throw new Error(`${where}: aim bones`);
    s.aim.forEach((a, i) => track('aim', work.aim[i].total_yaw_deg, a.total_yaw_deg, where));
    samples++;
  }
}
console.log(`${samples} poses match; largest differences ${JSON.stringify(worst)}`);
