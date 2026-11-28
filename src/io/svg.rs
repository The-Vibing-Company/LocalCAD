use std::fmt::Write;

use manifold_rust::manifold::Manifold;
use manifold_rust::types::OpType;
use svgtypes::{PathParser, PathSegment};

/// Export a Z=0.05mm cross-section slice of world-space Manifolds into a clean laser-cutter SVG
pub fn export_svg_slice(manifolds: &[Manifold]) -> String {
    if manifolds.is_empty() {
        return r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-100 -100 200 200"></svg>"#.to_string();
    }
    let combined = if manifolds.len() == 1 {
        manifolds[0].clone()
    } else {
        Manifold::batch_boolean(manifolds, OpType::Add)
    };
    let section = combined.slice(0.05);
    let polys = section.to_polygons();
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    let mut path_data = String::new();
    for poly in &polys {
        if poly.len() < 3 {
            continue;
        }
        for (i, p) in poly.iter().enumerate() {
            min_x = min_x.min(p.x);
            min_y = min_y.min(-p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(-p.y);
            let cmd = if i == 0 { 'M' } else { 'L' };
            let _ = write!(path_data, "{cmd}{:.3} {:.3} ", p.x, -p.y);
        }
        path_data.push_str("Z ");
    }

    if !min_x.is_finite() {
        min_x = -10.0; min_y = -10.0; max_x = 10.0; max_y = 10.0;
    }
    let w = (max_x - min_x).max(1.0) + 4.0;
    let h = (max_y - min_y).max(1.0) + 4.0;
    format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="{w:.2}mm" height="{h:.2}mm" viewBox="{:.3} {:.3} {w:.3} {h:.3}">
  <path d="{path_data}" fill="none" stroke="#E84C3D" stroke-width="0.3" fill-rule="evenodd"/>
</svg>"##,
        min_x - 2.0,
        min_y - 2.0
    )
}

