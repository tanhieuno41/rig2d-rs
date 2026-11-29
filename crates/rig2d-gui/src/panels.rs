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



/// A section header with a count and its row actions on the right.
fn header(ui: &mut egui::Ui, name: &str, count: usize, actions: impl FnOnce(&mut egui::Ui)) {
    // The actions sit on the right of a narrow column; without a bound the
    // right-to-left layout starts past the panel and paints outside the window.
    let width = ui.available_width().min(ui.max_rect().width()).max(80.0);
    ui.horizontal(|ui| {
        ui.set_max_width(width);
        ui.label(egui::RichText::new(format!("{name} ({count})")).color(crate::theme::TEXT_DIM).size(11.5).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| actions(ui));
    });
}

fn kind_label(kind: ConstraintKind) -> &'static str {
    match kind {
        ConstraintKind::Ik => "ik",
        ConstraintKind::Transform => "transform",
        ConstraintKind::Path => "path",
    }
}

/// The icon of each attachment kind, as the tree draws it.
fn attachment_icon(kind: rig2d_core::model::AttachmentKind) -> crate::icons::Icon {
    use rig2d_core::model::AttachmentKind as K;
    match kind {
        K::Region => crate::icons::Icon::Mesh,
        K::Mesh | K::Linkedmesh | K::Weightedmesh | K::Weightedlinkedmesh => crate::icons::Icon::Mesh,
        K::Path => crate::icons::Icon::Path,
        K::Boundingbox => crate::icons::Icon::BoundingBox,
        K::Point => crate::icons::Icon::Dot,
        K::Clipping => crate::icons::Icon::Clipping,
    }
}

/// A menu item with its hotkey printed on the right, like Spine's menus.
fn item(ui: &mut egui::Ui, label: &str, hotkey: &str) -> bool {
    let text = if hotkey.is_empty() { label.to_string() } else { format!("{label}  {hotkey}") };
    ui.button(text).clicked()
}

/// Icon for each tool button in the toolbar.
pub(crate) fn tool_icon(tool: Tool) -> crate::icons::Icon {
    match tool {
        Tool::Select => crate::icons::Icon::Dot,
        Tool::Move => crate::icons::Icon::Bone,
        Tool::Rotate => crate::icons::Icon::Curve,
        Tool::Scale => crate::icons::Icon::ZoomIn,
        Tool::Shear => crate::icons::Icon::Path,
        Tool::Pose => crate::icons::Icon::Weights,
        Tool::Create => crate::icons::Icon::Plus,
        Tool::Mesh => crate::icons::Icon::Mesh,
        Tool::Weights => crate::icons::Icon::Weights,
    }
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
        self.theme_once(ctx);
        self.remember_window(ctx);
        self.handle_dropped_files(ctx);
        self.advance(ctx);
        self.shortcuts(ctx);
        self.menu_bar(ctx);
        self.toolbar(ctx);
        // Top-level panels only: nesting `TopBottomPanel`s inside a `CentralPanel`
        // hands the inner one a clip rect that is offset from the real one, which
        // paints its contents twice — once in place and once outside the window.
        egui::SidePanel::right("panes")
            .exact_width(320.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(crate::theme::PANEL).inner_margin(egui::Margin::symmetric(4.0, 4.0)))
            .show(ctx, |ui| self.panes_column(ui));
        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::none().fill(crate::theme::CHROME).inner_margin(egui::Margin::symmetric(6.0, 2.0)))
            .show(ctx, |ui| self.status_bar(ui));
        egui::TopBottomPanel::bottom("timeline")
            .exact_height(250.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(crate::theme::PANEL).inner_margin(egui::Margin::symmetric(4.0, 2.0)))
            .show(ctx, |ui| {
                ui.set_max_width(ui.max_rect().width());
                self.timeline_panel(ui);
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(crate::theme::VIEW_BG))
            .show(ctx, |ui| {
                egui::TopBottomPanel::top("viewport-header")
                    .frame(egui::Frame::none().fill(crate::theme::CHROME).inner_margin(egui::Margin::symmetric(4.0, 1.0)))
                    .show_inside(ui, |ui| self.viewport_header(ui));
                self.viewport(ui);
            });
        self.help_window(ctx);
        self.quit_prompt_window(ctx);
        self.settings_window(ctx);
        self.packer_window(ctx);
        self.rename_window(ctx);
    }

    /// Install the Spine look once per context — the headless self-checks build
    /// their own `egui::Context`, so this cannot live in `App::new` alone.
    fn theme_once(&mut self, ctx: &egui::Context) {
        if self.themed {
            return;
        }
        self.themed = true;
        crate::theme::install(ctx);
    }

    fn viewport_header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Spine's tool strip: one icon button per tool, the active one lit.
            for tool in Tool::ALL {
                let active = self.tool == tool;
                if crate::icons::icon_button(ui, tool_icon(tool), &format!("{} ({})", tool.label(), tool.hotkey()), active).clicked() {
                    self.tool = tool;
                }
            }
            ui.separator();
            ui.label(egui::RichText::new(self.tool.label()).strong().color(crate::theme::ACCENT));
            ui.label(egui::RichText::new(self.tool.hint()).color(crate::theme::TEXT_DIM).size(11.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.set_max_width(ui.available_width());
                if ui.small_button("−").on_hover_text("zoom out").clicked() {
                    self.camera.zoom = (self.camera.zoom * 0.8).clamp(0.05, 40.0);
                }
                ui.add(egui::DragValue::new(&mut self.camera.zoom).speed(0.01).range(0.05..=40.0).fixed_decimals(2).prefix("x "));
                if ui.small_button("+").on_hover_text("zoom in").clicked() {
                    self.camera.zoom = (self.camera.zoom * 1.25).clamp(0.05, 40.0);
                }
                if ui.small_button("fit").on_hover_text("zoom to fit (ctrl+shift+F)").clicked() {
                    self.frame_all();
                }
                ui.separator();
                ui.checkbox(&mut self.show_grid, "grid");
                ui.checkbox(&mut self.show_mesh, "mesh");
                ui.checkbox(&mut self.show_ghost, "ghost");
                ui.menu_button("options", |ui| self.tool_options(ui));
            });
        });
    }

    /// Spine's dockable views: a tab strip of the panes available in this mode,
    /// then the body of the current one. Closing a view hides its tab; the Views
    /// menu brings it back.
    fn panes_column(&mut self, ui: &mut egui::Ui) {
        let list: Vec<crate::app::ViewPane> = if self.setup_mode {
            crate::app::ViewPane::SETUP.to_vec()
        } else {
            crate::app::ViewPane::ANIMATE.to_vec()
        };
        // The tab strip wraps instead of clipping: Spine's panes are narrow, and a
        // hidden tab would make a view unreachable except through the Views box.
        let mut switch: Option<crate::app::ViewPane> = None;
        let mut close: Option<crate::app::ViewPane> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            for pane in &list {
                if self.closed_panes.contains(pane) {
                    continue;
                }
                let active = self.pane == *pane;
                let label = egui::RichText::new(pane.label()).size(11.0);
                let label = if active { label.color(crate::theme::TEXT) } else { label.color(crate::theme::TEXT_DIM) };
                let fill = if active { crate::theme::ACCENT_SOFT } else { crate::theme::CONTROL };
                let response = ui.add(egui::Button::new(label).frame(active).fill(fill).min_size(egui::vec2(0.0, 17.0)));
                if response.clicked() {
                    switch = Some(*pane);
                }
                response.on_hover_text(pane.hotkey()).context_menu(|ui| {
                    if ui.button("Close view").clicked() {
                        close = Some(*pane);
                        ui.close_menu();
                    }
                });
            }
        });
        if let Some(pane) = switch {
            self.pane = pane;
        }
        if let Some(pane) = close {
            self.closed_panes.push(pane);
        }
        ui.separator();

        // Body and properties both scroll in place: the column must not grow with
        // either of them, or the viewport underneath changes size every frame.
        let total = ui.available_height();
        let body_h = (total * 0.58).max(80.0);
        let properties_h = (total - body_h - 8.0).max(60.0);
        egui::ScrollArea::vertical()
            .id_salt("pane-scroll")
            .max_height(body_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                match self.pane {
                    crate::app::ViewPane::Tree => self.tree_panel(ui),
                    crate::app::ViewPane::Weights => self.weights_view(ui),
                    crate::app::ViewPane::MeshTools => self.mesh_tools_view(ui),
                    crate::app::ViewPane::Skins => self.skins_view(ui),
                    crate::app::ViewPane::SlotColor => self.slot_color_view(ui),
                    crate::app::ViewPane::Outline => self.outline_view(ui),
                    crate::app::ViewPane::Metrics => self.metrics_view(ui),
                    crate::app::ViewPane::Ghosting => self.ghosting_view(ui),
                    crate::app::ViewPane::Animations => self.animations_view(ui),
                    crate::app::ViewPane::Preview => self.preview_view(ui),
                    crate::app::ViewPane::Playback => self.playback_view(ui),
                    crate::app::ViewPane::Audio => self.audio_view(ui),
                }
            });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("properties-scroll")
            .max_height(properties_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                self.inspector(ui);
            });
    }

    /// The inspector lives under the tree in Spine; it stays reachable from the
    /// tree view's properties strip.
    fn rename_window(&mut self, ctx: &egui::Context) {
        let Some((selection, mut buffer)) = self.rename_buffer.clone() else { return };
        let mut open = true;
        let mut close = false;
        egui::Window::new("Rename").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            ui.label(selection.label());
            let response = ui.text_edit_singleline(&mut buffer);
            response.request_focus();
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) || ui.button("Rename").clicked() {
                self.rename_object(&selection, &buffer);
                close = true;
            }
            if ui.button("Cancel").clicked() {
                close = true;
            }
            self.rename_buffer = Some((selection.clone(), buffer.clone()));
        });
        if close || !open {
            self.rename_buffer = None;
        }
    }
}

