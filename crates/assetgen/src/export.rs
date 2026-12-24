//! Deterministic GLB (glTF 2.0 binary, metres/Y-up), OBJ and JSON exporters.
use crate::generator::GenerationOutput;
use crate::recipe::MaterialDef;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn pad4(mut data: Vec<u8>, fill: u8) -> Vec<u8> {
    while data.len() % 4 != 0 {
        data.push(fill);
    }
    data
}

fn push_view(buf: &mut Vec<u8>, views: &mut Vec<Value>, data: &[u8], target: Option<u32>) -> usize {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
    let offset = buf.len();
    buf.extend_from_slice(data);
    let mut view = json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": data.len(),
    });
    if let Some(t) = target {
        view["target"] = json!(t);
    }
    views.push(view);
    views.len() - 1
}

fn default_material() -> MaterialDef {
    MaterialDef {
        color: [0.8, 0.8, 0.8],
        metal: 0.0,
        rough: 0.5,
        coat: None,
        double_sided: true,
        texture_set: None,
        emissive: None,
        emissive_strength: None,
        dye_channel: None,
        stiffness: None,
    }
}

pub fn glb_bytes(output: &GenerationOutput) -> Result<Vec<u8>> {
    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views: Vec<Value> = Vec::new();
    let mut accessors: Vec<Value> = Vec::new();
    let mut gl_meshes: Vec<Value> = Vec::new();
    let mut nodes: Vec<Value> = Vec::new();
    let mut material_names: Vec<String> = Vec::new();
    for gm in &output.meshes {
        if !material_names.contains(&gm.material) {
            material_names.push(gm.material.clone());
        }
    }
    let mut images: Vec<Value> = Vec::new();
    let mut textures: Vec<Value> = Vec::new();
    let mut texture_set_maps: BTreeMap<String, [usize; 3]> = BTreeMap::new();
    for gm in &output.meshes {
        let Some(mat) = output.materials.get(&gm.material) else {
            continue;
        };
        let Some(set_name) = mat.texture_set.as_deref() else {
            continue;
        };
        if texture_set_maps.contains_key(set_name) {
            continue;
        }
        let set = output.texture_sets.get(set_name).with_context(|| {
            format!(
                "material '{}' references missing generated texture_set '{set_name}'",
                gm.material
            )
        })?;
        let mut idxs = [0usize; 3];
        for (slot, (suffix, png)) in [
            ("base_color", &set.base_color.png),
            ("normal", &set.normal.png),
            ("metallic_roughness", &set.metallic_roughness.png),
        ]
        .into_iter()
        .enumerate()
        {
            let view = push_view(&mut bin, &mut buffer_views, png, None);
            images.push(json!({
                "bufferView": view,
                "mimeType": "image/png",
                "name": format!("{set_name}_{suffix}"),
            }));
            textures.push(json!({
                "sampler": 0,
                "source": images.len() - 1,
                "name": format!("{set_name}_{suffix}"),
            }));
            idxs[slot] = textures.len() - 1;
        }
        texture_set_maps.insert(set_name.to_string(), idxs);
    }
    let mut material_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut material_docs = Vec::new();
    for (idx, name) in material_names.iter().enumerate() {
        material_index.insert(name.clone(), idx);
        let mat = output
            .materials
            .get(name)
            .cloned()
            .unwrap_or_else(default_material);
        let mut pbr = json!({
            "baseColorFactor": [mat.color[0], mat.color[1], mat.color[2], 1.0],
            "metallicFactor": mat.metal,
            "roughnessFactor": mat.rough,
        });
        if let Some(set_name) = mat.texture_set.as_deref() {
            if let Some([base, normal, orm]) = texture_set_maps.get(set_name) {
                // Dyed materials use a neutral pattern texture multiplied by
                // the material's linear base-color factor; non-dyed texture
                // sets bake their colour directly into the PNG.
                if mat.dye_channel.is_some() {
                    pbr["baseColorFactor"] = json!([mat.color[0], mat.color[1], mat.color[2], 1.0]);
                } else {
                    pbr["baseColorFactor"] = json!([1.0, 1.0, 1.0, 1.0]);
                }
                pbr["metallicFactor"] = json!(1.0);
                pbr["roughnessFactor"] = json!(1.0);
                pbr["baseColorTexture"] = json!({"index": base});
                pbr["metallicRoughnessTexture"] = json!({"index": orm});
                let mut doc = json!({
                    "name": name,
                    "doubleSided": mat.double_sided,
                    "pbrMetallicRoughness": pbr,
                });
                doc["normalTexture"] = json!({"index": normal, "scale": 1.0});
                // Prop patterns store cavity occlusion in the ORM red channel and
                // let dark detail (lead cames, char) mask emission.
                let prop = output
                    .texture_sets
                    .get(set_name)
                    .is_some_and(|t| crate::prop_textures::is_prop_pattern(&t.pattern));
                if prop {
                    doc["occlusionTexture"] = json!({"index": orm, "strength": 1.0});
                }
                if let Some(em) = mat.emissive {
                    doc["emissiveFactor"] = json!(em);
                    if prop {
                        doc["emissiveTexture"] = json!({"index": base});
                    }
                    if let Some(strength) = mat.emissive_strength {
                        doc["extensions"] = json!({
                            "KHR_materials_emissive_strength": {"emissiveStrength": strength}
                        });
                    }
                }
                material_docs.push(doc);
                continue;
            }
        }
        let mut doc = json!({
            "name": name,
            "doubleSided": mat.double_sided,
            "pbrMetallicRoughness": pbr,
        });
        if let Some(coat) = mat.coat {
            doc["extensions"] = json!({"KHR_materials_clearcoat": {"clearcoatFactor": coat}});
        }
        if let Some(em) = mat.emissive {
            doc["emissiveFactor"] = json!(em);
            if let Some(strength) = mat.emissive_strength {
                let ext = doc["extensions"]
                    .as_object_mut()
                    .cloned()
                    .unwrap_or_default();
                let mut map = ext;
                map.insert(
                    "KHR_materials_emissive_strength".into(),
                    json!({"emissiveStrength": strength}),
                );
                doc["extensions"] = Value::Object(map);
            }
        }
        material_docs.push(doc);
    }
    let rig = output.rig.as_ref();
    for gm in &output.meshes {
        let positions: Vec<f32> = gm
            .mesh
            .verts
            .iter()
            .flat_map(|p| {
                [
                    (p[0] * 0.001) as f32,
                    (p[1] * 0.001) as f32,
                    (p[2] * 0.001) as f32,
                ]
            })
            .collect();
        let normals: Vec<f32> = gm
            .mesh
            .normals
            .iter()
            .flat_map(|n| {
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
                [
                    (n[0] / len) as f32,
                    (n[1] / len) as f32,
                    (n[2] / len) as f32,
                ]
            })
            .collect();
        // glTF has no implicit texture repeat: bake the generated texture-set
        // tile repeat into exported TEXCOORD_0 so offline GLB renderers match the
        // Studio texture.repeat preview. Studio preview meshes keep raw [0,1] UVs.
        let uv_repeat = output
            .materials
            .get(&gm.material)
            .and_then(|m| m.texture_set.as_deref())
            .and_then(|name| output.texture_sets.get(name))
            .map(|t| t.repeat)
            .unwrap_or([1.0, 1.0]);
        let uvs: Vec<f32> = gm
            .mesh
            .uvs
            .iter()
            .flat_map(|uv| [(uv[0] * uv_repeat[0]) as f32, (uv[1] * uv_repeat[1]) as f32])
            .collect();
        let indices: Vec<u32> = gm
            .mesh
            .faces
            .iter()
            .flat_map(|f| [f[0], f[1], f[2]])
            .collect();
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for chunk in positions.chunks_exact(3) {
            for k in 0..3 {
                min[k] = min[k].min(chunk[k]);
                max[k] = max[k].max(chunk[k]);
            }
        }
        if positions.is_empty() {
            min = [0.0; 3];
            max = [0.0; 3];
        }
        let pos_bytes: Vec<u8> = positions.iter().flat_map(|v| v.to_le_bytes()).collect();
        let nr_bytes: Vec<u8> = normals.iter().flat_map(|v| v.to_le_bytes()).collect();
        let uv_bytes: Vec<u8> = uvs.iter().flat_map(|v| v.to_le_bytes()).collect();
        let idx_bytes: Vec<u8> = indices.iter().flat_map(|v| v.to_le_bytes()).collect();
        let bv_pos = push_view(&mut bin, &mut buffer_views, &pos_bytes, Some(34962));
        let bv_nr = push_view(&mut bin, &mut buffer_views, &nr_bytes, Some(34962));
        let bv_uv = push_view(&mut bin, &mut buffer_views, &uv_bytes, Some(34962));
        let bv_idx = push_view(&mut bin, &mut buffer_views, &idx_bytes, Some(34963));
        accessors.push(json!({
            "bufferView": bv_pos, "componentType": 5126, "count": positions.len() / 3,
            "type": "VEC3", "min": min, "max": max
        }));
        let acc_pos = accessors.len() - 1;
        accessors.push(json!({
            "bufferView": bv_nr, "componentType": 5126, "count": normals.len() / 3, "type": "VEC3"
        }));
        let acc_nr = accessors.len() - 1;
        accessors.push(json!({
            "bufferView": bv_uv, "componentType": 5126, "count": uvs.len() / 2, "type": "VEC2"
        }));
        let acc_uv = accessors.len() - 1;
        accessors.push(json!({
            "bufferView": bv_idx, "componentType": 5125, "count": indices.len(), "type": "SCALAR"
        }));
        let acc_idx = accessors.len() - 1;
        let mut attributes = json!({
            "POSITION": acc_pos,
            "NORMAL": acc_nr,
            "TEXCOORD_0": acc_uv,
        });
        if let Some(rig) = rig {
            let mw = rig
                .mesh_weights
                .get(&gm.name)
                .with_context(|| format!("rig weights missing for mesh '{}'", gm.name))?;
            ensure!(
                mw.joints.len() == gm.mesh.verts.len() && mw.weights.len() == gm.mesh.verts.len(),
                "rig weight count mismatch for mesh '{}'",
                gm.name
            );
            let j_bytes: Vec<u8> = mw
                .joints
                .iter()
                .flat_map(|v| v.iter().flat_map(|x| x.to_le_bytes()))
                .collect();
            let w_bytes: Vec<u8> = mw
                .weights
                .iter()
                .flat_map(|v| v.iter().flat_map(|x| x.to_le_bytes()))
                .collect();
            let bv_j = push_view(&mut bin, &mut buffer_views, &j_bytes, Some(34962));
            let bv_w = push_view(&mut bin, &mut buffer_views, &w_bytes, Some(34962));
            accessors.push(json!({
                "bufferView": bv_j, "componentType": 5123, "count": mw.joints.len(),
                "type": "VEC4"
            }));
            let acc_j = accessors.len() - 1;
            accessors.push(json!({
                "bufferView": bv_w, "componentType": 5126, "count": mw.weights.len(),
                "type": "VEC4"
            }));
            let acc_w = accessors.len() - 1;
            attributes["JOINTS_0"] = json!(acc_j);
            attributes["WEIGHTS_0"] = json!(acc_w);
        }
        let mat = *material_index.get(&gm.material).unwrap_or(&0);
        gl_meshes.push(json!({
            "name": gm.name,
            "primitives": [{
                "attributes": attributes,
                "indices": acc_idx,
                "material": mat,
                "mode": 4,
            }]
        }));
        let mut node = json!({
            "name": gm.name,
            "mesh": gl_meshes.len() - 1,
            "extras": {"component_id": gm.component_id}
        });
        if rig.is_some() {
            node["skin"] = json!(0);
        }
        nodes.push(node);
    }
    let mut root_nodes: Vec<usize> = (0..nodes.len()).collect();
    let mut skins: Vec<Value> = Vec::new();
    if let Some(rig) = rig {
        let joint_base = nodes.len();
        let mut idx_by_name = BTreeMap::new();
        for (i, j) in rig.joints.iter().enumerate() {
            idx_by_name.insert(j.name.clone(), joint_base + i);
            nodes.push(json!({
                "name": j.name,
                "translation": j.local_translation_m,
                "extras": {
                    "rig_source": j.source,
                    "role": j.role,
                    "rest_mm": j.rest_mm,
                    "chain": j.chain,
                    "spoke": j.spoke,
                    "level": j.level,
                }
            }));
        }
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); rig.joints.len()];
        for (i, j) in rig.joints.iter().enumerate() {
            if let Some(parent) = &j.parent {
                let pidx = *idx_by_name.get(parent).with_context(|| {
                    format!("GLB export: unknown parent '{parent}' for '{}'", j.name)
                })?;
                children[pidx - joint_base].push(joint_base + i);
            } else {
                root_nodes.push(joint_base + i);
            }
        }
        for (i, kids) in children.iter().enumerate() {
            if !kids.is_empty() {
                nodes[joint_base + i]["children"] = json!(kids);
            }
        }
        let mut ibm_bytes = Vec::with_capacity(rig.inverse_bind_matrices.len() * 64);
        for m in &rig.inverse_bind_matrices {
            for v in m {
                ibm_bytes.extend_from_slice(&(*v as f32).to_le_bytes());
            }
        }
        let bv_ibm = push_view(&mut bin, &mut buffer_views, &ibm_bytes, None);
        accessors.push(json!({
            "bufferView": bv_ibm,
            "componentType": 5126,
            "count": rig.inverse_bind_matrices.len(),
            "type": "MAT4"
        }));
        let acc_ibm = accessors.len() - 1;
        skins.push(json!({
            "name": "LAS_Equipment_Rig_v1",
            "skeleton": joint_base,
            "joints": (joint_base..joint_base + rig.joints.len()).collect::<Vec<_>>(),
            "inverseBindMatrices": acc_ibm,
        }));
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let mut extensions_used: Vec<String> = Vec::new();
    if output.materials.values().any(|m| m.coat.is_some()) {
        extensions_used.push("KHR_materials_clearcoat".into());
    }
    if output
        .materials
        .values()
        .any(|m| m.emissive.is_some() && m.emissive_strength.is_some())
    {
        extensions_used.push("KHR_materials_emissive_strength".into());
    }
    let mut doc = json!({
        "asset": {"version": "2.0", "generator": format!("Lantern and Steel {}", output.generator_version)},
        "scene": 0,
        "scenes": [{"nodes": root_nodes}],
        "nodes": nodes,
        "meshes": gl_meshes,
        "materials": material_docs,
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{"byteLength": bin.len()}],
        "extras": {
            "assetGenerator": {
                "status": "experimental",
                "generator_version": output.generator_version,
                "recipe_sha256": output.recipe_sha256,
                "measurements": output.measurements,
                "gates": output.gates,
                "metadata": output.metadata,
            },
            "recipe": output.raw_recipe,
            "resolved_recipe": output.resolved_recipe,
        }
    });
    if let Some(rig) = rig {
        doc["extras"]["equipmentRig"] = json!({
            "contract": rig.contract,
            "schema_version": rig.schema_version,
            "canonical_joint_count": rig.canonical_joint_count,
            "auxiliary_joint_count": rig.auxiliary_joint_count,
            "attachment_sockets": rig.attachment_sockets,
        });
    }
    if !images.is_empty() {
        doc["images"] = json!(images);
        doc["textures"] = json!(textures);
        doc["samplers"] = json!([{
            "magFilter": 9729,
            "minFilter": 9987,
            "wrapS": 10497,
            "wrapT": 10497,
        }]);
    }
    if !skins.is_empty() {
        doc["skins"] = json!(skins);
    }
    if !extensions_used.is_empty() {
        doc["extensionsUsed"] = json!(extensions_used);
    }
    let mut json_bytes = serde_json::to_vec(&doc)?;
    json_bytes = pad4(json_bytes, b' ');
    let bin = pad4(bin, 0);
    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    Ok(out)
}

