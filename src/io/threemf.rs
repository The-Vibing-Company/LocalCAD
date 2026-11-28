use std::fmt::Write as FmtWrite;
use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use crate::kernel::mesh::TriMesh;

pub fn export_3mf(meshes: &[(&str, &TriMesh)]) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        zip.start_file("[Content_Types].xml", opts).map_err(|e| e.to_string())?;
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>"#,
        ).map_err(|e| e.to_string())?;

        zip.start_file("_rels/.rels", opts).map_err(|e| e.to_string())?;
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>"#,
        ).map_err(|e| e.to_string())?;

        let mut model_xml = String::new();
        let _ = writeln!(model_xml, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
        let _ = writeln!(
            model_xml,
            r#"<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">"#
        );
        let _ = writeln!(model_xml, "  <resources>");
        let _ = writeln!(model_xml, r#"    <basematerials id="1">"#);

        for (idx, (_name, mesh)) in meshes.iter().enumerate() {
            let c = mesh.vertices.first().map(|v| v.color).unwrap_or([0.9, 0.3, 0.2, 1.0]);
            let hex = format!(
                "#{:02X}{:02X}{:02X}",
                (c[0] * 255.0).round() as u8,
                (c[1] * 255.0).round() as u8,
                (c[2] * 255.0).round() as u8
            );
            let _ = writeln!(model_xml, r#"      <base name="mat_{idx}" displaycolor="{hex}"/>"#);
        }
        let _ = writeln!(model_xml, "    </basematerials>");

        let mut obj_ids = Vec::new();
        for (idx, (_name, mesh)) in meshes.iter().enumerate() {
            if mesh.is_empty() {
                continue;
            }
            let obj_id = idx + 2;
            obj_ids.push(obj_id);
            let _ = writeln!(model_xml, r#"    <object id="{obj_id}" type="model" pid="1" pindex="{idx}">"#);
            let _ = writeln!(model_xml, "      <mesh>");
            let _ = writeln!(model_xml, "        <vertices>");
            for v in &mesh.vertices {
                let _ = writeln!(
                    model_xml,
                    r#"          <vertex x="{:.5}" y="{:.5}" z="{:.5}"/>"#,
                    v.position[0], v.position[1], v.position[2]
                );
            }
            let _ = writeln!(model_xml, "        </vertices>");
            let _ = writeln!(model_xml, "        <triangles>");
            for tri in mesh.indices.chunks_exact(3) {
                let _ = writeln!(
                    model_xml,
                    r#"          <triangle v1="{}" v2="{}" v3="{}"/>"#,
                    tri[0], tri[1], tri[2]
                );
            }
            let _ = writeln!(model_xml, "        </triangles>");
            let _ = writeln!(model_xml, "      </mesh>");
            let _ = writeln!(model_xml, "    </object>");
        }
        let _ = writeln!(model_xml, "  </resources>");
        let _ = writeln!(model_xml, "  <build>");
        for oid in obj_ids {
            let _ = writeln!(model_xml, r#"    <item objectid="{oid}"/>"#);
        }
        let _ = writeln!(model_xml, "  </build>");
        let _ = writeln!(model_xml, "</model>");

        zip.start_file("3D/3dmodel.model", opts).map_err(|e| e.to_string())?;
        zip.write_all(model_xml.as_bytes()).map_err(|e| e.to_string())?;
        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::csg::evaluate_node_world;
    use crate::model::scene::{PrimitiveType, SceneNode, ShapeMode};
    use glam::Vec3;
    use std::io::Read;

    #[test]
    fn threemf_zip_contains_valid_model_xml() {
        let box_node = SceneNode::new_primitive(PrimitiveType::Box, ShapeMode::Solid, Vec3::ZERO);
        let mesh = evaluate_node_world(&box_node);
        let bytes = export_3mf(&[("Box", &mesh)]).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut f = archive.by_name("3D/3dmodel.model").unwrap();
        let mut xml = String::new();
        f.read_to_string(&mut xml).unwrap();
        assert!(xml.contains(r#"unit="millimeter""#));
        assert!(xml.contains("<triangle"));
    }
}
