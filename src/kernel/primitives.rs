use std::f64::consts::PI;

use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Vec2 as MVec2, Vec3 as MVec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{MeshGL, OpType, Polygons};

use crate::kernel::text_geom::build_text_manifold;
use crate::model::scene::{PrimitiveType, ShapeParams};

pub fn build_primitive_manifold(kind: PrimitiveType, params: &ShapeParams) -> Manifold {
    let mut m = match kind {
        PrimitiveType::Box => build_box(params),
        PrimitiveType::Cylinder => build_cylinder(params),
        PrimitiveType::Sphere => build_sphere(params),
        PrimitiveType::HalfSphere => build_half_sphere(params),
        PrimitiveType::Paraboloid => build_paraboloid(params),
        PrimitiveType::Roof => build_roof(params),
        PrimitiveType::RoundRoof => build_round_roof(params),
        PrimitiveType::Wedge => build_wedge(params),
        PrimitiveType::Cone => build_cone(params),
        PrimitiveType::Pyramid => build_pyramid(params),
        PrimitiveType::Polygon => build_polygon(params),
        PrimitiveType::Torus => build_torus(params),
        PrimitiveType::Tube => build_tube(params),
        PrimitiveType::Heart => build_heart(params),
        PrimitiveType::Star => build_star(params),
        PrimitiveType::Icosahedron => build_icosahedron(params),
        PrimitiveType::Ring => build_ring(params),
        PrimitiveType::Dice => build_dice(params),
        PrimitiveType::Diamond => build_diamond(params),
        PrimitiveType::Connector => build_connector(params),
        PrimitiveType::Text => build_text_manifold(
            &params.text,
            params.font_style,
            params.height,
            params.bevel,
            params.bevel_segments,
        ),
        PrimitiveType::Scribble | PrimitiveType::SvgExtrusion | PrimitiveType::ExtrudeSketch => {
            build_contours_extrusion(params)
        }
        PrimitiveType::RevolveSketch => build_revolve_sketch(params),
        PrimitiveType::ImportedMesh => build_imported_mesh(params),
    };

    if m.is_empty() {
        m = Manifold::cube(MVec3::new(20.0, 20.0, 20.0), false)
            .translate(MVec3::new(-10.0, -10.0, 0.0));
    }

    // Normalize every primitive so XY is centered and base sits cleanly at Z = 0
    // (except ImportedMesh / Scribble / Text where base Z = 0 is preserved)
    let bb = m.bounding_box();
    let dz = -bb.min.z;
    let dx = match kind {
        PrimitiveType::ImportedMesh => -(bb.min.x + bb.max.x) * 0.5,
        _ => -(bb.min.x + bb.max.x) * 0.5,
    };
    let dy = -(bb.min.y + bb.max.y) * 0.5;
    if dx.abs() > 1e-6 || dy.abs() > 1e-6 || dz.abs() > 1e-6 {
        m = m.translate(MVec3::new(dx, dy, dz));
    }
    m
}

fn build_box(p: &ShapeParams) -> Manifold {
    let lx = p.length.max(0.2) as f64;
    let wy = p.width.max(0.2) as f64;
    let hz = p.height.max(0.2) as f64;
    let max_r = (lx.min(wy).min(hz)) * 0.49;
    let r = (p.radius.max(0.0) as f64).min(max_r);

    if r <= 0.05 {
        return Manifold::cube(MVec3::new(lx, wy, hz), true)
            .translate(MVec3::new(0.0, 0.0, hz * 0.5));
    }

    let steps = p.steps.clamp(1, 16) as i32;
    let inner = MVec3::new(
        (lx - 2.0 * r).max(0.05),
        (wy - 2.0 * r).max(0.05),
        (hz - 2.0 * r).max(0.05),
    );
    // Rounded box via Minkowski sum of inner box and sphere of radius r
    let core = Manifold::cube(inner, true);
    let ball = Manifold::sphere(r, (steps * 4).clamp(8, 32));
    core.minkowski_sum(&ball)
        .translate(MVec3::new(0.0, 0.0, hz * 0.5))
}

