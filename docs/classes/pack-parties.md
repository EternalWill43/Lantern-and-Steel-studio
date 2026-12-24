# Multi-character parties — group HUD concept

> **Game design, not Studio:** describes the Lantern and Steel game, which is not in this repository; decision ids (D27, Q22, …) refer to the game's own records.

**Status: design direction and illustrative UI concept, updated 2026-12-19.** See D29, D35. Goblins are a deep playable people; halflings are their surface-folk counterpart, initially NPC opposition under D27. Future playable halflings would share the four-body premise. This does not commit to a surface release.

## One player, one, two or four bodies

The owner favors the choice of playing one, two or four characters at a time, with the power of an individual divided when controlling more than one. Humans are intended as two-character partnerships, illustrated by a frontline soldier and archer; the owner leans toward switching between partners as with goblins/halflings, but has not settled the control scheme. Dragon's Dogma's player/pawn pairing is a reference for the partnership, not a specification for AI. Goblins and halflings retain four bodies per player. D40 selects one character per player for Lizardmen for now. Elves are intended to be individually stronger than humans, reflecting exceptional lifespans and time to refine skills. A single-elf baseline is a natural comparison, but the exact available counts by race and whether count is a free choice or race-bound remain open. Other unassigned racial body counts and literal 50%/25% stat multipliers remain unsettled. Aggregate power, coordination, simultaneous actions and vulnerability need testing.

## One player, four bodies

The existing goblin proposal uses keys 1–4 to switch the active first-person perspective between four independently positioned members, with leader callouts/orders for inactive bodies. Each member is weaker than a specialist. Halflings likewise comprise four miniature party members; whether their exact controls, abilities or autonomy differ is open. D36 selects five [goblin class concepts](catalogue.md#goblin-classes-and-visual-direction); class ownership per body, mixed or duplicate classes, and exact pack composition remain open. The lore of impulsive, easily manipulated goblins does not establish player-facing mind control.

A pair or pack counts as one player slot in the group UI. The bodies remain independently vulnerable; the player needs to see each body's health rather than only an aggregate pool. A six-player group was the owner's example, not a finalized maximum.

## Group window illustration

Five ordinary player rows and one four-member pack row: six player slots, nine bodies. The generated discussion mockup illustrated red HP bars and blue mana bars for each individual, with the four goblins visibly nested in a single group row.

```text
GROUP                       HP         MP
1  Player A                [======]   [====]
2  Player B                [====  ]   [=== ]
3  Goblin pack
     1  Goblin A           [===]      [== ]
     2  Goblin B           [== ]      [===]
     3  Goblin C           [=  ]      [== ]
     4  Goblin D           [===]      [=  ]
4  Player C                [======]   [====]
5  Player D                [===== ]   [==  ]
6  Player E                [====  ]   [====]
```

The compact grouping is the important idea, not the mockup's fantasy ornamentation, portraits, sample names, values or exact row height. Those are illustrative and not final art direction. A halfling pack would use the same grouped representation; a human pair would expose two bodies within one slot. No requirement that all bodies use mana is established; show relevant resource bars when defined.

## NPC squad counterpart (2026-12-20)

The owner wants goblin NPCs to operate in four-member squads as players
eventually will. The illustrative 20-goblin encounter comprises five
squads with frontline scrappers, ranged/support/reserve behavior and a
friendly independent cyclops. See tactical navigation.
NPC squad membership and encounter coordination do not establish player
pack ownership, input switching, class composition, aggregate power or
companion autonomy rules. These remain separate gates.

**Morale follow-up:** tactical combat AI proposes individual
NPC morale influenced by perceived squad events, with retreat and
reinforcement/rally behavior. D46 physical bodies enable real frontage
and flank pressure. NPC morale is not a shared player-pack health pool
or a decision to seize player control; exact player companion morale
and autonomy remain separately gated.

## Open design and engineering questions

- Active-body indicator, target selection, healing/buff targeting, dead/missing members, status effects, keyboard shortcuts, readability at 1080p, and collapsed/expanded layout.
- Pack-wide versus individual classes, equipment, progression, death and replacement; autonomy and action-economy balance.
- One authenticated controller/session with multiple authoritative bodies and one active input binding is the existing pack proposal; exact human switching and companion autonomy are open. Existing body/controller proposal assumes one owned body and therefore needs a design extension, not four separate player logins. Switching must preserve body state, actual position and perceptual disclosure. Capacity and group limits must distinguish player slots from actor counts.
- Proposed acceptance test: depict six player slots with one four-body pack, show independent health changes and active control, and confirm that UI grouping never hides individual vulnerability. Compare one specialist, a two-body partnership and a four-body pack in representative encounters; evaluate independent state, control usability and aggregate power without assuming fixed numerical multipliers. Later exercise the same scenario online; no implementation or measured performance is claimed.

The original [goblin control proposal](../factions/geopolitical-blocs.md#goblin-pack--distinctive-playable-race-proposal) owns the earlier detailed concept. This document extends it to halflings, human partnerships and the group HUD without adopting the deferred three-way-war roster.
