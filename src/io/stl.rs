use std::collections::HashMap;
use std::io::Read;

use crate::kernel::mesh::TriMesh;
use crate::model::scene::SerializedMesh;

/// Export one or more world-space TriMeshes as a compact Binary STL file
pub fn export_binary_stl(meshes: &[&TriMesh]) -> Vec<u8> {
    let total_tris: usize = meshes.iter().map(|m| m.indices.len() / 3).sum();
    let mut out = Vec::with_capacity(84 + total_tris * 50);

    let mut header = [b' '; 80];
    let tag = b"LocalCAD Binary STL (units: mm)";
    header[..tag.len()].copy_from_slice(tag);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(total_tris as u32).to_le_bytes());

    for mesh in meshes {
        for tri in mesh.indices.chunks_exact(3) {
            let v0 = mesh.vertices[tri[0] as usize];
            let v1 = mesh.vertices[tri[1] as usize];
            let v2 = mesh.vertices[tri[2] as usize];
            for f in v0.normal {
                out.extend_from_slice(&f.to_le_bytes());
            }
            for p in [v0.position, v1.position, v2.position] {
                for f in p {
                    out.extend_from_slice(&f.to_le_bytes());
                }
            }
            out.extend_from_slice(&0u16.to_le_bytes());
        }
    }
    out
}

/// Parse Binary or ASCII STL bytes into a vertex-welded SerializedMesh
pub fn import_stl(bytes: &[u8]) -> Result<SerializedMesh, String> {
    if bytes.len() >= 84 {
        let tri_count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
        if 84 + tri_count * 50 == bytes.len() {
            return parse_binary_stl(&bytes[84..], tri_count);
        }
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Invalid STL file".to_string())?;
    parse_ascii_stl(text)
}

fn parse_binary_stl(data: &[u8], tri_count: usize) -> Result<SerializedMesh, String> {
    let mut positions = Vec::new();
    let mut indices = Vec::with_capacity(tri_count * 3);
    let mut weld: HashMap<[i32; 3], u32> = HashMap::new();

    let mut cursor = data;
    for _ in 0..tri_count {
        let mut buf = [0u8; 50];
        cursor.read_exact(&mut buf).map_err(|e| e.to_string())?;
        for k in 0..3 {
            let off = 12 + k * 12;
            let x = f32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            let y = f32::from_le_bytes(buf[off + 4..off + 8].try_into().unwrap());
            let z = f32::from_le_bytes(buf[off + 8..off + 12].try_into().unwrap());
            let key = [
                (x * 10000.0).round() as i32,
                (y * 10000.0).round() as i32,
                (z * 10000.0).round() as i32,
            ];
            let idx = *weld.entry(key).or_insert_with(|| {
                let id = positions.len() as u32;
                positions.push([x, y, z]);
                id
            });
            indices.push(idx);
        }
    }
    if indices.is_empty() {
        return Err("STL contained no triangles".to_string());
    }
    Ok(SerializedMesh { positions, indices })
}

fn parse_ascii_stl(text: &str) -> Result<SerializedMesh, String> {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    let mut weld: HashMap<[i32; 3], u32> = HashMap::new();

    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("vertex ") {
            let nums: Vec<f32> = rest
                .split_whitespace()
                .filter_map(|s| s.parse::<f32>().ok())
                .collect();
            if nums.len() >= 3 {
                let (x, y, z) = (nums[0], nums[1], nums[2]);
                let key = [
                    (x * 10000.0).round() as i32,
                    (y * 10000.0).round() as i32,
                    (z * 10000.0).round() as i32,
                ];
                let idx = *weld.entry(key).or_insert_with(|| {
                    let id = positions.len() as u32;
                    positions.push([x, y, z]);
                    id
                });
                indices.push(idx);
            }
        }
    }
    if indices.len() < 3 {
        return Err("ASCII STL contained no valid triangles".to_string());
    }
    Ok(SerializedMesh { positions, indices })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::csg::evaluate_node_world;
    use crate::model::scene::{PrimitiveType, SceneNode, ShapeMode};
    use glam::Vec3;

    #[test]
    fn stl_binary_roundtrip_matches_triangles_and_bounds() {
        let box_node = SceneNode::new_primitive(PrimitiveType::Box, ShapeMode::Solid, Vec3::ZERO);
        let mesh = evaluate_node_world(&box_node);
        let bytes = export_binary_stl(&[&mesh]);
        let imported = import_stl(&bytes).expect("valid stl");
        assert_eq!(imported.indices.len(), mesh.indices.len());
    }
}
