use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::model::palette::{BG_VIEWPORT_U8, default_shape_color, generate_project_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShapeMode {
    Solid,
    Hole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FontStyle {
    Sans,
    Mono,
    Serif,
    Rounded,
}

impl FontStyle {
    pub fn label(self) -> &'static str {
        match self {
            FontStyle::Sans => "Sans",
            FontStyle::Mono => "Sans Mono",
            FontStyle::Serif => "Serif",
            FontStyle::Rounded => "Rounded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PrimitiveType {
    Box,
    Cylinder,
    Sphere,
    Scribble,
    ExtrudeSketch,
    RevolveSketch,
    Roof,
    Cone,
    RoundRoof,
    Text,
    Wedge,
    Pyramid,
    HalfSphere,
    Polygon,
    Paraboloid,
    Torus,
    Tube,
    Heart,
    Star,
    Icosahedron,
    Ring,
    Dice,
    Diamond,
    Connector,
    SvgExtrusion,
    ImportedMesh,
}

impl PrimitiveType {
    pub fn display_name(self) -> &'static str {
        match self {
            PrimitiveType::Box => "Box",
            PrimitiveType::Cylinder => "Cylinder",
            PrimitiveType::Sphere => "Sphere",
            PrimitiveType::Scribble => "Scribble",
            PrimitiveType::ExtrudeSketch => "Extrude Sketch",
            PrimitiveType::RevolveSketch => "Revolve Sketch",
            PrimitiveType::Roof => "Roof",
            PrimitiveType::Cone => "Cone",
            PrimitiveType::RoundRoof => "Round Roof",
            PrimitiveType::Text => "Text",
            PrimitiveType::Wedge => "Wedge",
            PrimitiveType::Pyramid => "Pyramid",
            PrimitiveType::HalfSphere => "Half Sphere",
            PrimitiveType::Polygon => "Polygon",
            PrimitiveType::Paraboloid => "Paraboloid",
            PrimitiveType::Torus => "Torus",
            PrimitiveType::Tube => "Tube",
            PrimitiveType::Heart => "Heart",
            PrimitiveType::Star => "Star",
            PrimitiveType::Icosahedron => "Icosahedron",
            PrimitiveType::Ring => "Ring",
            PrimitiveType::Dice => "Dice",
            PrimitiveType::Diamond => "Diamond",
            PrimitiveType::Connector => "Connector",
            PrimitiveType::SvgExtrusion => "SVG Shape",
            PrimitiveType::ImportedMesh => "Imported Mesh",
        }
    }

    /// Standard Tinkercad Basic Shapes panel order (24 entries including Box Hole & Cylinder Hole)
    pub fn basic_shape_catalog() -> &'static [(PrimitiveType, ShapeMode, &'static str)] {
        &[
            (PrimitiveType::Box, ShapeMode::Solid, "Box"),
            (PrimitiveType::Cylinder, ShapeMode::Solid, "Cylinder"),
            (PrimitiveType::Box, ShapeMode::Hole, "Box"),
            (PrimitiveType::Cylinder, ShapeMode::Hole, "Cylinder"),
            (PrimitiveType::Sphere, ShapeMode::Solid, "Sphere"),
            (PrimitiveType::Scribble, ShapeMode::Solid, "Scribble"),
            (PrimitiveType::ExtrudeSketch, ShapeMode::Solid, "Extrude Sketch"),
            (PrimitiveType::RevolveSketch, ShapeMode::Solid, "Revolve Sketch"),
            (PrimitiveType::Roof, ShapeMode::Solid, "Roof"),
            (PrimitiveType::Cone, ShapeMode::Solid, "Cone"),
            (PrimitiveType::RoundRoof, ShapeMode::Solid, "Round Roof"),
            (PrimitiveType::Text, ShapeMode::Solid, "Text"),
            (PrimitiveType::Wedge, ShapeMode::Solid, "Wedge"),
            (PrimitiveType::Pyramid, ShapeMode::Solid, "Pyramid"),
            (PrimitiveType::HalfSphere, ShapeMode::Solid, "Half Sphere"),
            (PrimitiveType::Polygon, ShapeMode::Solid, "Polygon"),
            (PrimitiveType::Paraboloid, ShapeMode::Solid, "Paraboloid"),
            (PrimitiveType::Torus, ShapeMode::Solid, "Torus"),
            (PrimitiveType::Tube, ShapeMode::Solid, "Tube"),
            (PrimitiveType::Heart, ShapeMode::Solid, "Heart"),
            (PrimitiveType::Star, ShapeMode::Solid, "Star"),
            (PrimitiveType::Icosahedron, ShapeMode::Solid, "Icosahedron"),
            (PrimitiveType::Ring, ShapeMode::Solid, "Ring"),
            (PrimitiveType::Dice, ShapeMode::Solid, "Dice"),
            (PrimitiveType::Diamond, ShapeMode::Solid, "Diamond"),
            (PrimitiveType::Connector, ShapeMode::Solid, "Connector"),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform3D {
    pub position: [f32; 3],
    pub rotation: [f32; 3], // Euler XYZ radians
    pub scale: [f32; 3],
}

impl Default for Transform3D {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl Transform3D {
    pub fn pos_vec(&self) -> Vec3 {
        Vec3::from_array(self.position)
    }

    pub fn set_pos(&mut self, v: Vec3) {
        self.position = v.to_array();
    }

    pub fn rot_vec(&self) -> Vec3 {
        Vec3::from_array(self.rotation)
    }

    pub fn scale_vec(&self) -> Vec3 {
        Vec3::from_array(self.scale)
    }

    pub fn to_mat4(&self) -> Mat4 {
        let q = Quat::from_euler(
            EulerRot::XYZ,
            self.rotation[0],
            self.rotation[1],
            self.rotation[2],
        );
        Mat4::from_scale_rotation_translation(self.scale_vec(), q, self.pos_vec())
    }

    pub fn from_mat4(m: Mat4) -> Self {
        let (scale, rot, pos) = m.to_scale_rotation_translation();
        let (rx, ry, rz) = rot.to_euler(EulerRot::XYZ);
        Self {
            position: pos.to_array(),
            rotation: [rx, ry, rz],
            scale: scale.to_array(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SerializedMesh {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

fn default_scale_top() -> f32 {
    1.0
}

fn default_revolve_degrees() -> f32 {
    360.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShapeParams {
    pub length: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub steps: u32,
    pub sides: u32,
    pub bevel: f32,
    pub bevel_segments: u32,
    pub top_radius: f32,
    pub base_radius: f32,
    pub tube: f32,
    pub wall_thickness: f32,
    pub points: u32,
    pub inner_radius: f32,
    pub text: String,
    pub font_style: FontStyle,
    pub contours: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    pub subtract_contours: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    pub twist_degrees: f32,
    #[serde(default = "default_scale_top")]
    pub scale_top: f32,
    #[serde(default = "default_revolve_degrees")]
    pub revolve_degrees: f32,
    #[serde(default)]
    pub revolve_offset: f32,
    pub imported_mesh: Option<SerializedMesh>,
}

impl ShapeParams {
    pub fn default_for(kind: PrimitiveType) -> Self {
        let mut p = Self {
            length: 20.0,
            width: 20.0,
            height: 20.0,
            radius: 0.0,
            steps: 10,
            sides: 20,
            bevel: 0.0,
            bevel_segments: 1,
            top_radius: 0.0,
            base_radius: 10.0,
            tube: 2.5,
            wall_thickness: 2.5,
            points: 5,
            inner_radius: 0.5,
            text: "TEXT".to_string(),
            font_style: FontStyle::Sans,
            contours: Vec::new(),
            subtract_contours: Vec::new(),
            twist_degrees: 0.0,
            scale_top: 1.0,
            revolve_degrees: 360.0,
            revolve_offset: 0.0,
            imported_mesh: None,
        };
        match kind {
            PrimitiveType::Box => {
                p.radius = 0.0;
                p.steps = 10;
            }
            PrimitiveType::Cylinder => {
                p.sides = 20;
                p.bevel = 0.0;
                p.bevel_segments = 1;
            }
            PrimitiveType::Sphere => {
                p.steps = 18;
            }
            PrimitiveType::HalfSphere | PrimitiveType::Paraboloid => {
                p.steps = 18;
                p.height = 10.0;
            }
            PrimitiveType::Roof | PrimitiveType::RoundRoof | PrimitiveType::Wedge => {
                p.height = 10.0;
            }
            PrimitiveType::Cone => {
                p.top_radius = 0.0;
                p.base_radius = 10.0;
                p.height = 20.0;
                p.sides = 24;
            }
            PrimitiveType::Pyramid => {
                p.sides = 4;
                p.height = 20.0;
            }
            PrimitiveType::Polygon => {
                p.sides = 6;
                p.bevel = 0.0;
                p.bevel_segments = 1;
            }
            PrimitiveType::Torus => {
                p.radius = 10.0;
                p.tube = 2.5;
                p.sides = 16;
                p.steps = 24;
            }
            PrimitiveType::Tube => {
                p.radius = 10.0;
                p.wall_thickness = 2.5;
                p.sides = 24;
                p.bevel = 0.0;
                p.bevel_segments = 1;
                p.height = 10.0;
            }
            PrimitiveType::Ring => {
                p.radius = 10.0;
                p.tube = 3.0;
                p.height = 5.0;
                p.sides = 24;
            }
            PrimitiveType::Star => {
                p.points = 5;
                p.radius = 12.0;
                p.inner_radius = 0.45;
                p.height = 6.0;
            }
            PrimitiveType::Heart => {
                p.height = 10.0;
            }
            PrimitiveType::Text => {
                p.text = "TEXT".to_string();
                p.height = 10.0;
                p.bevel = 0.0;
                p.bevel_segments = 1;
                p.font_style = FontStyle::Sans;
            }
            PrimitiveType::Scribble | PrimitiveType::SvgExtrusion => {
                p.height = 10.0;
                p.contours = vec![vec![
                    [-8.0, -8.0],
                    [8.0, -8.0],
                    [8.0, 8.0],
                    [-8.0, 8.0],
                ]];
            }
            PrimitiveType::ExtrudeSketch => {
                p.height = 10.0;
                p.scale_top = 1.0;
                p.twist_degrees = 0.0;
                p.contours = vec![vec![
                    [-10.0, -10.0],
                    [10.0, -10.0],
                    [10.0, -2.0],
                    [-2.0, -2.0],
                    [-2.0, 10.0],
                    [-10.0, 10.0],
                ]];
            }
            PrimitiveType::RevolveSketch => {
                p.sides = 32;
                p.revolve_degrees = 360.0;
                p.revolve_offset = 0.0;
                // Classic chalice / vase silhouette in X >= 0
                p.contours = vec![vec![
                    [0.0, 0.0],
                    [8.0, 0.0],
                    [8.0, 2.0],
                    [3.0, 3.5],
                    [2.5, 9.0],
                    [7.5, 13.0],
                    [9.0, 20.0],
                    [7.2, 20.0],
                    [5.8, 13.5],
                    [0.0, 11.5],
                ]];
            }
            PrimitiveType::Diamond => {
                p.sides = 8;
                p.height = 14.0;
            }
            PrimitiveType::Dice | PrimitiveType::Icosahedron | PrimitiveType::Connector => {}
            PrimitiveType::ImportedMesh => {}
        }
        p
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrimitiveNode {
    pub id: Uuid,
    pub primitive_type: PrimitiveType,
    pub name: String,
    pub mode: ShapeMode,
    pub color: [u8; 3],
    pub transparent: bool,
    pub locked: bool,
    pub hidden: bool,
    pub transform: Transform3D,
    pub params: ShapeParams,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupNode {
    pub id: Uuid,
    pub name: String,
    pub mode: ShapeMode,
    pub color: [u8; 3],
    pub multicolor: bool,
    pub transparent: bool,
    pub locked: bool,
    pub hidden: bool,
    pub transform: Transform3D,
    pub children: Vec<SceneNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SceneNode {
    Primitive(PrimitiveNode),
    Group(GroupNode),
}

impl SceneNode {
    pub fn new_primitive(kind: PrimitiveType, mode: ShapeMode, position: Vec3) -> Self {
        let mut transform = Transform3D::default();
        transform.set_pos(position);
        Self::Primitive(PrimitiveNode {
            id: Uuid::new_v4(),
            primitive_type: kind,
            name: kind.display_name().to_string(),
            mode,
            color: default_shape_color(kind),
            transparent: false,
            locked: false,
            hidden: false,
            transform,
            params: ShapeParams::default_for(kind),
        })
    }

    pub fn id(&self) -> Uuid {
        match self {
            SceneNode::Primitive(p) => p.id,
            SceneNode::Group(g) => g.id,
        }
    }

    pub fn set_id(&mut self, id: Uuid) {
        match self {
            SceneNode::Primitive(p) => p.id = id,
            SceneNode::Group(g) => g.id = id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            SceneNode::Primitive(p) => &p.name,
            SceneNode::Group(g) => &g.name,
        }
    }

    pub fn mode(&self) -> ShapeMode {
        match self {
            SceneNode::Primitive(p) => p.mode,
            SceneNode::Group(g) => g.mode,
        }
    }

    pub fn set_mode(&mut self, mode: ShapeMode) {
        match self {
            SceneNode::Primitive(p) => p.mode = mode,
            SceneNode::Group(g) => g.mode = mode,
        }
    }

    pub fn color(&self) -> [u8; 3] {
        match self {
            SceneNode::Primitive(p) => p.color,
            SceneNode::Group(g) => g.color,
        }
    }

    pub fn set_color(&mut self, color: [u8; 3]) {
        match self {
            SceneNode::Primitive(p) => p.color = color,
            SceneNode::Group(g) => g.color = color,
        }
    }

    pub fn transparent(&self) -> bool {
        match self {
            SceneNode::Primitive(p) => p.transparent,
            SceneNode::Group(g) => g.transparent,
        }
    }

    pub fn set_transparent(&mut self, t: bool) {
        match self {
            SceneNode::Primitive(p) => p.transparent = t,
            SceneNode::Group(g) => g.transparent = t,
        }
    }

    pub fn locked(&self) -> bool {
        match self {
            SceneNode::Primitive(p) => p.locked,
            SceneNode::Group(g) => g.locked,
        }
    }

    pub fn set_locked(&mut self, l: bool) {
        match self {
            SceneNode::Primitive(p) => p.locked = l,
            SceneNode::Group(g) => g.locked = l,
        }
    }

    pub fn hidden(&self) -> bool {
        match self {
            SceneNode::Primitive(p) => p.hidden,
            SceneNode::Group(g) => g.hidden,
        }
    }

    pub fn set_hidden(&mut self, h: bool) {
        match self {
            SceneNode::Primitive(p) => p.hidden = h,
            SceneNode::Group(g) => g.hidden = h,
        }
    }

    pub fn transform(&self) -> &Transform3D {
        match self {
            SceneNode::Primitive(p) => &p.transform,
            SceneNode::Group(g) => &g.transform,
        }
    }

    pub fn transform_mut(&mut self) -> &mut Transform3D {
        match self {
            SceneNode::Primitive(p) => &mut p.transform,
            SceneNode::Group(g) => &mut g.transform,
        }
    }

    pub fn clone_with_fresh_ids(&self) -> Self {
        match self {
            SceneNode::Primitive(p) => {
                let mut cloned = p.clone();
                cloned.id = Uuid::new_v4();
                SceneNode::Primitive(cloned)
            }
            SceneNode::Group(g) => {
                let mut cloned = g.clone();
                cloned.id = Uuid::new_v4();
                cloned.children = cloned
                    .children
                    .iter()
                    .map(|c| c.clone_with_fresh_ids())
                    .collect();
                SceneNode::Group(cloned)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WorkplaneFrame {
    pub origin: [f32; 3],
    pub x_axis: [f32; 3],
    pub y_axis: [f32; 3],
    pub normal: [f32; 3],
    pub is_custom: bool,
}

impl Default for WorkplaneFrame {
    fn default() -> Self {
        Self {
            origin: [0.0, 0.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 1.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            is_custom: false,
        }
    }
}

impl WorkplaneFrame {
    pub fn from_point_normal(point: Vec3, normal: Vec3) -> Self {
        let n = normal.normalize_or_zero();
        let n = if n.length_squared() < 1e-6 { Vec3::Z } else { n };
        let ref_up = if n.z.abs() < 0.99 { Vec3::Z } else { Vec3::Y };
        let x = ref_up.cross(n).normalize_or_zero();
        let x = if x.length_squared() < 1e-6 { Vec3::X } else { x };
        let y = n.cross(x).normalize();
        Self {
            origin: point.to_array(),
            x_axis: x.to_array(),
            y_axis: y.to_array(),
            normal: n.to_array(),
            is_custom: true,
        }
    }

    pub fn origin_vec(&self) -> Vec3 {
        Vec3::from_array(self.origin)
    }

    pub fn x_vec(&self) -> Vec3 {
        Vec3::from_array(self.x_axis)
    }

    pub fn y_vec(&self) -> Vec3 {
        Vec3::from_array(self.y_axis)
    }

    pub fn normal_vec(&self) -> Vec3 {
        Vec3::from_array(self.normal)
    }

    pub fn to_world_mat4(&self) -> Mat4 {
        Mat4::from_cols(
            self.x_vec().extend(0.0),
            self.y_vec().extend(0.0),
            self.normal_vec().extend(0.0),
            self.origin_vec().extend(1.0),
        )
    }

    pub fn world_to_local(&self, world: Vec3) -> Vec3 {
        let rel = world - self.origin_vec();
        Vec3::new(
            rel.dot(self.x_vec()),
            rel.dot(self.y_vec()),
            rel.dot(self.normal_vec()),
        )
    }

    pub fn local_to_world(&self, local: Vec3) -> Vec3 {
        self.origin_vec()
            + self.x_vec() * local.x
            + self.y_vec() * local.y
            + self.normal_vec() * local.z
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridUnit {
    Millimeters,
    Inches,
    Bricks,
}

impl GridUnit {
    pub fn suffix(self) -> &'static str {
        match self {
            GridUnit::Millimeters => "mm",
            GridUnit::Inches => "in",
            GridUnit::Bricks => "b",
        }
    }

    /// Factor to convert internal mm to display unit
    pub fn from_mm(self, mm: f32) -> f32 {
        match self {
            GridUnit::Millimeters => mm,
            GridUnit::Inches => mm / 25.4,
            GridUnit::Bricks => mm / 8.0,
        }
    }

    /// Factor to convert display unit back to internal mm
    pub fn to_mm(self, val: f32) -> f32 {
        match self {
            GridUnit::Millimeters => val,
            GridUnit::Inches => val * 25.4,
            GridUnit::Bricks => val * 8.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridSettings {
    pub unit: GridUnit,
    pub width: f32,
    pub length: f32,
    pub snap: f32, // mm (0.0 = Off)
    pub show_shadows: bool,
    pub bg_color: [u8; 3],
}

impl Default for GridSettings {
    fn default() -> Self {
        Self {
            unit: GridUnit::Millimeters,
            width: 200.0,
            length: 200.0,
            snap: 1.0,
            show_shadows: true,
            bg_color: BG_VIEWPORT_U8,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RulerState {
    pub visible: bool,
    pub origin: [f32; 3],
    pub use_midpoint: bool,
}

impl Default for RulerState {
    fn default() -> Self {
        Self {
            visible: false,
            origin: [0.0, 0.0, 0.0],
            use_midpoint: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteItem {
    pub id: Uuid,
    pub position: [f32; 3],
    pub text: String,
    pub expanded: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneDocument {
    pub id: Uuid,
    pub name: String,
    pub nodes: HashMap<Uuid, SceneNode>,
    pub root_ids: Vec<Uuid>,
    pub notes: Vec<NoteItem>,
    pub notes_visible: bool,
    pub grid: GridSettings,
    pub ruler: RulerState,
}

impl SceneDocument {
    pub fn new_empty() -> Self {
        let id = Uuid::new_v4();
        let seed = id.as_u128() as u64;
        Self {
            id,
            name: generate_project_name(seed),
            nodes: HashMap::new(),
            root_ids: Vec::new(),
            notes: Vec::new(),
            notes_visible: true,
            grid: GridSettings::default(),
            ruler: RulerState::default(),
        }
    }

    pub fn add_root_node(&mut self, node: SceneNode) -> Uuid {
        let id = node.id();
        self.nodes.insert(id, node);
        self.root_ids.push(id);
        id
    }

    pub fn remove_root_node(&mut self, id: Uuid) -> Option<SceneNode> {
        self.root_ids.retain(|&x| x != id);
        self.nodes.remove(&id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomShapeAsset {
    pub id: Uuid,
    pub name: String,
    pub node: SceneNode,
}

pub fn snap_value(val: f32, snap: f32) -> f32 {
    if snap <= 1e-5 {
        val
    } else {
        (val / snap).round() * snap
    }
}
