//! The side-column views and the editor's dialogs.
//!
//! These mirror Spine's dockable views: Ghosting, Metrics, Slot Color, Outline,
//! Animations, Weights, Mesh Tools and Skins live in the right column's tab strip
//! (driven by `panels::panes_column`), while Settings and the Texture Packer are
//! floating windows.
//!
//! The same rule as `panels` applies to every edit here: `self.snapshot()` puts the
//! previous project on the undo stack, the core operation mutates `self.project`,
//! and `self.refresh()` re-evaluates the pose the viewport draws. Purely visual
//! state (ghost tints, brush size, packer options) is *not* an edit, so it is
//! written straight to `App` and never touches the undo stack.
use crate::app::{color32, App, AxisMode, Selection, Tool, ViewPane};
use crate::theme;
use rig2d_core::color::{format_color, parse_color};
use rig2d_core::keys;
use rig2d_core::model::AttachmentData;
use rig2d_core::ops::{self, BrushMode};
use rig2d_core::runtime::{shortest, AttachmentGeometry, ConstraintKind};
use rig2d_core::Skeleton;

// --- view-local state -------------------------------------------------------
//
// Spine remembers the search box of the Animations view and the hex field being
// typed into. None of that belongs on `App`, so it lives in egui's per-id
// temporary store and is keyed by a stable `Id`.

/// The Animations view's filter box.
#[derive(Clone, Default)]
struct AnimSearch {
    text: String,
}

/// Per-slot hex buffers, so a half-typed colour is not thrown away each frame.
#[derive(Clone, Default)]
struct HexBuffers {
    buffers: std::collections::BTreeMap<String, String>,
}

/// The inline rename field of the Skins view.
#[derive(Clone, Default)]
struct SkinRename {
    target: String,
    buffer: String,
}

/// Weights view preferences that the core brush has no field for.
#[derive(Clone, Debug)]
struct BrushPrefs {
    /// Falloff exponent shown next to the brush: 1 is the core's linear falloff.
    falloff: f32,
}

impl Default for BrushPrefs {
    fn default() -> Self {
        Self { falloff: 1.0 }
    }
}

fn anim_search_id() -> egui::Id {
    egui::Id::new("rig2d-anim-search")
}

fn hex_buffers_id() -> egui::Id {
    egui::Id::new("rig2d-slot-hex")
}

fn skin_rename_id() -> egui::Id {
    egui::Id::new("rig2d-skin-rename")
}

fn brush_prefs_id() -> egui::Id {
    egui::Id::new("rig2d-brush-prefs")
}

/// A six or eight digit hex colour, the only shape the format stores.
fn is_hex_color(text: &str) -> bool {
    let body = text.trim().trim_start_matches('#');
    (body.len() == 6 || body.len() == 8) && body.chars().all(|c| c.is_ascii_hexdigit())
}

/// Normalised eight digit form of a typed colour, when it parses.
fn normalise_hex(text: &str) -> Option<String> {
    if !is_hex_color(text) {
        return None;
    }
    Some(format_color(parse_color(Some(text))))
}

/// Depth of a bone in the hierarchy, for the outline's indentation.
fn bone_depth(project: &rig2d_core::Project, name: &str) -> usize {
    let mut depth = 0usize;
    let mut current = name;
    for _ in 0..64 {
        let Some(bone) = project.bones.iter().find(|b| b.name == current) else { break };
        let Some(parent) = bone.parent.as_deref() else { break };
        depth += 1;
        current = parent;
    }
    depth
}

/// Label of a constraint kind, spelled the way the tree shows it.
fn constraint_label(kind: ConstraintKind) -> &'static str {
    match kind {
        ConstraintKind::Ik => "ik",
        ConstraintKind::Transform => "transform",
        ConstraintKind::Path => "path",
    }
}

/// One row of the outline: text, indent and the object the click selects.
struct OutlineRow {
    depth: usize,
    text: String,
    target: Option<Selection>,
    color: egui::Color32,
}

impl OutlineRow {
    fn new(depth: usize, text: impl Into<String>, target: Option<Selection>, color: egui::Color32) -> Self {
        Self { depth, text: text.into(), target, color }
    }
}

/// A pending change to one slot, applied after the list has been drawn.
#[derive(Default, Clone)]
struct SlotEdit {
    color: Option<String>,
    dark: Option<String>,
    blend: Option<String>,
}

impl SlotEdit {
    fn is_empty(&self) -> bool {
        self.color.is_none() && self.dark.is_none() && self.blend.is_none()
    }
}

impl App {
    // --- ghosting -----------------------------------------------------------
    /// Spine's Ghosting view: how many neighbouring frames are drawn behind the
    /// live pose, and in what colour.
    ///
    /// Every control writes `self.ghost`, which `view::viewport` reads the same
    /// frame, so a change is visible immediately (and needs no `refresh`).
    pub fn ghosting_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Ghosting");
        ui.label(egui::RichText::new("onion skin of the frames around the playhead").weak().size(11.0));
        ui.separator();

        ui.checkbox(&mut self.show_ghost, "Show ghosts");
        ui.add_space(2.0);

        egui::CollapsingHeader::new("Ghosts").default_open(true).id_salt("ghost-frames").show(ui, |ui| {
            ui.checkbox(&mut self.ghost.frames, "Frames");
            ui.add_enabled_ui(self.ghost.frames, |ui| {
                ui.horizontal(|ui| {
                    ui.label("before");
                    ui.add(egui::DragValue::new(&mut self.ghost.before).speed(0.2).range(0..=120).suffix(" f"));
                    ui.label("after");
                    ui.add(egui::DragValue::new(&mut self.ghost.after).speed(0.2).range(0..=120).suffix(" f"));
                });
                ui.horizontal(|ui| {
                    ui.label("step");
                    ui.add(egui::DragValue::new(&mut self.ghost.step).speed(0.2).range(1..=30).suffix(" f"));
                });
            });
            ui.checkbox(&mut self.ghost.keyframes, "Keyframes");
            ui.label(
                egui::RichText::new(format!(
                    "{} ghosted frame(s) at {:.0} fps",
                    self.ghost.before.max(0) + self.ghost.after.max(0),
                    self.fps()
                ))
                .color(theme::TEXT_FAINT)
                .size(11.0),
            );
        });

        egui::CollapsingHeader::new("Motion vectors").default_open(true).id_salt("ghost-vectors").show(ui, |ui| {
            ui.checkbox(&mut self.ghost.motion_vectors, "Vectors");
            ui.horizontal(|ui| {
                ui.label("threshold");
                ui.add_enabled(
                    self.ghost.motion_vectors,
                    egui::DragValue::new(&mut self.ghost.threshold).speed(0.005).range(0.0..=100.0).suffix(" u"),
                );
            });
            ui.label(
                egui::RichText::new("a vector is drawn when a bone moves further than the threshold")
                    .weak()
                    .size(10.5),
            );
        });

        egui::CollapsingHeader::new("Options").default_open(true).id_salt("ghost-options").show(ui, |ui| {
            ui.checkbox(&mut self.ghost.anchor, "Anchor");
            ui.checkbox(&mut self.ghost.on_top, "On top");
            ui.checkbox(&mut self.ghost.loop_ghosts, "Loop");
            ui.checkbox(&mut self.ghost.selection_only, "Selection only");
            ui.label(
                egui::RichText::new("`loop` wraps the ghosts around the end of the animation")
                    .weak()
                    .size(10.5),
            );
        });

        egui::CollapsingHeader::new("Tints").default_open(true).id_salt("ghost-tints").show(ui, |ui| {
            let alpha = egui::widgets::color_picker::Alpha::BlendOrAdditive;
            ui.horizontal(|ui| {
                ui.label("before");
                let t = &mut self.ghost.tint_before;
                let mut rgba = egui::Rgba::from_rgba_unmultiplied(t[0], t[1], t[2], t[3]);
                if egui::widgets::color_picker::color_edit_button_rgba(ui, &mut rgba, alpha).changed() {
                    *t = rgba.to_rgba_unmultiplied();
                }
                ui.label(egui::RichText::new(format!("#{:02x}{:02x}{:02x}", (t[0] * 255.0) as u8, (t[1] * 255.0) as u8, (t[2] * 255.0) as u8)).weak().size(10.5));
            });
            ui.horizontal(|ui| {
                ui.label("after");
                let t = &mut self.ghost.tint_after;
                let mut rgba = egui::Rgba::from_rgba_unmultiplied(t[0], t[1], t[2], t[3]);
                if egui::widgets::color_picker::color_edit_button_rgba(ui, &mut rgba, alpha).changed() {
                    *t = rgba.to_rgba_unmultiplied();
                }
                ui.label(egui::RichText::new(format!("#{:02x}{:02x}{:02x}", (t[0] * 255.0) as u8, (t[1] * 255.0) as u8, (t[2] * 255.0) as u8)).weak().size(10.5));
            });
        });

