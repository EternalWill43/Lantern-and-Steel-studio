# Geopolitical factions and playable peoples

> **Game design, not Studio:** describes the Lantern and Steel game, which is not in this repository; decision ids (D27, Q22, …) refer to the game's own records.

Status: deferred exploratory proposal, 2026-12-17. D27 establishes [five deep peoples and PvE first](deep-races.md); reconsider three-way warfare only after all five are playable and fun. The earlier roster and labels below are preserved as historical alternatives, not the initial playable roster.

## Foundational conflict

The diminishing sun froze the surface, forcing its peoples underground. Native subterranean civilizations may accept the original migration as necessary without accepting indefinite expansion deeper into their ancestral territories. The descendants of refugees are not automatically morally justified in territorial disputes. Humans are not necessarily the protagonists from the world's perspective. Deep peoples are not inherently evil.

Three possible geopolitical blocs (working labels only):

| Bloc | Proposed peoples | Interests |
|---|---|---|
| Descended | Humans, elves, halflings, dwarves, gnomes | Security, settlement, agricultural expansion, access to deeper resources |
| Deepborn | Dark elves, grey dwarves, cave orcs, goblins, one original deep race TBD | Sovereignty, native ecosystems, geothermal resources, territorial defense |
| Unbound | Frogmen, ratfolk, ogres, trolls, surface orcs | Independence and competing claims; possible loose confederation, disruptive third power |

Surface orcs and cave orcs are intentionally distinguished. Membership is a proposed predominant allegiance, not necessarily biologically determined. Mixed settlements, neutral communities, internal disagreement, mercenaries and defectors are possible. The third bloc needs a positive reason to cooperate beyond being a nuisance to the other two. The origins of its peoples and relationships with the initial Descent are open.

The Order of the Diminished Sun (see [separate document](order-of-the-diminished-sun.md)) is a religious/ecological institution, not automatically equivalent to a geopolitical faction. Its sanctuaries may benefit surface peoples while disrupting local ecology and native sovereignty.

## Story and PvP

Potential conflicts center on inhabited caverns, choke points, water, fertile sediment, geothermal systems, trade routes, and the spread of artificially lit ecosystems. All sides should have understandable interests, internal disagreements and civilian lives.

Three-sided territorial competition is a possible PvP foundation; it does not require global unrestricted PvP. Consider contested frontiers, faction objectives, supply lines, diplomacy, neutral trade areas, anti-griefing protection and population imbalance. Rules, opt-in/mandatory participation, faction switching and victory conditions are undecided. The world should remain viable as a PvE or single-player game if MMO scope changes.

## Distinct playable peoples

Each people may have characteristic senses, locomotion, abilities and a small set of classes/archetypes. Asymmetry should change the experience of inhabiting the world, not only statistics or appearance. Existing ideas for dark elves' thermal/geochemical adaptations and earlier cat/lizard/bat sensory concepts remain exploratory; their place in the roster is not established.

Use original identities for additional subterranean peoples. Do not use illithid/mind flayer, Froglok or Ratonga names or reproduce their distinctive fictional designs. Frogmen and ratfolk are generic working descriptors. An original deep race could use vibration or pressure sensing, unusual physiology and a native ecology, rather than copying a tentacled psychic humanoid. Final names and designs require separate review.

## Goblin pack — distinctive playable-race proposal

Updated 2026-12-18: halflings are the surface counterpart and share the four-body premise. See D29 and [pack parties](../classes/pack-parties.md) for individual HP/resource display within one group slot. The initial PvE roster remains unchanged.

One goblin player controls a persistent group of four goblins instead of one body. Keys 1–4 switch the active first-person viewpoint and direct input to the corresponding goblin. Switching is not teleportation: each body retains its actual location, facing, state, equipment and vulnerability. The remaining goblins act under AI orders, e.g. follow, hold, regroup, defend, retreat or move to a designated position. Leader callouts are a possible in-world command mechanism.

Four goblins can cover multiple roles quickly, but each is weaker at its role than a dedicated specialist. Example only: shield bearer, skirmisher, ranged fighter, support. Avoid making the pack automatically four full-strength player characters or four independent resource-gathering accounts. Balance at the player/pack level, test aggregate combat output and action economy, limit unattended autonomy and prevent remote switching from bypassing sensory information or encounter rules.

Possible design questions: command range and audibility, switching restrictions, line of sight, separated bodies, individual downing/death and replacement, pack wipe, inventory ownership, experience and progression, loot, navigation, friendly collision, stealth, latency, disconnects, party slots and matchmaking. A disconnected player's four actors must not become free autonomous farm bots.

Technical implications (not implementation tasks): one authenticated player/session with four authoritative actor IDs and a validated active-control binding; camera, audio listener and local prediction follow the selected actor. Inactive actors still participate in server simulation, collision and interest management. Four bodies per goblin player affect replication, NPC/actor budgets, pathfinding and persistence; capacity estimates must count bodies as well as connections. Prototype with one pack before pursuing a networked implementation.

## Scope

The faction roster and goblin pack are design candidates only. No immediate code, combat, art or networking changes are authorized by this document. The human movement/animation prototype remains useful engineering evidence; the proposed player-facing baseline is now dark elves. No separate racial implementation milestone is authorized here.
