//! rig2d — a native Spine-compatible 2D rig editor.
//!
//! State, evaluation, undo and file IO live here; drawing is in `view`, panels in
//! `panels`. The core crate does all the maths, so this layer only holds state and
//! translates UI events into core calls.
use std::collections::HashMap;
use std::path::PathBuf;

use egui::{Color32, TextureHandle};
use rig2d_core::curve::{ConstraintKey, EventKey};
use rig2d_core::io::{self, AtlasWriteOptions, PackInput, PackOptions};
use rig2d_core::keys::{self};
use rig2d_core::model::{AttachmentData, Project, SPINE_VERSION};
use rig2d_core::ops::{self, AutoBindOptions, Brush, BrushMode, CurveMode};
use rig2d_core::runtime::{AttachmentGeometry, ConstraintKind, Mat, Skeleton};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WeightOp {
    Normalize,
    Limit,
    Smooth,
    Clear,
}

impl WeightOp {
    pub fn label(self) -> &'static str {
        match self {
            WeightOp::Normalize => "normalized weights",
            WeightOp::Limit => "limited weights to 4",
            WeightOp::Smooth => "smoothed weights",
            WeightOp::Clear => "removed weights",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Selection {
    Bone(String),
    Slot(String),
    Attachment(String, String),
    Constraint(ConstraintKind, String),
    Physics(String),
    Animation(String),
}

impl Selection {
    pub fn label(&self) -> String {
        match self {
            Selection::Bone(n) => format!("bone {n}"),
            Selection::Slot(n) => format!("slot {n}"),
            Selection::Attachment(s, a) => format!("attachment {s}/{a}"),
            Selection::Constraint(_, n) => format!("constraint {n}"),
            Selection::Physics(n) => format!("physics {n}"),
            Selection::Animation(n) => format!("animation {n}"),
        }
    }
}

/// The tool in the viewport, mirroring Spine's tool set and its hotkeys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Move,
    Rotate,
    Scale,
    Shear,
    Pose,
    Create,
    Mesh,
    Weights,
}

impl Tool {
    pub const ALL: [Tool; 9] = [
        Tool::Select,
        Tool::Move,
        Tool::Rotate,
        Tool::Scale,
        Tool::Shear,
        Tool::Pose,
        Tool::Create,
        Tool::Mesh,
        Tool::Weights,
    ];

    /// Label shown on the toolbar and in tooltips.
    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Move => "Translate",
            Tool::Rotate => "Rotate",
            Tool::Scale => "Scale",
            Tool::Shear => "Shear",
            Tool::Pose => "Pose",
            Tool::Create => "Create",
            Tool::Mesh => "Mesh",
            Tool::Weights => "Weights",
        }
    }

    /// The hotkey that selects the tool, as printed in Spine's cheat sheet.
    pub fn hotkey(self) -> &'static str {
        match self {
            Tool::Select => "1",
            Tool::Move => "V",
            Tool::Rotate => "C",
            Tool::Scale => "X",
            Tool::Shear => "Z",
            Tool::Pose => "B",
            Tool::Create => "N",
            Tool::Mesh => "M",
            Tool::Weights => "G",
        }
    }

    /// Short hint shown in the viewport header.
    pub fn hint(self) -> &'static str {
        match self {
            Tool::Select => "click to select, drag empty space to deselect",
            Tool::Move => "drag a bone or attachment to translate it",
            Tool::Rotate => "drag to rotate around the bone origin",
            Tool::Scale => "drag to scale along the bone axis",
            Tool::Shear => "drag to shear along the bone axis",
            Tool::Pose => "drag to pose with a two-bone IK chain",
            Tool::Create => "click to make a bone, drag to set its length",
            Tool::Mesh => "drag vertices; Q adds, W deletes",
            Tool::Weights => "paint bone weights on the mesh",
        }
    }
}

/// State of the key button next to a transform field: green when nothing is keyed
/// at the current frame, orange while the value is unkeyed and changed, red when
/// the channel has a key here (Spine's `r_keys_toolbar.png` legend).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyState {
    Clean,
    Changed,
    Keyed,
}

impl KeyState {
    pub fn color(self) -> egui::Color32 {
        match self {
            KeyState::Clean => egui::Color32::from_rgb(110, 190, 120),
            KeyState::Changed => egui::Color32::from_rgb(226, 150, 74),
            KeyState::Keyed => egui::Color32::from_rgb(214, 84, 74),
        }
    }
}

/// Transform axis space, `Local` / `Parent` / `World` in Spine's tool options.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AxisMode {
    Local,
    Parent,
    World,
}

impl AxisMode {
    pub fn label(self) -> &'static str {
        match self {
            AxisMode::Local => "Local",
            AxisMode::Parent => "Parent",
            AxisMode::World => "World",
        }
    }
}

/// The tabs of the right-hand column, i.e. Spine's dockable views.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewPane {
    Tree,
    Weights,
    MeshTools,
    Skins,
    SlotColor,
    Outline,
    Metrics,
    Ghosting,
    Animations,
    Preview,
    Playback,
    Audio,
}

impl ViewPane {
    pub const SETUP: [ViewPane; 5] = [ViewPane::Tree, ViewPane::Weights, ViewPane::MeshTools, ViewPane::Skins, ViewPane::Metrics];
    pub const ANIMATE: [ViewPane; 10] = [
        ViewPane::Tree,
        ViewPane::Weights,
        ViewPane::SlotColor,
        ViewPane::Animations,
        ViewPane::Preview,
        ViewPane::Playback,
        ViewPane::Audio,
        ViewPane::Ghosting,
        ViewPane::Outline,
        ViewPane::Metrics,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ViewPane::Tree => "Tree",
            ViewPane::Weights => "Weights",
            ViewPane::MeshTools => "Mesh Tools",
            ViewPane::Skins => "Skins",
            ViewPane::SlotColor => "Slot Color",
            ViewPane::Outline => "Outline",
            ViewPane::Metrics => "Metrics",
            ViewPane::Ghosting => "Ghosting",
            ViewPane::Animations => "Animations",
            ViewPane::Preview => "Preview",
            ViewPane::Playback => "Playback",
            ViewPane::Audio => "Audio",
        }
    }

    pub fn hotkey(self) -> &'static str {
        match self {
            ViewPane::Tree => "alt+T",
            ViewPane::Weights => "alt+W",
            ViewPane::MeshTools => "alt+E",
            ViewPane::Skins => "alt+K",
            ViewPane::SlotColor => "alt+C",
            ViewPane::Outline => "alt+O",
            ViewPane::Metrics => "alt+M",
            ViewPane::Ghosting => "alt+H",
            ViewPane::Animations => "alt+A",
            ViewPane::Preview => "alt+R",
            ViewPane::Playback => "alt+P",
            ViewPane::Audio => "alt+U",
        }
    }
}

/// Ghosting options, the values Spine's Ghosting view exposes.
#[derive(Clone, Debug, PartialEq)]
pub struct GhostSettings {
    pub before: i32,
    pub after: i32,
    pub step: i32,
    pub frames: bool,
    pub keyframes: bool,
    pub motion_vectors: bool,
    pub threshold: f64,
    pub anchor: bool,
    pub on_top: bool,
    pub loop_ghosts: bool,
    pub selection_only: bool,
    pub tint_before: [f32; 4],
    pub tint_after: [f32; 4],
}

