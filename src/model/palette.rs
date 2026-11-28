use crate::model::scene::PrimitiveType;
use eframe::egui::Color32;

/// Exact Tinkercad UI design tokens
pub const BG_VIEWPORT_RGB: [f32; 3] = [0.949, 0.957, 0.969]; // #F2F4F7
pub const BG_VIEWPORT_U8: [u8; 3] = [242, 244, 247];

pub const HEADER_BG: Color32 = Color32::from_rgb(255, 255, 255);
pub const TOOLBAR_BG: Color32 = Color32::from_rgb(247, 248, 250);
pub const PANEL_BG: Color32 = Color32::from_rgb(255, 255, 255);
pub const BORDER_GRAY: Color32 = Color32::from_rgb(220, 224, 230);
pub const TEXT_DARK: Color32 = Color32::from_rgb(45, 50, 58);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(110, 118, 129);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(26, 133, 255);
pub const ACCENT_BLUE_HOVER: Color32 = Color32::from_rgb(61, 165, 244);
pub const HANDLE_HOVER_RED: Color32 = Color32::from_rgb(231, 76, 60);
pub const ORANGE_WORKPLANE: Color32 = Color32::from_rgb(245, 166, 35);

/// Tinkercad's 72-color preset swatch matrix (6 rows x 12 columns)
pub const TINKERCAD_SWATCHES: [[u8; 3]; 72] = [
    // Row 1: Bright vivid primaries & rainbow
    [232, 76, 61], [242, 140, 40], [241, 196, 15], [164, 207, 46],
    [46, 204, 113], [26, 188, 156], [46, 134, 222], [59, 91, 219],
    [142, 68, 173], [232, 67, 147], [255, 107, 129], [255, 255, 255],
    // Row 2: Pastel / light tints
    [248, 180, 174], [250, 207, 162], [250, 234, 159], [218, 238, 165],
    [168, 236, 197], [160, 230, 217], [168, 206, 243], [174, 189, 242],
    [208, 176, 224], [246, 174, 209], [255, 190, 200], [229, 232, 236],
    // Row 3: Medium-light tones
    [241, 132, 121], [246, 174, 102], [245, 215, 92], [192, 223, 107],
    [108, 220, 156], [92, 210, 188], [107, 171, 233], [116, 140, 231],
    [175, 122, 198], [239, 121, 178], [255, 148, 164], [190, 196, 204],
    // Row 4: Medium-rich tones
    [206, 56, 42], [214, 115, 24], [212, 168, 12], [136, 176, 34],
    [35, 168, 92], [20, 154, 128], [34, 108, 185], [44, 72, 184],
    [114, 52, 142], [198, 48, 120], [220, 78, 102], [142, 148, 156],
    // Row 5: Deep / dark shades
    [154, 38, 28], [162, 82, 16], [160, 124, 8], [98, 130, 22],
    [24, 124, 66], [14, 112, 92], [22, 78, 138], [30, 50, 138],
    [82, 36, 104], [148, 34, 88], [166, 52, 72], [86, 92, 100],
    // Row 6: Earthy, muted & charcoal/black
    [104, 24, 18], [122, 68, 32], [142, 108, 62], [72, 96, 36],
    [18, 86, 46], [16, 82, 74], [18, 54, 96], [28, 38, 94],
    [62, 28, 76], [108, 28, 66], [118, 92, 84], [32, 36, 42],
];

/// Authentic Tinkercad default spawn color per Basic Shape
pub fn default_shape_color(kind: PrimitiveType) -> [u8; 3] {
    match kind {
        PrimitiveType::Box => [232, 76, 61],
        PrimitiveType::Cylinder => [242, 140, 40],
        PrimitiveType::Sphere => [46, 134, 222],
        PrimitiveType::Scribble => [59, 130, 246],
        PrimitiveType::ExtrudeSketch => [26, 188, 156],
        PrimitiveType::RevolveSketch => [99, 102, 241],
        PrimitiveType::Roof => [46, 204, 113],
        PrimitiveType::Cone => [142, 68, 173],
        PrimitiveType::RoundRoof => [26, 188, 156],
        PrimitiveType::Text => [231, 76, 60],
        PrimitiveType::Wedge => [230, 126, 34],
        PrimitiveType::Pyramid => [241, 196, 15],
        PrimitiveType::HalfSphere => [52, 152, 219],
        PrimitiveType::Polygon => [22, 160, 133],
        PrimitiveType::Paraboloid => [39, 174, 96],
        PrimitiveType::Torus => [155, 89, 182],
        PrimitiveType::Tube => [243, 156, 18],
        PrimitiveType::Heart => [232, 67, 147],
        PrimitiveType::Star => [41, 128, 185],
        PrimitiveType::Icosahedron => [93, 173, 226],
        PrimitiveType::Ring => [211, 84, 0],
        PrimitiveType::Dice => [236, 240, 241],
        PrimitiveType::Diamond => [0, 188, 212],
        PrimitiveType::Connector => [39, 174, 96],
        PrimitiveType::SvgExtrusion => [59, 91, 219],
        PrimitiveType::ImportedMesh => [142, 148, 156],
    }
}

pub fn color_to_rgba_f32(rgb: [u8; 3], transparent: bool) -> [f32; 4] {
    [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
        if transparent { 0.45 } else { 1.0 },
    ]
}

pub fn generate_project_name(seed: u64) -> String {
    const ADJECTIVES: &[&str] = &[
        "Terrific", "Spectacular", "Ingenious", "Brillant", "Dazzling",
        "Fantastic", "Magnificent", "Grand", "Shiny", "Super",
        "Exquisite", "Mighty", "Vibrant", "Clever", "Glorious",
    ];
    const NOUNS_A: &[&str] = &[
        "Wafer", "Snik", "Turing", "Kasi", "Gabo",
        "Densor", "Fuzz", "Jaban", "Lumo", "Miga",
        "Novi", "Pixa", "Quark", "Roto", "Vexa",
    ];
    const NOUNS_B: &[&str] = &[
        "Crift", "Wolt", "Blonk", "Strix", "Plint",
        "Vorp", "Zing", "Krant", "Flib", "Morn",
        "Drak", "Spen", "Trel", "Glim", "Brax",
    ];
    let a = ADJECTIVES[(seed as usize) % ADJECTIVES.len()];
    let b = NOUNS_A[((seed >> 8) as usize) % NOUNS_A.len()];
    let c = NOUNS_B[((seed >> 16) as usize) % NOUNS_B.len()];
    format!("{a} {b}-{c}")
}
