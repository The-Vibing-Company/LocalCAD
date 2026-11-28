use glam::{Mat4, Vec3};
use uuid::Uuid;

use crate::kernel::mesh::TriMesh;
use crate::model::scene::{SceneDocument, WorkplaneFrame};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTool {
    Select,
    Align,
    Mirror,
    Workplane,
    Ruler,
    Cruise,
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignSlot {
    Min,
    Center,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis3 {
    X,
    Y,
    Z,
}

/// Computes world-space AABB of a node's cached local mesh
pub fn node_world_aabb(node_mesh: &TriMesh, transform: Mat4, frame: Option<&WorkplaneFrame>) -> (Vec3, Vec3) {
    if node_mesh.is_empty() {
        let p = transform.w_axis.truncate();
        let p = if let Some(f) = frame { f.world_to_local(p) } else { p };
        return (p, p);
    }
    let min = node_mesh.aabb_min;
    let max = node_mesh.aabb_max;
    let mut out_min = Vec3::splat(f32::INFINITY);
    let mut out_max = Vec3::splat(f32::NEG_INFINITY);
    for xi in 0..2 {
        for yi in 0..2 {
            for zi in 0..2 {
                let corner = Vec3::new(
                    if xi == 0 { min.x } else { max.x },
                    if yi == 0 { min.y } else { max.y },
                    if zi == 0 { min.z } else { max.z },
                );
                let mut wp = transform.transform_point3(corner);
                if let Some(f) = frame {
                    wp = f.world_to_local(wp);
                }
                out_min = out_min.min(wp);
                out_max = out_max.max(wp);
            }
        }
    }
    (out_min, out_max)
}

/// Computes combined AABB for a list of selected node IDs
pub fn selection_aabb(
    doc: &SceneDocument,
    selected: &[Uuid],
    meshes: &std::collections::HashMap<Uuid, TriMesh>,
    frame: Option<&WorkplaneFrame>,
) -> Option<(Vec3, Vec3)> {
    let mut c_min = Vec3::splat(f32::INFINITY);
    let mut c_max = Vec3::splat(f32::NEG_INFINITY);
    let mut any = false;
    for &id in selected {
        if let Some(node) = doc.nodes.get(&id) {
            if let Some(m) = meshes.get(&id) {
                let (a, b) = node_world_aabb(m, node.transform().to_mat4(), frame);
                c_min = c_min.min(a);
                c_max = c_max.max(b);
                any = true;
            }
        }
    }
    if any { Some((c_min, c_max)) } else { None }
}

/// Computes world-space translation delta needed to align `node_aabb` to `target_aabb` along `axis` and `slot`
pub fn align_delta_on_axis(
    node_aabb: (Vec3, Vec3),
    target_aabb: (Vec3, Vec3),
    axis: Axis3,
    slot: AlignSlot,
) -> Vec3 {
    let idx = match axis {
        Axis3::X => 0,
        Axis3::Y => 1,
        Axis3::Z => 2,
    };
    let n_val = match slot {
        AlignSlot::Min => node_aabb.0[idx],
        AlignSlot::Center => (node_aabb.0[idx] + node_aabb.1[idx]) * 0.5,
        AlignSlot::Max => node_aabb.1[idx],
    };
    let t_val = match slot {
        AlignSlot::Min => target_aabb.0[idx],
        AlignSlot::Center => (target_aabb.0[idx] + target_aabb.1[idx]) * 0.5,
        AlignSlot::Max => target_aabb.1[idx],
    };
    let mut delta = Vec3::ZERO;
    delta[idx] = t_val - n_val;
    delta
}

/// Mirrors a node's transform across `pivot_world` along `axis_world` (unit vector)
pub fn mirror_transform_matrix(current: Mat4, pivot_world: Vec3, axis_world: Vec3) -> Mat4 {
    let n = axis_world.normalize();
    let t_to = Mat4::from_translation(-pivot_world);
    let t_back = Mat4::from_translation(pivot_world);
    // Householder reflection M = I - 2 * n * n^T
    let refl = Mat4::from_cols(
        Vec3::new(1.0 - 2.0 * n.x * n.x, -2.0 * n.x * n.y, -2.0 * n.x * n.z).extend(0.0),
        Vec3::new(-2.0 * n.y * n.x, 1.0 - 2.0 * n.y * n.y, -2.0 * n.y * n.z).extend(0.0),
        Vec3::new(-2.0 * n.z * n.x, -2.0 * n.z * n.y, 1.0 - 2.0 * n.z * n.z).extend(0.0),
        glam::Vec4::W,
    );
    t_back * refl * t_to * current
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::csg::evaluate_node_local;
    use crate::model::scene::{PrimitiveType, SceneNode, ShapeMode, Transform3D};

    #[test]
    fn align_moves_min_center_max_accurately() {
        let a = (Vec3::new(-10.0, -10.0, 0.0), Vec3::new(10.0, 10.0, 20.0));
        let target = (Vec3::new(20.0, 0.0, 0.0), Vec3::new(60.0, 40.0, 40.0));
        let d_min = align_delta_on_axis(a, target, Axis3::X, AlignSlot::Min);
        assert!((d_min.x - 30.0).abs() < 1e-4);
        let d_ctr = align_delta_on_axis(a, target, Axis3::X, AlignSlot::Center);
        assert!((d_ctr.x - 40.0).abs() < 1e-4);
        let d_max = align_delta_on_axis(a, target, Axis3::Z, AlignSlot::Max);
        assert!((d_max.z - 20.0).abs() < 1e-4);
    }

    #[test]
    fn mirror_flips_position_and_mesh_keeps_positive_volume() {
        let node = SceneNode::new_primitive(PrimitiveType::Wedge, ShapeMode::Solid, Vec3::new(20.0, 0.0, 0.0));
        let local = evaluate_node_local(&node);
        let mirrored_mat = mirror_transform_matrix(node.transform().to_mat4(), Vec3::ZERO, Vec3::X);
        let t = Transform3D::from_mat4(mirrored_mat);
        assert!((t.position[0] - (-20.0)).abs() < 1e-3);
        let m_mesh = local.transformed(mirrored_mat);
        assert!(m_mesh.signed_volume() > 100.0);
    }
}