impl Default for GhostSettings {
    fn default() -> Self {
        Self {
            before: 6,
            after: 6,
            step: 1,
            frames: true,
            keyframes: false,
            motion_vectors: false,
            threshold: 0.2,
            anchor: true,
            on_top: false,
            loop_ghosts: true,
            selection_only: false,
            tint_before: [0.40, 0.85, 1.00, 0.55],
            tint_after: [1.00, 0.45, 0.40, 0.55],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self { x: 0.0, y: 120.0, zoom: 1.6 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TimelineTab {
    Dopesheet,
    Graph,
}

pub struct BoneView {
    pub name: String,
    pub parent: Option<usize>,
    pub mat: Mat,
    pub length: f64,
}

pub struct SlotView {
    pub name: String,
    pub bone: usize,
    pub attachment: Option<String>,
    pub color: [f64; 4],
}

/// Owned snapshot of one evaluated frame: no borrows, so panels can mutate freely.
#[derive(Default)]
pub struct Pose {
    pub bones: Vec<BoneView>,
    pub slots: Vec<SlotView>,
    pub geometries: Vec<AttachmentGeometry>,
    pub draw_order: Vec<usize>,
    pub events: Vec<EventKey>,
    pub duration: f64,
}

impl Pose {
    pub fn bone_index(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }
    pub fn slot_index(&self, name: &str) -> Option<usize> {
        self.slots.iter().position(|s| s.name == name)
    }
    pub fn geometry_for(&self, slot: usize) -> Option<&AttachmentGeometry> {
        self.geometries.iter().find(|g| g.slot() == slot)
    }
}

pub struct App {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub pose: Pose,
    /// Bumped by every `refresh`: the viewport draws from a snapshot and must not
    /// put it back if an edit during input already produced a fresher one.
    pub pose_generation: u64,
    pub animation: String,
    pub time: f64,
    pub playing: bool,
    pub speed: f64,
    pub looped: bool,
    pub autokey: bool,
    pub tool: Tool,
    pub camera: Camera,
    /// Size of the viewport last frame, so `frame_all` knows what it is fitting into.
    pub viewport_size: egui::Vec2,
    pub selection: Option<Selection>,
    /// Edit ▸ Copy buffer: the collection and name of the copied bone, slot or animation.
    pub clipboard: Option<(String, String)>,
    /// Physics simulation state; kept across frames so playback moves the chains.
    pub physics: rig2d_core::runtime::PhysicsState,
    pub simulate_physics: bool,
    /// Time step of the playback frame currently being built, if any.
    pending_dt: Option<f64>,
    pub selected_key: Option<(String, usize, f64)>,
    pub graph_channel: Option<String>,
    pub graph_prop: usize,
    /// Which bezier handle of the selected key is being dragged (0 or 1).
    pub graph_handle: Option<usize>,
    pub undo: Vec<Project>,
    pub redo: Vec<Project>,
    pub status: String,
    pub show_bones: bool,
    pub show_images: bool,
    pub show_mesh: bool,
    pub show_weights: bool,
    pub show_ghost: bool,
    pub show_grid: bool,
    pub image_dir: Option<PathBuf>,
    pub textures: HashMap<String, Option<TextureHandle>>,
    pub brush: Brush,
    pub brush_bone: String,
    pub brush_last: Option<(f64, f64)>,
    pub pack: PackOptions,
    pub atlas_write: AtlasWriteOptions,
    pub timeline_tab: TimelineTab,
    pub show_help: bool,
    pub drag: Option<crate::view::Drag>,
    /// Unsaved edits exist — drives the title marker and the quit prompt.
    pub dirty: bool,
    pub settings: crate::settings::Settings,
    pub quit_prompt: bool,
    pub last_title: String,
    /// The stored window size is clamped against the monitor once per session.
    pub size_checked: bool,
    /// Setup pose versus animate mode — `ctrl+TAB` in Spine.
    pub setup_mode: bool,
    /// Axis space of the transform tools.
    pub axis: AxisMode,
    /// The tab currently showing in the right column.
    pub pane: ViewPane,
    /// Views the user closed, so the Views box can bring them back.
    pub closed_panes: Vec<ViewPane>,
    pub ghost: GhostSettings,
    /// Loop range in seconds, `[` / `]` set the marks.
    pub loop_start: f64,
    pub loop_end: f64,
    /// Ten stored selection slots, `ctrl+digit` stores, `digit` recalls.
    pub selection_slots: [Option<Selection>; 10],
    pub rename_buffer: Option<(Selection, String)>,
    pub show_settings: bool,
    pub show_packer: bool,
    /// Number of the imported/exports performed with the same settings, for
    /// File ▸ Repeat Last Export.
    pub last_export: Option<(String, String)>,
    /// Compensation and pixel-snapping toggles of the tool panel.
    pub bone_compensation: bool,
    pub image_compensation: bool,
    pub pixel_snapping: bool,
    /// Viewport-options grid: viewport rows selectable / visible / name tags.
    pub select_bones: bool,
    pub bone_names: bool,
    pub select_images: bool,
    pub image_names: bool,
    pub select_others: bool,
    pub other_names: bool,
    /// The Spine look is installed once per egui context.
    pub themed: bool,
    /// Free-text filter of the tree view.
    pub tree_filter: String,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::install(&cc.egui_ctx);
        Self::with_settings(crate::settings::Settings::load())
    }

    /// Session state with no window and no stored preferences, so it always starts
    /// from the demo rig — what the self-checks want.
    #[cfg(test)]
    pub fn base() -> Self {
        Self::with_settings(crate::settings::Settings::default())
    }

    pub fn with_settings(settings: crate::settings::Settings) -> Self {
        let project = ops::demo_rig();
        let mut app = Self {
            project,
            path: None,
            pose: Pose::default(),
            pose_generation: 0,
            animation: settings.last_animation.clone().unwrap_or_else(|| "idle".into()),
            time: 0.0,
            playing: false,
            speed: settings.speed as f64,
            looped: settings.looped,
            autokey: settings.autokey,
            tool: Tool::Select,
            camera: Camera::default(),
            viewport_size: egui::vec2(900.0, 520.0),
            selection: None,
            clipboard: None,
            physics: Default::default(),
            simulate_physics: settings.simulate_physics,
            pending_dt: None,
            selected_key: None,
            graph_channel: None,
            graph_prop: 0,
            graph_handle: None,
            undo: Vec::new(),
            redo: Vec::new(),
            status: "Ready — File ▸ New demo rig, or open a Spine JSON skeleton".into(),
            show_bones: settings.show_bones,
            show_images: settings.show_images,
            show_mesh: settings.show_mesh,
            show_weights: settings.show_weights,
            show_ghost: settings.show_ghost,
            show_grid: true,
            image_dir: settings.image_dir.as_ref().map(PathBuf::from),
            textures: HashMap::new(),
            brush: Brush { bone: String::new(), radius: 60.0, strength: 0.5, mode: BrushMode::Add },
            brush_bone: String::new(),
            brush_last: None,
            pack: PackOptions::default(),
            atlas_write: AtlasWriteOptions::default(),
            timeline_tab: TimelineTab::Dopesheet,
            show_help: false,
            drag: None,
            dirty: false,
            settings,
            quit_prompt: false,
            last_title: String::new(),
            size_checked: false,
            setup_mode: false,
            axis: AxisMode::Parent,
            pane: ViewPane::Tree,
            closed_panes: Vec::new(),
            ghost: GhostSettings::default(),
            loop_start: 0.0,
            loop_end: 0.0,
            selection_slots: Default::default(),
            rename_buffer: None,
            show_settings: false,
            show_packer: false,
            last_export: None,
            themed: false,
            bone_compensation: false,
            image_compensation: false,
            pixel_snapping: false,
            select_bones: true,
            bone_names: false,
            select_images: true,
            image_names: false,
            select_others: true,
            other_names: false,
            tree_filter: String::new(),
        };
        app.brush.bone = app.project.bones.first().map(|b| b.name.clone()).unwrap_or_default();
        app.brush_bone = app.brush.bone.clone();
        if !app.project.animations.contains_key(&app.animation) {
            app.animation = app.project.animations.keys().next().cloned().unwrap_or_default();
        }
        // Reopen the project of the last session, if it is still there. A skeleton
        // JSON carries no atlas, so the remembered atlas file is loaded too.
        if let Some(path) = app.settings.last_project.clone() {
            let path = PathBuf::from(path);
            if path.is_file() {
                app.open_path(&path);
            }
        }
        if app.project.editor.atlas.is_none() {
            if let Some(path) = app.settings.last_atlas.clone() {
                let path = PathBuf::from(path);
                // Only if the images are still next to it: a vanished atlas is not an error.
                if path.is_file() {
                    app.open_path(&path);
                }
            }
        }
        app.undo.clear();
        app.redo.clear();
        app.dirty = false;
        app.refresh();
        app.frame_all();
        app
    }

    /// View and transport preferences, as they are written to disk.
    pub fn settings_snapshot(&self) -> crate::settings::Settings {
        crate::settings::Settings {
            last_project: self.path.as_ref().map(|p| p.display().to_string()).or_else(|| self.settings.last_project.clone()),
            image_dir: self.image_dir.as_ref().map(|p| p.display().to_string()),
            last_animation: Some(self.animation.clone()).filter(|a| !a.is_empty()),
            last_atlas: self.settings.last_atlas.clone(),
            recent: self.settings.recent.clone(),
            window: self.settings.window,
            show_bones: self.show_bones,
            show_mesh: self.show_mesh,
            show_images: self.show_images,
            show_weights: self.show_weights,
            show_ghost: self.show_ghost,
            looped: self.looped,
            autokey: self.autokey,
            simulate_physics: self.simulate_physics,
            speed: self.speed as f32,
        }
    }

    /// Window title: project name plus a marker while there are unsaved edits.
    pub fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "untitled".into());
        format!("{}{} — rig2d", if self.dirty { "*" } else { "" }, name)
    }

    /// True while unsaved edits must hold a close request back.
    pub fn should_block_close(&self) -> bool {
        self.dirty && !self.quit_prompt
    }

    /// World bounds of everything drawn in the current pose, plus the bone origins.
    pub fn rig_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let mut bounds: Option<(f64, f64, f64, f64)> = None;
        let mut include = |x: f64, y: f64| match &mut bounds {
            Some((min_x, min_y, max_x, max_y)) => {
                *min_x = min_x.min(x);
                *min_y = min_y.min(y);
                *max_x = max_x.max(x);
                *max_y = max_y.max(y);
            }
            None => bounds = Some((x, y, x, y)),
        };
        for bone in &self.pose.bones {
            include(bone.mat.world_x, bone.mat.world_y);
            let (tip_x, tip_y) = bone.mat.apply(bone.length, 0.0);
            include(tip_x, tip_y);
        }
        for geometry in &self.pose.geometries {
            match geometry {
                AttachmentGeometry::Region { matrix, width, height, .. } => {
                    for (lx, ly) in [(-width / 2.0, -height / 2.0), (width / 2.0, -height / 2.0), (width / 2.0, height / 2.0), (-width / 2.0, height / 2.0)] {
                        let (x, y) = matrix.apply(lx, ly);
                        include(x, y);
                    }
                }
                AttachmentGeometry::Mesh { world, .. } | AttachmentGeometry::Outline { world, .. } => {
                    for point in world.chunks(2) {
                        if point.len() == 2 {
                            include(point[0], point[1]);
                        }
                    }
                }
                _ => {}
            }
        }
        bounds
    }

