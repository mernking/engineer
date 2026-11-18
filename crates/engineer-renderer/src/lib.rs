use engineer_core::Geom;
use wgpu::util::DeviceExt;

pub mod camera;
pub mod scene;

pub use camera::{Camera, CameraPreset, ProjectionMode};
pub use scene::{build_axes, build_scene, gen_axes, gen_grid, push_mesh, SceneOptions};

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub norm: [f32; 3],
    pub color: [f32; 4],
}

pub fn gen_mesh(geom: &Geom, model_scale: f32) -> (Vec<Vertex>, Vec<u32>) {
    match geom {
        Geom::Box { size } => gen_box(size[0], size[1], size[2]),
        Geom::Sphere { radius } => gen_sphere(*radius),
        Geom::Cylinder { radius, length } => gen_cylinder(*radius, *length),
        Geom::Mesh { filename, scale } => load_mesh_scaled(filename, *scale, model_scale),
    }
}

pub fn load_mesh_scaled(path: &str, scale: [f32; 3], model_scale: f32) -> (Vec<Vertex>, Vec<u32>) {
    let lower = path.to_lowercase();
    let mesh = if lower.ends_with(".obj") {
        load_obj(path).or_else(|| load_stl(path))
    } else {
        load_stl(path).or_else(|| load_obj(path))
    };

    let (mut verts, idx, is_fallback) = match mesh {
        Some(m) if !m.0.is_empty() => (m.0, m.1, false),
        _ => {
            // If mesh failed to load or file not found, generate a visible
            // placeholder marker so the user can see where the link is rather
            // than having a completely invisible model. Fallback boxes are sized
            // by model_scale (not the URDF mesh scale attribute) so every
            // placeholder is consistent, regardless of whether the mesh file
            // exists or what scale the URDF declared.
            eprintln!("Warning: Mesh file could not be loaded: {}", path);
            let size = 0.2 * model_scale.max(1e-4);
            let (v, i) = gen_box(size, size, size);
            (v, i, true)
        }
    };

    let sx = scale[0];
    let sy = scale[1];
    let sz = scale[2];
    let is_identity = (sx - 1.0).abs() < 1e-6 && (sy - 1.0).abs() < 1e-6 && (sz - 1.0).abs() < 1e-6;

    // Apply mesh scale to loaded-mesh vertices only. Fallback boxes are already
    // sized by model_scale, so skip re-application.
    if !is_identity && !is_fallback {
        for v in &mut verts {
            v.pos[0] *= sx;
            v.pos[1] *= sy;
            v.pos[2] *= sz;
            let nx = if sx.abs() > 1e-6 { v.norm[0] / sx } else { v.norm[0] };
            let ny = if sy.abs() > 1e-6 { v.norm[1] / sy } else { v.norm[1] };
            let nz = if sz.abs() > 1e-6 { v.norm[2] / sz } else { v.norm[2] };
            let len = (nx * nx + ny * ny + nz * nz).sqrt();
            if len > 1e-6 {
                v.norm = [nx / len, ny / len, nz / len];
            }
        }
    }

    (verts, idx)
}

