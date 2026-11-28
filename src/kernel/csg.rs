use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use glam::{Mat4, Vec3};
use manifold_rust::linalg::{Mat3x4, Vec3 as MVec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::OpType;

use crate::kernel::mesh::{TriMesh, Vertex};
use crate::kernel::primitives::build_primitive_manifold;
use crate::model::palette::color_to_rgba_f32;
use crate::model::scene::{SceneNode, ShapeMode, Transform3D};

/// Deterministic content hash of a node's geometry-affecting fields (excludes world transform!)
pub fn node_content_hash(node: &SceneNode) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    hash_node_inner(node, false, &mut h);
    h.finish()
}

fn hash_node_inner(node: &SceneNode, include_transform: bool, h: &mut impl Hasher) {
    match node {
        SceneNode::Primitive(p) => {
            0u8.hash(h);
            p.primitive_type.hash(h);
            p.mode.hash(h);
            p.color.hash(h);
            p.transparent.hash(h);
            if include_transform {
                for v in p.transform.position { v.to_bits().hash(h); }
                for v in p.transform.rotation { v.to_bits().hash(h); }
                for v in p.transform.scale { v.to_bits().hash(h); }
            }
            p.params.length.to_bits().hash(h);
            p.params.width.to_bits().hash(h);
            p.params.height.to_bits().hash(h);
            p.params.radius.to_bits().hash(h);
            p.params.steps.hash(h);
            p.params.sides.hash(h);
            p.params.bevel.to_bits().hash(h);
            p.params.bevel_segments.hash(h);
            p.params.top_radius.to_bits().hash(h);
            p.params.base_radius.to_bits().hash(h);
            p.params.tube.to_bits().hash(h);
            p.params.wall_thickness.to_bits().hash(h);
            p.params.points.hash(h);
            p.params.inner_radius.to_bits().hash(h);
            p.params.text.hash(h);
            p.params.font_style.hash(h);
            p.params.contours.len().hash(h);
            for c in &p.params.contours {
                c.len().hash(h);
                for pt in c {
                    pt[0].to_bits().hash(h);
                    pt[1].to_bits().hash(h);
                }
            }
            p.params.subtract_contours.len().hash(h);
            for c in &p.params.subtract_contours {
                c.len().hash(h);
                for pt in c {
                    pt[0].to_bits().hash(h);
                    pt[1].to_bits().hash(h);
                }
            }
            p.params.twist_degrees.to_bits().hash(h);
            p.params.scale_top.to_bits().hash(h);
            p.params.revolve_degrees.to_bits().hash(h);
            p.params.revolve_offset.to_bits().hash(h);
            if let Some(ref im) = p.params.imported_mesh {
                im.positions.len().hash(h);
                im.indices.len().hash(h);
                for pos in im.positions.iter().take(16) {
                    for f in pos { f.to_bits().hash(h); }
                }
            }
        }
        SceneNode::Group(g) => {
            1u8.hash(h);
            g.mode.hash(h);
            g.color.hash(h);
            g.multicolor.hash(h);
            g.transparent.hash(h);
            if include_transform {
                for v in g.transform.position { v.to_bits().hash(h); }
                for v in g.transform.rotation { v.to_bits().hash(h); }
                for v in g.transform.scale { v.to_bits().hash(h); }
            }
            g.children.len().hash(h);
            for child in &g.children {
                hash_node_inner(child, true, h);
            }
        }
    }
}

fn glam_to_m_mat3x4(m: Mat4) -> Mat3x4 {
    let c = m.to_cols_array_2d();
    Mat3x4::from_cols(
        MVec3::new(c[0][0] as f64, c[0][1] as f64, c[0][2] as f64),
        MVec3::new(c[1][0] as f64, c[1][1] as f64, c[1][2] as f64),
        MVec3::new(c[2][0] as f64, c[2][1] as f64, c[2][2] as f64),
        MVec3::new(c[3][0] as f64, c[3][1] as f64, c[3][2] as f64),
    )
}

fn transform_manifold(m: Manifold, t: &Transform3D) -> Manifold {
    let mat = t.to_mat4();
    if (mat - Mat4::IDENTITY).abs_diff_eq(Mat4::ZERO, 1e-6) {
        return m;
    }
    m.transform(&glam_to_m_mat3x4(mat))
}

