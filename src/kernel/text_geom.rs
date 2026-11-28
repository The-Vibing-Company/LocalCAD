use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Vec2 as MVec2, Vec3 as MVec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::Polygons;
use ttf_parser::OutlineBuilder;

use crate::model::scene::FontStyle;

static FONT_SANS: &[u8] = include_bytes!("../../assets/fonts/LiberationSans-Bold.ttf");
static FONT_MONO: &[u8] = include_bytes!("../../assets/fonts/LiberationMono-Bold.ttf");
static FONT_SERIF: &[u8] = include_bytes!("../../assets/fonts/LiberationSerif-Bold.ttf");

struct ContourBuilder {
    contours: Vec<Vec<[f64; 2]>>,
    current: Vec<[f64; 2]>,
    last: [f64; 2],
    offset_x: f64,
    scale: f64,
}

impl ContourBuilder {
    fn new(offset_x: f64, scale: f64) -> Self {
        Self {
            contours: Vec::new(),
            current: Vec::new(),
            last: [0.0, 0.0],
            offset_x,
            scale,
        }
    }

    fn map_pt(&self, x: f32, y: f32) -> [f64; 2] {
        [
            self.offset_x + x as f64 * self.scale,
            y as f64 * self.scale,
        ]
    }
}

impl ttf_parser::OutlineBuilder for ContourBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        if self.current.len() >= 3 {
            self.contours.push(std::mem::take(&mut self.current));
        } else {
            self.current.clear();
        }
        let p = self.map_pt(x, y);
        self.last = p;
        self.current.push(p);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.map_pt(x, y);
        if (p[0] - self.last[0]).hypot(p[1] - self.last[1]) > 1e-4 {
            self.current.push(p);
            self.last = p;
        }
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let p0 = self.last;
        let p1 = self.map_pt(x1, y1);
        let p2 = self.map_pt(x, y);
        const STEPS: usize = 6;
        for i in 1..=STEPS {
            let t = i as f64 / STEPS as f64;
            let mt = 1.0 - t;
            let px = mt * mt * p0[0] + 2.0 * mt * t * p1[0] + t * t * p2[0];
            let py = mt * mt * p0[1] + 2.0 * mt * t * p1[1] + t * t * p2[1];
            if (px - self.last[0]).hypot(py - self.last[1]) > 1e-4 {
                self.current.push([px, py]);
                self.last = [px, py];
            }
        }
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let p0 = self.last;
        let p1 = self.map_pt(x1, y1);
        let p2 = self.map_pt(x2, y2);
        let p3 = self.map_pt(x, y);
        const STEPS: usize = 8;
        for i in 1..=STEPS {
            let t = i as f64 / STEPS as f64;
            let mt = 1.0 - t;
            let px = mt * mt * mt * p0[0]
                + 3.0 * mt * mt * t * p1[0]
                + 3.0 * mt * t * t * p2[0]
                + t * t * t * p3[0];
            let py = mt * mt * mt * p0[1]
                + 3.0 * mt * mt * t * p1[1]
                + 3.0 * mt * t * t * p2[1]
                + t * t * t * p3[1];
            if (px - self.last[0]).hypot(py - self.last[1]) > 1e-4 {
                self.current.push([px, py]);
                self.last = [px, py];
            }
        }
    }

    fn close(&mut self) {
        if self.current.len() >= 3 {
            // Remove duplicate closing point if identical to start
            if let (Some(first), Some(last)) = (self.current.first(), self.current.last()) {
                if (first[0] - last[0]).hypot(first[1] - last[1]) < 1e-4 {
                    self.current.pop();
                }
            }
            if self.current.len() >= 3 {
                self.contours.push(std::mem::take(&mut self.current));
            }
        }
        self.current.clear();
    }
}

fn signed_area(pts: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for i in 0..pts.len() {
        let p = pts[i];
        let q = pts[(i + 1) % pts.len()];
        a += p[0] * q[1] - q[0] * p[1];
    }
    a * 0.5
}

