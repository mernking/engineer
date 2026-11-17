use eframe::egui;
use engineer_core::{fk, parse_urdf_file, Project, ThemeTokens, World, tokens_for, Geom};
use engineer_renderer::{
    build_scene, create_renderer, make_buffer, make_index_buffer, Camera, CameraPreset,
    ProjectionMode, Renderer as SceneRenderer, SceneOptions, Uniforms, Vertex,
};
use engineer_ui::apply_theme;
use glam::{Mat4, Vec3};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;

#[derive(Clone)]
struct SharedState {
    world: World,
    active_robot: usize,
}

impl SharedState {
    fn new() -> Self {
        Self {
            world: World::new(),
            active_robot: 0,
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum LeftTab {
    Files,
    Placeholder,
}

#[derive(PartialEq, Clone, Copy)]
enum RightTab {
    Slides,
    Code,
}

/// A render-to-texture viewport.
struct ViewportResources {
    device: wgpu::Device,
    queue: wgpu::Queue,
    scene: SceneRenderer,
    target: Option<SceneTarget>,
    size: (u32, u32),
    texture_id: Option<egui::TextureId>,
}

struct SceneTarget {
    view: wgpu::TextureView,
    depth: wgpu::TextureView,
}

impl ViewportResources {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            device: device.clone(),
            queue: queue.clone(),
            scene: create_renderer(device, wgpu::TextureFormat::Rgba8Unorm),
            target: None,
            size: (0, 0),
            texture_id: None,
        }
    }

    /// Returns true when the offscreen target was recreated.
    fn ensure_size(&mut self, width: u32, height: u32) -> bool {
        let width = width.max(1);
        let height = height.max(1);
        if self.target.is_some() && self.size == (width, height) {
            return false;
        }

        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let color = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("scene_color"),
            size: extent,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            view_formats: &[],
        });
        let depth = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("scene_depth"),
            size: extent,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            view_formats: &[],
        });

        self.target = Some(SceneTarget {
            view: color.create_view(&wgpu::TextureViewDescriptor::default()),
            depth: depth.create_view(&wgpu::TextureViewDescriptor::default()),
        });
        self.size = (width, height);
        true
    }

    fn render(
        &mut self,
        vertices: &[Vertex],
        indices: &[u32],
        uniforms: &Uniforms,
        clear_color: wgpu::Color,
    ) {
        self.queue
            .write_buffer(&self.scene.uniform_buf, 0, bytemuck::bytes_of(uniforms));

        let vertex_buffer = (!vertices.is_empty()).then(|| make_buffer(&self.device, vertices));
        let index_buffer = (!indices.is_empty()).then(|| make_index_buffer(&self.device, indices));
        let target = self.target.as_ref().expect("target exists");

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            pass.set_pipeline(&self.scene.pipeline);
            pass.set_bind_group(0, Some(&self.scene.uniform_bind), &[]);
            if let (Some(vertex_buffer), Some(index_buffer)) = (&vertex_buffer, &index_buffer) {
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
            }
        }
        self.queue.submit([encoder.finish()]);
    }

    fn register(
        &mut self,
        renderer: &egui::mutex::RwLock<egui_wgpu::Renderer>,
        resized: bool,
    ) -> egui::TextureId {
        if let Some(id) = self.texture_id
            && !resized
        {
            return id;
        }

        let view = self.target.as_ref().expect("target exists").view.clone();
        let mut egui_renderer = renderer.write();
        match self.texture_id {
            Some(id) => {
                egui_renderer.update_egui_texture_from_wgpu_texture(
                    &self.device,
                    &view,
                    wgpu::FilterMode::Linear,
                    id,
                );
                id
            }
            None => {
                let id = egui_renderer.register_native_texture(
                    &self.device,
                    &view,
                    wgpu::FilterMode::Linear,
                );
                self.texture_id = Some(id);
                id
            }
        }
    }
}

struct App {
    shared: Arc<std::sync::Mutex<SharedState>>,
    status: String,
    camera: Camera,
    scene_options: SceneOptions,
    viewport_resources: Option<ViewportResources>,
    project: Project,
    tokens: ThemeTokens,
    mode_input: String,
    accent_input: String,
    selected: Option<String>,
    code: String,
    build_output: String,
    language: String,
    left_tab: LeftTab,
    right_tab: RightTab,
    model_scale_input: String,
}