/// Load a Wavefront OBJ file into triangle vertices and indices.
pub fn load_obj(path: &str) -> Option<(Vec<Vertex>, Vec<u32>)> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut verts: Vec<Vertex> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();

    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('#') || t.is_empty() {
            continue;
        }
        let parts: Vec<&str> = t.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }

        match parts[0] {
            "v" if parts.len() >= 4 => {
                if let (Ok(x), Ok(y), Ok(z)) = (
                    parts[1].parse::<f32>(),
                    parts[2].parse::<f32>(),
                    parts[3].parse::<f32>(),
                ) {
                    positions.push([x, y, z]);
                }
            }
            "vn" if parts.len() >= 4 => {
                if let (Ok(x), Ok(y), Ok(z)) = (
                    parts[1].parse::<f32>(),
                    parts[2].parse::<f32>(),
                    parts[3].parse::<f32>(),
                ) {
                    let len: f32 = (x * x + y * y + z * z).sqrt();
                    if len > 1e-6 {
                        normals.push([x / len, y / len, z / len]);
                    } else {
                        normals.push([0.0, 1.0, 0.0]);
                    }
                }
            }
            "f" if parts.len() >= 4 => {
                let mut face_verts = Vec::with_capacity(parts.len() - 1);
                for token in &parts[1..] {
                    let sub: Vec<&str> = token.split('/').collect();
                    let v_idx: Option<usize> = sub.first().and_then(|s| s.parse().ok()).map(|i: i32| {
                        if i < 0 {
                            (positions.len() as i32 + i + 1) as usize
                        } else {
                            i as usize
                        }
                    });
                    let vn_idx: Option<usize> = sub.get(2).and_then(|s| s.parse().ok()).map(|i: i32| {
                        if i < 0 {
                            (normals.len() as i32 + i + 1) as usize
                        } else {
                            i as usize
                        }
                    });

                    if let Some(vi) = v_idx {
                        if vi > 0 && vi <= positions.len() {
                            let pos = positions[vi - 1];
                            let norm = vn_idx
                                .and_then(|ni| if ni > 0 && ni <= normals.len() { Some(normals[ni - 1]) } else { None })
                                .unwrap_or([0.0, 1.0, 0.0]);
                            face_verts.push((pos, norm));
                        }
                    }
                }

                if face_verts.len() >= 3 {
                    let computed_n = compute_normal([face_verts[0].0, face_verts[1].0, face_verts[2].0]);
                    for i in 1..(face_verts.len() - 1) {
                        let tri = [0, i, i + 1];
                        for &ti in &tri {
                            let (pos, mut norm) = face_verts[ti];
                            if norm == [0.0, 1.0, 0.0] {
                                norm = computed_n;
                            }
                            let cur_idx = verts.len() as u32;
                            verts.push(Vertex {
                                pos,
                                norm,
                                color: [1.0; 4],
                            });
                            idx.push(cur_idx);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if verts.is_empty() {
        None
    } else {
        Some((verts, idx))
    }
}

/// Load an STL file (ASCII or binary) into triangle vertices with per-triangle normals.
pub fn load_stl(path: &str) -> Option<(Vec<Vertex>, Vec<u32>)> {
    let data = std::fs::read(path).ok()?;
    // Binary STL detection: file size >= 84 and the triangle count at offset 80 is plausible.
    if data.len() >= 84 {
        let count = u32::from_le_bytes([data[80], data[81], data[82], data[83]]);
        let expected = 84 + (count as usize) * 50;
        if count < 1_000_000 && expected == data.len() {
            return load_stl_binary(&data[84..], count);
        }
    }
    // Fall back to ASCII.
    let text = String::from_utf8_lossy(&data);
    if text.trim_start().starts_with("solid") || text.contains("facet") {
        return load_stl_ascii(&text);
    }
    None
}

fn load_stl_binary(data: &[u8], count: u32) -> Option<(Vec<Vertex>, Vec<u32>)> {
    let mut verts = Vec::with_capacity(count as usize * 3);
    let mut idx = Vec::with_capacity(count as usize * 3);
    let mut base: u32 = 0;
    for i in 0..count {
        let off = i as usize * 50;
        let f32s = |o: usize| f32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]);
        let nx = f32s(off);
        let ny = f32s(off + 4);
        let nz = f32s(off + 8);
        let ax = f32s(off + 12);
        let ay = f32s(off + 16);
        let az = f32s(off + 20);
        let bx = f32s(off + 24);
        let by = f32s(off + 28);
        let bz = f32s(off + 32);
        let cx = f32s(off + 36);
        let cy = f32s(off + 40);
        let cz = f32s(off + 44);
        let norm = [nx, ny, nz];
        verts.push(Vertex { pos: [ax, ay, az], norm, color: [1.0; 4] });
        verts.push(Vertex { pos: [bx, by, bz], norm, color: [1.0; 4] });
        verts.push(Vertex { pos: [cx, cy, cz], norm, color: [1.0; 4] });
        idx.push(base);
        idx.push(base + 1);
        idx.push(base + 2);
        base += 3;
    }
    Some((verts, idx))
}

fn load_stl_ascii(text: &str) -> Option<(Vec<Vertex>, Vec<u32>)> {
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    let mut base: u32 = 0;
    let mut cur_normal: Option<[f32; 3]> = None;
    let mut cur_pts: Option<[[f32; 3]; 3]> = None;
    let mut npts = 0;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("facet normal") {
            let parts: Vec<&str> = t.split_whitespace().collect();
            if parts.len() >= 5 {
                cur_normal = Some([
                    parts[2].parse().ok()?,
                    parts[3].parse().ok()?,
                    parts[4].parse().ok()?,
                ]);
            }
            cur_pts = None;
            npts = 0;
        } else if t.starts_with("vertex") {
            let parts: Vec<&str> = t.split_whitespace().collect();
            if parts.len() >= 4 {
                let xyz = [
                    parts[1].parse().ok()?,
                    parts[2].parse().ok()?,
                    parts[3].parse().ok()?,
                ];
                if cur_pts.is_none() {
                    cur_pts = Some([[0.0; 3], [0.0; 3], [0.0; 3]]);
                }
                let pts = cur_pts.as_mut().unwrap();
                pts[npts] = xyz;
                npts += 1;
                if npts == 3 {
                    let norm = cur_normal.unwrap_or(compute_normal(*pts));
                    let pts = cur_pts.take().unwrap();
                    for p in pts {
                        verts.push(Vertex { pos: p, norm, color: [1.0; 4] });
                    }
                    idx.push(base);
                    idx.push(base + 1);
                    idx.push(base + 2);
                    base += 3;
                    npts = 0;
                }
            }
        }
    }
    if verts.is_empty() {
        None
    } else {
        Some((verts, idx))
    }
}

fn compute_normal(p: [[f32; 3]; 3]) -> [f32; 3] {
    let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len > 1e-9 {
        [n[0] / len, n[1] / len, n[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

pub fn gen_box(sx: f32, sy: f32, sz: f32) -> (Vec<Vertex>, Vec<u32>) {
    let hx = sx / 2.0;
    let hy = sy / 2.0;
    let hz = sz / 2.0;
    let corners = [
        [-hx, -hy, -hz], // 0
        [hx, -hy, -hz],  // 1
        [hx, hy, -hz],   // 2
        [-hx, hy, -hz],  // 3
        [-hx, -hy, hz],  // 4
        [hx, -hy, hz],   // 5
        [hx, hy, hz],    // 6
        [-hx, hy, hz],   // 7
    ];
    // Each quad specifies [q0, q1, q2, q3] in CCW order around normal:
    let quads: [([usize; 4], [f32; 3]); 6] = [
        ([0, 3, 2, 1], [0.0, 0.0, -1.0]), // -Z face
        ([4, 5, 6, 7], [0.0, 0.0, 1.0]),  // +Z face
        ([0, 4, 7, 3], [-1.0, 0.0, 0.0]), // -X face
        ([1, 2, 6, 5], [1.0, 0.0, 0.0]),  // +X face
        ([3, 7, 6, 2], [0.0, 1.0, 0.0]),  // +Y face (top)
        ([0, 1, 5, 4], [0.0, -1.0, 0.0]), // -Y face (bottom)
    ];
    let mut verts = Vec::with_capacity(24);
    let mut idx = Vec::with_capacity(36);
    for (q, n) in quads {
        let base = verts.len() as u32;
        for &ci in &q {
            verts.push(Vertex {
                pos: corners[ci],
                norm: n,
                color: [1.0; 4],
            });
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (verts, idx)
}

pub fn gen_sphere(r: f32) -> (Vec<Vertex>, Vec<u32>) {
    let mut v = Vec::new();
    let mut i = Vec::new();
    let (lat, lon) = (16, 24);
    for a in 0..=lat {
        let th = std::f32::consts::PI * a as f32 / lat as f32;
        for b in 0..=lon {
            let ph = 2.0 * std::f32::consts::PI * b as f32 / lon as f32;
            let x = r * th.sin() * ph.cos();
            let y = r * th.cos();
            let z = r * th.sin() * ph.sin();
            let len = (x * x + y * y + z * z).sqrt();
            let norm = if len > 1e-6 {
                [x / len, y / len, z / len]
            } else {
                [0.0, 1.0, 0.0]
            };
            v.push(Vertex {
                pos: [x, y, z],
                norm,
                color: [1.0; 4],
            });
        }
    }
    for a in 0..lat {
        for b in 0..lon {
            let x = (a * (lon + 1) + b) as u32;
            let y = x + (lon as u32 + 1);
            // Outward CCW winding:
            i.extend_from_slice(&[x, x + 1, y, x + 1, y + 1, y]);
        }
    }
    (v, i)
}

pub fn gen_cylinder(r: f32, h: f32) -> (Vec<Vertex>, Vec<u32>) {
    let mut v = Vec::new();
    let mut i = Vec::new();
    let segs = 24;
    let hh = h / 2.0;

    // Body side vertices: cross section in XY plane, length along Z axis (URDF standard)
    for k in 0..=segs {
        let a = 2.0 * std::f32::consts::PI * k as f32 / segs as f32;
        let (x, y) = (r * a.cos(), r * a.sin());
        let n = [a.cos(), a.sin(), 0.0];
        v.push(Vertex { pos: [x, y, -hh], norm: n, color: [1.0; 4] });
        v.push(Vertex { pos: [x, y, hh], norm: n, color: [1.0; 4] });
    }
    for k in 0..segs {
        let b = (k * 2) as u32;
        i.extend_from_slice(&[b, b + 1, b + 2, b + 1, b + 3, b + 2]);
    }

    // Top cap (+Z)
    let top_center_idx = v.len() as u32;
    v.push(Vertex { pos: [0.0, 0.0, hh], norm: [0.0, 0.0, 1.0], color: [1.0; 4] });
    let top_rim_base = v.len() as u32;
    for k in 0..=segs {
        let a = 2.0 * std::f32::consts::PI * k as f32 / segs as f32;
        let (x, y) = (r * a.cos(), r * a.sin());
        v.push(Vertex { pos: [x, y, hh], norm: [0.0, 0.0, 1.0], color: [1.0; 4] });
    }
    for k in 0..segs {
        let cur = top_rim_base + k as u32;
        let next = cur + 1;
        i.extend_from_slice(&[top_center_idx, cur, next]);
    }

    // Bottom cap (-Z)
    let bot_center_idx = v.len() as u32;
    v.push(Vertex { pos: [0.0, 0.0, -hh], norm: [0.0, 0.0, -1.0], color: [1.0; 4] });
    let bot_rim_base = v.len() as u32;
    for k in 0..=segs {
        let a = 2.0 * std::f32::consts::PI * k as f32 / segs as f32;
        let (x, y) = (r * a.cos(), r * a.sin());
        v.push(Vertex { pos: [x, y, -hh], norm: [0.0, 0.0, -1.0], color: [1.0; 4] });
    }
    for k in 0..segs {
        let cur = bot_rim_base + k as u32;
        let next = cur + 1;
        i.extend_from_slice(&[bot_center_idx, next, cur]);
    }

    (v, i)
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Uniforms {
    pub view_proj: [[f32; 4]; 4],
    pub light_dir: [f32; 3],
    pub _pad: f32,
}

pub const SHADER: &str = include_str!("shader.wgsl");

pub struct Renderer {
    pub pipeline: wgpu::RenderPipeline,
    /// Depth-writes-disabled pipeline used to draw the axis gizmo on top of
    /// the scene so it is never occluded by geometry.
    pub axes_pipeline: wgpu::RenderPipeline,
    pub uniform_buf: wgpu::Buffer,
    pub uniform_bind: wgpu::BindGroup,
}

pub fn create_renderer(device: &wgpu::Device, format: wgpu::TextureFormat) -> Renderer {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("viewport_shader"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("viewport_uniform_buffer"),
        size: std::mem::size_of::<Uniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("viewport_bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let uniform_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("viewport_bind_group"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform_buf.as_entire_binding(),
        }],
    });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("viewport_pipeline_layout"),
        bind_group_layouts: &[&bgl],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("viewport_render_pipeline"),
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[
                    wgpu::VertexAttribute {
                        offset: 0,
                        shader_location: 0,
                        format: wgpu::VertexFormat::Float32x3,
                    },
                    wgpu::VertexAttribute {
                        offset: 12,
                        shader_location: 1,
                        format: wgpu::VertexFormat::Float32x3,
                    },
                    wgpu::VertexAttribute {
                        offset: 24,
                        shader_location: 2,
                        format: wgpu::VertexFormat::Float32x4,
                    },
                ],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        // Cull mode None ensures imported CAD meshes, single-sided geometry, and inverted STLs are always visible.
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });

    // Axes gizmo pipeline: depth reads but never writes, always on top.
    let axes_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("viewport_axes_pipeline"),
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[
                    wgpu::VertexAttribute {
                        offset: 0,
                        shader_location: 0,
                        format: wgpu::VertexFormat::Float32x3,
                    },
                    wgpu::VertexAttribute {
                        offset: 12,
                        shader_location: 1,
                        format: wgpu::VertexFormat::Float32x3,
                    },
                    wgpu::VertexAttribute {
                        offset: 24,
                        shader_location: 2,
                        format: wgpu::VertexFormat::Float32x4,
                    },
                ],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Always,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });

    Renderer {
        pipeline,
        axes_pipeline,
        uniform_buf,
        uniform_bind,
    }
}

pub fn make_buffer(device: &wgpu::Device, data: &[Vertex]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(data),
        usage: wgpu::BufferUsages::VERTEX,
    })
}