        ui.add_space(4.0);
        if ui.button("Reset to defaults").clicked() {
            self.ghost = crate::app::GhostSettings::default();
            self.status = "ghosting: defaults".into();
        }
        ui.label(
            egui::RichText::new(format!("playhead {:.3}s of {:.3}s", self.time, self.pose.duration))
                .color(theme::TEXT_DIM)
                .size(11.0),
        );
    }

    // --- metrics ------------------------------------------------------------
    /// Live rig statistics, computed from the project and the evaluated pose.
    pub fn metrics_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Metrics");
        ui.label(egui::RichText::new("figures for the whole rig, this frame").weak().size(11.0));
        ui.separator();

        let stats = ops::mesh_stats(&self.project);
        let constraints = self.project.ik.len() + self.project.transform.len() + self.project.path.len();
        let (pages, regions) = match &self.project.editor.atlas {
            Some(atlas) => (atlas.pages.len(), atlas.regions.len()),
            None => (0, 0),
        };
        let (anim_channels, anim_keys) = match self.project.animations.get(&self.animation) {
            Some(anim) => {
                let channels = keys::animation_channels(anim);
                let keys: usize = channels.iter().map(|c| c.keys.len()).sum();
                (channels.len(), keys)
            }
            None => (0, 0),
        };

        egui::CollapsingHeader::new("Rig").default_open(true).id_salt("metrics-rig").show(ui, |ui| {
            egui::Grid::new("metrics-rig-grid").num_columns(2).striped(true).spacing([12.0, 2.0]).show(ui, |ui| {
                for (label, value) in [
                    ("bones", stats.bones),
                    ("slots", stats.slots),
                    ("attachments", stats.attachments),
                    ("animations", stats.animations),
                    ("skins", self.project.skins.len()),
                    ("constraints", constraints),
                    ("physics", self.project.physics.len()),
                    ("events", self.project.events.len()),
                ] {
                    ui.label(egui::RichText::new(label).color(theme::TEXT_DIM));
                    ui.monospace(value.to_string());
                    ui.end_row();
                }
            });
        });

        egui::CollapsingHeader::new("Geometry").default_open(true).id_salt("metrics-geometry").show(ui, |ui| {
            egui::Grid::new("metrics-geometry-grid").num_columns(2).striped(true).spacing([12.0, 2.0]).show(ui, |ui| {
                for (label, value) in [
                    ("vertices", stats.vertices),
                    ("triangles", stats.triangles),
                    ("weighted meshes", stats.weighted),
                    ("draw order", self.pose.draw_order.len()),
                    ("geometries", self.pose.geometries.len()),
                ] {
                    ui.label(egui::RichText::new(label).color(theme::TEXT_DIM));
                    ui.monospace(value.to_string());
                    ui.end_row();
                }
            });
        });

        egui::CollapsingHeader::new("Animation").default_open(true).id_salt("metrics-anim").show(ui, |ui| {
            egui::Grid::new("metrics-anim-grid").num_columns(2).striped(true).spacing([12.0, 2.0]).show(ui, |ui| {
                let name = if self.animation.is_empty() { "—".to_string() } else { self.animation.clone() };
                for (label, value) in [
                    ("animation", name),
                    ("time", format!("{:.3} s", self.time)),
                    ("duration", format!("{:.3} s", self.pose.duration)),
                    ("fps", format!("{:.0}", self.fps())),
                    ("channels", anim_channels.to_string()),
                    ("keys", anim_keys.to_string()),
                ] {
                    ui.label(egui::RichText::new(label).color(theme::TEXT_DIM));
                    ui.monospace(value);
                    ui.end_row();
                }
            });
        });

        egui::CollapsingHeader::new("Textures").default_open(true).id_salt("metrics-textures").show(ui, |ui| {
            egui::Grid::new("metrics-textures-grid").num_columns(2).striped(true).spacing([12.0, 2.0]).show(ui, |ui| {
                for (label, value) in [
                    ("atlas pages", pages.to_string()),
                    ("atlas regions", regions.to_string()),
                    ("cached textures", self.textures.len().to_string()),
                    ("image folder", self.image_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "—".into())),
                ] {
                    ui.label(egui::RichText::new(label).color(theme::TEXT_DIM));
                    ui.monospace(value);
                    ui.end_row();
                }
            });
        });

        egui::CollapsingHeader::new("View").default_open(false).id_salt("metrics-view").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("zoom");
                ui.add(egui::DragValue::new(&mut self.camera.zoom).speed(0.01).range(0.05..=40.0).prefix("x ").fixed_decimals(2));
                if ui.small_button("fit").clicked() {
                    self.frame_all();
                }
            });
            ui.label(
                egui::RichText::new(format!(
                    "camera {:.0}, {:.0} · {} axes · {} view",
                    self.camera.x,
                    self.camera.y,
                    self.axis.label(),
                    self.pane.label()
                ))
                .color(theme::TEXT_DIM)
                .size(11.0),
            );
            ui.label(
                egui::RichText::new(format!(
                    "viewport {:.0}×{:.0} · {} closed view(s)",
                    self.viewport_size.x,
                    self.viewport_size.y,
                    self.closed_panes.len()
                ))
                .color(theme::TEXT_FAINT)
                .size(11.0),
            );
        });

        ui.separator();
        ui.label(egui::RichText::new("Selection").strong());
        match self.selection_numbers() {
            Some((label, rows)) => {
                ui.label(egui::RichText::new(label).color(theme::ACCENT).size(11.5));
                egui::Grid::new("metrics-selection-grid").num_columns(2).striped(true).spacing([12.0, 2.0]).show(ui, |ui| {
                    for (key, value) in rows {
                        ui.label(egui::RichText::new(key).color(theme::TEXT_DIM));
                        ui.monospace(value);
                        ui.end_row();
                    }
                });
            }
            None => {
                ui.label(egui::RichText::new("nothing selected").weak().size(11.0));
            }
        }
    }

    /// The numbers of the selected object, for the metrics table.
    fn selection_numbers(&self) -> Option<(String, Vec<(&'static str, String)>)> {
        match self.selection.clone()? {
            Selection::Bone(name) => {
                let bone = self.project.bones.iter().find(|b| b.name == name)?;
                let mut rows = vec![
                    ("parent", bone.parent.clone().unwrap_or_else(|| "—".into())),
                    ("length", format!("{:.2}", bone.length())),
                    ("setup x / y", format!("{:.2} / {:.2}", bone.x(), bone.y())),
                ];
                if let Some(index) = self.pose.bone_index(&name) {
                    let view = &self.pose.bones[index];
                    rows.push(("world x / y", format!("{:.2} / {:.2}", view.mat.world_x, view.mat.world_y)));
                    rows.push(("world angle", format!("{:.2}°", view.mat.world_angle().to_degrees())));
                }
                Some((format!("bone {name}"), rows))
            }
            Selection::Slot(name) => {
                let slot = self.project.slots.iter().find(|s| s.name == name)?;
                let color = parse_color(slot.color.as_deref());
                let mut rows = vec![
                    ("bone", slot.bone.clone()),
                    ("attachment", slot.attachment.clone().unwrap_or_else(|| "—".into())),
                    ("color", format_color(color)),
                    ("blend", slot.blend.clone().unwrap_or_else(|| "normal".into())),
                ];
                if let Some(dark) = &slot.dark {
                    rows.push(("dark", format_color(parse_color(Some(dark)))));
                }
                if let Some(index) = self.pose.slot_index(&name) {
                    rows.push(("draw order", index.to_string()));
                }
                Some((format!("slot {name}"), rows))
            }
            Selection::Attachment(slot, name) => {
                let att = self.attachment_of(&slot, &name)?;
                let mut rows = vec![
                    ("slot", slot.clone()),
                    ("kind", format!("{:?}", att.kind())),
                    ("vertices", ops::mesh_vertex_count(&att).to_string()),
                    ("triangles", att.triangles.as_ref().map(|t| t.len() / 3).unwrap_or(0).to_string()),
                    ("weighted", if att.is_weighted() { "yes".into() } else { "no".to_string() }),
                    ("uvs", att.uvs.as_ref().map(|u| u.len() / 2).unwrap_or(0).to_string()),
                ];
                if att.path.is_some() {
                    rows.push(("path", att.path.clone().unwrap_or_default()));
                }
                if att.kind() == rig2d_core::model::AttachmentKind::Path {
                    rows.push(("path points", ops::path_vertex_count(&att).to_string()));
                }
                Some((format!("attachment {slot}/{name}"), rows))
            }
            Selection::Constraint(kind, name) => {
                let (bones, target) = match kind {
                    ConstraintKind::Ik => self
                        .project
                        .ik
                        .iter()
                        .find(|c| c.name == name)
                        .map(|c| (c.bones.clone(), c.target.clone()))
                        .unwrap_or_default(),
                    ConstraintKind::Transform => self
                        .project
                        .transform
                        .iter()
                        .find(|c| c.name == name)
                        .map(|c| (c.bones.clone(), c.target.clone()))
                        .unwrap_or_default(),
                    ConstraintKind::Path => self
                        .project
                        .path
                        .iter()
                        .find(|c| c.name == name)
                        .map(|c| (c.bones.clone(), c.target.clone()))
                        .unwrap_or_default(),
                };
                Some((
                    format!("{} constraint {name}", constraint_label(kind)),
                    vec![
                        ("bones", if bones.is_empty() { "—".into() } else { bones.join(", ") }),
                        ("target", if target.is_empty() { "—".into() } else { target }),
                    ],
                ))
            }
            Selection::Physics(name) => {
                let data = self.project.physics.iter().find(|c| c.name == name)?;
                Some((
                    format!("physics {name}"),
                    vec![
                        ("bone", data.bone.clone().unwrap_or_else(|| "—".into())),
                        ("strength", format!("{:.1}", data.strength.unwrap_or(100.0))),
                        ("damping", format!("{:.2}", data.damping.unwrap_or(1.0))),
                        ("gravity", format!("{:.1}", data.gravity.unwrap_or(0.0))),
                        ("mix / inertia", format!("{:.2} / {:.2}", data.mix.unwrap_or(1.0), data.inertia.unwrap_or(1.0))),
                        ("fps", format!("{}", data.fps.unwrap_or(60))),
                    ],
                ))
            }
            Selection::Animation(name) => {
                let anim = self.project.animations.get(&name)?;
                let channels = keys::animation_channels(anim);
                let key_count: usize = channels.iter().map(|c| c.keys.len()).sum();
                Some((
                    format!("animation {name}"),
                    vec![
                        ("duration", format!("{:.3} s", self.project.animation_duration(&name))),
                        ("channels", channels.len().to_string()),
                        ("keys", key_count.to_string()),
                        ("deform groups", anim.deform.len().to_string()),
                    ],
                ))
            }
        }
    }

    /// A clone of the attachment authored under `slot`, from the active skin.
    fn attachment_of(&self, slot: &str, name: &str) -> Option<AttachmentData> {
        self.project.skin(None).and_then(|s| s.attachments.get(slot)).and_then(|g| g.get(name)).cloned()
    }

    // --- slot color ---------------------------------------------------------
    /// Spine's Slot Color view: every slot's tint, its hex form, the blend mode and
    /// a key button that writes the tint into the animation at the playhead.
    pub fn slot_color_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Slot Color");
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("keying into {}", if self.animation.is_empty() { "—" } else { &self.animation }))
                    .weak()
                    .size(11.0),
            );
        });
        ui.separator();

        let mut hexes = ui.data_mut(|d| d.get_temp_mut_or_default::<HexBuffers>(hex_buffers_id()).clone());
        let mut edits: Vec<(usize, SlotEdit)> = Vec::new();
        let mut select: Option<String> = None;
        let mut key_slot: Option<String> = None;

        egui::ScrollArea::vertical().id_salt("slot-color-scroll").auto_shrink([false, false]).show(ui, |ui| {
            if self.project.slots.is_empty() {
                ui.label(egui::RichText::new("the rig has no slots yet").weak());
            }
            for (index, slot) in self.project.slots.iter().enumerate() {
                let selected = matches!(&self.selection, Some(Selection::Slot(n)) if n == &slot.name);
                let current = slot.color.clone().unwrap_or_else(|| "ffffffff".into());
                let parsed = parse_color(Some(&current));
                let mut edit = SlotEdit::default();

                ui.horizontal(|ui| {
                    // Swatch: the light colour of the tint.
                    let mut srgba = color32(parsed);
                    let alpha = egui::widgets::color_picker::Alpha::OnlyBlend;
                    if egui::widgets::color_picker::color_edit_button_srgba(ui, &mut srgba, alpha).changed() {
                        let c = [srgba.r() as f64 / 255.0, srgba.g() as f64 / 255.0, srgba.b() as f64 / 255.0, srgba.a() as f64 / 255.0];
                        edit.color = Some(format_color(c));
                    }
                    // A two-colour slot carries a second swatch.
                    if let Some(dark) = slot.dark.clone() {
                        let mut srgba = color32(parse_color(Some(&dark)));
                        if egui::widgets::color_picker::color_edit_button_srgba(ui, &mut srgba, alpha).changed() {
                            let c = [srgba.r() as f64 / 255.0, srgba.g() as f64 / 255.0, srgba.b() as f64 / 255.0, srgba.a() as f64 / 255.0];
                            edit.dark = Some(format_color(c));
                        }
                    }
                    let response = ui.selectable_label(selected, egui::RichText::new(&slot.name).monospace());
                    if response.clicked() {
                        select = Some(slot.name.clone());
                    }
                    response.on_hover_text(format!("bone {} · attachment {}", slot.bone, slot.attachment.clone().unwrap_or_else(|| "—".into())));
                });

                ui.horizontal(|ui| {
                    // Hex field, buffered so typing is not interrupted by a rebuild.
                    let mut buffer = hexes.buffers.get(&slot.name).cloned().unwrap_or_else(|| current.clone());
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut buffer)
                            .desired_width(72.0)
                            .font(egui::TextStyle::Monospace)
                            .hint_text("rrggbbaa"),
                    );
                    if response.changed() {
                        if let Some(hex) = normalise_hex(&buffer) {
                            if hex != current {
                                edit.color = Some(hex);
                            }
                        }
                    }
                    if response.lost_focus() {
                        buffer = current.clone();
                    }
                    hexes.buffers.insert(slot.name.clone(), buffer);

                    let blend = slot.blend.clone().unwrap_or_else(|| "normal".into());
                    egui::ComboBox::from_id_salt(("slot-blend", index)).width(88.0).selected_text(blend.clone()).show_ui(ui, |ui| {
                        for mode in ["normal", "additive", "multiply", "screen"] {
                            if ui.selectable_label(blend == mode, mode).clicked() && blend != mode {
                                edit.blend = Some(mode.to_string());
                            }
                        }
                    });

                    let can_key = !self.animation.is_empty();
                    if ui.add_enabled(can_key, egui::Button::new("key").small()).on_hover_text("key this colour at the playhead").clicked() {
                        key_slot = Some(slot.name.clone());
                    }
                });

                if !edit.is_empty() {
                    edits.push((index, edit));
                }
                ui.add_space(1.0);
            }
        });
        ui.data_mut(|d| *d.get_temp_mut_or_default::<HexBuffers>(hex_buffers_id()) = hexes);

        if let Some(name) = select {
            self.selection = Some(Selection::Slot(name));
        }
        for (index, edit) in edits {
            self.apply_slot_edit(index, edit);
        }
        if let Some(name) = key_slot {
            self.key_slot_color_at(&name);
        }

        ui.separator();
        ui.label(
            egui::RichText::new("the swatch edits `color`, the second swatch `dark`; `key` writes a colour timeline")
                .weak()
                .size(10.5),
        );
    }

    /// Write one slot's pending colour / blend change, as one undo step.
    fn apply_slot_edit(&mut self, index: usize, edit: SlotEdit) {
        if edit.is_empty() {
            return;
        }
        let Some(name) = self.project.slots.get(index).map(|s| s.name.clone()) else { return };
        self.snapshot();
        if let Some(slot) = self.project.slots.get_mut(index) {
            if let Some(color) = edit.color {
                slot.color = Some(color);
            }
            if let Some(dark) = edit.dark {
                slot.dark = if dark.is_empty() { None } else { Some(dark) };
            }
            if let Some(blend) = edit.blend {
                slot.blend = Some(blend);
            }
        }
        self.status = format!("{name}: slot colour");
        self.refresh();
    }

    /// Key a slot's current tint at the playhead — Slot Color ▸ Key.
    fn key_slot_color_at(&mut self, slot: &str) {
        if self.animation.is_empty() {
            self.status = "no animation to key into".into();
            return;
        }
        let Some(data) = self.project.slots.iter().find(|s| s.name == slot).cloned() else { return };
        let color = data.color.clone().unwrap_or_else(|| "ffffffff".into());
        self.snapshot();
        keys::key_slot_color(&mut self.project, &self.animation, slot, self.time, &color, data.dark.as_deref(), None);
        self.status = format!("keyed {slot} colour at {:.3}s", self.time);
        self.refresh();
    }

    // --- outline ------------------------------------------------------------
    /// Spine's Outline view: the whole project as an indented, clickable list.
    pub fn outline_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Outline");
        ui.label(egui::RichText::new("the project's objects, top to bottom").weak().size(11.0));
        ui.separator();
        let mut clicked: Option<Selection> = None;
        egui::ScrollArea::vertical().id_salt("outline-scroll").auto_shrink([false, false]).show(ui, |ui| {
            for (title, rows) in self.outline_sections() {
                egui::CollapsingHeader::new(egui::RichText::new(&title).strong().size(12.0))
                    .default_open(true)
                    .id_salt(("outline-section", title.clone()))
                    .show(ui, |ui| {
                        if rows.is_empty() {
                            ui.label(egui::RichText::new("empty").weak().size(11.0));
                            return;
                        }
                        for row in rows {
                            let indent = "  ".repeat(row.depth);
                            let text = egui::RichText::new(format!("{indent}{}", row.text)).monospace().color(row.color);
                            let selected = matches!((&self.selection, &row.target), (Some(a), Some(b)) if a == b);
                            if ui.selectable_label(selected, text).clicked() {
                                clicked = row.target.clone();
                            }
                        }
                    });
            }
        });
        if let Some(target) = clicked {
            self.status = format!("selected {}", target.label());
            self.selection = Some(target);
        }
    }

    /// Every section of the outline, as owned rows, so the UI can be drawn while
    /// `self` is only borrowed immutably.
    fn outline_sections(&self) -> Vec<(String, Vec<OutlineRow>)> {
        let mut sections: Vec<(String, Vec<OutlineRow>)> = Vec::new();

        // Bones, indented by hierarchy depth.
        let mut bones: Vec<OutlineRow> = Vec::new();
        for bone in &self.project.bones {
            let depth = bone_depth(&self.project, &bone.name);
            let parent = bone.parent.clone().unwrap_or_else(|| "—".into());
            bones.push(OutlineRow::new(
                depth,
                format!("{}   ({})", bone.name, parent),
                Some(Selection::Bone(bone.name.clone())),
                theme::BONE,
            ));
        }
        sections.push((format!("Bones ({})", self.project.bones.len()), bones));

        // Slots: the bone they hang off and the attachment they show.
        let mut slots: Vec<OutlineRow> = Vec::new();
        for slot in &self.project.slots {
            slots.push(OutlineRow::new(
                0,
                format!("{}  ← {}  [{}]", slot.name, slot.bone, slot.attachment.clone().unwrap_or_else(|| "—".into())),
                Some(Selection::Slot(slot.name.clone())),
                theme::MESH,
            ));
        }
        sections.push((format!("Slots ({})", self.project.slots.len()), slots));

        // Attachments of the active skin, one row each.
        let mut attachments: Vec<OutlineRow> = Vec::new();
        let mut attachment_total = 0usize;
        if let Some(skin) = self.project.skin(None) {
            for (slot_name, group) in &skin.attachments {
                for (name, att) in group {
                    attachment_total += 1;
                    let weighted = if att.is_weighted() { "weighted" } else { "" };
                    attachments.push(OutlineRow::new(
                        1,
                        format!("{slot_name}/{name}  {:?} {weighted}", att.kind()),
                        Some(Selection::Attachment(slot_name.clone(), name.clone())),
                        theme::TEXT_DIM,
                    ));
                }
            }
        }
        sections.push((format!("Attachments ({attachment_total})"), attachments));

        // Constraints: kind plus the bones they drive.
        let mut constraints: Vec<OutlineRow> = Vec::new();
        for c in &self.project.ik {
            constraints.push(OutlineRow::new(
                0,
                format!("ik  {}  → {}  [{}]", c.name, c.target, c.bones.join(", ")),
                Some(Selection::Constraint(ConstraintKind::Ik, c.name.clone())),
                theme::ACCENT,
            ));
        }
        for c in &self.project.transform {
            constraints.push(OutlineRow::new(
                0,
                format!("transform  {}  → {}  [{}]", c.name, c.target, c.bones.join(", ")),
                Some(Selection::Constraint(ConstraintKind::Transform, c.name.clone())),
                theme::ACCENT,
            ));
        }
        for c in &self.project.path {
            constraints.push(OutlineRow::new(
                0,
                format!("path  {}  → slot {}", c.name, c.target),
                Some(Selection::Constraint(ConstraintKind::Path, c.name.clone())),
                theme::ACCENT,
            ));
        }
        let constraint_total = constraints.len();
        sections.push((format!("Constraints ({constraint_total})"), constraints));

        let mut physics: Vec<OutlineRow> = Vec::new();
        for c in &self.project.physics {
            physics.push(OutlineRow::new(
                0,
                format!("physics  {}  on {}", c.name, c.bone.clone().unwrap_or_else(|| "—".into())),
                Some(Selection::Physics(c.name.clone())),
                theme::KEY,
            ));
        }
        sections.push((format!("Physics ({})", self.project.physics.len()), physics));

        let mut skins: Vec<OutlineRow> = Vec::new();
        for skin in &self.project.skins {
            let attachments: usize = skin.attachments.values().map(|g| g.len()).sum();
            let active = if skin.name == self.project.editor.active_skin { " ✱" } else { "" };
            skins.push(OutlineRow::new(
                0,
                format!("{}{active}  {attachments} attachment(s), {} slot(s)", skin.name, skin.attachments.len()),
                None,
                if active.is_empty() { theme::TEXT_DIM } else { theme::ACCENT },
            ));
        }
        sections.push((format!("Skins ({})", self.project.skins.len()), skins));

        let mut animations: Vec<OutlineRow> = Vec::new();
        for (name, anim) in &self.project.animations {
            let channels = keys::animation_channels(anim);
            let key_count: usize = channels.iter().map(|c| c.keys.len()).sum();
            animations.push(OutlineRow::new(
                0,
                format!(
                    "{name}  {:.3}s  {} ch / {key_count} keys",
                    self.project.animation_duration(name),
                    channels.len()
                ),
                Some(Selection::Animation(name.clone())),
                if *name == self.animation { theme::KEY } else { theme::TEXT_DIM },
            ));
        }
        sections.push((format!("Animations ({})", self.project.animations.len()), animations));

        sections
    }

    // --- animations ---------------------------------------------------------
    /// Spine's Animations view: search, list, switch, add, rename, delete.
    pub fn animations_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Animations");
        let mut search = ui.data_mut(|d| d.get_temp_mut_or_default::<AnimSearch>(anim_search_id()).clone());
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut search.text).desired_width(190.0).hint_text("search…"));
            if ui.small_button("×").on_hover_text("clear the filter").clicked() {
                search.text.clear();
            }
        });
        ui.separator();

        let needle = search.text.trim().to_ascii_lowercase();
        let names: Vec<String> = self
            .project
            .animations
            .keys()
            .filter(|name| needle.is_empty() || name.to_ascii_lowercase().contains(&needle))
            .cloned()
            .collect();

        let mut switch: Option<String> = None;
        let mut rename: Option<(Selection, String)> = None;
        let mut delete: Option<String> = None;

        egui::ScrollArea::vertical().id_salt("animations-scroll").max_height(320.0).auto_shrink([false, false]).show(ui, |ui| {
            if names.is_empty() {
                let message = if needle.is_empty() { "no animations yet" } else { "no animation matches the filter" };
                ui.label(egui::RichText::new(message).weak().size(11.0));
            }
            for name in &names {
                let Some(anim) = self.project.animations.get(name) else { continue };
                let channels = keys::animation_channels(anim);
                let key_count: usize = channels.iter().map(|c| c.keys.len()).sum();
                let duration = self.project.animation_duration(name);
                let active = *name == self.animation;
                ui.horizontal(|ui| {
                    let label = format!("{name}   {duration:.2}s · {} ch · {key_count} keys", channels.len());
                    let response = ui.selectable_label(active, egui::RichText::new(label).monospace());
                    if response.clicked() {
                        switch = Some(name.clone());
                    }
                    if response.double_clicked() {
                        rename = Some((Selection::Animation(name.clone()), name.clone()));
                    }
                    response.on_hover_text("click to switch, double-click to rename");
                    if ui.add_enabled(active, egui::Button::new("del").small()).on_hover_text("delete this animation").clicked() {
                        delete = Some(name.clone());
                    }
                });
            }
        });

        ui.data_mut(|d| *d.get_temp_mut_or_default::<AnimSearch>(anim_search_id()) = search);

        if let Some(name) = switch {
            self.animation = name.clone();
            self.time = 0.0;
            self.selection = Some(Selection::Animation(name));
            self.refresh();
        }
        if let Some((selection, buffer)) = rename {
            self.rename_buffer = Some((selection, buffer));
        }
        if let Some(name) = delete {
            self.selection = Some(Selection::Animation(name));
            self.delete_selected();
        }

        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("+ new").clicked() {
                let name = ops::unique_name(self.project.animations.keys().map(|k| k.as_str()), "anim");
                self.new_animation(&name);
            }
            if ui.add_enabled(self.selection.is_some(), egui::Button::new("rename")).clicked() {
                if let Some(selection) = self.selection.clone() {
                    let buffer = match &selection {
                        Selection::Animation(n) => n.clone(),
                        other => other.label(),
                    };
                    self.rename_buffer = Some((selection, buffer));
                }
            }
            if ui.add_enabled(self.selection.is_some(), egui::Button::new("duplicate")).clicked() {
                self.duplicate_selected();
            }
        });

        ui.add_space(4.0);
        // The preview line: what the transport is playing.
        let duration = self.project.animation_duration(&self.animation);
        let channels = self
            .project
            .animations
            .get(&self.animation)
            .map(|a| keys::animation_channels(a).len())
            .unwrap_or(0);
        ui.label(
            egui::RichText::new(format!(
                "{}  {duration:.3}s · {channels} channels · {:.0} fps",
                if self.animation.is_empty() { "—".into() } else { self.animation.clone() },
                self.fps()
            ))
            .color(theme::KEY)
            .monospace(),
        );
        ui.label(
            egui::RichText::new(format!("{:.0} frame(s) at {:.0} fps · {:.3}s in", duration * self.fps(), self.fps(), self.time))
                .color(theme::TEXT_FAINT)
                .size(10.5),
        );
    }

    // --- weights ------------------------------------------------------------
    /// Spine's Weights view: the brush and the weight operations.
    pub fn weights_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Weights");
        let bones: Vec<String> = self.project.bones.iter().map(|b| b.name.clone()).collect();
        ui.horizontal(|ui| {
            ui.label("bone");
            egui::ComboBox::from_id_salt("weights-bone")
                .width(150.0)
                .selected_text(if self.brush_bone.is_empty() { "—".to_string() } else { self.brush_bone.clone() })
                .show_ui(ui, |ui| {
                    for bone in &bones {
                        if ui.selectable_label(self.brush_bone == *bone, bone).clicked() {
                            self.brush_bone = bone.clone();
                        }
                    }
                });
            if ui.small_button("pick").on_hover_text("use the selected bone").clicked() {
                if let Some(Selection::Bone(name)) = &self.selection {
                    self.brush_bone = name.clone();
                }
            }
        });
        // The brush mirrors the picker, as the viewport paints with `brush.bone`.
        self.brush.bone = self.brush_bone.clone();

        ui.add(egui::Slider::new(&mut self.brush.radius, 2.0..=400.0).text("radius"));
        ui.add(egui::Slider::new(&mut self.brush.strength, 0.0..=1.0).text("strength"));

        let mut prefs = ui.data_mut(|d| d.get_temp_mut_or_default::<BrushPrefs>(brush_prefs_id()).clone());
        ui.horizontal(|ui| {
            ui.label("falloff");
            ui.add(egui::Slider::new(&mut prefs.falloff, 0.0..=2.0).show_value(true));
        })
        .response
        .on_hover_text("feather preset: 1 is the core brush's linear falloff");
        ui.data_mut(|d| *d.get_temp_mut_or_default::<BrushPrefs>(brush_prefs_id()) = prefs.clone());

        ui.horizontal(|ui| {
            ui.label("mode");
            for (mode, label) in [(BrushMode::Add, "Add"), (BrushMode::Replace, "Replace"), (BrushMode::Remove, "Remove")] {
                if ui.selectable_label(self.brush.mode == mode, label).clicked() {
                    self.brush.mode = mode;
                    self.tool = Tool::Weights;
                }
            }
        });

        ui.separator();
        let target = match &self.selection {
            Some(Selection::Attachment(slot, name)) => Some((slot.clone(), name.clone())),
            _ => None,
        };
        let weighted = target
            .as_ref()
            .and_then(|(slot, name)| self.attachment_of(slot, name))
            .map(|att| att.is_weighted())
            .unwrap_or(false);
        ui.label(
            egui::RichText::new(match &target {
                Some((slot, name)) => format!("mesh {slot}/{name}"),
                None => "no mesh attachment selected".into(),
            })
            .weak()
            .size(11.0),
        );

        let mut bind = false;
        let mut clear = false;
        let mut smooth = false;
        let mut normalise = false;
        let mut limit = false;
        let mut prune = false;
        let mut select_bones = false;

        ui.horizontal_wrapped(|ui| {
            let has_target = target.is_some();
            bind = ui.add_enabled(has_target, egui::Button::new("Bind")).on_hover_text("weight the mesh to the skeleton").clicked();
            clear = ui.add_enabled(weighted, egui::Button::new("Remove")).on_hover_text("drop every weight").clicked();
            smooth = ui.add_enabled(weighted, egui::Button::new("Smooth")).clicked();
            normalise = ui.add_enabled(weighted, egui::Button::new("Normalize")).clicked();
            limit = ui.add_enabled(weighted, egui::Button::new("Limit 4")).clicked();
            prune = ui.add_enabled(weighted, egui::Button::new("Prune")).on_hover_text("keep the two strongest bones").clicked();
            select_bones = ui.add_enabled(!self.brush_bone.is_empty(), egui::Button::new("Select Bones")).clicked();
        });

        ui.separator();
        ui.checkbox(&mut self.show_weights, "Overlay");
        ui.label(
            egui::RichText::new("the overlay paints each vertex by its dominant bone")
                .weak()
                .size(10.5),
        );

        if select_bones {
            self.selection = Some(Selection::Bone(self.brush_bone.clone()));
            self.tool = Tool::Weights;
            self.status = format!("brush bone {}", self.brush_bone);
        }
        if let Some((slot, name)) = target {
            if bind {
                // Binding a region needs a mesh first, so generate one when the
                // attachment has no vertices yet.
                let is_region = self.attachment_of(&slot, &name).map(|a| a.vertices.is_none()).unwrap_or(false);
                if is_region {
                    self.region_to_mesh(&slot, &name);
                }
                self.auto_bind(&slot, &name);
            }
            if clear {
                self.selection = Some(Selection::Attachment(slot.clone(), name.clone()));
                self.weight_op(crate::app::WeightOp::Clear);
            }
            if smooth {
                self.selection = Some(Selection::Attachment(slot.clone(), name.clone()));
                self.weight_op(crate::app::WeightOp::Smooth);
            }
            if normalise {
                self.selection = Some(Selection::Attachment(slot.clone(), name.clone()));
                self.weight_op(crate::app::WeightOp::Normalize);
            }
            if limit {
                self.selection = Some(Selection::Attachment(slot.clone(), name.clone()));
                self.weight_op(crate::app::WeightOp::Limit);
            }
            if prune {
                self.prune_weights(&slot, &name);
            }
        }

        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(format!(
                "brush: {} · r {:.0} · s {:.2} · {}",
                if self.brush_bone.is_empty() { "—" } else { &self.brush_bone },
                self.brush.radius,
                self.brush.strength,
                match self.brush.mode {
                    BrushMode::Add => "add",
                    BrushMode::Replace => "replace",
                    BrushMode::Remove => "remove",
                }
            ))
            .color(theme::TEXT_DIM)
            .size(10.5),
        );
    }

    /// Keep the two strongest influences per vertex — Weights ▸ Prune.
    fn prune_weights(&mut self, slot: &str, name: &str) {
        let Some(att) = self.attachment_of(slot, name) else { return };
        if !att.is_weighted() {
            self.status = format!("{name} is not weighted");
            return;
        }
        self.snapshot();
        let mut pruned = 0usize;
        if let Some(target) = self.attachment_mut(slot, name) {
            pruned = ops::limit_weights(target, 2);
            ops::normalize_weights(target);
        }
        self.status = format!("pruned {pruned} vertices of {name} to 2 bones");
        self.refresh();
    }

    // --- mesh tools ---------------------------------------------------------
    /// Spine's Mesh Tools view: the mesh produced from a region, and its editing.
    pub fn mesh_tools_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Mesh Tools");
        let target = match &self.selection {
            Some(Selection::Attachment(slot, name)) => Some((slot.clone(), name.clone())),
            _ => None,
        };
        let att = target.as_ref().and_then(|(slot, name)| self.attachment_of(slot, name));
        match (&target, &att) {
            (Some((slot, name)), Some(attachment)) => {
                ui.label(egui::RichText::new(format!("{slot}/{name}")).monospace().color(theme::ACCENT));
                ui.label(
                    egui::RichText::new(format!(
                        "{:?} · {} vertices · {} triangles · {}",
                        attachment.kind(),
                        ops::mesh_vertex_count(attachment),
                        attachment.triangles.as_ref().map(|t| t.len() / 3).unwrap_or(0),
                        if attachment.is_weighted() { "weighted" } else { "unweighted" }
                    ))
                    .weak()
                    .size(11.0),
                );
            }
            (Some((slot, name)), None) => {
                ui.label(egui::RichText::new(format!("{slot}/{name} is not in the active skin")).weak());
            }
            _ => {
                ui.label(egui::RichText::new("select a mesh attachment").weak().size(11.0));
            }
        }
        ui.separator();

        let is_region = att.as_ref().map(|a| a.kind() == rig2d_core::model::AttachmentKind::Region).unwrap_or(false);
        let has_vertices = att.as_ref().map(|a| a.vertices.is_some()).unwrap_or(false);
        let unweighted = att.as_ref().map(|a| a.vertices.is_some() && !a.is_weighted()).unwrap_or(false);

        let mut generate = false;
        let mut retriangulate = false;
        let mut freeze = false;
        let mut reset = false;

        ui.horizontal_wrapped(|ui| {
            generate = ui.add_enabled(is_region, egui::Button::new("Generate")).on_hover_text("build a mesh from the region").clicked();
            retriangulate = ui.add_enabled(has_vertices, egui::Button::new("Retriangulate")).clicked();
            freeze = ui.add_enabled(unweighted, egui::Button::new("Freeze")).on_hover_text("bake the posed shape into the vertices").clicked();
            reset = ui.add_enabled(has_vertices, egui::Button::new("Reset")).on_hover_text("drop this attachment's deform keys").clicked();
        });

        ui.horizontal(|ui| {
            ui.checkbox(&mut self.show_mesh, "Wireframe");
            let mut edit = self.tool == Tool::Mesh;
            if ui.checkbox(&mut edit, "Edit Mesh").changed() {
                self.tool = if edit { Tool::Mesh } else { Tool::Select };
            }
        });

        ui.horizontal(|ui| {
            if ui.button("Dim").on_hover_text("dim the other attachments").clicked() {
                self.show_images = true;
                self.show_mesh = true;
                self.show_weights = false;
                self.status = "dimmed the other attachments".into();
            }
            if ui.button("Isolate").on_hover_text("show only the meshes").clicked() {
                self.show_images = false;
                self.show_bones = false;
                self.show_weights = false;
                self.show_mesh = true;
                self.status = "isolated the meshes".into();
            }
            if ui.button("Show all").on_hover_text("back to the normal view").clicked() {
                self.show_images = true;
                self.show_bones = true;
                self.show_mesh = true;
                self.status = "all attachments shown".into();
            }
        });

        if let Some((slot, name)) = target {
            if generate {
                self.region_to_mesh(&slot, &name);
            }
            if retriangulate {
                self.triangulate(&slot, &name);
            }
            if freeze {
                self.freeze_mesh(&slot, &name);
            }
            if reset {
                self.reset_mesh_deform(&slot, &name);
            }
        }

        ui.separator();
        ui.label(
            egui::RichText::new(format!(
                "Q adds a vertex at the cursor, W deletes one · wireframe {}",
                if self.show_mesh { "on" } else { "off" }
            ))
            .weak()
            .size(10.5),
        );
    }

    /// Mesh Tools ▸ Freeze: write the currently posed vertices back as the mesh's
    /// rest shape. Weighted meshes are skinned from bone space, so they are skipped.
    fn freeze_mesh(&mut self, slot: &str, name: &str) {
        let Some(att) = self.attachment_of(slot, name) else { return };
        if att.vertices.is_none() || att.is_weighted() {
            self.status = format!("{name}: only unweighted meshes can be frozen");
            return;
        }
        let local = {
            let sk = Skeleton::new(&self.project);
            match sk.slot_index(slot) {
                Some(index) => sk.att_local_vertices(index, &att),
                None => return,
            }
        };
        if local.is_empty() {
            self.status = format!("{name}: nothing to freeze");
            return;
        }
        self.snapshot();
        if let Some(target) = self.attachment_mut(slot, name) {
            target.vertices = Some(local.clone());
        }
        self.status = format!("froze {} vertices of {name}", local.len() / 2);
        self.refresh();
    }

    /// Mesh Tools ▸ Reset: drop the deform keys of this attachment in the current
    /// animation, which puts the mesh back on its setup shape.
    fn reset_mesh_deform(&mut self, slot: &str, name: &str) {
        let keyed = self
            .project
            .animations
            .get(&self.animation)
            .and_then(|anim| anim.deform.get(slot))
            .map(|map| map.contains_key(name))
            .unwrap_or(false);
        if !keyed {
            self.status = format!("{name} has no deform keys to reset");
            return;
        }
        self.snapshot();
        if let Some(anim) = self.project.animations.get_mut(&self.animation) {
            if let Some(map) = anim.deform.get_mut(slot) {
                map.remove(name);
            }
            if anim.deform.get(slot).is_some_and(|m| m.is_empty()) {
                anim.deform.remove(slot);
            }
        }
        self.status = format!("reset the deform of {name}");
        self.refresh();
    }

    // --- skins --------------------------------------------------------------
    /// Spine's Skins view: switch, create, duplicate, rename and delete skins.
    pub fn skins_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Skins");
        ui.label(
            egui::RichText::new(format!("active: {}", self.project.editor.active_skin))
                .weak()
                .size(11.0),
        );
        ui.separator();

        let mut activate: Option<String> = None;
        let mut edit_rename: Option<String> = None;
        let mut rename = ui.data_mut(|d| d.get_temp_mut_or_default::<SkinRename>(skin_rename_id()).clone());
        let mut commit: Option<(String, String)> = None;

        egui::ScrollArea::vertical().id_salt("skins-scroll").auto_shrink([false, false]).show(ui, |ui| {
            if self.project.skins.is_empty() {
                ui.label(egui::RichText::new("no skins").weak());
            }
            for skin in &self.project.skins {
                let active = skin.name == self.project.editor.active_skin;
                let attachments: usize = skin.attachments.values().map(|g| g.len()).sum();
                ui.horizontal(|ui| {
                    let label = format!("{}{}  {attachments} att · {} slots", if active { "✱ " } else { "" }, skin.name, skin.attachments.len());
                    if ui.selectable_label(active, egui::RichText::new(label).monospace()).clicked() {
                        activate = Some(skin.name.clone());
                    }
                    if ui.small_button("✎").on_hover_text("rename this skin").clicked() {
                        edit_rename = Some(skin.name.clone());
                    }
                });
                if rename.target == skin.name {
                    ui.horizontal(|ui| {
                        let response = ui.add(egui::TextEdit::singleline(&mut rename.buffer).desired_width(140.0));
                        if ui.small_button("ok").clicked()
                            || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        {
                            commit = Some((skin.name.clone(), rename.buffer.clone()));
                            rename.target.clear();
                        }
                        if ui.small_button("cancel").clicked() {
                            rename.target.clear();
                        }
                    });
                }
            }
        });

        if let Some(name) = edit_rename {
            rename.target = name.clone();
            rename.buffer = name;
        }
        if rename.target.is_empty() {
            rename.buffer.clear();
        }
        ui.data_mut(|d| *d.get_temp_mut_or_default::<SkinRename>(skin_rename_id()) = rename);

        if let Some(name) = activate {
            self.activate_skin(&name);
        }
        if let Some((old, new)) = commit {
            self.rename_skin(&old, &new);
        }

        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button("New").clicked() {
                let name = ops::unique_name(self.project.skins.iter().map(|s| s.name.as_str()), "skin");
                self.snapshot();
                self.project.skins.push(rig2d_core::model::Skin { name: name.clone(), ..Default::default() });
                self.project.editor.active_skin = name.clone();
                self.status = format!("new skin {name}");
                self.refresh();
            }
            if ui.button("Duplicate").clicked() {
                let name = self.duplicate_skin();
                if let Some(name) = name {
                    self.status = format!("duplicated the skin to {name}");
                }
            }
            let can_delete = self.project.skins.len() > 1;
            if ui.add_enabled(can_delete, egui::Button::new("Delete")).on_hover_text("a rig keeps at least one skin").clicked() {
                self.delete_active_skin();
            }
        });

        ui.add_space(4.0);
        let total: usize = self.project.skins.iter().map(|s| s.attachments.values().map(|g| g.len()).sum::<usize>()).sum();
        ui.label(
            egui::RichText::new(format!("{} skin(s) · {total} attachment(s) in all", self.project.skins.len()))
                .color(theme::TEXT_DIM)
                .size(10.5),
        );
    }

    /// Make a skin the one the viewport resolves attachments from.
    fn activate_skin(&mut self, name: &str) {
        if self.project.editor.active_skin == name && self.project.skins.iter().any(|s| s.name == name) {
            return;
        }
        if !self.project.skins.iter().any(|s| s.name == name) {
            return;
        }
        self.snapshot();
        self.project.editor.active_skin = name.to_string();
        self.status = format!("skin {name}");
        self.refresh();
    }

    /// Copy the active skin under a fresh name, and switch to the copy.
    fn duplicate_skin(&mut self) -> Option<String> {
        let source = self.project.skins.iter().find(|s| s.name == self.project.editor.active_skin).cloned()?;
        let name = ops::unique_name(self.project.skins.iter().map(|s| s.name.as_str()), &format!("{}2", source.name));
        self.snapshot();
        self.project.skins.push(rig2d_core::model::Skin { name: name.clone(), ..source });
        self.project.editor.active_skin = name.clone();
        self.refresh();
        Some(name)
    }

    /// Drop the active skin, keeping at least one behind.
    fn delete_active_skin(&mut self) {
        if self.project.skins.len() <= 1 {
            self.status = "a rig keeps at least one skin".into();
            return;
        }
        let name = self.project.editor.active_skin.clone();
        self.snapshot();
        self.project.skins.retain(|s| s.name != name);
        self.project.editor.active_skin = self.project.skins.first().map(|s| s.name.clone()).unwrap_or_default();
        self.status = format!("deleted skin {name}");
        self.refresh();
    }

    /// Rename a skin and keep the active pointer on it.
    fn rename_skin(&mut self, old: &str, new: &str) {
        let new = new.trim();
        if new.is_empty() || new == old {
            return;
        }
        if self.project.skins.iter().any(|s| s.name == new) {
            self.status = format!("a skin called {new} already exists");
            return;
        }
        self.snapshot();
        if let Some(skin) = self.project.skins.iter_mut().find(|s| s.name == old) {
            skin.name = new.to_string();
        }
        if self.project.editor.active_skin == old {
            self.project.editor.active_skin = new.to_string();
        }
        self.status = format!("renamed skin {old} → {new}");
        self.refresh();
    }

    // --- settings -----------------------------------------------------------
    /// File ▸ Settings: the preferences that also go to disk.
    pub fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings;
        let mut close = false;
        egui::Window::new("Settings")
            .open(&mut open)
            .resizable(true)
            .default_width(430.0)
            .default_height(520.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().id_salt("settings-scroll").auto_shrink([false, false]).show(ui, |ui| {
                    egui::CollapsingHeader::new("General").default_open(true).id_salt("settings-general").show(ui, |ui| {
                        egui::Grid::new("settings-general-grid").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                            ui.label("auto key");
                            ui.checkbox(&mut self.autokey, "key edits as they are made");
                            ui.end_row();
                            ui.label("loop");
                            ui.checkbox(&mut self.looped, "playback wraps");
                            ui.end_row();
                            ui.label("physics");
                            ui.checkbox(&mut self.simulate_physics, "simulate while playing");
                            ui.end_row();
                            ui.label("speed");
                            ui.add(egui::DragValue::new(&mut self.speed).speed(0.05).range(-4.0..=8.0).prefix("x ").fixed_decimals(2));
                            ui.end_row();
                            ui.label("default fps");
                            ui.monospace(format!("{:.0}", self.fps()));
                            ui.end_row();
                            ui.label("mode");
                            let mode = if self.setup_mode { "Setup" } else { "Animate" };
                            if ui.selectable_label(true, mode).on_hover_text("ctrl+TAB switches mode").clicked() {
                                self.toggle_mode();
                            }
                            ui.end_row();
                            ui.label("axes");
                            egui::ComboBox::from_id_salt("settings-axis").selected_text(self.axis.label()).show_ui(ui, |ui| {
                                for mode in [AxisMode::Local, AxisMode::Parent, AxisMode::World] {
                                    if ui.selectable_label(self.axis == mode, mode.label()).clicked() {
                                        self.axis = mode;
                                    }
                                }
                            });
                            ui.end_row();
                        });
                    });

                    egui::CollapsingHeader::new("Viewport").default_open(true).id_salt("settings-viewport").show(ui, |ui| {
                        ui.checkbox(&mut self.show_bones, "Bones");
                        ui.checkbox(&mut self.show_images, "Images");
                        ui.checkbox(&mut self.show_mesh, "Meshes");
                        ui.checkbox(&mut self.show_weights, "Weights overlay");
                        ui.checkbox(&mut self.show_grid, "Grid");
                        ui.checkbox(&mut self.show_ghost, "Ghosting");
                        ui.horizontal(|ui| {
                            ui.label("zoom");
                            ui.add(egui::DragValue::new(&mut self.camera.zoom).speed(0.01).range(0.05..=40.0).prefix("x ").fixed_decimals(2));
                            if ui.small_button("fit").clicked() {
                                self.frame_all();
                            }
                            if ui.small_button("100%").clicked() {
                                self.camera.zoom = 1.0;
                            }
                        });
                        ui.label(
                            egui::RichText::new("background: the fixed checkerboard of the editor look")
                                .color(theme::TEXT_FAINT)
                                .size(10.5),
                        );
                    });

                    egui::CollapsingHeader::new("Views").default_open(false).id_salt("settings-views").show(ui, |ui| {
                        let list: &[ViewPane] = if self.setup_mode { &ViewPane::SETUP } else { &ViewPane::ANIMATE };
                        ui.horizontal_wrapped(|ui| {
                            for pane in list.iter().copied() {
                                let mut open_pane = !self.closed_panes.contains(&pane);
                                if ui.checkbox(&mut open_pane, pane.label()).on_hover_text(pane.hotkey()).changed() {
                                    if open_pane {
                                        self.closed_panes.retain(|p| *p != pane);
                                        self.pane = pane;
                                    } else if !self.closed_panes.contains(&pane) {
                                        self.closed_panes.push(pane);
                                    }
                                }
                            }
                        });
                    });

                    egui::CollapsingHeader::new("Appearance").default_open(false).id_salt("settings-appearance").show(ui, |ui| {
                        egui::Grid::new("settings-appearance-grid").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                            ui.label("theme");
                            ui.monospace("Spine dark");
                            ui.end_row();
                            ui.label("row height");
                            ui.monospace(format!("{:.0} px", theme::ROW_HEIGHT));
                            ui.end_row();
                            ui.label("accent");
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("     ").background_color(theme::ACCENT));
                                ui.monospace("#5696d6");
                            });
                            ui.end_row();
                            ui.label("panel");
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("     ").background_color(theme::PANEL));
                                ui.monospace("#343434");
                            });
                            ui.end_row();
                        });
                    });

                    egui::CollapsingHeader::new("Files").default_open(true).id_salt("settings-files").show(ui, |ui| {
                        let mut open_recent: Option<std::path::PathBuf> = None;
                        ui.label(egui::RichText::new("recent").color(theme::TEXT_DIM));
                        if self.settings.recent.is_empty() {
                            ui.label(egui::RichText::new("  nothing opened yet").weak().size(11.0));
                        }
                        for path in self.settings.recent.clone() {
                            let name = std::path::Path::new(&path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| path.clone());
                            if ui.selectable_label(false, egui::RichText::new(format!("  {name}")).monospace()).on_hover_text(&path).clicked() {
                                open_recent = Some(std::path::PathBuf::from(&path));
                            }
                        }
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label("image folder");
                            ui.monospace(
                                self.image_dir
                                    .as_ref()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_else(|| "—".into()),
                            );
                        });
                        ui.horizontal(|ui| {
                            if ui.button("choose folder…").clicked() {
                                if let Some(dir) = rfd::FileDialog::new()
                                    .set_directory(self.image_dir_or_project().unwrap_or_else(|| std::path::PathBuf::from(".")))
                                    .pick_folder()
                                {
                                    self.image_dir = Some(dir);
                                    self.drop_textures();
                                    self.status = "image folder changed".into();
                                }
                            }
                            if ui.button("reload images").clicked() {
                                self.drop_textures();
                                self.status = "textures dropped".into();
                            }
                        });
                        ui.label(
                            egui::RichText::new(format!(
                                "project: {}",
                                self.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "never saved".into())
                            ))
                            .weak()
                            .size(10.5),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "last atlas: {}",
                                self.project
                                    .editor
                                    .atlas
                                    .as_ref()
                                    .map(|a| a.name.clone())
                                    .filter(|n| !n.is_empty())
                                    .or_else(|| self.settings.last_atlas.clone())
                                    .unwrap_or_else(|| "—".into())
                            ))
                            .weak()
                            .size(10.5),
                        );
                        if let Some(path) = open_recent {
                            self.open_path(&path);
                        }
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                    ui.label(
                        egui::RichText::new(format!("{} · {} undo step(s)", self.title(), self.undo.len()))
                            .weak()
                            .size(10.5),
                    );
                });
            });
        if close || !open {
            self.show_settings = false;
        }
    }

    // --- texture packer -----------------------------------------------------
    /// File ▸ Texture Packer: the options the packer runs with, and the atlas
    /// import / export buttons.
    pub fn packer_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_packer;
        let mut close = false;
        egui::Window::new("Texture Packer")
            .open(&mut open)
            .resizable(true)
            .default_width(420.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().id_salt("packer-scroll").auto_shrink([false, false]).show(ui, |ui| {
                    egui::CollapsingHeader::new("Page").default_open(true).id_salt("packer-page").show(ui, |ui| {
                        egui::Grid::new("packer-page-grid").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                            ui.label("max width");
                            ui.add(egui::DragValue::new(&mut self.pack.max_width).speed(4.0).range(16.0..=8192.0));
                            ui.end_row();
                            ui.label("max height");
                            ui.add(egui::DragValue::new(&mut self.pack.max_height).speed(4.0).range(16.0..=8192.0));
                            ui.end_row();
                            ui.label("padding");
                            ui.add(egui::DragValue::new(&mut self.pack.padding).speed(0.5).range(0.0..=64.0));
                            ui.end_row();
                            ui.label("edge padding");
                            ui.checkbox(&mut self.pack.edge_padding, "");
                            ui.end_row();
                            ui.label("rotation");
                            ui.checkbox(&mut self.pack.rotation, "allow 90°");
                            ui.end_row();
                            ui.label("power of two");
                            ui.checkbox(&mut self.pack.pot, "");
                            ui.end_row();
                            ui.label("square");
                            ui.checkbox(&mut self.pack.square, "");
                            ui.end_row();
                            ui.label("multiple of four");
                            ui.checkbox(&mut self.pack.multiple_of_four, "");
                            ui.end_row();
                            ui.label("min width");
                            ui.add(egui::DragValue::new(&mut self.pack.min_width).speed(1.0).range(1.0..=4096.0));
                            ui.end_row();
                            ui.label("min height");
                            ui.add(egui::DragValue::new(&mut self.pack.min_height).speed(1.0).range(1.0..=4096.0));
                            ui.end_row();
                            ui.label("page name");
                            ui.add(egui::TextEdit::singleline(&mut self.pack.page_name).desired_width(150.0));
                            ui.end_row();
                        });
                    });

                    egui::CollapsingHeader::new("Atlas output").default_open(true).id_salt("packer-atlas").show(ui, |ui| {
                        egui::Grid::new("packer-atlas-grid").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                            for (label, field) in [("filter min", 0usize), ("filter mag", 1)] {
                                ui.label(label);
                                let current = if field == 0 { self.atlas_write.filter_min.clone() } else { self.atlas_write.filter_mag.clone() };
                                egui::ComboBox::from_id_salt(("packer-filter", field)).selected_text(current.clone()).show_ui(ui, |ui| {
                                    for option in ["Nearest", "Linear", "MipMap", "MipMapNearestLinear", "MipMapLinearLinear"] {
                                        if ui.selectable_label(current == option, option).clicked() {
                                            if field == 0 {
                                                self.atlas_write.filter_min = option.to_string();
                                            } else {
                                                self.atlas_write.filter_mag = option.to_string();
                                            }
                                        }
                                    }
                                });
                                ui.end_row();
                            }
                            for (label, field) in [("wrap x", 0usize), ("wrap y", 1)] {
                                ui.label(label);
                                let current = if field == 0 { self.atlas_write.wrap_x.clone() } else { self.atlas_write.wrap_y.clone() };
                                egui::ComboBox::from_id_salt(("packer-wrap", field)).selected_text(current.clone()).show_ui(ui, |ui| {
                                    for option in ["none", "repeat", "mirror"] {
                                        if ui.selectable_label(current == option, option).clicked() {
                                            if field == 0 {
                                                self.atlas_write.wrap_x = option.to_string();
                                            } else {
                                                self.atlas_write.wrap_y = option.to_string();
                                            }
                                        }
                                    }
                                });
                                ui.end_row();
                            }
                            ui.label("premultiply");
                            ui.checkbox(&mut self.atlas_write.premultiply_alpha, "alpha");
                            ui.end_row();
                        });
                    });

                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Pack").on_hover_text("pack the active skin's regions").clicked() {
                            self.pack_atlas();
                            self.refresh();
                        }
                        if ui.button("Import atlas…").clicked() {
                            self.import_atlas();
                        }
                        if ui.button("Export atlas…").clicked() {
                            self.export_atlas();
                        }
                    });

                    ui.separator();
                    match &self.project.editor.atlas {
                        Some(atlas) => {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}: {} page(s), {} region(s)",
                                    if atlas.name.is_empty() { "atlas" } else { &atlas.name },
                                    atlas.pages.len(),
                                    atlas.regions.len()
                                ))
                                .color(theme::TEXT_DIM)
                                .size(11.0),
                            );
                            for page in atlas.pages.iter().take(6) {
                                ui.label(
                                    egui::RichText::new(format!("  {}  {:.0}×{:.0}", page.file, page.width, page.height))
                                        .monospace()
                                        .size(10.5)
                                        .color(theme::TEXT_FAINT),
                                );
                            }
                        }
                        None => {
                            ui.label(egui::RichText::new("no atlas loaded").weak().size(11.0));
                        }
                    }
                    if let Some((kind, path)) = &self.last_export {
                        ui.label(
                            egui::RichText::new(format!("last export: {kind} → {path}"))
                                .weak()
                                .size(10.0),
                        );
                    }
                });
                ui.separator();
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        if close || !open {
            self.show_packer = false;
        }
    }

    // --- preview ------------------------------------------------------------
    /// Spine's Preview view: plays the rig runtime-style, with several animations
    /// mixed at once.
    ///
    /// The canvas re-evaluates the skeleton itself instead of drawing `self.pose`,
    /// because the point of the view is to show a *blend* of tracks rather than the
    /// single animation the editor is keying. The transport is the app's own clock,
    /// so the pose keeps advancing while the user works in other views.
    pub fn preview_view(&mut self, ui: &mut egui::Ui) {
        let mut state = ui.data_mut(|d| d.get_temp_mut_or_default::<PreviewState>(preview_state_id()).clone());
        state.sync(&self.animation);

        let animations: Vec<String> = self.project.animations.keys().cloned().collect();
        let duration = preview_duration(&self.project, &state.tracks, &self.animation);

        let canvas_h = (ui.available_height() - 34.0).max(140.0);
        let right_w = (ui.available_width() * 0.42).clamp(120.0, 210.0);

        let mut play: Option<String> = None;
        let mut scrub: Option<f64> = None;
        let mut set_animation: Option<String> = None;

        ui.horizontal_top(|ui| {
            // --- canvas -----------------------------------------------------
            let canvas_w = (ui.available_width() - right_w - 8.0).max(90.0);
            let (rect, _response) = ui.allocate_exact_size(egui::vec2(canvas_w, canvas_h), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0.0, theme::VIEW_BG);
            // A light checker so the canvas reads as a runtime viewport.
            let step = 16.0;
            let mut row = 0;
            let mut y = rect.top();
            while y < rect.bottom() {
                let mut col = 0;
                let mut x = rect.left();
                while x < rect.right() {
                    if (row + col) % 2 == 0 {
                        painter.rect_filled(
                            egui::Rect::from_min_max(egui::pos2(x, y), egui::pos2((x + step).min(rect.right()), (y + step).min(rect.bottom()))),
                            0.0,
                            theme::CHECKER_B,
                        );
                    }
                    col += 1;
                    x += step;
                }
                row += 1;
                y += step;
            }
            self.draw_preview(&painter, rect, &state);

            if state.hide_controls {
                return;
            }
            // --- right column ----------------------------------------------
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("Animations").strong().size(11.5));
                egui::ScrollArea::vertical()
                    .id_salt("preview-anims")
                    .max_height(canvas_h * 0.46)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for name in &animations {
                            let on_track = state.tracks.iter().any(|t| &t.animation == name);
                            let current = *name == self.animation;
                            let text = egui::RichText::new(name).monospace().size(11.0);
                            let text = if current { text.color(theme::KEY) } else { text };
                            if ui.selectable_label(on_track, text).on_hover_text("click to play on the active track").clicked() {
                                play = Some(name.clone());
                            }
                        }
                        if animations.is_empty() {
                            ui.label(egui::RichText::new("no animations").weak().size(11.0));
                        }
                    });

                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Mix").size(11.0));
                    ui.add(egui::Slider::new(&mut state.mix, 0.0..=1.0).show_value(true).max_decimals(2));
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Speed").size(11.0));
                    let mut percent = (self.speed * 100.0) as f32;
                    if ui.add(egui::Slider::new(&mut percent, -300.0..=300.0).suffix(" %").show_value(true)).changed() {
                        self.speed = percent as f64 / 100.0;
                    }
                });
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut self.looped, "Loop").changed() {
                        // The app's transport owns looping; nothing else to do.
                    }
                    ui.checkbox(&mut state.show_bones, "Bones");
                });

                ui.separator();
                ui.label(egui::RichText::new(format!("Tracks ({})", state.tracks.len())).strong().size(11.0));
                egui::ScrollArea::vertical().id_salt("preview-tracks").auto_shrink([false, false]).show(ui, |ui| {
                    let count = state.tracks.len();
                    for index in 0..count {
                        let active = index == state.active_track;
                        ui.horizontal(|ui| {
                            let label = egui::RichText::new(format!("{index}")).monospace().size(11.0);
                            if ui.selectable_label(active, label).on_hover_text("active track").clicked() {
                                state.active_track = index;
                            }
                            let track = &mut state.tracks[index];
                            if track.animation.is_empty() {
                                ui.label(egui::RichText::new("—").weak().size(11.0));
                            } else {
                                ui.label(egui::RichText::new(&track.animation).monospace().size(11.0));
                            }
                            if !track.animation.is_empty() && ui.small_button("×").on_hover_text("clear this track").clicked() {
                                track.animation.clear();
                            }
                        });
                        if !state.tracks[index].animation.is_empty() {
                            ui.horizontal(|ui| {
                                let track = &mut state.tracks[index];
                                ui.add(egui::Slider::new(&mut track.mix, 0.0..=1.0).show_value(true).max_decimals(2));
                                // Spine hides alpha / hold previous / additive for track 0:
                                // it is the base pose the others mix into.
                                if index > 0 {
                                    ui.checkbox(&mut track.additive, "add");
                                }
                            });
                        }
                    }
                });
            });
        });

        if let Some(name) = play {
            // Spec: left click sets the animation on the active track, clicking the
            // same animation again clears it (setEmptyAnimation).
            let active = state.active_track.min(state.tracks.len().saturating_sub(1));
            let already = state.tracks.get(active).map(|t| t.animation == name).unwrap_or(false);
            if let Some(track) = state.tracks.get_mut(active) {
                if already {
                    track.animation.clear();
                } else {
                    track.animation = name.clone();
                    track.mix = state.mix;
                }
            }
            if !already {
                set_animation = Some(name);
            }
        }
        if let Some(name) = set_animation {
            self.animation = name.clone();
            self.time = 0.0;
            self.selection = Some(Selection::Animation(name));
            self.refresh();
        }

        ui.data_mut(|d| *d.get_temp_mut_or_default::<PreviewState>(preview_state_id()) = state.clone());

        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(if self.playing { "❚❚" } else { "▶" }).on_hover_text("play / pause").clicked() {
                self.playing = !self.playing;
            }
            if ui.button("■").on_hover_text("stop").clicked() {
                self.playing = false;
            }
            let mut time = self.time;
            let label = format!("{time:.3} / {duration:.3}s");
            if ui
                .add(egui::Slider::new(&mut time, 0.0..=duration.max(1e-3)).show_value(false).text(label))
                .changed()
            {
                scrub = Some(time);
            }
            ui.checkbox(&mut state.hide_controls, "Hide controls");
        });
        ui.data_mut(|d| *d.get_temp_mut_or_default::<PreviewState>(preview_state_id()) = state);

        if let Some(time) = scrub {
            self.time = time;
            self.playing = false;
            self.refresh();
        }
    }

    /// Draw the previewed pose into `rect`: attachment outlines, then the bones of
    /// the blended tracks.
    fn draw_preview(&self, painter: &egui::Painter, rect: egui::Rect, state: &PreviewState) {
        let pose = preview_pose(&self.project, &state.tracks, &self.animation, self.time);
        let view = FitView::new(rect, pose.bounds());

        // Attachments: the primary track's geometry as flat outlines, so the view
        // reads as a runtime render without needing any textures.
        for geo in &pose.geometry {
            match geo {
                AttachmentGeometry::Region { matrix, width, height, .. } => {
                    let corners = [(-width / 2.0, -height / 2.0), (width / 2.0, -height / 2.0), (width / 2.0, height / 2.0), (-width / 2.0, height / 2.0)];
                    let points: Vec<egui::Pos2> = corners.iter().map(|(x, y)| {
                        let (wx, wy) = matrix.apply(*x, *y);
                        view.to_screen(wx, wy)
                    }).collect();
                    painter.add(egui::Shape::convex_polygon(
                        points,
                        color32(geo.color()).gamma_multiply(0.35),
                        egui::Stroke::new(1.0_f32, color32(geo.color())),
                    ));
                }
                AttachmentGeometry::Mesh { world, triangles, .. } => {
                    for tri in triangles.chunks(3) {
                        if tri.len() < 3 {
                            continue;
                        }
                        let points: Vec<egui::Pos2> = tri
                            .iter()
                            .map(|&i| view.to_screen(world[i as usize * 2], world[i as usize * 2 + 1]))
                            .collect();
                        let mut line = points.clone();
                        line.push(points[0]);
                        painter.add(egui::Shape::line(line, egui::Stroke::new(1.0_f32, color32(geo.color()).gamma_multiply(0.8))));
                    }
                }
                AttachmentGeometry::Outline { world, .. } => {
                    let points: Vec<egui::Pos2> = (0..world.len()).step_by(2).map(|i| view.to_screen(world[i], world[i + 1])).collect();
                    if points.len() > 1 {
                        let mut line = points.clone();
                        line.push(points[0]);
                        painter.add(egui::Shape::line(line, egui::Stroke::new(1.0_f32, color32(geo.color()))));
                    }
                }
                AttachmentGeometry::Point { world, .. } => {
                    painter.circle_filled(view.to_screen(world[0], world[1]), 2.5, color32(geo.color()));
                }
                AttachmentGeometry::Missing { .. } => {}
            }
        }

        if !state.show_bones {
            return;
        }
        for bone in &pose.bones {
            if bone.length <= 1e-6 {
                continue;
            }
            let (tx, ty) = bone.tip();
            painter.line_segment(
                [view.to_screen(bone.x, bone.y), view.to_screen(tx, ty)],
                egui::Stroke::new(1.4_f32, theme::BONE),
            );
            painter.circle_filled(view.to_screen(bone.x, bone.y), 2.0, theme::BONE_SELECTED);
        }
    }

    // --- playback -----------------------------------------------------------
    /// Spine's Playback view: the transport, frame stepping and the loop marks.
    pub fn playback_view(&mut self, ui: &mut egui::Ui) {
        let mut state = ui.data_mut(|d| d.get_temp_mut_or_default::<PlaybackState>(playback_state_id()).clone());
        ui.heading("Playback");
        let (first, last) = self.animation_key_bounds();
        let duration = self.project.animation_duration(&self.animation);
        let fps = self.fps().max(1e-6);

        ui.horizontal(|ui| {
            if ui.button("◀◀").on_hover_text("play backward (A)").clicked() {
                self.playback_direction(false);
            }
            if ui.button("◀").on_hover_text("previous key (S)").clicked() {
                self.step_key(false);
            }
            if ui.add(egui::Button::new(if self.playing { "❚❚" } else { "▶" })).on_hover_text("play forward (D)").clicked() {
                if self.playing {
                    self.playing = false;
                } else {
                    self.playback_direction(true);
                }
            }
            if ui.button("■").on_hover_text("stop").clicked() {
                self.playing = false;
                self.status = "stopped".into();
            }
            if ui.button("▶").on_hover_text("next key (W)").clicked() {
                self.step_key(true);
            }
            if ui.button("▶▶").on_hover_text("play forward fast").clicked() {
                self.playback_direction(true);
                self.speed = (self.speed.abs() * 2.0).min(8.0);
            }
        });

        ui.horizontal(|ui| {
            if ui.add_enabled(first.is_some(), egui::Button::new("|◀")).on_hover_text("first key (Q)").clicked() {
                self.goto_key_edge(false);
            }
            if ui.add_enabled(last.is_some(), egui::Button::new("▶|")).on_hover_text("last key (E)").clicked() {
                self.goto_key_edge(true);
            }
            ui.separator();
            if ui.button("−10").on_hover_text("back ten frames (shift+F)").clicked() {
                self.step_frame(-10.0);
                self.snap_stepped(&state);
            }
            if ui.button("−1").on_hover_text("back one frame (F)").clicked() {
                self.step_frame(-1.0);
                self.snap_stepped(&state);
            }
            if ui.button("+1").on_hover_text("forward one frame (R)").clicked() {
                self.step_frame(1.0);
                self.snap_stepped(&state);
            }
            if ui.button("+10").on_hover_text("forward ten frames (shift+R)").clicked() {
                self.step_frame(10.0);
                self.snap_stepped(&state);
            }
        });

        ui.separator();
        ui.horizontal(|ui| {
            let mut stepped = state.stepped;
            if ui.checkbox(&mut stepped, "Stepped").on_hover_text("snap every time change to the frame grid").changed() {
                state.stepped = stepped;
            }
            let mut accum = state.accumulate;
            if ui.checkbox(&mut accum, "Interpolated").on_hover_text("evaluate between keys").changed() {
                state.accumulate = accum;
            }
            if !state.stepped {
                ui.label(egui::RichText::new("interpolating").weak().size(10.5));
            } else {
                ui.label(egui::RichText::new(format!("stepping at {:.0} fps", fps)).color(theme::TEXT_FAINT).size(10.5));
            }
        });

        ui.horizontal(|ui| {
            ui.label("speed");
            let mut speed = self.speed;
            if ui.add(egui::Slider::new(&mut speed, -4.0..=8.0).show_value(true).max_decimals(2).suffix("×")).changed() {
                self.speed = speed;
            }
            if ui.small_button("1×").clicked() {
                self.speed = 1.0;
            }
            ui.checkbox(&mut self.looped, "loop");
        });

        ui.separator();
        // --- loop marks -----------------------------------------------------
        ui.label(egui::RichText::new("Loop marks").strong().size(11.5));
        ui.horizontal(|ui| {
            if ui.button("Start ← now").on_hover_text("set the loop start at the playhead").clicked() {
                self.set_loop_mark(true);
            }
            ui.add(
                egui::DragValue::new(&mut self.loop_start)
                    .speed(0.01)
                    .range(0.0..=duration.max(0.0))
                    .suffix(" s")
                    .fixed_decimals(3),
            );
        });
        ui.horizontal(|ui| {
            if ui.button("End ← now").on_hover_text("set the loop end at the playhead").clicked() {
                self.set_loop_mark(false);
            }
            ui.add(
                egui::DragValue::new(&mut self.loop_end)
                    .speed(0.01)
                    .range(0.0..=duration.max(0.0))
                    .suffix(" s")
                    .fixed_decimals(3),
            );
        });
        ui.horizontal(|ui| {
            if ui.small_button("clear marks").clicked() {
                self.loop_start = 0.0;
                self.loop_end = 0.0;
                self.status = "loop marks cleared".into();
            }
            let span = (self.loop_end - self.loop_start).max(0.0);
            ui.label(egui::RichText::new(format!("range {span:.3}s")).color(theme::TEXT_DIM).size(10.5));
        });

        ui.separator();
        // --- timeline readout ------------------------------------------------
        let mut time = self.time;
        if ui
            .add(egui::Slider::new(&mut time, 0.0..=duration.max(1e-3)).show_value(false).text("time"))
            .changed()
        {
            self.time = time.max(0.0);
            self.playing = false;
            self.refresh();
        }
        let frame = self.time * fps;
        ui.label(
            egui::RichText::new(format!(
                "frame {:.0} of {:.0} · {:.3}s / {:.3}s · {} key(s)",
                frame,
                duration * fps,
                self.time,
                duration,
                self.animation_key_count()
            ))
            .monospace()
            .size(10.5)
            .color(theme::TEXT_DIM),
        );
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("keys").weak().size(10.5));
            ui.monospace(match (first, last) {
                (Some(a), Some(b)) => format!("{a:.3}s … {b:.3}s"),
                _ => "—".to_string(),
            });
        });
        ui.data_mut(|d| *d.get_temp_mut_or_default::<PlaybackState>(playback_state_id()) = state);
    }

    /// Snap the playhead to the frame grid when the Playback view is stepped.
    fn snap_stepped(&mut self, state: &PlaybackState) {
        if !state.stepped {
            return;
        }
        let fps = self.fps().max(1e-6);
        self.time = keys::quantize(self.time, fps).max(0.0);
        self.refresh();
    }

    /// Playback ▸ Play forward / Play backward. The app's transport advances with
    /// `self.speed`, so the direction is the sign of that speed.
    fn playback_direction(&mut self, forward: bool) {
        let magnitude = self.speed.abs().max(0.05);
        self.speed = if forward { magnitude } else { -magnitude };
        self.playing = true;
        self.status = if forward { "playing forward".into() } else { "playing backward".into() };
    }

    /// Playback ▸ First Key / Last Key.
    fn goto_key_edge(&mut self, forward: bool) {
        let (first, last) = self.animation_key_bounds();
        let target = if forward { last } else { first };
        let Some(time) = target else {
            self.status = "the animation has no keys".into();
            return;
        };
        self.playing = false;
        self.time = time.max(0.0);
        self.refresh();
        self.status = format!("{} key at {:.3}s", if forward { "last" } else { "first" }, self.time);
    }

    /// Playback ▸ Set Loop Start / Set Loop End at the playhead.
    fn set_loop_mark(&mut self, start: bool) {
        let time = self.time.max(0.0);
        if start {
            self.loop_start = time;
        } else {
            self.loop_end = time;
        }
        self.status = format!("loop {:.3}s … {:.3}s", self.loop_start, self.loop_end);
    }

    /// First and last keyed time of the current animation.
    fn animation_key_bounds(&self) -> (Option<f64>, Option<f64>) {
        let Some(anim) = self.project.animations.get(&self.animation) else { return (None, None) };
        let mut first: Option<f64> = None;
        let mut last: Option<f64> = None;
        for channel in keys::animation_channels(anim) {
            for index in 0..channel.keys.len() {
                let time = channel.keys.time_at(index);
                first = Some(first.map_or(time, |value: f64| value.min(time)));
                last = Some(last.map_or(time, |value: f64| value.max(time)));
            }
        }
        (first, last)
    }

    /// How many keys the current animation holds, for the Playback readout.
    fn animation_key_count(&self) -> usize {
        self.project
            .animations
            .get(&self.animation)
            .map(|anim| keys::animation_channels(anim).iter().map(|c| c.keys.len()).sum())
            .unwrap_or(0)
    }

    // --- audio --------------------------------------------------------------
    /// Spine's Audio view: the event keys that carry audio, with their volume and
    /// balance, and a waveform sketch of where they land on the timeline.
    pub fn audio_view(&mut self, ui: &mut egui::Ui) {
        let mut state = ui.data_mut(|d| d.get_temp_mut_or_default::<AudioState>(audio_state_id()).clone());
        ui.heading("Audio");
        ui.horizontal(|ui| {
            ui.label("master");
            ui.add(egui::Slider::new(&mut state.master, 0.0..=1.0).show_value(true).max_decimals(2));
            if ui.small_button("100%").clicked() {
                state.master = 1.0;
            }
        });
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(format!("{} audio event(s) in {} animation(s)", self.audio_event_total(), self.audio_rows().len())).weak().size(10.5));
        });
        ui.separator();

        // --- waveform placeholder ------------------------------------------
        let rows = self.audio_rows();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 84.0), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::CHROME_DARK);
        let plot = egui::Rect::from_min_max(egui::pos2(rect.left() + 4.0, rect.top() + 4.0), egui::pos2(rect.right() - 4.0, rect.bottom() - 4.0));
        let span = self.pose.duration.max(1e-3);
        // Frame ticks.
        let tick = egui::Stroke::new(1.0_f32, theme::GRID);
        let mut t = 0.0;
        while t <= span {
            let x = plot.left() + (t / span) as f32 * plot.width();
            painter.line_segment([egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())], tick);
            t += span / 8.0;
        }
        let draw_wave = |y_center: f32, half: f32, color: egui::Color32, time: f64, amplitude: f64| {
            // A deterministic envelope around the event time: this is a placeholder
            // for a decoded clip, not real audio data.
            let width = 0.12;
            let steps = 22;
            for step in 0..steps {
                let u = step as f64 / steps as f64;
                let at = time - width / 2.0 + width * u;
                if at < 0.0 || at > span {
                    continue;
                }
                let envelope = (1.0 - (u * 2.0 - 1.0).abs()).max(0.0);
                let wobble = 0.45 + 0.55 * ((u * 11.0).sin().abs() * (u * 4.0).cos().abs());
                let h = (half as f64 * envelope * wobble * amplitude.clamp(0.0, 1.0)) as f32;
                let x = plot.left() + (at / span) as f32 * plot.width();
                painter.line_segment([egui::pos2(x, y_center - h), egui::pos2(x, y_center + h)], egui::Stroke::new(1.6_f32, color));
            }
        };
        let mut lane = 0;
        for (_, events) in &rows {
            let y = plot.top() + 10.0 + (lane % 3) as f32 * 22.0;
            for event in events {
                draw_wave(y, 9.0, event.color, event.time, event.volume * state.master as f64);
            }
            lane += 1;
        }
        // Playhead.
        let head = plot.left() + (self.time / span).clamp(0.0, 1.0) as f32 * plot.width();
        painter.line_segment([egui::pos2(head, plot.top()), egui::pos2(head, plot.bottom())], egui::Stroke::new(1.0_f32, theme::PLAYHEAD));
        if rows.iter().all(|(_, events)| events.is_empty()) {
            painter.text(
                plot.center(),
                egui::Align2::CENTER_CENTER,
                "no audio events keyed in this project",
                egui::FontId::proportional(11.0),
                theme::TEXT_FAINT,
            );
        }

        ui.add_space(2.0);
        egui::ScrollArea::vertical().id_salt("audio-scroll").auto_shrink([false, false]).show(ui, |ui| {
            for (animation, events) in &rows {
                let active = *animation == self.animation;
                let title = format!("{animation}  ({} event(s))", events.len());
                egui::CollapsingHeader::new(egui::RichText::new(title).strong().size(11.5).color(if active { theme::KEY } else { theme::TEXT }))
                    .default_open(active)
                    .id_salt(("audio-anim", animation.clone()))
                    .show(ui, |ui| {
                        egui::Grid::new(("audio-grid", animation.clone())).num_columns(5).striped(true).spacing([10.0, 2.0]).show(ui, |ui| {
                            for event in events {
                                ui.label(egui::RichText::new("    ").background_color(event.color));
                                if ui.selectable_label((self.time - event.time).abs() < 1e-6, egui::RichText::new(&event.name).monospace().size(11.0)).on_hover_text("jump to this key").clicked() {
                                    // Applied after the loop, through the action below.
                                    self.time = event.time;
                                    self.playing = false;
                                    self.status = format!("audio event {} at {:.3}s", event.name, event.time);
                                }
                                ui.monospace(format!("{:.3}s", event.time));
                                ui.label(egui::RichText::new(format!("vol {:.0}%", (event.volume * state.master as f64 * 100.0).round())).size(10.5));
                                ui.label(egui::RichText::new(format!("bal {:+.2}", event.balance)).size(10.5).color(theme::TEXT_DIM));
                                ui.end_row();
                            }
                        });
                    });
            }
            if rows.is_empty() {
                ui.label(egui::RichText::new("key events on the `events` channel to see them here").weak().size(11.0));
            }
        });
        ui.data_mut(|d| *d.get_temp_mut_or_default::<AudioState>(audio_state_id()) = state);
    }

    /// Every animation's audio events, with the values the keys carry.
    fn audio_rows(&self) -> Vec<(String, Vec<AudioRow>)> {
        let mut out: Vec<(String, Vec<AudioRow>)> = Vec::new();
        for (name, anim) in &self.project.animations {
            // Events are a channel like any other ("events"); the model keeps the
            // volume and balance those keys carry, which the flattened channel does
            // not expose.
            let Some(channel) = keys::animation_channels(anim).into_iter().find(|c| c.kind == "events") else { continue };
            if channel.keys.is_empty() {
                continue;
            }
            let keys_vec = anim.events.as_deref().unwrap_or(&[]);
            let events: Vec<AudioRow> = (0..channel.keys.len())
                .map(|index| {
                    let key = keys_vec.get(index);
                    let event_name = key.map(|k| k.name.clone()).unwrap_or_else(|| format!("event{index}"));
                    AudioRow {
                        color: event_color(&event_name),
                        name: event_name,
                        time: channel.keys.time_at(index),
                        volume: key.and_then(|k| k.volume).unwrap_or(1.0),
                        balance: key.and_then(|k| k.balance).unwrap_or(0.0),
                    }
                })
                .collect();
            out.push((name.clone(), events));
        }
        out
    }

    fn audio_event_total(&self) -> usize {
        self.audio_rows().iter().map(|(_, events)| events.len()).sum()
    }
}