fn eval_manifold_recursive(
    node: &SceneNode,
    apply_own_transform: bool,
    color_map: &mut HashMap<u32, [f32; 4]>,
    fallback_color: [f32; 4],
) -> Manifold {
    match node {
        SceneNode::Primitive(p) => {
            let mut man = build_primitive_manifold(p.primitive_type, &p.params).as_original();
            let oid = man.original_id();
            if oid >= 0 {
                color_map.insert(oid as u32, color_to_rgba_f32(p.color, p.transparent));
            }
            if apply_own_transform {
                man = transform_manifold(man, &p.transform);
            }
            man
        }
        SceneNode::Group(g) => {
            let mut solids = Vec::new();
            let mut holes = Vec::new();
            let group_rgba = color_to_rgba_f32(g.color, g.transparent);

            for child in &g.children {
                let mut child_map = HashMap::new();
                let child_man = eval_manifold_recursive(child, true, &mut child_map, group_rgba);
                if child_man.is_empty() {
                    continue;
                }
                if g.multicolor {
                    color_map.extend(child_map);
                } else {
                    for oid in child_map.keys() {
                        color_map.insert(*oid, group_rgba);
                    }
                }
                match child.mode() {
                    ShapeMode::Solid => solids.push(child_man),
                    ShapeMode::Hole => holes.push(child_man),
                }
            }

            let mut combined = if !solids.is_empty() {
                let solid_union = if solids.len() == 1 {
                    solids.into_iter().next().unwrap()
                } else {
                    Manifold::batch_boolean(&solids, OpType::Add)
                };
                if holes.is_empty() {
                    solid_union
                } else {
                    let hole_union = if holes.len() == 1 {
                        holes.into_iter().next().unwrap()
                    } else {
                        Manifold::batch_boolean(&holes, OpType::Add)
                    };
                    solid_union.difference(&hole_union)
                }
            } else if !holes.is_empty() {
                if holes.len() == 1 {
                    holes.into_iter().next().unwrap()
                } else {
                    Manifold::batch_boolean(&holes, OpType::Add)
                }
            } else {
                let _ = fallback_color;
                Manifold::empty()
            };

            if !g.multicolor && !combined.is_empty() {
                // Re-register uniform group color if any newly produced IDs appear
                if combined.original_id() >= 0 {
                    color_map.insert(combined.original_id() as u32, group_rgba);
                }
            }

            if apply_own_transform && !combined.is_empty() {
                combined = transform_manifold(combined, &g.transform);
            }
            combined
        }
    }
}