    /// Fit the whole rig into the viewport — the `F` key and every project load.
    pub fn frame_all(&mut self) {
        let Some((min_x, min_y, max_x, max_y)) = self.rig_bounds() else { return };
        let width = (max_x - min_x).max(1.0);
        let height = (max_y - min_y).max(1.0);
        let size = self.viewport_size.max(egui::vec2(64.0, 64.0));
        let margin = 1.25;
        let zoom = (size.x as f64 / (width * margin)).min(size.y as f64 / (height * margin)).clamp(0.05, 8.0);
        self.camera = Camera { x: (min_x + max_x) / 2.0, y: (min_y + max_y) / 2.0, zoom };
    }

    pub fn fps(&self) -> f64 {
        keys::anim_fps(&self.project)
    }

    /// Evaluate the current frame into an owned snapshot.
    pub fn refresh(&mut self) {
        let mut sk = Skeleton::new(&self.project);
        let events = sk.apply_animation(&self.animation, self.time);
        // Physics runs on the playback clock only: scrubbing shows the animated pose.
        match self.pending_dt.take() {
            Some(dt) if self.simulate_physics => sk.step_physics(&mut self.physics, dt),
            Some(_) => self.physics.reset(),
            None => {
                if !self.playing {
                    self.physics.reset();
                }
            }
        }
        let draw_order = sk.draw_order_slots();
        let pose = Pose {
            bones: sk
                .bones
                .iter()
                .map(|b| BoneView {
                    name: self.project.bones[b.index].name.clone(),
                    parent: b.parent,
                    mat: b.mat,
                    length: b.length,
                })
                .collect(),
            slots: sk
                .slots
                .iter()
                .map(|s| SlotView {
                    name: self.project.slots[s.data_index].name.clone(),
                    bone: self.pose_bone_of(s.bone),
                    attachment: s.attachment_name.clone(),
                    color: s.color,
                })
                .collect(),
            geometries: sk.attachment_geometries(),
            draw_order: draw_order.clone(),
            events,
            duration: self.project.animation_duration(&self.animation),
        };
        self.pose = pose;
        self.pose_generation += 1;
    }

    /// Bone index in the pose list for a project bone index (they are the same
    /// order, but keeping this explicit avoids assuming it at every call site).
    fn pose_bone_of(&self, bone: usize) -> usize {
        let name = &self.project.bones[bone].name;
        self.project.bones.iter().position(|b| &b.name == name).unwrap_or(bone)
    }