pub fn make_index_buffer(device: &wgpu::Device, data: &[u32]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(data),
        usage: wgpu::BufferUsages::INDEX,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engineer_core::Geom;

    #[test]
    fn test_box_face_winding_outward() {
        let (verts, idx) = gen_mesh(&Geom::Box { size: [1.0, 1.0, 1.0] }, 1.0);
        for chunk in idx.chunks(3) {
            let v0 = glam::Vec3::from(verts[chunk[0] as usize].pos);
            let v1 = glam::Vec3::from(verts[chunk[1] as usize].pos);
            let v2 = glam::Vec3::from(verts[chunk[2] as usize].pos);
            let norm = glam::Vec3::from(verts[chunk[0] as usize].norm);
            let cross = (v1 - v0).cross(v2 - v0);
            assert!(
                cross.dot(norm) > 1e-4,
                "Face triangle winding is inverted relative to normal! dot={}",
                cross.dot(norm)
            );
        }
    }

    #[test]
    fn test_cylinder_has_end_caps() {
        let (verts, idx) = gen_mesh(&Geom::Cylinder { radius: 1.0, length: 2.0 }, 1.0);
        // Top cap triangles must have normals pointing along +Z in Z-up system
        let has_top_cap = idx.chunks(3).any(|c| {
            let n = verts[c[0] as usize].norm;
            (n[2] - 1.0).abs() < 1e-3
        });
        // Bottom cap triangles must have normals pointing along -Z in Z-up system
        let has_bottom_cap = idx.chunks(3).any(|c| {
            let n = verts[c[0] as usize].norm;
            (n[2] + 1.0).abs() < 1e-3
        });
        assert!(has_top_cap, "Cylinder must have top cap triangles (+Z)");
        assert!(has_bottom_cap, "Cylinder must have bottom cap triangles (-Z)");
    }

    #[test]
    fn test_sphere_outward_winding() {
        let (verts, idx) = gen_mesh(&Geom::Sphere { radius: 1.0 }, 1.0);
        let mut non_degenerate = 0;
        for chunk in idx.chunks(3) {
            let v0 = glam::Vec3::from(verts[chunk[0] as usize].pos);
            let v1 = glam::Vec3::from(verts[chunk[1] as usize].pos);
            let v2 = glam::Vec3::from(verts[chunk[2] as usize].pos);
            let cross = (v1 - v0).cross(v2 - v0);
            if cross.length() > 1e-4 {
                let norm = glam::Vec3::from(verts[chunk[0] as usize].norm);
                assert!(
                    cross.dot(norm) > 0.0,
                    "Sphere triangle winding is inverted! dot={}",
                    cross.dot(norm)
                );
                non_degenerate += 1;
            }
        }
        assert!(non_degenerate > 50, "Sphere must have valid non-degenerate triangles");
    }

    #[test]
    fn test_gen_box() {
        let (verts, idx) = gen_mesh(&Geom::Box { size: [1.0, 2.0, 3.0] }, 1.0);
        assert_eq!(verts.len(), 24);
        assert_eq!(idx.len(), 36);
        for v in &verts {
            let len = (v.norm[0] * v.norm[0] + v.norm[1] * v.norm[1] + v.norm[2] * v.norm[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn test_gen_box_scale() {
        let (verts, _) = gen_mesh(&Geom::Box { size: [2.0, 1.0, 1.0] }, 1.0);
        let max_x = verts.iter().map(|v| v.pos[0].abs()).fold(0.0f32, f32::max);
        assert!((max_x - 1.0).abs() < 1e-4);
    }

    #[test]
    fn test_gen_sphere() {
        let (verts, idx) = gen_mesh(&Geom::Sphere { radius: 1.0 }, 1.0);
        assert!(!verts.is_empty());
        assert!(!idx.is_empty());
        for v in &verts {
            let len = (v.pos[0] * v.pos[0] + v.pos[1] * v.pos[1] + v.pos[2] * v.pos[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-2);
        }
    }

    #[test]
    fn test_gen_cylinder() {
        let (verts, idx) = gen_mesh(&Geom::Cylinder { radius: 1.0, length: 2.0 }, 1.0);
        assert!(!verts.is_empty());
        assert!(!idx.is_empty());
        let has_top = verts.iter().any(|v| (v.pos[1] - 1.0).abs() < 1e-4);
        let has_bottom = verts.iter().any(|v| (v.pos[1] + 1.0).abs() < 1e-4);
        assert!(has_top);
        assert!(has_bottom);
    }

    #[test]
    fn test_gen_mesh_nonempty_for_all_types() {
        for geom in [
            Geom::Box { size: [1.0, 1.0, 1.0] },
            Geom::Sphere { radius: 0.5 },
            Geom::Cylinder { radius: 0.5, length: 1.0 },
        ] {
            let (verts, idx) = gen_mesh(&geom, 1.0);
            assert!(!verts.is_empty());
            assert!(!idx.is_empty());
        }
    }

    #[test]
    fn test_load_obj_ascii() {
        let obj = "v 0.0 0.0 0.0\nv 1.0 0.0 0.0\nv 0.0 1.0 0.0\nvn 0.0 0.0 1.0\nf 1//1 2//1 3//1\n";
        let path = "/tmp/engineer_test_tri.obj";
        std::fs::write(path, obj).expect("write obj");
        let (verts, idx) = load_obj(path).expect("load obj should succeed");
        assert_eq!(verts.len(), 3);
        assert_eq!(idx.len(), 3);
        assert_eq!(verts[0].norm, [0.0, 0.0, 1.0]);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn test_load_mesh_scaled() {
        let stl = "solid cube\n  facet normal 0 0 1\n    outer loop\n      vertex 1 2 3\n      vertex 4 5 6\n      vertex 7 8 9\n    endloop\n  endfacet\nendsolid cube\n";
        let path = "/tmp/engineer_test_scale.stl";
        std::fs::write(path, stl).expect("write stl");
        let (verts, idx) = load_mesh_scaled(path, [0.001, 0.001, 0.001], 1.0);
        assert_eq!(verts.len(), 3);
        assert_eq!(idx.len(), 3);
        assert!((verts[0].pos[0] - 0.001).abs() < 1e-6);
        assert!((verts[0].pos[1] - 0.002).abs() < 1e-6);
        assert!((verts[0].pos[2] - 0.003).abs() < 1e-6);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn test_load_stl_ascii() {
        let stl = "solid cube\n  facet normal 0 0 1\n    outer loop\n      vertex 0 0 0\n      vertex 1 0 0\n      vertex 0 1 0\n    endloop\n  endfacet\nendsolid cube\n";
        let path = "/tmp/engineer_test_cube.stl";
        std::fs::write(path, stl).expect("write stl");
        let (verts, idx) = load_stl(path).expect("load stl should succeed");
        assert_eq!(verts.len(), 3);
        assert_eq!(idx.len(), 3);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn test_headless_wgpu_render_robot() {
        use crate::camera::Camera;
        use crate::scene::{build_scene, SceneOptions};
        use engineer_core::parse_urdf;

        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: None,
        }));
        let Ok(adapter) = adapter else {
            eprintln!("Skipping test_headless_wgpu_render_robot: no wgpu adapter available");
            return;
        };

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("test_device"),
                ..Default::default()
            },
        )).expect("device creation");

        let renderer = create_renderer(&device, wgpu::TextureFormat::Rgba8Unorm);
        let width = 256;
        let height = 256;

        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test_color"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test_depth"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let urdf = r#"<?xml version="1.0"?>
<robot name="arm">
  <link name="base">
    <visual>
      <geometry><box size="1.0 0.5 1.0"/></geometry>
      <material name="bright"><color rgba="1.0 0.2 0.2 1.0"/></material>
    </visual>
  </link>
</robot>"#;
        let robot = parse_urdf(urdf).expect("parse robot");
        let mut world = engineer_core::World::new();
        world.add_robot(robot);

        let options = SceneOptions {
            show_grid: false,
            show_axes: false,
            ..Default::default()
        };
        let (vertices, indices) = build_scene(&world, &options);
        assert!(!vertices.is_empty());
        assert!(!indices.is_empty());

        let mut camera = Camera::default();
        camera.target = glam::Vec3::ZERO;
        camera.radius = 2.5;

        let uniforms = Uniforms {
            view_proj: camera.view_proj(1.0).to_cols_array_2d(),
            light_dir: [0.5, 1.0, 0.3],
            _pad: 0.0,
        };
        queue.write_buffer(&renderer.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        let vb = make_buffer(&device, &vertices);
        let ib = make_index_buffer(&device, &indices);

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("test_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            pass.set_pipeline(&renderer.pipeline);
            pass.set_bind_group(0, Some(&renderer.uniform_bind), &[]);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
        }

        // Copy rendered texture to a readable staging buffer
        let unpadded_bytes_per_row = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = (unpadded_bytes_per_row + align - 1) / align * align;
        let buffer_size = (padded_bytes_per_row * height) as u64;

        let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read_buffer"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &read_buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );

        queue.submit([encoder.finish()]);

        // Map buffer and inspect pixels
        let slice = read_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            tx.send(res).unwrap();
        });
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv().unwrap().expect("map read buffer");

        let mapped = slice.get_mapped_range();
        // Check that at least some pixels in the rendered image are red (the robot model is visible!)
        let mut non_black_count = 0;
        let mut red_pixel_count = 0;
        for y in 0..height {
            let row_start = (y * padded_bytes_per_row) as usize;
            for x in 0..width {
                let px = row_start + (x * 4) as usize;
                let r = mapped[px];
                let g = mapped[px + 1];
                let b = mapped[px + 2];
                if r > 0 || g > 0 || b > 0 {
                    non_black_count += 1;
                }
                if r > 100 && g < 50 && b < 50 {
                    red_pixel_count += 1;
                }
            }
        }
        drop(mapped);
        read_buf.unmap();

        assert!(
            non_black_count > 0,
            "Rendered image should not be empty! Found {} non-black pixels",
            non_black_count
        );
        assert!(
            red_pixel_count > 100,
            "Robot model should be clearly visible in viewport! Found {} red pixels",
            red_pixel_count
        );
    }
}