fn build_cylinder(p: &ShapeParams) -> Manifold {
    let h = p.height.max(0.2) as f64;
    let r = 10.0;
    let sides = p.sides.clamp(3, 64) as i32;
    let bev = (p.bevel.max(0.0) as f64).min(r * 0.45).min(h * 0.45);
    if bev <= 0.02 {
        return Manifold::cylinder(h, r, r, sides);
    }
    let segs = p.bevel_segments.clamp(1, 8) as usize;
    let mut profile: Vec<MVec2> = Vec::new();
    profile.push(MVec2::new(0.0, 0.0));
    for i in 0..=segs {
        let a = -PI * 0.5 + (PI * 0.5) * (i as f64 / segs as f64);
        profile.push(MVec2::new(r - bev + bev * a.cos(), bev + bev * a.sin()));
    }
    for i in 0..=segs {
        let a = (PI * 0.5) * (i as f64 / segs as f64);
        profile.push(MVec2::new(
            r - bev + bev * a.cos(),
            h - bev + bev * a.sin(),
        ));
    }
    profile.push(MVec2::new(0.0, h));
    Manifold::revolve(&vec![profile], sides, 360.0)
}

fn build_sphere(p: &ShapeParams) -> Manifold {
    let segs = (p.steps.clamp(4, 48) as i32) * 2;
    Manifold::sphere(10.0, segs)
}

fn build_half_sphere(p: &ShapeParams) -> Manifold {
    let segs = (p.steps.clamp(4, 48) as i32) * 2;
    let s = Manifold::sphere(10.0, segs);
    s.trim_by_plane(MVec3::new(0.0, 0.0, 1.0), 0.0)
}

fn build_paraboloid(p: &ShapeParams) -> Manifold {
    let segs = (p.steps.clamp(6, 48) as i32) * 2;
    let h = p.height.max(1.0) as f64;
    let r = 10.0;
    let mut profile = Vec::with_capacity(segs as usize + 2);
    profile.push(MVec2::new(0.0, 0.0));
    let n = segs.max(8) as usize;
    for i in 0..=n {
        let t = i as f64 / n as f64; // 0 at base, 1 at apex
        let rad = r * (1.0 - t).sqrt();
        let z = h * t;
        profile.push(MVec2::new(rad, z));
    }
    Manifold::revolve(&vec![profile], segs, 360.0)
}

fn build_roof(p: &ShapeParams) -> Manifold {
    let h = p.height.max(0.5) as f64;
    let poly = vec![vec![
        MVec2::new(-10.0, 0.0),
        MVec2::new(10.0, 0.0),
        MVec2::new(0.0, h),
    ]];
    Manifold::extrude(&poly, 20.0, 0, 0.0, MVec2::new(1.0, 1.0))
        .rotate(90.0, 0.0, 0.0)
}

fn build_round_roof(p: &ShapeParams) -> Manifold {
    let h = p.height.max(0.5) as f64;
    let segs = 28usize;
    let mut pts = Vec::with_capacity(segs + 2);
    for i in 0..=segs {
        let theta = PI * (i as f64 / segs as f64);
        pts.push(MVec2::new(10.0 * theta.cos(), h * theta.sin()));
    }
    Manifold::extrude(&vec![pts], 20.0, 0, 0.0, MVec2::new(1.0, 1.0))
        .rotate(90.0, 0.0, 0.0)
}

fn build_wedge(p: &ShapeParams) -> Manifold {
    let h = p.height.max(0.5) as f64;
    let poly = vec![vec![
        MVec2::new(-10.0, 0.0),
        MVec2::new(10.0, 0.0),
        MVec2::new(-10.0, h),
    ]];
    Manifold::extrude(&poly, 20.0, 0, 0.0, MVec2::new(1.0, 1.0))
        .rotate(90.0, 0.0, 0.0)
}

fn build_cone(p: &ShapeParams) -> Manifold {
    let h = p.height.max(0.5) as f64;
    let r_low = p.base_radius.max(0.0) as f64;
    let r_high = p.top_radius.max(0.0) as f64;
    let sides = p.sides.clamp(3, 64) as i32;
    if r_low <= 0.01 && r_high <= 0.01 {
        return Manifold::cylinder(h, 10.0, 0.0, sides);
    }
    Manifold::cylinder(h, r_low.max(0.01), r_high, sides)
}

fn build_pyramid(p: &ShapeParams) -> Manifold {
    let sides = p.sides.clamp(3, 12) as i32;
    let h = p.height.max(0.5) as f64;
    let m = Manifold::cylinder(h, 14.142, 0.0, sides);
    if sides == 4 { m.rotate(0.0, 0.0, 45.0) } else { m }
}