// --- preview helpers --------------------------------------------------------

fn preview_state_id() -> egui::Id {
    egui::Id::new("rig2d-preview-state")
}

fn playback_state_id() -> egui::Id {
    egui::Id::new("rig2d-playback-state")
}

fn audio_state_id() -> egui::Id {
    egui::Id::new("rig2d-audio-state")
}

/// One track of the Preview view: an animation, how strongly it is mixed in, and
/// whether it adds to the pose underneath instead of taking a share of it.
#[derive(Clone, Debug)]
struct PreviewTrack {
    animation: String,
    mix: f32,
    additive: bool,
}

impl Default for PreviewTrack {
    fn default() -> Self {
        Self { animation: String::new(), mix: 0.25, additive: false }
    }
}

/// Preview view state: tracks, the active one, and the mix applied to the next
/// animation played — Spine's `previewMix`, default 0.25.
#[derive(Clone, Debug)]
struct PreviewState {
    tracks: Vec<PreviewTrack>,
    active_track: usize,
    mix: f32,
    show_bones: bool,
    hide_controls: bool,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self { tracks: vec![PreviewTrack::default()], active_track: 0, mix: 0.25, show_bones: true, hide_controls: false }
    }
}

impl PreviewState {
    /// Keep track 0 pointing at the app's animation, and open a fresh row once the
    /// last one is in use (Spine grows the list to 15 tracks).
    fn sync(&mut self, animation: &str) {
        if self.tracks.is_empty() {
            self.tracks.push(PreviewTrack::default());
        }
        if self.tracks[0].animation.is_empty() && !animation.is_empty() {
            self.tracks[0].animation = animation.to_string();
            self.tracks[0].mix = 1.0;
        }
        if self.active_track >= self.tracks.len() {
            self.active_track = 0;
        }
        let last_used = self.tracks.last().map(|t| !t.animation.is_empty()).unwrap_or(false);
        if last_used && self.tracks.len() < 15 {
            self.tracks.push(PreviewTrack { mix: self.mix, ..Default::default() });
        }
    }
}

