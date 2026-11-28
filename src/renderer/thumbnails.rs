use std::collections::HashMap;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use glam::{Mat4, Vec3};

use crate::kernel::csg::evaluate_node_local;
use crate::kernel::mesh::TriMesh;
use crate::model::scene::{PrimitiveType, SceneNode, ShapeMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CatalogThumbKey {
    pub kind: PrimitiveType,
    pub mode: ShapeMode,
}

/// Fast pure-Rust orthographic software renderer producing crisp RGBA thumbnails
pub fn render_mesh_thumbnail(mesh: &TriMesh, width: usize, height: usize, is_hole: bool, bg: [u8; 4]) -> Vec<u8> {
    render_mesh_thumbnail_angled(mesh, width, height, is_hole, bg, -0.85, 0.60)
}

pub fn render_mesh_thumbnail_angled(
    mesh: &TriMesh,
    width: usize,
    height: usize,
    is_hole: bool,
    bg: [u8; 4],
    yaw: f32,
    pitch: f32,
) -> Vec<u8> {
    let mut pixels = vec![0u8; width * height * 4];
    for p in pixels.chunks_exact_mut(4) {
        p.copy_from_slice(&bg);
    }
    if mesh.is_empty() {
        return pixels;
    }

    let center = (mesh.aabb_min + mesh.aabb_max) * 0.5;
    let extent = (mesh.aabb_max - mesh.aabb_min).length().max(1.0);
    let cp = pitch.cos();
    let dir = Vec3::new(cp * yaw.sin(), -cp * yaw.cos(), pitch.sin()).normalize();
    let eye = center + dir * extent * 2.0;
    let view = Mat4::look_at_rh(eye, center, Vec3::Z);
    let half = extent * 0.44;
    let proj = Mat4::orthographic_rh(-half, half, -half, half, 0.1, extent * 5.0);
    let vp = proj * view;

    let mut depth = vec![f32::INFINITY; width * height];
    let key_dir = Vec3::new(0.48, -0.52, 0.71).normalize();
    let fill_dir = Vec3::new(-0.5, 0.4, 0.3).normalize();

    for tri in mesh.indices.chunks_exact(3) {
        let v0 = mesh.vertices[tri[0] as usize];
        let v1 = mesh.vertices[tri[1] as usize];
        let v2 = mesh.vertices[tri[2] as usize];

        let p0 = vp.project_point3(Vec3::from_array(v0.position));
        let p1 = vp.project_point3(Vec3::from_array(v1.position));
        let p2 = vp.project_point3(Vec3::from_array(v2.position));

        let sx0 = (p0.x * 0.5 + 0.5) * width as f32;
        let sy0 = (0.5 - p0.y * 0.5) * height as f32;
        let sx1 = (p1.x * 0.5 + 0.5) * width as f32;
        let sy1 = (0.5 - p1.y * 0.5) * height as f32;
        let sx2 = (p2.x * 0.5 + 0.5) * width as f32;
        let sy2 = (0.5 - p2.y * 0.5) * height as f32;

        let area = edge(sx0, sy0, sx1, sy1, sx2, sy2);
        if area.abs() < 1e-3 {
            continue;
        }
        // Backface cull
        if area < 0.0 {
            continue;
        }

        let n = Vec3::from_array(v0.normal).normalize_or_zero();
        let diff = (n.dot(key_dir).max(0.0) * 0.65 + n.dot(fill_dir).max(0.0) * 0.25 + 0.34).min(1.1);

        let min_x = sx0.min(sx1).min(sx2).floor().max(0.0) as usize;
        let max_x = sx0.max(sx1).max(sx2).ceil().min((width - 1) as f32) as usize;
        let min_y = sy0.min(sy1).min(sy2).floor().max(0.0) as usize;
        let max_y = sy0.max(sy1).max(sy2).ceil().min((height - 1) as f32) as usize;

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let w0 = edge(sx1, sy1, sx2, sy2, px, py);
                let w1 = edge(sx2, sy2, sx0, sy0, px, py);
                let w2 = edge(sx0, sy0, sx1, sy1, px, py);
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    let b0 = w0 / area;
                    let b1 = w1 / area;
                    let b2 = w2 / area;
                    let z = b0 * p0.z + b1 * p1.z + b2 * p2.z;
                    let idx = y * width + x;
                    if z < depth[idx] {
                        depth[idx] = z;
                        let out = if is_hole {
                            let stripe = ((x + y) / 4) % 2 == 0;
                            let base = if stripe { 145.0 } else { 195.0 };
                            let v = (base * (0.65 + 0.35 * diff)).clamp(0.0, 255.0) as u8;
                            [v, v.saturating_add(6), v.saturating_add(12), 235]
                        } else {
                            let c = v0.color;
                            [
                                (c[0] * 255.0 * diff).clamp(0.0, 255.0) as u8,
                                (c[1] * 255.0 * diff).clamp(0.0, 255.0) as u8,
                                (c[2] * 255.0 * diff).clamp(0.0, 255.0) as u8,
                                255,
                            ]
                        };
                        pixels[idx * 4..idx * 4 + 4].copy_from_slice(&out);
                    }
                }
            }
        }
    }
    pixels
}

#[inline]
fn edge(ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    (cx - ax) * (by - ay) - (cy - ay) * (bx - ax)
}

pub fn build_catalog_thumbnails(ctx: &egui::Context) -> HashMap<CatalogThumbKey, TextureHandle> {
    let mut map = HashMap::new();
    for &(kind, mode, label) in PrimitiveType::basic_shape_catalog() {
        let mut node = SceneNode::new_primitive(kind, mode, Vec3::ZERO);
        if let SceneNode::Primitive(ref mut p) = node {
            if kind == PrimitiveType::Text {
                p.params.text = "Abc".to_string();
            }
        }
        let mesh = evaluate_node_local(&node);
        let rgba = render_mesh_thumbnail(&mesh, 72, 72, mode == ShapeMode::Hole, [0, 0, 0, 0]);
        let img = ColorImage::from_rgba_unmultiplied([72, 72], &rgba);
        let tex = ctx.load_texture(
            format!("thumb_{label}_{:?}", mode),
            img,
            TextureOptions::LINEAR,
        );
        map.insert(CatalogThumbKey { kind, mode }, tex);
    }
    map
}

pub fn render_scene_png_thumbnail(meshes: &[(&TriMesh, bool)], width: u32, height: u32) -> Vec<u8> {
    // Combine all meshes into one preview mesh
    let mut combined = TriMesh::empty();
    for &(m, is_hole) in meshes {
        if is_hole || m.is_empty() {
            continue;
        }
        let base = combined.vertices.len() as u32;
        combined.vertices.extend_from_slice(&m.vertices);
        combined.indices.extend(m.indices.iter().map(|&i| i + base));
    }
    combined.compute_aabb();
    let rgba = render_mesh_thumbnail(
        &combined,
        width as usize,
        height as usize,
        false,
        [220, 234, 247, 255],
    );
    let mut png_bytes = Vec::new();
    if let Some(img) = image::RgbaImage::from_raw(width, height, rgba) {
        let _ = img.write_to(
            &mut std::io::Cursor::new(&mut png_bytes),
            image::ImageFormat::Png,
        );
    }
    png_bytes
}