    // --- undo ---------------------------------------------------------------
    pub fn snapshot(&mut self) {
        self.undo.push(self.project.clone());
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            let current = std::mem::replace(&mut self.project, previous);
            self.redo.push(current);
            self.prune_selection();
            self.refresh();
            self.status = "Undo".into();
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            let current = std::mem::replace(&mut self.project, next);
            self.undo.push(current);
            self.prune_selection();
            self.refresh();
            self.status = "Redo".into();
        }
    }

    /// Drop a selection that no longer exists (after undo, or a delete).
    pub fn prune_selection(&mut self) {
        let project = &self.project;
        let alive = match &self.selection {
            Some(Selection::Bone(n)) => project.bones.iter().any(|b| &b.name == n),
            Some(Selection::Slot(n)) => project.slots.iter().any(|s| &s.name == n),
            Some(Selection::Attachment(s, a)) => {
                project.skins.iter().any(|sk| sk.attachments.get(s).is_some_and(|g| g.contains_key(a)))
            }
            Some(Selection::Constraint(_, n)) => project.ik.iter().any(|c| &c.name == n)
                || project.transform.iter().any(|c| &c.name == n)
                || project.path.iter().any(|c| &c.name == n),
            Some(Selection::Physics(n)) => project.physics.iter().any(|c| &c.name == n),
            Some(Selection::Animation(n)) => project.animations.contains_key(n),
            None => true,
        };
        if !alive {
            self.selection = None;
        }
        if !self.project.animations.contains_key(&self.animation) {
            // Keep the animation the last session was looking at; Spine does the same.
                        self.animation = self
                            .settings
                            .last_animation
                            .clone()
                            .filter(|a| self.project.animations.contains_key(a))
                            .or_else(|| self.project.animations.keys().next().cloned())
                            .unwrap_or_default();
        }
    }

    // --- playback -----------------------------------------------------------
    pub fn advance(&mut self, ctx: &egui::Context) {
        if self.playing {
            let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
            self.tick(dt);
            ctx.request_repaint();
        }
    }

    /// One playback step: advance the clock and rebuild the pose.
    pub fn tick(&mut self, dt: f64) {
        if !self.playing {
            return;
        }
        let dt = dt.min(0.1) * self.speed;
        let duration = self.pose.duration.max(1e-6);
        self.time += dt;
        if self.time > duration {
            if self.looped {
                self.time %= duration;
            } else {
                self.time = duration;
                self.playing = false;
            }
        }
        self.pending_dt = Some(dt);
        self.refresh();
    }

    pub fn step_frame(&mut self, frames: f64) {
        self.playing = false;
        self.time = keys::quantize(self.time + frames / self.fps(), self.fps()).max(0.0);
        self.refresh();
    }

    /// Jump to the neighbouring key of any channel in the animation.
    pub fn step_key(&mut self, forward: bool) {
        self.playing = false;
        let sk = Skeleton::new(&self.project);
        let mut best: Option<f64> = None;
        if let Some(anim) = sk.project.animations.get(&self.animation) {
            for channel in keys::animation_channels(anim) {
                for i in 0..channel.keys.len() {
                    let t = channel.keys.time_at(i);
                    let better = if forward { t > self.time + 1e-9 } else { t < self.time - 1e-9 };
                    if !better {
                        continue;
                    }
                    best = Some(match best {
                        Some(b) if forward => b.min(t),
                        Some(b) => b.max(t),
                        None => t,
                    });
                }
            }
        }
        self.time = best.unwrap_or(self.time);
        self.refresh();
    }

    // --- editing helpers ----------------------------------------------------
    pub fn attachment_mut(&mut self, slot: &str, name: &str) -> Option<&mut AttachmentData> {
        ops::attachment_mut(&mut self.project, slot, name)
    }

    pub fn region_to_mesh(&mut self, slot: &str, name: &str) {
        self.snapshot();
        if let Some(att) = self.attachment_mut(slot, name) {
            ops::region_to_mesh(att);
            self.status = format!("{name}: region → mesh");
        }
        self.refresh();
    }

    pub fn auto_bind(&mut self, slot: &str, name: &str) {
        self.snapshot();
        let bound = ops::auto_bind(&mut self.project, slot, name, AutoBindOptions::default());
        self.status = format!("bound {bound} vertices to the skeleton");
        self.refresh();
    }

    pub fn triangulate(&mut self, slot: &str, name: &str) {
        self.snapshot();
        if let Some(att) = self.attachment_mut(slot, name) {
            let n = ops::triangulate_mesh(att);
            self.status = format!("{n} triangles");
        }
        self.refresh();
    }

    /// Key the live pose. With a selection, only the selected object is keyed.
    pub fn key_pose(&mut self) {
        self.snapshot();
        if let Some(Selection::Physics(name)) = self.selection.clone() {
            let props = self.project.physics.iter().find(|c| c.name == name).map(|c| ConstraintKey {
                mix: c.mix,
                inertia: c.inertia,
                strength: c.strength,
                damping: c.damping,
                gravity: c.gravity,
                wind: c.wind,
                mass: c.mass,
                ..Default::default()
            });
            if let Some(props) = props {
                keys::key_physics(&mut self.project, &self.animation, &name, self.time, &props, None);
                self.status = format!("keyed physics {name} at {:.3}s", self.time);
                self.refresh();
                return;
            }
        }
        let (bones, slots, constraints) = match &self.selection {
            Some(Selection::Bone(n)) => (vec![n.clone()], Vec::new(), Vec::new()),
            Some(Selection::Slot(n)) | Some(Selection::Attachment(n, _)) => (Vec::new(), vec![n.clone()], Vec::new()),
            Some(Selection::Constraint(kind, n)) => (Vec::new(), Vec::new(), vec![(*kind, n.clone())]),
            _ => (
                self.project.bones.iter().map(|b| b.name.clone()).collect(),
                self.project.slots.iter().map(|s| s.name.clone()).collect(),
                Vec::new(),
            ),
        };
        let sample = {
            let mut sk = Skeleton::new(&self.project);
            sk.apply_animation(&self.animation, self.time);
            ops::sample_pose(&sk, &bones, &slots, &constraints)
        };
        let n = ops::key_pose(&mut self.project, &self.animation, &sample, self.time, None);
        self.status = format!("keyed {n} channels at {:.3}s", self.time);
        self.refresh();
    }

    pub fn new_animation(&mut self, name: &str) {
        self.snapshot();
        let name = ops::add_animation(&mut self.project, name);
        self.animation = name.clone();
        self.selection = Some(Selection::Animation(name.clone()));
        self.status = format!("new animation {name}");
        self.refresh();
    }

    pub fn delete_selected(&mut self) {
        let Some(selection) = self.selection.clone() else { return };
        self.snapshot();
        match &selection {
            Selection::Bone(name) => {
                self.project.bones.retain(|b| &b.name != name);
                for b in self.project.bones.iter_mut() {
                    if b.parent.as_deref() == Some(name.as_str()) {
                        b.parent = None;
                    }
                }
                for s in self.project.slots.iter_mut() {
                    if &s.bone == name {
                        s.bone = self.project.bones.first().map(|b| b.name.clone()).unwrap_or_default();
                    }
                }
            }
            Selection::Slot(name) => {
                self.project.slots.retain(|s| &s.name != name);
                for skin in self.project.skins.iter_mut() {
                    skin.attachments.remove(name);
                }
            }
            Selection::Attachment(slot, att) => {
                for skin in self.project.skins.iter_mut() {
                    if let Some(group) = skin.attachments.get_mut(slot) {
                        group.remove(att);
                    }
                }
                if let Some(slot_data) = self.project.slots.iter_mut().find(|s| &s.name == slot) {
                    if slot_data.attachment.as_deref() == Some(att.as_str()) {
                        slot_data.attachment = None;
                    }
                }
            }
            Selection::Constraint(kind, name) => match kind {
                ConstraintKind::Ik => self.project.ik.retain(|c| &c.name != name),
                ConstraintKind::Transform => self.project.transform.retain(|c| &c.name != name),
                ConstraintKind::Path => self.project.path.retain(|c| &c.name != name),
            },
            Selection::Physics(name) => self.project.physics.retain(|c| &c.name != name),
            Selection::Animation(name) => {
                self.project.animations.remove(name);
            }
        }
        self.selection = None;
        self.status = format!("deleted {}", selection.label());
        self.refresh();
    }

    pub fn duplicate_selected(&mut self) {
        let Some(selection) = self.selection.clone() else { return };
        self.snapshot();
        let (kind, name) = match &selection {
            Selection::Bone(n) => ("bones", n.clone()),
            Selection::Slot(n) => ("slots", n.clone()),
            Selection::Animation(n) => ("animations", n.clone()),
            _ => return,
        };
        self.status = match ops::duplicate_object(&mut self.project, kind, &name) {
            Some(copy) => format!("duplicated {name} → {copy}"),
            None => format!("could not duplicate {name}"),
        };
        self.refresh();
    }

    /// Edit ▸ Copy: remember the selected bone, slot or animation.
    pub fn copy_selected(&mut self) {
        let Some(selection) = self.selection.clone() else {
            self.status = "nothing to copy".into();
            return;
        };
        let entry = match &selection {
            Selection::Bone(n) => ("bones".to_string(), n.clone()),
            Selection::Slot(n) => ("slots".to_string(), n.clone()),
            Selection::Animation(n) => ("animations".to_string(), n.clone()),
            _ => {
                self.status = format!("{} cannot be copied", selection.label());
                return;
            }
        };
        self.clipboard = Some(entry);
        self.status = format!("copied {}", selection.label());
    }

    /// Edit ▸ Paste: duplicate the copied object and select the copy.
    pub fn paste(&mut self) {
        let Some((kind, name)) = self.clipboard.clone() else {
            self.status = "the clipboard is empty".into();
            return;
        };
        self.snapshot();
        match ops::duplicate_object(&mut self.project, &kind, &name) {
            Some(copy) => {
                self.selection = match kind.as_str() {
                    "bones" => Some(Selection::Bone(copy.clone())),
                    "slots" => Some(Selection::Slot(copy.clone())),
                    "animations" => Some(Selection::Animation(copy.clone())),
                    _ => None,
                };
                self.status = format!("pasted {name} → {copy}");
                self.refresh();
            }
            None => {
                self.undo.pop();
                self.status = format!("could not paste {name}");
            }
        }
    }

    /// Draw order of a slot in the current frame.
    pub fn move_draw_order(&mut self, slot: &str, delta: i32) {
        self.snapshot();
        ops::move_draw_order(&mut self.project, slot, delta);
        self.refresh();
    }

    /// Add a bone hanging off the selected one.
    pub fn add_child_bone(&mut self) {
        let Some(Selection::Bone(name)) = self.selection.clone() else {
            self.status = "select a bone to hang a new one off".into();
            return;
        };
        self.snapshot();
        let child = ops::add_child_bone(&mut self.project, &name, &name);
        self.selection = Some(Selection::Bone(child.clone()));
        self.status = format!("added {child} under {name}");
        self.refresh();
    }

    /// Author a new attachment of the given kind in a slot.
    pub fn new_attachment(&mut self, slot: &str, kind: rig2d_core::model::AttachmentKind) {
        self.snapshot();
        match ops::new_attachment(&mut self.project, slot, kind, "art") {
            Some(name) => {
                self.selection = Some(Selection::Attachment(slot.to_string(), name.clone()));
                self.status = format!("new {kind:?} attachment {name} in {slot}");
            }
            None => {
                self.undo.pop();
                self.status = "could not add the attachment".into();
            }
        }
        self.refresh();
    }

    /// Weights tools on the selected attachment — Weights ▸ Normalize / Limit / Smooth / Clear.
    pub fn weight_op(&mut self, op: WeightOp) {
        let Some(Selection::Attachment(slot, name)) = self.selection.clone() else {
            self.status = "select a mesh attachment first".into();
            return;
        };
        let Some(mut attachment) = self
            .project
            .skin(None)
            .and_then(|s| s.attachments.get(&slot))
            .and_then(|group| group.get(&name))
            .cloned()
        else {
            return;
        };
        // The skeleton is only needed for the bind matrices, so it is dropped before
        // the project is written to.
        let changed = {
            let sk = Skeleton::new(&self.project);
            match op {
                WeightOp::Normalize => ops::normalize_weights(&mut attachment) > 0,
                WeightOp::Limit => ops::limit_weights(&mut attachment, 4) > 0,
                WeightOp::Smooth => ops::smooth_weights(&sk, &mut attachment, 1) > 0,
                WeightOp::Clear => ops::unweight(&sk, &slot, &mut attachment),
            }
        };
        if !changed {
            self.status = format!("{}: nothing to change", op.label());
            return;
        }
        self.snapshot();
        if let Some(target) = self.attachment_mut(&slot, &name) {
            *target = attachment;
        }
        self.drop_textures();
        self.status = format!("{}: {name}", op.label());
        self.refresh();
    }

    // --- textures -----------------------------------------------------------
    pub fn image_dir_or_project(&self) -> Option<PathBuf> {
        self.image_dir.clone().or_else(|| self.path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())))
    }

    /// Load (and cache) an image for an attachment path. Missing files are cached
    /// as `None` so a broken link is probed once, not every frame.
    pub fn texture(&mut self, ctx: &egui::Context, path: &str) -> Option<TextureHandle> {
        self.load_texture(ctx, path, path)
    }

    /// Texture of an atlas page, cached under its own key.
    pub fn page_texture(&mut self, ctx: &egui::Context, page: &str) -> Option<TextureHandle> {
        let key = format!("atlas:{page}");
        self.load_texture(ctx, &key, page)
    }

    fn load_texture(&mut self, ctx: &egui::Context, key: &str, file_name: &str) -> Option<TextureHandle> {
        if let Some(hit) = self.textures.get(key) {
            return hit.clone();
        }
        let dir = self.image_dir_or_project();
        let mut loaded = None;
        if let Some(dir) = dir {
            let candidates = [dir.join(file_name), dir.join(format!("{file_name}.png"))];
            for file in candidates {
                if !file.is_file() {
                    continue;
                }
                if let Ok(image) = image::open(&file) {
                    let rgba = image.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let pixels = rgba.into_raw();
                    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
                    loaded = Some(ctx.load_texture(key.to_string(), color_image, egui::TextureOptions::LINEAR));
                    break;
                }
            }
        }
        self.textures.insert(key.to_string(), loaded.clone());
        loaded
    }

    /// UV rect of the atlas region for an attachment path, when the atlas has one.
    pub fn region_uv_for_path(&self, path: &str) -> Option<rig2d_core::io::RegionUv> {
        let atlas = self.project.editor.atlas.as_ref()?;
        let stem = path.rsplit('/').next().unwrap_or(path);
        let stem = stem.rsplit_once('.').map(|(head, _)| head).unwrap_or(stem);
        let region = atlas
            .regions
            .iter()
            .find(|r| r.name == path)
            .or_else(|| atlas.regions.iter().find(|r| r.name == stem))?;
        let page = atlas.pages.iter().find(|p| Some(&p.file) == region.page.as_ref())?;
        rig2d_core::io::region_uv(atlas, &region.name, -1, page.width, page.height)
    }

    pub fn drop_textures(&mut self) {
        self.textures.clear();
    }

    // --- file IO ------------------------------------------------------------
    fn read(path: &PathBuf) -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| e.to_string())
    }

    fn write(path: &PathBuf, text: &str) -> Result<(), String> {
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    pub fn open_project(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("rig2d project / Spine JSON", &["json"])
            .set_directory(self.image_dir_or_project().unwrap_or_else(|| PathBuf::from(".")))
            .pick_file()
        else {
            return;
        };
        match Self::read(&path).and_then(|text| Project::from_json_str(&text).map_err(|e| e.to_string())) {
            Ok(mut project) => {
                let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "skeleton".into());
                project.normalize(&name);
                self.project = project;
                self.path = Some(path.clone());
                self.undo.clear();
                self.redo.clear();
                self.selection = None;
                self.drop_textures();
                // Keep the animation the last session was looking at; Spine does the same.
                        self.animation = self
                            .settings
                            .last_animation
                            .clone()
                            .filter(|a| self.project.animations.contains_key(a))
                            .or_else(|| self.project.animations.keys().next().cloned())
                            .unwrap_or_default();
                self.time = 0.0;
                self.prune_selection();
                self.refresh();
                self.status = format!("opened {}", path.display());
            }
            Err(e) => self.status = format!("open failed: {e}"),
        }
    }

    /// Open any file the editor understands by its extension. Used by the recent
    /// list, by drag and drop, and by the startup restore — one code path.
    pub fn open_path(&mut self, path: &std::path::Path) -> bool {
        let Some(extension) = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) else {
            self.status = format!("{}: unknown file type", path.display());
            return false;
        };
        match extension.as_str() {
            "skel" => {
                let bytes = match std::fs::read(path) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        self.status = format!("{}: {e}", path.display());
                        return false;
                    }
                };
                match rig2d_core::skel::read_skel(&bytes) {
                    Ok(mut project) => {
                        let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "skeleton".into());
                        project.normalize(&name);
                        self.image_dir = resolve_image_dir(&project, path);
                        // An exported skeleton always sits next to its atlas, so pick it
                        // up here rather than making the user load it by hand.
                        let mut atlas = None;
                        if let Some(found) = sibling_atlas(path) {
                            if let Ok(text) = std::fs::read_to_string(&found) {
                                let parsed = rig2d_core::io::parse_atlas(&text);
                                if !parsed.regions.is_empty() {
                                    atlas = Some((parsed, found));
                                }
                            }
                        }
                        if let Some((parsed, found)) = atlas {
                            project.editor.atlas = Some(parsed);
                            self.settings.last_atlas = Some(found.display().to_string());
                        }
                        self.project = project;
                        self.path = Some(path.to_path_buf());
                        // Keep the animation the last session was looking at; Spine does the same.
                        self.animation = self
                            .settings
                            .last_animation
                            .clone()
                            .filter(|a| self.project.animations.contains_key(a))
                            .or_else(|| self.project.animations.keys().next().cloned())
                            .unwrap_or_default();
                        self.time = 0.0;
                        self.selection = None;
                        self.selected_key = None;
                        self.undo.clear();
                        self.redo.clear();
                        self.dirty = false;
                        self.physics.reset();
                        self.drop_textures();
                        self.refresh();
                        self.frame_all();
                        self.settings.remember(&path.display().to_string());
                        self.status = format!("opened binary skeleton {}", path.display());
                        true
                    }
                    Err(e) => {
                        self.status = format!("{} is not a Spine binary skeleton: {e}", path.display());
                        false
                    }
                }
            }
            "json" => {
                let text = match std::fs::read_to_string(path) {
                    Ok(text) => text,
                    Err(e) => {
                        self.status = format!("{}: {e}", path.display());
                        return false;
                    }
                };
                match Project::from_json_str(&text) {
                    Ok(mut project) => {
                        let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "skeleton".into());
                        project.normalize(&name);
                        self.image_dir = resolve_image_dir(&project, path);
                        // An exported skeleton always sits next to its atlas, so pick it
                        // up here rather than making the user load it by hand.
                        let mut atlas = None;
                        if let Some(found) = sibling_atlas(path) {
                            if let Ok(text) = std::fs::read_to_string(&found) {
                                let parsed = rig2d_core::io::parse_atlas(&text);
                                if !parsed.regions.is_empty() {
                                    atlas = Some((parsed, found));
                                }
                            }
                        }
                        if let Some((parsed, found)) = atlas {
                            project.editor.atlas = Some(parsed);
                            self.settings.last_atlas = Some(found.display().to_string());
                        }
                        self.project = project;
                        self.path = Some(path.to_path_buf());
                        // Keep the animation the last session was looking at; Spine does the same.
                        self.animation = self
                            .settings
                            .last_animation
                            .clone()
                            .filter(|a| self.project.animations.contains_key(a))
                            .or_else(|| self.project.animations.keys().next().cloned())
                            .unwrap_or_default();
                        self.time = 0.0;
                        self.selection = None;
                        self.selected_key = None;
                        self.undo.clear();
                        self.redo.clear();
                        self.dirty = false;
                        self.physics.reset();
                        self.drop_textures();
                        self.refresh();
                        self.frame_all();
                        self.settings.remember(&path.display().to_string());
                        self.status = format!("opened {}", path.display());
                        true                    }
                    Err(e) => {
                        self.status = format!("{} is not a Spine JSON document: {e}", path.display());
                        false
                    }
                }
            }
            // The `.spine` project container is a proprietary encrypted archive, so a
            // dropped project is opened through the JSON skeleton exported next to
            // it — the same file the runtimes consume.
            "spine" => {
                let sibling = path.with_extension("json");
                if !sibling.is_file() {
                    self.status = format!(
                        "{}: the .spine project container is encrypted; export its JSON skeleton beside it to open it here",
                        path.display()
                    );
                    return false;
                }
                if self.open_path(&sibling) {
                    self.status = format!("opened {} through {}", path.display(), sibling.file_name().unwrap_or_default().to_string_lossy());
                    true
                } else {
                    false
                }
            }
            "atlas" => {
                let text = match std::fs::read_to_string(path) {
                    Ok(text) => text,
                    Err(e) => {
                        self.status = format!("{}: {e}", path.display());
                        return false;
                    }
                };
                let atlas = io::parse_atlas(&text);
                if atlas.pages.is_empty() && atlas.regions.is_empty() {
                    self.status = format!("{} has no atlas pages or regions", path.display());
                    return false;
                }
                let replaced = self.project.editor.atlas.is_some();
                self.snapshot();
                self.status = if replaced {
                    format!("replaced the atlas with {} ({} regions)", path.display(), atlas.regions.len())
                } else {
                    format!("loaded {} ({} regions)", path.display(), atlas.regions.len())
                };
                self.project.editor.atlas = Some(atlas);
                self.settings.last_atlas = Some(path.display().to_string());
                self.drop_textures();
                self.refresh();
                true
            }
            "png" | "jpg" | "jpeg" | "webp" => {
                self.image_dir = path.parent().map(|p| p.to_path_buf());
                self.drop_textures();
                self.refresh();
                self.status = format!("images from {}", path.parent().map(|p| p.display().to_string()).unwrap_or_default());
                true
            }
            other => {
                self.status = format!("{}: cannot open .{other} files", path.display());
                false
            }
        }
    }

    /// Files dropped on the window. Each one is opened in turn.
    pub fn handle_dropped(&mut self, paths: Vec<PathBuf>) {
        let opened = paths.iter().filter(|path| self.open_path(path)).count();
        if opened > 1 {
            self.status = format!("opened {opened} files");
        }
    }

    pub fn import_skeleton(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("Spine skeleton", &["json", "skel"]).pick_file() else { return };
        if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("skel")) {
            self.open_path(&path);
            return;
        }
        match Self::read(&path).and_then(|text| Project::from_json_str(&text).map_err(|e| e.to_string())) {
            Ok(mut project) => {
                let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "skeleton".into());
                project.normalize(&name);
                self.snapshot();
                self.project = project;
                // Keep the animation the last session was looking at; Spine does the same.
                        self.animation = self
                            .settings
                            .last_animation
                            .clone()
                            .filter(|a| self.project.animations.contains_key(a))
                            .or_else(|| self.project.animations.keys().next().cloned())
                            .unwrap_or_default();
                self.drop_textures();
                self.refresh();
                self.status = format!("imported {}", path.display());
            }
            Err(e) => self.status = format!("import failed: {e}"),
        }
    }

    pub fn save_project(&mut self, ask: bool) {
        let path = if ask || self.path.is_none() {
            rfd::FileDialog::new()
                .add_filter("rig2d project", &["json"])
                .set_file_name(format!("{}.rig.json", self.project.editor.name))
                .save_file()
        } else {
            self.path.clone()
        };
        let Some(path) = path else { return };
        match self.project.to_project_json(true).map_err(|e| e.to_string()).and_then(|text| Self::write(&path, &text)) {
            Ok(()) => {
                self.path = Some(path.clone());
                self.dirty = false;
                self.settings.remember(&path.display().to_string());
                self.status = format!("saved {}", path.display());
            }
            Err(e) => self.status = format!("save failed: {e}"),
        }
    }

    pub fn export_skeleton(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Spine JSON or binary skeleton", &["json", "skel"])
            .set_file_name(format!("{}.json", self.project.editor.name))
            .save_file()
        else {
            return;
        };
        let binary = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("skel"));
        let kind = if binary { "skel" } else { "skeleton" };
        let result = if binary {
            rig2d_core::skel::write_skel(&self.project)
                .map_err(|e| e.to_string())
                .and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string()))
        } else {
            self.project
                .to_skeleton_json(true, SPINE_VERSION)
                .map_err(|e| e.to_string())
                .and_then(|t| Self::write(&path, &t))
        };
        match result {
            Ok(()) => {
                self.last_export = Some((kind.to_string(), path.display().to_string()));
                self.status = format!("exported {}", path.display());
            }
            Err(e) => self.status = format!("export failed: {e}"),
        }
    }

    pub fn import_atlas(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("Spine atlas", &["atlas", "txt"]).pick_file() else { return };
        match Self::read(&path) {
            Ok(text) => {
                self.snapshot();
                let mut atlas = io::parse_atlas(&text);
                atlas.name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let dir = path.parent().map(|d| d.to_path_buf());
                self.status = format!("atlas: {} pages, {} regions", atlas.pages.len(), atlas.regions.len());
                self.project.editor.atlas = Some(atlas);
                if let Some(dir) = dir {
                    self.image_dir = Some(dir);
                    self.drop_textures();
                }
            }
            Err(e) => self.status = format!("atlas read failed: {e}"),
        }
    }

    pub fn export_atlas(&mut self) {
        let Some(atlas) = self.project.editor.atlas.clone() else {
            self.status = "no atlas loaded — import one or pack first".into();
            return;
        };
        let Some(path) = rfd::FileDialog::new().add_filter("Spine atlas", &["atlas"]).set_file_name("atlas.atlas").save_file() else { return };
        let text = io::write_atlas(&atlas, &self.atlas_write);
        match Self::write(&path, &text) {
            Ok(()) => self.status = format!("wrote {}", path.display()),
            Err(e) => self.status = format!("atlas write failed: {e}"),
        }
    }

    /// Pack every region attachment of the active skin into pages.
    pub fn pack_atlas(&mut self) {
        let mut rects: Vec<PackInput> = Vec::new();
        for slot in &self.project.slots {
            let Some(name) = &slot.attachment else { continue };
            let Some(att) = self.project.skin(None).and_then(|s| s.attachments.get(&slot.name)).and_then(|g| g.get(name)) else {
                continue;
            };
            let (w, h) = if att.vertices.is_some() {
                mesh_extents(att)
            } else {
                (att.width().max(1.0), att.height().max(1.0))
            };
            rects.push(PackInput { name: name.clone(), w, h });
        }
        if rects.is_empty() {
            self.status = "nothing to pack".into();
            return;
        }
        match io::pack_rects(&rects, &self.pack) {
            Ok(mut atlas) => {
                self.snapshot();
                atlas.name = self.project.editor.name.clone();
                self.status = format!("packed {} regions into {} pages", atlas.regions.len(), atlas.pages.len());
                self.project.editor.atlas = Some(atlas);
            }
            Err(e) => self.status = e,
        }
    }

    /// Texture Unpacker: write one PNG per atlas region into a folder.
    pub fn unpack_atlas(&mut self) {
        let Some(atlas) = self.project.editor.atlas.clone() else {
            self.status = "no atlas loaded — import or pack one first".into();
            return;
        };
        let Some(dir) = rfd::FileDialog::new().set_directory(self.image_dir_or_project().unwrap_or_else(|| PathBuf::from("."))).pick_folder() else {
            return;
        };
        let source = self.image_dir_or_project();
        let mut written = 0;
        let mut missing = 0;
        for region in &atlas.regions {
            let Some(page) = &region.page else { continue };
            let Some(dir_of_pages) = source.as_ref() else { break };
            let Ok(page_image) = image::open(dir_of_pages.join(page)) else {
                missing += 1;
                continue;
            };
            let rgba = page_image.to_rgba8();
            let (w, h) = (region.w.round().max(1.0) as u32, region.h.round().max(1.0) as u32);
            let (x, y) = (region.x.round().max(0.0) as u32, region.y.round().max(0.0) as u32);
            if x + w > rgba.width() || y + h > rgba.height() {
                missing += 1;
                continue;
            }
            let mut out = image::RgbaImage::new(w, h);
            for py in 0..h {
                for px in 0..w {
                    // Atlas y is measured from the top of the page.
                    let (sx, sy) = (x + px, y + py);
                    out.put_pixel(px, py, *rgba.get_pixel(sx.min(rgba.width() - 1), sy.min(rgba.height() - 1)));
                }
            }
            if out.save(dir.join(format!("{}.png", region.name))).is_ok() {
                written += 1;
            }
        }
        self.status = if missing > 0 {
            format!("unpacked {written} regions ({missing} skipped) into {}", dir.display())
        } else {
            format!("unpacked {written} regions into {}", dir.display())
        };
    }

    /// File ▸ Repeat Last Export: run the shape of the last export again.
    pub fn repeat_last_export(&mut self) {
        match self.last_export.clone() {
            Some((kind, path)) => {
                let path = PathBuf::from(path);
                let text = match kind.as_str() {
                    "skeleton" => self.project.to_skeleton_json(true, SPINE_VERSION).map_err(|e| e.to_string()),
                    "skel" => return match rig2d_core::skel::write_skel(&self.project)
                        .map_err(|e| e.to_string())
                        .and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string()))
                    {
                        Ok(()) => self.status = format!("re-exported {}", path.display()),
                        Err(e) => self.status = format!("export failed: {e}"),
                    },
                    "project" => self.project.to_project_json(true).map_err(|e| e.to_string()),
                    "atlas" => self.project.editor.atlas.as_ref().map(|a| io::write_atlas(a, &self.atlas_write)).ok_or_else(|| "no atlas".to_string()),
                    other => Err(format!("{other} is not an export kind")),
                };
                match text.and_then(|text| Self::write(&path, &text).map_err(|e| e.to_string())) {
                    Ok(()) => self.status = format!("re-exported {}", path.display()),
                    Err(e) => self.status = format!("export failed: {e}"),
                }
            }
            None => self.status = "nothing has been exported yet".into(),
        }
    }

    /// Switch between the setup pose and animating, resetting the transport.
    pub fn toggle_mode(&mut self) {
        self.setup_mode = !self.setup_mode;
        self.playing = false;
        self.time = 0.0;
        self.selection = None;
        self.selected_key = None;
        self.refresh();
        self.status = if self.setup_mode { "setup mode".into() } else { "animate mode".into() };
    }

    /// Animation ▸ Setup Pose: drop the live pose back to the setup values.
    pub fn restore_setup_pose(&mut self) {
        self.snapshot();
        self.playing = false;
        self.time = 0.0;
        self.physics.reset();
        self.refresh();
        self.status = "setup pose".into();
    }

    /// Animation ▸ Animation Clean Up: drop keys the animation does not need.
    pub fn clean_up_animation(&mut self) {
        self.snapshot();
        let before: usize = self
            .project
            .animations
            .get(&self.animation)
            .map(|a| keys::animation_channels(a).iter().map(|c| c.keys.len()).sum())
            .unwrap_or(0);
        if let Some(anim) = self.project.animations.get_mut(&self.animation) {
            let channels: Vec<(String, &'static str)> = keys::animation_channels(anim).into_iter().map(|c| (c.owner.clone(), c.channel)).collect();
            let mut removed = 0;
            for (owner, channel) in channels {
                if let Some(mut handle) = keys::channel_keys_mut(anim, "bones", channel, &owner, None) {
                    while handle.len() > 1 {
                        if handle.delete(handle.len() - 1) {
                            removed += 1;
                        } else {
                            break;
                        }
                    }
                }
            }
            self.status = format!("clean up: dropped {removed} of {before} keys");
        }
        self.refresh();
    }

    /// Does `channel` have a key exactly at the current frame for this bone?
    pub fn key_state(&self, bone: &str, channel: &str) -> KeyState {
        let fps = keys::anim_fps(&self.project).max(1e-6);
        let time = keys::quantize(self.time, fps);
        let Some(anim) = self.project.animations.get(&self.animation) else { return KeyState::Clean };
        let mut keyed_here = false;
        let mut keyed_value: Option<f64> = None;
        for c in keys::animation_channels(anim) {
            if c.owner != bone || c.channel != channel {
                continue;
            }
            for i in 0..c.keys.len() {
                let (t, _) = (c.keys.time_at(i), ());
                if (t - time).abs() >= 1e-6 {
                    continue;
                }
                keyed_here = true;
                keyed_value = c.keys.value_at(i, channel_prop(channel));
            }
        }
        if !keyed_here {
            return KeyState::Clean;
        }
        // A key exists here: red, unless the live value has been edited since.
        let live = match channel {
            "rotate" => self.bone_edit_values(bone).2,
            "translate" => self.bone_edit_values(bone).0,
            "scale" => self.bone_edit_values(bone).3,
            _ => self.bone_edit_values(bone).3,
        };
        match keyed_value {
            Some(keyed) if (keyed - live).abs() > 1e-4 => KeyState::Changed,
            _ => KeyState::Keyed,
        }
    }

    /// The bone the transform fields act on: the selection, else the first bone.
    pub fn transform_target(&self) -> Option<String> {
        match &self.selection {
            Some(Selection::Bone(name)) => Some(name.clone()),
            _ => self.project.bones.first().map(|b| b.name.clone()),
        }
    }

}