pub fn obj_bytes(output: &GenerationOutput) -> Vec<u8> {
    let mut lines = String::new();
    lines.push_str("# Lantern and Steel Asset Generator | metres, Y-up, +Z front\n");
    lines.push_str(&format!("# generator: {}\n", output.generator_version));
    lines.push_str(&format!(
        "# status: experimental\n# recipe_sha256: {}\n",
        output.recipe_sha256
    ));
    let mut v_off = 0u32;
    let mut vt_off = 0u32;
    let mut vn_off = 0u32;
    for gm in &output.meshes {
        lines.push_str(&format!("o {}\n", gm.name));
        for p in &gm.mesh.verts {
            lines.push_str(&format!(
                "v {:.7} {:.7} {:.7}\n",
                p[0] * 0.001,
                p[1] * 0.001,
                p[2] * 0.001
            ));
        }
        for uv in &gm.mesh.uvs {
            lines.push_str(&format!("vt {:.6} {:.6}\n", uv[0], uv[1]));
        }
        for n in &gm.mesh.normals {
            lines.push_str(&format!("vn {:.6} {:.6} {:.6}\n", n[0], n[1], n[2]));
        }
        lines.push_str(&format!("usemtl {}\n", gm.material));
        for f in &gm.mesh.faces {
            lines.push_str(&format!(
                "f {}/{}/{} {}/{}/{} {}/{}/{}\n",
                v_off + f[0] + 1,
                vt_off + f[0] + 1,
                vn_off + f[0] + 1,
                v_off + f[1] + 1,
                vt_off + f[1] + 1,
                vn_off + f[1] + 1,
                v_off + f[2] + 1,
                vt_off + f[2] + 1,
                vn_off + f[2] + 1
            ));
        }
        v_off += gm.mesh.verts.len() as u32;
        vt_off += gm.mesh.uvs.len() as u32;
        vn_off += gm.mesh.normals.len() as u32;
    }
    lines.into_bytes()
}