fn build_polygon(p: &ShapeParams) -> Manifold {
    let sides = p.sides.clamp(3, 12) as i32;
    let h = p.height.max(0.5) as f64;
    let bev = (p.bevel.max(0.0) as f64).min(4.0).min(h * 0.4);
    if bev <= 0.02 {
        return Manifold::cylinder(h, 10.0, 10.0, sides);
    }
    let mid_h = (h - 2.0 * bev).max(0.05);
    let r_in = (10.0 - bev).max(0.5);
    let top = Manifold::cylinder(bev, 10.0, r_in, sides).translate(MVec3::new(0.0, 0.0, h - bev));
    let bot = Manifold::cylinder(bev, r_in, 10.0, sides);
    let mid = Manifold::cylinder(mid_h, 10.0, 10.0, sides).translate(MVec3::new(0.0, 0.0, bev));
    Manifold::batch_boolean(&[bot, mid, top], OpType::Add)
}

fn build_torus(p: &ShapeParams) -> Manifold {
    let major_r = p.radius.max(2.0) as f64;
    let tube_r = (p.tube.max(0.4) as f64).min(major_r * 0.95);
    let sides = p.sides.clamp(3, 32) as usize;
    let steps = p.steps.clamp(6, 48) as i32;
    let mut profile = Vec::with_capacity(sides);
    for i in 0..sides {
        let a = 2.0 * PI * (i as f64 / sides as f64);
        profile.push(MVec2::new(major_r + tube_r * a.cos(), tube_r * a.sin()));
    }
    Manifold::revolve(&vec![profile], steps, 360.0)
}

fn build_tube(p: &ShapeParams) -> Manifold {
    let outer_r = p.radius.max(2.0) as f64;
    let wall = (p.wall_thickness.max(0.3) as f64).min(outer_r - 0.2);
    let inner_r = outer_r - wall;
    let h = p.height.max(0.5) as f64;
    let sides = p.sides.clamp(3, 64) as i32;
    let bev = (p.bevel.max(0.0) as f64).min(wall * 0.45).min(h * 0.45);
    let segs = p.bevel_segments.clamp(1, 6) as usize;

    let mut profile = Vec::new();
    if bev <= 0.02 {
        profile.push(MVec2::new(inner_r, 0.0));
        profile.push(MVec2::new(outer_r, 0.0));
        profile.push(MVec2::new(outer_r, h));
        profile.push(MVec2::new(inner_r, h));
    } else {
        for i in 0..=segs {
            let a = -PI * 0.5 + (PI * 0.5) * (i as f64 / segs as f64);
            profile.push(MVec2::new(outer_r - bev + bev * a.cos(), bev + bev * a.sin()));
        }
        for i in 0..=segs {
            let a = (PI * 0.5) * (i as f64 / segs as f64);
            profile.push(MVec2::new(
                outer_r - bev + bev * a.cos(),
                h - bev + bev * a.sin(),
            ));
        }
        for i in 0..=segs {
            let a = PI * 0.5 + (PI * 0.5) * (i as f64 / segs as f64);
            profile.push(MVec2::new(
                inner_r + bev + bev * a.cos(),
                h - bev + bev * a.sin(),
            ));
        }
        for i in 0..=segs {
            let a = PI + (PI * 0.5) * (i as f64 / segs as f64);
            profile.push(MVec2::new(inner_r + bev + bev * a.cos(), bev + bev * a.sin()));
        }
    }
    Manifold::revolve(&vec![profile], sides, 360.0)
}

fn build_heart(p: &ShapeParams) -> Manifold {
    let h = p.height.max(0.5) as f64;
    let n = 48usize;
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let t = 2.0 * PI * (i as f64 / n as f64);
        let x = 16.0 * t.sin().powi(3);
        let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
        pts.push(MVec2::new(x * 0.62, y * 0.62));
    }
    Manifold::extrude(&vec![pts], h, 0, 0.0, MVec2::new(1.0, 1.0))
}

fn build_star(p: &ShapeParams) -> Manifold {
    let points = p.points.clamp(3, 24) as usize;
    let r_out = p.radius.max(2.0) as f64;
    let r_in = r_out * (p.inner_radius.clamp(0.15, 0.9) as f64);
    let h = p.height.max(0.5) as f64;
    let mut pts = Vec::with_capacity(points * 2);
    for i in 0..(points * 2) {
        let r = if i % 2 == 0 { r_out } else { r_in };
        let a = PI * 0.5 + (PI * i as f64) / points as f64;
        pts.push(MVec2::new(r * a.cos(), r * a.sin()));
    }
    Manifold::extrude(&vec![pts], h, 0, 0.0, MVec2::new(1.0, 1.0))
}

