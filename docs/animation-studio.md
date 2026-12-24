# Animation Studio — layered character motion

> **Native 3D integration notice (2026-12-19):** D42 approves native real-time
> 3D characters in the Vulkan client and supersedes the earlier "no
> renderer/runtime implementation" boundary for the staged R3D programme. This
> document remains the technical Animation Studio design/evidence record; no
> runtime adoption or new artwork is claimed by R3D-0/R3D-1.


Design handoff, 2026-12-19. Owner approved documentation of a dedicated
animation section in Character Studio after discussing layered player and NPC
motion. See [D33](design-decisions.md#character-studio),
[editor Phase E](character-studio-prototype.md#5-staged-implementation-do-not-attempt-everything-at-once),
and [LAS Humanoid v1](humanoid-rig-standard.md). This is not an implementation
report or approval to change the production renderer, combat or movement.
Dark and Darker inspired the discussion; its actual animation graph is unknown.

## Combat layers, mouse look and the action library (2026-12-24)

This is the working model for "legs do one thing, arms do another, the mouse
turns the upper body". It lives beside the timeline workflow described in the
rest of this document and changes none of its data. Numbers below come from the
shipped JSON; edit that, not this page.

Open `/animation-studio` and press **Enter mouse-look preview**.

| Input | Does |
|---|---|
| Click the viewport | Captures the mouse. Esc releases it. If capture is refused, dragging turns the view. |
| Mouse | Look: spine, neck, head and part of the arms |
| W A S D | Move relative to the look |
| Left click or 1 | Light swing; again during the swing chains the backhand |
| Shift + left click or 2 | Heavy overhead |
| 3 | Thrust; from behind the shield when blocking |
| Right mouse or F, held | Block |
| 4, 5, 6 | Shield bash, parry, take a hit on the shield |
| C | Combat stance on or off |

The panel shows which layer drives each body region, and lets you turn layers
off, change weights and masks, edit the aim shares and limits, play and scrub
the scripted sequences, preview single clips, and edit the whole model as JSON.
A model that fails validation is not applied and the previous one keeps running.
Edits live in the page; **Download** saves them as JSON.

### Files

| File | Holds |
|---|---|
| `tools/character-studio/assets/animations/combat_layers_v1.json` | Regions, layers, aim, gait sets, states, sequences |
| `tools/character-studio/assets/animations/combat_action_library_v1.json` | Poses, actions, stances, gaits, joint limits |
| `crates/pose-compose/src/layers.rs` | Runtime: state machine, gait clock, composition, aim |
| `tools/character-studio/web/pose_compose.js` | The same runtime in the browser |
| `tools/character-studio/src/action_library.rs` | Bakes the action recipe into clips |
| `tools/character-studio/web/combat_layers.js` | The panel |

### Layers

Composed in priority order, lowest first:

| Layer | Kind | Priority | Bones | Source |
|---|---|---|---|---|
| `locomotion` | base | 0 | whole body; sole owner of root, pelvis and legs | Gait clock and travel direction |
| `torso` | additive | 20 | spine, neck, head | Action clip, added to the gait's own torso motion |
| `off_hand` | override | 30 | left arm and hand | Action clip |
| `main_hand` | override | 40 | right arm and hand | Action clip |
| `aim` | aim | 50 | spine, neck, head, share of the upper arms | Mouse |

- Regions partition all 66 joints. A layer's mask is its region weights plus
  optional per-joint overrides.
- Every clip declares the layers it `drives`. A state that puts a clip on a layer
  it does not declare fails validation. The shield clips (`act_block_*`,
  `act_shield_bash`, `act_parry`) do not drive the sword arm, so the sword arm
  keeps its own clip while they play.
- A state with no track on a layer leaves that layer to the gait. `relaxed` has
  no tracks at all, so the walk's own arm swing shows.
- `weight` scales a layer from 0 to 1; `enabled` removes it.

### States and transitions

A state names one clip per action layer, its duration, how fast it fades in, how
much it slows walking (`move_scale`), how much aim it keeps (`aim_weight`) and
whether the feet turn to the look (`face_look`). `on` lists what may interrupt it
and from when; `next` says where it goes when its time is up.

A transition crossfades from the complete pose of the previous state to the
complete pose of the next, so arms never pass through the walk's arm pose on the
way. Presses are buffered (`input_buffer_s`) and taken at the first moment the
state allows. Walking is a separate clock and never restarts for an action.

The block and swing example, `block_swing_recover`:

| State | Length | Shield arm | Sword arm |
|---|---|---|---|
| `guard` | loop | `act_guard_idle` | `act_guard_idle` |
| `block_raise` | 0.24 s | `act_block_raise` | `act_guard_idle` |
| `block_hold` | while held | `act_block_hold` | `act_guard_idle` |
| `open_light` | 0.18 s | `act_shield_open`: shield drops to the hip | `act_shield_open`: sword starts back |
| `swing_light_1` | 0.70 s | stays low, starts back up | cut from right to left |
| `guard` | loop | back up | back up |

If block is still held when the swing ends, the shield goes straight back up
(`block_swing_reblock`). Releasing block without attacking plays `block_lower`.
Attacking in the same moment as letting go, or just after, still goes through
`open_light`, so the shield always clears first.
Each sequence can be played standing or while moving in any direction.

### How the mouse reaches the bones

1. **Pixels to look.** `look_yaw += dx * 0.12°`, `look_pitch -= dy * 0.12°`
   (`sensitivity_deg_per_px`, `invert_pitch`). Right and up are positive. Pitch
   is clamped to +60° / −55°. A critically damped spring (`look_rate` 30/s)
   smooths both.
2. **Look to feet.** Only the difference between the look and the feet goes to
   the spine. Standing, the feet stay put until that passes 52°
   (`turn_start_deg`), then step round until it is under 4°. While moving, or in
   a state with `face_look`, they follow the look all the time. The difference
   is clamped to ±75°.
3. **Feet to bones.** Each bone takes a share, clamped by its own limit. Shares
   add up along the chain, so the head ends on the look:

   | Bone | Yaw share | Yaw limit | Pitch share | Pitch limit |
   |---|---|---|---|---|
   | Spine | 0.15 | 14° | 0.10 | 8° |
   | Spine1 | 0.20 | 17° | 0.15 | 11° |
   | Spine2 | 0.25 | 21° | 0.20 | 14° |
   | Neck | 0.15 | 14° | 0.20 | 14° |
   | Head | 0.25 | 22° | 0.35 | 24° |
   | LeftArm, RightArm | 0 | – | 0.40 | 26° |

   The arms hang off Spine2, which carries only 0.45 of the pitch. Their extra
   0.40 keeps shield and sword level with the look, and it scales with the
   activity of that arm's layer, so an arm that is just swinging with the walk is
   left alone.
4. **Order.** Aim runs last, in actor space: yaw about the body's vertical, then
   pitch about its right axis. It turns the finished pose, so a swing follows the
   view up, down and sideways. Pelvis and legs are not in the list and never
   move. With the look centred the pose is unchanged to the bit.

The state's `aim_weight` and the `aim` layer weight scale the whole effect.

### Walking

Two gait sets with eight directions each, plus an idle and a step on the spot for
turning. `normal` uses the existing tracked Mixamo walk (with the arm carriage
below added on top) for straight forward and original clips for the rest. `guarded` is a lower, wider stance with
shorter steps that keep the lead foot in front: about half the normal speed
forward and 80–85% of it sideways. `stance`
blends between them on a spring over a shared foot phase, so the change happens
mid-stride. Neighbouring directions blend by angle.

### Arms clear of the body

The stored walk swings the hands through the hips of most bodies, and the stored
attack brings the bare right arm through the head. Both are corrected on top of
the clip. The stored files are never changed.

* **Arm carriage** (walks). The `arm_carriage` layer turns each upper arm outward
  by one fixed angle for a given body and outfit, so the swing, its timing and the
  loop stay exactly as recorded. The angle is the smallest that leaves
  `skin_clearance_mm` between arm and body and `gear_clearance_mm` between worn
  pieces, in every sample of every normal gait. Looking far to the side twists the
  chest into the arms, so `look_out_deg` adds a little more as the look nears its
  limit.
* **Guard carriage** (guard, block and guarded gaits). `arm_carriage.guard` turns the
  raised arms away from the body the same way, about its own axis, up to `max_guard_deg`.
  It is zero unless the body or outfit is bulky enough to need it. A state's track opts in
  with `guard_carry`; a swing leaves the sword arm alone.
* **Arm clearance** (attack). The right upper arm turns away from the head only
  around the moments it needs to, easing over 0.2 s.

Only the upper arm joints turn. Clavicles, spine, legs and feet are untouched, so
shoulders do not hunch and feet do not slide.

| Body, no outfit | Carriage left, right | Attack, right arm |
|---|---:|---:|
| Owner | 2.6°, 5.1° | 13.0° |
| Female presets | 5.3°, 6.8° | 5.9° (human), 9.7° (dark elf) |
| Male presets | 1.0°, 5.2° | 26.1° (human), 27.4° (dark elf) |
| Heavy female | 6.0°, 7.5° | 5.9° |
| Heavy female in plate | 11.6°, 8.6° | 11.0° |

The shield arm in guard turns by 0° on the owner and male bodies in plate, up to 3.3° on
the female and 6.8° on the heavy female body, including the part added by looking.

**In Animation Studio** this is on by default. The timeline adds the turns when it
samples a walk or `authored_sword_attack_v1`. Untick **Arms clear of body** to play
the clips as stored; editing a clip always shows it as stored. `POST
/api/studio/arm-clearance` measures the angles once per change of body (about
2 s), never per frame. They are sized on the bare body, not on the page's own loose
blouse and hair, and the timeline does not steer the sword or shield clear.
Runtime and exported configurations carry the turns as `clip_turns`.

The code is `src/arm_carriage.rs` (measuring) and `src/motion_set.rs` (which clips),
with the turn itself in `crates/pose-compose` and mirrored in `pose_compose.js`.

### Clip library

All clips except the forward walk are original, solved from the recipe with
two-bone IK. No mocap or game data is involved.

| Group | Clips |
|---|---|
| Guard and block | `act_guard_idle`, `act_block_raise`, `act_block_hold`, `act_block_lower`, `act_shield_open` |
| Shield attacks | `act_shield_bash`, `act_parry` |
| Sword attacks | `act_swing_light_1` (right to left), `act_swing_light_2` (left to right), `act_swing_heavy` (overhead), `act_thrust` |
| Reactions | `act_block_hit` |
| Normal walk | `loco_idle_relaxed`, `loco_step_relaxed`, `loco_walk_{forward_right,right,back_right,back,back_left,left,forward_left}`, and `mixamo_walking__in_place` |
| Guarded walk | `loco_guard_{idle,step,forward,forward_right,right,back_right,back,back_left,left,forward_left}` |

Sequences: `block_swing_recover`, `block_swing_reblock`, `block_hit_riposte`,
`bash_combo`, `parry_heavy`, `stance_shift`, `look_sweep`.

To add an action: add its poses and keys to the library recipe with the layers it
drives, add a state that uses it, and add an `on` entry to the states that may
start it. Any press name works in sequences; for a key, add it to `KEYS` in
`combat_layers.js`.

For contact sweeps and export, `action_library::build_combat_clips(pack, fitted,
carriage, apply_grip)` returns the library as full-body `FighterClip`s, the type
`fighter::build_character_clips` returns: every gait cycle, then every sequence
as `seq_<id>`. Together they play every action clip. Equipment Studio lists, fits
against and sweeps them; see [Clips and the arms](procedural-tailoring.md#clips-and-the-arms).

### API

| Route | Use |
|---|---|
| `GET /api/studio/layers` | Model, baked clips, declarations, skeleton, limits. Fetched once when the preview opens. |
| `POST /api/studio/layers/validate` | Model in, `{"errors": []}` out |
| `POST /api/studio/arm-clearance` | `{state}` to the arm turns for that body. Once per body change. |
| `POST /api/studio/layers/simulate` | `{sequence_id, times_s, move?, model?}` to reference poses from Rust |

Nothing is requested per frame. Composing one frame takes about 16 µs in Rust and
25 µs in JavaScript (node) on the development PC, without skinning, and reuses its
buffers.

### Checks

`cargo test -p character-studio --test clip_sweep` covers the arm turns: no contact
on seven bodies, small and smooth turns, unchanged sources, and Rust/JavaScript
parity of turned clips.

`cargo test -p character-studio --test combat_layers` covers masks, declarations,
validation, determinism, joint limits, loop seams, foot contact, aim identity and
clamps, joint speed across every transition, the block and swing order, and
Rust/JavaScript parity (needs `node`; says so when it is missing).

`art/lab/character-studio/tools/combat_layers_verify.js` drives the page in a
headless browser with real mouse and key events and writes screenshots and pose
sheets. It needs a running Studio, Node 22+ and `CHROME` set to a Chromium
browser.

### Known gaps

- Nobody has judged how this feels to play. Poses were reviewed as stills only.
- Capturing the mouse was not tested, because a headless browser has no window to
  capture it in. Dragging was.
- No clip is checked for sword, shield and body passing through each other.
- The tracked forward walk slides its planted foot by about 0.17 m/s at its
  nominal speed. The guarded gaits stay under 0.06 m/s.
- In the relaxed stance the arms are the walk's own, so the sword swings with the
  stride. There is no relaxed armed carry yet.
- Feet are flat-ground only. There are no runs, jumps, rolls, two-handed or bow
  actions, and no hit reaction without the shield.
- Timings are animation lengths, not combat rules. Nothing here decides hits,
  stamina or damage.

## Owner direction and boundaries

- A dedicated, focused animation workspace rather than Blender's general-purpose
  UI; retain existing Character Studio anatomy, rig and equipment foundations.
- Full-body locomotion frames/clips form the base (including natural arm swing).
  A separate upper-body section can override the relevant bones without
  restarting the gait. Occasional actions, e.g. a committed greatsword swing,
  can override more of the skeleton or the whole body.
- A movable point of focus in the viewport attracts the character's attention
  while the animation plays.
- Use the same composition concepts for players and NPCs. Examples from the
  owner: a walking woman reaches behind her head to touch her hair; a goblin
  watches the player and follows an incoming weapon with its raised shield
  rather than staring emotionlessly into the player's eyes.
- Owner suggested possibly restricting Mixamo walking to non-hostile NPCs.
  This is a candidate, not a ban on Mixamo or a decided combat gait library.

The remaining details below are WebChat design proposals for review and testing.
Do not mistake them for approved gameplay rules, fixed priorities, measured FPS
or an implementation mandate. Existing D30–D32 capture, reference-bind and
retargeting rules remain; D42 now supersedes D03's 2D-only rule and the production sprite strategy; the legacy sprite path remains selectable fallback and this document's technical evidence is unchanged.
The owner authorized documentation, not code changes.

## Workspace

One browser workspace with the fitted character and equipment in a 3D viewport,
orbit/zoom, floor, optional skeleton/contact visualization, a simple animation
library and layered timeline. Keep ordinary workflows accessible without
requiring Blender expertise. Do not require Blender at runtime; offline parity
checks and external source preparation remain allowed under the existing plan.

Suggested panels:

| Panel | Purpose |
|---|---|
| Locomotion | Select or edit full-body idle, forward/backward walk/run, lateral movement, crouch, jump, landing and specialized gaits. |
| Upper body | Select or author masked gestures, shield guard, attacks, casting, equipment carry and other actions. |
| Attention | Drag a 3D target; preview eyes/head/neck/spine response, limits and smoothing. |
| Overrides | Review partial/full-body action claims, priority, interruption and recovery. |
| Timeline and viewport | Play, pause, scrub, loop, solo/mute tracks, preview composite pose, inspect bone influence and contact. |
| Export | Preserve source clips and configuration, validate rig compatibility, preview baked directional sprites or export approved offline assets. |

Candidate authoring tools: select a bone or semantic region directly, pose using
FK or IK, insert/update keyframes, inspect local transforms, choose interpolation,
edit masks/transition envelopes, save reusable clip and mask presets, undo/redo,
and inspect looping endpoints. Use full-resolution source clips independently
of the final sprite sample count. Keep gestures independently timed. A loop
does not store a duplicated endpoint as an extra visible frame.

## Animation composition

A shared pose evaluator is proposed as a reusable Rust library, independent of
browser UI, AI, networking and graphics. Both the offline baker and any future
runtime evaluator should consume the same source definitions where practical.
A player controller and NPC AI supply intent, not bespoke animation code.
Do not assume all creatures are humanoid; the existing
[puppet contract](puppet-rig.md) covers arbitrary hierarchies. Start this
experiment with the verified LAS Humanoid v1 reference, not a new rig.

Suggested inputs: rig/rest pose, locomotion clip or blend weights and phase,
equipment/posture, active action clips with masks/weights/priorities,
attention and hand targets, constraint configuration and elapsed tick/time.
Separate animation travel from physics; existing simulation owns movement.
Use source-derived fitted rest transforms, semantic bone aliases and
existing sockets. Evaluate ground gait phase from distance and stride length
where applicable; time-driven gestures and other actions have separate clocks.
Keep contact phase coherent across locomotion transitions.

Suggested evaluation order (subject to evidence):

1. Full-body base locomotion with appropriate directional footwork.
2. Equipment posture and masked action layers, blending local transforms
   (normalized quaternion interpolation for rotations; explicit additive
   reference pose for deltas). A mask controls local joint influence; parent
   motion still propagates down the hierarchy.
3. Procedural attention/aim and hand targets on permitted bones only.
4. Exclusive or high-priority action claims; constraints must honor these
   claims instead of undoing an attack or forced reaction.
5. Final hierarchy transforms, approved IK/contact corrections, attachment
   sockets and skinning or offline sprite baking.

Implementation may resolve claims before pose evaluation and use a different
internal order if output semantics agree. Avoid repeatedly solving an entire
skeleton for each layer. Bone priority is per claimed joint/region, not a
global clip switch. Zero mask weight preserves the underlying local pose;
full weight can replace it, with blend envelopes and joint limits. Define
deterministic tie-breaking, exclusive claims, blend duration, interruption,
additive versus override behavior, and whether a lower-priority clip continues,
pauses or cancels. Partial gestures must not reset locomotion phase. A full-body
override may suspend it and require a contact-aware recovery.

Illustrative priorities, not locked numbers: locomotion 0, passive posture 10,
incidental gesture 20, attention 30, combat 40, forced reaction 50, exclusive
action 60. Actual priorities should be data, with explicit masks and tests.
A head turn can coexist with a hair gesture unless the action claims the head;
the shield arm must not be overwritten by an incompatible incidental gesture.
A hair-touch gesture may require a hand target relative to the head to keep
contact on differing proportions and during head motion. Avoid broken shoulders,
hand penetration, foot sliding and unnatural spine seams; use dedicated
full-body clips when layered output fails.

## Focus and procedural attention

A draggable world-space target (with an axis gizmo and depth control) in the
preview is independent of the camera/orbit point and movement heading. Allow
placing it in front, to either side, above/below and behind the character.
Preview while walking, idle or guarding, and allow enabling/disabling it.
Define attention profiles for eyes only, head/eyes, or upper-body participation
where compatible with the active action. Distribute rotations across semantic
joints in actor-local/rest-aware space. Use anatomical limits, smoothing,
reaction timing, a tolerance/dead zone, neutral return and sensible behavior
when the target leaves the allowed cone or coincides with the joint.

Attention is not identical to aim, body orientation or shield placement.
Implemented separate world targets: gaze, body facing, shield intercept
direction and weapon/hand IK, plus an optional shared-target convenience that
mirrors all four and releases back to independent targets when disabled.
Actor facing is a separate rigid world transform about the actor origin
(`Rz(-yaw)`, canonical `+Y` forward, `0°` = +Y, `90°` = +X) applied after
FK/skinning rather than folded into anatomical bone rotations, so local
composed rotations stay invariant and root motion/equipment/collision shapes
rotate exactly once while world targets and the target mannequin remain in
world space. Three selectable preview behaviors: `gaze_only` (existing
independent attention, actor facing unchanged), `target_facing` (default
interactive combat; horizontal actor yaw toward body-facing target while WASD
velocity stays actor-local) and `travel_facing` (actor yaw follows world
movement input; gait converts to actor-local via `movement_frame: "world"` and
`actor_yaw_deg`, while gaze stays independent). Turning supports immediate
player-like yaw and rate-limited smooth NPC turning on the shortest 360° arc
using explicit `previous_yaw_deg`/`turn_dt_s` frame state (interactive loop and
export advance it deterministically); gait phase is never reset by turning.
Coincident body targets (`horizontal distance < 1e-4 m`) and target loss
(`body_facing_target: null`) are flagged and fall back to base yaw; full-body
action claims still win/suspend locomotion, and upper-body actions continue
over target-relative strafing. Viewport indicators show actor facing (blue
arrow), world movement direction (green arrow) and gaze ray (orange, head to
target). Eyes/head profiles remain limited to the rig's supported joints.

Future NPC AI must select targets from what the NPC can actually perceive,
including darkness and occlusion. Reaction latency, imperfect prediction,
feints, joint limits, recovery and skill differences are candidates for making
opponents player-like without omniscience. No access to a player's future input
or undisclosed target state. Incidental gestures may use context/personality
and independent timing; do not play incompatible gestures during combat.

## Locomotion library and combat stance

Keep full-body civilian, alert/combat and specialized locomotion distinct as
a proposed organizing model, not fixed class restrictions. Mixamo ordinary
walks/runs are baseline/reference inputs; a guard can patrol normally and
adopt braced combat footwork when threatened. A player may also transition
between states. Compare ordinary locomotion + a guard layer with a dedicated
combat idle/advance/retreat/strafe set before choosing. Combat motion may need
staggered feet, shorter steps, controlled weight transfer and directional
transitions, not merely slowed civilian walking.

Use owner-provided Mixamo, manual or rights-cleared V2BM reference actions
under D30–D32. V2BM quality is not established; do not infer it from the tool
selection. Preserve original sources, retargeted and in-place derivatives,
stride length, contacts and provenance. Race/class-specific motion and
nonhumanoid adaptations are later work after the single reference rig passes.
**Owner revised sequencing (2026-12-19 CA3 review follow-up):** V2BM is
deferred until the end of Character Studio development and is optional rather
than a completion requirement; the authored shielded combat validation set uses
only the existing FK/IK/contact-correction authoring systems.

## Interactive preview and first experiment

Candidate live play mode: WASD for locomotion, right mouse for shield,
left mouse for a test action, independent draggable focus target; provide
a way to orbit or exit without capturing input unexpectedly. This simulates
animation intent only; do not implement a parallel gameplay physics system.
Prefer a small shared evaluator fixture over a broad node-graph editor.

After the existing C/D gates and E baseline clip/export checks:

| Gate | Deliverable and review |
|---|---|
| E1 (baseline) | Preserve current Phase E requirements: import, retarget, neutral/walk/backflip/hand/face preview and GLB round trip; verify fitted rig and sockets. |
| E2 (layers) | One mannequin, idle/forward/back/left/right clips, one hair gesture and raise/hold/lower shield. Solo and composite; toggle at arbitrary gait phases; verify mask isolation, blended transitions, no gait reset and no clipping. |
| E3 (attention) | Move the 3D focus target while stationary and moving; test extremes and loss of target. One hand-relative hair contact and a shield IK/aim preview if needed; inspect limits and conflicts. |
| E4 (overrides) | Shield impact and one committed full-body attack or existing backflip; verify priority conflicts, preemption and recovery. Compare generic vs combat-specific footwork; owner visual review. |
| E5 (preview/export) | Interactive input test, save/reload definitions, round-trip evaluated poses, directional sprite preview with consistent origins, no extra loop endpoint and preserved source clips. |

These subdivisions are proposed acceptance gates, not an instruction to begin
implementation before authorized scope. Stop on failed gates. Record reproducible
commands, tests, screenshots/video, source provenance, timings and owner review.
A numeric test alone is not visual approval. Prefer one excellent character to
a large low-quality animation library.

## Runtime and performance boundaries

This studio direction is compatible with either offline 3D-to-sprite baking
or a future skeletal runtime. Whole-body baked sprites cannot combine arbitrary
new layers or continuously aim in-game without variants or a separate composite
backend. A 2D puppet can compose but must solve occlusion, foreshortening and
deformation. Runtime 3D would allow continuous skeletal poses but is not approved
by this document. Preserve the existing production renderer and seek a separate
owner decision for any runtime trial.

If a future spatial shield collision experiment is authorized, the server owns
shield pose/eligibility and simplified collision geometry, using shared
deterministic gameplay transforms or an equivalent validated proxy. Do not trust
a client-rendered pose to decide a hit; do not require server mesh skinning.
Rendering detail and visibility LOD must not weaken authoritative combat,
movement or NPC perception. Do not alter the shared integrator.

Performance expectation (unmeasured): masks, pose blending and limited IK are
plausibly affordable at 20–40 visible NPCs; geometry, draw calls, skinning,
lighting, shadows, cloth/hair simulation, bandwidth and AI have distinct costs.
At 240 FPS the entire client has 4.167 ms per frame. Forty actors with 60
evaluated joints at 60 Hz yield 144,000 joint evaluations/s before sampling,
blends, constraints, skinning or rendering; 60 is an illustrative joint count,
not the LAS Humanoid v1 inventory. No FPS promise follows from that arithmetic.

Proposed future benchmark, only under separately approved runtime scope:
compare 1/20/40/100 visible characters, same scene/lighting/geometry/camera,
1080p/MSAA 4x and release build; locomotion only vs layered actions vs attention
and IK; profile CPU and GPU frame-time distributions, skinning, draw calls,
memory, allocations and server tick cost. Record hardware and visibility
conditions. Use batch data-oriented processing, preallocated buffers and
no tick allocation. Consider significance-based visual evaluation rates
(near 60–120 Hz, mid 30 Hz, far 15 Hz or baked), interpolated for display;
these are candidates, not fixed settings. Combat significance takes precedence
over distance. No hidden visual cost should be conflated with AI or simulation
rate. Compare against [render budget](render-budget.md) and actual measured
baselines before adopting.

## Open decisions

See [Q38](open-questions.md#technical-and-visual-review): exact priority and
mask semantics, authoring UI usability, focus and IK limits, civilian versus
combat gait choices, retarget/contact quality, and export parity. Future runtime representation is staged under D42/R3D-0–R3D-7 and remains open
under Q37/Q42; actual runtime adoption still requires a separate approved
experiment and owner review. No implementation, benchmark, or source-code verification
of Dark and Darker is claimed.


### Authored shielded combat locomotion set (`combat_locomotion_shielded_v1.json.gz`)

Tracked at `tools/character-studio/assets/animations/combat_locomotion_shielded_v1.json.gz`,
generated deterministically by `art/lab/character-studio/tools/author_shielded_combat_locomotion.py`
(reads only tracked rig + authored sword guard base; never modifies source clips).
Top-level metadata: `schema_version: 1`, `clip_set_id:
shielded_combat_locomotion_authored_v1`, `family_id: shielded_combat`, `status:
original_authored_combat_locomotion_v1`, `rig_id`, `fps: 30`, `frame_count: 15`,
`cycle_duration_s: 0.5`, `stride_length_m: 0.4`, `recommended_speed_m_s: 0.8`,
`stance_duty: 0.6`, `swing_lift_m: 0.085`, `ground_z_m: 0`,
`direction_convention`, `mirror_relationship`, `source_provenance` (rig/guard
SHA-256, `uses_v2bm: false`, `uses_mixamo_clip_data: false`), `clips` (four valid
`AuthoredClipMeta` objects with 16 keyframes including loop endpoint,
contacts/equipment/contact_correction metadata), `diagnostics`, and
`max_ik_reach_clamp_m`. Clip IDs are `authored_combat_shielded_fwd_v1`,
`..._back_v1`, `..._right_v1`, `..._left_v1` at 0/180/90/270°. `/api/studio/demo`
exposes `combat_locomotion_clip_set` metadata and the `shielded_combat`
`four_cardinal` template (no upper override; no initial authored diagonal clips).
`DirectionalLocomotionConfig` adds `direction_transition_ms` (default 100,
finite `0..2000`); results add `smoothed_speed_m_s` and
`direction_transition_ms`.

## Implementation evidence — 2026-12-19 (initial layered experiment)

This is the first bounded implementation of the design above, not completion of
all proposed gates. No production renderer/gameplay change, no artwork
generation, no canonical skeleton/topology change.

- **Reusable Rust `pose-compose` crate** (`crates/pose-compose/`): joint-indexed
  clip sampling (shortest-path slerp/linear translation, loop/clamp), per-joint
  masks, priorities with deterministic tie-break (`priority`, then `order`,
  then lexicographic layer id; input order irrelevant), override and additive
  modes, smooth blend-in/out envelopes, interruption-group fade, pure timeline
  evaluation, full-body/suspending overrides that hold and resume locomotion
  phase, and `apply_claim_aware_constraint` hooks that cannot alter claimed
  joints unless the claiming layer explicitly allows constraints. Eight unit
  tests cover sampling, zero-mask identity, deterministic priority/tie,
  additive/override, interruption, full-body suspend/resume, constraints and
  separate timing.
- **Character Studio integration:** `src/studio.rs` maps named rig/clips to the
  library, loads small original manual clips
  (`assets/animations/manual_studio_clips_v1.json`) and the demo scenario
  (`assets/animations/studio_demo_walk_gesture_shield_v1.json`). New endpoints
  `GET /api/studio/demo` and `POST /api/studio/evaluate` provide scenario data
  and an explicit on-demand Rust evaluation/parity endpoint with separate
  `clip_sampling_ms`, `pose_composition_ms`, `rig_fit_ms`, `fk_ms`,
  `skinning_ms`, `socket_updates_ms` timings.
- **Dedicated `/animation-studio` browser workspace:** focused sections for
  locomotion, upper-body actions, masks/priorities, timeline/scrub/playback,
  bone/pose inspection, equipment/procedural shield proxy, disabled
  attention/focus placeholder and performance table. Live playback runs clip
  sampling, composition, FK, body/part skinning and sockets locally at display
  cadence with **zero per-frame HTTP**. `web/pose_compose.js` mirrors the Rust
  evaluator. Existing Character Studio UI/API remains intact with a topbar link.
- **First experiment (`walk_gesture_shield_v1`):** existing Mixamo Walking
  (in-place or root-motion) plus a manual upper-body reach gesture and manual
  shield raise/hold/lower pose with a procedural shield disc attached to
  `socket_shield.L`. Gesture priority 20, shield priority 40; overlapping
  Spine1/Spine2 claims resolve to shield; shield interrupts the gesture over
  0.20 s; locomotion clock/phase never resets. Existing CC0 blouse and optional
  experimental hair follow the composed pose.
- **Verification:** `art/lab/character-studio/tools/animation_studio_verify.js`
  passes **30/30 checks** against Rust/browser with max quaternion angle error
  `5.2e-8 rad`, joint head diff `6.0e-8 m`, socket diff `4.4e-16 m`, body skin
  positions exact, blouse part positions exact, claims/active layers/conflicts
  equal. Rust/JS custom-config parity covers additive mode, equal-priority tie
  order and full-body suspend/resume. World-space root/pelvis/leg/foot joints
  and all 6,096 lower-body-weighted canonical vertices match solo locomotion
  exactly (`0` drift) at multiple composite times in both in-place and
  root-motion variants and on human/dark-elf/tall/short bodies. Backward
  scrub/replay is exact; loop wrap differs ≤`2.1e-15` quaternion component;
  pause holds unchanged; identical trigger events replay identically.
- **Stage profiling:** local browser frame p50 total ~2–3 ms with skinning the
  dominant stage (~1.7 ms) versus sampling/composition/FK/sockets sub-ms in
  headless Chromium SwiftShader; these are software-renderer lab numbers, not
  hardware FPS or runtime budget evidence.
- **Not implemented in this gate:** active attention/focus solver and IK/FK
  authoring controls, combat/full-body visual override demo, directional
  locomotion library/backflip/hand/face tracks, manual keyframe editor/contact
  correction, save/load definitions, interactive input preview, composed GLB
  export, dedicated combat gait comparison and V2BM. Owner visual review is the
  next stop gate.


## Implementation evidence — 2026-12-19 (initial attention/focus + contact IK)

First bounded E3 implementation; not all proposed attention/aim/IK features.

- **Library math (`crates/pose-compose`):** added `aim_yaw_pitch` (canonical
  forward aim with dead zone, cone half-angle and per-axis yaw/pitch limits),
  `world_aim_quat`, `quat_rotation_between`, `apply_world_delta_to_local`
  (correct world-axis delta -> rest-local pose conversion),
  `quat_axis_angle`/`quat_inv`, and analytical `two_bone_ik` (root/target/pole,
  reach clamp, reachable flag). Unit tests now **10** (added world-delta/aim
  limits and IK reach/length/pole tests).
- **Character Studio solver:** `src/studio.rs` adds profiles `upper_body`
  (Spine1 .12 / Spine2 .18 / Neck .25 / Head .45), `head_neck` (Neck .35 /
  Head .65) and honest unavailable `eyes_only` (no eye bones in LAS Humanoid
  v1). Target is actor/world canonical `[x,y,z]` with deterministic optional
  auto-orbit path and reaction delay (pure function of timeline time, looped
  consistently). Claimed joints are skipped unless the winning layer has
  `allow_constraints`; target coincident/dead-zone returns neutral; behind/out-
  of-cone targets clamp and report flags. Hand-relative contact IK targets a
  Head-local anchor on the Head rest frame, solves right-arm 2-bone IK, reports
  target/wrist/error/reachability/clamp, and skips the entire chain if any
  solved arm bone is claimed without permission. `GET /api/studio/demo` now
  includes `attention`/`ik_contact` defaults; `POST /api/studio/evaluate`
  accepts `attention_override`/`ik_override` and returns `attention`,
  `ik_contact` and separate `constraints_ms`. Playback bind metadata also
  exposes `bind_local_rotation_xyzw` for exact browser FK parity.
- **Browser workspace:** section 6 now has live attention controls (enable,
  profile, X/Y/Z target fields, front/right/left/above/behind/reset presets,
  deterministic auto-orbit, reaction delay, orbit radius/period, dead zone,
  cone, max yaw/pitch, status line showing applied/skipped/clamped/deadzone)
  and hand-relative contact IK controls (enable, anchor offset X/Y/Z, weight,
  status with target error/blocked joints). Orange target gizmo in the 3D
  viewport is draggable on a camera-facing plane; target is independent of
  camera/orbit. Local JS evaluator mirrors the Rust aim/IK math; zero per-frame
  HTTP remains. Performance table adds a separate `constraints` stage.
- **Demo defaults:** attention enabled (`upper_body`, target `[0.45, 0.55,
  1.62]`, dead zone 2°, cone 110°, max yaw 70°, max pitch 45°, delay 0.15 s);
  hand IK disabled by default (toggle to inspect). During the gesture all
  four attention joints and right-arm IK are blocked by claims; during shield
  guard Spine1/Spine2 are skipped while Neck/Head aim and right-hand IK reaches
  the head anchor (target error `6.9e-16 m`), with world-space feet still
  exactly unchanged.
- **Verification:** `animation_studio_verify.js` passes **44/44** checks
  (Rust/JS parity max quaternion angle `5.2e-8 rad`, joint head `5.8e-8 m`,
  body/part positions exact, attention/IK metadata equal across demo + moving
  target + delay + head_neck + eyes_only + limits + allow_constraints). New
  Rust integration test `animation_studio_attention_ik_claims_limits_and_determinism`
  covers base/gesture/shield claims, wrist target error, determinism/loop,
  deadzone/coincident/behind/eyes-only/head_neck, auto-orbit delay, out-of-
  reach IK clamp, allow_constraints, timings and HTTP. Crate total **5 unit +
  27 integration tests**.
- **Visual evidence:** `animation_studio_attention_target.png`,
  `animation_studio_shield_attention_ik.png`, updated
  `animation_studio_{gesture,interrupt,shield_hold,shield_lower,dark_elf_shield}.png`
  under local `out/review/` and `art/preview/character-studio/`.
- **Not in this gate:** shield-aim IK/target separation, gaze/eye solver (no
  eye bones), FK/IK authoring keyframes/manual editor, contact correction,
  combat overrides/full-body attack comparison, interactive play input, layered
  export and V2BM. Reaction timing is implemented as deterministic target-track
  delay; no stateful smoothing has been added that would break scrub/replay.


## Implementation evidence — 2026-12-19 (directional locomotion + independent gaze/shield/hand targets)

Bounded extension of the E2/E3 checkpoint; derived validation cycles are not
finished combat animations and replaceable by authored clips per slot.

- **Derived directional clip set (no new art):**
  `art/lab/character-studio/tools/derive_directional_locomotion.py` derives
  eight phase-aligned validation cycles from the untouched tracked Mixamo
  Walking in-place clip + rig rest matrices into
  `tools/character-studio/assets/animations/directional_locomotion_derived_v1.json.gz`
  (8 clips × 30 frames, shared `0.966667 s` cycle, stride `1.46370554 m`,
  provenance/status `derived_placeholder_validation`, source SHA-256 recorded).
  Front/side cycles use hip world-yaw + distributed spine counter-rotation to
  keep the upper body facing forward; back hemisphere uses phase-aligned
  reversed cycles + hip yaw. Source clip and rig are unchanged.
- **Shared directional evaluator (`crates/pose-compose`, JS mirror):** optional
  backward-compatible `directional` base config with actor-local velocity
  `(vx right, vy forward)` → `direction = atan2(vx, vy)` (0° forward +Y,
  90° right +X), `phase = (origin + integrated distance / stride) mod 1`,
  momentum-like exact/Simpson distance integration over velocity keys, 4-cardinal
  or 8-directional slot weights using smoothstep over angular neighbors with
  360° wrap, shared-phase slerp sampling of all active slots, speed-scaled idle
  blend, validation, timings and deterministic `DirectionalLocomotionResult`.
  Unit tests now **13** (added angular wrap/full-360 weights, velocity-key phase
  continuity, family override claims/action events).
- **Families & placeholders (`studio.rs`):** reusable containment families
  `civilian`, `shielded`, `two_handed`, `dual_wielding`, each with
  `four_cardinal`/`eight_directional` templates and optional per-slot clip
  override support. Family hold poses are existing/procedural validation poses
  in `manual_studio_clips_v1.json`; family overrides claim arm joints at
  priority 10 with claim-aware `allow_constraints`, while higher-priority
  upper-body actions override them; procedural shield/staff/dual-dagger proxies
  follow existing sockets and are visible only for the selected family.
- **Workspace controls:** section 1 now has family/mode selectors, draggable
  circular actor-local direction dial (pointer + keyboard), 0–360 numeric
  direction input, movement speed range (m/s), live velocity/weights/phase/
  status/set-provenance readouts; timeline track labels the directional family.
  Section 6 adds deterministic attention target-track smoothing (`τ` slider,
  pure fixed-lookback exponential average; static targets unchanged), an
  independent shield-hand target (left-arm 2-bone IK; world position with
  draggable teal gizmo or Head-relative offset; weight; claim-aware skipping),
  alongside existing gaze (orange gizmo) and right-hand contact IK. All are
  mirrored in the local JS evaluator with zero per-frame HTTP.
- **API:** `GET /api/studio/demo` adds `directional`, `locomotion_families`,
  `locomotion_templates`, `directional_clip_set`, `shield_target`,
  `attention.smoothing_tau_s/samples` and `actor_facing`; `POST
  /api/studio/evaluate` and `/api/studio/collision/evaluate` accept
  `actor_facing_override` alongside `shield_target_override` (plus existing
  config/attention/IK overrides) and return `actor_facing` (yaw/desired/delta,
  target source/loss/coincident flags, movement frame + local/world velocity,
  rotation/forward/right), `directional` (`movement_frame`, `actor_yaw_deg`,
  `world_velocity`, `world_direction_deg`), `shield_target`,
  `source_target_position`, `smoothing_*` metadata and separate stage timings.
- **Verification (`animation_studio_verify.js`, 72/72):**
  - Rust/JS parity remains max quaternion angle `5.2e-8 rad`, joint head
    `6.0e-8 m`, positions exact; new parity covers directional metadata/weights/
    phase/velocity, all four family templates, shield target and smoothed
    moving attention target.
  - 4-cardinal vs 8-directional templates agree at 0/90/180/270° (max pose
    diff `<1e-6 rad`); blended directions share one phase (`0.278061` at
    t=0.37/1.1 m/s), weights sum 1 and Rust `dirDiff ≤1.1e-16`.
  - 360° wrap seam (359° vs 1°): pose diff `0.00310 rad`, phase diff `0`,
    weights 315°/0° and 0°/45°. Keyed speed transition phase step
    `0.00218569` vs expected `0.00218623`; 180°/s turn over 160 samples at
    0.0125 s max joint step `0.1844 rad` with weights always normalized.
  - Foot contacts: forward matched-stride min toe height `0.0178 m`, contact
    coverage `1.0` at 60 phases and `1.0` at 24 phases for all 8 headings;
    forward mean stance-foot slide `0.00263 m/sample`; other derived headings
    `0.0059–0.0066 m/sample` (placeholder measurements, not combat footwork).
  - Families: civilian leaves arms unclaimed/hides proxies; shielded claims
    left arm `family:shielded` P10 + shield proxy; two-handed/dual claim both
    arms + staff/dual-dagger proxies; gesture P20 wins right-arm conflict
    (`16` conflicts) while left arm stays two-handed; Rust parity passes.
  - Independent targets on diagonal 225° movement: attention 4 bones, right IK
    target error `3.0e-16 m`, shield target error `5.6e-16 m`, shield gizmo
    viewer pos `[0.4,1.16,0.34]` matching `(-x,z,y)`. Gesture blocks right IK/
    attention while left shield target solves; shield guard blocks left shield
    target while right IK/neck+head aim solve; shielded family blocks shield
    target until `allow_constraints`.
  - Attention smoothing: moving orbit lag `0.0641 m`, loop target diff `0`,
    loop pose diff `3.6e-16`, max yaw step per 1/15 s sample `4.35°` raw vs
    `4.45°` smoothed (no seam jump; static target unchanged and
    `smoothing_applied=false`); Rust parity passes at t=0.62 and loop 4.62.
  - Local evaluation p50 `4.9 ms` / p95 `6.6 ms` for directional + family +
    constraints in headless SwiftShader (not hardware/budget evidence); stage
    timings remain separate.
- **Rust coverage:** new integration tests
  `animation_studio_directional_locomotion_blend_contacts_families_and_constraints`
  and `animation_studio_attention_smoothing_and_independent_shield_target`;
  totals **13** `pose-compose` unit tests, **5** character-studio unit +
  **29** integration tests; workspace tests, clippy `-D warnings`, fmt and
  grey_hall zone check passed.
- **Visual evidence:** `art/lab/character-studio/out/review/animation_studio_directional_diagonal.png`,
  `animation_studio_independent_shield_target.png` and matched
  `art/preview/character-studio/` copies; evidence JSON
  `art/lab/character-studio/animation-studio-verification.json`.
- **Scope stop / limitations:** owner visual review pending. Derived
  directional cycles are validation placeholders (no authored side/back combat
  gait, no foot-contact correction/IK for feet); back hemisphere uses reversed
  validation cycles; smoothing is deterministic lookback lag, not stateful
  spring simulation; no manual FK/IK keyframes, combat overrides/full-body
  visual demo, interactive movement preview, layered export or V2BM. No new
  artwork, production game, canonical skeleton/topology or source clip change.


## Implementation evidence — 2026-12-19 (manual authoring, equipment orientation & contact correction)

Historical manual-authoring checkpoint evidence (superseded by the CA1 section below for current status).

- **Manual authoring (`/animation-studio` section 7):** original authored clip
  `authored_sword_attack_v1` (6 keyframes at frames 0/8/14/18/24/30, 30 fps,
  1.0 s, ready → windup peak → strike → follow-through → recovery → ready end;
  status `original_authored_validation`) loaded from
  `tools/character-studio/assets/animations/authored_sword_attack_v1.json`.
  Controls: authored clip selector, independent preview layer toggle,
  frame slider/step buttons, keyframe selector, insert/duplicate/delete key,
  per-key interpolation (`step`/`linear`/`smoothstep`), keyframe label,
  anatomical region buttons + viewport joint picking, local FK XYZ Euler fields,
  editable right-hand/shield IK target position, wrist/shield orientation,
  weight/max-rotation, and keyframed foot-contact markers/anchors. Undo/redo
  (buttons + Ctrl+Z/Y) snapshots the authored clip. Existing layer cards and
  mask editor work on the authored preview event (priority 60, 65/66 mask
  excluding motion root, suspends locomotion phase during preview).
- **Equipment orientation & proxies (section 8 + section 6):** editable
  sword/shield grip local translations + Euler rotations, shield-facing target,
  procedural sword and shield proxies following equipment evaluation; global
  contact IK and shield target now accept world wrist orientation / shield
  facing target with configurable max rotation, separate
  `target_error_m` vs `rotational_error_deg`, clamp flags, and claim-aware
  skipping with natural two-bone elbow pole preserved. Shield face is
  socket Z; facing orientation is a bounded world equipment delta so positional
  arm IK/elbow are unchanged.
- **Contact correction:** manual foot-contact markers exist on authored
  keyframes and as timeline marker list/config. Correction runs before
  world-space constraints: grounded Hips vertical translation (root policy
  untouched, gait phase untouched) plus optional claim-aware two-bone leg IK
  horizontal anchor locking with foot orientation restored. Result metadata
  reports hips offset, per-foot before/after toe/foot positions, vertical and
  horizontal corrections, clamp/claim skip and applied joints.
- **Authored-clip persistence/API:** `GET/POST /api/studio/authored-clips`,
  `POST /api/studio/authored-clips/delete`; saves only `authored_*` clips to
  the separate local authored store (`.../out/authored_clips`), never imports
  or overwrites source animations. `/api/studio/demo` and
  `/api/studio/evaluate` expose `authored`, `contact_correction`, `equipment`,
  `equipment_override`, `contact_correction_override`,
  `authored_clips_override`, and separate `contact_correction_ms` /
  `equipment_ms`. `pose-compose` frame interpolation supports step/linear/
  smoothstep.
- **Verification (`animation_studio_verify.js`, 92/92):**
  - Sword attack authored preview: all 6 key labels/frames; frame 14 strike and
    24 recovery preview + screenshots; authored right-hand pos error
    `5.8e-16 m`, rotation `1.7e-6°`; shield pos `8.5e-16 m`, rotation
    `8.5e-7°`, equipment facing error `8.5e-7°`; root `[0,0,0]`.
  - Rust/JS parity on authored attack t=14/24: max pose error `<1e-6 rad`,
    joint head `5.8e-8 m`, authored/contact/equipment metadata equal.
  - Frame step `8→9` at `0.300 s`, scrub to frame 14; FK edit/undo/redo exact,
    pose change `0.305`; insert/duplicate/delete counts `6→7→8→7→6`;
    step interpolation holds key (`0` diff) while linear in-between differs
    `0.240`; wrist clamp at 5° keeps positional error `2.9e-16 m` while
    rotational error `154.27°`; shield facing edit aligns to target with
    `0°` solver rotational error (grip-offset proxy residual `~1.5°`);
    viewport joint pick/region/gizmo drag verified.
  - Contact: authored feet grounded to `±2.9 mm` with hips offset
    `-0.0303 m`; deliberate manual anchor offset `25.0 mm` reduced mean
    planted-slide to `~0` while root and non-target upper-body rotations stayed
    unchanged; across human/dark-elf/tall/short bodies directional stance
    ground error mean `0.0320 m → ~3e-17 m` (tall `0.0586 → 0`, short
    `0.0139 → 0`) while phase, root, active layers, claims and gesture action
    stayed identical.
  - Global IK/shield facing: unclamped position/rotation errors `<1e-15 m` /
    `0°`; 5° clamps report position `4e-16 m` with rotational residuals
    `148.37°` (wrist) and `32.30°` (shield); Rust/JS parity passes.
  - Save/reload: authored edit persisted across page reload; separate store
    listed; `/api/animations` stayed at 1 embedded clip / 0 imported; deleting
    store override restored tracked original; source animations untouched.
  - Local stage profile p50/p95 total `3.3/5.5 ms` (headless SwiftShader):
    contact correction `0/1.0 ms`, equipment `0/0.1 ms`, constraints `0/1.2 ms`.
  - New Rust test `animation_studio_manual_authoring_equipment_contact_and_http`;
    totals **14** `pose-compose` unit tests, **5** character-studio unit +
    **30** integration tests; workspace tests, clippy `-D warnings`, fmt, zone
    check pass.
- **CA1 prerequisites delivered:** original authored attack with phase labels,
  editable keyframe timing/labels/interpolation, deterministic scrub/step/
  replay, independent layer/mask integration, equipment sockets/grips, contact
  markers, claim-aware constraints and save/reload parity. Attack source-to-
  attack retiming markers, event tracks, collision volumes/sweeps and CA1
  acceptance remain future work after owner visual review.
- **Visual evidence:** `animation_studio_authored_{windup,strike,recovery}.png`,
  `animation_studio_authoring_panel.png` under local `out/review/` and
  `art/preview/character-studio/`.
- **Scope stop:** owner visual review of manual authoring checkpoint pending.
  No CA1 retiming/event-track/collision authoring started; no authored combat
  gait library, production gameplay/renderer/network/rig/topology change or
  artistic asset generation. Derived directional cycles remain placeholders.


## Machine-readable authored animation & attack-definition formats (AI-agent authoring)

Two separate, versioned JSON documents are the machine-readable authoring
contract. Both are validated by Rust authoritative normalization/save paths and
mirrored by browser pre-validation; neither ever modifies a source animation
clip.

### Authored clip format (`schema_version: 1`)

Tracked example: `tools/character-studio/assets/animations/authored_sword_attack_v1.json`.
Original clips use `clip_id` starting with `authored_`, status
`original_authored_validation`, and source `authored_in_animation_studio`.
Save through `POST /api/studio/authored-clips`; the server accepts only original
authored clips and writes them to the separate authored store (never imported
clips or tracked source animations). Delete an override with
`POST /api/studio/authored-clips/delete`.

Required fields:

- `schema_version`: `1`; `revision` positive integer (default 1, included in
  attack `source_revision` validation).
- `clip_id`: `authored_*`; `name`, `status`, `source`.
- `fps`: positive finite frames/second; `duration_s`: positive finite seconds;
  `looped`: boolean; `default_interpolation`: `"step"`, `"linear"` or
  `"smoothstep"`.
- `equipment`: `sword_grip` / `shield_grip` each with `local_translation`
  (`[x,y,z]` metres) and normalized `local_rotation_xyzw`; optional
  `shield_facing_target` / `block_rotation_target`; `show_sword`,
  `show_shield`.
- `contact_correction`: `enabled`, `markers` (timeline foot markers),
  `max_vertical_correction_m`, `max_horizontal_correction_m`, `weight`.
- `keyframes`: non-empty array sorted by `frame`; each key has `frame`
  (integer), `time_s` (`frame / fps`), `label`, `interpolation` (mode beginning
  at this key), `rotations` (one normalized `[x,y,z,w]` quaternion per rig
  joint, 66 for LAS Humanoid v1), optional `translations` (one `[x,y,z]` per
  joint), `targets` (`right_hand`, `left_shield`: `enabled`, `weight`,
  `position`, `orientation_xyzw` or null, `facing_target` or null,
  `max_rotation_deg`), and `contacts` (`left`/`right`: `planted`,
  `anchor_position` or null, `ground_z`).
- `notes`: free text.

Samples between authored keys are interpolation samples, not authored keys;
the frame strip distinguishes gold authored keys from dashed interpolated
frames.

### Attack definition format (`schema_version: 1`)

Tracked example: `tools/character-studio/assets/animations/attack_definition_sword_slash_ca1_v1.json`.
Definitions reference an immutable authored clip (`source_clip_id`) and rig ID
(`rig_id`), and use status `ca1_validation_attack_definition`. Save/reload via
`GET/POST /api/studio/attack-definitions` and
`POST /api/studio/attack-definitions/delete`.

Required fields and validation:

- `attack_id` (`attack_*`), `name`, `status`
  (`ca2_offline_collision_validation`), `source_clip_id`, `rig_id`, positive
  `source_fps`, finite `source_start_s` / `source_end_s` within the source clip
  duration, `source_revision` matching the source clip revision, and
  `source_content_fingerprint` (`fnv1a64:<16 hex>` over the canonical content
  string shared by Rust/JS); missing/stale fingerprints are rejected.
- `target_mannequin`: id, `position_m`, `yaw_deg`, `height_scale` and
  `width_scale` (0.25–3), `crouch` (0–1), `shield_blocking`, `velocity_m_s`.
- Active attack/cancel/recovery windows and shape windows are **half-open
  `[start,end)`** for scalar membership, event/state flags and sweep contact
  eligibility; sweep paths include exact boundary endpoint poses to resolve
  crossings strictly before `end`. One-shot attack events fire at exact
  playback start once, then over forward simulation intervals `(from,to]`
  (inclusive end); adjacent intervals partition boundary events and an
  `AttackEventLedger` prevents duplicate firing across overlap/replay/cancel.
- `markers`: at least two strictly increasing markers, each with unique `id`,
  `label`, `role` (`windup`, `strike`, `recovery`, `custom`, `end`),
  `source_time_s` and `attack_time_s`. First marker maps `source_start_s → 0`;
  last marker ends at `source_end_s`; attack times and source times are both
  strictly increasing. The piecewise-linear map `(attack_time_s → source_time_s)`
  drives pose sampling and all source-anchored windows/events; it never edits
  source keyframes.
- `active_windows` (required, at least one), `cancel_windows`,
  `recovery_windows`: unique `id`, `label`, finite
  `source_start_s < source_end_s` inside the source interval.
- `events`: unique `id`, `label`, `kind` (`impact` or `sound`), `source_time_s`
  in range, `one_shot` (must be true for `impact`), `payload`.
- `collision_shapes` (editable CA2 offline volumes): unique `id`, `enabled`,
  `role` (`attack_volume`, `hurtbox`, `block_volume`, `world_proxy`),
  `shape_type` (`sphere`, `capsule`, oriented `box`), `attachment_kind`
  (`joint`, `socket`, `equipment_socket`), `attachment_joint` (joint
  attachments require an existing rig joint; optional label otherwise),
  `socket` (required/validated for socket and equipment_socket attachments;
  equipment sockets use final equipment proxy transforms including grip
  offsets/shield facing), finite local translation / normalized local rotation,
  positive `dimensions_m` (sphere radius [0]; capsule radius [0] + length [1]
  along local Y; box full extents [0..2]), source `source_windows` (swept
  attack_volume requires at least one), `event_mode` (`swept` or `instant`),
  `one_shot` (instant volumes must be true) and `instant_source_time_s`
  (required for instant, inside active/shape windows).
- `sweep_interface`: positive finite `sample_spacing_m`,
  `max_rotation_per_step_deg`, positive `max_substeps` (optional
  `max_time_step_s`, default `0.05`), optional `target_mannequins` /
  `reference_density`; CA2/CA3 requires
  `implementation_status: "ca2_offline_sweep"`. The offline sweep evaluator
  (`POST /api/studio/collision/evaluate` + browser mirror) evaluates only
  authored active windows, independently of render FPS, seeding mandatory
  samples at source keyframes, retiming boundaries, shape-window boundaries and
  the bounded maximum time interval, including relative target motion,
  same-timestamp weapon/target contact refinement, global chronological swept +
  instant candidate resolution before per-instance ledger suppression, an
  independently uniform-sampled dense reference, and honest budget-exhaustion
  reporting (`result_status: "uncertain_incomplete"`, `uncertain`, `incomplete`,
  `warnings`, `budget_exhausted_windows`). It reports sample, query,
  refinement/substep counts, solve cost, paths/samples and contacts, and
  remains an offline authoring experiment: no production hit detection,
  damage, GAS or environment physics runs.
- `locomotion_policy`: `"full_body_override"` (default; attack claims full body
  and suspends locomotion) or `"upper_body_with_locomotion"` (lower-body joints
  remain on locomotion, `suspend_locomotion: false`, movement allowed during
  attack where authored). `root_motion_policy`: `"preserve_source"` (default)
  or `"in_place"` (export strips linear `las_motion_root` translation while
  preserving rotations and world alignment).
- **CA3 reproducible export (`POST /api/studio/export`):** request fields
  `state`, optional `mode` (`bundle` default, `composed_animation`,
  `attack_definition`), `sample_fps` (1–120, default 30), `root_motion_policy`,
  `include_collision`, `compare_reference`, overrides
  (`config_override`, `attention_override`, `actor_facing_override`,
  `ik_override`, `shield_target_override`, `equipment_override`,
  `contact_correction_override`, `authored_clips_override`, `attack_override`,
  `target_mannequin_override`, `accuracy_override`). Each composed frame
  includes `actor_facing` actor-layer metadata (world sockets/equipment/joint
  heads/collision shapes are already world-transformed; composed pose stays
  actor-local), and smooth turn styles advance `previous_yaw_deg`/`turn_dt_s`
  sequentially per frame. `bundle` returns
  `format: gon.combat_authoring_export.v1`, `schema_version: 1`,
  `reproducible: true`, `rig` (`rig_id`, `sha256:` content fingerprint, 66
  joint names, 11 socket names), `source_animation` (clip/revision/fingerprint,
  immutable), `root_motion_policy`, `sample_fps`, `attack_definition_id`,
  `attack_definition_fingerprint`, `attack_definition` (full versioned
  definition with shapes, windows, events, cancel/recovery, policies),
  `composed_animation` (`gon.composed_animation.v1`: frames with timeline/
  attack/source time, pose rotations/translations, claims, active layers,
  conflicts, constraints, equipment, sockets, joint heads, attack phases/windows/
  events/world collision shapes/target shapes; top-level events/windows), and
  `collision_evaluation` (contacts, ledger, windows, instant shapes, budget/
  result_status/reference summary, sweep sample/path counts). Separate modes
  return `gon.composed_animation.v1` or `gon.attack_definition_export.v1`
  directly. Browser section 12 downloads the selected JSON; save/reload uses
  `GET/POST /api/studio/attack-definitions` and preserves the same metadata.
- `notes`: free text.

Example retime proof encoded by the tracked definition over the 1.0 s clip:
source markers `0 → 0.7 → 1.0 s`; default retimed attack markers
`0 → 0.7 → 1.0 s` (0.7 s windup + 0.3 s strike = 1.0 s total, strike speed
1.0×). Editing strike duration to `0.4 s` gives markers `0 → 0.7 → 1.1 s`
(total 1.1 s, strike speed `0.3/0.4 = 0.75×`); all windows/events remap through
the same map (for example `sound_whoosh` source 0.8 s maps to retimed 0.8 s or
baseline `0.7 + (0.1/0.3)×0.4 = 0.8333 s`).

## Implementation evidence — 2026-12-19 (CA1 combat authoring & manual-authoring usability)

Bounded engineering prototype; owner visual review pending. No production
combat, hit detection, damage, GAS, renderer, network or canonical rig/topology
change.

- **CA1 section 9:** independently editable windup/strike/(optional recovery)
  durations, arbitrary retiming markers, source/retimed seconds and frames,
  total attack duration and per-segment playback speed, editable active attack
  windows, one-shot impact and sound event markers, cancel/recovery window
  definitions, timeline/playhead/event visualization, deterministic attack
  preview at event priority 65, play/pause/frame step/cancel, event log and
  versioned save/reload/reset.
- **CA2-prepared interface only:** three tracked collision shapes (blade
  capsule on `mixamorig:RightHand` / `socket_grip.R`, torso hurtbox, shield
  block box) and sweep settings persisted/validated as `interface_only_ca1`;
  every evaluation reports `solver_evaluated: false`,
  `collision_evaluation_implemented: false`. No runtime hit detection.
- **Usability fixes:** quick shoulder/elbow/wrist FK buttons and viewport joint
  picking; labeled viewport gizmos (solid interactive DRAG targets for gaze /
  wrist / shield vs dashed INFO markers for selected bone ring / sword proxy);
  gold authored-keyframe vs dashed interpolated-sample frame strip and explicit
  summary resolving the “all 30 frames occupied” confusion (6 authored keys at
  `0/8/14/18/24/30`, 25 interpolated samples, 31 total frames; keyframe select
  has 6 options); Insert/Replace/Duplicate/Delete actual authored keys; common
  controls shown while advanced settings/diagnostics are collapsible; formats
  documented above and validated in Rust and browser.
- **Verification (`animation_studio_verify.js`, 107/107):** retime
  `0.7+0.4=1.1 s → 0.7+0.3=1.0 s`, segment source/attack spans and speeds
  (`0.75× → 1.0×`); windows/events remap through the same map (`sound_whoosh`
  0.8333→0.8 s, impact 1.0333→0.95 s); non-monotonic and out-of-clip maps
  rejected; source keyframes identical before/after. Preview pose at baseline
  attack 0.85 s samples source 0.8125 s (frame 24.375); Rust/JS parity max
  pose angle `3.0e-8 rad` and attack metadata equal. Deterministic scrub,
  30 fps frame step, pause, one-shot event log (3 events once per playthrough,
  replay identical, scrub/pause emit none), cancel rejected at 0.7 s / accepted
  at 0.95 s with recovery active; optional recovery phase and custom marker
  verified; versioned attack save/reload and Reset restores tracked example;
  `/api/animations` stays 1 embedded clip / 0 imported; CA2 interface
  `solver_evaluated=false`. Local profile p50/p95 total `3.2/12.1 ms`
  headless SwiftShader.
- **Rust/tooling:** new integration test
  `animation_studio_ca1_combat_authoring_retime_events_and_http`;
  `pose-compose` 15 unit tests; character-studio 5 unit + 31 integration;
  workspace tests, clippy `-D warnings`, fmt and `grey_hall` zone check pass.
- **Legacy browser suite:** repeated with a clean isolated animation store;
  all 128 functional checks passed, then the retained legacy HTTP performance
  check failed under host load average ~12–24 (`total_p95` `115.2 ms` vs
  unchanged `<=100 ms` threshold; Rust p95 `4.29 ms`). Failure retained in
  `art/lab/character-studio/out/review/legacy_http_perf_failure_2026-12-19.log`
  and `.json`; threshold not relaxed. (Earlier isolated pass 130/130 remains in
  tracked `browser-verification.json`.)
- **Visual evidence:** `animation_studio_combat_authoring_ca1.png` plus earlier
  authored/panel screenshots under local `out/review/` and
  `art/preview/character-studio/`; evidence JSON
  `art/lab/character-studio/animation-studio-verification.json`.
- **Scope stop:** owner visual review of CA1 + usability pending. CA2 shape
  rendering/sweep solver, CA3 integrated preview/export, authored combat gait
  library and production gameplay remain unstarted.


## Implementation evidence — 2026-12-19 (CA2 offline collision authoring & CA1 review fixes)

Bounded offline collision-authoring experiment; owner visual review pending. No
production hit detection, damage, GAS, environmental physics, renderer/network
or canonical rig/topology change.

- **CA1 review fixes:** half-open `[start,end)` active windows across sample
  flags, shape windows and sweep contact eligibility; sweep boundary endpoint
  poses resolve crossings before end; `AttackEventLedger`/`attach_events_at_time`
  fire exact start/end and adjacent-interval events once with duplicate
  prevention and cancel disabling future events/collision eligibility; attack
  definitions require source revision + canonical `fnv1a64` content
  fingerprint (`fnv1a64:16efe12129aaa253` for tracked authored clip); active
  collision interval aligned to measured sword motion `source [0.3,0.8)` frames
  9–24.
- **CA2 shapes/sweep:** editable sphere/capsule/oriented-box volumes attached to
  final FK/IK joints, raw sockets or equipment sockets (grip offsets/shield
  facing), dimensions/local transform/windows/event mode/one-shot/instant
  time; adaptive sweep in Rust `collision.rs` + JS mirror with reusable
  pose-compose geometry primitives, contact refinement, block-before-hurtbox,
  per-instance hit ledger, dense reference comparison, budget exhaustion
  reporting, ignored render FPS metadata. Endpoint
  `POST /api/studio/collision/evaluate`.
- **Target mannequin/UI:** procedural target proxies (lower/torso boxes, head
  sphere, shield block box) with position, yaw, height/width, crouch, shield
  block and velocity controls; scenario presets, shape cards, accuracy controls,
  overlays and diagnostics; viewport renders actual shapes, target proxies,
  ghost samples, sweep paths and contact points/normals.
- **Verification (`animation_studio_verify.js`, 116/116):** scenario Rust/JS
  parity equal sample/query/substep counts and dense-reference agreement true;
  contacts: hit `0.402992 s` (torso, 262 samples/758 queries/247 substeps),
  reach miss, crouch pass-over miss, shield blocked `0.382481 s`, moving target
  hit, narrow fast swing hit `0.41322 s`, instant one-shot hit `0.55 s`
  (3 samples/3 queries); repeated ledger 0 new contacts/1 previously-hit
  suppression (30 duplicate sweep contacts suppressed first run); budget
  exhaustion override `max_substeps=2` reports 3 samples/9 queries/2 substeps;
  15/30/60/144 fps identical results; joint-attached shape world transform
  matches posed Spine2; overlays 2 attack shapes/3 target shapes/ghosts/2 paths/
  contacts visible. Local p50/p95 total `3.0/4.8 ms`.
- **Rust/tooling:** new integration test
  `animation_studio_ca2_collision_sweeps_scenarios_reference_and_http` and
  updated `animation_studio_ca1_review_fixes_retime_fingerprint_events_and_cancel`;
  `pose-compose` 16 unit tests; character-studio 5 unit + 32 integration;
  workspace tests, clippy `-D warnings`, fmt and `grey_hall` zone pass.
- **Legacy suite:** repeated on clean isolated store under load average ~20;
  all 128 functional checks passed then retained legacy HTTP performance failure
  (`total_p95 106.9 ms` vs unchanged `<=100 ms`; Rust p95 `3.79 ms`) in
  `out/review/legacy_http_perf_failure_2026-12-19_ca2.{log,json}`.
- **Artifacts:** `animation_studio_combat_authoring_ca2.png`,
  `animation_studio_ca2_{contact_sweep,crouch_miss,shield_block}.png` (+ preview
  copies), `animation-studio-verification.json`.
- **Scope stop:** owner visual review pending; CA3 integrated preview/export,
  authored combat gait library and production combat remain unstarted.


## Implementation evidence — 2026-12-19 (CA2 viewport/UI performance regression fix)

Bounded offline authoring performance fix; no collision/animation accuracy,
viewport resolution or visual-quality reduction, and no production combat,
GAS, environmental physics or artistic asset change.

- **Diagnosis:** CA2 repeated full attack/collision validation and canonical
  FNV-1a-64 source fingerprints during UI syncs, rewrote static panels and DOM
  every 120 ms, solved the pose and uploaded GPU geometry on every rAF even
  for camera-only or idle frames, rebuilt overlay objects/read layout each
  frame, and ran the full JS collision sweep synchronously on the browser main
  thread (dense reference blocked 2.39–2.62 s; default sweep 0.35–0.36 s).
- **Fix (`tools/character-studio/web/animation_studio.js`):** source-content
  version + attack-draft revision invalidation with cached source fingerprints
  and cached attack validation; static attack/collision/authoring sync split
  from throttled lightweight live indicators with write-if-changed text/value/
  HTML; `poseDirty`/`cameraDirty`/`overlayDirty`/`sceneDirty` tracking skips
  solve/skinning/upload on paused orbit and idle frames while playback still
  evaluates every advancing frame; cached gizmo projection (no per-frame
  `getBoundingClientRect`) and changed-only DOM writes; overlay objects reused
  by shape id + geometry key with recursive disposal and stable counts;
  diagnostics updated only while open; UI full sweep/scenario evaluation now
  uses async `POST /api/studio/collision/evaluate` with `AbortController` and
  request/draft/source/cancel revision checks rejecting stale in-flight
  results, while local JS parity remains available via
  `evaluateAttackCollisionForParity`/`runCollisionSweepLocal`.
- **Verification (`animation_studio_verify.js`, 120/120):** all 116 CA1/CA2
  checks retained plus four performance regression checks: cached validation/
  fingerprint avoids repeated hashing and invalidates on draft/source changes
  (0 validation/0 fingerprint over 25 repeated reads; 1 validation after draft
  edit; 1 validation + 1 fingerprint after source invalidation); camera-only
  and idle paused frames perform 0 solve/eval/upload/validation/fingerprint
  while camera orbit still renders (1 render) and playback evaluates/uploads/
  renders; async dense-reference sweep returns via `rust_async_endpoint`
  (about 328 ms wall, 22 rAF frames, max rAF gap 50.1 ms) and an in-flight
  target mutation rejects the stale result without overwriting target state;
  overlay attack/target/ghost/path/contact counts remain stable across
  playback with no per-frame geometry churn.
- **Profiling method:** Playwright Chromium 1440×900 `human_female` with
  identical flags and isolated stores for CA1 (`87c65fc`), CA2-before
  (`26e8598`) and CA2-after; separate 2.5 s scenarios for paused camera orbit,
  ordinary playback, attack playback without overlays, attack playback with
  collision overlays, and default/dense-reference full sweeps (plus internal
  frame-stage timers). Measured both headless SwiftShader and headed NVIDIA
  RTX 3070 (ANGLE/OpenGL 4.5). Host load was ~9–12 for final GPU runs and
  ~11–20 for earlier SwiftShader runs; report distributions rather than single
  FPS samples.
- **Headed GPU frame distributions (fps; p50/p95/p99/max ms):**
  - CA1: orbit `73.4` (`8.3/54.1/66.6/83.4`), ordinary `82.8`
    (`8.3/50.0/50.1/87.4`), attack no overlays `74.9`
    (`8.3/50.0/62.5/70.9`), attack overlays `67.2`
    (`8.3/58.2/70.8/70.9`).
  - CA2-before: orbit `43.3` (`8.3/79.2/91.7/212.6`), ordinary `42.0`
    (`8.3/87.5/100.0/120.9`), attack no overlays `38.2`
    (`8.4/79.1/100.0/154.1`), attack overlays `33.4`
    (`8.4/75.0/95.8/633.4`).
  - CA2-after: orbit `237.5` (`4.2/4.3/4.3/25.1`), ordinary `135.5`
    (`8.2/16.7/25.0/37.6`), attack no overlays `117.0`
    (`8.3/16.7/25.1/83.4`), attack overlays `105.9`
    (`8.3/20.8/25.1/154.2`).
  - Main-thread CDP time per 2.5 s sample: orbit TaskDuration `3177→445 ms`
    and Layout `1751→20 ms`; ordinary Task `2699→1765 ms` and Layout
    `1522→242 ms`; attack overlays Task `3403→2584 ms`, Layout
    `1514→358 ms`, long tasks `21→2`, p99 `95.8→25.1 ms`, max
    `633.4→154.2 ms`. CA1 baseline had `1045–1199 ms` layout per sample and
    1–4 long tasks of `50–67 ms`; CA2-after exceeds CA1 across all four
    interactive views.
- **Headless SwiftShader (CA2-before → after, same settings):** orbit
  `20.3→46.3 fps` (p50 `49.9→16.7 ms`, Task `1080→261 ms`, Layout `79→8 ms`);
  ordinary `20.8→21.8 fps` (p50 `49.9→33.4 ms`, p95 `66.7→50.1 ms`, Layout
  `75→25 ms`; raster-bound); attack no overlays `18.1→18.5 fps` (Task
  `1074→660 ms`, Layout `74→26 ms`, p95 `50.1→66.6 ms` raster/host jitter);
  attack overlays `15.9→17.3 fps` (p99 `214.4→149.9 ms`, max
  `433.3→306.8 ms`, Task `1537→687 ms`, Layout `81→27 ms`). CA1 SwiftShader
  baseline was `15.9/20.3/18.0/17.7 fps` for those four views.
- **Full sweep (main-thread blocking removed):** CA2-before default sweep
  blocked the page `350.1 ms` (2 long tasks max `384 ms`, 3 rAF frames in
  2.5 s) and dense reference blocked `2386.9 ms` (2 long tasks max `2412 ms`,
  2 frames); CA2-after async Rust is `59.9 ms` round-trip headless / `62.1 ms`
  headed for default (`262` samples, 1 contact), and `334.3 ms` headless /
  `293.9 ms` headed for dense reference (`reference_agreement=true`), with
  rAF continuing (14–70 frames per 2.5 s sample) and no solver-caused long
  task. Stale in-flight mutations are rejected; measurements are independent
  of render FPS and collision results unchanged.
- **After-fix internal frame stages (headed GPU, 2.5 s):** orbit 110 frames,
  0 solve/eval/upload/validation/fingerprint, total p50/p95 `0.50/1.10 ms`,
  render `0.50/1.00 ms`; ordinary 315 evals, total `3.10/13.40 ms`, solve
  `2.20/3.50 ms`, upload `0.20/0.30 ms`, UI `0/0.30 ms`, render
  `0.50/0.90 ms`; attack overlays 294 evals/295 renders, total
  `4.40/13.40 ms`, solve `3.10/4.60 ms`, upload `0.20/0.30 ms`, UI
  `0/0.40 ms`, overlay `0/0.10 ms`, render `0.80/1.60 ms`; validation and
  fingerprint computations during playback were 0 (2 static syncs, 19–20
  throttled live UI updates).
- **Tests/tooling:** Animation Studio verification `120/120`; `pose-compose`
  16 unit; character-studio 5 unit + 32 integration; workspace tests, clippy
  `-D warnings`, fmt and `grey_hall` zone check pass. Legacy Character Studio
  browser suite on a clean isolated store: 128 functional checks passed, then
  the retained failed HTTP performance check (`total_p95 113.5 ms` vs unchanged
  `<=100 ms`; Rust p95 `4.32 ms`, host load ~23), logged in
  `out/review/legacy_http_perf_failure_2026-12-19_ca2_perf.{log,json}`;
  threshold not relaxed.
- **Artifacts/stop:** profiling harness and before/after distributions under
  `art/lab/character-studio/out/review/perf_ca2/`; updated
  `art/lab/character-studio/animation-studio-verification.json`. Owner
  performance and visual review pending; **stop before CA3**.


## Implementation evidence — 2026-12-19 (CA2 owner-environment audit, idle-frame fix & memory evidence)

Owner reported Animation Studio still sluggish across the whole page even paused. Short
controlled diagnostics identified a stale server process rather than a rendering-backend
or memory-leak cause; followed by low-cost accessibility fixes.

- **Stale server (primary cause):** `127.0.0.1:8787` PID `1734516` started 14:44:54,
  executable `(deleted)`, served pre-fix CA2-before `animation_studio.js` `9ba210…`
  (338,987 B) and `studio.css` `edabea…` (12,330 B); CA2 perf commit `7f6aad0`
  landed 15:13:24. `Cache-Control: no-store`. Server restarted on 8787 now serves
  latest `4a249…` JS / `90a438…` CSS. Owner tab requires reload.
- **Browser/environment comparison:** owner `/usr/lib/chromium/chromium` 159.0.8154.58
  headed X11 NVIDIA ANGLE OpenGL 4.5.0, WebGL2, DPR 1, 1920×1080 window on 240 Hz
  primary display, canvas client/drawing buffer 1425×592; Playwright verification uses
  Chrome for Testing 149 headless SwiftShader 1440×900, 2.5 s scenarios, no scroll test;
  manual headed benchmark uses same hardware backend/DPR class.
- **Paused settings scroll (system Chromium, 1920×1080):** old 8787 page 42 frames/3.5 s,
  p50 125–146 ms, p95 146–171 ms, LayoutDuration 3.6–4.2 s/3 s (trace: 28 main frames,
  281 layouts/2.90 s, 742 ms JS callbacks, 141k events); latest page 709–796 frames,
  p50 4.2 ms, p95 4.3–8.4 ms, 0 long tasks, paused 0 WebGL renders. Suspending the old
  page's rAF loop immediately restored scroll p50 146→4.2 ms, frames 31→481/3 s,
  layout 3.6→0.35 s. Trace of latest paused scroll: 225 compositor swaps, no Blink
  layout in top events; live UI update p95 0.3–0.4 ms; shadows on/off 117 vs 119 fps,
  render p50 0.4 ms both.
- **System resource audit:** `/proc/meminfo` MemTotal 62.7 GiB, MemAvailable ~10–11 GiB,
  AnonPages ~31 GiB, **Shmem 19.7 GiB**, no swap, memory PSI 0.00, CPU PSI ~0.4–0.6%.
  Shmem is mostly tmpfs `/tmp` 17.1 GiB of stale `/tmp/opencode` scratch trees
  (`v8_clean*` ~1.1 GB each, rustup-home 742 MB, etc); `/dev/shm` 864 MB. PSS:
  ESO 5.4 GB, ComfyUI 3.6 GB, Brave 6.0 GB, Steam/Wine/ESO helpers 5.0 GB,
  Chromium 2.0 GB total (GPU process 483 MB PSS/574 MB RSS, 159 MiB VRAM),
  Character Studio server 41–93 MB. Not a Character Studio leak.
- **15.7-minute soak (124 samples):** JS heap 12–15 MB, DOM ~5,017 nodes
  (5,070 during live UI), listeners 307–322, WebGL 12 geometries/2 textures/8 programs
  baseline and 33/2/11 in attack overlays remained stable across 414 sweeps
  (0 failures, p50 107.7/p95 118.5 ms, overlay counts stable) and 242 body/equipment
  cycles; server PSS ~80 MB (93 MB after repeated Character Studio navigation);
  renderer/GPU release on extra-page close (renderer count 7→6, renderer PSS
  331→186 MB, GPU 138→129 MB). Apparent Playwright renderer PSS growth was proven
  a CDP Network-domain response-body buffering artifact (raw fetch loop with
  `Network.enable`: 82→150 MB retained after GC; without it 66.7→68.3 MB; clean
  raw-CDP soak stable ~125–160 MB).
- **Fixes:** paused idle now stops scheduling rAF entirely (0 rAF/render/eval over
  130 s); rendered-frame counter increments exactly once per `renderer.render()` with
  separate `rafHz`/`poseHz`/`fps`; pagehide disposes WebGL objects/scene/context and
  cancels pending work; diagnostic hooks report renderer/WebGL counters and dispose.
  `animation_studio_verify.js` **123/123 pass** (3 added checks); existing collision
  accuracy/visual quality unchanged.
- **Artifacts:** profiling harness/JSON, traces, soak and isolation logs under
  `art/lab/character-studio/out/review/perf_ca2/`; updated verification JSON.
  Owner review pending; stopped before CA3.


## CA3 integrated interactive preview, export & CA2 review-fix evidence (2026-12-19)

Bounded offline Combat Authoring experiment; owner visual review pending. No
production hit detection, damage rules, GAS, environmental physics, renderer,
networking, canonical skeleton or artistic asset generation.

- **CA2 code-review fixes (Rust + browser parity):** sweep windows now seed
  mandatory samples at source keyframes, retiming boundaries, shape-specific
  active-window boundaries and a bounded `max_time_step_s` interval in addition
  to adaptive weapon/rotation subdivision; subdivision decisions include
  relative target motion; contact refinement samples weapon and target shapes at
  the same intermediate timestamp; all swept and instant candidates are
  collected before chronological resolution (block-before-hit tie order) and
  per-instance ledger suppression; dense-reference validation uses an
  independent uniform time grid (with boundary seeds) rather than the adaptive
  solver; exhausted budgets report `result_status:
  "uncertain_incomplete"`, `uncertain`, `incomplete` and `warnings`/exhausted
  windows. Rust `collision.rs` unit regressions cover out-and-back weapon
  trajectories, fast targets crossing stationary weapons, short shape-specific
  windows, instant-before-swept chronological resolution, budget status and
  independent dense reference; browser parity solver checks mirror the same
  scenarios.
- **CA3 interactive preview (section 11):** clear mode indicator/body highlight;
  WASD actor-local directional locomotion over existing families/modes; mouse-
  aimed independent gaze/shield/weapon targets; toggleable target constraints;
  target mannequin position/yaw/velocity/crouch controls with live overlay;
  Space/button sword attack, F/button shield raise/hold/lower, X/button
  cancel/release, async on-demand full sweep. `AttackDefinition.locomotion_policy`
  (`full_body_override` default or `upper_body_with_locomotion`) drives attack
  event mask/suspend behavior; upper-body policy allowed locomotion time and
  directional velocity to advance during attack while lower-body joints stayed
  unclaimed by the attack layer. Verified live phase/volume overlays and
  current-frame contact (`hit sword_blade_capsule -> target_torso_box` at
  `0.403 s`), claim-aware early shield rejection (`attack_claim_priority`),
  cancel/shield interruption at `0.7 s` (`shield_guard_interrupt`), recovery
  cancellation at `0.73 s`, natural end after `1.0 s` with all four one-shot
  events logged, and explicit async full-sweep separation (0 collision HTTP
  requests during interactive playback; 1 on Analyze; paths/ghosts/contacts
  visible; exit restores demo timeline/layers).
- **CA3 reproducible export/persistence:** `POST /api/studio/export` supports
  modes `bundle` (`gon.combat_authoring_export.v1`), `composed_animation`
  (`gon.composed_animation.v1`) and `attack_definition`
  (`gon.attack_definition_export.v1`). Exports include deterministic 30 fps
  retimed frames (31 frames over 1.0 s, strictly increasing, no duplicate loop
  endpoint), composed rotations/translations, claims/active layers/conflicts,
  attention/IK/shield/authored/contact-correction constraints, equipment proxy
  and 11 socket transforms, joint heads, attack phases/windows/events/world
  collision shapes, impact/sound markers, rig `sha256` fingerprint, immutable
  source revision/content fingerprint (`fnv1a64:16efe12129aaa253`), definition
  fingerprint, cancellation/recovery windows and explicit root-motion policy
  (`preserve_source` or `in_place` stripping linear `las_motion_root`
  translation while preserving rotations/world alignment). Collision outcomes
  include bounded adaptive/dense-reference results with trace-free summary
  counts. Browser/Rust parity at frames 0/12/22/30: max pose quaternion delta
  `5.96e-8 rad`, translation `1.39e-17`, socket `3.11e-15`, equipment
  `6.52e-16`, shape transform `6.66e-16`; event states/timing match; contact
  outcome/position/time match within `1e-4` with dense-reference agreement true;
  root preserve translation `[-0.02793, 0, -0.34991]` vs in_place zero. Save/
  reload preserves `locomotion_policy`, `root_motion_policy` and
  `sweep_interface.max_time_step_s` without touching source clips.
- **Verification/tooling:** `animation_studio_verify.js` **129/129 pass**
  (123 retained + 2 CA2 review + 4 CA3 interactive/export/persistence checks);
  Rust `collision.rs` 6 unit, character-studio 11 lib + 33 integration tests
  (new `animation_studio_ca3_locomotion_policy_and_export_parity_http`),
  `pose-compose` 16 unit; workspace tests, clippy `-D warnings`, fmt and
  `grey_hall` zone check pass. Legacy Character Studio browser suite repeated
  on a clean isolated store: 128 functional checks passed, then the retained
  unchanged HTTP performance check failed (`total_p95 108.7 ms` vs `<=100 ms`,
  Rust p95 `3.92 ms`, host load ~24), logged in
  `out/review/legacy_http_perf_failure_2026-12-19_ca3.{log,json}`; threshold not
  relaxed. Performance fixes from `7f6aad0` and `7010d78` retained; no long
  soak repeated.
- **Artifacts/stop:** `animation_studio_ca3_interactive_preview.png`,
  `animation_studio_ca3_export.png` (+ preview copies) and updated
  `animation-studio-verification.json`; owner visual review pending; stopped
  before the remaining Character Studio milestones.


## CA3 review follow-up — default upper-body attack, authored shielded combat locomotion, directional transitions & bounded corrections (2026-12-19)

Owner CA3 visual review follow-up; bounded offline authoring experiment only. No
production hit detection, damage, GAS, environmental physics, renderer/network,
canonical skeleton or artistic generation. Owner visual review of this follow-up
remains the stop gate before F2.

- **Upper-body attack composition (review issue 1):** tracked
  `attack_definition_sword_slash_ca1_v1.json` now defaults to
  `locomotion_policy: "upper_body_with_locomotion"`. Real UI verification (not
  direct hooks only) clicks into interactive preview, holds W, presses Space to
  attack, switches W→D during the attack, and checks windup (`0.22 s`),
  strike/recovery (`0.74 s`) and natural completion (`1.05 s`). Hips/leg/foot
  rotations, translations and joint heads match base locomotion at every phase
  (browser lower-body max rotation difference `≈5e-8 rad`, head difference `0`;
  Rust integration `<1e-5`), with no lower-body attack claims. Authored attack
  foot-contact correction is now gated to layers that actually own lower-body
  motion, so it cannot overwrite locomotion with a lower-body policy. Direction
  change during attack advances locomotion/distance/phase immediately; after
  completion the pose matches ordinary locomotion (`maxQ 5.16e-8 rad`, `maxH 0`).
  Selecting `full_body_override` through the real UI still claims hips/legs and
  freezes the locomotion clock for committed actions. Added regression
  `animation_studio_ca3_followup_authored_combat_locomotion_and_upper_body_attack`.
- **Genuine authored combat locomotion (review issue 2):** added
  `tools/character-studio/assets/animations/combat_locomotion_shielded_v1.json.gz`
  and reproducible generator
  `art/lab/character-studio/tools/author_shielded_combat_locomotion.py`.
  Four original `AuthoredClipMeta` cycles (`authored_combat_shielded_{fwd,back,right,left}_v1`,
  15 unique frames @30 fps, `0.5 s`, loop seam, 66 joints) use existing FK,
  analytical two-bone leg/arm IK, guard targets and keyed contact-correction
  metadata. `0.40 m` stride, `0.80 m/s` natural speed, `0.60` stance duty,
  `0.085 m` swing lift, toe ground `0`. No V2BM, Mixamo clip data or external
  mocap is used; provenance hashes are recorded, source clips are untouched.
  Forward/backward/left/right maintain forward combat facing without pelvis
  yaw fakery: authored shoulder yaw `−6.18…−6.84°`, pelvis yaw `±1.49°`
  (forward/back) or `±2.19°` (strafes). Left strafe is derived from the exact
  mirrored right-strafe trajectory (swapped lead foot, shield-left forward
  stagger preserved; runtime mirrored x difference `<3.4e-5 m`). New
  `shielded_combat` family (`original_authored_combat_locomotion_v1`) starts as
  the interactive preview default in `four_cardinal` mode with no upper-body
  override claims: attention/gaze (4 joints), right-hand weapon IK (2) and
  left-hand shield target (2) all solve independently with errors
  `<6e-16 m` and zero base claims/conflicts. Runtime 34-sample/phase checks for
  all four headings: contact coverage `1.0`, swing peak `0.083 m`, planted
  stance slide `0.00184–0.00232 m/sample` (analytic generator slide `0`), loop
  seam `≤3e-8 rad`. Four-cardinal diagonal blending evaluated at 45/135/225/315°:
  two 0.5 weights, shared phase, finite pose, Rust/JS parity max angle
  `4.21e-8 rad` (`dirDiff 1.11e-16`); no authored diagonal cycles were needed
  for this validation set. Old derived families remain honestly labeled
  placeholder validation cycles.
- **Directional transitions (review issue 3):** `DirectionalLocomotionConfig`
  adds adjustable `direction_transition_ms` (default `100 ms`, `0–2000`
  validated) in Rust `pose-compose` + browser mirror; section 1 and interactive
  preview expose 0–300 ms sliders. The transition is animation-only: a
  deterministic 64-sample moving history averages directional weights and
  locomotion weight, while gait phase remains analytic integration of the
  unchanged raw velocity track (no phase reset, direction intent immediate, no
  production movement/physics or input latency change). Interactive WASD records
  step velocity keys at the current wrapped clock and preserves accumulated
  phase/elapsed time through changes and timeline wraps. Verified deterministic
  D→W+D→W→W+A→A sequence max joint step `0.116 rad` at 100 ms vs `0.337 rad` at
  0 ms, phase exact; direct D→A lateral reversal max step `0.295 rad` vs
  `2.358 rad` at 0 ms, shoulder yaw stays within `±6.84°` and pelvis within
  `±2.16°`; movement-to-idle holds phase at `0.80` while locomotion weight
  fades `1→0` over 100 ms (`max step 0.295` vs `2.358` instant), ending identity.
  Real keyboard sequence, A+D & W+S opposing-input cancellation, and UI slider
  values 80/150 ms verified. Rust `pose-compose` unit test added (17 total).
- **Bounded CA3 corrections (review issue 4):** live contact indications now
  require an active attack window, an enabled attack volume, and a matching
  swept/instant shape window, and never report hits after cancellation or for
  inactive windows/shapes (`inactive_attack_window`, `inactive_collision_shape`,
  `inactive_shape_window`, `no_overlap`); real shape-card disable/enable and
  inactive shape-window cases verified. Interactive attack/shield events
  re-anchor to the wrapped timeline using accumulated elapsed time, so timing
  survives the 600 s wrap: attack started at `599.85 s` advances to `0.15 s`,
  `0.73 s` (strike/recovery, one-shot events fired once) and completes after
  wrap; shield started at `599.9 s` remains active at `0.1/1.1 s` and completes
  at `2.4 s`.
- **Review/verification/artifacts:** `animation_studio_verify.js` **134/134**
  checks pass (129 retained + 5 follow-up checks); Rust `pose-compose` 17 unit,
  `collision.rs` 6 unit, character-studio 11 lib + 34 integration; workspace
  tests, clippy `-D warnings`, `cargo fmt --check` and `grey_hall` zone check
  pass. Performance improvements from `7f6aad0`/`7010d78` preserved; no long
  soak repeated. Visual comparison artifacts:
  `animation_studio_ca3_followup_strafe_comparison.png` (old rotated-walk
  placeholder vs authored right strafe at 4 phases),
  `animation_studio_ca3_followup_authored_directions.png` (forward/right/back/left),
  plus single-frame old/new strafes under `out/review/` and `art/preview/character-studio/`.
  Updated `animation-studio-verification.json`; port 8787 release server restarted
  and served JS/CSS hashes verified (see final handoff).
- **Owner revised sequencing:** V2BM is deferred until the end of Character
  Studio development and is optional rather than a completion requirement; it
  is not used by this authored locomotion set. Stopped for owner visual review
  before beginning F2.


## CA3 follow-up — independent actor facing (target-facing / gaze-only / travel-facing) (2026-12-19)

Bounded offline authoring experiment only; no production combat, damage, GAS,
environmental physics, renderer/network, canonical skeleton, movement or new
artistic animation changes. Owner visual review remains the stop gate before F2.

- **Architecture:** added `ActorFacingConfig`/`ActorFacingResult` in Rust
  `studio.rs` and JS mirror. Actor yaw is a separate world rigid transform
  (`Rz(-yaw)` about `actor_position`) applied once to final FK/skinning,
  sockets, equipment, joint heads, modular parts and attack collision shapes;
  targets (gaze, body, shield/weapon IK, shield facing) remain world-space and
  are converted into actor-local solver space; authored animation targets and
  foot-contact anchors stay actor-local. Composed anatomical poses/rig state
  remain actor-local and claims are untouched. `DirectionalLocomotionConfig`
  adds `movement_frame` (`actor_local` default or `world`) + `actor_yaw_deg`
  and result `world_velocity`/`world_direction_deg` in Rust + JS mirror; travel
  facing converts world velocity to actor-local gait while phase stays
  analytic/unchanged. Smooth NPC turn uses explicit deterministic
  `previous_yaw_deg`/`turn_dt_s` state with shortest-arc 360° wrapping;
  immediate player yaw snaps. Coincident target (`<1e-4 m` horizontal) and
  `body_facing_target: null` loss are flagged with base-yaw fallback.
- **UI/API/export:** section 6 adds actor-facing enable, behavior selector,
  independent body target XYZ, shared-target convenience + shared XYZ, turn
  style (immediate/smooth) and max turn-rate slider, status readout; weapon IK
  now exposes head-relative/world mode + world XYZ and draggable magenta gizmo.
  Section 11 defaults to target-facing, follows the target mannequin by default,
  exposes facing behavior/enable/turn style, and shows facing/movement/gait
  status. Viewport adds blue actor-facing arrow, green world-movement arrow and
  orange head-to-gaze ray with labels. `/api/studio/demo`,
  `/api/studio/evaluate`, `/api/studio/collision/evaluate` and
  `/api/studio/export` carry `actor_facing` / `actor_facing_override`; composed
  export frames include `actor_facing`, and in-place root stripping subtracts
  the rotated world root translation.
- **Rust/JS parity & invariant evidence:** 8 target-facing angles
  (0–315° step 45°) with independent world gaze/IK/shield targets: max
  quaternion `4.21e-8 rad`, joint head `5.79e-8 m`, socket `7.77e-16 m`,
  positions exact; solver/equipment/actor/directional parity true; local
  anatomical pose invariant across angles `5.16e-8 rad`; world heads/sockets/
  equipment rotated exactly once (`≤4.2e-15 m` vs expected transform). IK/shield
  target errors `<7e-16 m`. Gaze-only keeps yaw `0°` while attention solves
  (`-33.13°` yaw). Travel-facing smooth (`previous 0°`, desired `90°`,
  `120°/s`, `dt 0.1 s`) yields `12°` (delta `78°`), local gait `78°`, phase
  `0.5` equal to immediate `90°` yaw; 350°→10° wrap yields `2°`; coincident/lost
  targets fall back to base `15°` with flags; offset actor origin yaw `90°`
  verified. Interactive off-center target `[0.5283, 1.1332]` gives yaw
  `24.995°`; actor-local right strafe stays local direction `90°` with world
  direction `114.995°`, world velocity `[0.7251,-0.3380]`; upper-body attack
  while strafing keeps lower-body pose (`lowerQ 5.16e-8 rad`, `lowerH 0`, no
  lower claims), live contact hit `sword_blade_capsule→target_torso_box` at
  `0.403 s`, both local and Rust async sweeps hit at `0.402504 s`, and
  Rust/browser parity max q `2.98e-8 rad`, head `5.91e-8 m`, socket `6.94e-16 m`.
  Interactive smooth travel-facing yaw advanced `20→88°` over 8 samples with
  continuous phase `0.267→0.400` (wrap) and gaze independent.
- **Verification/tooling:** `animation_studio_verify.js` **141/141** checks pass
  (134 retained + 7 actor-facing checks); Rust `pose-compose` **20** unit (3 new
  actor-frame/world-frame tests), `collision.rs` 6 unit, character-studio 11
  lib + **35** integration (new
  `animation_studio_ca3_followup_actor_facing_angles_strafe_attack_and_export`);
  workspace tests, clippy `-D warnings`, `cargo fmt --check` and `grey_hall`
  zone check pass. Performance fixes from `7f6aad0`/`7010d78` preserved; no
  long soak repeated.
- **Artifacts/stop:** `animation_studio_ca3_followup_actor_facing_angles.png`
  (0/45/90/180/270° target-facing with indicators),
  `animation_studio_ca3_followup_actor_facing_strafe_attack.png` (off-center
  strafing attack contact), five single-angle frames and updated
  `animation-studio-verification.json`. The owner subsequently accepted this
  functionality at `1c3bf16`. Artistic quality remains open and interactive
  gaze FPS is a known, non-blocking issue.

### Character Studio F2 handoff

Opening Animation Studio from the editor selects **From Character Studio**.
The URL fragment carries a snapshot of the recipe. The server validates it;
animation supplies the pose. Active parts, their bind adjustments and
materials follow the body. Standalone `/animation-studio` keeps the CA3
demo. The saved recipe is the source for editing placements, not the
combat collision definition. See [F2 review](character-studio-modular-parts.md#f2-review).


## Character Studio manual equipment authoring follow-up (proposed)

[CS-06U usability/performance follow-up](character-studio-phase-f-acceptance.md#7-owner-re-review--manual-equipment-authoring-and-viewport-performance) builds on existing FK/IK, manual pose editing,
equipment offsets and CA2 performance evidence. Keep one grip/pose
contract across the workspaces, explicit manual vs procedural mode and
claim precedence, persistent item presets/character overrides and GLB
parity. The reported ~17 FPS is from Character Studio movement playback,
not a measured Animation Studio regression. Profile actual owner path
before changes. No new combat/animation architecture or runtime work.
