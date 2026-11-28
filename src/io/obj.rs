use std::fmt::Write;

use crate::kernel::mesh::TriMesh;
use crate::model::scene::SerializedMesh;

pub fn export_obj_and_mtl(meshes: &[(&str, &TriMesh)], base_name: &str) -> (String, String) {
    let mut obj = String::new();
    let mut mtl = String::new();
    let _ = writeln!(obj, "# LocalCAD OBJ Export (units: mm)");
    let _ = writeln!(obj, "mtllib {base_name}.mtl");

    let mut vert_offset = 1u32;
    for (idx, (name, mesh)) in meshes.iter().enumerate() {
        let mat_name = format!("mat_{idx}");
        let c = mesh.vertices.first().map(|v| v.color).unwrap_or([0.8, 0.3, 0.3, 1.0]);
        let _ = writeln!(mtl, "newmtl {mat_name}");
        let _ = writeln!(mtl, "Kd {:.4} {:.4} {:.4}", c[0], c[1], c[2]);
        let _ = writeln!(mtl, "d {:.4}", c[3]);

        let _ = writeln!(obj, "o {name}_{idx}");
        let _ = writeln!(obj, "usemtl {mat_name}");
        for v in &mesh.vertices {
            let _ = writeln!(obj, "v {:.5} {:.5} {:.5}", v.position[0], v.position[1], v.position[2]);
            let _ = writeln!(obj, "vn {:.5} {:.5} {:.5}", v.normal[0], v.normal[1], v.normal[2]);
        }
        for tri in mesh.indices.chunks_exact(3) {
            let a = tri[0] + vert_offset;
            let b = tri[1] + vert_offset;
            let c = tri[2] + vert_offset;
            let _ = writeln!(obj, "f {a}//{a} {b}//{b} {c}//{c}");
        }
        vert_offset += mesh.vertices.len() as u32;
    }
    (obj, mtl)
}

pub fn import_obj(source: &str) -> Result<SerializedMesh, String> {
    let mut positions = Vec::new();
    let mut indices = Vec::new();

    for line in source.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("v ") {
            let nums: Vec<f32> = rest
                .split_whitespace()
                .filter_map(|s| s.parse::<f32>().ok())
                .collect();
            if nums.len() >= 3 {
                positions.push([nums[0], nums[1], nums[2]]);
            }
        } else if let Some(rest) = t.strip_prefix("f ") {
            let poly: Vec<u32> = rest
                .split_whitespace()
                .filter_map(|tok| {
                    let vi = tok.split('/').next()?.parse::<i32>().ok()?;
                    if vi > 0 {
                        Some((vi - 1) as u32)
                    } else if vi < 0 {
                        Some((positions.len() as i32 + vi) as u32)
                    } else {
                        None
                    }
                })
                .collect();
            if poly.len() >= 3 {
                for i in 1..(poly.len() - 1) {
                    indices.push(poly[0]);
                    indices.push(poly[i]);
                    indices.push(poly[i + 1]);
                }
            }
        }
    }

    if positions.is_empty() || indices.is_empty() {
        return Err("OBJ contained no valid geometry".to_string());
    }
    Ok(SerializedMesh { positions, indices })
}
