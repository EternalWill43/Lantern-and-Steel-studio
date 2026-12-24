// Replays Rust poses with extra arm turns through the browser's compose.
// Usage: node clip_turns_parity.js <pose_compose.js> <cases.json>
'use strict';
const fs = require('fs');
const path = require('path');
const Q = require(path.resolve(process.argv[2]));
const { config, clips, attack, samples } = JSON.parse(fs.readFileSync(process.argv[3], 'utf8'));

let worst = 0;
for (const s of samples) {
  const q = Q.compose(config, clips, s.t).pose.rotations;
  Q.applySolvedTurns(config, attack, s.t, s.weight, q);
  s.rotations.flat().forEach((v, i) => {
    const d = Math.abs(q[i >> 2][i & 3] - v);
    if (!(d < 1e-6)) throw new Error(`t ${s.t} joint ${i >> 2}: ${q[i >> 2][i & 3]} (js) vs ${v} (rust)`);
    worst = Math.max(worst, d);
  });
}
console.log(`${samples.length} turned poses match; largest difference ${worst}`);