impl App {
    fn new(_cc: &eframe::CreationContext) -> Self {
        let project = Project::new("untitled");
        let tokens = tokens_for(&project.appearance.mode, &project.appearance.accent);
        let shared = Arc::new(std::sync::Mutex::new(SharedState::new()));
        let shared_srv = shared.clone();

        thread::spawn(move || {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind local server");
            let port = listener.local_addr().expect("local addr").port();
            std::fs::write("/tmp/engineer.port", port.to_string()).ok();
            for stream in listener.incoming() {
                if let Ok(mut stream) = stream {
                    let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
                    let mut line = String::new();
                    while reader.read_line(&mut line).ok().filter(|&n| n > 0).is_some() {
                        let cmd = line.trim().to_string();
                        line.clear();
                        let mut st = shared_srv.lock().expect("shared state lock");
                        let resp = handle_cmd(&mut st, &cmd);
                        drop(st);
                        let _ = stream.write_all((resp + "\n").as_bytes());
                        let _ = stream.flush();
                    }
                }
            }
        });

        let code = r#"#include "engineer.hpp"
#include <iostream>

int main() {
    engineer::connect();
    std::cout << "joints: " << engineer::joint_count() << std::endl;
    for (int i = 0; i < engineer::joint_count(); i++) {
        std::cout << "joint " << i << " = " << engineer::joint_pos(i) << std::endl;
    }
    if (engineer::joint_count() > 0) {
        engineer::set_joint_pos(0, 1.0);
        std::cout << "set joint 0 -> 1.0" << std::endl;
    }
    return 0;
}
"#
        .to_string();

        Self {
            shared,
            status: "Ready. Use File -> Open URDF to load a robot model.".into(),
            camera: Camera::default(),
            scene_options: SceneOptions::default(),
            viewport_resources: None,
            project,
            tokens,
            mode_input: "dark".into(),
            accent_input: "#3B82F6".into(),
            selected: None,
            code,
            build_output: String::new(),
            language: "cpp".into(),
            left_tab: LeftTab::Files,
            right_tab: RightTab::Code,
            model_scale_input: format!("{}", SceneOptions::default().model_scale),
        }
    }

    fn open_urdf_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("URDF", &["urdf", "xacro"])
            .pick_file()
        {
            match parse_urdf_file(path.to_str().unwrap_or("")) {
                Ok(mut robot) => {
                    robot.rebuild_indices();
                    let name = robot.name.clone();
                    let link_count = robot.links.len();
                    let joint_count = robot.joints.len();

                    let mut missing_meshes = Vec::new();
                    for link in &robot.links {
                        for vis in &link.visuals {
                            if let engineer_core::Geom::Mesh { filename, .. } = &vis.geom {
                                if !std::path::Path::new(filename).exists() {
                                    missing_meshes.push(filename.clone());
                                }
                            }
                        }
                    }

                    let mut st = self.shared.lock().expect("shared state lock");
                    st.world.robots.clear();
                    st.world.objects.clear();
                    st.world.add_robot(robot);
                    st.active_robot = 0;
                    drop(st);

                    let (target, radius) =
                        Camera::frame_fit(&self.shared.lock().expect("lock").world, self.scene_options.model_scale);
                    self.camera.target = target;
                    self.camera.radius = radius;
                    self.camera.ortho_height = radius;

                    if missing_meshes.is_empty() {
                        self.status = format!(
                            "Loaded {} ({} links, {} joints) from {}",
                            name,
                            link_count,
                            joint_count,
                            path.display()
                        );
                    } else {
                        self.status = format!(
                            "Loaded {} ({} links, {} joints) - Warning: {} mesh(es) not found",
                            name,
                            link_count,
                            joint_count,
                            missing_meshes.len()
                        );
                    }
                }
                Err(error) => {
                    self.status = format!("Parse error loading {}: {}", path.display(), error);
                }
            }
        } else {
            self.status = "No file selected".into();
        }
    }

    /// Compile the editor source with the selected language/SDK.
    fn build_program(&mut self) {
        let (source, compiler, std_flag, include) = if self.language == "c" {
            ("/tmp/eng_main.c", "clang", "-std=c11", "sdk/c")
        } else {
            ("/tmp/eng_main.cpp", "clang++", "-std=c++17", "sdk/cpp")
        };
        let _ = std::fs::write(source, &self.code);
        let output = std::process::Command::new(compiler)
            .args([std_flag, "-I", include, source, "-o", "/tmp/eng_prog"])
            .current_dir(
                std::env::current_dir()
                    .unwrap_or(std::path::PathBuf::from(".")),
            )
            .output();
        match output {
            Ok(output) => {
                self.build_output =
                    String::from_utf8_lossy(&output.stdout).to_string();
                self.build_output += &String::from_utf8_lossy(&output.stderr);
                if output.status.success() {
                    self.build_output += "\nBuild OK";
                } else {
                    self.build_output += "\nBuild FAILED";
                }
            }
            Err(error) => {
                self.build_output = format!("Failed to run {}: {}", compiler, error);
            }
        }
    }

    /// Run the compiled program, passing the Engineer TCP port.
    fn run_program(&mut self) {
        let port = std::fs::read_to_string("/tmp/engineer.port").unwrap_or_default();
        let mut command = std::process::Command::new("/tmp/eng_prog");
        command.env("ENGINEER_PORT", port.trim());
        match command.output() {
            Ok(output) => {
                self.build_output =
                    String::from_utf8_lossy(&output.stdout).to_string();
                self.build_output += &String::from_utf8_lossy(&output.stderr);
            }
            Err(error) => {
                self.build_output = format!("Run failed: {}", error);
            }
        }
    }
}