fn build_icosahedron(_p: &ShapeParams) -> Manifold {
    let phi = (1.0 + 5.0_f64.sqrt()) * 0.5;
    let scale = 10.0 / (1.0 + phi * phi).sqrt();
    let raw_verts = [
        [-1.0, phi, 0.0], [1.0, phi, 0.0], [-1.0, -phi, 0.0], [1.0, -phi, 0.0],
        [0.0, -1.0, phi], [0.0, 1.0, phi], [0.0, -1.0, -phi], [0.0, 1.0, -phi],
        [phi, 0.0, -1.0], [phi, 0.0, 1.0], [-phi, 0.0, -1.0], [-phi, 0.0, 1.0],
    ];
    let faces: [u32; 60] = [
        0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11,
        1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7, 1, 8,
        3, 9, 4, 3, 4, 2, 3, 2, 6, 3, 6, 8, 3, 8, 9,
        4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9, 8, 1,
    ];
    let mut vp = Vec::with_capacity(36);
    for v in raw_verts {
        vp.push((v[0] * scale) as f32);
        vp.push((v[1] * scale) as f32);
        vp.push((v[2] * scale) as f32);
    }
    let mesh = MeshGL {
        num_prop: 3,
        vert_properties: vp,
        tri_verts: faces.to_vec(),
        ..Default::default()
    };
    Manifold::from_mesh_gl(&mesh)
}

fn build_ring(p: &ShapeParams) -> Manifold {
    let outer_r = p.radius.max(3.0) as f64;
    let band = (p.tube.max(0.5) as f64).min(outer_r - 0.5);
    let inner_r = outer_r - band;
    let h = p.height.max(1.0) as f64;
    let sides = p.sides.clamp(8, 64) as i32;
    let mid_r = (outer_r + inner_r) * 0.5;
    let profile = vec![
        MVec2::new(inner_r, 0.0),
        MVec2::new(outer_r, h * 0.25),
        MVec2::new(outer_r, h * 0.75),
        MVec2::new(inner_r, h),
        MVec2::new(inner_r.max(mid_r - band * 0.45), h * 0.5),
    ];
    let clean = vec![
        MVec2::new(inner_r, 0.0),
        MVec2::new(outer_r - 0.6, 0.0),
        MVec2::new(outer_r, h * 0.35),
        MVec2::new(outer_r, h * 0.65),
        MVec2::new(outer_r - 0.6, h),
        MVec2::new(inner_r, h),
    ];
    let _ = profile;
    Manifold::revolve(&vec![clean], sides, 360.0)
}

fn build_dice(_p: &ShapeParams) -> Manifold {
    let core = Manifold::cube(MVec3::new(17.0, 17.0, 17.0), true);
    let ball = Manifold::sphere(1.5, 12);
    let mut die = core.minkowski_sum(&ball);

    let pip = Manifold::sphere(1.8, 12);
    let mut pips = Vec::new();
    let d = 10.2;
    let s = 4.6;
    // 1 on +Z
    pips.push(pip.translate(MVec3::new(0.0, 0.0, d)));
    // 6 on -Z
    for x in [-s, s] {
        for y in [-s, 0.0, s] {
            pips.push(pip.translate(MVec3::new(x, y, -d)));
        }
    }
    // 2 on +X
    pips.push(pip.translate(MVec3::new(d, -s, -s)));
    pips.push(pip.translate(MVec3::new(d, s, s)));
    // 5 on -X
    pips.push(pip.translate(MVec3::new(-d, 0.0, 0.0)));
    for y in [-s, s] {
        for z in [-s, s] {
            pips.push(pip.translate(MVec3::new(-d, y, z)));
        }
    }
    // 3 on +Y
    pips.push(pip.translate(MVec3::new(-s, d, -s)));
    pips.push(pip.translate(MVec3::new(0.0, d, 0.0)));
    pips.push(pip.translate(MVec3::new(s, d, s)));
    // 4 on -Y
    for x in [-s, s] {
        for z in [-s, s] {
            pips.push(pip.translate(MVec3::new(x, -d, z)));
        }
    }

    let all_pips = Manifold::batch_boolean(&pips, OpType::Add);
    die = die.difference(&all_pips);
    die
}

fn build_diamond(p: &ShapeParams) -> Manifold {
    let sides = p.sides.clamp(5, 16) as i32;
    let h = p.height.max(4.0) as f64;
    let profile = vec![
        MVec2::new(0.0, 0.0),
        MVec2::new(10.0, h * 0.68),
        MVec2::new(6.2, h),
        MVec2::new(0.0, h),
    ];
    Manifold::revolve(&vec![profile], sides, 360.0)
}