/// Evaluates a SceneNode into its local-space `TriMesh` (its own `transform` is NOT baked in,
/// so moving/rotating/scaling a node at 120 FPS never recomputes CSG!).
pub fn evaluate_node_local(node: &SceneNode) -> TriMesh {
    let default_rgba = match node.mode() {
        ShapeMode::Solid => color_to_rgba_f32(node.color(), node.transparent()),
        ShapeMode::Hole => [0.58, 0.64, 0.70, 0.45],
    };

    let mut color_map = HashMap::new();
    let man = eval_manifold_recursive(node, false, &mut color_map, default_rgba);
    if man.is_empty() {
        return TriMesh::empty();
    }

    let gl = man.get_mesh_gl(-1);
    let num_prop = gl.num_prop as usize;
    let num_vert = gl.num_vert();
    if num_prop < 3 || num_vert == 0 || gl.tri_verts.is_empty() {
        return TriMesh::empty();
    }

    let mut positions = Vec::with_capacity(num_vert);
    for v in 0..num_vert {
        let o = v * num_prop;
        positions.push([
            gl.vert_properties[o],
            gl.vert_properties[o + 1],
            gl.vert_properties[o + 2],
        ]);
    }

    let is_hole = node.mode() == ShapeMode::Hole;
    let is_multicolor = match node {
        SceneNode::Group(g) => g.multicolor,
        SceneNode::Primitive(_) => false,
    };

    let mut vertices = Vec::with_capacity(gl.tri_verts.len());
    let mut indices = Vec::with_capacity(gl.tri_verts.len());

    // Build per-triangle color lookup from Manifold's provenance runs
    let total_tris = gl.tri_verts.len() / 3;
    let mut tri_colors = vec![default_rgba; total_tris];
    if !is_hole && is_multicolor && !gl.run_original_id.is_empty() && gl.run_index.len() >= 2 {
        for (r, &oid) in gl.run_original_id.iter().enumerate() {
            let start_tri = (gl.run_index[r] as usize) / 3;
            let end_tri = (gl.run_index.get(r + 1).copied().unwrap_or(gl.tri_verts.len() as u32) as usize) / 3;
            if let Some(&col) = color_map.get(&oid) {
                for tc in &mut tri_colors[start_tri.min(total_tris)..end_tri.min(total_tris)] {
                    *tc = col;
                }
            }
        }
    }

    for (tri_idx, tri) in gl.tri_verts.chunks_exact(3).enumerate() {
        let p0 = positions[tri[0] as usize];
        let p1 = positions[tri[1] as usize];
        let p2 = positions[tri[2] as usize];
        let v0 = Vec3::from_array(p0);
        let v1 = Vec3::from_array(p1);
        let v2 = Vec3::from_array(p2);
        let n = (v1 - v0).cross(v2 - v0).normalize_or_zero();
        let n_arr = if n.length_squared() < 1e-8 { [0.0, 0.0, 1.0] } else { n.to_array() };
        let col = tri_colors[tri_idx];
        let base = vertices.len() as u32;
        vertices.push(Vertex { position: p0, normal: n_arr, color: col });
        vertices.push(Vertex { position: p1, normal: n_arr, color: col });
        vertices.push(Vertex { position: p2, normal: n_arr, color: col });
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    let mut mesh = TriMesh {
        vertices,
        indices,
        aabb_min: Vec3::ZERO,
        aabb_max: Vec3::ZERO,
    };
    mesh.compute_aabb();
    mesh
}

/// Evaluates a SceneNode into world space (used by exports, slicing, and tests)
pub fn evaluate_node_world(node: &SceneNode) -> TriMesh {
    let local = evaluate_node_local(node);
    local.transformed(node.transform().to_mat4())
}

pub fn evaluate_node_manifold_world(node: &SceneNode) -> Manifold {
    let mut map = HashMap::new();
    eval_manifold_recursive(node, true, &mut map, [1.0, 1.0, 1.0, 1.0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::scene::{GroupNode, PrimitiveType};

    #[test]
    fn all_basic_primitives_generate_valid_positive_volume_meshes() {
        let all_types = [
            PrimitiveType::Box,
            PrimitiveType::Cylinder,
            PrimitiveType::Sphere,
            PrimitiveType::Scribble,
            PrimitiveType::ExtrudeSketch,
            PrimitiveType::RevolveSketch,
            PrimitiveType::Roof,
            PrimitiveType::Cone,
            PrimitiveType::RoundRoof,
            PrimitiveType::Text,
            PrimitiveType::Wedge,
            PrimitiveType::Pyramid,
            PrimitiveType::HalfSphere,
            PrimitiveType::Polygon,
            PrimitiveType::Paraboloid,
            PrimitiveType::Torus,
            PrimitiveType::Tube,
            PrimitiveType::Heart,
            PrimitiveType::Star,
            PrimitiveType::Icosahedron,
            PrimitiveType::Ring,
            PrimitiveType::Dice,
            PrimitiveType::Diamond,
            PrimitiveType::Connector,
        ];
        for kind in all_types {
            let node = SceneNode::new_primitive(kind, ShapeMode::Solid, Vec3::ZERO);
            let mesh = evaluate_node_local(&node);
            assert!(!mesh.is_empty(), "{kind:?} produced empty mesh");
            assert!(
                mesh.signed_volume() > 10.0,
                "{kind:?} volume too small: {}",
                mesh.signed_volume()
            );
            assert!(
                mesh.aabb_min.z.abs() < 1e-2,
                "{kind:?} base not resting on Z=0: min_z={}",
                mesh.aabb_min.z
            );
        }
    }

    #[test]
    fn group_box_minus_hole_computes_exact_csg_volume() {
        let outer = SceneNode::new_primitive(PrimitiveType::Box, ShapeMode::Solid, Vec3::ZERO);
        let mut inner = SceneNode::new_primitive(PrimitiveType::Box, ShapeMode::Hole, Vec3::ZERO);
        if let SceneNode::Primitive(ref mut p) = inner {
            p.params.length = 10.0;
            p.params.width = 10.0;
            p.params.height = 20.0;
        }
        let group = SceneNode::Group(GroupNode {
            id: uuid::Uuid::new_v4(),
            name: "CutBox".to_string(),
            mode: ShapeMode::Solid,
            color: [232, 76, 61],
            multicolor: false,
            transparent: false,
            locked: false,
            hidden: false,
            transform: Transform3D::default(),
            children: vec![outer, inner],
        });

        let mesh = evaluate_node_world(&group);
        let vol = mesh.signed_volume();
        // 20*20*20 - 10*10*20 = 8000 - 2000 = 6000 mm^3
        assert!(
            (vol - 6000.0).abs() < 30.0,
            "expected ~6000 mm^3, got {vol}"
        );
        assert!((mesh.aabb_min.x - (-10.0)).abs() < 1e-2);
        assert!((mesh.aabb_max.x - 10.0).abs() < 1e-2);
        assert!((mesh.aabb_max.z - 20.0).abs() < 1e-2);
    }

    #[test]
    fn multicolor_group_preserves_distinct_child_colors() {
        let mut a = SceneNode::new_primitive(PrimitiveType::Box, ShapeMode::Solid, Vec3::new(-15.0, 0.0, 0.0));
        a.set_color([255, 0, 0]);
        let mut b = SceneNode::new_primitive(PrimitiveType::Box, ShapeMode::Solid, Vec3::new(15.0, 0.0, 0.0));
        b.set_color([0, 0, 255]);

        let group = SceneNode::Group(GroupNode {
            id: uuid::Uuid::new_v4(),
            name: "Multi".to_string(),
            mode: ShapeMode::Solid,
            color: [232, 76, 61],
            multicolor: true,
            transparent: false,
            locked: false,
            hidden: false,
            transform: Transform3D::default(),
            children: vec![a, b],
        });

        let mesh = evaluate_node_local(&group);
        let has_red = mesh.vertices.iter().any(|v| v.color[0] > 0.9 && v.color[2] < 0.1);
        let has_blue = mesh.vertices.iter().any(|v| v.color[2] > 0.9 && v.color[0] < 0.1);
        assert!(has_red && has_blue, "multicolor group lost child colors");
    }

    #[test]
    fn extrude_sketch_with_hole_computes_exact_volume() {
        let mut node = SceneNode::new_primitive(PrimitiveType::ExtrudeSketch, ShapeMode::Solid, Vec3::ZERO);
        if let SceneNode::Primitive(ref mut p) = node {
            p.params.contours = vec![vec![[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]]];
            p.params.subtract_contours = vec![vec![[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]]];
            p.params.height = 10.0;
        }
        let mesh = evaluate_node_local(&node);
        let vol = mesh.signed_volume();
        // (400 - 100) * 10 = 3000 mm^3
        assert!((vol - 3000.0).abs() < 25.0, "expected ~3000 mm^3, got {vol}");
    }

    #[test]
    fn revolve_sketch_full_partial_and_axis_clip() {
        let mut node = SceneNode::new_primitive(PrimitiveType::RevolveSketch, ShapeMode::Solid, Vec3::ZERO);
        if let SceneNode::Primitive(ref mut p) = node {
            p.params.contours = vec![vec![[5.0, 0.0], [10.0, 0.0], [10.0, 10.0], [5.0, 10.0]]];
            p.params.sides = 48;
            p.params.revolve_degrees = 360.0;
        }
        let full = evaluate_node_local(&node).signed_volume();
        let expected_full = std::f32::consts::PI * (100.0 - 25.0) * 10.0; // ~2356
        assert!((full - expected_full).abs() < 40.0, "expected ~{expected_full}, got {full}");

        if let SceneNode::Primitive(ref mut p) = node {
            p.params.revolve_degrees = 180.0;
        }
        let half = evaluate_node_local(&node).signed_volume();
        assert!((half - expected_full * 0.5).abs() < 40.0, "expected half volume, got {half}");

        // Crossing X < 0 must clip cleanly at X = 0
        if let SceneNode::Primitive(ref mut p) = node {
            p.params.contours = vec![vec![[-5.0, 0.0], [10.0, 0.0], [10.0, 10.0], [-5.0, 10.0]]];
            p.params.revolve_degrees = 360.0;
        }
        let clipped = evaluate_node_local(&node).signed_volume();
        let expected_clipped = std::f32::consts::PI * 100.0 * 10.0; // ~3141
        assert!((clipped - expected_clipped).abs() < 50.0, "expected ~{expected_clipped}, got {clipped}");
    }
}
