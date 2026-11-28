use crate::kernel::mesh::TriMesh;

/// Exports meshes into a spec-compliant Binary glTF 2.0 (.glb) file (converted to Y-up meters per glTF spec)
pub fn export_glb(meshes: &[(&str, &TriMesh)]) -> Vec<u8> {
    let mut bin = Vec::<u8>::new();
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();
    let mut materials = Vec::new();
    let mut gltf_meshes = Vec::new();
    let mut nodes = Vec::new();

    for (idx, (name, mesh)) in meshes.iter().enumerate() {
        if mesh.is_empty() {
            continue;
        }
        // Positions (convert Z-up mm -> Y-up meters: (x, z, -y) * 0.001)
        let pos_offset = bin.len();
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for v in &mesh.vertices {
            let p = [v.position[0] * 0.001, v.position[2] * 0.001, -v.position[1] * 0.001];
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
                bin.extend_from_slice(&p[k].to_le_bytes());
            }
        }
        let pos_len = bin.len() - pos_offset;
        while bin.len() % 4 != 0 { bin.push(0); }

        let norm_offset = bin.len();
        for v in &mesh.vertices {
            let n = [v.normal[0], v.normal[2], -v.normal[1]];
            for f in n {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let norm_len = bin.len() - norm_offset;
        while bin.len() % 4 != 0 { bin.push(0); }

        let idx_offset = bin.len();
        for &i in &mesh.indices {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - idx_offset;
        while bin.len() % 4 != 0 { bin.push(0); }

        let bv_pos = buffer_views.len();
        buffer_views.push(serde_json::json!({ "buffer": 0, "byteOffset": pos_offset, "byteLength": pos_len, "target": 34962 }));
        let bv_norm = buffer_views.len();
        buffer_views.push(serde_json::json!({ "buffer": 0, "byteOffset": norm_offset, "byteLength": norm_len, "target": 34962 }));
        let bv_idx = buffer_views.len();
        buffer_views.push(serde_json::json!({ "buffer": 0, "byteOffset": idx_offset, "byteLength": idx_len, "target": 34963 }));

        let acc_pos = accessors.len();
        accessors.push(serde_json::json!({
            "bufferView": bv_pos, "componentType": 5126, "count": mesh.vertices.len(),
            "type": "VEC3", "min": min, "max": max
        }));
        let acc_norm = accessors.len();
        accessors.push(serde_json::json!({
            "bufferView": bv_norm, "componentType": 5126, "count": mesh.vertices.len(),
            "type": "VEC3"
        }));
        let acc_idx = accessors.len();
        accessors.push(serde_json::json!({
            "bufferView": bv_idx, "componentType": 5125, "count": mesh.indices.len(),
            "type": "SCALAR"
        }));

        let c = mesh.vertices.first().map(|v| v.color).unwrap_or([0.8, 0.3, 0.3, 1.0]);
        let mat_idx = materials.len();
        materials.push(serde_json::json!({
            "pbrMetallicRoughness": {
                "baseColorFactor": c,
                "metallicFactor": 0.05,
                "roughnessFactor": 0.55
            }
        }));

        let mesh_idx = gltf_meshes.len();
        gltf_meshes.push(serde_json::json!({
            "name": name,
            "primitives": [{
                "attributes": { "POSITION": acc_pos, "NORMAL": acc_norm },
                "indices": acc_idx,
                "material": mat_idx
            }]
        }));
        nodes.push(serde_json::json!({ "name": format!("{name}_{idx}"), "mesh": mesh_idx }));
    }

    let node_indices: Vec<usize> = (0..nodes.len()).collect();
    let json_val = serde_json::json!({
        "asset": { "version": "2.0", "generator": "LocalCAD" },
        "scene": 0,
        "scenes": [{ "nodes": node_indices }],
        "nodes": nodes,
        "meshes": gltf_meshes,
        "materials": materials,
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{ "byteLength": bin.len() }]
    });
    let mut json_bytes = serde_json::to_vec(&json_val).unwrap_or_default();
    while json_bytes.len() % 4 != 0 { json_bytes.push(b' '); }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());

    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes()); // JSON
    glb.extend_from_slice(&json_bytes);

    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E4942u32.to_le_bytes()); // BIN
    glb.extend_from_slice(&bin);
    glb
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::csg::evaluate_node_world;
    use crate::model::scene::{PrimitiveType, SceneNode, ShapeMode};
    use glam::Vec3;

    #[test]
    fn glb_export_has_valid_header_and_json() {
        let box_node = SceneNode::new_primitive(PrimitiveType::Box, ShapeMode::Solid, Vec3::ZERO);
        let mesh = evaluate_node_world(&box_node);
        let glb = export_glb(&[("Box", &mesh)]);
        assert_eq!(&glb[0..4], b"glTF");
        let jlen = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let json_str = std::str::from_utf8(&glb[20..20 + jlen]).unwrap();
        assert!(json_str.contains("\"generator\":\"LocalCAD\""));
    }
}