/// Playback view state: whether time changes snap to the frame grid.
#[derive(Clone, Debug, Default)]
struct PlaybackState {
    stepped: bool,
    accumulate: bool,
}

/// Audio view state: the master volume the view applies to every event.
#[derive(Clone, Debug)]
struct AudioState {
    master: f32,
}

impl Default for AudioState {
    fn default() -> Self {
        Self { master: 1.0 }
    }
}

/// One audio event row of the Audio view.
struct AudioRow {
    name: String,
    time: f64,
    volume: f64,
    balance: f64,
    color: egui::Color32,
}

/// Audio events get a swatch each so their waveforms are tellable apart; the theme
/// has no semantic colour for "5th audio event", so the palette lives here.
const EVENT_COLORS: [egui::Color32; 6] = [
    egui::Color32::from_rgb(126, 200, 120),
    egui::Color32::from_rgb(214, 118, 196),
    egui::Color32::from_rgb(226, 168, 92),
    egui::Color32::from_rgb(110, 190, 226),
    egui::Color32::from_rgb(160, 140, 226),
    egui::Color32::from_rgb(226, 208, 120),
];

fn event_color(name: &str) -> egui::Color32 {
    let hash = name.bytes().fold(0usize, |acc, byte| acc.wrapping_mul(31).wrapping_add(byte as usize));
    EVENT_COLORS[hash % EVENT_COLORS.len()]
}