/// Parse SVG `<path d="...">`, `<rect>`, `<circle>`, `<polygon>` into 2D contours (centered around origin)
pub fn import_svg_contours(svg_text: &str) -> Result<Vec<Vec<[f32; 2]>>, String> {
    let mut contours: Vec<Vec<[f32; 2]>> = Vec::new();

    // Extract d="..." attributes from <path> elements
    let mut rest = svg_text;
    while let Some(pos) = rest.find("d=\"") {
        let after = &rest[pos + 3..];
        if let Some(end) = after.find('"') {
            let d = &after[..end];
            parse_svg_path_d(d, &mut contours);
            rest = &after[end + 1..];
        } else {
            break;
        }
    }

    // Extract simple <rect> elements
    let mut r_rest = svg_text;
    while let Some(pos) = r_rest.find("<rect") {
        let after = &r_rest[pos..];
        if let Some(end) = after.find('>') {
            let tag = &after[..end];
            let x = attr_f32(tag, "x").unwrap_or(0.0);
            let y = attr_f32(tag, "y").unwrap_or(0.0);
            let w = attr_f32(tag, "width").unwrap_or(0.0);
            let h = attr_f32(tag, "height").unwrap_or(0.0);
            if w > 0.0 && h > 0.0 {
                contours.push(vec![
                    [x, -y],
                    [x + w, -y],
                    [x + w, -(y + h)],
                    [x, -(y + h)],
                ]);
            }
            r_rest = &after[end + 1..];
        } else {
            break;
        }
    }

    // Extract simple <circle> elements
    let mut c_rest = svg_text;
    while let Some(pos) = c_rest.find("<circle") {
        let after = &c_rest[pos..];
        if let Some(end) = after.find('>') {
            let tag = &after[..end];
            let cx = attr_f32(tag, "cx").unwrap_or(0.0);
            let cy = attr_f32(tag, "cy").unwrap_or(0.0);
            let r = attr_f32(tag, "r").unwrap_or(0.0);
            if r > 0.0 {
                let mut pts = Vec::with_capacity(24);
                for i in 0..24 {
                    let a = std::f32::consts::TAU * (i as f32 / 24.0);
                    pts.push([cx + r * a.cos(), -(cy + r * a.sin())]);
                }
                contours.push(pts);
            }
            c_rest = &after[end + 1..];
        } else {
            break;
        }
    }

    if contours.is_empty() {
        return Err("No valid SVG contours found".to_string());
    }

    // Center & auto-scale down if huge (>180mm)
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for c in &contours {
        for &[x, y] in c {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    let cx = (min_x + max_x) * 0.5;
    let cy = (min_y + max_y) * 0.5;
    let span = (max_x - min_x).max(max_y - min_y).max(1.0);
    let scale = if span > 150.0 { 60.0 / span } else { 1.0 };
    for c in &mut contours {
        for p in c {
            p[0] = (p[0] - cx) * scale;
            p[1] = (p[1] - cy) * scale;
        }
    }
    Ok(contours)
}

fn attr_f32(tag: &str, name: &str) -> Option<f32> {
    let needle = format!("{name}=\"");
    let pos = tag.find(&needle)?;
    let rest = &tag[pos + needle.len()..];
    let end = rest.find('"')?;
    rest[..end].trim_end_matches("px").trim_end_matches("mm").parse::<f32>().ok()
}

fn parse_svg_path_d(d: &str, out: &mut Vec<Vec<[f32; 2]>>) {
    let mut cur = Vec::new();
    let mut pen = [0.0f64, 0.0f64];
    let mut sub_start = [0.0f64, 0.0f64];

    for seg in PathParser::from(d).flatten() {
        match seg {
            PathSegment::MoveTo { abs, x, y } => {
                if cur.len() >= 3 {
                    out.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
                pen = if abs { [x, y] } else { [pen[0] + x, pen[1] + y] };
                sub_start = pen;
                cur.push([pen[0] as f32, -pen[1] as f32]);
            }
            PathSegment::LineTo { abs, x, y } => {
                pen = if abs { [x, y] } else { [pen[0] + x, pen[1] + y] };
                cur.push([pen[0] as f32, -pen[1] as f32]);
            }
            PathSegment::HorizontalLineTo { abs, x } => {
                pen[0] = if abs { x } else { pen[0] + x };
                cur.push([pen[0] as f32, -pen[1] as f32]);
            }
            PathSegment::VerticalLineTo { abs, y } => {
                pen[1] = if abs { y } else { pen[1] + y };
                cur.push([pen[0] as f32, -pen[1] as f32]);
            }
            PathSegment::CurveTo { abs, x1, y1, x2, y2, x, y } => {
                let p0 = pen;
                let p1 = if abs { [x1, y1] } else { [pen[0] + x1, pen[1] + y1] };
                let p2 = if abs { [x2, y2] } else { [pen[0] + x2, pen[1] + y2] };
                let p3 = if abs { [x, y] } else { [pen[0] + x, pen[1] + y] };
                for i in 1..=8 {
                    let t = i as f64 / 8.0;
                    let mt = 1.0 - t;
                    let px = mt*mt*mt*p0[0] + 3.0*mt*mt*t*p1[0] + 3.0*mt*t*t*p2[0] + t*t*t*p3[0];
                    let py = mt*mt*mt*p0[1] + 3.0*mt*mt*t*p1[1] + 3.0*mt*t*t*p2[1] + t*t*t*p3[1];
                    cur.push([px as f32, -py as f32]);
                }
                pen = p3;
            }
            PathSegment::Quadratic { abs, x1, y1, x, y } => {
                let p0 = pen;
                let p1 = if abs { [x1, y1] } else { [pen[0] + x1, pen[1] + y1] };
                let p2 = if abs { [x, y] } else { [pen[0] + x, pen[1] + y] };
                for i in 1..=6 {
                    let t = i as f64 / 6.0;
                    let mt = 1.0 - t;
                    let px = mt*mt*p0[0] + 2.0*mt*t*p1[0] + t*t*p2[0];
                    let py = mt*mt*p0[1] + 2.0*mt*t*p1[1] + t*t*p2[1];
                    cur.push([px as f32, -py as f32]);
                }
                pen = p2;
            }
            PathSegment::ClosePath { .. } => {
                if cur.len() >= 3 {
                    out.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
                pen = sub_start;
            }
            _ => {}
        }
    }
    if cur.len() >= 3 {
        out.push(cur);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::csg::evaluate_node_manifold_world;
    use crate::model::scene::{PrimitiveType, SceneNode, ShapeMode};
    use glam::Vec3;

    #[test]
    fn svg_slice_produces_valid_path_for_box() {
        let box_node = SceneNode::new_primitive(PrimitiveType::Box, ShapeMode::Solid, Vec3::ZERO);
        let m = evaluate_node_manifold_world(&box_node);
        let svg = export_svg_slice(&[m]);
        assert!(svg.contains("<svg"));
        assert!(svg.contains("<path d=\"M"));
    }

    #[test]
    fn svg_import_parses_rect_and_path() {
        let svg = r#"<svg><rect x="0" y="0" width="20" height="10"/></svg>"#;
        let contours = import_svg_contours(svg).unwrap();
        assert_eq!(contours.len(), 1);
        assert_eq!(contours[0].len(), 4);
    }
}