pub fn export_json(output: &GenerationOutput) -> Result<Value> {
    let texture_sets: BTreeMap<String, Value> = output
        .texture_sets
        .iter()
        .map(|(name, t)| {
            (
                name.clone(),
                json!({
                    "pattern": t.pattern,
                    "size": t.size,
                    "repeat": t.repeat,
                    "base_color_sha256": t.base_color_sha256,
                    "normal_sha256": t.normal_sha256,
                    "metallic_roughness_sha256": t.metallic_roughness_sha256,
                    "base_color_png_base64": crate::textures::base64_encode(&t.base_color.png),
                    "normal_png_base64": crate::textures::base64_encode(&t.normal.png),
                    "metallic_roughness_png_base64": crate::textures::base64_encode(&t.metallic_roughness.png),
                }),
            )
        })
        .collect();
    Ok(json!({
        "schema_version": 1,
        "generator_version": output.generator_version,
        "status": "experimental",
        "recipe_sha256": output.recipe_sha256,
        "measurements": output.measurements,
        "recipe": output.raw_recipe,
        "resolved_recipe": output.resolved_recipe,
        "components": output.components,
        "texture_sets": texture_sets,
        "rigging": output.rig.as_ref().map(crate::rigging::preview_json),
        "validation": output.validation,
        "metadata": output.metadata,
        "gates": output.gates,
        "mesh_summaries": output.meshes.iter().map(|m| json!({
            "name": m.name,
            "component_id": m.component_id,
            "material": m.material,
            "triangles": m.mesh.triangles(),
            "vertices": m.mesh.verts.len(),
            "bounds_mm": m.mesh.bounds(),
        })).collect::<Vec<_>>(),
    }))
}