/// One bone of a previewed pose, in world space with the length and angle kept
/// apart so two poses can be blended without the bone shrinking.
#[derive(Clone, Debug)]
struct PreviewBone {
    x: f64,
    y: f64,
    angle: f64,
    length: f64,
}

impl PreviewBone {
    fn tip(&self) -> (f64, f64) {
        (self.x + self.angle.cos() * self.length, self.y + self.angle.sin() * self.length)
    }
}

/// The posed rig the Preview view draws: blended bones plus the attachment
/// geometry of the primary track.
struct PreviewPose {
    bones: Vec<PreviewBone>,
    geometry: Vec<AttachmentGeometry>,
}

impl PreviewPose {
    fn bounds(&self) -> Option<(f64, f64, f64, f64)> {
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
        for bone in &self.bones {
            include(bone.x, bone.y);
            let (tx, ty) = bone.tip();
            include(tx, ty);
        }
        for geo in &self.geometry {
            match geo {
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
                AttachmentGeometry::Point { world, .. } => include(world[0], world[1]),
                AttachmentGeometry::Missing { .. } => {}
            }
        }
        bounds
    }
}

/// Bone samples of an evaluated skeleton.
fn bone_samples(sk: &Skeleton) -> Vec<PreviewBone> {
    sk.bones
        .iter()
        .map(|bone| {
            let (tx, ty) = bone.tip();
            let dx = tx - bone.mat.world_x;
            let dy = ty - bone.mat.world_y;
            PreviewBone { x: bone.mat.world_x, y: bone.mat.world_y, angle: dy.atan2(dx), length: (dx * dx + dy * dy).sqrt() }
        })
        .collect()
}