pub fn build_text_manifold(
    text: &str,
    font_style: FontStyle,
    height: f32,
    bevel: f32,
    bevel_segments: u32,
) -> Manifold {
    let text = if text.trim().is_empty() { "TEXT" } else { text };
    let font_bytes = match font_style {
        FontStyle::Sans | FontStyle::Rounded => FONT_SANS,
        FontStyle::Mono => FONT_MONO,
        FontStyle::Serif => FONT_SERIF,
    };

    let Ok(face) = ttf_parser::Face::parse(font_bytes, 0) else {
        return Manifold::cube(MVec3::new(20.0, 10.0, height.max(1.0) as f64), false);
    };

    let upem = face.units_per_em() as f64;
    let target_cap_mm = 16.0;
    let scale = target_cap_mm / upem.max(1.0);
    let mut cursor_x = 0.0f64;
    let mut all_contours: Polygons = Vec::new();

    for ch in text.chars() {
        if let Some(gid) = face.glyph_index(ch) {
            let mut builder = ContourBuilder::new(cursor_x, scale);
            face.outline_glyph(gid, &mut builder);
            builder.close();
            for mut c in builder.contours {
                if signed_area(&c).abs() < 1e-5 {
                    continue;
                }
                // ttf-parser uses CW for outer contours; Manifold CrossSection uses CCW for outer, CW for holes
                c.reverse();
                all_contours.push(
                    c.into_iter()
                        .map(|[x, y]| MVec2::new(x, y))
                        .collect(),
                );
            }
            let adv = face.glyph_hor_advance(gid).unwrap_or((upem * 0.5) as u16) as f64;
            cursor_x += adv * scale;
        } else {
            cursor_x += target_cap_mm * 0.4;
        }
    }

    if all_contours.is_empty() {
        return Manifold::cube(MVec3::new(20.0, 10.0, height.max(1.0) as f64), false);
    }

    // Use EvenOdd union via CrossSection::new? Wait: ttf-parser reversed contours have CCW outer, CW hole -> FillRule::Positive in CrossSection::new!
    let mut section = CrossSection::new(all_contours);
    if matches!(font_style, FontStyle::Rounded) {
        section = section.offset_with_params(0.35, 1, 2.0, 8);
    }

    let bounds = section.bounds();
    let cx = (bounds.min.x + bounds.max.x) * 0.5;
    let cy = (bounds.min.y + bounds.max.y) * 0.5;
    section = section.translate(MVec2::new(-cx, -cy));

    let h = height.max(0.5) as f64;
    let bev = (bevel.max(0.0) as f64).min(h * 0.4).min(1.5);
    if bev <= 0.02 {
        return Manifold::extrude(&section.to_polygons(), h, 0, 0.0, MVec2::new(1.0, 1.0));
    }

    // Beveled text extrusion: stack inset bottom -> straight middle -> inset top
    let segs = bevel_segments.clamp(1, 5) as usize;
    let mut parts = Vec::new();
    let mid_h = (h - 2.0 * bev).max(0.05);
    let mid_polys = section.to_polygons();
    if !mid_polys.is_empty() {
        parts.push(
            Manifold::extrude(&mid_polys, mid_h, 0, 0.0, MVec2::new(1.0, 1.0))
                .translate(MVec3::new(0.0, 0.0, bev)),
        );
    }
    for i in 0..segs {
        let t0 = i as f64 / segs as f64;
        let t1 = (i + 1) as f64 / segs as f64;
        let inset0 = -bev * (1.0 - t0);
        let inset1 = -bev * (1.0 - t1);
        let s0 = section.offset_with_params(inset0, 1, 2.0, 6);
        let p0 = s0.to_polygons();
        let step_h = bev / segs as f64;
        if !p0.is_empty() {
            let scale_up = if inset0.abs() > 1e-4 { 1.0 + (inset1 - inset0).abs() * 0.05 } else { 1.0 };
            parts.push(
                Manifold::extrude(&p0, step_h + 0.005, 0, 0.0, MVec2::new(scale_up, scale_up))
                    .translate(MVec3::new(0.0, 0.0, t0 * bev)),
            );
            parts.push(
                Manifold::extrude(&p0, step_h + 0.005, 0, 0.0, MVec2::new(1.0 / scale_up, 1.0 / scale_up))
                    .translate(MVec3::new(0.0, 0.0, h - t1 * bev)),
            );
        }
    }
    if parts.is_empty() {
        Manifold::extrude(&section.to_polygons(), h, 0, 0.0, MVec2::new(1.0, 1.0))
    } else {
        Manifold::batch_boolean(&parts, manifold_rust::types::OpType::Add)
    }
}
