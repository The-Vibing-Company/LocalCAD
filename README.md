<p align="center">
  <img src="assets/localcad.svg" width="72" alt="LocalCAD logo">
</p>

<h1 align="center">LocalCAD</h1>

<p align="center">
  <strong>Offline, native 1:1 alternative to Tinkercad 3D Design.</strong><br>
  Real solid CAD on your desktop — no browser, no account, no internet, no subscription.
</p>

<p align="center">
  <a href="https://github.com/fedoragobrowse-design/localcad/releases/latest"><img alt="Download" src="https://img.shields.io/badge/download-latest%20release-2ea44f"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS-1f6feb">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024%20edition-dea584">
</p>

![LocalCAD editing a robot model](docs/screenshots/hero.png)

## What it is

LocalCAD is a desktop 3D design tool for people who like Tinkercad's workflow but want a
real local application. Drag primitives onto a workplane, snap, align, group, subtract holes,
then export a watertight mesh for printing or laser cutting.

It is a single native Rust binary with a GPU viewport — it starts instantly and never talks
to a server. Designs are plain files on your disk, auto-saved with thumbnails, and fully
usable on a plane, in a classroom, or on a locked-down machine.

## Highlights

- **100% offline.** No sign-in, telemetry, or network calls. Local projects with autosave.
- **Native and fast.** Rust + `egui`/`wgpu`. Manifold CSG runs on a background worker, so the
  viewport stays interactive while meshes rebuild.
- **Solid modeling, not a mesh toy.** True CSG groups, hole shapes, exact dimension entry,
  rulers, workplanes, and non-destructive parametric primitives.
- **Tinkercad-shaped UI.** Shape palette, workplane, drag handles, corner radius, color
  swatches, view cube, and the same keyboard muscle memory.
- **Practical exports.** Binary STL, OBJ+MTL, GLB, 3MF and SVG slices, plus `.lcad` project
  archives for backup/sharing.

### Modeling

| | |
|---|---|
| Shapes | 25+ parametric primitives: box, cylinder, sphere, half sphere, paraboloid, roof, round roof, wedge, cone, pyramid, polygon, torus, tube, ring, star, heart, diamond, icosahedron, dice, connector, text, imported mesh |
| Sketch tools | Extrude and revolve sketches, freehand **Scribble**, SVG contour extrusion, TrueType **Text** (Sans/Mono/Serif/Rounded) |
| Editing | Move/rotate/scale gizmos, exact size fields, snap, align, mirror, group/ungroup, solid/hole modes, copy/paste, duplicate & repeat, undo/redo with history |
| Scene helpers | Workplane placement, ruler, cruise on surfaces, notes, per-shape colors, transparency, lock/hide |

### Import & export

| Import | Export |
|---|---|
| STL, OBJ, SVG, `.lcad` archive | STL (binary), OBJ + MTL, GLB, 3MF, SVG slice at Z=0 |

![Export dialog](docs/screenshots/export.png)

![Local projects dashboard](docs/screenshots/projects.png)

## Download

Grab the build for your OS from the [latest release](https://github.com/fedoragobrowse-design/localcad/releases/latest):

| OS | Asset | Install |
|---|---|---|
| **Linux x86_64** | `LocalCAD-linux-x86_64.tar.gz` | Extract, then `./localcad` or `./install-desktop.sh` |
| **Windows x86_64** | `LocalCAD-windows-x86_64.zip` | Extract and run `LocalCAD.exe` |
| **macOS (Apple Silicon + Intel)** | `LocalCAD-macos-universal.zip` | Unzip, drag `LocalCAD.app` to Applications |

Notes:

- Windows and macOS builds are unsigned. Windows SmartScreen may ask you to confirm
  ("More info" → "Run anyway"); on macOS, right-click the app → **Open** the first time,
  or run `xattr -dr com.apple.quarantine /Applications/LocalCAD.app`.
- Linux needs a working Vulkan or OpenGL driver. On minimal systems install Mesa
  (`mesa-vulkan-drivers` / `libgl1-mesa-dri`).
- The release assets are produced by the GitHub Actions workflow in
  [`.github/workflows/release.yml`](.github/workflows/release.yml).

## Build from source

Requires [Rust](https://rustup.rs) stable (edition 2024, Rust 1.85+) and a GPU with Vulkan,
Metal, DX12, or OpenGL support.

```bash
git clone https://github.com/fedoragobrowse-design/localcad.git
cd localcad
cargo run --release
```

Linux build dependencies (Debian/Ubuntu):

```bash
sudo apt-get install -y build-essential pkg-config \
  libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev
```

The stripped release binary is written to `target/release/localcad`.

## Keyboard shortcuts

| Action | Shortcut |
|---|---|
| Undo / Redo | `Ctrl+Z` / `Ctrl+Y` (or `Ctrl+Shift+Z`) |
| Copy / Paste | `Ctrl+C` / `Ctrl+V` |
| Duplicate & repeat | `Ctrl+D` |
| Group / Ungroup | `Ctrl+G` / `Ctrl+Shift+G` |
| Select all / Deselect | `Ctrl+A` / `Esc` |
| Delete | `Del` / `Backspace` |
| Frame selection | `F` |
| Duplicate | `D` |
| Align / Mirror | `L` / `M` |
| Workplane / Ruler | `W` / `R` |
| Cruise on surfaces | `C` |
| Place note | `N` |
| Hide / Show all | `H` / `Ctrl+Shift+H` |
| Extrude / Revolve | `Shift+E` / `Shift+R` |
| Scribble | `Shift+S` |

## Where designs are stored

| OS | Folder |
|---|---|
| Linux | `~/.local/share/LocalCAD/projects` |
| macOS | `~/Library/Application Support/LocalCAD/projects` |
| Windows | `%LOCALAPPDATA%\LocalCAD\projects` |

Each project is a folder containing `project.json`, `meta.json`, and a `thumb.png`.
Backups are ordinary `.lcad` zip archives created from the Projects dashboard.

## Code map

| Path | Responsibility |
|---|---|
| `src/kernel/` | Manifold-backed primitives, CSG evaluation, background worker |
| `src/model/` | Scene graph, transforms, history, palette |
| `src/renderer/` | wgpu viewport, camera, thumbnails |
| `src/gizmos/` | Selection, drag handles, tools, dimension editing |
| `src/ui/` | Top bar, shapes panel, inspector, modals, sketch/scribble editors |
| `src/io/` | STL/OBJ/GLB/3MF/SVG import-export, project archives |
