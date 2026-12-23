Bundled runtime assets and provenance
=====================================

Public player archives include only the minimal Test Road runtime set that the
client actually opens:

- `assets/textures/{karst,road,growth,lightprints,clusters}`: Test Road
  environment, paving, growth and lightprint textures from the repository's
  existing validated movement build.
- `assets/models`: the small static prop library (lamps, houses, fountain,
  guards) used by Test Road.
- `assets/sprites/peasant_gen`: selectable humanoid fallback pack used by the
  launcher for local/NPC presentation.
- `assets/sprites/mannequin8`: runtime DDS frames for the remote-player pack
  used by the online client; PNG alternates are not shipped.
- `assets/sprites/peasant/lantern.png`: held-lantern billboard.
- `assets/audio/footsteps`: first-person boots and barefoot PCM banks plus
  manifests. Banks were generated with OpenMOSS MOSS-SoundEffect v2.0
  (Apache-2.0 model) from captions in `art/lab/audio/presets/` and processed
  locally with SoundBot v2.1.0; SoundBot is not linked or redistributed.
- `data/zones/test_road.ron`, `test_road.growth`, `data/profiles/*.ron`,
  `data/art/sprite.json`, `data/organisms/*`: authoritative Test Road and
  shared definition data.

No unreviewed character-studio donors, native-3D experimental assets, mocap
donor footage, authoring tools, Puppet/Character Studio packs or unreviewed
experimental art packs are included. Existing project documents record the
individual generation and review history for these asset families.