/// Evaluate the preview tracks into one pose.
///
/// The core applies one animation at a time, so mixing happens here: the
/// non-additive tracks crossfade into each other by their mix weight, then the
/// additive tracks add their offset from the setup pose on top.
fn preview_pose(project: &rig2d_core::Project, tracks: &[PreviewTrack], fallback: &str, time: f64) -> PreviewPose {
    let setup = {
        let mut sk = Skeleton::new(project);
        sk.set_to_setup_pose();
        sk.update_world_transform();
        bone_samples(&sk)
    };
    let mut list: Vec<(String, f64, bool)> = tracks
        .iter()
        .filter(|t| !t.animation.is_empty() && t.mix > 0.0001)
        .map(|t| (t.animation.clone(), t.mix as f64, t.additive))
        .collect();
    if list.is_empty() && !fallback.is_empty() {
        list.push((fallback.to_string(), 1.0, false));
    }

    let mut blended = setup.clone();
    let mut total = 0.0f64;
    let mut primary: Option<(String, f64)> = None;
    for (name, mix, additive) in &list {
        let mut sk = Skeleton::new(project);
        sk.apply_animation(name, time);
        let sample = bone_samples(&sk);
        if sample.len() != blended.len() {
            continue;
        }
        if primary.as_ref().map(|(_, best)| mix > best).unwrap_or(true) {
            primary = Some((name.clone(), *mix));
        }
        if *additive {
            for index in 0..blended.len() {
                blended[index].x += (sample[index].x - setup[index].x) * mix;
                blended[index].y += (sample[index].y - setup[index].y) * mix;
                blended[index].angle += shortest(sample[index].angle - setup[index].angle) * mix;
                blended[index].length += (sample[index].length - setup[index].length) * mix;
            }
        } else if total <= 0.0 {
            for index in 0..blended.len() {
                blended[index] = sample[index].clone();
            }
            total = *mix;
        } else {
            let t = mix / (total + mix);
            for index in 0..blended.len() {
                blended[index].x += (sample[index].x - blended[index].x) * t;
                blended[index].y += (sample[index].y - blended[index].y) * t;
                blended[index].angle += shortest(sample[index].angle - blended[index].angle) * t;
                blended[index].length += (sample[index].length - blended[index].length) * t;
            }
            total += mix;
        }
    }

    // Attachment outlines come from the strongest track: the blended bone pose has
    // no skeleton behind it to resolve slot geometry from.
    let geometry = {
        let name = primary.as_ref().map(|(n, _)| n.clone()).unwrap_or_else(|| fallback.to_string());
        let mut sk = Skeleton::new(project);
        sk.apply_animation(&name, time);
        sk.attachment_geometries()
    };
    PreviewPose { bones: blended, geometry }
}

