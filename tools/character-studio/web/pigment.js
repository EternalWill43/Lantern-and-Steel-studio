// Thirteen portable garment folders would otherwise upload the same 4 MiB
// base level thirteen times. Only share atlases verified by the loader.
const partDiffuse = (() => {
  const maps = new Map();
  return (part, error) => {
    const url = part?.material?.textures?.diffuse?.url;
    if (!url) return null;
    const key = part.part_id.startsWith('watch_') && part.source_hashes?.atlas_sha256 || url;
    if (!maps.has(key)) {
      const tex = new THREE.TextureLoader().load(url, undefined, undefined, error);
      tex.colorSpace = THREE.SRGBColorSpace;
      maps.set(key, tex);
    }
    return maps.get(key);
  };
})();

// Only hm08 eye islands need magnification. GLB bakes this into TEXCOORD_0.
const applyPigment = (() => {
  const maps = new Map();
  return (material, key, look) => {
    let map = null;
    if (look === 'deep' && (key === 'skin' || key === 'eyes')) {
      map = maps.get(key);
      if (!map) {
        map = new THREE.TextureLoader().load(`/api/pigment/${key}`);
        map.colorSpace = THREE.SRGBColorSpace;
        if (key === 'eyes') {
          map.repeat.set(16, 16);
          map.offset.set(-12, -14.5);
        }
        maps.set(key, map);
      }
    }
    if (material.map !== map) {
      material.map = map;
      material.needsUpdate = true;
    }
  };
})();
