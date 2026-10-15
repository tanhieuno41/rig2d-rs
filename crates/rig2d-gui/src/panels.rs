//! Panels: menus, toolbar, tree, inspector, dopesheet, graph, status bar.
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use rig2d_core::keys::{self, KeysMut};
use rig2d_core::model::{AttachmentKind, BoneData, Skin, SlotData};
use rig2d_core::ops::{self, BrushMode, CurveMode};
use rig2d_core::runtime::ConstraintKind;
use rig2d_core::{Project, SPINE_VERSION};

use crate::app::{color32, set_curve_mode, App, Selection, TimelineTab, Tool, WeightOp};

const HEADER_W: f32 = 200.0;
const ROW_H: f32 = 18.0;
const RULER_H: f32 = 18.0;

/// Owned metadata for one timeline row, so panels can mutate while iterating.
#[derive(Clone)]
pub struct Row {
    pub label: String,
    pub props: Vec<&'static str>,
    pub times: Vec<f64>,
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ui(ctx);
    }

    /// Write preferences (window size, last project, view toggles) on the way out.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.settings_snapshot().save();
    }
}

impl App {
    /// One frame of UI: shortcuts, panels, viewport. Split out of the eframe
    /// entry point so the headless render check can drive it.
    pub fn ui(&mut self, ctx: &egui::Context) {
        self.remember_window(ctx);
        self.handle_dropped_files(ctx);
        self.advance(ctx);
        self.shortcuts(ctx);
        self.menu_bar(ctx);
        self.toolbar(ctx);
        // Fixed panel sizes: a panel that grows with its content moves the viewport
        // under the cursor (and clips less predictably than a stable layout).
        egui::SidePanel::left("tree").exact_width(230.0).resizable(false).show(ctx, |ui| self.tree_panel(ui));
        egui::SidePanel::right("inspector").exact_width(340.0).resizable(false).show(ctx, |ui| self.inspector(ui));
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| self.status_bar(ui));
        egui::TopBottomPanel::bottom("timeline").exact_height(230.0).resizable(false).show(ctx, |ui| self.timeline_panel(ui));
        egui::CentralPanel::default().show(ctx, |ui| self.viewport(ui));
        self.help_window(ctx);
        self.quit_prompt_window(ctx);
    }
}

