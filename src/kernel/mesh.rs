use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct TriMesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
}

impl TriMesh {
    pub fn empty() -> Self {
        Self {
            vertices: Vec::new(),
            indices: Vec::new(),
            aabb_min: Vec3::ZERO,
            aabb_max: Vec3::ZERO,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty() || self.vertices.is_empty()
    }

    pub fn compute_aabb(&mut self) {
        if self.vertices.is_empty() {
            self.aabb_min = Vec3::ZERO;
            self.aabb_max = Vec3::ZERO;
            return;
        }
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for v in &self.vertices {
            let p = Vec3::from_array(v.position);
            min = min.min(p);
            max = max.max(p);
        }
        self.aabb_min = min;
        self.aabb_max = max;
    }

    /// Rebuilds per-triangle flat vertices with crisp face normals (ideal for Tinkercad's faceted/matte look)
    pub fn rebuild_flat_normals(&mut self) {
        let mut new_verts = Vec::with_capacity(self.indices.len());
        let mut new_indices = Vec::with_capacity(self.indices.len());
        for tri in self.indices.chunks_exact(3) {
            let v0 = self.vertices[tri[0] as usize];
            let v1 = self.vertices[tri[1] as usize];
            let v2 = self.vertices[tri[2] as usize];
            let p0 = Vec3::from_array(v0.position);
            let p1 = Vec3::from_array(v1.position);
            let p2 = Vec3::from_array(v2.position);
            let n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
            let n_arr = if n.length_squared() < 1e-8 { [0.0, 0.0, 1.0] } else { n.to_array() };
            let base = new_verts.len() as u32;
            new_verts.push(Vertex { position: v0.position, normal: n_arr, color: v0.color });
            new_verts.push(Vertex { position: v1.position, normal: n_arr, color: v1.color });
            new_verts.push(Vertex { position: v2.position, normal: n_arr, color: v2.color });
            new_indices.extend_from_slice(&[base, base + 1, base + 2]);
        }
        self.vertices = new_verts;
        self.indices = new_indices;
        self.compute_aabb();
    }

    pub fn set_uniform_color(&mut self, rgba: [f32; 4]) {
        for v in &mut self.vertices {
            v.color = rgba;
        }
    }

    pub fn transformed(&self, mat: Mat4) -> Self {
        if self.is_empty() {
            return Self::empty();
        }
        let flip_winding = mat.determinant() < 0.0;
        let normal_mat = mat.inverse().transpose();
        let mut vertices = Vec::with_capacity(self.vertices.len());
        for v in &self.vertices {
            let pos = mat.transform_point3(Vec3::from_array(v.position));
            let n = normal_mat.transform_vector3(Vec3::from_array(v.normal)).normalize_or_zero();
            vertices.push(Vertex {
                position: pos.to_array(),
                normal: if n.length_squared() < 1e-8 { [0.0, 0.0, 1.0] } else { n.to_array() },
                color: v.color,
            });
        }
        let mut indices = self.indices.clone();
        if flip_winding {
            for tri in indices.chunks_exact_mut(3) {
                tri.swap(1, 2);
            }
        }
        let mut out = Self {
            vertices,
            indices,
            aabb_min: Vec3::ZERO,
            aabb_max: Vec3::ZERO,
        };
        out.compute_aabb();
        out
    }

    pub fn signed_volume(&self) -> f32 {
        let mut vol = 0.0f64;
        for tri in self.indices.chunks_exact(3) {
            let p0 = Vec3::from_array(self.vertices[tri[0] as usize].position).as_dvec3();
            let p1 = Vec3::from_array(self.vertices[tri[1] as usize].position).as_dvec3();
            let p2 = Vec3::from_array(self.vertices[tri[2] as usize].position).as_dvec3();
            vol += p0.dot(p1.cross(p2)) / 6.0;
        }
        vol.abs() as f32
    }

    /// Möller-Trumbore ray intersection returning `(distance_t, hit_point, face_normal)`
    pub fn ray_intersect(&self, origin: Vec3, dir: Vec3) -> Option<(f32, Vec3, Vec3)> {
        if self.is_empty() || !ray_aabb(origin, dir, self.aabb_min, self.aabb_max) {
            return None;
        }
        let mut best_t = f32::INFINITY;
        let mut best_n = Vec3::Z;
        for tri in self.indices.chunks_exact(3) {
            let p0 = Vec3::from_array(self.vertices[tri[0] as usize].position);
            let p1 = Vec3::from_array(self.vertices[tri[1] as usize].position);
            let p2 = Vec3::from_array(self.vertices[tri[2] as usize].position);
            if let Some(t) = ray_triangle(origin, dir, p0, p1, p2) {
                if t > 1e-4 && t < best_t {
                    best_t = t;
                    let n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
                    best_n = if n.length_squared() < 1e-8 { Vec3::Z } else { n };
                }
            }
        }
        if best_t.is_finite() {
            Some((best_t, origin + dir * best_t, best_n))
        } else {
            None
        }
    }
}

pub fn ray_aabb(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> bool {
    let mut tmin = f32::NEG_INFINITY;
    let mut tmax = f32::INFINITY;
    for i in 0..3 {
        let inv_d = if dir[i].abs() > 1e-8 { 1.0 / dir[i] } else { f32::INFINITY };
        let mut t0 = (min[i] - origin[i]) * inv_d;
        let mut t1 = (max[i] - origin[i]) * inv_d;
        if inv_d < 0.0 {
            std::mem::swap(&mut t0, &mut t1);
        }
        tmin = tmin.max(t0);
        tmax = tmax.min(t1);
        if tmax < tmin {
            return false;
        }
    }
    tmax >= 0.0
}

fn ray_triangle(origin: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det.abs() < 1e-7 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - v0;
    let u = tvec.dot(pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(qvec) * inv_det;
    if t > 0.0 { Some(t) } else { None }
}