fn handle_cmd(st: &mut SharedState, cmd: &str) -> String {
    let parts: Vec<&str> = cmd.split_whitespace().collect();
    if parts.is_empty() {
        return "ERR".into();
    }
    match parts[0] {
        "JOINTS" => {
            if st.world.robots.is_empty() {
                "0".into()
            } else {
                st.world.robots[st.active_robot].joints.len().to_string()
            }
        }
        "GETPOS" => {
            if st.world.robots.is_empty() {
                return "0".into();
            }
            let i: usize = parts.get(1).and_then(|x| x.parse().ok()).unwrap_or(0);
            let r = &st.world.robots[st.active_robot];
            if i < r.joint_values.len() {
                r.joint_values[i].to_string()
            } else {
                "0".into()
            }
        }
        "SETPOS" => {
            if st.world.robots.is_empty() {
                return "ERR".into();
            }
            let i: usize = parts.get(1).and_then(|x| x.parse().ok()).unwrap_or(0);
            let v: f32 = parts.get(2).and_then(|x| x.parse().ok()).unwrap_or(0.0);
            let r = &mut st.world.robots[st.active_robot];
            if i < r.joint_values.len() {
                r.joint_values[i] = v;
            }
            "OK".into()
        }
        "TIME" => st.world.time.to_string(),
        _ => "ERR".into(),
    }
}

/// Ray / axis-aligned box intersection (slab method). Returns distance to hit, or None.
fn ray_aabb(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut t_min: f32 = 0.0;
    let mut t_max: f32 = f32::INFINITY;
    for axis in 0..3 {
        let d = dir[axis];
        let o = origin[axis];
        let lo = min[axis];
        let hi = max[axis];
        if d.abs() < 1e-9 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (lo - o) * inv;
            let mut t2 = (hi - o) * inv;
            if inv < 0.0 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_min > t_max {
                return None;
            }
        }
    }
    Some(t_min.max(0.0))
}

/// Local axis-aligned bounding box of a piece of geometry, centered at its origin.
fn geom_aabb(geom: &Geom) -> (Vec3, Vec3) {
    match geom {
        Geom::Box { size } => {
            let h = Vec3::from(*size) * 0.5;
            (Vec3::ZERO - h, Vec3::ZERO + h)
        }
        Geom::Sphere { radius } => {
            let r = Vec3::splat(*radius);
            (Vec3::ZERO - r, Vec3::ZERO + r)
        }
        Geom::Cylinder { radius, length } => {
            let h = Vec3::new(*radius, *radius, *length * 0.5);
            (Vec3::ZERO - h, Vec3::ZERO + h)
        }
        Geom::Mesh { scale, .. } => {
            let h = Vec3::from(*scale).abs() * 0.5;
            (Vec3::ZERO - h, Vec3::ZERO + h)
        }
    }
}