impl App {
    /// Spine's hotkeys, as listed in its own `hotkeys.txt`: tools on single
    /// letters, transport on D/A then Q/E/W/S/R/F, selection slots on the digits,
    /// modes on ctrl+TAB, views on alt+letter.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let pressed = |key: egui::Key| ctx.input(|i| i.key_pressed(key));
        let (ctrl, shift, alt) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift, i.modifiers.alt));

        // ctrl+TAB switches between the setup pose and animating.
        if ctrl && pressed(egui::Key::Tab) {
            self.toggle_mode();
            return;
        }
        // alt+letter reopens or focuses a view, alt+A/D/G/H/M/E/O/P/R/C/L/T/W.
        if alt {
            for (key, pane) in [
                (egui::Key::A, crate::app::ViewPane::Animations),
                (egui::Key::D, crate::app::ViewPane::Tree),
                (egui::Key::H, crate::app::ViewPane::Ghosting),
                (egui::Key::G, crate::app::ViewPane::Metrics),
                (egui::Key::M, crate::app::ViewPane::Metrics),
                (egui::Key::E, crate::app::ViewPane::MeshTools),
                (egui::Key::O, crate::app::ViewPane::Outline),
                (egui::Key::C, crate::app::ViewPane::SlotColor),
                (egui::Key::T, crate::app::ViewPane::Tree),
                (egui::Key::W, crate::app::ViewPane::Weights),
                (egui::Key::R, crate::app::ViewPane::Preview),
                (egui::Key::P, crate::app::ViewPane::Playback),
                (egui::Key::U, crate::app::ViewPane::Audio),
                (egui::Key::S, crate::app::ViewPane::Skins),
                (egui::Key::L, crate::app::ViewPane::Tree),
            ] {
                if pressed(key) {
                    self.closed_panes.retain(|p| *p != pane);
                    self.pane = pane;
                    return;
                }
            }
        }

        // Tool hotkeys: V translate, C rotate, X scale, Z shear, B pose, N create,
        // G weights, plus 1-9 for the whole list.
        for (key, tool) in [
            (egui::Key::V, Tool::Move),
            (egui::Key::C, Tool::Rotate),
            (egui::Key::X, Tool::Scale),
            (egui::Key::Z, Tool::Shear),
            (egui::Key::B, Tool::Pose),
            (egui::Key::N, Tool::Create),
            (egui::Key::G, Tool::Weights),
            (egui::Key::M, Tool::Mesh),
        ] {
            if !ctrl && !alt && pressed(key) {
                self.tool = tool;
                self.status = format!("{} tool", tool.label());
            }
        }
        for (key, tool) in [
            (egui::Key::Num1, Tool::Select),
            (egui::Key::Num2, Tool::Move),
            (egui::Key::Num3, Tool::Rotate),
            (egui::Key::Num4, Tool::Scale),
            (egui::Key::Num5, Tool::Shear),
            (egui::Key::Num6, Tool::Pose),
            (egui::Key::Num7, Tool::Create),
            (egui::Key::Num8, Tool::Mesh),
            (egui::Key::Num9, Tool::Weights),
        ] {
            if !ctrl && !alt && pressed(key) {
                self.tool = tool;
            }
        }

        // Selection slots: ctrl+digit stores, digit recalls.
        let digits = [
            egui::Key::Num0,
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ];
        for (i, key) in digits.iter().enumerate() {
            if !pressed(*key) {
                continue;
            }
            if ctrl {
                self.selection_slots[i] = self.selection.clone();
                self.status = format!("stored selection {i}");
            } else if !alt {
                if let Some(selection) = self.selection_slots[i].clone() {
                    self.selection = Some(selection);
                    self.status = format!("selection {i}");
                }
            }
        }

        // Transport: D plays forward, A plays backward, Q/E first/last key,
        // W/S next/previous key, R/F next/previous frame, shift jumps ten.
        if pressed(egui::Key::D) && !ctrl {
            self.playing = true;
            self.speed = self.speed.abs().max(0.25);
        }
        if pressed(egui::Key::A) && !ctrl {
            self.playing = true;
            self.speed = -self.speed.abs().max(0.25);
        }
        if pressed(egui::Key::Q) && self.tool != Tool::Mesh && self.tool != Tool::Weights {
            self.playing = false;
            self.time = 0.0;
            self.refresh();
        }
        if !ctrl {
            if pressed(egui::Key::Space) {
                self.playing = !self.playing;
            }
            if pressed(egui::Key::ArrowLeft) {
                if shift {
                    self.step_key(false);
                } else {
                    self.step_frame(-1.0);
                }
            }
            if pressed(egui::Key::ArrowRight) {
                if shift {
                    self.step_key(true);
                } else {
                    self.step_frame(1.0);
                }
            }
            if pressed(egui::Key::F) && !shift {
                // The cheat sheet's "previous frame" is F, but a bare F also
                // frames the rig; shifting is the frame step.
                self.step_frame(-1.0);
            }
            if pressed(egui::Key::R) {
                self.step_frame(if shift { 10.0 } else { 1.0 });
            }
            if pressed(egui::Key::K) {
                self.key_pose();
            }
            if pressed(egui::Key::Escape) {
                self.selection = None;
                self.drag = None;
            }
            if pressed(egui::Key::H) {
                self.show_bones = !self.show_bones;
            }
            if pressed(egui::Key::I) {
                self.show_ghost = !self.show_ghost;
            }
            if pressed(egui::Key::Delete) || pressed(egui::Key::Backspace) {
                if let Some((label, index, _)) = self.selected_key.clone() {
                    self.delete_key(&label, index);
                } else {
                    self.delete_selected();
                }
            }
        }
        if ctrl {
            if pressed(egui::Key::Z) && shift {
                self.redo();
            } else if pressed(egui::Key::Z) {
                self.undo();
            }
            if pressed(egui::Key::Y) {
                self.redo();
            }
            if pressed(egui::Key::S) {
                self.save_project(shift);
            }
            if pressed(egui::Key::O) {
                self.open_project();
            }
            if pressed(egui::Key::C) {
                self.copy_selected();
            }
            if pressed(egui::Key::V) {
                self.paste();
            }
            if pressed(egui::Key::X) {
                self.copy_selected();
                self.delete_selected();
            }
            if pressed(egui::Key::E) {
                self.export_skeleton();
            }
            if pressed(egui::Key::P) {
                self.show_packer = true;
            }
            if pressed(egui::Key::F) {
                if shift {
                    self.frame_all();
                } else {
                    self.camera.zoom = 1.0;
                }
            }
            if pressed(egui::Key::R) {
                self.looped = !self.looped;
            }
            if pressed(egui::Key::OpenBracket) {
                self.loop_start = self.time;
                self.status = format!("loop start {:.3}s", self.time);
            }
            if pressed(egui::Key::CloseBracket) {
                self.loop_end = self.time;
                self.status = format!("loop end {:.3}s", self.time);
            }
            if pressed(egui::Key::L) {
                self.key_pose();
            }
            if pressed(egui::Key::A) {
                self.autokey = !self.autokey;
            }
        }
        if pressed(egui::Key::F1) {
            self.show_help = true;
        }
        if pressed(egui::Key::F2) {
            self.rename_buffer = self.selection.clone().map(|s| (s, String::new()));
        }
        if pressed(egui::Key::F3) {
            self.pane = crate::app::ViewPane::Tree;
        }
        if pressed(egui::Key::F9) {
            if self.closed_panes.is_empty() {
                self.closed_panes = crate::app::ViewPane::ANIMATE.to_vec();
            } else {
                self.closed_panes.clear();
            }
        }
        if pressed(egui::Key::F12) {
            self.show_settings = !self.show_settings;
        }
        // Draw order: + / - nudge the selected slot, shift by five.
        if pressed(egui::Key::Plus) || pressed(egui::Key::Equals) {
            if let Some(Selection::Slot(name)) | Some(Selection::Attachment(name, _)) = self.selection.clone() {
                self.move_draw_order(&name, if shift { 5 } else { 1 });
            }
        }
        if pressed(egui::Key::Minus) {
            if let Some(Selection::Slot(name)) | Some(Selection::Attachment(name, _)) = self.selection.clone() {
                self.move_draw_order(&name, if shift { -5 } else { -1 });
            }
        }
        if pressed(egui::Key::Tab) && self.tool == Tool::Mesh {
            self.status = "deformed mesh view toggled".into();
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
                let available_x = (monitor.x - outer.min.x - 8.0).max(900.0);
                if rect.height() > available || rect.width() > available_x {
                    let target = egui::vec2(rect.width().min(available_x), rect.height().min(available));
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

    /// Spine's chrome: there is no classic menu bar. A single application menu
    /// (the logo, `alt+F`) carries File/Edit/Import/Export/Settings, and a `Views`
    /// select box on the right is the view opener. Both live in one strip so the
    /// window keeps the editor's proportions.
    pub(crate) fn menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu")
            .frame(egui::Frame::none().fill(crate::theme::CHROME).inner_margin(egui::Margin::symmetric(4.0, 2.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // --- the logo menu --------------------------------------
                    let logo = egui::RichText::new("⣿ rig2d").strong().color(crate::theme::TEXT);
                    ui.menu_button(logo, |ui| {
                        ui.set_min_width(230.0);
                        if item(ui, "New Project", "ctrl+shift+N") {
                            self.snapshot();
                            self.project = Project::new("project");
                            self.path = None;
                            self.selection = None;
                            self.drop_textures();
                            self.refresh();
                            self.status = "new project".into();
                            ui.close_menu();
                        }
                        if item(ui, "Open Project…", "ctrl+O") {
                            self.open_project();
                            ui.close_menu();
                        }
                        if ui.button("Open Project (browse)…  ctrl+shift+O").clicked() {
                            self.open_project();
                            ui.close_menu();
                        }
                        ui.menu_button("Recent Projects", |ui| {
                            let recent = self.settings.recent.clone();
                            if recent.is_empty() {
                                ui.label(egui::RichText::new("nothing yet").weak());
                            }
                            for path in recent {
                                let missing = !std::path::Path::new(&path).is_file();
                                let label = egui::RichText::new(&path).color(if missing { crate::theme::TEXT_FAINT } else { ui.visuals().text_color() });
                                if ui.add_enabled(!missing, egui::Button::new(label)).clicked() {
                                    self.open_path(std::path::Path::new(&path));
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.separator();
                        if item(ui, "Save Project", "ctrl+S") {
                            self.save_project(false);
                            ui.close_menu();
                        }
                        if item(ui, "Save Project As…", "ctrl+shift+S") {
                            self.save_project(true);
                            ui.close_menu();
                        }
                        ui.separator();
                        if item(ui, "New Skeleton", "ctrl+N") {
                            self.snapshot();
                            self.project = ops::demo_rig();
                            self.animation = "idle".into();
                            self.time = 0.0;
                            self.selection = None;
                            self.drop_textures();
                            self.refresh();
                            self.frame_all();
                            self.status = "new demo rig".into();
                            ui.close_menu();
                        }
                        if item(ui, "New Empty Skeleton", "") {
                            self.snapshot();
                            self.project = Project::new("skeleton");
                            self.animation = String::new();
                            self.selection = None;
                            self.refresh();
                            self.status = "new empty rig".into();
                            ui.close_menu();
                        }
                        ui.separator();
                        if item(ui, "Import Project…", "") {
                            self.import_skeleton();
                            ui.close_menu();
                        }
                        if item(ui, "Import Data…", "") {
                            self.import_skeleton();
                            ui.close_menu();
                        }
                        if item(ui, "Import Atlas…", "") {
                            self.import_atlas();
                            ui.close_menu();
                        }
                        ui.separator();
                        if item(ui, "Export…", "ctrl+E") {
                            self.export_skeleton();
                            ui.close_menu();
                        }
                        if ui.add_enabled(self.last_export.is_some(), egui::Button::new("Repeat Last Export  ctrl+shift+E")).clicked() {
                            self.repeat_last_export();
                            ui.close_menu();
                        }
                        if item(ui, "Texture Packer…", "ctrl+P") {
                            self.show_packer = true;
                            ui.close_menu();
                        }
                        if item(ui, "Texture Unpacker…", "") {
                            self.unpack_atlas();
                            ui.close_menu();
                        }
                        ui.separator();
                        if item(ui, "Undo", "ctrl+Z") {
                            self.undo();
                            ui.close_menu();
                        }
                        if item(ui, "Redo", "ctrl+shift+Z") {
                            self.redo();
                            ui.close_menu();
                        }
                        if item(ui, "Copy", "ctrl+C") {
                            self.copy_selected();
                            ui.close_menu();
                        }
                        if item(ui, "Paste", "ctrl+V") {
                            self.paste();
                            ui.close_menu();
                        }
                        if item(ui, "Duplicate", "") {
                            self.duplicate_selected();
                            ui.close_menu();
                        }
                        if item(ui, "Delete", "DELETE") {
                            self.delete_selected();
                            ui.close_menu();
                        }
                        if item(ui, "Rename…", "F2") {
                            self.rename_buffer = self.selection.clone().map(|s| (s, String::new()));
                            ui.close_menu();
                        }
                        ui.separator();
                        if item(ui, "Key Pose", "K") {
                            self.key_pose();
                            ui.close_menu();
                        }
                        if item(ui, "Setup Pose", "") {
                            self.restore_setup_pose();
                            ui.close_menu();
                        }
                        if ui.checkbox(&mut self.autokey, "Auto Key  ctrl+shift+A").clicked() {
                            ui.close_menu();
                        }
                        if item(ui, "New Animation", "") {
                            let name = format!("anim{}", self.project.animations.len() + 1);
                            self.new_animation(&name);
                            ui.close_menu();
                        }
                        if item(ui, "Animation Clean Up", "") {
                            self.clean_up_animation();
                            ui.close_menu();
                        }
                        ui.separator();
                        if item(ui, "Settings…", "F12") {
                            self.show_settings = true;
                            ui.close_menu();
                        }
                        if item(ui, "Hotkeys…", "F1") {
                            self.show_help = true;
                            ui.close_menu();
                        }
                        if ui.button("Quit").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });

                    // --- setup / animate toggle ------------------------------
                    let (label, fill) = if self.setup_mode {
                        ("SETUP  ctrl+TAB", crate::theme::CONTROL)
                    } else {
                        ("ANIMATE  ctrl+TAB", crate::theme::ACCENT_SOFT)
                    };
                    if ui.add(egui::Button::new(egui::RichText::new(label).size(11.0)).fill(fill)).clicked() {
                        self.toggle_mode();
                    }

                    // --- the file strip on the right -------------------------
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // The Views select box: every view this mode offers, the
                        // open ones in full strength, the closed ones dimmed.
                        let list: Vec<crate::app::ViewPane> = if self.setup_mode {
                            crate::app::ViewPane::SETUP.to_vec()
                        } else {
                            crate::app::ViewPane::ANIMATE.to_vec()
                        };
                        let current = self.pane.label().to_string();
                        egui::ComboBox::from_id_salt("views-box")
                            .width(120.0)
                            .selected_text(format!("⣿ {current}"))
                            .show_ui(ui, |ui| {
                                for pane in list {
                                    let open = !self.closed_panes.contains(&pane);
                                    let text = egui::RichText::new(format!("{}   {}", pane.label(), pane.hotkey()))
                                        .color(if open { crate::theme::TEXT } else { crate::theme::TEXT_FAINT });
                                    if ui.selectable_label(self.pane == pane && open, text).clicked() {
                                        self.closed_panes.retain(|p| *p != pane);
                                        self.pane = pane;
                                    }
                                }
                            });
                        ui.separator();
                        let where_ = self
                            .path
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|| format!("{} (never saved)", self.project.editor.name));
                        let marker = if self.dirty { " •" } else { "" };
                        ui.label(egui::RichText::new(format!("{where_}{marker}")).color(crate::theme::TEXT_DIM).size(11.5))
                            .on_hover_text(if self.dirty { "unsaved changes" } else { "no unsaved changes" });
                    });
                });
            });
    }

    /// Spine's toolbar, as it really is: a compact transport strip, then the
    /// floating four-row tool panel with the tool column (Pose/Weights/Create),
    /// the transform block with one numeric field per axis and a key button whose
    /// colour reports the key state, the axes block, the compensation toggles, the
    /// Auto Key toggle and the viewport-options grid.
    pub(crate) fn toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("toolbar")
            .frame(egui::Frame::none().fill(crate::theme::CHROME).inner_margin(egui::Margin::symmetric(6.0, 3.0)))
            .show(ctx, |ui| {
                // --- transport strip -------------------------------------------
                ui.horizontal(|ui| {
                    if crate::icons::icon_button(ui, crate::icons::Icon::FirstFrame, "first key (Q)", false).clicked() {
                        self.playing = false;
                        self.time = 0.0;
                        self.refresh();
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::PrevKey, "previous key (S)", false).clicked() {
                        self.step_key(false);
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::StepBack, "previous frame (F)", false).clicked() {
                        self.step_frame(-1.0);
                    }
                    if self.playing {
                        if crate::icons::icon_button(ui, crate::icons::Icon::Pause, "stop", true).clicked() {
                            self.playing = false;
                        }
                    } else if crate::icons::icon_button(ui, crate::icons::Icon::Play, "play forward (D)", false).clicked() {
                        self.playing = true;
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::PlayBack, "play backward (A)", self.speed < 0.0).clicked() {
                        self.playing = true;
                        self.speed = -self.speed.abs().max(0.25);
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::StepForward, "next frame (R)", false).clicked() {
                        self.step_frame(1.0);
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::NextKey, "next key (W)", false).clicked() {
                        self.step_key(true);
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::LastFrame, "last key (E)", false).clicked() {
                        self.playing = false;
                        self.time = self.pose.duration;
                        self.refresh();
                    }
                    ui.separator();
                    let mut time = self.time;
                    if ui
                        .add(egui::DragValue::new(&mut time).speed(0.01).range(0.0..=self.pose.duration.max(0.001)).suffix(" s").fixed_decimals(3))
                        .changed()
                    {
                        self.time = time.max(0.0);
                        self.refresh();
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::Repeat, "repeat (ctrl+R)", self.looped).clicked() {
                        self.looped = !self.looped;
                    }
                    if ui.checkbox(&mut self.autokey, "auto key").on_hover_text("ctrl+shift+A").clicked() {
                        // checkbox toggles itself
                    }
                    if !self.project.physics.is_empty() {
                        ui.checkbox(&mut self.simulate_physics, "physics");
                    }
                    let mut speed = self.speed;
                    if ui.add(egui::DragValue::new(&mut speed).speed(0.05).range(-4.0..=8.0).prefix("x")).changed() {
                        self.speed = speed;
                    }
                    ui.separator();
                    let current = self.animation.clone();
                    egui::ComboBox::from_id_salt("anim-pick")
                        .width(150.0)
                        .selected_text(if current.is_empty() { "—" } else { &current })
                        .show_ui(ui, |ui| {
                            for name in self.project.animations.keys().cloned().collect::<Vec<_>>() {
                                if ui.selectable_label(self.animation == name, name.clone()).clicked() {
                                    self.animation = name;
                                    self.time = 0.0;
                                    self.refresh();
                                }
                            }
                        });
                    ui.separator();
                    if crate::icons::icon_button(ui, crate::icons::Icon::Key, "key pose (K)", false).clicked() {
                        self.key_pose();
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::Undo, "undo (ctrl+Z)", false).clicked() && !self.undo.is_empty() {
                        self.undo();
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::Redo, "redo (ctrl+Y)", false).clicked() && !self.redo.is_empty() {
                        self.redo();
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::Save, "save project (ctrl+S)", false).clicked() {
                        self.save_project(false);
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::Open, "open project (ctrl+O)", false).clicked() {
                        self.open_project();
                    }
                    if crate::icons::icon_button(ui, crate::icons::Icon::Gear, "settings (F12)", self.show_settings).clicked() {
                        self.show_settings = !self.show_settings;
                    }
                });

                // --- the floating tool panel -----------------------------------
                ui.separator();
                let target = self.transform_target();
                let (x, y, rotation, scale_x, scale_y) = target.as_deref().map(|b| self.bone_edit_values(b)).unwrap_or((0.0, 0.0, 0.0, 1.0, 1.0));
                let shear_y = target
                    .as_deref()
                    .and_then(|b| self.project.bones.iter().find(|bone| bone.name == b))
                    .map(|b| b.shear_y())
                    .unwrap_or(0.0);
                let mut edited_rotate = rotation;
                let mut edited_xy = (x, y);
                let mut edited_scale = (scale_x, scale_y);
                let mut edited_shear = (0.0, shear_y);

                ui.horizontal_top(|ui| {
                    // tool column: Pose / Weights / Create
                    ui.vertical(|ui| {
                        for tool in [Tool::Pose, Tool::Weights, Tool::Create] {
                            let active = self.tool == tool;
                            let label = egui::RichText::new(tool.label()).size(11.5);
                            let fill = if active { crate::theme::ACCENT_SOFT } else { crate::theme::CONTROL };
                            if ui.add(egui::Button::new(label).fill(fill).min_size(egui::vec2(92.0, 20.0))).clicked() {
                                self.tool = tool;
                            }
                        }
                    });
                    ui.separator();
                    // transform block: Rotate / Translate / Scale / Shear
                    ui.vertical(|ui| {
                        for (channel, tool, label) in [
                            ("rotate", Tool::Rotate, "Rotate"),
                            ("translate", Tool::Move, "Translate"),
                            ("scale", Tool::Scale, "Scale"),
                            ("shear", Tool::Shear, "Shear"),
                        ] {
                            ui.horizontal(|ui| {
                                let active = self.tool == tool;
                                let text = egui::RichText::new(label).size(11.5);
                                let fill = if active { crate::theme::ACCENT_SOFT } else { crate::theme::CONTROL };
                                let button = ui.add(egui::Button::new(text).fill(fill).min_size(egui::vec2(70.0, 19.0)));
                                if button.clicked() {
                                    self.tool = tool;
                                }
                                let two_axes = channel != "rotate";
                                let changed = match channel {
                                    "rotate" => ui.add(egui::DragValue::new(&mut edited_rotate).speed(0.5).suffix("°").fixed_decimals(2)).changed(),
                                    "translate" => {
                                        let (mut a, mut b) = edited_xy;
                                        let ca = ui.add(egui::DragValue::new(&mut a).speed(0.5).fixed_decimals(3)).changed();
                                        let cb = ui.add(egui::DragValue::new(&mut b).speed(0.5).fixed_decimals(3)).changed();
                                        edited_xy = (a, b);
                                        ca || cb
                                    }
                                    "scale" => {
                                        let (mut a, mut b) = edited_scale;
                                        let ca = ui.add(egui::DragValue::new(&mut a).speed(0.01).fixed_decimals(3)).changed();
                                        let cb = ui.add(egui::DragValue::new(&mut b).speed(0.01).fixed_decimals(3)).changed();
                                        edited_scale = (a, b);
                                        ca || cb
                                    }
                                    _ => {
                                        let (mut a, mut b) = edited_shear;
                                        let ca = ui.add(egui::DragValue::new(&mut a).speed(0.5).fixed_decimals(3)).changed();
                                        let cb = ui.add(egui::DragValue::new(&mut b).speed(0.5).fixed_decimals(3)).changed();
                                        edited_shear = (a, b);
                                        ca || cb
                                    }
                                };
                                let _ = two_axes;
                                if !changed { let _ = &target; }
                                if changed && !target.clone().unwrap_or_default().is_empty() { let bone = target.clone().unwrap_or_default();
                                    match channel {
                                        "rotate" => self.write_bone_rotation(&bone, edited_rotate),
                                        "translate" => self.write_bone_xy(&bone, edited_xy.0, edited_xy.1),
                                        "scale" => self.write_bone_scale(&bone, edited_scale.0, edited_scale.1),
                                        _ => self.write_bone_shear(&bone, edited_shear.1 - shear_y),
                                    }
                                }
                                // Key button: red keyed here, orange unkeyed change,
                                // green nothing to key — Spine's own colour legend.
                                let state = target
                                    .as_deref()
                                    .map(|b| self.key_state(b, channel))
                                    .unwrap_or(crate::app::KeyState::Clean);
                                let dot = egui::Color32::from_rgb(0, 0, 0).gamma_multiply(0.0);
                                let _ = dot;
                                let button = ui.add(
                                    egui::Button::new(egui::RichText::new("◆").size(11.0).color(state.color()))
                                        .fill(crate::theme::CONTROL)
                                        .min_size(egui::vec2(18.0, 18.0)),
                                );
                                if button.on_hover_text("key this channel at the current frame").clicked() {
                                    if let Some(bone) = target.clone() {
                                        self.selection = Some(Selection::Bone(bone));
                                    }
                                    self.key_pose();
                                }
                            });
                        }
                    });
                    ui.separator();
                    // axes block
                    ui.vertical(|ui| {
                        for mode in [crate::app::AxisMode::Local, crate::app::AxisMode::Parent, crate::app::AxisMode::World] {
                            let active = self.axis == mode;
                            let fill = if active { crate::theme::ACCENT_SOFT } else { crate::theme::CONTROL };
                            if ui
                                .add(egui::Button::new(egui::RichText::new(mode.label()).size(11.5)).fill(fill).min_size(egui::vec2(64.0, 20.0)))
                                .clicked()
                            {
                                self.axis = mode;
                            }
                        }
                    });
                    ui.separator();
                    // compensation + viewport options grid
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let bones = ui.add(egui::Button::new(egui::RichText::new("Bones").size(11.0)).fill(if self.bone_compensation { crate::theme::ACCENT_SOFT } else { crate::theme::CONTROL })).clicked();
                            if bones {
                                self.bone_compensation = !self.bone_compensation;
                            }
                            let images = ui.add(egui::Button::new(egui::RichText::new("Images").size(11.0)).fill(if self.image_compensation { crate::theme::ACCENT_SOFT } else { crate::theme::CONTROL })).clicked();
                            if images {
                                self.image_compensation = !self.image_compensation;
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut self.pixel_snapping, "Pixels").on_hover_text("snap regions to whole screen pixels").clicked() {}
                            if ui.checkbox(&mut self.autokey, "Auto Key").clicked() {}
                        });
                        egui::Grid::new("viewport-options").num_columns(4).spacing([2.0, 2.0]).show(ui, |ui| {
                            ui.label("");
                            ui.label(egui::RichText::new("↑").size(10.0)).on_hover_text("selectable");
                            ui.label(egui::RichText::new("◉").size(10.0)).on_hover_text("visible");
                            ui.label(egui::RichText::new("🏷").size(10.0)).on_hover_text("name tags");
                            ui.end_row();
                            ui.label(egui::RichText::new("Bones").size(11.0));
                            ui.checkbox(&mut self.select_bones, "");
                            ui.checkbox(&mut self.show_bones, "");
                            ui.checkbox(&mut self.bone_names, "");
                            ui.end_row();
                            ui.label(egui::RichText::new("Images").size(11.0));
                            ui.checkbox(&mut self.select_images, "");
                            ui.checkbox(&mut self.show_images, "");
                            ui.checkbox(&mut self.image_names, "");
                            ui.end_row();
                            ui.label(egui::RichText::new("Others").size(11.0));
                            ui.checkbox(&mut self.select_others, "");
                            ui.checkbox(&mut self.show_mesh, "");
                            ui.checkbox(&mut self.other_names, "");
                            ui.end_row();
                        });
                    });
                });
            });
    }

    /// Spine's status bar: the message on the left, the rig readout on the right.
    pub(crate) fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&self.status).color(crate::theme::TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let stats = ops::mesh_stats(&self.project);
                ui.label(
                    egui::RichText::new(format!(
                        "bones {} · slots {} · attachments {} · verts {} · tris {} · anims {} · {:.0} fps",
                        stats.bones, stats.slots, stats.attachments, stats.vertices, stats.triangles, stats.animations, self.fps()
                    ))
                    .color(crate::theme::TEXT_FAINT)
                    .size(11.0),
                );
                if !self.pose.events.is_empty() {
                    let names: Vec<&str> = self.pose.events.iter().map(|e| e.name.as_str()).collect();
                    ui.label(egui::RichText::new(format!("event: {}", names.join(", "))).color(crate::theme::KEY));
                }
                ui.separator();
                ui.label(egui::RichText::new(format!("t {:.3}s / {:.3}s", self.time, self.pose.duration)).color(crate::theme::TEXT_DIM).size(11.0));
                ui.separator();
                ui.label(egui::RichText::new(self.tool.label()).color(crate::theme::TEXT_DIM).size(11.0));
            });
        });
    }

    // --- tree ---------------------------------------------------------------
    /// Spine's Tree view: one hierarchical list of the skeleton, its bones by
    /// depth, the slots under their bone with their attachments, then the
    /// constraints, physics, skins and animations, each with a header strip that
    /// carries the row actions.
    fn tree_panel(&mut self, ui: &mut egui::Ui) {
        let mut selection = self.selection.clone();
        let mut add: Option<Selection> = None;
        let mut child_bone = false;

        // Filter box, like the tree's search field.
        ui.horizontal(|ui| {
            let filter = ui.add(egui::TextEdit::singleline(&mut self.tree_filter).hint_text("filter…").desired_width(ui.available_width() - 26.0));
            if ui.small_button("×").on_hover_text("clear the filter").clicked() {
                self.tree_filter.clear();
            }
            let _ = filter;
        });
        let filter = self.tree_filter.to_ascii_lowercase();
        let matches = |name: &str| filter.is_empty() || name.to_ascii_lowercase().contains(&filter);

        // The column already scrolls: a second vertical scroll area here made the
        // tree body clip its rows and spill them outside the panel.
        (|ui: &mut egui::Ui| {
            // --- bones, as a real hierarchy -----------------------------------
            header(ui, "Bones", self.project.bones.len(), |ui| {
                if ui.small_button("+").on_hover_text("new bone").clicked() {
                    add = Some(Selection::Bone(String::new()));
                }
                if ui.small_button("↳").on_hover_text("new child bone").clicked() {
                    child_bone = true;
                }
            });
            let mut depth_of = std::collections::HashMap::new();
            let bones_snapshot = self.project.bones.clone();
            for bone in &bones_snapshot {
                let depth = bone
                    .parent
                    .as_ref()
                    .and_then(|p| depth_of.get(p).copied())
                    .map(|d| d + 1)
                    .unwrap_or(0);
                depth_of.insert(bone.name.clone(), depth);
                if !matches(&bone.name) {
                    continue;
                }
                let selected = matches!(&selection, Some(Selection::Bone(n)) if n == &bone.name);
                ui.horizontal(|ui| {
                    ui.add_space(depth as f32 * 12.0);
                    crate::icons::paint(ui.painter(), egui::Rect::from_min_size(ui.cursor().min, egui::vec2(11.0, 11.0)), crate::icons::Icon::Bone, crate::theme::BONE);
                    ui.add_space(14.0);
                    if ui.selectable_label(selected, &bone.name).clicked() {
                        selection = Some(Selection::Bone(bone.name.clone()));
                    }
                    let bone_ref = &bone;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("◇").on_hover_text("key the bone here (K)").clicked() {
                            selection = Some(Selection::Bone(bone_ref.name.clone()));
                            self.key_pose();
                        }
                    });
                });
            }

            // --- slots, with their attachments nested below --------------------
            header(ui, "Slots", self.project.slots.len(), |ui| {
                if ui.small_button("+").on_hover_text("new slot").clicked() {
                    add = Some(Selection::Slot(String::new()));
                }
            });
            let slots_snapshot = self.project.slots.clone();
            for slot in &slots_snapshot {
                let slot_name = slot.name.clone();
                let selected = matches!(&selection, Some(Selection::Slot(n)) if n == &slot_name);
                let attachments: Vec<String> = self
                    .project
                    .skins
                    .iter()
                    .filter_map(|s| s.attachments.get(&slot_name))
                    .flat_map(|g| g.keys().cloned())
                    .collect();
                let shown = matches(&slot_name);
                if !shown && !attachments.iter().any(|a| matches(a)) {
                    continue;
                }
                ui.horizontal(|ui| {
                    crate::icons::paint(ui.painter(), egui::Rect::from_min_size(ui.cursor().min, egui::vec2(11.0, 11.0)), crate::icons::Icon::Slot, crate::theme::TEXT_DIM);
                    ui.add_space(14.0);
                    if ui.selectable_label(selected, &slot_name).clicked() {
                        selection = Some(Selection::Slot(slot_name.clone()));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("▲").on_hover_text("draw order up (shift +)").clicked() {
                            self.move_draw_order(&slot_name, 1);
                        }
                        if ui.small_button("▼").on_hover_text("draw order down (shift -)").clicked() {
                            self.move_draw_order(&slot_name, -1);
                        }
                        let visibility = if attachments.is_empty() { "·" } else { "◉" };
                        if ui.small_button(visibility).on_hover_text("toggle attachment visibility (H)").clicked() {
                            self.snapshot();
                            if let Some(data) = self.project.slots.iter_mut().find(|s| s.name == slot_name) {
                                data.attachment = if data.attachment.is_some() { None } else { attachments.first().cloned() };
                            }
                            self.refresh();
                        }
                    });
                });
                for att in attachments {
                    if !matches(&att) && !matches(&slot_name) {
                        continue;
                    }
                    let selected = matches!(&selection, Some(Selection::Attachment(s, a)) if s == &slot_name && a == &att);
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        let kind = self
                            .project
                            .skin(None)
                            .and_then(|s| s.attachments.get(&slot_name))
                            .and_then(|g| g.get(&att))
                            .map(|a| a.kind())
                            .unwrap_or(rig2d_core::model::AttachmentKind::Region);
                        crate::icons::paint(ui.painter(), egui::Rect::from_min_size(ui.cursor().min, egui::vec2(10.0, 10.0)), attachment_icon(kind), crate::theme::TEXT_DIM);
                        ui.add_space(12.0);
                        if ui.selectable_label(selected, &att).clicked() {
                            selection = Some(Selection::Attachment(slot_name.clone(), att.clone()));
                        }
                    });
                }
            }

            // --- constraints ---------------------------------------------------
            let constraints = self.project.ik.len() + self.project.transform.len() + self.project.path.len();
            header(ui, "Constraints", constraints, |ui| {
                if ui.small_button("ik").on_hover_text("new IK constraint").clicked() {
                    add = Some(Selection::Constraint(ConstraintKind::Ik, String::new()));
                }
                if ui.small_button("xf").on_hover_text("new transform constraint").clicked() {
                    add = Some(Selection::Constraint(ConstraintKind::Transform, String::new()));
                }
                if ui.small_button("path").on_hover_text("new path constraint").clicked() {
                    add = Some(Selection::Constraint(ConstraintKind::Path, String::new()));
                }
            });
            let constraint_names: Vec<(ConstraintKind, String)> = self
                .project
                .ik
                .iter()
                .map(|c| (ConstraintKind::Ik, c.name.clone()))
                .chain(self.project.transform.iter().map(|c| (ConstraintKind::Transform, c.name.clone())))
                .chain(self.project.path.iter().map(|c| (ConstraintKind::Path, c.name.clone())))
                .collect();
            for (kind, name) in constraint_names {
                if !matches(&name) {
                    continue;
                }
                let selected = matches!(&selection, Some(Selection::Constraint(k, n)) if *k == kind && *n == name);
                let label = format!("{}  {}", kind_label(kind), name);
                if ui.selectable_label(selected, label).clicked() {
                    selection = Some(Selection::Constraint(kind, name));
                }
            }

            // --- physics -------------------------------------------------------
            header(ui, "Physics", self.project.physics.len(), |ui| {
                if ui.small_button("+").on_hover_text("new physics constraint").clicked() {
                    let name = ops::unique_name(self.project.physics.iter().map(|c| c.name.as_str()), "physics");
                    self.snapshot();
                    self.project.physics.push(rig2d_core::model::PhysicsData { name: name.clone(), ..Default::default() });
                    selection = Some(Selection::Physics(name));
                }
            });
            for c in &self.project.physics {
                if !matches(&c.name) {
                    continue;
                }
                let selected = matches!(&selection, Some(Selection::Physics(n)) if n == &c.name);
                if ui.selectable_label(selected, format!("physics  {}", c.name)).clicked() {
                    selection = Some(Selection::Physics(c.name.clone()));
                }
            }

            // --- skins ---------------------------------------------------------
            header(ui, "Skins", self.project.skins.len(), |ui| {
                if ui.small_button("+").on_hover_text("new skin").clicked() {
                    let name = ops::unique_name(self.project.skins.iter().map(|s| s.name.as_str()), "skin");
                    self.snapshot();
                    self.project.skins.push(Skin { name, ..Default::default() });
                }
            });
            let mut activate: Option<String> = None;
            let skin_rows: Vec<(String, usize)> = self.project.skins.iter().map(|s| (s.name.clone(), s.attachments.len())).collect();
            for (skin_name, groups) in skin_rows {
                if !matches(&skin_name) {
                    continue;
                }
                let active = skin_name == self.project.editor.active_skin;
                let label = format!("{}{}  ({} slots)", if active { "◉ " } else { "· " }, skin_name, groups);
                if ui.selectable_label(active, label).clicked() {
                    activate = Some(skin_name);
                }
            }
            if let Some(name) = activate {
                self.snapshot();
                self.project.editor.active_skin = name;
                self.refresh();
            }

            // --- animations -----------------------------------------------------
            header(ui, "Animations", self.project.animations.len(), |ui| {
                if ui.small_button("+").on_hover_text("new animation").clicked() {
                    let name = format!("anim{}", self.project.animations.len() + 1);
                    self.new_animation(&name);
                }
            });
            let anim_rows: Vec<(String, f64)> = self.project.animations.keys().map(|n| (n.clone(), self.project.animation_duration(n))).collect();
            for (name, duration) in anim_rows {
                if !matches(&name) {
                    continue;
                }
                let selected = self.animation == name;
                let label = format!("{name}  {duration:.2}s");
                if ui.selectable_label(selected, label).clicked() {
                    self.animation = name;
                    self.time = 0.0;
                    self.refresh();
                }
            }
        })(ui);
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
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Properties").color(crate::theme::TEXT_DIM).size(11.5).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("dup").on_hover_text("duplicate").clicked() {
                    self.duplicate_selected();
                }
                if ui.small_button("del").on_hover_text("delete").clicked() {
                    self.delete_selected();
                }
                if ui.small_button("ren").on_hover_text("rename (F2)").clicked() {
                    self.rename_buffer = self.selection.clone().map(|s| (s, String::new()));
                }
            });
        });
        ui.label(egui::RichText::new(self.selection.as_ref().map(|s| s.label()).unwrap_or_else(|| "nothing selected".into())).color(crate::theme::TEXT_DIM));
        ui.separator();
        match self.selection.clone() {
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
                ui.label(egui::RichText::new("Nothing is selected. Click a bone, slot or attachment in the viewport or the tree.").color(crate::theme::TEXT_FAINT));
                ui.add_space(6.0);
                self.skeleton_inspector(ui);
            }
        }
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

    pub(crate) fn tool_options(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Tool options").color(crate::theme::TEXT_DIM).size(11.5).strong());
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

    pub(crate) fn selected_bone_mat(&self) -> Option<rig2d_core::runtime::Mat> {
        let name = self.selected_bone_name()?;
        let index = self.pose.bone_index(&name)?;
        Some(self.pose.bones[index].mat)
    }

    // --- timeline -----------------------------------------------------------
    fn timeline_panel(&mut self, ui: &mut egui::Ui) {
        // Nested panels report the whole window as their clip rect, which lets the
        // dopesheet's row labels paint outside the panel; trim it to our own box.
        let bounds = ui.max_rect();
        ui.set_clip_rect(bounds);
        // Tab strip, the way Spine labels its timeline views.
        ui.horizontal(|ui| {
            for (tab, label, hotkey) in [
                (TimelineTab::Dopesheet, "Dopesheet", "alt+D"),
                (TimelineTab::Graph, "Graph", "alt+G"),
            ] {
                let active = self.timeline_tab == tab;
                let text = egui::RichText::new(label).size(11.5);
                let fill = if active { crate::theme::ACCENT_SOFT } else { crate::theme::CONTROL };
                if ui
                    .add(egui::Button::new(text).fill(fill).min_size(egui::vec2(0.0, 18.0)))
                    .on_hover_text(hotkey)
                    .clicked()
                {
                    self.timeline_tab = tab;
                }
            }
            ui.separator();
            ui.label(egui::RichText::new(format!("t {:.3}s / {:.3}s", self.time, self.pose.duration)).color(crate::theme::TEXT_DIM).size(11.0));
            ui.separator();
            for (label, mode) in [("auto", CurveMode::Auto), ("flat", CurveMode::Flat), ("stepped", CurveMode::Stepped), ("linear", CurveMode::Linear)] {
                if ui.small_button(label).on_hover_text("curve of the selected channel").clicked() {
                    set_curve_mode(self, mode);
                }
            }
            ui.separator();
            if let Some((label, _, _)) = &self.selected_key {
                if ui.small_button("delete key").clicked() {
                    let label = label.clone();
                    let index = self.selected_key.as_ref().map(|k| k.1).unwrap_or(0);
                    self.delete_key(&label, index);
                }
                if let Some((_, _, time)) = &self.selected_key {
                    let mut time = *time;
                    ui.label(egui::RichText::new("key time").size(11.0));
                    if ui.add(egui::DragValue::new(&mut time).speed(1.0 / self.fps())).changed() {
                        let label = self.selected_key.as_ref().map(|k| k.0.clone()).unwrap_or_default();
                        let index = self.selected_key.as_ref().map(|k| k.1).unwrap_or(0);
                        self.move_key(&label, index, time);
                    }
                }
            } else {
                ui.label(egui::RichText::new("no key selected").color(crate::theme::TEXT_FAINT).size(11.0));
            }
            ui.separator();
            if ui.small_button("◀ loop start").on_hover_text("set the loop start at the playhead").clicked() {
                self.loop_start = self.time;
            }
            if ui.small_button("loop end ▶").on_hover_text("set the loop end at the playhead").clicked() {
                self.loop_end = self.time;
            }
            ui.label(
                egui::RichText::new(format!("[{:.2}s … {:.2}s]", self.loop_start, self.loop_end))
                    .color(crate::theme::TEXT_FAINT)
                    .size(10.5),
            );
        });
        // The dopesheet paints rows from the left edge of its own rect; when the
        // rect starts outside the window the labels land on the window border, so
        // clamp it to what the panel actually owns.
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
        let width = ui.available_width().min(ui.clip_rect().width()).max(80.0);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height.max(40.0)), Sense::click_and_drag());
        // Panels that are nested inside another panel can hand back a rect wider
        // than what is actually on screen; clip it so no row label is painted
        // half outside the window.
        (rect.intersect(ui.clip_rect()), response)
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
        let rect = rect.intersect(ui.clip_rect());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, crate::theme::CHROME_DARK);
        let duration = self.pose.duration.max(0.001);
        let plot = Rect::from_min_max(Pos2::new(rect.left() + HEADER_W, rect.top() + RULER_H), Pos2::new(rect.right() - 4.0, rect.bottom() - 4.0));
        let x_of = |t: f64| plot.left() + (t / duration) as f32 * plot.width();
        let t_of = |x: f32| (((x - plot.left()) / plot.width().max(1.0)) as f64 * duration).clamp(0.0, duration);

        // Ruler with frame ticks.
        let step = (duration / 20.0).max(1.0 / self.fps());
        let mut t = 0.0;
        while t <= duration {
            let x = x_of(t);
            painter.line_segment([Pos2::new(x, plot.top() - 5.0), Pos2::new(x, plot.bottom())], Stroke::new(1.0_f32, crate::theme::LINE_SOFT));
            painter.text(Pos2::new(x + 2.0, rect.top() + 2.0), Align2::LEFT_TOP, format!("{t:.2}"), FontId::proportional(10.0), crate::theme::TEXT_FAINT);
            t += step;
        }

        let mut clicked_key: Option<(String, usize, f64)> = None;
        for (r, row) in rows.iter().enumerate() {
            let y = plot.top() + r as f32 * ROW_H;
            let row_rect = Rect::from_min_max(Pos2::new(rect.left(), y), Pos2::new(rect.right(), y + ROW_H));
            if r % 2 == 1 {
                painter.rect_filled(row_rect, 0.0, crate::theme::ROW);
            }
            let selected_row = self.selected_key.as_ref().is_some_and(|(label, _, _)| label == &row.label);
            let color = if selected_row { crate::theme::TEXT } else { crate::theme::TEXT_DIM };
            painter.text(Pos2::new(rect.left() + 6.0, y + ROW_H / 2.0), Align2::LEFT_CENTER, &row.label, FontId::proportional(11.0), color);
            for (i, time) in row.times.iter().enumerate() {
                let x = x_of(*time);
                let center = Pos2::new(x, y + ROW_H / 2.0);
                let is_selected = self.selected_key.as_ref().is_some_and(|(l, idx, _)| l == &row.label && *idx == i);
                let fill = if is_selected { crate::theme::BONE } else { crate::theme::KEY };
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
        painter.line_segment([Pos2::new(playhead_x, plot.top() - RULER_H), Pos2::new(playhead_x, plot.bottom())], Stroke::new(1.0_f32, crate::theme::PLAYHEAD));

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
        // 	ranslate/scale/shear give x and y their own curve run, so the
        // plotted easing has to read the same one the engine does.
        let channel_index = match prop.as_str() {
            "y" => 1usize,
            _ => 0,
        };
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
                let factor = rig2d_core::curve::segment_factor(curve.as_ref(), channel_index, pct);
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
        painter.line_segment([Pos2::new(playhead, plot.top()), Pos2::new(playhead, plot.bottom())], Stroke::new(1.0_f32, crate::theme::PLAYHEAD));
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
                    // Only this channel's control points are shown and dragged; the
                    // other channel keeps its own run.
                    let control = match &curve {
                        Some(c @ rig2d_core::curve::Curve::Bezier(_)) => {
                            c.channel(channel_index).unwrap_or([1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0])
                        }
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
                // Write the edited handles back into this channel's slot only.
                let mut full = match values.get(index).and_then(|v| v.2.as_ref()) {
                    Some(rig2d_core::curve::Curve::Bezier(c)) => c.clone(),
                    _ => vec![1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0, 1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0],
                };
                while full.len() < channel_index * 4 + 4 {
                    full.extend_from_slice(&full[0..4].to_vec());
                }
                full[channel_index * 4..channel_index * 4 + 4].copy_from_slice(&updated);
                let _ = self.with_channel_keys(&label, |keys| {
                    keys.set_curve_at(index, Some(rig2d_core::curve::Curve::Bezier(full)))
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

    /// Nothing the UI paints may land outside the window: a panel whose clip rect
    /// is wrong draws its contents twice, once in place and once offscreen.
    #[test]
    fn every_painted_shape_stays_inside_the_window() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 900.0));
        let mut app = App::base();
        app.animation = "walk".into();
        let output = ctx.run(
            egui::RawInput { screen_rect: Some(screen), ..Default::default() },
            |ctx| app.ui(ctx),
        );
        let mut leaks: Vec<String> = Vec::new();
        for clipped in &output.shapes {
            let rect = clipped.shape.visual_bounding_rect();
            if !rect.is_positive() {
                continue;
            }
            // A shape only really lands offscreen when its clip rect lets it: the
            // clip is the contract, the shape's own bounds are just a request.
            let clip = clipped.clip_rect;
            let escapes = clip.left() < screen.left() - 1.0 || clip.right() > screen.right() + 1.0;
            if escapes {
                let detail = match &clipped.shape {
                    egui::Shape::Text(text) => format!("text {:?}", text.galley.text()),
                    egui::Shape::Rect(rect) => format!("rect fill {:?}", rect.fill),
                    other => format!("{:?}", std::mem::discriminant(other)),
                };
                leaks.push(format!("{detail} at {rect:?} clipped to {clip:?}"));
            }
        }
        assert!(leaks.is_empty(), "{} shapes paint outside the window: {leaks:#?}", leaks.len());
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