/// Bounding size of a mesh attachment, for packing.
fn mesh_extents(att: &AttachmentData) -> (f64, f64) {    let (Some(vertices), false) = (&att.vertices, att.is_weighted()) else {
        return (att.width().max(1.0), att.height().max(1.0));
    };
    let mut w: f64 = 1.0;
    let mut h: f64 = 1.0;
    for i in (0..vertices.len()).step_by(2) {
        w = w.max(vertices[i].abs() * 2.0);
        if i + 1 < vertices.len() {
            h = h.max(vertices[i + 1].abs() * 2.0);
        }
    }
    (w, h)
}

/// The property name a channel's first numeric axis is stored under.
fn channel_prop(channel: &str) -> &'static str {
    match channel {
        "rotate" => "angle",
        "shear" => "y",
        _ => "x",
    }
}

/// Colour helper used by the view and panels.
pub fn color32(rgba: [f64; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (rgba[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba[3].clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

/// Apply a curve mode to the selected channel.
pub fn set_curve_mode(app: &mut App, mode: CurveMode) {    let Some(label) = app.graph_channel.clone() else { return };
    let prop = app
        .project
        .animations
        .get(&app.animation)
        .map(|anim| {
            keys::animation_channels(anim)
                .into_iter()
                .find(|c| c.label == label)
                .map(|c| (c.kind, c.channel.to_string(), c.owner.clone(), c.sub.clone(), c.props.get(app.graph_prop).copied().unwrap_or("angle").to_string()))
        })
        .flatten();
    let Some((kind, channel, owner, sub, prop)) = prop else { return };
    app.snapshot();
    let n = app
        .project
        .animations
        .get_mut(&app.animation)
        .and_then(|anim| keys::channel_keys_mut(anim, kind, &channel, &owner, sub.as_deref()))
        .map(|mut keys| keys.curve_mode(&prop, mode))
        .unwrap_or(0);
    let mode_name = match mode {
        CurveMode::Auto => "auto",
        CurveMode::Flat => "flat",
        CurveMode::Stepped => "stepped",
        CurveMode::Linear => "linear",
    };
    app.status = format!("{label}: {n} segments → {mode_name}");
    app.refresh();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// End-to-end check of the editor layer: evaluate, key, edit, pack, round-trip.
    #[test]
    fn a_session_evaluates_keys_and_edits() {
        let mut app = App::base();
        assert_eq!(app.pose.bones.len(), 12, "demo rig bones");
        assert_eq!(app.pose.slots.len(), 11, "demo rig slots");
        assert_eq!(app.pose.geometries.len(), 11, "every slot resolves geometry");
        assert!(app.pose.duration > 0.0);

        // Switching animation and time re-evaluates the pose.
        app.animation = "walk".into();
        app.time = 0.25;
        app.refresh();
        let leg = app.pose.bone_index("legFront").unwrap();
        let at_walk = app.pose.bones[leg].mat.c;
        app.time = 0.0;
        app.refresh();
        assert!((app.pose.bones[leg].mat.c - at_walk).abs() > 0.01, "the walk moves the front leg");

        // The timeline flattens to channels, and keying adds rows.
        let before = app.rows().len();
        app.time = 0.5;
        app.selection = Some(Selection::Bone("head".into()));
        app.key_pose();
        let rows = app.rows();
        assert!(rows.len() >= before);
        let rotate = rows.iter().find(|r| r.label == "head · rotate").expect("head rotation channel");
        assert!(rotate.times.iter().any(|t| (t - 0.5).abs() < 1e-9), "keyed at 0.5: {:?}", rotate.times);

        // Moving and deleting that key. 0.8 is on the 30 fps grid, 0.75 is not.
        let index = rotate.times.iter().position(|t| (t - 0.5).abs() < 1e-9).unwrap();
        app.move_key("head · rotate", index, 0.8);
        let rotate = app.rows().into_iter().find(|r| r.label == "head · rotate").unwrap();
        assert!(rotate.times.iter().any(|t| (t - 0.8).abs() < 1e-9), "moved: {:?}", rotate.times);
        let index = rotate.times.iter().position(|t| (t - 0.8).abs() < 1e-9).unwrap();
        app.delete_key("head · rotate", index);
        let still_keyed = app
            .rows()
            .into_iter()
            .any(|r| r.label == "head · rotate" && r.times.iter().any(|t| (t - 0.8).abs() < 1e-9));
        assert!(!still_keyed, "the key was deleted (an emptied channel disappears from the timeline)");

        // Undo restores the previous project state.
        let steps = app.undo.len();
        assert!(steps > 0, "every edit snapshotted");

        // Mesh tooling through the app layer.
        app.region_to_mesh("torso", "torso");
        let vertices = app
            .project
            .skin(None)
            .and_then(|s| s.attachments.get("torso"))
            .and_then(|g| g.get("torso"))
            .map(ops::mesh_vertex_count)
            .unwrap_or(0);
        assert_eq!(vertices, 4, "a region becomes a quad");
        app.auto_bind("torso", "torso");
        let weighted = app
            .project
            .skin(None)
            .and_then(|s| s.attachments.get("torso"))
            .and_then(|g| g.get("torso"))
            .map(|a| a.is_weighted())
            .unwrap_or(false);
        assert!(weighted, "auto-bind makes it a weighted mesh");

        // Atlas packing and a project round trip.
        app.pack_atlas();
        let atlas = app.project.editor.atlas.clone().expect("packed atlas");
        assert_eq!(atlas.regions.len(), 11, "one region per slot");
        assert!(!atlas.pages.is_empty());
        let json = app.project.to_project_json(false).unwrap();
        let restored = Project::from_json_str(&json).expect("project reloads");
        assert_eq!(restored.bones.len(), app.project.bones.len());
        let skeleton_json = app.project.to_skeleton_json(false, SPINE_VERSION).unwrap();
        assert!(!skeleton_json.contains("editor"), "exported skeletons carry no editor state");
    }

    #[test]
    fn framing_fits_the_rig_into_the_viewport() {
        let mut app = App::base();
        app.viewport_size = egui::vec2(800.0, 600.0);
        app.frame_all();
        let (min_x, min_y, max_x, max_y) = app.rig_bounds().expect("the demo rig has bounds");
        assert!((min_x + max_x) / 2.0 - app.camera.x < 1e-9, "centred horizontally");
        assert!((min_y + max_y) / 2.0 - app.camera.y < 1e-9, "centred vertically");
        assert!((max_x - min_x) * app.camera.zoom <= 800.0, "the rig fits across");
        assert!((max_y - min_y) * app.camera.zoom <= 600.0, "and downwards");
        assert!(app.camera.zoom > 0.05, "zoom stays sane: {}", app.camera.zoom);

        // An empty rig frames nothing and must not move the camera.
        let before = (app.camera.x, app.camera.y, app.camera.zoom);
        app.project = Project::new("empty");
        app.refresh();
        assert!(app.rig_bounds().is_some(), "a single root bone still has bounds");
        app.project.bones.clear();
        app.refresh();
        assert!(app.rig_bounds().is_none());
        app.frame_all();
        assert_eq!((app.camera.x, app.camera.y, app.camera.zoom), before, "nothing to frame leaves the camera alone");
    }

    #[test]
    fn playback_steps_physics_only_when_asked() {
        let json = r#"{
          "skeleton": {"spine": "4.2.43"},
          "bones": [{"name":"root"},{"name":"hair1","parent":"root","length":30},{"name":"hair2","parent":"hair1","x":30,"length":30}],
          "slots": [],
          "skins": [{"name":"default","attachments":{}}],
          "physics": [{"name":"hair","bone":"hair2","x":1,"y":1,"limit":5000,"fps":60,"mix":1,"inertia":1,"strength":2,"damping":0.5}],
          "animations": {"a": {"bones": {"root": {"rotate": [{"time":0,"angle":0},{"time":1,"angle":90}]}}}}
        }"#;
        let mut app = App::base();
        app.project = Project::from_json_str(json).unwrap();
        app.animation = "a".into();
        app.playing = true;
        app.refresh();
        for _ in 0..20 {
            app.tick(1.0 / 30.0);
        }
        let i = app.pose.bone_index("hair2").unwrap();
        let simulated = (app.pose.bones[i].mat.world_x, app.pose.bones[i].mat.world_y);
        let mut plain = Skeleton::new(&app.project);
        plain.apply_animation("a", app.time);
        let ip = plain.bone_index("hair2").unwrap();
        let animated = (plain.bones[ip].mat.world_x, plain.bones[ip].mat.world_y);
        let moved = ((simulated.0 - animated.0).powi(2) + (simulated.1 - animated.1).powi(2)).sqrt();
        assert!(moved > 0.05, "physics moved the chain off the animation: {moved}");

        // Turning the solver off shows the animated pose, and scrubbing resets it.
        app.simulate_physics = false;
        app.tick(1.0 / 30.0);
        let i = app.pose.bone_index("hair2").unwrap();
        let off = (app.pose.bones[i].mat.world_x, app.pose.bones[i].mat.world_y);
        let mut plain = Skeleton::new(&app.project);
        plain.apply_animation("a", app.time);
        let ip = plain.bone_index("hair2").unwrap();
        let animated = (plain.bones[ip].mat.world_x, plain.bones[ip].mat.world_y);
        assert!((off.0 - animated.0).abs() < 1e-12 && (off.1 - animated.1).abs() < 1e-12, "no solver, pure animation");
        assert!(app.physics.is_empty(), "and the state is dropped");
    }

    #[test]
    fn atlas_regions_resolve_to_uv_rects() {
        let mut app = App::base();
        app.project.editor.atlas = Some(rig2d_core::model::AtlasFile {
            pages: vec![rig2d_core::model::AtlasPage { file: "sheet.png".into(), width: 100.0, height: 50.0, ..Default::default() }],
            regions: vec![rig2d_core::model::AtlasRegion {
                name: "torso".into(),
                page: Some("sheet.png".into()),
                x: 10.0,
                y: 5.0,
                w: 20.0,
                h: 10.0,
                index: -1,
                ..Default::default()
            }],
            ..Default::default()
        });
        let uv = app.region_uv_for_path("torso").expect("region found by attachment name");
        assert_eq!((uv.u0, uv.v0, uv.u1, uv.v1), (0.1, 0.1, 0.3, 0.3));
        assert_eq!(uv.page, "sheet.png");
        assert!(app.region_uv_for_path("images/torso.png").is_some(), "path stems resolve too");
        assert!(app.region_uv_for_path("missing").is_none());
    }

    #[test]
    fn physics_selection_keys_its_timeline() {
        let mut app = App::base();
        app.snapshot();
        app.project.physics.push(rig2d_core::model::PhysicsData {
            name: "hair".into(),
            bone: Some("head".into()),
            gravity: Some(20.0),
            strength: Some(80.0),
            ..Default::default()
        });
        app.selection = Some(Selection::Physics("hair".into()));
        app.animation = "idle".into();
        app.time = 0.5;
        app.key_pose();
        let channels = app.rows();
        let physics = channels.iter().find(|r| r.label == "hair · physics").expect("physics channel is visible");
        assert!(physics.times.iter().any(|t| (t - 0.5).abs() < 1e-9), "keyed: {:?}", physics.times);
        assert_eq!(physics.props, vec!["strength", "gravity"], "props follow the format's field order");
        app.delete_selected();
        assert!(app.project.physics.is_empty(), "physics constraints delete");
        app.undo();
        assert_eq!(app.project.physics.len(), 1, "and undo brings them back");
    }

    #[test]
    fn curve_modes_apply_to_the_selected_channel() {
        let mut app = App::base();
        app.animation = "walk".into();
        app.graph_channel = Some("legFront · rotate".into());
        let before = app
            .rows()
            .into_iter()
            .find(|r| r.label == "legFront · rotate")
            .map(|r| r.times.len())
            .unwrap_or(0);
        assert!(before >= 5, "walk keys the legs");
        set_curve_mode(&mut app, CurveMode::Stepped);
        assert!(app.status.contains("stepped"), "status: {}", app.status);
    }

    #[test]
    fn copy_and_paste_duplicates_the_selection() {
        let mut app = App::base();

        // Copying a bone stores it; pasting adds a differently named copy and selects it.
        let bones = app.project.bones.len();
        app.selection = Some(Selection::Bone("head".into()));
        app.copy_selected();
        assert_eq!(
            app.clipboard.as_ref().map(|(k, n)| (k.as_str(), n.as_str())),
            Some(("bones", "head")),
            "the clipboard holds the selected bone"
        );
        app.paste();
        assert_eq!(app.project.bones.len(), bones + 1, "paste adds one bone");
        let pasted = match &app.selection {
            Some(Selection::Bone(n)) => n.clone(),
            other => panic!("paste selects the copy, got {other:?}"),
        };
        assert_ne!(pasted, "head", "the copy has a new name");
        assert!(app.project.bones.iter().any(|b| b.name == pasted), "the copy exists");
        app.undo();
        assert_eq!(app.project.bones.len(), bones, "undo drops the pasted copy");

        // A slot copies with its attachments.
        let slots = app.project.slots.len();
        app.selection = Some(Selection::Slot("torso".into()));
        app.copy_selected();
        app.paste();
        assert_eq!(app.project.slots.len(), slots + 1, "paste adds one slot");

        // Pasting with nothing copied changes nothing.
        let mut fresh = App::base();
        let before = fresh.project.bones.len();
        fresh.paste();
        assert_eq!(fresh.project.bones.len(), before, "empty clipboard is a no-op");
    }
}

/// Where a document's images live, resolved the way the document says.
///
/// `skeleton.images` is a path, often relative (`./images/`, `img/`), and may be
/// absolute. When it is missing, or names a folder that is not there, the
/// document's own folder is used so a plain export still finds its images.
fn resolve_image_dir(project: &rig2d_core::Project, document: &std::path::Path) -> Option<std::path::PathBuf> {
    let parent = document.parent().map(|p| p.to_path_buf());
    let from_field = project
        .skeleton
        .images
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|text| {
            // Spine writes either `/` separators or a full path; `Path` handles both
            // on Windows and keeps a drive-qualified path intact.
            let candidate = std::path::Path::new(text);
            let resolved = if candidate.is_absolute() {
                candidate.to_path_buf()
            } else {
                parent.clone().unwrap_or_default().join(candidate)
            };
            resolved.is_dir().then_some(resolved)
        });
    from_field.or(parent)
}

/// The `.atlas` that belongs to a skeleton document, if one is beside it.
///
/// A skeleton does not name its atlas, so the convention is that the export puts
/// both files in the same folder — usually sharing a stem (`spineboy.atlas` next to
/// `spineboy-pro.json`), otherwise being the only atlas there.
fn sibling_atlas(document: &std::path::Path) -> Option<std::path::PathBuf> {
    let dir = document.parent()?;
    let stem = document.file_stem()?.to_string_lossy().to_string();
    let direct = dir.join(format!("{stem}.atlas"));
    if direct.is_file() {
        return Some(direct);
    }
    // `spineboy-pro.json` shares only a prefix with `spineboy.atlas`.
    let prefix = stem.split('-').next().unwrap_or(&stem).to_string();
    let by_prefix = dir.join(format!("{prefix}.atlas"));
    if by_prefix.is_file() {
        return Some(by_prefix);
    }
    let mut found: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("atlas")))
        .collect();
    found.sort();
    match found.len() {
        1 => found.pop(),
        _ => None,
    }
}