/// Longest duration of the previewed tracks, falling back to the app's animation.
fn preview_duration(project: &rig2d_core::Project, tracks: &[PreviewTrack], fallback: &str) -> f64 {
    let mut duration = project.animation_duration(fallback);
    for track in tracks.iter().filter(|t| !t.animation.is_empty()) {
        duration = duration.max(project.animation_duration(&track.animation));
    }
    duration.max(1e-3)
}

/// Fit-to-rect world to screen mapping for the Preview canvas.
struct FitView {
    rect: egui::Rect,
    center_x: f64,
    center_y: f64,
    scale: f64,
}

impl FitView {
    fn new(rect: egui::Rect, bounds: Option<(f64, f64, f64, f64)>) -> Self {
        let (min_x, min_y, max_x, max_y) = bounds.unwrap_or((-100.0, -100.0, 100.0, 100.0));
        let width = (max_x - min_x).max(1.0) * 1.15;
        let height = (max_y - min_y).max(1.0) * 1.15;
        let scale = (rect.width() as f64 / width).min(rect.height() as f64 / height).clamp(0.01, 60.0);
        Self { rect, center_x: (min_x + max_x) / 2.0, center_y: (min_y + max_y) / 2.0, scale }
    }

    fn to_screen(&self, x: f64, y: f64) -> egui::Pos2 {
        egui::pos2(
            self.rect.center().x + ((x - self.center_x) * self.scale) as f32,
            self.rect.center().y - ((y - self.center_y) * self.scale) as f32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One headless frame with the given view inside a central panel.
    fn frame_with(app: &mut App, ctx: &egui::Context, mut f: impl FnMut(&mut App, &mut egui::Ui)) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| f(app, ui));
        });
    }

    fn render_pane(app: &mut App, ctx: &egui::Context, pane: ViewPane) {
        frame_with(app, ctx, |app, ui| match pane {
            ViewPane::Tree => {}
            ViewPane::Weights => app.weights_view(ui),
            ViewPane::MeshTools => app.mesh_tools_view(ui),
            ViewPane::Skins => app.skins_view(ui),
            ViewPane::SlotColor => app.slot_color_view(ui),
            ViewPane::Outline => app.outline_view(ui),
            ViewPane::Metrics => app.metrics_view(ui),
            ViewPane::Ghosting => app.ghosting_view(ui),
            ViewPane::Animations => app.animations_view(ui),
            ViewPane::Preview => app.preview_view(ui),
            ViewPane::Playback => app.playback_view(ui),
            ViewPane::Audio => app.audio_view(ui),
        });
    }

    /// Every side view draws without panicking, with and without a selection.
    #[test]
    fn every_side_view_renders_headless() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        app.animation = "walk".into();
        let selections = [
            None,
            Some(Selection::Bone("hip".into())),
            Some(Selection::Slot("torso".into())),
            Some(Selection::Attachment("torso".into(), "torso".into())),
            Some(Selection::Constraint(ConstraintKind::Ik, "missing".into())),
            Some(Selection::Physics("missing".into())),
            Some(Selection::Animation("walk".into())),
        ];
        for pane in ViewPane::ANIMATE {
            for selection in &selections {
                app.selection = selection.clone();
                app.show_mesh = true;
                app.show_weights = true;
                render_pane(&mut app, &ctx, pane);
            }
        }
        assert_eq!(app.pose.bones.len(), 12, "the pose survived every view");
        assert_eq!(app.pose.slots.len(), 11);
        app.show_settings = true;
        app.show_packer = true;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.settings_window(ctx);
            app.packer_window(ctx);
        });
        assert!(app.show_settings && app.show_packer, "the windows stay open");
    }

    /// Ghost settings round-trip through `App` and are visible to the next frame.
    #[test]
    fn ghost_settings_round_trip() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        app.ghost.before = 11;
        app.ghost.after = 3;
        app.ghost.step = 2;
        app.ghost.frames = true;
        app.ghost.keyframes = true;
        app.ghost.motion_vectors = true;
        app.ghost.threshold = 0.75;
        app.ghost.anchor = false;
        app.ghost.on_top = true;
        app.ghost.loop_ghosts = false;
        app.ghost.selection_only = true;
        app.ghost.tint_before = [0.1, 0.2, 0.3, 0.4];
        app.ghost.tint_after = [0.5, 0.6, 0.7, 0.8];
        app.show_ghost = true;
        render_pane(&mut app, &ctx, ViewPane::Ghosting);
        assert_eq!(app.ghost.before, 11, "the view did not clobber the value");
        assert_eq!(app.ghost.after, 3);
        assert_eq!(app.ghost.step, 2);
        assert!(app.ghost.on_top && app.ghost.selection_only);
        assert!((app.ghost.threshold - 0.75).abs() < 1e-9);
        assert!(!app.ghost.loop_ghosts && !app.ghost.anchor);
        assert!(app.show_ghost, "ghosting stays on for the viewport");

        // The pane's own reset button hands the defaults back.
        app.ghost = crate::app::GhostSettings::default();
        assert_eq!(app.ghost.before, 6);
        assert_eq!(app.ghost.tint_before, [0.40, 0.85, 1.00, 0.55]);
    }

    /// Activating a skin and keying a slot colour are real, undoable edits — the
    /// two code paths the Skins and Slot Color views call.
    #[test]
    fn skins_and_slot_colour_edits_are_undoable() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        let skins = app.project.skins.len();

        // A new skin: the view creates it the same way the button does.
        let name = ops::unique_name(app.project.skins.iter().map(|s| s.name.as_str()), "skin");
        app.snapshot();
        app.project.skins.push(rig2d_core::model::Skin { name: name.clone(), ..Default::default() });
        app.refresh();
        assert_eq!(app.project.skins.len(), skins + 1);
        let before_skin = app.project.editor.active_skin.clone();
        assert_ne!(before_skin, name, "the new skin is not active yet");

        // Clicking it in the view activates it.
        app.activate_skin(&name);
        assert_eq!(app.project.editor.active_skin, name, "the click activated the skin");
        assert!(app.dirty, "an activation is an edit");
        let undo_before = app.undo.len();

        // The slot colour button writes a colour timeline.
        app.selection = Some(Selection::Slot("torso".into()));
        app.animation = "idle".into();
        app.time = 0.5;
        app.key_slot_color_at("torso");
        assert!(app.undo.len() > undo_before, "keying pushed an undo step");
        let keyed = app
            .project
            .animations
            .get("idle")
            .and_then(|anim| anim.slots.get("torso"))
            .and_then(|tl| tl.color.as_ref())
            .map(|keys| keys.iter().any(|k| (k.time - 0.5).abs() < 1e-6))
            .unwrap_or(false);
        assert!(keyed, "a colour key landed at 0.5s");

        // The same edit through the view's apply path, and one undo takes it back.
        let before = app.project.slots[0].color.clone();
        app.apply_slot_edit(0, SlotEdit { color: Some("ff0000ff".into()), ..Default::default() });
        assert_eq!(app.project.slots[0].color.as_deref(), Some("ff0000ff"));
        app.undo();
        assert_eq!(app.project.slots[0].color, before, "undo reverted the slot colour");

        // Both views draw with that state in place.
        render_pane(&mut app, &ctx, ViewPane::Skins);
        render_pane(&mut app, &ctx, ViewPane::SlotColor);
    }

    /// The weights and mesh tools operate on the selected attachment.
    #[test]
    fn weights_and_mesh_tools_change_the_mesh() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        app.selection = Some(Selection::Attachment("torso".into(), "torso".into()));
        app.brush_bone = "torso".into();

        // Generate turns the region into a quad, Bind weights it.
        app.region_to_mesh("torso", "torso");
        let quad = app.attachment_of("torso", "torso").expect("mesh exists");
        assert_eq!(ops::mesh_vertex_count(&quad), 4, "a region becomes a quad");
        app.auto_bind("torso", "torso");
        let att = app.attachment_of("torso", "torso").expect("mesh exists");
        assert!(att.is_weighted(), "auto-bind weighted the quad");
        assert_eq!(ops::parse_weight_groups(&att).len(), 4, "four weighted vertices");

        // Prune keeps at most two influences per vertex.
        app.prune_weights("torso", "torso");
        let pruned = app.attachment_of("torso", "torso").unwrap();
        for refs in ops::parse_weight_groups(&pruned) {
            assert!(refs.len() <= 2, "pruned to two bones, got {}", refs.len());
            let sum: f64 = refs.iter().map(|r| r.weight).sum();
            assert!(sum <= 1.0 + 1e-6, "and stays normalised: {sum}");
        }

        // Freeze bakes the posed shape; reset drops the deform keys (none here).
        app.freeze_mesh("torso", "torso");
        app.reset_mesh_deform("torso", "torso");
        assert!(app.status.contains("no deform keys"), "status: {}", app.status);

        // The pane itself draws with all of that state in place.
        render_pane(&mut app, &ctx, ViewPane::Weights);
        render_pane(&mut app, &ctx, ViewPane::MeshTools);
        assert_eq!(app.pose.slots.len(), 11);
    }

    /// The outline covers the whole project, and the anim filter narrows the list.
    #[test]
    fn outline_and_animation_filter_cover_the_project() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        let sections = app.outline_sections();
        assert_eq!(sections.len(), 7, "bones, slots, attachments, constraints, physics, skins, animations");
        assert_eq!(sections[0].1.len(), app.project.bones.len(), "one row per bone");
        assert_eq!(sections[1].1.len(), app.project.slots.len(), "one row per slot");
        assert!(sections[6].1.iter().any(|r| r.text.contains("walk")), "the walk animation is listed");
        assert_eq!(bone_depth(&app.project, "root"), 0);
        assert_eq!(bone_depth(&app.project, "torso"), 2, "root → hip → torso");

        // The filter state lives in egui's memory, keyed by an id.
        app.animation = "walk".into();
        render_pane(&mut app, &ctx, ViewPane::Animations);
        assert_eq!(app.animation, "walk");
        let names: Vec<String> = app.project.animations.keys().cloned().collect();
        assert!(names.contains(&"idle".to_string()) && names.contains(&"walk".to_string()));
        assert!(app.project.animation_duration("walk") > 0.0);
    }

    /// The Preview view draws a runtime pose and mixing two tracks changes it.
    #[test]
    fn preview_view_renders_and_mixes_tracks() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        app.animation = "walk".into();
        app.time = 0.25;
        app.refresh();
        frame_with(&mut app, &ctx, |app, ui| app.preview_view(ui));

        // A single track reproduces the app's own evaluation of that animation.
        let state = PreviewState { tracks: vec![PreviewTrack { animation: "walk".into(), mix: 1.0, additive: false }], ..PreviewState::default() };
        let single = preview_pose(&app.project, &state.tracks, "walk", 0.25);
        let mut plain = Skeleton::new(&app.project);
        plain.apply_animation("walk", 0.25);
        assert_eq!(single.bones.len(), plain.bones.len(), "one preview bone per skeleton bone");
        let index = plain.bone_index("legFront").expect("legFront");
        assert!((single.bones[index].x - plain.bones[index].mat.world_x).abs() < 1e-6, "the preview matches the engine");
        assert!(!single.geometry.is_empty(), "the preview resolves attachment geometry");

        // Mixing in a second animation moves the blend off either extreme.
        let mixed = PreviewState {
            tracks: vec![
                PreviewTrack { animation: "walk".into(), mix: 0.5, additive: false },
                PreviewTrack { animation: "wave".into(), mix: 0.5, additive: false },
            ],
            ..PreviewState::default()
        };
        let blended = preview_pose(&app.project, &mixed.tracks, "walk", 0.25);
        let mut wave = Skeleton::new(&app.project);
        wave.apply_animation("wave", 0.25);
        let walk_x = single.bones[index].x;
        let wave_x = wave.bones[index].mat.world_x;
        let blend_x = blended.bones[index].x;
        let moved = (blend_x - walk_x).abs() > 1e-6 || (blend_x - wave_x).abs() > 1e-6;
        assert!(moved, "the blend is not just one of the tracks: {walk_x} / {wave_x} → {blend_x}");
        assert!(blend_x >= walk_x.min(wave_x) - 1e-6 && blend_x <= walk_x.max(wave_x) + 1e-6, "and stays between them");

        // The state grows a track once the last one is busy.
        let mut growing = PreviewState::default();
        growing.sync("idle");
        assert_eq!(growing.tracks.len(), 2, "a free row is added");
        assert_eq!(growing.tracks[0].animation, "idle");

        // The duration covers the longest track.
        assert!(preview_duration(&app.project, &mixed.tracks, "idle") >= app.project.animation_duration("walk"));
    }

    /// The Playback view steps frames, finds key edges and sets the loop marks.
    #[test]
    fn playback_view_transports_and_sets_loop_marks() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        app.animation = "walk".into();
        app.time = 0.0;
        app.refresh();
        frame_with(&mut app, &ctx, |app, ui| app.playback_view(ui));

        let (first, last) = app.animation_key_bounds();
        assert!(first.is_some() && last.is_some(), "the walk has keys");
        assert!(last.unwrap() > first.unwrap(), "and they span a range");

        // Last key / first key jump the playhead.
        app.goto_key_edge(true);
        assert!((app.time - last.unwrap()).abs() < 1e-9, "jumped to the last key: {}", app.time);
        app.goto_key_edge(false);
        assert!((app.time - first.unwrap()).abs() < 1e-9, "jumped to the first key: {}", app.time);

        // Stepping is quantised to the frame grid when the view is stepped.
        app.time = 0.101;
        let stepped = PlaybackState { stepped: true, accumulate: false };
        app.snap_stepped(&stepped);
        let fps = app.fps();
        assert!((app.time * fps - (app.time * fps).round()).abs() < 1e-6, "snapped to a frame: {}", app.time);
        let loose = PlaybackState { stepped: false, accumulate: true };
        app.time = 0.101;
        app.snap_stepped(&loose);
        assert!((app.time - 0.101).abs() < 1e-9, "an interpolated view leaves the time alone");

        // Loop marks come from the playhead.
        app.time = 0.4;
        app.set_loop_mark(true);
        assert!((app.loop_start - 0.4).abs() < 1e-9);
        app.time = 1.1;
        app.set_loop_mark(false);
        assert!((app.loop_end - 1.1).abs() < 1e-9);

        // Playback direction is the sign of the speed.
        app.playback_direction(false);
        assert!(app.playing && app.speed < 0.0, "playing backward: {}", app.speed);
        app.playback_direction(true);
        assert!(app.speed > 0.0, "and forward again: {}", app.speed);
        assert!(app.animation_key_count() > 0, "the readout has a key count");
    }

    /// The Audio view lists event keys with their volume and balance.
    #[test]
    fn audio_view_lists_event_keys() {
        let ctx = egui::Context::default();
        let mut app = App::base();
        app.animation = "idle".into();

        // The demo rig keys no events, so the view has nothing to list yet.
        assert_eq!(app.audio_event_total(), 0);
        frame_with(&mut app, &ctx, |app, ui| app.audio_view(ui));

        // Key two audio events, one of them with its own volume and balance.
        app.snapshot();
        if let Some(anim) = app.project.animations.get_mut("idle") {
            anim.events = Some(vec![
                rig2d_core::curve::EventKey { time: 0.25, name: "footstep1".into(), volume: Some(0.8), balance: Some(-0.5), ..Default::default() },
                rig2d_core::curve::EventKey { time: 0.75, name: "footstep2".into(), volume: Some(0.4), ..Default::default() },
            ]);
        }
        app.refresh();
        assert_eq!(app.audio_event_total(), 2, "both events are listed");

        let rows = app.audio_rows();
        let idle = rows.iter().find(|(name, _)| name == "idle").expect("idle is listed");
        assert_eq!(idle.1.len(), 2);
        assert_eq!(idle.1[0].name, "footstep1");
        assert!((idle.1[0].time - 0.25).abs() < 1e-9);
        assert!((idle.1[0].volume - 0.8).abs() < 1e-9, "the key's volume is read");
        assert!((idle.1[0].balance + 0.5).abs() < 1e-9, "and its balance");
        assert!((idle.1[1].volume - 0.4).abs() < 1e-9);
        assert!((idle.1[1].balance).abs() < 1e-9, "a missing balance is centred");
        assert_ne!(idle.1[0].color, idle.1[1].color, "each event name gets its own swatch");

        // The pane draws with the events in place.
        frame_with(&mut app, &ctx, |app, ui| app.audio_view(ui));
        assert_eq!(app.audio_event_total(), 2, "and does not lose them");
    }
}