fn build_connector(_p: &ShapeParams) -> Manifold {
    let base = Manifold::cylinder(4.0, 8.0, 8.0, 24);
    let neck = Manifold::cylinder(6.0, 3.0, 3.0, 16).translate(MVec3::new(0.0, 0.0, 4.0));
    let ball = Manifold::sphere(5.0, 20).translate(MVec3::new(0.0, 0.0, 13.0));
    Manifold::batch_boolean(&[base, neck, ball], OpType::Add)
}

fn contours_to_ccw_polygons(contours: &[Vec<[f32; 2]>]) -> Polygons {
    contours
        .iter()
        .filter(|c| c.len() >= 3)
        .map(|c| {
            let mut area = 0.0f64;
            for i in 0..c.len() {
                let p = c[i];
                let q = c[(i + 1) % c.len()];
                area += (p[0] as f64) * (q[1] as f64) - (q[0] as f64) * (p[1] as f64);
            }
            let mut pts: Vec<MVec2> = c
                .iter()
                .map(|&[x, y]| MVec2::new(x as f64, y as f64))
                .collect();
            if area < 0.0 {
                pts.reverse();
            }
            pts
        })
        .collect()
}

fn build_combined_cross_section(p: &ShapeParams) -> Option<CrossSection> {
    let add_polys = contours_to_ccw_polygons(&p.contours);
    if add_polys.is_empty() {
        return None;
    }
    let mut section = CrossSection::new(add_polys);
    let sub_polys = contours_to_ccw_polygons(&p.subtract_contours);
    if !sub_polys.is_empty() {
        let sub = CrossSection::new(sub_polys);
        section = section.difference(&sub);
    }
    Some(section)
}

fn build_contours_extrusion(p: &ShapeParams) -> Manifold {
    let h = p.height.max(0.5) as f64;
    let Some(section) = build_combined_cross_section(p) else {
        return Manifold::cube(MVec3::new(16.0, 16.0, h), true)
            .translate(MVec3::new(0.0, 0.0, h * 0.5));
    };
    let clean = section.to_polygons();
    if clean.is_empty() {
        return Manifold::cube(MVec3::new(16.0, 16.0, h), true)
            .translate(MVec3::new(0.0, 0.0, h * 0.5));
    }
    let twist = p.twist_degrees as f64;
    let st = p.scale_top.clamp(0.1, 3.0) as f64;
    let n_div = if twist.abs() > 0.1 { 24 } else { 0 };
    Manifold::extrude(&clean, h, n_div, twist, MVec2::new(st, st))
}

fn build_revolve_sketch(p: &ShapeParams) -> Manifold {
    let Some(mut section) = build_combined_cross_section(p) else {
        return Manifold::cylinder(20.0, 10.0, 6.0, 24);
    };
    if p.revolve_offset.abs() > 1e-4 {
        section = section.translate(MVec2::new(p.revolve_offset as f64, 0.0));
    }
    // Clip strictly to X >= 0 half-plane so profiles crossing the Y-axis remain manifold
    let pos_half_plane = CrossSection::square_vec2(MVec2::new(500.0, 1000.0), false)
        .translate(MVec2::new(0.0, -500.0));
    section = section.intersection(&pos_half_plane);
    let clean = section.to_polygons();
    if clean.is_empty() {
        return Manifold::cylinder(20.0, 10.0, 6.0, 24);
    }
    let segs = p.sides.clamp(6, 64) as i32;
    let degs = p.revolve_degrees.clamp(10.0, 360.0) as f64;
    Manifold::revolve(&clean, segs, degs)
}

fn build_imported_mesh(p: &ShapeParams) -> Manifold {
    let Some(ref m) = p.imported_mesh else {
        return Manifold::cube(MVec3::new(20.0, 20.0, 20.0), true);
    };
    let mut vp = Vec::with_capacity(m.positions.len() * 3);
    for &[x, y, z] in &m.positions {
        vp.push(x);
        vp.push(y);
        vp.push(z);
    }
    let mesh = MeshGL {
        num_prop: 3,
        vert_properties: vp,
        tri_verts: m.indices.clone(),
        ..Default::default()
    };
    let man = Manifold::from_mesh_gl_robust(&mesh);
    if !man.is_empty() {
        man
    } else {
        Manifold::from_mesh_gl(&mesh)
    }
}