impl App {
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let (space, left, right, shift, delete, k, undo, redo, save, copy, paste, focus, escape) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.modifiers.shift,
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                i.key_pressed(egui::Key::K),
                i.modifiers.command && i.key_pressed(egui::Key::Z),
                i.modifiers.command && i.key_pressed(egui::Key::Y),
                i.modifiers.command && i.key_pressed(egui::Key::S),
                i.modifiers.command && i.key_pressed(egui::Key::C),
                i.modifiers.command && i.key_pressed(egui::Key::V),
                i.key_pressed(egui::Key::F),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if space {
            self.playing = !self.playing;
        }
        if left {
            if shift {
                self.step_key(false);
            } else {
                self.step_frame(-1.0);
            }
        }
        if right {
            if shift {
                self.step_key(true);
            } else {
                self.step_frame(1.0);
            }
        }
        if k {
            self.key_pose();
        }
        if undo {
            self.undo();
        }
        if redo {
            self.redo();
        }
        if save {
            self.save_project(false);
        }
        if copy {
            self.copy_selected();
        }
        if paste {
            self.paste();
        }
        if focus {
            self.frame_all();
        }
        if escape {
            self.selection = None;
            self.drag = None;
        }
        if delete {
            if let Some((label, index, _)) = self.selected_key.clone() {
                self.delete_key(&label, index);
            } else {
                self.delete_selected();
            }
        }
        let tools = ctx.input(|i| {
            [
                i.key_pressed(egui::Key::Num1),
                i.key_pressed(egui::Key::Num2),
                i.key_pressed(egui::Key::Num3),
                i.key_pressed(egui::Key::Num4),
                i.key_pressed(egui::Key::Num5),
                i.key_pressed(egui::Key::Num6),
            ]
        });
        for (pressed, tool) in tools.iter().zip([Tool::Select, Tool::Move, Tool::Rotate, Tool::Scale, Tool::Mesh, Tool::Weights]) {
            if *pressed {
                self.tool = tool;
            }
        }
    }

    /// Keep the window title honest and remember the window size.
    fn remember_window(&mut self, ctx: &egui::Context) {
        let rect = ctx.screen_rect();
        if rect.width() > 1.0 && rect.height() > 1.0 {
            self.settings.window = Some([rect.width(), rect.height()]);
        }
        // A window restored from a bigger monitor hangs off this one, taking the
        // status bar and the bottom of the timeline with it. The monitor size alone
        // is not enough: what matters is where the window was placed.
        if !self.size_checked {
            let outer = ctx.input(|i| i.viewport().outer_rect);
            let monitor = ctx.input(|i| i.viewport().monitor_size);
            if let (Some(outer), Some(monitor)) = (outer, monitor) {
                self.size_checked = true;
                let chrome = (outer.height() - rect.height()).max(0.0);
                let available = (monitor.y - outer.min.y - chrome - 48.0).max(400.0);
                if rect.height() > available {
                    let target = egui::vec2(rect.width().min(monitor.x), available);
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target));
                    self.settings.window = Some([target.x, target.y]);
                    self.status = format!("window resized to {}×{} to fit the screen", target.x, target.y);
                }
            }
        }
        let title = self.title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    /// Files dropped on the window open like the File menu would open them.
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let paths: Vec<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !paths.is_empty() {
            self.handle_dropped(paths);
        }
    }

    /// Ask before throwing away unsaved edits when the window is closed.
    fn quit_prompt_window(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.should_block_close() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.quit_prompt = true;
        }
        if !self.quit_prompt {
            return;
        }
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(format!("{} has edits that are not on disk yet.", self.title().trim_start_matches('*')));
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        self.save_project(false);
                        if !self.dirty {
                            self.quit_prompt = false;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    if ui.button("Discard and quit").clicked() {
                        self.dirty = false;
                        self.quit_prompt = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button("Keep editing").clicked() {
                        self.quit_prompt = false;
                    }
                });
            });
    }

    fn menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("New demo rig").clicked() {
                        self.snapshot();
                        self.project = ops::demo_rig();
                        self.animation = "idle".into();
                        self.time = 0.0;
                        self.selection = None;
                        self.drop_textures();
                        self.refresh();
                        self.status = "new demo rig".into();
                        ui.close_menu();
                    }
                    if ui.button("New empty rig").clicked() {
                        self.snapshot();
                        self.project = Project::new("skeleton");
                        self.animation = String::new();
                        self.selection = None;
                        self.refresh();
                        self.status = "new empty rig".into();
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Open project…").clicked() {
                        self.open_project();
                        ui.close_menu();
                    }
                    ui.menu_button("Open recent", |ui| {
                        let recent = self.settings.recent.clone();
                        if recent.is_empty() {
                            ui.label(egui::RichText::new("nothing yet").weak());
                        }
                        for path in recent {
                            let missing = !std::path::Path::new(&path).is_file();
                            let label = egui::RichText::new(&path).color(if missing { egui::Color32::from_gray(120) } else { ui.visuals().text_color() });
                            if ui.add_enabled(!missing, egui::Button::new(label)).clicked() {
                                self.open_path(std::path::Path::new(&path));
                                ui.close_menu();
                            }
                        }
                    });
                    if ui.button("Use the project folder for images").clicked() {
                        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
                            self.image_dir = Some(dir.clone());
                            self.drop_textures();
                            self.refresh();
                            self.status = format!("images from {}", dir.display());
                        } else {
                            self.status = "save the project first, or drop an image on the window".into();
                        }
                        ui.close_menu();
                    }
                    if ui.button("Save").clicked() {
                        self.save_project(false);
                        ui.close_menu();
                    }
                    if ui.button("Save as…").clicked() {
                        self.save_project(true);
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Import skeleton JSON…").clicked() {
                        self.import_skeleton();
                        ui.close_menu();
                    }
                    if ui.button(format!("Export skeleton JSON ({SPINE_VERSION})…")).clicked() {
                        self.export_skeleton();
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Import atlas…").clicked() {
                        self.import_atlas();
                        ui.close_menu();
                    }
                    if ui.button("Pack atlas from regions").clicked() {
                        self.pack_atlas();
                        ui.close_menu();
                    }
                    if ui.button("Export atlas…").clicked() {
                        self.export_atlas();
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Set image folder…").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            self.image_dir = Some(dir);
                            self.drop_textures();
                        }
                        ui.close_menu();
                    }
                    if ui.button("Quit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("Edit", |ui| {
                    if ui.button("Undo  (Ctrl+Z)").clicked() {
                        self.undo();
                        ui.close_menu();
                    }
                    if ui.button("Redo  (Ctrl+Y)").clicked() {
                        self.redo();
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Copy  (Ctrl+C)").clicked() {
                        self.copy_selected();
                        ui.close_menu();
                    }
                    if ui.button("Paste  (Ctrl+V)").clicked() {
                        self.paste();
                        ui.close_menu();
                    }
                    if ui.button("Duplicate").clicked() {
                        self.duplicate_selected();
                        ui.close_menu();
                    }
                    if ui.button("Delete  (Del)").clicked() {
                        self.delete_selected();
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Key pose  (K)").clicked() {
                        self.key_pose();
                        ui.close_menu();
                    }
                    if ui.checkbox(&mut self.autokey, "Auto-key").clicked() {
                        ui.close_menu();
                    }
                });
                ui.menu_button("Animation", |ui| {
                    if ui.button("New animation").clicked() {
                        let name = format!("anim{}", self.project.animations.len() + 1);
                        self.new_animation(&name);
                        ui.close_menu();
                    }
                    if ui.button("Delete animation").clicked() {
                        self.delete_selected();
                        ui.close_menu();
                    }
                    ui.separator();
                    for name in self.project.animations.keys().cloned().collect::<Vec<_>>() {
                        if ui.selectable_label(self.animation == name, &name).clicked() {
                            self.animation = name;
                            self.time = 0.0;
                            self.refresh();
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("View", |ui| {
                    ui.checkbox(&mut self.show_bones, "Bones");
                    ui.checkbox(&mut self.show_images, "Images");
                    ui.checkbox(&mut self.show_mesh, "Meshes");
                    ui.checkbox(&mut self.show_weights, "Weights");
                    ui.checkbox(&mut self.show_ghost, "Ghosting");
                    ui.checkbox(&mut self.show_grid, "Grid");
                    ui.separator();
                    if ui.button("Reset camera  (F)").clicked() {
                        self.camera = crate::app::Camera { x: 0.0, y: 120.0, zoom: 1.6 };
                    }
                });
                ui.menu_button("Help", |ui| {
                    if ui.button("Keyboard shortcuts").clicked() {
                        self.show_help = true;
                        ui.close_menu();
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let where_ = self
                        .path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| format!("{} (never saved)", self.project.editor.name));
                    let marker = if self.dirty { " •" } else { "" };
                    ui.label(egui::RichText::new(format!("{where_}{marker}")).weak())
                        .on_hover_text(if self.dirty { "unsaved changes" } else { "no unsaved changes" });
                });
            });
        });
    }

    fn toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("|<").on_hover_text("first frame").clicked() {
                    self.time = 0.0;
                    self.refresh();
                }
                if ui.button("<|").on_hover_text("previous key (Shift+←)").clicked() {
                    self.step_key(false);
                }
                if ui.button("<").on_hover_text("previous frame (←)").clicked() {
                    self.step_frame(-1.0);
                }
                let play_label = if self.playing { "pause" } else { "play" };
                if ui.button(play_label).on_hover_text("Space").clicked() {
                    self.playing = !self.playing;
                }
                if ui.button(">").on_hover_text("next frame (→)").clicked() {
                    self.step_frame(1.0);
                }
                if ui.button("|>").on_hover_text("next key (Shift+→)").clicked() {
                    self.step_key(true);
                }
                if ui.button(">|").on_hover_text("last frame").clicked() {
                    self.time = self.pose.duration;
                    self.refresh();
                }
                ui.separator();
                let mut time = self.time;
                if ui.add(egui::DragValue::new(&mut time).speed(0.01).range(0.0..=self.pose.duration.max(0.001)).suffix(" s")).changed() {
                    self.time = time.max(0.0);
                    self.refresh();
                }
                ui.checkbox(&mut self.looped, "loop");
                ui.checkbox(&mut self.autokey, "auto-key");
                if !self.project.physics.is_empty() {
                    ui.checkbox(&mut self.simulate_physics, "physics").on_hover_text("simulate physics constraints while playing");
                }
                let mut speed = self.speed;
                if ui.add(egui::DragValue::new(&mut speed).speed(0.05).range(-4.0..=8.0).prefix("x")).changed() {
                    self.speed = speed;
                }
                ui.separator();
                ui.label("animation");
                let current = self.animation.clone();
                egui::ComboBox::from_id_salt("anim-pick").selected_text(if current.is_empty() { "—" } else { &current }).show_ui(ui, |ui| {
                    for name in self.project.animations.keys().cloned().collect::<Vec<_>>() {
                        if ui.selectable_label(self.animation == name, &name).clicked() {
                            self.animation = name;
                            self.time = 0.0;
                            self.refresh();
                        }
                    }
                });
                ui.separator();
                for (tool, label) in [
                    (Tool::Select, "select"),
                    (Tool::Move, "move"),
                    (Tool::Rotate, "rotate"),
                    (Tool::Scale, "scale"),
                    (Tool::Mesh, "mesh"),
                    (Tool::Weights, "weights"),
                ] {
                    if ui.selectable_label(self.tool == tool, label).clicked() {
                        self.tool = tool;
                    }
                }
                ui.separator();
                if ui.button("key pose").on_hover_text("K").clicked() {
                    self.key_pose();
                }
                if ui.add_enabled(!self.undo.is_empty(), egui::Button::new("undo")).clicked() {
                    self.undo();
                }
                if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("redo")).clicked() {
                    self.redo();
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(&self.status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let stats = ops::mesh_stats(&self.project);
                ui.label(
                    egui::RichText::new(format!(
                        "bones {} · slots {} · attachments {} · verts {} · tris {} · anims {} · {:.0} fps",
                        stats.bones, stats.slots, stats.attachments, stats.vertices, stats.triangles, stats.animations, self.fps()
                    ))
                    .weak(),
                );
                if !self.pose.events.is_empty() {
                    let names: Vec<&str> = self.pose.events.iter().map(|e| e.name.as_str()).collect();
                    ui.label(egui::RichText::new(format!("event: {}", names.join(", "))).color(Color32::from_rgb(240, 198, 116)));
                }
            });
        });
    }

    // --- tree ---------------------------------------------------------------
    fn tree_panel(&mut self, ui: &mut egui::Ui) {
        let mut selection = self.selection.clone();
        let mut add: Option<Selection> = None;
        let mut child_bone = false;
        ui.horizontal(|ui| {
            ui.heading("Rig");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("dup").clicked() {
                    self.duplicate_selected();
                }
                if ui.small_button("del").clicked() {
                    self.delete_selected();
                }
            });
        });
        egui::ScrollArea::vertical().id_salt("tree-scroll").show(ui, |ui| {
            ui.collapsing(format!("Bones ({})", self.project.bones.len()), |ui| {
                if ui.small_button("+ bone").clicked() {
                    add = Some(Selection::Bone(String::new()));
                }
                if ui.small_button("+ child").on_hover_text("a bone hanging off the selected one").clicked() {
                    child_bone = true;
                }
                for bone in &self.project.bones {
                    let selected = matches!(&selection, Some(Selection::Bone(n)) if n == &bone.name);
                    let label = match &bone.parent {
                        Some(parent) => format!("{}  ({parent})", bone.name),
                        None => bone.name.clone(),
                    };
                    if ui.selectable_label(selected, label).clicked() {
                        selection = Some(Selection::Bone(bone.name.clone()));
                    }
                }
            });
            ui.collapsing(format!("Slots ({})", self.project.slots.len()), |ui| {
                if ui.small_button("+ slot").clicked() {
                    add = Some(Selection::Slot(String::new()));
                }
                for slot in &self.project.slots {
                    let selected = matches!(&selection, Some(Selection::Slot(n)) if n == &slot.name);
                    let attachment = slot.attachment.clone().unwrap_or_else(|| "—".into());
                    if ui.selectable_label(selected, format!("{}  [{}]", slot.name, attachment)).clicked() {
                        selection = Some(Selection::Slot(slot.name.clone()));
                    }
                }
                if let Some(active) = selection.clone() {
                    if let Selection::Slot(slot_name) = active {
                        let attachments: Vec<String> = self
                            .project
                            .skins
                            .iter()
                            .filter_map(|s| s.attachments.get(&slot_name))
                            .flat_map(|g| g.keys().cloned())
                            .collect();
                        if !attachments.is_empty() {
                            ui.indent("atts", |ui| {
                                for att in attachments {
                                    let selected = matches!(&selection, Some(Selection::Attachment(s, a)) if s == &slot_name && a == &att);
                                    if ui.selectable_label(selected, format!("· {att}")).clicked() {
                                        selection = Some(Selection::Attachment(slot_name.clone(), att.clone()));
                                    }
                                }
                            });
                        }
                    }
                }
            });
            ui.collapsing(format!("Constraints ({})", self.project.ik.len() + self.project.transform.len() + self.project.path.len()), |ui| {
                if ui.small_button("+ ik").clicked() {
                    add = Some(Selection::Constraint(ConstraintKind::Ik, String::new()));
                }
                if ui.small_button("+ transform").clicked() {
                    add = Some(Selection::Constraint(ConstraintKind::Transform, String::new()));
                }
                if ui.small_button("+ path").clicked() {
                    add = Some(Selection::Constraint(ConstraintKind::Path, String::new()));
                }
                for c in &self.project.ik {
                    let selected = matches!(&selection, Some(Selection::Constraint(ConstraintKind::Ik, n)) if n == &c.name);
                    if ui.selectable_label(selected, format!("ik  {}", c.name)).clicked() {
                        selection = Some(Selection::Constraint(ConstraintKind::Ik, c.name.clone()));
                    }
                }
                for c in &self.project.transform {
                    let selected = matches!(&selection, Some(Selection::Constraint(ConstraintKind::Transform, n)) if n == &c.name);
                    if ui.selectable_label(selected, format!("transform  {}", c.name)).clicked() {
                        selection = Some(Selection::Constraint(ConstraintKind::Transform, c.name.clone()));
                    }
                }
                for c in &self.project.path {
                    let selected = matches!(&selection, Some(Selection::Constraint(ConstraintKind::Path, n)) if n == &c.name);
                    if ui.selectable_label(selected, format!("path  {}", c.name)).clicked() {
                        selection = Some(Selection::Constraint(ConstraintKind::Path, c.name.clone()));
                    }
                }
            });
            ui.collapsing(format!("Physics ({})", self.project.physics.len()), |ui| {
                if ui.small_button("+ physics").clicked() {
                    let name = ops::unique_name(self.project.physics.iter().map(|c| c.name.as_str()), "physics");
                    self.snapshot();
                    self.project.physics.push(rig2d_core::model::PhysicsData { name: name.clone(), ..Default::default() });
                    selection = Some(Selection::Physics(name));
                }
                for c in &self.project.physics {
                    let selected = matches!(&selection, Some(Selection::Physics(n)) if n == &c.name);
                    if ui.selectable_label(selected, format!("physics  {}", c.name)).clicked() {
                        selection = Some(Selection::Physics(c.name.clone()));
                    }
                }
            });
            ui.collapsing(format!("Skins ({})", self.project.skins.len()), |ui| {
                let mut activate: Option<String> = None;
                for skin in &self.project.skins {
                    let active = skin.name == self.project.editor.active_skin;
                    if ui.selectable_label(active, format!("{}  ({} slots)", skin.name, skin.attachments.len())).clicked() {
                        activate = Some(skin.name.clone());
                    }
                }
                if let Some(name) = activate {
                    self.snapshot();
                    self.project.editor.active_skin = name;
                    self.refresh();
                }
                if ui.small_button("+ skin").clicked() {
                    let name = ops::unique_name(self.project.skins.iter().map(|s| s.name.as_str()), "skin");
                    self.snapshot();
                    self.project.skins.push(Skin { name, ..Default::default() });
                }
            });
            ui.collapsing(format!("Animations ({})", self.project.animations.len()), |ui| {
                if ui.small_button("+ animation").clicked() {
                    let name = format!("anim{}", self.project.animations.len() + 1);
                    self.new_animation(&name);
                }
                for name in self.project.animations.keys().cloned().collect::<Vec<_>>() {
                    let selected = self.animation == name;
                    if ui.selectable_label(selected, &name).clicked() {
                        self.animation = name;
                        self.time = 0.0;
                        self.refresh();
                    }
                }
            });
        });
        if let Some(target) = add {
            self.create_object(target);
        }
        if child_bone {
            self.add_child_bone();
        }
        self.selection = selection;
    }

    fn create_object(&mut self, target: Selection) {
        self.snapshot();
        match target {
            Selection::Bone(_) => {
                let parent = self.selected_bone_name();
                let name = ops::add_bone(&mut self.project, "bone", parent.as_deref());
                self.selection = Some(Selection::Bone(name));
            }
            Selection::Slot(_) => {
                let bone = self.selected_bone_name().or_else(|| self.project.bones.first().map(|b| b.name.clone())).unwrap_or_default();
                let name = ops::add_slot(&mut self.project, "slot", &bone);
                self.selection = Some(Selection::Slot(name));
            }
            Selection::Constraint(kind, _) => {
                let name = match kind {
                    ConstraintKind::Ik => {
                        let name = ops::unique_name(self.project.ik.iter().map(|c| c.name.as_str()), "ik");
                        self.project.ik.push(rig2d_core::model::IkData { name: name.clone(), ..Default::default() });
                        name
                    }
                    ConstraintKind::Transform => {
                        let name = ops::unique_name(self.project.transform.iter().map(|c| c.name.as_str()), "transform");
                        self.project.transform.push(rig2d_core::model::TransformData { name: name.clone(), ..Default::default() });
                        name
                    }
                    ConstraintKind::Path => {
                        let name = ops::unique_name(self.project.path.iter().map(|c| c.name.as_str()), "path");
                        self.project.path.push(rig2d_core::model::PathData { name: name.clone(), ..Default::default() });
                        name
                    }
                };
                self.selection = Some(Selection::Constraint(kind, name));
            }
            other => self.selection = Some(other),
        }
        self.refresh();
    }

    fn rename_object(&mut self, selection: &Selection, new_name: &str) {
        if new_name.is_empty() {
            return;
        }
        self.snapshot();
        match selection {
            Selection::Bone(old) => {
                if let Some(bone) = self.project.bones.iter_mut().find(|b| &b.name == old) {
                    bone.name = new_name.to_string();
                }
                for b in self.project.bones.iter_mut() {
                    if b.parent.as_deref() == Some(old.as_str()) {
                        b.parent = Some(new_name.to_string());
                    }
                }
                for s in self.project.slots.iter_mut() {
                    if &s.bone == old {
                        s.bone = new_name.to_string();
                    }
                }
            }
            Selection::Slot(old) => {
                if let Some(slot) = self.project.slots.iter_mut().find(|s| &s.name == old) {
                    slot.name = new_name.to_string();
                }
                for skin in self.project.skins.iter_mut() {
                    if let Some(group) = skin.attachments.remove(old) {
                        skin.attachments.insert(new_name.to_string(), group);
                    }
                }
            }
            Selection::Animation(old) => {
                if let Some(anim) = self.project.animations.remove(old) {
                    self.project.animations.insert(new_name.to_string(), anim);
                }
                if self.animation == *old {
                    self.animation = new_name.to_string();
                }
            }
            _ => {}
        }
        self.status = format!("renamed to {new_name}");
        self.selection = None;
        self.refresh();
    }

    // --- inspector ----------------------------------------------------------
    fn inspector(&mut self, ui: &mut egui::Ui) {
        ui.heading("Inspector");
        ui.label(egui::RichText::new(self.selection.as_ref().map(|s| s.label()).unwrap_or_else(|| "nothing selected".into())).weak());
        ui.separator();
        egui::ScrollArea::vertical().id_salt("inspector-scroll").show(ui, |ui| match self.selection.clone() {
            Some(Selection::Bone(name)) => self.bone_inspector(ui, &name),
            Some(Selection::Slot(name)) => self.slot_inspector(ui, &name),
            Some(Selection::Attachment(slot, att)) => self.attachment_inspector(ui, &slot, &att),
            Some(Selection::Constraint(kind, name)) => self.constraint_inspector(ui, kind, &name),
            Some(Selection::Physics(name)) => self.physics_inspector(ui, &name),
            Some(Selection::Animation(name)) => {
                ui.label(format!("animation {name}"));
                let duration = self.project.animation_duration(&name);
                ui.label(format!("duration {duration:.3}s"));
                if ui.button("Key pose here").clicked() {
                    self.key_pose();
                }
            }
            None => {
                ui.label(egui::RichText::new("Drag in the viewport with the move / rotate / scale tools. 1-6 switch tools.").weak());
                ui.add_space(6.0);
                self.skeleton_inspector(ui);
            }
        });
        ui.separator();
        self.tool_options(ui);
    }

    fn bone_inspector(&mut self, ui: &mut egui::Ui, name: &str) {
        let Some(mut bone) = self.project.bones.iter().find(|b| b.name == name).cloned() else { return };
        let mut changed = false;
        egui::Grid::new("bone-grid").num_columns(2).spacing([6.0, 3.0]).show(ui, |ui| {
            ui.label("name");
            changed |= ui.text_edit_singleline(&mut bone.name).changed();
            ui.end_row();
            ui.label("parent");
            let current = bone.parent.clone().unwrap_or_else(|| "—".into());
            egui::ComboBox::from_id_salt("bone-parent").selected_text(current).show_ui(ui, |ui| {
                if ui.selectable_label(bone.parent.is_none(), "—").clicked() {
                    bone.parent = None;
                    changed = true;
                }
                for candidate in self.project.bones.iter().map(|b| b.name.clone()).collect::<Vec<_>>() {
                    if candidate == name {
                        continue;
                    }
                    let selected = bone.parent.as_deref() == Some(candidate.as_str());
                    if ui.selectable_label(selected, &candidate).clicked() {
                        bone.parent = Some(candidate);
                        changed = true;
                    }
                }
            });
            ui.end_row();
            let mut x = bone.x();
            let mut y = bone.y();
            let mut rotation = bone.rotation();
            let mut length = bone.length();
            let mut scale_x = bone.scale_x();
            let mut scale_y = bone.scale_y();
            let mut shear_x = bone.shear_x();
            let mut shear_y = bone.shear_y();
            ui.label("position");
            ui.horizontal(|ui| {
                changed |= ui.add(egui::DragValue::new(&mut x).speed(0.5).prefix("x ")).changed();
                changed |= ui.add(egui::DragValue::new(&mut y).speed(0.5).prefix("y ")).changed();
            });
            ui.end_row();
            ui.label("rotation");
            changed |= ui.add(egui::DragValue::new(&mut rotation).speed(0.5).suffix("°")).changed();
            ui.end_row();
            ui.label("scale");
            ui.horizontal(|ui| {
                changed |= ui.add(egui::DragValue::new(&mut scale_x).speed(0.01)).changed();
                changed |= ui.add(egui::DragValue::new(&mut scale_y).speed(0.01)).changed();
            });
            ui.end_row();
            ui.label("shear");
            ui.horizontal(|ui| {
                changed |= ui.add(egui::DragValue::new(&mut shear_x).speed(0.5)).changed();
                changed |= ui.add(egui::DragValue::new(&mut shear_y).speed(0.5)).changed();
            });
            ui.end_row();
            ui.label("length");
            changed |= ui.add(egui::DragValue::new(&mut length).speed(0.5)).changed();
            ui.end_row();
            if changed {
                bone.x = Some(x);
                bone.y = Some(y);
                bone.rotation = Some(rotation);
                bone.length = Some(length);
                bone.scale_x = Some(scale_x);
                bone.scale_y = Some(scale_y);
                bone.shear_x = Some(shear_x);
                bone.shear_y = Some(shear_y);
            }
        });
        let mut inherit_rotation = bone.inherit_rotation.unwrap_or(true);
        let mut inherit_scale = bone.inherit_scale.unwrap_or(true);
        let mut transform = bone.transform.clone().unwrap_or_else(|| "normal".into());
        let mut color = bone.color.clone().unwrap_or_default();
        ui.horizontal(|ui| {
            changed |= ui.checkbox(&mut inherit_rotation, "inherit rotation").changed();
        });
        ui.horizontal(|ui| {
            changed |= ui.checkbox(&mut inherit_scale, "inherit scale").changed();
        });
        ui.horizontal(|ui| {
            ui.label("transform");
            for mode in ["normal", "onlyTranslation", "noRotationOrReflection", "noScale", "noScaleOrReflection"] {
                if ui.selectable_label(transform == mode, mode).clicked() {
                    transform = mode.to_string();
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("tint");
            changed |= ui.text_edit_singleline(&mut color).changed();
            if !color.is_empty() {
                ui.label(egui::RichText::new("  ").background_color(color32(rig2d_core::parse_color(Some(&color)))));
            }
        });
        if changed {
            bone.inherit_rotation = Some(inherit_rotation);
            bone.inherit_scale = Some(inherit_scale);
            bone.transform = Some(transform);
            bone.color = if color.is_empty() { None } else { Some(color) };
            self.snapshot();
            if let Some(target) = self.project.bones.iter_mut().find(|b| b.name == name) {
                let new_name = bone.name.clone();
                *target = BoneData { name: new_name, ..bone };
            }
            if bone.name != name {
                // Renamed through the field: keep references pointing at the new name.
                self.rename_object(&Selection::Bone(name.to_string()), &bone.name);
            }
            self.refresh();
        }
        if ui.button("Key bone  (K)").clicked() {
            self.selection = Some(Selection::Bone(name.to_string()));
            self.key_pose();
        }
    }

    fn slot_inspector(&mut self, ui: &mut egui::Ui, name: &str) {
        let Some(mut slot) = self.project.slots.iter().find(|s| s.name == name).cloned() else { return };
        let mut changed = false;
        let mut color = slot.color.clone().unwrap_or_else(|| "ffffffff".into());
        let mut dark = slot.dark.clone().unwrap_or_default();
        let mut blend = slot.blend.clone().unwrap_or_else(|| "normal".into());
        let bones: Vec<String> = self.project.bones.iter().map(|b| b.name.clone()).collect();
        let attachments: Vec<String> = {
            let mut list: Vec<String> = Vec::new();
            for skin in &self.project.skins {
                if let Some(group) = skin.attachments.get(name) {
                    for key in group.keys() {
                        if !list.contains(key) {
                            list.push(key.clone());
                        }
                    }
                }
            }
            list
        };
        egui::Grid::new("slot-grid").num_columns(2).spacing([6.0, 3.0]).show(ui, |ui| {
            ui.label("name");
            changed |= ui.text_edit_singleline(&mut slot.name).changed();
            ui.end_row();
            ui.label("bone");
            egui::ComboBox::from_id_salt("slot-bone").selected_text(slot.bone.clone()).show_ui(ui, |ui| {
                for bone in &bones {
                    if ui.selectable_label(&slot.bone == bone, bone).clicked() {
                        slot.bone = bone.clone();
                        changed = true;
                    }
                }
            });
            ui.end_row();
            ui.label("attachment");
            let current = slot.attachment.clone().unwrap_or_else(|| "—".into());
            egui::ComboBox::from_id_salt("slot-att").selected_text(current).show_ui(ui, |ui| {
                if ui.selectable_label(slot.attachment.is_none(), "—").clicked() {
                    slot.attachment = None;
                    changed = true;
                }
                for att in &attachments {
                    if ui.selectable_label(slot.attachment.as_deref() == Some(att.as_str()), att).clicked() {
                        slot.attachment = Some(att.clone());
                        changed = true;
                    }
                }
            });
            ui.end_row();
            ui.label("color");
            ui.horizontal(|ui| {
                changed |= ui.text_edit_singleline(&mut color).changed();
                ui.label(egui::RichText::new("  ").background_color(color32(rig2d_core::parse_color(Some(&color)))));
            });
            ui.end_row();
            ui.label("dark");
            ui.horizontal(|ui| {
                changed |= ui.text_edit_singleline(&mut dark).changed();
                if !dark.is_empty() {
                    ui.label(egui::RichText::new("  ").background_color(color32(rig2d_core::parse_color(Some(&dark)))));
                }
            });
            ui.end_row();
            ui.label("blend");
            egui::ComboBox::from_id_salt("slot-blend").selected_text(blend.clone()).show_ui(ui, |ui| {
                for mode in ["normal", "additive", "multiply", "screen"] {
                    if ui.selectable_label(blend == mode, mode).clicked() {
                        blend = mode.to_string();
                        changed = true;
                    }
                }
            });
            ui.end_row();
        });
        if changed {
            self.snapshot();
            let mut updated = slot.clone();
            updated.color = Some(color);
            updated.dark = if dark.is_empty() { None } else { Some(dark) };
            updated.blend = Some(blend);
            if let Some(target) = self.project.slots.iter_mut().find(|s| s.name == name) {
                let rename = updated.name != name;
                *target = SlotData { ..updated.clone() };
                if rename {
                    for skin in self.project.skins.iter_mut() {
                        if let Some(group) = skin.attachments.remove(name) {
                            skin.attachments.insert(updated.name.clone(), group);
                        }
                    }
                }
            }
            self.selection = Some(Selection::Slot(updated.name));
            self.refresh();
        }
        ui.horizontal(|ui| {
            if ui.button("raise").clicked() {
                self.move_draw_order(name, -1);
            }
            if ui.button("lower").clicked() {
                self.move_draw_order(name, 1);
            }
            if ui.button("key slot  (K)").clicked() {
                self.selection = Some(Selection::Slot(name.to_string()));
                self.key_pose();
            }
        });
        ui.separator();
        ui.label(egui::RichText::new("new attachment").weak());
        ui.horizontal_wrapped(|ui| {
            for (label, kind) in [
                ("region", AttachmentKind::Region),
                ("mesh", AttachmentKind::Mesh),
                ("path", AttachmentKind::Path),
                ("bbox", AttachmentKind::Boundingbox),
                ("point", AttachmentKind::Point),
                ("clipping", AttachmentKind::Clipping),
            ] {
                if ui.small_button(format!("+ {label}")).clicked() {
                    self.new_attachment(name, kind);
                }
            }
        });
    }

    fn attachment_inspector(&mut self, ui: &mut egui::Ui, slot: &str, name: &str) {
        let Some(original) = self
            .project
            .skins
            .iter()
            .find_map(|s| s.attachments.get(slot).and_then(|g| g.get(name)))
            .cloned()
        else {
            ui.label("attachment not found");
            return;
        };
        let mut att = original.clone();
        let mut changed = false;
        egui::Grid::new("att-grid").num_columns(2).spacing([6.0, 3.0]).show(ui, |ui| {
            ui.label("type");
            let kind = att.kind();
            egui::ComboBox::from_id_salt("att-kind").selected_text(format!("{kind:?}")).show_ui(ui, |ui| {
                for candidate in [
                    AttachmentKind::Region,
                    AttachmentKind::Mesh,
                    AttachmentKind::Weightedmesh,
                    AttachmentKind::Linkedmesh,
                    AttachmentKind::Boundingbox,
                    AttachmentKind::Path,
                    AttachmentKind::Point,
                    AttachmentKind::Clipping,
                ] {
                    if ui.selectable_label(kind == candidate, format!("{candidate:?}")).clicked() {
                        att.kind = Some(candidate);
                        changed = true;
                    }
                }
            });
            ui.end_row();
            ui.label("path");
            let mut path = att.path.clone().unwrap_or_default();
            if ui.text_edit_singleline(&mut path).changed() {
                att.path = if path.is_empty() { None } else { Some(path) };
                changed = true;
            }
            ui.end_row();
            if att.kind() == AttachmentKind::Path {
                ui.label("closed");
                let mut closed = att.closed.unwrap_or(false);
                if ui.checkbox(&mut closed, "").changed() {
                    att.closed = Some(closed);
                    changed = true;
                }
                ui.end_row();
                ui.label("points");
                ui.label(format!("{} ({} segments)", ops::path_vertex_count(&att), att.lengths.as_ref().map(|l| l.len()).unwrap_or(0)));
                ui.end_row();
            }
            for (label, field) in [("x", 0usize), ("y", 1), ("rotation", 2), ("scaleX", 3), ("scaleY", 4), ("width", 5), ("height", 6)] {
                ui.label(label);
                let mut value = match field {
                    0 => att.x(),
                    1 => att.y(),
                    2 => att.rotation(),
                    3 => att.scale_x(),
                    4 => att.scale_y(),
                    5 => att.width(),
                    _ => att.height(),
                };
                if ui.add(egui::DragValue::new(&mut value).speed(0.5)).changed() {
                    match field {
                        0 => att.x = Some(value),
                        1 => att.y = Some(value),
                        2 => att.rotation = Some(value),
                        3 => att.scale_x = Some(value),
                        4 => att.scale_y = Some(value),
                        5 => att.width = Some(value),
                        _ => att.height = Some(value),
                    }
                    changed = true;
                }
                ui.end_row();
            }
        });
        if changed {
            self.snapshot();
            if let Some(target) = self.attachment_mut(slot, name) {
                *target = att;
                // A path's segment lengths are derived: keep them in step with the
                // points, and with the closing segment when it is closed.
                ops::normalize_path_lengths(target);
            }
            self.refresh();
        }
        let weighted = original.is_weighted();
        let vertex_count = ops::mesh_vertex_count(&original);
        ui.label(format!(
            "vertices {vertex_count} · triangles {} · {}",
            original.triangles.as_ref().map(|t| t.len() / 3).unwrap_or(0),
            if weighted { "weighted" } else { "unweighted" }
        ));
        ui.horizontal_wrapped(|ui| {
            let is_region = matches!(original.kind(), AttachmentKind::Region);
            if ui.add_enabled(is_region, egui::Button::new("region → mesh")).clicked() {
                self.region_to_mesh(slot, name);
            }
            if ui.add_enabled(is_region, egui::Button::new("region → path")).clicked() {
                self.snapshot();
                if let Some(att) = self.attachment_mut(slot, name) {
                    ops::region_to_path(att);
                    self.status = format!("{name}: region → closed path");
                }
                self.tool = Tool::Mesh;
                self.refresh();
            }
            if ui.add_enabled(original.vertices.is_some(), egui::Button::new("auto-bind")).clicked() {
                self.auto_bind(slot, name);
            }
            if ui.add_enabled(original.vertices.is_some(), egui::Button::new("triangulate")).clicked() {
                self.triangulate(slot, name);
            }
            if ui.add_enabled(weighted, egui::Button::new("weights tool")).clicked() {
                self.tool = Tool::Weights;
                self.brush.bone = self.brush_bone.clone();
            }
            if ui.add_enabled(vertex_count > 0, egui::Button::new("mesh tool")).clicked() {
                self.tool = Tool::Mesh;
            }
            if ui.add_enabled(weighted, egui::Button::new("normalize")).clicked() {
                self.weight_op(WeightOp::Normalize);
            }
            if ui.add_enabled(weighted, egui::Button::new("limit 4")).clicked() {
                self.weight_op(WeightOp::Limit);
            }
            if ui.add_enabled(weighted, egui::Button::new("smooth")).clicked() {
                self.weight_op(WeightOp::Smooth);
            }
            if ui.add_enabled(weighted, egui::Button::new("clear weights")).clicked() {
                self.weight_op(WeightOp::Clear);
            }
        });
        if ui.button("key deform  (K)").clicked() {
            self.selection = Some(Selection::Attachment(slot.to_string(), name.to_string()));
            self.key_pose();
        }
    }

    fn constraint_inspector(&mut self, ui: &mut egui::Ui, kind: ConstraintKind, name: &str) {
        let bones: Vec<String> = self.project.bones.iter().map(|b| b.name.clone()).collect();
        let slots: Vec<String> = self.project.slots.iter().map(|s| s.name.clone()).collect();
        let mut changed = false;
        match kind {
            ConstraintKind::Ik => {
                let Some(mut data) = self.project.ik.iter().find(|c| c.name == name).cloned() else { return };
                let mut bone_list = data.bones.join(", ");
                egui::Grid::new("ik-grid").num_columns(2).spacing([6.0, 3.0]).show(ui, |ui| {
                    ui.label("name");
                    changed |= ui.text_edit_singleline(&mut data.name).changed();
                    ui.end_row();
                    ui.label("bones (in order)");
                    if ui.text_edit_singleline(&mut bone_list).changed() {
                        data.bones = bone_list.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                        changed = true;
                    }
                    ui.end_row();
                    ui.label("target");
                    egui::ComboBox::from_id_salt("ik-target").selected_text(data.target.clone()).show_ui(ui, |ui| {
                        for bone in &bones {
                            if ui.selectable_label(&data.target == bone, bone).clicked() {
                                data.target = bone.clone();
                                changed = true;
                            }
                        }
                    });
                    ui.end_row();
                    let mut mix = data.mix.unwrap_or(1.0);
                    let mut softness = data.softness.unwrap_or(0.0);
                    let mut compress = data.compress.unwrap_or(0.0);
                    let mut stretch = data.stretch.unwrap_or(0.0);
                    let mut bend = data.bend_positive.unwrap_or(true);
                    ui.label("mix");
                    changed |= ui.add(egui::Slider::new(&mut mix, 0.0..=1.0)).changed();
                    ui.end_row();
                    ui.label("softness");
                    changed |= ui.add(egui::Slider::new(&mut softness, 0.0..=1.0)).changed();
                    ui.end_row();
                    ui.label("compress");
                    changed |= ui.add(egui::Slider::new(&mut compress, 0.0..=1.0)).changed();
                    ui.end_row();
                    ui.label("stretch");
                    changed |= ui.add(egui::Slider::new(&mut stretch, 0.0..=1.0)).changed();
                    ui.end_row();
                    ui.label("bend");
                    changed |= ui.checkbox(&mut bend, "bend positive").changed();
                    ui.end_row();
                    if changed {
                        data.mix = Some(mix);
                        data.softness = Some(softness);
                        data.compress = Some(compress);
                        data.stretch = Some(stretch);
                        data.bend_positive = Some(bend);
                    }
                });
                let mut order = data.order.unwrap_or(0);
                ui.horizontal(|ui| {
                    ui.label("order");
                    if ui.add(egui::DragValue::new(&mut order)).changed() {
                        data.order = Some(order);
                        changed = true;
                    }
                });
                if changed {
                    self.snapshot();
                    if let Some(target) = self.project.ik.iter_mut().find(|c| c.name == name) {
                        *target = data;
                    }
                    self.refresh();
                }
            }
            ConstraintKind::Transform => {
                let Some(mut data) = self.project.transform.iter().find(|c| c.name == name).cloned() else { return };
                let mut bone_list = data.bones.join(", ");
                egui::Grid::new("tf-grid").num_columns(2).spacing([6.0, 3.0]).show(ui, |ui| {
                    ui.label("name");
                    changed |= ui.text_edit_singleline(&mut data.name).changed();
                    ui.end_row();
                    ui.label("bones");
                    if ui.text_edit_singleline(&mut bone_list).changed() {
                        data.bones = bone_list.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                        changed = true;
                    }
                    ui.end_row();
                    ui.label("target");
                    egui::ComboBox::from_id_salt("tf-target").selected_text(data.target.clone()).show_ui(ui, |ui| {
                        for bone in &bones {
                            if ui.selectable_label(&data.target == bone, bone).clicked() {
                                data.target = bone.clone();
                                changed = true;
                            }
                        }
                    });
                    ui.end_row();
                    for (label, field) in [("rotate mix", 0usize), ("translate mix", 1), ("scale mix", 2), ("shear mix", 3)] {
                        ui.label(label);
                        let mut value = match field {
                            0 => data.rotate_mix.unwrap_or(0.0),
                            1 => data.translate_mix.unwrap_or(0.0),
                            2 => data.scale_mix.unwrap_or(0.0),
                            _ => data.shear_mix.unwrap_or(0.0),
                        };
                        if ui.add(egui::Slider::new(&mut value, 0.0..=1.0)).changed() {
                            match field {
                                0 => data.rotate_mix = Some(value),
                                1 => data.translate_mix = Some(value),
                                2 => data.scale_mix = Some(value),
                                _ => data.shear_mix = Some(value),
                            }
                            changed = true;
                        }
                        ui.end_row();
                    }
                });
                let mut relative = data.relative.unwrap_or(false);
                let mut local = data.local.unwrap_or(false);
                let mut uniform = data.uniform.unwrap_or(false);
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut relative, "relative").changed();
                    changed |= ui.checkbox(&mut local, "local").changed();
                    changed |= ui.checkbox(&mut uniform, "uniform").changed();
                });
                if changed {
                    data.relative = Some(relative);
                    data.local = Some(local);
                    data.uniform = Some(uniform);
                    self.snapshot();
                    if let Some(target) = self.project.transform.iter_mut().find(|c| c.name == name) {
                        *target = data;
                    }
                    self.refresh();
                }
            }
            ConstraintKind::Path => {
                let Some(mut data) = self.project.path.iter().find(|c| c.name == name).cloned() else { return };
                let mut bone_list = data.bones.join(", ");
                egui::Grid::new("path-grid").num_columns(2).spacing([6.0, 3.0]).show(ui, |ui| {
                    ui.label("name");
                    changed |= ui.text_edit_singleline(&mut data.name).changed();
                    ui.end_row();
                    ui.label("bones");
                    if ui.text_edit_singleline(&mut bone_list).changed() {
                        data.bones = bone_list.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                        changed = true;
                    }
                    ui.end_row();
                    ui.label("target slot");
                    egui::ComboBox::from_id_salt("path-target").selected_text(data.target.clone()).show_ui(ui, |ui| {
                        for slot in &slots {
                            if ui.selectable_label(&data.target == slot, slot).clicked() {
                                data.target = slot.clone();
                                changed = true;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("position");
                    let mut position = data.position.unwrap_or(0.0);
                    if ui.add(egui::DragValue::new(&mut position).speed(0.5)).changed() {
                        data.position = Some(position);
                        changed = true;
                    }
                    ui.end_row();
                    ui.label("spacing");
                    let mut spacing = data.spacing.unwrap_or(0.0);
                    if ui.add(egui::DragValue::new(&mut spacing).speed(0.5)).changed() {
                        data.spacing = Some(spacing);
                        changed = true;
                    }
                    ui.end_row();
                });
                for (label, values, current, setter) in [
                    ("position mode", vec!["fixed", "percent"], data.position_mode.clone(), 0usize),
                    ("spacing mode", vec!["length", "fixed", "percent"], data.spacing_mode.clone(), 1),
                    ("rotate mode", vec!["tangent", "chain", "chainScale"], data.rotate_mode.clone(), 2),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        let current = current.unwrap_or_else(|| values[0].to_string());
                        for value in values {
                            if ui.selectable_label(current == value, value).clicked() {
                                match setter {
                                    0 => data.position_mode = Some(value.to_string()),
                                    1 => data.spacing_mode = Some(value.to_string()),
                                    _ => data.rotate_mode = Some(value.to_string()),
                                }
                                changed = true;
                            }
                        }
                    });
                }
                if changed {
                    self.snapshot();
                    if let Some(target) = self.project.path.iter_mut().find(|c| c.name == name) {
                        *target = data;
                    }
                    self.refresh();
                }
            }
        }
    }

    /// Project-wide settings, shown when nothing is selected. `fps` matters: every
    /// key is quantized to that grid.
    fn skeleton_inspector(&mut self, ui: &mut egui::Ui) {
        let mut header = self.project.skeleton.clone();
        let mut spine = header.spine.clone().unwrap_or_default();
        let mut images = header.images.clone().unwrap_or_default();
        let mut changed = false;
        egui::Grid::new("skeleton-grid").num_columns(2).spacing([6.0, 3.0]).show(ui, |ui| {
            ui.label("spine");
            if ui.text_edit_singleline(&mut spine).changed() {
                header.spine = Some(spine.clone());
                changed = true;
            }
            ui.end_row();
            ui.label("fps");
            let mut fps = header.fps.unwrap_or(30.0);
            if ui.add(egui::DragValue::new(&mut fps).speed(0.5).range(1.0..=240.0)).changed() {
                header.fps = Some(fps);
                changed = true;
            }
            ui.end_row();
            for (label, value) in [("x", &mut header.x), ("y", &mut header.y), ("width", &mut header.width), ("height", &mut header.height)] {
                ui.label(label);
                changed |= ui.add(egui::DragValue::new(value).speed(1.0)).changed();
                ui.end_row();
            }
            ui.label("images");
            if ui.text_edit_singleline(&mut images).changed() {
                header.images = if images.is_empty() { None } else { Some(images.clone()) };
                changed = true;
            }
            ui.end_row();
        });
        ui.label(egui::RichText::new(format!("{} bones · {} slots · {} skins · {} animations", self.project.bones.len(), self.project.slots.len(), self.project.skins.len(), self.project.animations.len())).weak());
        if self.animation.is_empty() {
            ui.label(egui::RichText::new("no animation selected").weak());
        } else {
            ui.label(format!("{}: {:.3}s", self.animation, self.project.animation_duration(&self.animation)));
        }
        if changed {
            self.snapshot();
            self.project.skeleton = header;
            self.refresh();
        }
    }

    fn physics_inspector(&mut self, ui: &mut egui::Ui, name: &str) {
        let Some(mut data) = self.project.physics.iter().find(|c| c.name == name).cloned() else { return };
        let mut changed = false;
        let mut bone_text = data.bone.clone().unwrap_or_default();
        egui::Grid::new("phys-grid").num_columns(2).spacing([6.0, 3.0]).show(ui, |ui| {
            ui.label("name");
            changed |= ui.text_edit_singleline(&mut data.name).changed();
            ui.end_row();
            ui.label("bone");
            if ui.text_edit_singleline(&mut bone_text).changed() {
                let t = bone_text.trim().to_string();
                data.bone = if t.is_empty() { None } else { Some(t) };
                changed = true;
            }
            ui.end_row();
            // Channel weights (0..1): which of the bone's channels the constraint drives.
            for (label, field) in [("x", 0usize), ("y", 1), ("rotate", 2), ("scaleX", 3), ("shearX", 4)] {
                ui.label(label);
                let mut value = match field {
                    0 => data.x,
                    1 => data.y,
                    2 => data.rotate,
                    3 => data.scale_x,
                    _ => data.shear_x,
                }
                .unwrap_or(0.0);
                if ui.add(egui::DragValue::new(&mut value).speed(0.1).range(0.0..=1.0)).changed() {
                    match field {
                        0 => data.x = Some(value),
                        1 => data.y = Some(value),
                        2 => data.rotate = Some(value),
                        3 => data.scale_x = Some(value),
                        _ => data.shear_x = Some(value),
                    }
                    changed = true;
                }
                ui.end_row();
            }
            for (label, field) in [
                ("mix", 0usize),
                ("inertia", 1),
                ("strength", 2),
                ("damping", 3),
                ("gravity", 4),
                ("wind", 5),
                ("mass", 6),
                ("limit", 7),
                ("fps", 8),
            ] {
                ui.label(label);
                let mut value = match field {
                    0 => data.mix,
                    1 => data.inertia,
                    2 => data.strength,
                    3 => data.damping,
                    4 => data.gravity,
                    5 => data.wind,
                    6 => data.mass,
                    7 => data.limit,
                    _ => data.fps.map(|v| v as f64),
                }
                .unwrap_or(match field {
                    1 | 3 | 6 => 1.0,
                    2 => 100.0,
                    7 => 5000.0,
                    8 => 60.0,
                    _ => 0.0,
                });
                if ui.add(egui::DragValue::new(&mut value).speed(0.05)).changed() {
                    match field {
                        0 => data.mix = Some(value),
                        1 => data.inertia = Some(value),
                        2 => data.strength = Some(value),
                        3 => data.damping = Some(value),
                        4 => data.gravity = Some(value),
                        5 => data.wind = Some(value),
                        6 => data.mass = Some(value),
                        7 => data.limit = Some(value),
                        _ => data.fps = Some(value.max(1.0).round() as i32),
                    }
                    changed = true;
                }
                ui.end_row();
            }
        });
        let mut order = data.order.unwrap_or(0);
        ui.horizontal(|ui| {
            ui.label("order");
            if ui.add(egui::DragValue::new(&mut order)).changed() {
                data.order = Some(order);
                changed = true;
            }
            if ui.button("key physics  (K)").clicked() {
                self.selection = Some(Selection::Physics(name.to_string()));
                self.key_pose();
            }
        });
        if !data.extra.is_empty() {
            ui.label(egui::RichText::new(format!("{} unrecognised field(s) preserved on export", data.extra.len())).weak());
        }
        ui.label(egui::RichText::new("gravity and wind are multiplied by the skeleton referenceScale (default 100)").weak());
        if changed {
            self.snapshot();
            if let Some(target) = self.project.physics.iter_mut().find(|c| c.name == name) {
                *target = data;
            }
            self.refresh();
        }
    }

    fn tool_options(&mut self, ui: &mut egui::Ui) {        ui.heading("Tools");
        if self.tool == Tool::Weights {
            let bones: Vec<String> = self.project.bones.iter().map(|b| b.name.clone()).collect();
            egui::ComboBox::from_id_salt("brush-bone").selected_text(self.brush_bone.clone()).show_ui(ui, |ui| {
                for bone in &bones {
                    if ui.selectable_label(&self.brush_bone == bone, bone).clicked() {
                        self.brush_bone = bone.clone();
                    }
                }
            });
            ui.add(egui::Slider::new(&mut self.brush.radius, 4.0..=400.0).text("radius"));
            ui.add(egui::Slider::new(&mut self.brush.strength, 0.0..=1.0).text("strength"));
            ui.horizontal(|ui| {
                for (mode, label) in [(BrushMode::Add, "add"), (BrushMode::Replace, "replace"), (BrushMode::Remove, "remove")] {
                    if ui.selectable_label(self.brush.mode == mode, label).clicked() {
                        self.brush.mode = mode;
                    }
                }
            });
            self.brush.bone = self.brush_bone.clone();
        }
        if self.tool == Tool::Mesh {
            ui.label("drag a vertex to move it");
            ui.label("Q: add a vertex at the cursor");
            ui.label("W: delete the vertex under the cursor");
            let mut add = ui.button("add vertex here").clicked();
            let mut remove = ui.button("delete last vertex").clicked();
            if let Some(Selection::Attachment(slot, att)) = self.selection.clone() {
                let mat = self.selected_bone_mat();
                if add {
                    self.snapshot();
                    let (cx, cy) = (self.camera.x, self.camera.y);
                    if let (Some(mat), Some(attachment)) = (mat, self.attachment_mut(&slot, &att)) {
                        ops::add_mesh_vertex(&mat, attachment, cx, cy);
                    }
                    self.refresh();
                }
                if remove {
                    self.snapshot();
                    if let Some(attachment) = self.attachment_mut(&slot, &att) {
                        let count = ops::mesh_vertex_count(attachment);
                        if count > 0 {
                            ops::delete_mesh_vertex(attachment, count - 1);
                        }
                    }
                    self.refresh();
                }
            }
            let _ = (&mut add, &mut remove);
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("image folder…").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.image_dir = Some(dir);
                    self.drop_textures();
                }
            }
            if ui.button("reload images").clicked() {
                self.drop_textures();
            }
        });
        if let Some(atlas) = &self.project.editor.atlas {
            ui.label(format!("atlas: {} pages, {} regions", atlas.pages.len(), atlas.regions.len()));
            for page in &atlas.pages {
                ui.label(egui::RichText::new(format!("  {} {}×{}", page.file, page.width, page.height)).weak());
            }
        } else {
            ui.label(egui::RichText::new("no atlas loaded").weak());
        }
        ui.separator();
        ui.label("pack options");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut self.pack.max_width).speed(1.0).prefix("w "));
            ui.add(egui::DragValue::new(&mut self.pack.max_height).speed(1.0).prefix("h "));
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.pack.rotation, "rotate");
            ui.checkbox(&mut self.pack.pot, "POT");
            ui.checkbox(&mut self.pack.square, "square");
        });
    }

    fn selected_bone_mat(&self) -> Option<rig2d_core::runtime::Mat> {
        let name = self.selected_bone_name()?;
        let index = self.pose.bone_index(&name)?;
        Some(self.pose.bones[index].mat)
    }

    // --- timeline -----------------------------------------------------------
    fn timeline_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.selectable_label(self.timeline_tab == TimelineTab::Dopesheet, "Dopesheet").clicked() {
                self.timeline_tab = TimelineTab::Dopesheet;
            }
            if ui.selectable_label(self.timeline_tab == TimelineTab::Graph, "Graph").clicked() {
                self.timeline_tab = TimelineTab::Graph;
            }
            ui.separator();
            ui.label(format!("t {:.3}s / {:.3}s", self.time, self.pose.duration));
            ui.separator();
            for (label, mode) in [("auto", CurveMode::Auto), ("flat", CurveMode::Flat), ("stepped", CurveMode::Stepped), ("linear", CurveMode::Linear)] {
                if ui.button(label).on_hover_text("curve of the selected channel").clicked() {
                    set_curve_mode(self, mode);
                }
            }
            ui.separator();
            if let Some((label, _, _)) = &self.selected_key {
                if ui.button("delete key").clicked() {
                    let label = label.clone();
                    let index = self.selected_key.as_ref().map(|k| k.1).unwrap_or(0);
                    self.delete_key(&label, index);
                }
            }
            if let Some((_, _, time)) = &self.selected_key {
                let mut time = *time;
                ui.label("key time");
                if ui.add(egui::DragValue::new(&mut time).speed(1.0 / self.fps())).changed() {
                    let label = self.selected_key.as_ref().map(|k| k.0.clone()).unwrap_or_default();
                    let index = self.selected_key.as_ref().map(|k| k.1).unwrap_or(0);
                    self.move_key(&label, index, time);
                }
            }
        });
        let rows = self.rows();
        match self.timeline_tab {
            TimelineTab::Dopesheet => self.dopesheet(ui, &rows),
            TimelineTab::Graph => self.graph(ui, &rows),
        }
    }

    pub fn rows(&self) -> Vec<Row> {
        let Some(anim) = self.project.animations.get(&self.animation) else { return Vec::new() };
        keys::animation_channels(anim)
            .into_iter()
            .map(|c| Row {
                label: c.label.clone(),
                props: c.props.clone(),
                times: (0..c.keys.len()).map(|i| c.keys.time_at(i)).collect(),
            })
            .collect()
    }

    fn with_channel_keys<R>(&mut self, label: &str, f: impl FnOnce(&mut KeysMut<'_>) -> R) -> Option<R> {
        let (kind, channel, owner, sub) = {
            let anim = self.project.animations.get(&self.animation)?;
            let c = keys::animation_channels(anim).into_iter().find(|c| c.label == label)?;
            (c.kind, c.channel, c.owner.clone(), c.sub.clone())
        };
        let anim = self.project.animations.get_mut(&self.animation)?;
        let mut handle = keys::channel_keys_mut(anim, kind, channel, &owner, sub.as_deref())?;
        let out = f(&mut handle);
        Some(out)
    }

    pub fn delete_key(&mut self, label: &str, index: usize) {
        self.snapshot();
        let label = label.to_string();
        let removed = self.with_channel_keys(&label, |keys| keys.delete(index)).unwrap_or(false);
        if removed {
            self.selected_key = None;
            self.status = format!("deleted key from {label}");
            self.refresh();
        } else {
            self.undo.pop();
        }
    }

    pub fn move_key(&mut self, label: &str, index: usize, time: f64) {
        let fps = self.fps();
        let label = label.to_string();
        let from = self
            .rows()
            .into_iter()
            .find(|r| r.label == label)
            .and_then(|r| r.times.get(index).copied());
        let Some(from) = from else { return };
        let moved = self.with_channel_keys(&label, |keys| keys.move_time(from, time, fps)).unwrap_or(false);
        if moved {
            self.selected_key = Some((label.clone(), index, keys::quantize(time.max(0.0), fps)));
            self.status = format!("moved key to {:.3}s", keys::quantize(time, fps));
            self.refresh();
        }
    }

    fn canvas(&self, ui: &mut egui::Ui, height: f32) -> (Rect, egui::Response) {
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height.max(40.0)), Sense::click_and_drag())
    }

    fn dopesheet(&mut self, ui: &mut egui::Ui, rows: &[Row]) {
        // Scroll only when the channels do not fit; otherwise the canvas fills the
        // panel so its background is uniform rather than stopping short of the edge.
        egui::ScrollArea::vertical().id_salt("dopesheet-scroll").show(ui, |ui| {
            let needed = RULER_H + rows.len() as f32 * ROW_H + 8.0;
            let height = ui.available_height().max(needed);
            self.dopesheet_canvas(ui, rows, height);
        });
    }

    fn dopesheet_canvas(&mut self, ui: &mut egui::Ui, rows: &[Row], height: f32) {
        let (rect, response) = self.canvas(ui, height);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_gray(28));
        let duration = self.pose.duration.max(0.001);
        let plot = Rect::from_min_max(Pos2::new(rect.left() + HEADER_W, rect.top() + RULER_H), Pos2::new(rect.right() - 4.0, rect.bottom() - 4.0));
        let x_of = |t: f64| plot.left() + (t / duration) as f32 * plot.width();
        let t_of = |x: f32| (((x - plot.left()) / plot.width().max(1.0)) as f64 * duration).clamp(0.0, duration);

        // Ruler with frame ticks.
        let step = (duration / 20.0).max(1.0 / self.fps());
        let mut t = 0.0;
        while t <= duration {
            let x = x_of(t);
            painter.line_segment([Pos2::new(x, plot.top() - 5.0), Pos2::new(x, plot.bottom())], Stroke::new(1.0_f32, Color32::from_gray(48)));
            painter.text(Pos2::new(x + 2.0, rect.top() + 2.0), Align2::LEFT_TOP, format!("{t:.2}"), FontId::proportional(10.0), Color32::from_gray(140));
            t += step;
        }

        let mut clicked_key: Option<(String, usize, f64)> = None;
        for (r, row) in rows.iter().enumerate() {
            let y = plot.top() + r as f32 * ROW_H;
            let row_rect = Rect::from_min_max(Pos2::new(rect.left(), y), Pos2::new(rect.right(), y + ROW_H));
            if r % 2 == 1 {
                painter.rect_filled(row_rect, 0.0, Color32::from_gray(32));
            }
            let selected_row = self.selected_key.as_ref().is_some_and(|(label, _, _)| label == &row.label);
            let color = if selected_row { Color32::from_gray(220) } else { Color32::from_gray(160) };
            painter.text(Pos2::new(rect.left() + 6.0, y + ROW_H / 2.0), Align2::LEFT_CENTER, &row.label, FontId::proportional(11.0), color);
            for (i, time) in row.times.iter().enumerate() {
                let x = x_of(*time);
                let center = Pos2::new(x, y + ROW_H / 2.0);
                let is_selected = self.selected_key.as_ref().is_some_and(|(l, idx, _)| l == &row.label && *idx == i);
                let fill = if is_selected { Color32::from_rgb(255, 220, 120) } else { Color32::from_rgb(120, 200, 255) };
                painter.add(Shape::convex_polygon(
                    vec![
                        center + Vec2::new(0.0, -5.0),
                        center + Vec2::new(5.0, 0.0),
                        center + Vec2::new(0.0, 5.0),
                        center + Vec2::new(-5.0, 0.0),
                    ],
                    fill,
                    Stroke::NONE,
                ));
            }
        }

        // Playhead.
        let playhead_x = x_of(self.time);
        painter.line_segment([Pos2::new(playhead_x, plot.top() - RULER_H), Pos2::new(playhead_x, plot.bottom())], Stroke::new(1.0_f32, Color32::from_rgb(255, 120, 120)));

        // Interaction.
        if let Some(pointer) = response.interact_pointer_pos() {
            if response.clicked() || response.drag_started() {
                let mut hit = None;
                for row in rows {
                    for (i, time) in row.times.iter().enumerate() {
                        if (x_of(*time) - pointer.x).abs() <= 6.0 && pointer.y >= plot.top() + rows.iter().position(|r| r.label == row.label).unwrap_or(0) as f32 * ROW_H && pointer.y <= plot.top() + (rows.iter().position(|r| r.label == row.label).unwrap_or(0) as f32 + 1.0) * ROW_H {
                            hit = Some((row.label.clone(), i, *time));
                        }
                    }
                }
                match hit {
                    Some(key) => clicked_key = Some(key),
                    None if pointer.y < plot.top() => {
                        self.time = t_of(pointer.x);
                        self.refresh();
                    }
                    None => {}
                }
            }
            if response.dragged() {
                if let Some((label, index, _)) = self.selected_key.clone() {
                    let time = t_of(pointer.x);
                    self.move_key(&label, index, time);
                }
            }
        }
        if let Some((label, index, time)) = clicked_key {
            self.selected_key = Some((label, index, time));
        }
    }

    fn graph(&mut self, ui: &mut egui::Ui, rows: &[Row]) {
        ui.horizontal(|ui| {
            ui.label("channel");
            let current = self.graph_channel.clone().unwrap_or_default();
            egui::ComboBox::from_id_salt("graph-channel").selected_text(if current.is_empty() { "—".to_string() } else { current.clone() }).show_ui(ui, |ui| {
                for row in rows {
                    if ui.selectable_label(self.graph_channel.as_deref() == Some(row.label.as_str()), &row.label).clicked() {
                        self.graph_channel = Some(row.label.clone());
                        self.graph_prop = 0;
                    }
                }
            });
            if let Some(row) = rows.iter().find(|r| Some(r.label.as_str()) == self.graph_channel.as_deref()) {
                for (i, prop) in row.props.iter().enumerate() {
                    if ui.selectable_label(self.graph_prop == i, *prop).clicked() {
                        self.graph_prop = i;
                    }
                }
            }
        });
        let width = ui.available_width();
        let (rect, response) = self.canvas(ui, ui.available_height().max(150.0));
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_gray(26));
        let _ = width;
        let Some(label) = self.graph_channel.clone() else {
            painter.text(rect.center(), Align2::CENTER_CENTER, "select a channel", FontId::proportional(12.0), Color32::from_gray(120));
            return;
        };
        let Some(anim) = self.project.animations.get(&self.animation) else { return };
        let Some(channel) = keys::animation_channels(anim).into_iter().find(|c| c.label == label) else { return };
        let prop = channel.props.get(self.graph_prop).copied().unwrap_or("angle").to_string();
        let count = channel.keys.len();
        let values: Vec<(f64, f64, Option<rig2d_core::curve::Curve>)> = (0..count)
            .map(|i| (channel.keys.time_at(i), channel.keys.value_at(i, &prop).unwrap_or(0.0), channel.keys.curve_at(i).cloned()))
            .collect();
        drop(channel);
        if values.is_empty() {
            painter.text(rect.center(), Align2::CENTER_CENTER, "no numeric keys on this channel", FontId::proportional(12.0), Color32::from_gray(120));
            return;
        }
        let duration = self.pose.duration.max(0.001);
        let min = values.iter().map(|v| v.1).fold(f64::INFINITY, f64::min);
        let max = values.iter().map(|v| v.1).fold(f64::NEG_INFINITY, f64::max);
        let span = (max - min).max(1e-3);
        let plot = rect.shrink(14.0);
        let x_of = |t: f64| plot.left() + (t / duration) as f32 * plot.width();
        let t_of = |x: f32| (((x - plot.left()) / plot.width().max(1.0)) as f64 * duration).clamp(0.0, duration);
        let y_of = |v: f64| plot.bottom() - ((v - min) / span) as f32 * plot.height();
        let v_of = |y: f32| min + ((plot.bottom() - y) / plot.height().max(1.0)) as f64 * span;

        // Curve, sampled per segment with the very same easing the engine uses.
        for i in 0..values.len().saturating_sub(1) {
            let (t0, v0, curve) = values[i].clone();
            let (t1, v1, _) = values[i + 1].clone();
            let mut points = Vec::new();
            for k in 0..=24 {
                let pct = k as f64 / 24.0;
                let factor = rig2d_core::curve::segment_factor(curve.as_ref(), pct);
                let t = t0 + (t1 - t0) * pct;
                let v = v0 + (v1 - v0) * factor;
                points.push(Pos2::new(x_of(t), y_of(v)));
            }
            painter.add(Shape::line(points, Stroke::new(1.5_f32, Color32::from_rgb(120, 200, 255))));
        }
        for (t, v, _) in &values {
            let center = Pos2::new(x_of(*t), y_of(*v));
            painter.rect_filled(Rect::from_center_size(center, Vec2::splat(6.0)), 1.0, Color32::from_rgb(255, 220, 120));
        }
        let playhead = x_of(self.time);
        painter.line_segment([Pos2::new(playhead, plot.top()), Pos2::new(playhead, plot.bottom())], Stroke::new(1.0_f32, Color32::from_rgb(255, 120, 120)));
        painter.text(Pos2::new(plot.left(), plot.top() - 2.0), Align2::LEFT_BOTTOM, format!("{prop}  {min:.2} … {max:.2}"), FontId::proportional(11.0), Color32::from_gray(150));

        // Bezier handles of the selected key's outgoing segment.
        let selected_index = self
            .selected_key
            .as_ref()
            .filter(|(selected, _, _)| selected == &label)
            .map(|(_, index, _)| *index);
        let mut handles: Option<(usize, [f64; 4], (f64, f64), (f64, f64))> = None;
        if let Some(index) = selected_index {
            if index + 1 < values.len() {
                let (t0, v0, curve) = values[index].clone();
                let (t1, v1, _) = values[index + 1].clone();
                if (t1 - t0).abs() > 1e-9 && (v1 - v0).abs() > 1e-9 {
                    let control = match curve {
                        Some(rig2d_core::curve::Curve::Bezier(c)) => c,
                        _ => [1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0],
                    };
                    let points = [
                        Pos2::new(x_of(t0 + control[0] * (t1 - t0)), y_of(v0 + control[1] * (v1 - v0))),
                        Pos2::new(x_of(t0 + control[2] * (t1 - t0)), y_of(v0 + control[3] * (v1 - v0))),
                    ];
                    let anchors = [Pos2::new(x_of(t0), y_of(v0)), Pos2::new(x_of(t1), y_of(v1))];
                    for i in 0..2 {
                        painter.line_segment([anchors[i], points[i]], Stroke::new(1.0_f32, Color32::from_rgb(200, 160, 90)));
                        painter.circle_filled(points[i], 4.0, Color32::from_rgb(255, 200, 120));
                    }
                    handles = Some((index, control, (t0, v0), (t1, v1)));
                }
            }
        }
        if let (Some((index, control, (t0, v0), (t1, v1))), Some(pointer)) = (handles, response.interact_pointer_pos()) {
            if response.drag_started() {
                for (i, point) in [
                    Pos2::new(x_of(t0 + control[0] * (t1 - t0)), y_of(v0 + control[1] * (v1 - v0))),
                    Pos2::new(x_of(t0 + control[2] * (t1 - t0)), y_of(v0 + control[3] * (v1 - v0))),
                ]
                .iter()
                .enumerate()
                {
                    if point.distance(pointer) < 12.0 {
                        self.graph_handle = Some(i);
                    }
                }
            }
            if let Some(which) = self.graph_handle {
                let nx = ((pointer.x - x_of(t0)) / (x_of(t1) - x_of(t0))).clamp(0.0, 1.0) as f64;
                let ny = ((pointer.y - y_of(v0)) / (y_of(v1) - y_of(v0))) as f64;
                let mut updated = control;
                updated[which * 2] = ops::round_to(nx, 4);
                updated[which * 2 + 1] = ops::round_to(ny.clamp(-4.0, 4.0), 4);
                let label = label.clone();
                let _ = self.with_channel_keys(&label, |keys| {
                    keys.set_curve_at(index, Some(rig2d_core::curve::Curve::Bezier(updated)))
                });
                self.status = format!("handle {which} → {:?}", ops::round_to(nx, 3));
                self.refresh();
            }
        }
        if response.drag_stopped() {
            self.graph_handle = None;
        }

        // Drag a key: time from x, value from y.
        if response.dragged() && self.graph_handle.is_none() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let near = values
                    .iter()
                    .enumerate()
                    .min_by(|a, b| {
                        let da = (x_of(a.1 .0) - pointer.x).abs() + (y_of(a.1 .1) - pointer.y).abs();
                        let db = (x_of(b.1 .0) - pointer.x).abs() + (y_of(b.1 .1) - pointer.y).abs();
                        da.total_cmp(&db)
                    })
                    .map(|(i, _)| i);
                if let Some(index) = near {
                    let new_time = t_of(pointer.x);
                    let new_value = v_of(pointer.y);
                    let fps = self.fps();
                    let label = label.clone();
                    let prop = prop.clone();
                    let _ = self.with_channel_keys(&label, |keys| {
                        keys.set_value(index, &prop, ops::round_to(new_value, 4));
                        keys.move_time(values[index].0, new_time, fps);
                    });
                    self.selected_key = Some((label.clone(), index, keys::quantize(new_time, fps)));
                    self.refresh();
                }
            }
        }
        if response.clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                if pointer.y < plot.top() {
                    self.time = t_of(pointer.x);
                    self.refresh();
                } else {
                    let near = values
                        .iter()
                        .enumerate()
                        .min_by(|a, b| (x_of(a.1 .0) - pointer.x).abs().total_cmp(&(x_of(b.1 .0) - pointer.x).abs()))
                        .map(|(i, _)| i);
                    if let Some(index) = near {
                        self.selected_key = Some((label.clone(), index, values[index].0));
                    }
                }
            }
        }
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        if !self.show_help {
            return;
        }
        egui::Window::new("Keyboard shortcuts").open(&mut self.show_help).show(ctx, |ui| {
            for (keys, what) in [
                ("Space", "play / pause"),
                ("← / →", "previous / next frame"),
                ("Shift + ← / →", "previous / next key"),
                ("K", "key the live pose into the animation"),
                ("Ctrl + Z / Y", "undo / redo"),
                ("Ctrl + S", "save project"),
                ("Delete", "delete selection (or the selected key)"),
                ("1 … 6", "select / move / rotate / scale / mesh / weights tool"),
                ("F", "reset the camera"),
                ("Esc", "clear the selection"),
                ("mouse wheel", "zoom about the cursor"),
                ("middle / right drag", "pan the view"),
                ("[ / ]", "weights brush size"),
            ] {
                ui.horizontal(|ui| {
                    ui.monospace(keys);
                    ui.label(what);
                });
            }
            ui.separator();
            ui.label(format!("core: rig2d-core {SPINE_VERSION} format support"));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, Rect, Vec2};

    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 900.0))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.ui(ctx));
    }

    fn key_event(key: egui::Key, pressed: bool) -> Event {
        Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::default() }
    }

    /// A path attachment can be created from a region, then edited point by point.
    #[test]
    fn path_points_are_editable_in_the_viewport() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        app.selection = Some(Selection::Attachment("torso".into(), "torso".into()));
        app.snapshot();
        if let Some(att) = app.attachment_mut("torso", "torso") {
            ops::region_to_path(att);
        }
        app.tool = Tool::Mesh;
        app.refresh();
        let attachment = |app: &App| {
            app.project
                .skin(None)
                .and_then(|s| s.attachments.get("torso"))
                .and_then(|g| g.get("torso"))
                .cloned()
        };
        let points = |app: &App| attachment(app).map(|a| ops::path_vertex_count(&a)).unwrap_or(0);
        let lengths = |app: &App| attachment(app).and_then(|a| a.lengths.clone()).unwrap_or_default();
        assert_eq!(points(&app), 4, "a region becomes a four point path");
        assert_eq!(lengths(&app).len(), 4, "closed: one length per point");

        // Q adds a point at the cursor, W removes it.
        let cursor = Pos2::new(700.0, 400.0);
        frame(&mut app, &ctx, vec![Event::PointerMoved(cursor)]);
        frame(&mut app, &ctx, vec![key_event(egui::Key::Q, true)]);
        frame(&mut app, &ctx, vec![key_event(egui::Key::Q, false)]);
        assert_eq!(points(&app), 5);
        assert_eq!(lengths(&app).len(), 5);
        let before_drag = attachment(&app).unwrap().vertices.unwrap();

        // egui only calls it a drag on the second movement frame, so keep the first
        // steps small enough that the grab still lands on the point.
        frame(&mut app, &ctx, vec![Event::PointerMoved(cursor), press(cursor, true)]);
        for step in 1..=5 {
            frame(&mut app, &ctx, vec![Event::PointerMoved(cursor + Vec2::new(4.0 * step as f32, 2.0 * step as f32))]);
        }
        frame(&mut app, &ctx, vec![press(cursor + Vec2::new(20.0, 10.0), false)]);
        let after_drag = attachment(&app).unwrap().vertices.unwrap();
        assert_ne!(after_drag, before_drag, "the drag moved a path point");
        assert_eq!(after_drag.len(), before_drag.len(), "and did not add or drop one");
        app.undo();
        assert_eq!(attachment(&app).unwrap().vertices.unwrap(), before_drag, "undo restored the path");

        frame(&mut app, &ctx, vec![Event::PointerMoved(cursor)]);
        frame(&mut app, &ctx, vec![key_event(egui::Key::W, true)]);
        frame(&mut app, &ctx, vec![key_event(egui::Key::W, false)]);
        assert_eq!(points(&app), 4, "W deletes the point under the cursor");
        assert_eq!(lengths(&app).len(), 4);
    }

    fn press(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() }
    }

    /// Drive every panel and tool combination headlessly: this is what catches
    /// panics in the drawing code without needing a window.
    #[test]
    fn every_panel_and_tool_renders() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        app.animation = "walk".into();
        let selections = [
            None,
            Some(Selection::Bone("hip".into())),
            Some(Selection::Slot("torso".into())),
            Some(Selection::Attachment("torso".into(), "torso".into())),
            Some(Selection::Attachment("torso".into(), "torso".into())),
            Some(Selection::Constraint(ConstraintKind::Ik, "missing".into())),
            Some(Selection::Animation("walk".into())),
        ];
        for tool in [Tool::Select, Tool::Move, Tool::Rotate, Tool::Scale, Tool::Mesh, Tool::Weights] {
            app.tool = tool;
            for (i, selection) in selections.iter().enumerate() {
                app.selection = selection.clone();
                app.timeline_tab = if i % 2 == 0 { TimelineTab::Dopesheet } else { TimelineTab::Graph };
                app.graph_channel = app.rows().first().map(|r| r.label.clone());
                app.show_help = i == 3;
                app.show_weights = i % 2 == 0;
                app.show_ghost = i % 3 == 0;
                app.playing = i == 5;
                frame(&mut app, &ctx, Vec::new());
            }
        }
        assert_eq!(app.pose.bones.len(), 12);
        assert!(app.pose.geometries.len() == 11);
    }

    /// The atlas path really loads the page image and draws regions from it.
    #[test]
    fn atlas_pages_are_loaded_and_used() {
        use rig2d_core::model::{AtlasFile, AtlasPage, AtlasRegion};
        let ctx = egui::Context::default();
        let dir = std::env::temp_dir().join("rig2d-atlas-test");
        std::fs::create_dir_all(&dir).unwrap();
        let mut page = image::RgbaImage::new(8, 8);
        for pixel in page.pixels_mut() {
            *pixel = image::Rgba([10, 200, 30, 255]);
        }
        page.save(dir.join("sheet.png")).unwrap();

        let mut app = App::base();
        app.image_dir = Some(dir);
        app.show_images = true;
        app.project.editor.atlas = Some(AtlasFile {
            pages: vec![AtlasPage { file: "sheet.png".into(), width: 8.0, height: 8.0, ..Default::default() }],
            regions: vec![AtlasRegion {
                name: "torso".into(),
                page: Some("sheet.png".into()),
                x: 0.0,
                y: 0.0,
                w: 8.0,
                h: 8.0,
                index: -1,
                ..Default::default()
            }],
            ..Default::default()
        });
        app.selection = Some(Selection::Attachment("torso".into(), "torso".into()));
        frame(&mut app, &ctx, Vec::new());
        assert!(app.textures.get("atlas:sheet.png").is_some_and(|t| t.is_some()), "the page texture decoded");
        // Second frame reuses the cache instead of reloading.
        frame(&mut app, &ctx, Vec::new());
        assert!(app.textures.get("atlas:sheet.png").is_some_and(|t| t.is_some()));
        assert!(app.region_uv_for_path("torso").is_some(), "and the region maps into the page");
    }

    /// Dropped files open exactly like the File menu, and the dirty flag, title and
    /// remembered paths follow.
    #[test]
    fn dropped_files_open_and_edits_mark_the_session_dirty() {
        let ctx = egui::Context::default();
        let dir = std::env::temp_dir().join("rig2d-drop-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let project = dir.join("dropped.json");
        std::fs::write(
            &project,
            r#"{"skeleton":{"spine":"4.2.43"},"bones":[{"name":"root"},{"name":"arm","parent":"root","length":20}],
                "slots":[],"skins":[{"name":"default","attachments":{}}],"animations":{}}"#,
        )
        .unwrap();
        let atlas = dir.join("sheet.atlas");
        std::fs::write(
            &atlas,
            "sheet.png\nsize: 8,8\nformat: RGBA8888\nfilter: Linear,Linear\nrepeat: none\nplain\n  rotate: false\n  xy: 0, 0\n  size: 4, 4\n  orig: 4, 4\n  offset: 0, 0\n  index: -1\n",
        )
        .unwrap();
        let png = dir.join("sheet.png");
        image::RgbaImage::new(4, 4).save(&png).unwrap();

        let mut app = App::with_settings(crate::settings::Settings::default());
        assert!(!app.dirty);
        assert!(!app.should_block_close(), "nothing to lose yet");

        app.handle_dropped(vec![project.clone()]);
        assert_eq!(app.project.bones.len(), 2, "the dropped skeleton opened");
        assert_eq!(app.path.as_deref(), Some(project.as_path()));
        assert!(!app.dirty, "opening a file is not an edit");
        assert!(app.title().contains("dropped.json") && !app.title().starts_with('*'));
        assert_eq!(app.settings.recent.first().map(|p| p.ends_with("dropped.json")), Some(true), "remembered for the recent list");

        // An edit marks the session dirty, the title says so, and closing is held back.
        app.snapshot();
        assert!(app.dirty);
        assert!(app.title().starts_with('*'));
        assert!(app.should_block_close());
        app.quit_prompt = true;
        assert!(!app.should_block_close(), "the prompt is up, so the close goes through");
        frame(&mut app, &ctx, Vec::new());
        app.quit_prompt = false;

        app.handle_dropped(vec![atlas.clone()]);
        assert_eq!(app.project.editor.atlas.as_ref().map(|a| a.regions.len()), Some(1), "the dropped atlas loaded");
        assert_eq!(app.settings.last_atlas.as_deref(), Some(atlas.to_string_lossy().as_ref()), "and is remembered for the next session");
        app.handle_dropped(vec![png.clone()]);
        assert_eq!(app.image_dir.as_deref(), Some(dir.as_path()), "dropping an image points the editor at its folder");

        // Unknown files report instead of failing silently, and a frame still draws.
        let bogus = dir.join("notes.txt");
        std::fs::write(&bogus, "hello").unwrap();
        app.handle_dropped(vec![bogus]);
        assert!(app.status.contains("cannot open"), "status: {}", app.status);
        frame(&mut app, &ctx, Vec::new());

        // What the app writes out carries the session back.
        let saved = app.settings_snapshot();
        assert_eq!(saved.last_project.as_deref(), Some(project.to_string_lossy().as_ref()));
        assert_eq!(saved.image_dir.as_deref(), Some(dir.to_string_lossy().as_ref()));
        let path = dir.join("settings.json");
        saved.save_to(&path).unwrap();
        assert_eq!(crate::settings::Settings::load_from(&path), saved);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The app can author bones and attachments and run the weights tools.
    #[test]
    fn the_app_authors_bones_attachments_and_weights() {
        use rig2d_core::model::AttachmentKind;
        let mut app = App::base();
        let attachment = |app: &App, slot: &str, name: &str| {
            app.project.skin(None).and_then(|s| s.attachments.get(slot)).and_then(|g| g.get(name)).cloned()
        };

        // A bone hanging off the selected one.
        app.selection = Some(Selection::Bone("torso".into()));
        let bones = app.project.bones.len();
        app.add_child_bone();
        assert_eq!(app.project.bones.len(), bones + 1);
        let child = app.project.bones.last().unwrap();
        assert_eq!(child.parent.as_deref(), Some("torso"));
        assert!(matches!(app.selection, Some(Selection::Bone(_))), "the new bone is selected");
        assert!(app.dirty, "authoring marks the session dirty");

        // Every attachment kind can be created in a slot and is selected afterwards.
        app.selection = Some(Selection::Slot("torso".into()));
        for kind in [
            AttachmentKind::Region,
            AttachmentKind::Mesh,
            AttachmentKind::Path,
            AttachmentKind::Boundingbox,
            AttachmentKind::Point,
            AttachmentKind::Clipping,
        ] {
            app.new_attachment("torso", kind);
            let Some(Selection::Attachment(slot, name)) = app.selection.clone() else {
                panic!("the new attachment should be selected, got {:?}", app.selection);
            };
            assert_eq!(slot, "torso");
            let att = attachment(&app, &slot, &name).expect("attachment written");
            assert_eq!(att.kind(), kind, "{kind:?} round trip");
        }

        // Weights tools on a bound mesh: every step keeps the sum at 1 until cleared.
        app.selection = Some(Selection::Attachment("torso".into(), "torso".into()));
        app.region_to_mesh("torso", "torso");
        app.auto_bind("torso", "torso");
        assert!(attachment(&app, "torso", "torso").unwrap().is_weighted(), "auto-bind weighted it");
        for op in [WeightOp::Normalize, WeightOp::Limit, WeightOp::Smooth] {
            app.weight_op(op);
            let att = attachment(&app, "torso", "torso").unwrap();
            assert!(att.is_weighted(), "{op:?} keeps it weighted");
            for refs in rig2d_core::ops::parse_weight_groups(&att) {
                let sum: f64 = refs.iter().map(|r| r.weight).sum();
                assert!((sum - 1.0).abs() < 1e-4, "{op:?} left a vertex summing to {sum}");
            }
        }
        app.weight_op(WeightOp::Clear);
        let att = attachment(&app, "torso", "torso").unwrap();
        assert!(!att.is_weighted(), "clear weights turns it back into a plain mesh");
        assert!(att.uvs.is_some() && att.triangles.is_some(), "and keeps its shape");

        // Undo walks the whole sequence back to the untouched demo rig.
        let steps = app.undo.len();
        assert!(steps >= 4, "authoring is undoable, {steps} steps on the stack");
        for _ in 0..steps {
            app.undo();
        }
        assert!(app.undo.is_empty());
        assert_eq!(
            attachment(&app, "torso", "torso").unwrap().kind(),
            AttachmentKind::Region,
            "undo restored the original region"
        );
        assert_eq!(app.project.bones.len(), bones, "and dropped the authored bone");
    }

    /// The mesh tool's keys really add and delete vertices at the cursor.
    #[test]
    fn mesh_keys_add_and_delete_vertices() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        app.region_to_mesh("torso", "torso");
        app.selection = Some(Selection::Attachment("torso".into(), "torso".into()));
        app.tool = Tool::Mesh;
        let count = |app: &App| {
            app.project
                .skin(None)
                .and_then(|s| s.attachments.get("torso"))
                .and_then(|g| g.get("torso"))
                .map(ops::mesh_vertex_count)
                .unwrap_or(0)
        };
        assert_eq!(count(&app), 4, "a region converts to a quad");
        let cursor = Pos2::new(700.0, 400.0);
        let key = |k: egui::Key, pressed: bool| Event::Key {
            key: k,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::default(),
        };
        frame(&mut app, &ctx, vec![Event::PointerMoved(cursor)]);
        frame(&mut app, &ctx, vec![key(egui::Key::Q, true)]);
        frame(&mut app, &ctx, vec![key(egui::Key::Q, false)]);
        assert_eq!(count(&app), 5, "Q adds a vertex at the cursor");
        assert!(app.status.contains("added vertex"), "status: {}", app.status);

        frame(&mut app, &ctx, vec![key(egui::Key::W, true)]);
        frame(&mut app, &ctx, vec![key(egui::Key::W, false)]);
        assert_eq!(count(&app), 4, "W deletes the vertex under the cursor");
        assert!(app.status.contains("deleted vertex"), "status: {}", app.status);
    }

    /// A click and a drag through the viewport must resolve a selection and a drag
    /// without panicking — the paths that touch every editing helper.
    #[test]
    fn pointer_input_selects_and_drags() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        app.selection = None;
        app.animation = "walk".into();
        frame(&mut app, &ctx, Vec::new());
        let center = Pos2::new(700.0, 400.0);
        let press = |pos: Pos2, pressed: bool| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        };
        // Clicking never panics, whatever it lands on.
        frame(&mut app, &ctx, vec![Event::PointerMoved(center), press(center, true)]);
        frame(&mut app, &ctx, vec![press(center, false)]);

        // A drag grabs the bone under the cursor (or the selection) and moves it.
        app.selection = Some(Selection::Bone("torso".into()));
        app.tool = Tool::Move;
        let pose_of = |app: &App| app.project.bones.iter().map(|b| (b.x(), b.y())).collect::<Vec<_>>();
        let before = pose_of(&app);
        let undo_before = app.undo.len();
        frame(&mut app, &ctx, vec![Event::PointerMoved(center), press(center, true)]);
        for step in 1..=4 {
            frame(&mut app, &ctx, vec![Event::PointerMoved(center + Vec2::new(8.0 * step as f32, 5.0 * step as f32))]);
        }
        frame(&mut app, &ctx, vec![press(center + Vec2::new(32.0, 20.0), false)]);
        assert!(app.undo.len() > undo_before, "the drag snapshotted for undo");
        assert!(app.drag.is_none(), "the drag ended");
        assert_ne!(pose_of(&app), before, "the drag moved a bone");

        // And undo puts it back.
        app.undo();
        assert_eq!(pose_of(&app), before, "undo restored the pose");
    }
}
