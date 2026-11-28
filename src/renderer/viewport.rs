use std::collections::HashMap;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use eframe::egui::{self, PaintCallbackInfo};
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor};
use eframe::wgpu;
use eframe::wgpu::util::DeviceExt;
use glam::Mat4;
use uuid::Uuid;

use crate::kernel::mesh::{TriMesh, Vertex};
use crate::model::scene::WorkplaneFrame;

const MSAA_SAMPLES: u32 = 4;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct CameraUniform {
    pub view_proj: [[f32; 4]; 4],
    pub eye_pos: [f32; 4],
    pub workplane_origin: [f32; 4],
    pub workplane_x: [f32; 4],
    pub workplane_y: [f32; 4],
    pub workplane_n: [f32; 4],
    pub grid_params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct MeshUniform {
    pub model: [[f32; 4]; 4],
    pub color_override: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct LineVertex {
    pub pos: [f32; 3],
    pub color: [f32; 4],
}

pub struct GpuMeshBuffers {
    pub hash: u64,
    pub vertex_buf: wgpu::Buffer,
    pub index_buf: wgpu::Buffer,
    pub index_count: u32,
}

#[derive(Clone)]
pub struct DrawNodeItem {
    pub id: Uuid,
    pub hash: u64,
    pub mesh: Arc<TriMesh>,
    pub model: Mat4,
    pub is_hole: bool,
    pub is_transparent: bool,
    pub is_selected: bool,
}

pub struct OffscreenTargets {
    pub width: u32,
    pub height: u32,
    pub msaa_view: wgpu::TextureView,
    pub resolve_view: wgpu::TextureView,
    pub depth_view: wgpu::TextureView,
    pub blit_bind_group: wgpu::BindGroup,
}

pub struct ViewportGpuState {
    pub target_format: wgpu::TextureFormat,
    pub camera_buf: wgpu::Buffer,
    pub camera_bg: wgpu::BindGroup,
    pub mesh_bgl: wgpu::BindGroupLayout,
    pub blit_bgl: wgpu::BindGroupLayout,
    pub blit_sampler: wgpu::Sampler,

    pub solid_pipeline: wgpu::RenderPipeline,
    pub hole_pipeline: wgpu::RenderPipeline,
    pub shadow_pipeline: wgpu::RenderPipeline,
    pub grid_pipeline: wgpu::RenderPipeline,
    pub line_pipeline: wgpu::RenderPipeline,
    pub blit_pipeline: wgpu::RenderPipeline,

    pub meshes: HashMap<Uuid, GpuMeshBuffers>,
    pub mesh_uniform_pool: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    pub line_buf: Option<wgpu::Buffer>,
    pub line_count: u32,
    pub targets: Option<OffscreenTargets>,
}

impl ViewportGpuState {
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("localcad_shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });

        let camera_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera_uniform"),
            size: std::mem::size_of::<CameraUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let camera_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let camera_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera_bg"),
            layout: &camera_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buf.as_entire_binding(),
            }],
        });

        let mesh_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mesh_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let blit_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blit_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let blit_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("blit_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let mesh_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mesh_pl_layout"),
            bind_group_layouts: &[Some(&camera_bgl), Some(&mesh_bgl)],
            immediate_size: 0,
        });

        let cam_only_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cam_only_pl_layout"),
            bind_group_layouts: &[Some(&camera_bgl)],
            immediate_size: 0,
        });

        let blit_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blit_pl_layout"),
            bind_group_layouts: &[Some(&blit_bgl)],
            immediate_size: 0,
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4],
        };

        let line_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LineVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
        };

        let offscreen_format = wgpu::TextureFormat::Bgra8Unorm;
        let depth_state = |write: bool| {
            Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(write),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            })
        };
        let msaa_state = wgpu::MultisampleState {
            count: MSAA_SAMPLES,
            mask: !0,
            alpha_to_coverage_enabled: false,
        };

        let solid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("solid_pipeline"),
            layout: Some(&mesh_pl_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("mesh_vs"),
                buffers: &[Some(vertex_layout.clone())],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: depth_state(true),
            multisample: msaa_state,
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("solid_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: offscreen_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        let hole_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hole_pipeline"),
            layout: Some(&mesh_pl_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("mesh_vs"),
                buffers: &[Some(vertex_layout.clone())],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: depth_state(false),
            multisample: msaa_state,
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("hole_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: offscreen_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow_pipeline"),
            layout: Some(&mesh_pl_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("shadow_vs"),
                buffers: &[Some(vertex_layout)],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: depth_state(false),
            multisample: msaa_state,
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("shadow_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: offscreen_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        let grid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("grid_pipeline"),
            layout: Some(&cam_only_pl_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("grid_vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: depth_state(false),
            multisample: msaa_state,
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("grid_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: offscreen_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        let line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("line_pipeline"),
            layout: Some(&cam_only_pl_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("line_vs"),
                buffers: &[Some(line_layout)],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: depth_state(false),
            multisample: msaa_state,
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("line_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: offscreen_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blit_pipeline"),
            layout: Some(&blit_pl_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("blit_vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("blit_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        Self {
            target_format,
            camera_buf,
            camera_bg,
            mesh_bgl,
            blit_bgl,
            blit_sampler,
            solid_pipeline,
            hole_pipeline,
            shadow_pipeline,
            grid_pipeline,
            line_pipeline,
            blit_pipeline,
            meshes: HashMap::new(),
            mesh_uniform_pool: Vec::new(),
            line_buf: None,
            line_count: 0,
            targets: None,
        }
    }

    fn ensure_targets(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if let Some(ref t) = self.targets {
            if t.width == w && t.height == h {
                return;
            }
        }

        let offscreen_format = wgpu::TextureFormat::Bgra8Unorm;
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };

        let msaa_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vp_msaa"),
            size,
            mip_level_count: 1,
            sample_count: MSAA_SAMPLES,
            dimension: wgpu::TextureDimension::D2,
            format: offscreen_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });

        let resolve_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vp_resolve"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: offscreen_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vp_depth"),
            size,
            mip_level_count: 1,
            sample_count: MSAA_SAMPLES,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });

        let msaa_view = msaa_tex.create_view(&Default::default());
        let resolve_view = resolve_tex.create_view(&Default::default());
        let depth_view = depth_tex.create_view(&Default::default());

        let blit_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blit_bg"),
            layout: &self.blit_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&resolve_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.blit_sampler),
                },
            ],
        });

        self.targets = Some(OffscreenTargets {
            width: w,
            height: h,
            msaa_view,
            resolve_view,
            depth_view,
            blit_bind_group,
        });
    }

    fn ensure_uniform_slot(&mut self, device: &wgpu::Device, idx: usize) {
        while self.mesh_uniform_pool.len() <= idx {
            let buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mesh_u_buf"),
                size: std::mem::size_of::<MeshUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mesh_u_bg"),
                layout: &self.mesh_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buf.as_entire_binding(),
                }],
            });
            self.mesh_uniform_pool.push((buf, bg));
        }
    }
}

