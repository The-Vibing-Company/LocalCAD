use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::model::scene::{CustomShapeAsset, PrimitiveType, SceneDocument, ShapeMode};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub id: Uuid,
    pub name: String,
    pub updated_epoch_secs: u64,
}

pub struct ProjectSummary {
    pub meta: ProjectMeta,
    pub thumb: Option<TextureHandle>,
}

pub fn data_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("LocalCAD")
}

pub fn projects_dir() -> PathBuf {
    data_root().join("projects")
}

pub fn custom_shapes_path() -> PathBuf {
    data_root().join("my_shapes.json")
}

pub fn favorites_path() -> PathBuf {
    data_root().join("favorites.json")
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn save_project_to_disk(doc: &SceneDocument, thumb_png: Option<&[u8]>) -> Result<(), String> {
    let dir = projects_dir().join(doc.id.to_string());
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(doc).map_err(|e| e.to_string())?;
    fs::write(dir.join("project.json"), json).map_err(|e| e.to_string())?;

    let meta = ProjectMeta {
        id: doc.id,
        name: doc.name.clone(),
        updated_epoch_secs: now_secs(),
    };
    let meta_json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
    fs::write(dir.join("meta.json"), meta_json).map_err(|e| e.to_string())?;

    if let Some(png) = thumb_png {
        fs::write(dir.join("thumb.png"), png).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn load_project_from_disk(id: Uuid) -> Result<SceneDocument, String> {
    let p = projects_dir().join(id.to_string()).join("project.json");
    let data = fs::read_to_string(p).map_err(|e| e.to_string())?;
    serde_json::from_str(&data).map_err(|e| e.to_string())
}

pub fn delete_project_on_disk(id: Uuid) {
    let dir = projects_dir().join(id.to_string());
    let _ = fs::remove_dir_all(dir);
}

pub fn list_projects(ctx: &egui::Context) -> Vec<ProjectSummary> {
    let dir = projects_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(meta_str) = fs::read_to_string(path.join("meta.json")) else {
            continue;
        };
        let Ok(meta) = serde_json::from_str::<ProjectMeta>(&meta_str) else {
            continue;
        };
        let thumb = fs::read(path.join("thumb.png")).ok().and_then(|bytes| {
            let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            let ci = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
            Some(ctx.load_texture(format!("proj_thumb_{}", meta.id), ci, TextureOptions::LINEAR))
        });
        list.push(ProjectSummary { meta, thumb });
    }
    list.sort_by(|a, b| b.meta.updated_epoch_secs.cmp(&a.meta.updated_epoch_secs));
    list
}

pub fn export_lcad_zip(doc: &SceneDocument) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("project.json", opts).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(doc).map_err(|e| e.to_string())?;
        zip.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf.into_inner())
}

pub fn import_lcad_zip(bytes: &[u8]) -> Result<SceneDocument, String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut f = archive.by_name("project.json").map_err(|e| e.to_string())?;
    let mut json = String::new();
    f.read_to_string(&mut json).map_err(|e| e.to_string())?;
    let mut doc: SceneDocument = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    doc.id = Uuid::new_v4();
    Ok(doc)
}

pub fn load_custom_shapes() -> Vec<CustomShapeAsset> {
    fs::read_to_string(custom_shapes_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_custom_shapes(shapes: &[CustomShapeAsset]) {
    let _ = fs::create_dir_all(data_root());
    if let Ok(json) = serde_json::to_string_pretty(shapes) {
        let _ = fs::write(custom_shapes_path(), json);
    }
}

pub fn load_favorites() -> Vec<(PrimitiveType, ShapeMode)> {
    fs::read_to_string(favorites_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_favorites(favs: &[(PrimitiveType, ShapeMode)]) {
    let _ = fs::create_dir_all(data_root());
    if let Ok(json) = serde_json::to_string_pretty(favs) {
        let _ = fs::write(favorites_path(), json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::scene::{PrimitiveType, SceneNode};
    use glam::Vec3;

    #[test]
    fn lcad_zip_roundtrip_preserves_scene() {
        let mut doc = SceneDocument::new_empty();
        doc.name = "Test Project".to_string();
        doc.add_root_node(SceneNode::new_primitive(PrimitiveType::Box, ShapeMode::Solid, Vec3::ZERO));
        let zip_bytes = export_lcad_zip(&doc).unwrap();
        let loaded = import_lcad_zip(&zip_bytes).unwrap();
        assert_eq!(loaded.name, "Test Project");
        assert_eq!(loaded.root_ids.len(), 1);
    }
}