/// Transform a local AABB by a matrix, returning the world-space AABB.
fn world_aabb(tf: Mat4, local_min: Vec3, local_max: Vec3) -> (Vec3, Vec3) {
    let corners = [
        [local_min.x, local_min.y, local_min.z],
        [local_max.x, local_min.y, local_min.z],
        [local_min.x, local_max.y, local_min.z],
        [local_max.x, local_max.y, local_min.z],
        [local_min.x, local_min.y, local_max.z],
        [local_max.x, local_min.y, local_max.z],
        [local_min.x, local_max.y, local_max.z],
        [local_max.x, local_max.y, local_max.z],
    ];
    let mut wmin = Vec3::splat(f32::INFINITY);
    let mut wmax = Vec3::splat(f32::NEG_INFINITY);
    for c in corners {
        let p = tf.transform_point3(Vec3::from(c));
        wmin = wmin.min(p);
        wmax = wmax.max(p);
    }
    (wmin, wmax)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        apply_theme(ctx, &self.tokens);

        // Top panel: menu bar + status (fixed, not resizable)
        egui::TopBottomPanel::top("toolbar")
            .resizable(false)
            .show(ctx, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button("File", |ui| {
                        if ui.button("Open URDF...").clicked() {
                            ui.close();
                            self.open_urdf_dialog();
                        }
                        if ui.button("Open Project...").clicked() {
                            ui.close();
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Project", &["eng", "json"])
                                .pick_file()
                            {
                                match Project::load(path.to_str().unwrap_or("")) {
                                    Ok(project) => {
                                        self.mode_input =
                                            project.appearance.mode.clone();
                                        self.accent_input =
                                            project.appearance.accent.clone();
                                        self.tokens = tokens_for(
                                            &project.appearance.mode,
                                            &project.appearance.accent,
                                        );
                                        self.project = project;
                                        self.status =
                                            format!("Loaded project from {}", path.display());
                                    }
                                    Err(error) => {
                                        self.status =
                                            format!("Failed to load {}: {}", path.display(), error);
                                    }
                                }
                            }
                        }
                        if ui.button("Save Project As...").clicked() {
                            ui.close();
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Project", &["eng", "json"])
                                .save_file()
                            {
                                match self.project.save(path.to_str().unwrap_or("")) {
                                    Ok(_) => {
                                        self.status = format!("Saved to {}", path.display());
                                    }
                                    Err(error) => {
                                        self.status = format!("Save failed: {}", error);
                                    }
                                }
                            }
                        }
                        if ui.button("New Project").clicked() {
                            ui.close();
                            self.project = Project::new("untitled");
                            self.shared = Arc::new(std::sync::Mutex::new(SharedState::new()));
                            self.camera = Camera::default();
                            self.selected = None;
                            self.status = "New project".into();
                        }
                        ui.separator();
                        if ui.button("Quit").clicked() {
                            std::process::exit(0);
                        }
                    });

                    ui.menu_button("Edit", |ui| {
                        if ui.button("Appearance...").clicked() {
                            ui.close();
                        }
                        if ui.button("UI Settings...").clicked() {
                            ui.close();
                        }
                    });

                    ui.menu_button("View", |ui| {
                        ui.label("Camera Presets:");
                        if ui.button("Isometric View").clicked() {
                            ui.close();
                            self.camera.set_preset(CameraPreset::Isometric);
                        }
                        if ui.button("Top View").clicked() {
                            ui.close();
                            self.camera.set_preset(CameraPreset::Top);
                        }
                        if ui.button("Front View").clicked() {
                            ui.close();
                            self.camera.set_preset(CameraPreset::Front);
                        }
                        if ui.button("Right View").clicked() {
                            ui.close();
                            self.camera.set_preset(CameraPreset::Right);
                        }
                        if ui.button("Reset / Frame Fit").clicked() {
                            ui.close();
                            let (target, radius) =
                                Camera::frame_fit(&self.shared.lock().expect("lock").world, self.scene_options.model_scale);
                            self.camera.target = target;
                            self.camera.radius = radius;
                            self.camera.ortho_height = radius;
                        }
                        ui.separator();
                        ui.label("Projection:");
                        let is_ortho =
                            self.camera.projection == ProjectionMode::Orthographic;
                        if ui.selectable_label(!is_ortho, "Perspective").clicked() {
                            self.camera.projection = ProjectionMode::Perspective;
                            ui.close();
                        }
                        if ui.selectable_label(is_ortho, "Orthographic").clicked() {
                            self.camera.projection = ProjectionMode::Orthographic;
                            ui.close();
                        }
                        ui.separator();
                        ui.checkbox(&mut self.scene_options.show_grid, "Floor Grid");
                        ui.checkbox(&mut self.scene_options.show_axes, "Coordinate Axes");
                    });
                });
                ui.separator();
                ui.label(&self.status);
            });

        // Left panel: scene explorer (docked)
        egui::SidePanel::left("scene_explorer")
            .resizable(true)
            .default_width(260.0)
            .min_width(160.0)
            .show(ctx, |ui| {
                ui.heading("Scene Explorer");
                let (robots, objects) = {
                    let st = self.shared.lock().expect("shared state lock");
                    let robots: Vec<(String, Vec<String>, Vec<String>)> = st
                        .world
                        .robots
                        .iter()
                        .map(|robot| {
                            (
                                robot.name.clone(),
                                robot
                                    .links
                                    .iter()
                                    .map(|link| link.name.clone())
                                    .collect(),
                                robot
                                    .joints
                                    .iter()
                                    .map(|joint| {
                                        format!("{} ({})", joint.name, joint.joint_type)
                                    })
                                    .collect(),
                            )
                        })
                        .collect();
                    let objects: Vec<(String, String)> = st
                        .world
                        .objects
                        .iter()
                        .map(|object| (object.kind.clone(), object.id.clone()))
                        .collect();
                    (robots, objects)
                };

                if robots.is_empty() && objects.is_empty() {
                    ui.label("No objects in world.");
                    ui.label("Use File -> Open URDF to load a robot model.");
                }

                for (name, links, joints) in robots {
                    ui.collapsing(format!("Robot: {}", name), |ui| {
                        for link in links {
                            if ui
                                .selectable_label(
                                    self.selected.as_deref() == Some(link.as_str()),
                                    link.as_str(),
                                )
                                .clicked()
                            {
                                self.selected = Some(link.clone());
                            }
                        }
                        for joint in joints {
                            if ui
                                .selectable_label(
                                    self.selected.as_deref() == Some(joint.as_str()),
                                    joint.as_str(),
                                )
                                .clicked()
                            {
                                self.selected = Some(joint.clone());
                            }
                        }
                    });
                }
                for (kind, id) in objects {
                    if ui
                        .selectable_label(
                            self.selected.as_deref() == Some(id.as_str()),
                            format!("{}: {}", kind, id),
                        )
                        .clicked()
                    {
                        self.selected = Some(id.clone());
                    }
                }
            });

        // Right panel: joint sliders + code editor (docked)
        egui::SidePanel::right("right_panel")
            .resizable(true)
            .default_width(340.0)
            .min_width(200.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.selectable_label(self.right_tab == RightTab::Slides, "Joints").clicked()
                    {
                        self.right_tab = RightTab::Slides;
                    }
                    if ui.selectable_label(self.right_tab == RightTab::Code, "Code").clicked() {
                        self.right_tab = RightTab::Code;
                    }
                });
                ui.separator();
                match self.right_tab {
                    RightTab::Slides => {
                        ui.heading("Joint Controls");
                        let mut st = self.shared.lock().expect("shared state lock");
                        if st.world.robots.is_empty() {
                            ui.label("No robot loaded.");
                            drop(st);
                        } else {
                            let active = st.active_robot;
                            let robot = &mut st.world.robots[active];
                            for index in 0..robot.joints.len() {
                                ui.label(robot.joints[index].name.clone());
                                let joint = robot.joints[index].clone();
                                let mut value = robot.joint_values[index];
                                if ui
                                    .add(egui::Slider::new(&mut value, joint.lower..=joint.upper))
                                    .changed()
                                {
                                    robot.joint_values[index] = value;
                                }
                            }
                        }
                    }
                    RightTab::Code => {
                        ui.heading("Code Editor");
                        ui.horizontal(|ui| {
                            if ui.button("Build").clicked() {
                                self.build_program();
                            }
                            if ui.button("▶ Run").clicked() {
                                self.run_program();
                            }
                            ui.separator();
                            ui.label("Lang:");
                            ui.selectable_value(&mut self.language, "cpp".into(), "C++");
                            ui.selectable_value(&mut self.language, "c".into(), "C");
                        });
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut self.code)
                                        .code_editor()
                                        .desired_rows(24)
                                        .desired_width(f32::INFINITY),
                                );
                            });
                    }
                }
            });

        // Bottom panel: build / log output. Always visible and resizable; the
        // log area fills the panel height so resizing never leaves dead space.
        egui::TopBottomPanel::bottom("build_log")
            .resizable(true)
            .min_height(120.0)
            .default_height(220.0)
            .show(ctx, |ui| {
                ui.heading("Build / Log");
                ui.separator();
                ui.label("Model scale:");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.model_scale_input)
                            .desired_width(50.0),
                    )
                    .lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                {
                    if let Ok(s) = self.model_scale_input.parse::<f32>() {
                        self.scene_options.model_scale = s.max(1e-4);
                    }
                }
                if ui.button("Apply").clicked() {
                    if let Ok(s) = self.model_scale_input.parse::<f32>() {
                        self.scene_options.model_scale = s.max(1e-4);
                    }
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.build_output)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .interactive(false),
                        );
                    });
            });

        // Central panel: 3D viewport (MUST be last in dock order)
        egui::CentralPanel::default().show(ctx, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
            let ppp = ctx.pixels_per_point();
            let width = (rect.width().max(10.0) * ppp) as u32;
            let height = (rect.height().max(10.0) * ppp) as u32;

            let render_state = frame.wgpu_render_state().cloned();
            let Some(render_state) = render_state else {
                ui.label("Initializing 3D renderer...");
                return;
            };

            // Viewport navigation controls
            let is_shift_down = ui.input(|i| i.modifiers.shift);
            let is_right_drag = response.dragged_by(egui::PointerButton::Secondary);
            let is_middle_drag = response.dragged_by(egui::PointerButton::Middle);
            let is_left_drag = response.dragged_by(egui::PointerButton::Primary);

            // Pan with Middle, Right, or Shift + Left drag
            if is_middle_drag || is_right_drag || (is_left_drag && is_shift_down) {
                let delta = response.drag_delta();
                self.camera.pan(delta.x, delta.y);
            } else if is_left_drag {
                // Orbit with Left drag
                let delta = response.drag_delta();
                self.camera.orbit(-delta.x * 0.008, delta.y * 0.008);
            }

            // Zoom with mouse scroll
            if response.hovered() {
                let scroll = ui.input(|i| {
                    if i.smooth_scroll_delta.y.abs() > 0.0 {
                        i.smooth_scroll_delta.y * 0.005
                    } else if i.raw_scroll_delta.y.abs() > 0.0 {
                        i.raw_scroll_delta.y * 0.02
                    } else {
                        0.0
                    }
                });
                if scroll.abs() > 0.0 {
                    let factor = (1.0 - scroll).clamp(0.1, 5.0);
                    self.camera.zoom(factor);
                }
            }

            // Double click to Frame Fit
            if response.double_clicked() {
                let (target, radius) =
                    Camera::frame_fit(&self.shared.lock().expect("lock").world, self.scene_options.model_scale);
                self.camera.target = target;
                self.camera.radius = radius;
                self.camera.ortho_height = radius;
            }

            // Single left-click to select an object in the 3D viewport
            if response.clicked() {
                if let Some(pointer_pos) = response.interact_pointer_pos() {
                    let pick_aspect = width as f32 / height.max(1) as f32;
                    let nx = (pointer_pos.x - rect.min.x) / rect.width().max(1.0) * 2.0 - 1.0;
                    let ny = 1.0 - (pointer_pos.y - rect.min.y) / rect.height().max(1.0) * 2.0;
                    let (ray_origin, ray_dir) =
                        self.camera.screen_to_ray(nx, ny, pick_aspect);
                    let st = self.shared.lock().expect("shared state lock");
                    let mut best_t = f32::INFINITY;
                    let mut best_name: Option<String> = None;
                    let scale = self.scene_options.model_scale.max(1e-4);
                    let scale_mat = Mat4::from_scale(Vec3::splat(scale));
                    for robot in &st.world.robots {
                        let transforms = fk(robot);
                        for link in &robot.links {
                            let base_tf = transforms
                                .get(&link.name)
                                .copied()
                                .unwrap_or(Mat4::IDENTITY);
                            for visual in &link.visuals {
                                let origin = Mat4::from_rotation_translation(
                                    visual.origin_r_quat(),
                                    visual.origin_t_vec(),
                                );
                                let full_tf = scale_mat * (base_tf * origin);
                                let (lmin, lmax) = geom_aabb(&visual.geom);
                                let (wmin, wmax) = world_aabb(full_tf, lmin, lmax);
                                if let Some(t) = ray_aabb(ray_origin, ray_dir, wmin, wmax) {
                                    if t < best_t {
                                        best_t = t;
                                        best_name = Some(link.name.clone());
                                    }
                                }
                            }
                        }
                    }
                    for object in &st.world.objects {
                        let h = Vec3::splat(0.15 * scale);
                        let p = Vec3::from(object.position) * scale;
                        let full_tf = Mat4::from_translation(p);
                        let (wmin, wmax) = world_aabb(full_tf, -h, h);
                        if let Some(t) = ray_aabb(ray_origin, ray_dir, wmin, wmax) {
                            if t < best_t {
                                best_t = t;
                                best_name = Some(object.id.clone());
                            }
                        }
                    }
                    drop(st);
                    if let Some(name) = best_name {
                        self.selected = Some(name);
                    }
                }
            }

            // Sync options with theme and selection
            self.scene_options.accent_color = self.tokens.accent;
            self.scene_options.selected_link = self.selected.clone();

            let (vertices, indices) = build_scene(
                &self.shared.lock().expect("shared state lock").world,
                &self.scene_options,
            );

            if self.viewport_resources.is_none() {
                self.viewport_resources = Some(ViewportResources::new(
                    &render_state.device,
                    &render_state.queue,
                ));
            }
            let resources = self
                .viewport_resources
                .as_mut()
                .expect("viewport resources");
            let resized = resources.ensure_size(width, height);
            let aspect = width as f32 / height.max(1) as f32;
            let uniforms = Uniforms {
                view_proj: self.camera.view_proj(aspect).to_cols_array_2d(),
                light_dir: [0.5, 1.0, 0.3],
                _pad: 0.0,
            };

            let bg = self.tokens.bg_primary;
            let clear_color = wgpu::Color {
                r: (bg[0] as f64 * 0.85).clamp(0.0, 1.0),
                g: (bg[1] as f64 * 0.85).clamp(0.0, 1.0),
                b: (bg[2] as f64 * 0.88).clamp(0.0, 1.0),
                a: 1.0,
            };

            resources.render(&vertices, &indices, &uniforms, clear_color);
            let texture_id =
                resources.register(&render_state.renderer, resized);

            ui.painter().image(
                texture_id,
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );

            // In-viewport pill toolbar (SolidCraft style)
            let toolbar_rect = egui::Rect::from_min_size(
                rect.min + egui::vec2(10.0, 10.0),
                egui::vec2(360.0, 34.0),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(toolbar_rect), |ui| {
                egui::Frame::popup(ui.style())
                    .corner_radius(egui::CornerRadius::same(255))
                    .fill(egui::Color32::from_black_alpha(120))
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        egui::Color32::from_white_alpha(60),
                    ))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.small_button("Iso").on_hover_text("Isometric View").clicked() {
                                self.camera.set_preset(CameraPreset::Isometric);
                            }
                            if ui.small_button("Top").on_hover_text("Top View").clicked() {
                                self.camera.set_preset(CameraPreset::Top);
                            }
                            if ui.small_button("Front").on_hover_text("Front View").clicked() {
                                self.camera.set_preset(CameraPreset::Front);
                            }
                            if ui.small_button("Right").on_hover_text("Right View").clicked() {
                                self.camera.set_preset(CameraPreset::Right);
                            }
                            if ui.small_button("Fit").on_hover_text("Frame Fit (Double-click)").clicked()
                            {
                                let (target, radius) = Camera::frame_fit(
                                    &self.shared.lock().expect("lock").world,
                                    self.scene_options.model_scale,
                                );
                                self.camera.target = target;
                                self.camera.radius = radius;
                                self.camera.ortho_height = radius;
                            }
                            ui.separator();
                            let is_ortho =
                                self.camera.projection == ProjectionMode::Orthographic;
                            if ui.selectable_label(!is_ortho, "Persp").clicked() {
                                self.camera.projection = ProjectionMode::Perspective;
                            }
                            if ui.selectable_label(is_ortho, "Ortho").clicked() {
                                self.camera.projection = ProjectionMode::Orthographic;
                            }
                            ui.separator();
                            ui.checkbox(&mut self.scene_options.show_grid, "Grid");
                            ui.checkbox(&mut self.scene_options.show_axes, "Axes");
                        });
                    });
            });
        });

        ctx.request_repaint();
    }
}