pub struct ViewportPaintCallback {
    pub viewport_rect: egui::Rect,
    pub view_proj: Mat4,
    pub eye_pos: [f32; 3],
    pub workplane: WorkplaneFrame,
    pub grid_width: f32,
    pub grid_length: f32,
    pub show_shadows: bool,
    pub bg_color: [f32; 3],
    pub draw_items: Vec<DrawNodeItem>,
    pub lines: Vec<LineVertex>,
}

impl CallbackTrait for ViewportPaintCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen_descriptor: &ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(state) = callback_resources.get_mut::<ViewportGpuState>() else {
            return Vec::new();
        };

        let px_w = ((self.viewport_rect.width() * screen_descriptor.pixels_per_point).round() as u32).max(1);
        let px_h = ((self.viewport_rect.height() * screen_descriptor.pixels_per_point).round() as u32).max(1);
        state.ensure_targets(device, px_w, px_h);

        let cam_u = CameraUniform {
            view_proj: self.view_proj.to_cols_array_2d(),
            eye_pos: [self.eye_pos[0], self.eye_pos[1], self.eye_pos[2], 1.0],
            workplane_origin: [
                self.workplane.origin[0],
                self.workplane.origin[1],
                self.workplane.origin[2],
                1.0,
            ],
            workplane_x: [
                self.workplane.x_axis[0],
                self.workplane.x_axis[1],
                self.workplane.x_axis[2],
                0.0,
            ],
            workplane_y: [
                self.workplane.y_axis[0],
                self.workplane.y_axis[1],
                self.workplane.y_axis[2],
                0.0,
            ],
            workplane_n: [
                self.workplane.normal[0],
                self.workplane.normal[1],
                self.workplane.normal[2],
                0.0,
            ],
            grid_params: [
                self.grid_width,
                self.grid_length,
                if self.workplane.is_custom { 1.0 } else { 0.0 },
                if self.show_shadows { 1.0 } else { 0.0 },
            ],
        };
        queue.write_buffer(&state.camera_buf, 0, bytemuck::bytes_of(&cam_u));

        // Upload/refresh changed meshes
        for (slot_idx, item) in self.draw_items.iter().enumerate() {
            let needs_upload = state
                .meshes
                .get(&item.id)
                .map(|m| m.hash != item.hash)
                .unwrap_or(true);
            if needs_upload && !item.mesh.is_empty() {
                let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("node_vbuf"),
                    contents: bytemuck::cast_slice(&item.mesh.vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("node_ibuf"),
                    contents: bytemuck::cast_slice(&item.mesh.indices),
                    usage: wgpu::BufferUsages::INDEX,
                });
                state.meshes.insert(
                    item.id,
                    GpuMeshBuffers {
                        hash: item.hash,
                        vertex_buf: vbuf,
                        index_buf: ibuf,
                        index_count: item.mesh.indices.len() as u32,
                    },
                );
            }
            state.ensure_uniform_slot(device, slot_idx);
            let mu = MeshUniform {
                model: item.model.to_cols_array_2d(),
                color_override: [0.0, 0.0, 0.0, if item.is_selected { 1.0 } else { 0.0 }],
            };
            queue.write_buffer(&state.mesh_uniform_pool[slot_idx].0, 0, bytemuck::bytes_of(&mu));
        }

        // Upload 3D overlay lines
        if !self.lines.is_empty() {
            let lbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("overlay_lines"),
                contents: bytemuck::cast_slice(&self.lines),
                usage: wgpu::BufferUsages::VERTEX,
            });
            state.line_buf = Some(lbuf);
            state.line_count = self.lines.len() as u32;
        } else {
            state.line_count = 0;
        }

        // Render offscreen MSAA 3D scene
        let Some(ref targets) = state.targets else {
            return Vec::new();
        };

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("localcad_3d_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.msaa_view,
                    resolve_target: Some(&targets.resolve_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: self.bg_color[0] as f64,
                            g: self.bg_color[1] as f64,
                            b: self.bg_color[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Discard,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });

            // 1. Workplane grid first if default floor (so objects sitting on Z=0 draw cleanly over it)
            if !self.workplane.is_custom {
                pass.set_pipeline(&state.grid_pipeline);
                pass.set_bind_group(0, &state.camera_bg, &[]);
                pass.draw(0..6, 0..1);
            }

            // 2. Ground shadows
            if self.show_shadows {
                pass.set_pipeline(&state.shadow_pipeline);
                pass.set_bind_group(0, &state.camera_bg, &[]);
                for (slot_idx, item) in self.draw_items.iter().enumerate() {
                    if let Some(gpu) = state.meshes.get(&item.id) {
                        if gpu.index_count > 0 && !item.is_hole {
                            pass.set_bind_group(1, &state.mesh_uniform_pool[slot_idx].1, &[]);
                            pass.set_vertex_buffer(0, gpu.vertex_buf.slice(..));
                            pass.set_index_buffer(gpu.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                            pass.draw_indexed(0..gpu.index_count, 0, 0..1);
                        }
                    }
                }
            }

            // 3. Opaque solids
            pass.set_pipeline(&state.solid_pipeline);
            pass.set_bind_group(0, &state.camera_bg, &[]);
            for (slot_idx, item) in self.draw_items.iter().enumerate() {
                if !item.is_hole && !item.is_transparent {
                    if let Some(gpu) = state.meshes.get(&item.id) {
                        if gpu.index_count > 0 {
                            pass.set_bind_group(1, &state.mesh_uniform_pool[slot_idx].1, &[]);
                            pass.set_vertex_buffer(0, gpu.vertex_buf.slice(..));
                            pass.set_index_buffer(gpu.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                            pass.draw_indexed(0..gpu.index_count, 0, 0..1);
                        }
                    }
                }
            }

            // 4. Custom tilted Workplane (drawn over geometry faces cleanly)
            if self.workplane.is_custom {
                pass.set_pipeline(&state.grid_pipeline);
                pass.set_bind_group(0, &state.camera_bg, &[]);
                pass.draw(0..6, 0..1);
            }

            // 5. Transparent solids & hatched Holes
            pass.set_pipeline(&state.solid_pipeline);
            for (slot_idx, item) in self.draw_items.iter().enumerate() {
                if !item.is_hole && item.is_transparent {
                    if let Some(gpu) = state.meshes.get(&item.id) {
                        if gpu.index_count > 0 {
                            pass.set_bind_group(1, &state.mesh_uniform_pool[slot_idx].1, &[]);
                            pass.set_vertex_buffer(0, gpu.vertex_buf.slice(..));
                            pass.set_index_buffer(gpu.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                            pass.draw_indexed(0..gpu.index_count, 0, 0..1);
                        }
                    }
                }
            }

            pass.set_pipeline(&state.hole_pipeline);
            pass.set_bind_group(0, &state.camera_bg, &[]);
            for (slot_idx, item) in self.draw_items.iter().enumerate() {
                if item.is_hole {
                    if let Some(gpu) = state.meshes.get(&item.id) {
                        if gpu.index_count > 0 {
                            pass.set_bind_group(1, &state.mesh_uniform_pool[slot_idx].1, &[]);
                            pass.set_vertex_buffer(0, gpu.vertex_buf.slice(..));
                            pass.set_index_buffer(gpu.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                            pass.draw_indexed(0..gpu.index_count, 0, 0..1);
                        }
                    }
                }
            }

            // 6. 3D overlay lines
            if state.line_count > 0 {
                if let Some(ref lbuf) = state.line_buf {
                    pass.set_pipeline(&state.line_pipeline);
                    pass.set_bind_group(0, &state.camera_bg, &[]);
                    pass.set_vertex_buffer(0, lbuf.slice(..));
                    pass.draw(0..state.line_count, 0..1);
                }
            }
        }

        Vec::new()
    }

    fn paint(
        &self,
        _info: PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let Some(state) = callback_resources.get::<ViewportGpuState>() else {
            return;
        };
        let Some(ref targets) = state.targets else {
            return;
        };
        render_pass.set_pipeline(&state.blit_pipeline);
        render_pass.set_bind_group(0, &targets.blit_bind_group, &[]);
        render_pass.draw(0..6, 0..1);
    }
}

pub fn init_viewport_gpu(cc: &eframe::CreationContext<'_>) {
    if let Some(ref render_state) = cc.wgpu_render_state {
        let gpu_state = ViewportGpuState::new(&render_state.device, render_state.target_format);
        render_state.renderer.write().callback_resources.insert(gpu_state);
    }
}

pub fn make_paint_callback(cb: ViewportPaintCallback) -> egui::PaintCallback {
    egui_wgpu::Callback::new_paint_callback(cb.viewport_rect, cb)
}
