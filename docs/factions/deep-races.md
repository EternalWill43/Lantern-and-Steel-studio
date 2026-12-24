# Deep races and the PvE campaign

> **Game design, not Studio:** describes the Lantern and Steel game, which is not in this repository; decision ids (D27, Q22, …) refer to the game's own records.

**Status (2026-12-17):** The owner has chosen a PvE-first game featuring five playable deep-cave peoples. Three-way warfare is a possible later direction only after all five are playable and fun. See D27. The campaign details below record the owner's latest working vision, with unresolved details explicitly distinguished from implementation commitments.

## The world and campaign

A diminishing sun has frozen the planetary surface while internal heat keeps parts of the underground habitable. The surface peoples fled downward; native deep civilizations now face repeated incursions into their territory. In the initial PvE game the surface races are opposition, not player factions. The protagonists are anti-heroes drawn from the deep civilizations, which need not be benevolent or morally righteous. The owner cited No Country for Old Men as a tonal reference, not a plot or content source.

The central motivation is to investigate **why the surface peoples keep invading the deep caves**, not a predetermined mission to save the planet or correct its orbit. The player may have to leave familiar geothermal lands and travel upward through territory held by surface peoples. The frozen surface might reach approximately -100 °C (illustrative, not a fixed climate specification); reaching it would require magical and/or alchemical preparation analogous to surviving hot lava tunnels. The invasion's actual cause, final story, timing and whether surface exploration belongs in the first release remain open. Earlier planetary-restoration and surface/sequel concepts are alternatives, not the current campaign premise.

The [Order of the Diminished Sun](order-of-the-diminished-sun.md) remains a candidate surface institution. Its radiance enables agriculture and forests but also attracts organisms that may threaten adjacent settlements. This is a possible source of friction with deep peoples; its exact allegiances and role in the invasion remain open.

## Intended playable roster

Each people has one to five curated classes under D28; see the [class catalogue](../classes/catalogue.md). Dark elves have five selected roles (including Infiltrator, renamed from Rogue in D34); goblins and Lizardmen now each have five selected class concepts (D36, D40); grey dwarf and batfolk class lists remain WIP. The [multi-character party direction](../classes/pack-parties.md) (D35) retains four-body goblins and introduces human pairs as a surface counterpart; D40 selects single-body Lizardmen for now; initial PvE scope is unchanged.

These are five peoples, not five combat classes. Existing classless-start and world-learned profession direction remains separate. Dark elves are the proposed first playable baseline, replacing humans in the intended player-facing role; the existing human movement and animation proof remains useful and is not discarded.

### Dark elves

The earlier dark-grey humanoid alternative did not require conventional elven anatomy or exceptional lifespans. On 2026-12-19 the owner favored elves being individually stronger than humans, citing lifespans of a thousand years or more, little aging and time to refine skills (D35). Exact lifespan and physiology by elven people remain open. Earlier thermal and gas-neutralizing magic proposals allow habitation near magma and in otherwise dangerous geothermal regions. Their society can be cruel; slavery is a proposed institution/racial feature and an enslaved starting background is a possibility. Ownership, escape, autonomy, economic rules and multiplayer safeguards are undecided. Slavery is coercive, not ordinary paid employment. No implementation is authorized.

**Houses, not Great Houses:** the owner rejected the Elder Scrolls-style ideological Great Houses model. Houses are extended family clans, inspired by the owner's conception of large Chinese family households in the Three Kingdoms era. A household might contain roughly 10–50 people; architecture should favor shared manors and relatively few small individual houses. Do not assign fixed ideological or economic specialties to Houses. Exact names, kinship, inheritance, household composition and political organization remain open.

### Grey dwarves

Highly antisocial and territorial; they build walls around territory they choose to occupy. This may cut off formerly shared passages. Construction, territorial mechanics and how disputes are resolved are open; unrestricted player-built walls are not approved.

### Goblins

Rapid reproduction, inexpensive/expendable individual bodies, and a tendency to live and act in groups. The owner clarified on 2026-12-19 that goblins should be shoddy, disposable, impulsive creatures, readily manipulated by intelligent malevolent figures such as mages (D36). This is characterization, not a settled mind-control mechanic. Their five selected class concepts are Scrapper, Brewmaster, Trapper, Shaman and Slinger; see [role and art direction](../classes/catalogue.md#goblin-classes-and-visual-direction). A player controls a pack of four, switching first-person control with keys 1–4; inactive bodies receive orders/leader callouts. Each is inferior to a specialist; the pack gains flexibility and coordination. Preserve the detailed [goblin pack proposal](geopolitical-blocs.md#goblin-pack--distinctive-playable-race-proposal). Replacement, individual progression, vulnerability and aggregate balance remain open. Halflings are the surface counterpart, also four bodies per player; see [pack parties and group HUD](../classes/pack-parties.md). The existing body/controller architecture is relevant but does not implement the pack.

### Lizardmen

Replace cave orcs in the initial deep roster. Heat-associated predators that prey on living organisms and may practice cannibalism. Warm geothermal margins are a plausible habitat; ordinary reptile biology does not imply immunity to extreme heat. Thermal perception is an earlier candidate. Diet, physiology, temperature limits and gameplay remain open. D40 selects one character per player for now and five classes: Warmonger, Prowler, Impaler, Spiritcaller and Ravager. Their approved loosely armored geothermal hunter-warrior aesthetic emphasizes reptilian anatomy and bone and volcanic material cues. Natural armor, thermal hunting, tail/claw/bite attacks and feeding-related mechanics are exploratory. See [class roles and visual direction](../classes/catalogue.md#lizardman-classes-and-visual-direction).

### Batfolk

A vertical, darkness-adapted people requiring perches and food more than conventional houses. Their unique proposed capability is perching on high dark ceilings; whether to require authored perch points or suitable natural surfaces remains open. Echolocation is the proposed sense: emit sound and interpret returns; real bats also have vision. Flight, climbing, body/camera orientation, occlusion, range and rendering are not settled.

**Physical growth with level:** the owner wants batfolk to literally become larger as they level, with increased food needs and larger insects as prey. Insects are more abundant in human lands, creating a reason for batfolk to venture into hostile territory. The ecological relationship with the Order's agricultural sanctuaries is a candidate implication. Growth curve, adult size, whether growth is continuous or tiered, hitboxes, clearance, reach, gear, diet and food costs require design and testing. Do not infer that ordinary mosquitoes can support humanoid-sized bats.

## Scope and future warfare

The initial experience is PvE, not three-way faction PvP. All five deep races should be playable and fun before considering a later transition or expansion to a three-way war game. No commitment has been made to that transition, its rules, or the roster of later playable factions. The [earlier three-bloc proposal](geopolitical-blocs.md) remains a deferred reference; cave orcs and its other race assignments are not the current PvE roster.

No code, assets, movement, networking, world generation or class system changes are authorized by this documentation decision. Exact racial implementations and release order beyond the proposed dark elf baseline remain to be decided.