fn main() -> eframe::Result<()> {
    env_logger::init();
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native("Engineer", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engineer_core::parse_urdf;

    const TEST_URDF: &str = r#"<?xml version="1.0"?>
<robot name="sample_arm">
  <link name="base_link">
    <visual>
      <origin xyz="0 0 0.1" rpy="0 0 0"/>
      <geometry><cylinder radius="0.2" length="0.2"/></geometry>
    </visual>
  </link>
  <link name="shoulder_link">
    <visual>
      <origin xyz="0 0 0.2" rpy="0 0 0"/>
      <geometry><box size="0.15 0.15 0.4"/></geometry>
    </visual>
  </link>
  <link name="elbow_link">
    <visual>
      <origin xyz="0 0 0.2" rpy="0 0 0"/>
      <geometry><cylinder radius="0.06" length="0.4"/></geometry>
    </visual>
  </link>
  <link name="wrist_link">
    <visual>
      <origin xyz="0 0 0.1" rpy="0 0 0"/>
      <geometry><sphere radius="0.08"/></geometry>
    </visual>
  </link>
  <joint name="joint_base_shoulder" type="revolute">
    <parent link="base_link"/><child link="shoulder_link"/>
    <origin xyz="0 0 0.2" rpy="0 0 0"/><axis xyz="0 0 1"/>
    <limit lower="-3.14159" upper="3.14159"/>
  </joint>
  <joint name="joint_shoulder_elbow" type="revolute">
    <parent link="shoulder_link"/><child link="elbow_link"/>
    <origin xyz="0 0 0.4" rpy="0 0 0"/><axis xyz="0 1 0"/>
    <limit lower="-2.0944" upper="2.0944"/>
  </joint>
  <joint name="joint_elbow_wrist" type="revolute">
    <parent link="elbow_link"/><child link="wrist_link"/>
    <origin xyz="0 0 0.4" rpy="0 0 0"/><axis xyz="1 0 0"/>
    <limit lower="-1.5708" upper="1.5708"/>
  </joint>
</robot>"#;

    #[test]
    fn test_clean_project_state() {
        let st = SharedState::new();
        assert!(st.world.robots.is_empty(), "Initial state must have no robots");
        assert!(st.world.objects.is_empty(), "Initial state must have no objects");
        assert_eq!(st.world.time, 0.0);
    }

    #[test]
    fn test_sample_robot_urdf_parses() {
        let robot = parse_urdf(TEST_URDF).expect("sample robot must parse cleanly");
        assert_eq!(robot.name, "sample_arm");
        assert_eq!(robot.links.len(), 4);
        assert_eq!(robot.joints.len(), 3);
        assert_eq!(robot.link_index.len(), 4);
        assert_eq!(robot.joint_index.len(), 3);
        assert_eq!(robot.joint_values.len(), 3);
    }

    #[test]
    fn test_handle_cmd_joints_and_positions() {
        let mut st = SharedState::new();
        let mut robot = parse_urdf(TEST_URDF).unwrap();
        robot.rebuild_indices();
        st.world.add_robot(robot);

        assert_eq!(handle_cmd(&mut st, "JOINTS"), "3");
        assert_eq!(handle_cmd(&mut st, "GETPOS 0"), "0");
        assert_eq!(handle_cmd(&mut st, "SETPOS 0 1.25"), "OK");
        assert_eq!(handle_cmd(&mut st, "GETPOS 0"), "1.25");
    }

    #[test]
    fn test_shared_state_empty_fallback() {
        let mut st = SharedState::new();
        assert_eq!(handle_cmd(&mut st, "JOINTS"), "0");
        assert_eq!(handle_cmd(&mut st, "GETPOS 0"), "0");
        assert_eq!(handle_cmd(&mut st, "SETPOS 0 1.0"), "ERR");
    }
}
