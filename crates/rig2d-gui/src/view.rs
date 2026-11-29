//! Viewport: drawing the rig and turning mouse input into edits.
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use rig2d_core::keys;
use rig2d_core::ops;
use rig2d_core::runtime::{AttachmentGeometry, Mat};
use rig2d_core::Skeleton;

use crate::app::{color32, App, Pose, Selection, Tool};

/// An in-progress interaction with the viewport.
pub enum Drag {
    /// Bone transform: the values it started from, so drags are absolute not incremental.
    Bone {
        name: String,
        grab: (f64, f64),
        base_x: f64,
        base_y: f64,
        base_rotation: f64,
        base_scale: (f64, f64),
        start_world: (f64, f64),
    },
    Vertex {
        slot: String,
        att: String,
        index: usize,
    },
    Paint {
        slot: String,
        att: String,
    },
}

/// What an attachment can be drawn with: an atlas region (page texture + UV map),
/// a loose image, or nothing (flat colour).
enum Surface {
    None,
    Atlas(egui::TextureHandle, rig2d_core::io::RegionUv),
    Image(egui::TextureHandle),
}

impl Surface {
    fn id(&self) -> Option<egui::TextureId> {
        match self {
            Surface::None => None,
            Surface::Atlas(texture, _) | Surface::Image(texture) => Some(texture.id()),
        }
    }
}

impl App {
    fn to_screen(&self, rect: Rect, x: f64, y: f64) -> Pos2 {
        Pos2::new(
            rect.center().x + ((x - self.camera.x) * self.camera.zoom) as f32,
            rect.center().y - ((y - self.camera.y) * self.camera.zoom) as f32,
        )
    }

    fn to_world(&self, rect: Rect, p: Pos2) -> (f64, f64) {
        (
            (p.x - rect.center().x) as f64 / self.camera.zoom + self.camera.x,
            -((p.y - rect.center().y) as f64 / self.camera.zoom) + self.camera.y,
        )
    }

    pub fn viewport(&mut self, ui: &mut egui::Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.viewport_size = rect.size();
        let painter = ui.painter_at(rect);
        // Spine's editor view: a faint checkerboard under a grid, so the skeleton
        // reads as being on a working surface rather than in a void.
        painter.rect_filled(rect, 0.0, crate::theme::VIEW_BG);
        self.draw_checkers(&painter, rect);
        if self.show_grid {
            self.draw_grid(&painter, rect);
        }

        // Ghosts of the nearby frames, drawn under the live pose. Counts, tints,
        // keyframe ghosts and motion vectors all come from the Ghosting view.
        if self.show_ghost {
            let fps = self.fps().max(1e-6);
            let step = self.ghost.step.max(1) as f64;
            let highest = self.ghost.before.max(self.ghost.after).max(0) as f64;
            if self.ghost.frames {
                for k in 1..=(self.ghost.before.max(0) as i64) {
                    let t = self.time - k as f64 * step / fps;
                    if t < 0.0 && !self.ghost.loop_ghosts {
                        break;
                    }
                    let t = if t < 0.0 && self.ghost.loop_ghosts { self.pose.duration + t } else { t };
                    self.draw_ghost(&painter, rect, t, self.ghost.tint_before, k as f32 / highest.max(1.0) as f32, false);
                }
                for k in 1..=(self.ghost.after.max(0) as i64) {
                    let t = self.time + k as f64 * step / fps;
                    if t > self.pose.duration && !self.ghost.loop_ghosts {
                        break;
                    }
                    let t = if t > self.pose.duration && self.ghost.loop_ghosts { t - self.pose.duration } else { t };
                    self.draw_ghost(&painter, rect, t, self.ghost.tint_after, k as f32 / highest.max(1.0) as f32, true);
                }
            }
            if self.ghost.keyframes {
                for t in self.neighbour_key_times(self.ghost.before.max(0), false) {
                    self.draw_ghost(&painter, rect, t, self.ghost.tint_before, 1.0, false);
                }
                for t in self.neighbour_key_times(self.ghost.after.max(0), true) {
                    self.draw_ghost(&painter, rect, t, self.ghost.tint_after, 1.0, true);
                }
            }
            if self.ghost.motion_vectors {
                self.draw_motion_vectors(&painter, rect);
            }
        }

        let pose = std::mem::take(&mut self.pose);
        let generation = self.pose_generation;
        self.draw_attachments(ui, &painter, rect, &pose);
        if self.show_mesh {
            self.draw_meshes(&painter, rect, &pose);
        }
        if self.show_weights {
            self.draw_weights(&painter, rect, &pose);
        }
        if self.show_bones {
            self.draw_bones(&painter, rect, &pose);
        }
        self.draw_rulers(ui, &painter, rect);
        self.handle_input(ui, &response, rect, &pose);
        // An edit during input refreshed the pose already; only put the snapshot
        // back when nothing changed.
        if self.pose_generation == generation {
            self.pose = pose;
        }
    }

    /// The checkerboard Spine shows behind the rig in the editor view.
    fn draw_checkers(&self, painter: &egui::Painter, rect: Rect) {
        let size = 16.0 * self.camera.zoom.clamp(0.5, 4.0) as f32;
        let cols = (rect.width() / size).ceil() as i32;
        let rows = (rect.height() / size).ceil() as i32;
        for y in 0..rows {
            for x in 0..cols {
                let even = (x + y) % 2 == 0;
                if !even {
                    continue;
                }
                let min = rect.min + egui::vec2(x as f32 * size, y as f32 * size);
                let tile = Rect::from_min_size(min, egui::vec2(size, size)).intersect(rect);
                if tile.is_positive() {
                    painter.rect_filled(tile, 0.0, crate::theme::CHECKER_A);
                }
            }
        }
    }

    /// Draw one ghost of the rig at `time`, tinted by the Ghosting view's colour.
    fn draw_ghost(&self, painter: &egui::Painter, rect: Rect, time: f64, tint: [f32; 4], fade: f32, after: bool) {
        if !(0.0..=self.pose.duration.max(1e-6)).contains(&time) {
            return;
        }
        let mut sk = Skeleton::new(&self.project);
        sk.apply_animation(&self.animation, time);
        let alpha = (tint[3] * (1.0 - 0.55 * fade.clamp(0.0, 1.0))).clamp(0.0, 1.0);
        let color = Color32::from_rgba_unmultiplied(
            (tint[0] * 255.0) as u8,
            (tint[1] * 255.0) as u8,
            (tint[2] * 255.0) as u8,
            (alpha * 255.0) as u8,
        );
        for bone in &sk.bones {
            if bone.length == 0.0 {
                continue;
            }
            let (tx, ty) = bone.tip();
            painter.line_segment(
                [self.to_screen(rect, bone.mat.world_x, bone.mat.world_y), self.to_screen(rect, tx, ty)],
                Stroke::new(if after { 1.0_f32 } else { 1.5_f32 }, color),
            );
            if self.ghost.anchor {
                painter.circle_filled(self.to_screen(rect, bone.mat.world_x, bone.mat.world_y), 2.0, color);
            }
        }
    }

    /// The key times nearest the playhead, for keyframe ghosting.
    fn neighbour_key_times(&self, count: i32, forward: bool) -> Vec<f64> {
        let mut times: Vec<f64> = Vec::new();
        let Some(anim) = self.project.animations.get(&self.animation) else { return times };
        let mut all: Vec<f64> = keys::animation_channels(anim).iter().flat_map(|c| (0..c.keys.len()).map(|i| c.keys.time_at(i))).collect();
        all.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        all.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let head = self.time;
        let iter: Vec<f64> = if forward {
            all.into_iter().filter(|t| *t > head + 1e-9).collect()
        } else {
            let mut back: Vec<f64> = all.into_iter().filter(|t| *t < head - 1e-9).collect();
            back.reverse();
            back
        };
        times.extend(iter.into_iter().take(count.max(0) as usize));
        times
    }

    /// Motion vectors: a short tail behind or ahead of every bone tip.
    fn draw_motion_vectors(&self, painter: &egui::Painter, rect: Rect) {
        let step = self.ghost.step.max(1) as f64 / self.fps().max(1e-6);
        let mut before = Skeleton::new(&self.project);
        before.apply_animation(&self.animation, (self.time - step).max(0.0));
        let mut after = Skeleton::new(&self.project);
        after.apply_animation(&self.animation, (self.time + step).min(self.pose.duration));
        let tint = |c: [f32; 4]| Color32::from_rgba_unmultiplied((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, (c[3] * 255.0) as u8);
        for (a, b) in before.bones.iter().zip(after.bones.iter()) {
            let distance = ((b.mat.world_x - a.mat.world_x).powi(2) + (b.mat.world_y - a.mat.world_y).powi(2)).sqrt();
            if distance < self.ghost.threshold {
                continue;
            }
            let (ax, ay) = (a.mat.world_x, a.mat.world_y);
            let (bx, by) = (b.mat.world_x, b.mat.world_y);
            painter.line_segment(
                [self.to_screen(rect, ax * 2.0 - bx, ay * 2.0 - by), self.to_screen(rect, ax, ay)],
                Stroke::new(1.0_f32, tint(self.ghost.tint_before)),
            );
            painter.line_segment(
                [self.to_screen(rect, bx, by), self.to_screen(rect, bx * 2.0 - ax, by * 2.0 - ay)],
                Stroke::new(1.0_f32, tint(self.ghost.tint_after)),
            );
        }
    }

    /// World-coordinate rulers along the top and left edges, like the ones in
    /// Spine's viewport (the mouse lines read out the pose).
    fn draw_rulers(&self, ui: &mut egui::Ui, painter: &egui::Painter, rect: Rect) {
        let stroke = Stroke::new(1.0_f32, crate::theme::LINE);
        painter.line_segment([egui::pos2(rect.left(), rect.top() + 14.0), egui::pos2(rect.right(), rect.top() + 14.0)], stroke);
        painter.line_segment([egui::pos2(rect.left() + 14.0, rect.top()), egui::pos2(rect.left() + 14.0, rect.bottom())], stroke);
        let font = FontId::proportional(9.0);
        let step = 100.0;
        let (min_x, max_x) = (self.camera.x - rect.width() as f64 / 2.0 / self.camera.zoom, self.camera.x + rect.width() as f64 / 2.0 / self.camera.zoom);
        let (min_y, max_y) = (self.camera.y - rect.height() as f64 / 2.0 / self.camera.zoom, self.camera.y + rect.height() as f64 / 2.0 / self.camera.zoom);
        let mut x = (min_x / step).floor() * step;
        while x <= max_x {
            let sx = self.to_screen(rect, x, 0.0).x;
            if sx > rect.left() + 16.0 {
                painter.text(egui::pos2(sx + 2.0, rect.top() + 1.0), Align2::LEFT_TOP, format!("{x:.0}"), font.clone(), crate::theme::TEXT_FAINT);
            }
            x += step;
        }
        let mut y = (min_y / step).floor() * step;
        while y <= max_y {
            let sy = self.to_screen(rect, 0.0, y).y;
            if sy > rect.top() + 16.0 {
                painter.text(egui::pos2(rect.left() + 1.0, sy + 1.0), Align2::LEFT_TOP, format!("{y:.0}"), font.clone(), crate::theme::TEXT_FAINT);
            }
            y += step;
        }
        if let Some(hover) = ui.input(|i| i.pointer.hover_pos()) {
            if rect.contains(hover) {
                let (wx, wy) = self.to_world(rect, hover);
                painter.line_segment([egui::pos2(rect.left(), hover.y), egui::pos2(rect.right(), hover.y)], Stroke::new(1.0_f32, crate::theme::LINE_SOFT));
                painter.line_segment([egui::pos2(hover.x, rect.top()), egui::pos2(hover.x, rect.bottom())], Stroke::new(1.0_f32, crate::theme::LINE_SOFT));
                let label = format!("{wx:.1}, {wy:.1}");
                let anchor = egui::pos2(rect.right() - 6.0, rect.bottom() - 6.0);
                painter.text(anchor, Align2::RIGHT_BOTTOM, label, FontId::monospace(10.0), crate::theme::TEXT_DIM);
            }
        }
    }

    fn draw_grid(&self, painter: &egui::Painter, rect: Rect) {
        let zoom = self.camera.zoom;
        let step = if zoom > 2.0 {
            25.0
        } else if zoom > 1.0 {
            50.0
        } else if zoom > 0.4 {
            100.0
        } else {
            500.0
        };
        let (min_x, max_x) = (self.camera.x - rect.width() as f64 / 2.0 / zoom, self.camera.x + rect.width() as f64 / 2.0 / zoom);
        let (min_y, max_y) = (self.camera.y - rect.height() as f64 / 2.0 / zoom, self.camera.y + rect.height() as f64 / 2.0 / zoom);
        let stroke = Stroke::new(1.0_f32, crate::theme::GRID);
        let mut x = (min_x / step).floor() * step;
        while x <= max_x {
            let sx = self.to_screen(rect, x, 0.0).x;
            painter.line_segment([Pos2::new(sx, rect.top()), Pos2::new(sx, rect.bottom())], stroke);
            x += step;
        }
        let mut y = (min_y / step).floor() * step;
        while y <= max_y {
            let sy = self.to_screen(rect, 0.0, y).y;
            painter.line_segment([Pos2::new(rect.left(), sy), Pos2::new(rect.right(), sy)], stroke);
            y += step;
        }
        let origin = self.to_screen(rect, 0.0, 0.0);
        let axis = Stroke::new(1.0_f32, crate::theme::GRID_AXIS);
        painter.line_segment([Pos2::new(rect.left(), origin.y), Pos2::new(rect.right(), origin.y)], axis);
        painter.line_segment([Pos2::new(origin.x, rect.top()), Pos2::new(origin.x, rect.bottom())], axis);
    }

    fn draw_attachments(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, rect: Rect, pose: &Pose) {
        let ctx = ui.ctx().clone();
        for slot in pose.draw_order.clone() {
            let Some(geo) = pose.geometry_for(slot) else { continue };
            let slot_view = &pose.slots[slot];
            let tint = color32(geo.color());
            let alpha = (geo.color()[3] * slot_view.color[3]).clamp(0.0, 1.0);
            if alpha <= 0.001 {
                continue;
            }
            let highlighted = self.is_selected_slot(slot_view, geo);
            let tint = tint.gamma_multiply(alpha as f32);
            match geo {
                AttachmentGeometry::Region { matrix, width, height, path, .. } => {
                    let corners = [(-width / 2.0, -height / 2.0), (width / 2.0, -height / 2.0), (width / 2.0, height / 2.0), (-width / 2.0, height / 2.0)];
                    let points: Vec<Pos2> = corners.iter().map(|(x, y)| self.region_point(rect, matrix, *x, *y)).collect();
                    // Logical corners, v measured down from the image top.
                    let logical = [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)];
                    let mut filled = false;
                    if self.show_images {
                        if let Some((texture, uvs)) = match self.surface_for(&ctx, path) {
                            Surface::Atlas(texture, region) => {
                                let uvs: Vec<(f32, f32)> = logical.iter().map(|(u, v)| region.map(*u, *v)).collect();
                                Some((texture, uvs))
                            }
                            Surface::Image(texture) => Some((texture, logical.iter().map(|(u, v)| (*u as f32, *v as f32)).collect())),
                            Surface::None => None,
                        } {
                            let mut mesh = egui::Mesh::with_texture(texture.id());
                            for (p, (u, v)) in points.iter().zip(uvs) {
                                mesh.vertices.push(egui::epaint::Vertex { pos: *p, uv: Pos2::new(u, v), color: tint });
                            }
                            mesh.add_triangle(0, 1, 2);
                            mesh.add_triangle(0, 2, 3);
                            painter.add(Shape::mesh(mesh));
                            filled = true;
                        }
                    }
                    if !filled {
                        // Spine draws an attachment image it cannot find in grey,
                        // never as a solid white quad.
                        let placeholder = if self.show_images { crate::theme::TEXT_FAINT.gamma_multiply(0.45) } else { tint };
                        painter.add(Shape::convex_polygon(points.clone(), placeholder, Stroke::NONE));
                    }
                    if highlighted || self.show_mesh {
                        stroke_polygon(painter, &points, highlighted);
                    }
                }
                AttachmentGeometry::Mesh { world, uvs, triangles, path, .. } => {
                    let mut filled = false;
                    if self.show_images && !uvs.is_empty() && !triangles.is_empty() {
                        let surface = self.surface_for(&ctx, path);
                        if let Some(id) = surface.id() {
                            let mut mesh = egui::Mesh::with_texture(id);
                            for i in (0..world.len()).step_by(2) {
                                let (u, v) = (
                                    uvs.get(i).copied().unwrap_or(0.0),
                                    uvs.get(i + 1).copied().unwrap_or(0.0),
                                );
                                let uv = match &surface {
                                    Surface::Atlas(_, region) => region.map(u, v),
                                    _ => (u as f32, v as f32),
                                };
                                mesh.vertices.push(egui::epaint::Vertex {
                                    pos: self.to_screen(rect, world[i], world[i + 1]),
                                    uv: Pos2::new(uv.0, uv.1),
                                    color: tint,
                                });
                            }
                            for t in triangles.chunks(3) {
                                if t.len() == 3 {
                                    mesh.add_triangle(t[0], t[1], t[2]);
                                }
                            }
                            painter.add(Shape::mesh(mesh));
                            filled = true;
                        }
                    }
                    if !filled {
                        for t in triangles.chunks(3) {
                            if t.len() < 3 {
                                continue;
                            }
                            let points: Vec<Pos2> = t.iter().map(|&i| self.to_screen(rect, world[i as usize * 2], world[i as usize * 2 + 1])).collect();
                            painter.add(Shape::convex_polygon(points, tint.gamma_multiply(0.5), Stroke::NONE));
                        }
                    }
                    if highlighted || self.show_mesh {
                        stroke_mesh(painter, triangles, world, |x, y| self.to_screen(rect, x, y), highlighted);
                    }
                }
                AttachmentGeometry::Outline { kind, world, .. } => {
                    let points: Vec<Pos2> = (0..world.len()).step_by(2).map(|i| self.to_screen(rect, world[i], world[i + 1])).collect();
                    let color = match kind {
                        rig2d_core::model::AttachmentKind::Boundingbox => Color32::from_rgb(240, 198, 116),
                        _ => Color32::from_rgb(198, 120, 221),
                    };
                    if points.len() > 1 {
                        painter.add(Shape::line(points, Stroke::new(1.0_f32, if highlighted { Color32::from_rgb(127, 212, 255) } else { color })));
                    }
                }
                AttachmentGeometry::Point { world, .. } => {
                    let p = self.to_screen(rect, world[0], world[1]);
                    painter.circle_filled(p, 3.0, Color32::from_rgb(240, 198, 116));
                    painter.circle_stroke(p, 3.0, Stroke::new(1.0_f32, Color32::from_gray(20)));
                }
                AttachmentGeometry::Missing { .. } => {}
            }
        }
    }

    fn region_point(&self, rect: Rect, matrix: &Mat, lx: f64, ly: f64) -> Pos2 {
        let (x, y) = matrix.apply(lx, ly);
        self.to_screen(rect, x, y)
    }

    /// Prefer the atlas region (page texture + UV rect), then a loose image.
    fn surface_for(&mut self, ctx: &egui::Context, path: &str) -> Surface {
        if let Some(region) = self.region_uv_for_path(path) {
            if let Some(texture) = self.page_texture(ctx, &region.page) {
                return Surface::Atlas(texture, region);
            }
        }
        match self.texture(ctx, path) {
            Some(texture) => Surface::Image(texture),
            None => Surface::None,
        }
    }

    fn is_selected_slot(&self, slot: &crate::app::SlotView, geo: &AttachmentGeometry) -> bool {
        match &self.selection {
            Some(Selection::Slot(name)) => name == &slot.name,
            Some(Selection::Attachment(s, a)) => s == &slot.name && a == geo.name(),
            _ => false,
        }
    }

    fn draw_meshes(&self, painter: &egui::Painter, rect: Rect, pose: &Pose) {
        for geo in &pose.geometries {
            match geo {
                AttachmentGeometry::Mesh { world, triangles, .. } => {
                    let stroke = Stroke::new(1.0_f32, crate::theme::MESH.gamma_multiply(0.7));
                    for t in triangles.chunks(3) {
                        if t.len() < 3 {
                            continue;
                        }
                        let points: Vec<Pos2> = t.iter().map(|&i| self.to_screen(rect, world[i as usize * 2], world[i as usize * 2 + 1])).collect();
                        let mut closed = points.clone();
                        closed.push(points[0]);
                        painter.add(Shape::line(closed, stroke));
                    }
                    for i in (0..world.len()).step_by(2) {
                        painter.circle_filled(self.to_screen(rect, world[i], world[i + 1]), 2.5, crate::theme::KEY);
                    }
                }
                AttachmentGeometry::Outline { world, .. } => {
                    for i in (0..world.len()).step_by(2) {
                        painter.circle_filled(self.to_screen(rect, world[i], world[i + 1]), 3.0, Color32::from_rgb(255, 190, 110));
                    }
                }
                _ => {}
            }
        }
    }

    /// Weights of the selected bone, as a heat overlay on every weighted mesh.
    fn draw_weights(&self, painter: &egui::Painter, rect: Rect, pose: &Pose) {
        let Some(bone) = self.selected_bone_name() else { return };
        let project = &self.project;
        for geo in &pose.geometries {
            let AttachmentGeometry::Mesh { slot, world, kind, .. } = geo else { continue };
            if !matches!(
                kind,
                rig2d_core::model::AttachmentKind::Weightedmesh | rig2d_core::model::AttachmentKind::Weightedlinkedmesh
            ) {
                continue;
            }
            let slot_name = &pose.slots[*slot].name;
            let Some(att) = project.skin(None).and_then(|s| s.attachments.get(slot_name)).and_then(|g| g.get(geo.name())) else {
                continue;
            };
            let weights = ops::vertex_weights(att, &bone);
            for (v, weight) in weights.iter().enumerate() {
                let i = v * 2;
                if i + 1 >= world.len() {
                    break;
                }
                let p = self.to_screen(rect, world[i], world[i + 1]);
                painter.circle_filled(p, 4.0, weight_color(*weight));
            }
        }
    }

    fn draw_bones(&self, painter: &egui::Painter, rect: Rect, pose: &Pose) {
        let selected = self.selected_bone_name();
        for bone in &pose.bones {
            let origin = self.to_screen(rect, bone.mat.world_x, bone.mat.world_y);
            let tip = {
                let (x, y) = bone.mat.apply(bone.length, 0.0);
                self.to_screen(rect, x, y)
            };
            let is_selected = selected.as_deref() == Some(bone.name.as_str());
            let color = if is_selected { crate::theme::BONE_SELECTED } else { crate::theme::BONE };
            if bone.length != 0.0 {
                painter.line_segment([origin, tip], Stroke::new(if is_selected { 2.5_f32 } else { 1.5_f32 }, color));
            }
            painter.circle_filled(origin, 3.5, color);
            if is_selected {
                painter.circle_stroke(origin, 6.0, Stroke::new(1.0_f32, crate::theme::BONE_SELECTED));
                painter.text(tip + Vec2::new(6.0, -6.0), Align2::LEFT_BOTTOM, &bone.name, FontId::proportional(12.0), color);
            }
        }
    }

    pub fn selected_bone_name(&self) -> Option<String> {
        match &self.selection {
            Some(Selection::Bone(name)) => Some(name.clone()),
            _ => None,
        }
    }

    fn handle_input(&mut self, ui: &mut egui::Ui, response: &egui::Response, rect: Rect, pose: &Pose) {
        let zoom = self.camera.zoom;
        // Zoom about the cursor.
        if response.hovered() {
            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            if scroll.abs() > 0.01 {
                if let Some(cursor) = response.hover_pos() {
                    let before = self.to_world(rect, cursor);
                    self.camera.zoom = (self.camera.zoom * (1.0 + scroll as f64 * 0.0015)).clamp(0.05, 40.0);
                    let after = self.to_world(rect, cursor);
                    self.camera.x += before.0 - after.0;
                    self.camera.y += before.1 - after.1;
                }
            }
        }
        // Pan with the middle or right button.
        if response.dragged_by(egui::PointerButton::Middle) || response.dragged_by(egui::PointerButton::Secondary) {
            let delta = response.drag_delta();
            self.camera.x -= delta.x as f64 / zoom;
            self.camera.y += delta.y as f64 / zoom;
        }

        let pointer = response.interact_pointer_pos();
        if response.drag_started() {
            if let Some(p) = pointer {
                self.drag = self.begin_drag(rect, p, pose);
            }
        }
        if response.dragged() {
            if let Some(p) = pointer {
                let world = self.to_world(rect, p);
                self.apply_drag(world, pose);
            }
        }
        if response.drag_stopped() {
            self.drag = None;
            self.brush_last = None;
        }
        if response.clicked() {
            if let Some(p) = pointer {
                let world = self.to_world(rect, p);
                self.click_select(world, pose);
            }
        }
        // Brush size, like every painting tool.
        ui.input(|i| {
            if i.key_pressed(egui::Key::OpenBracket) {
                self.brush.radius = (self.brush.radius * 0.85).max(4.0);
            }
            if i.key_pressed(egui::Key::CloseBracket) {
                self.brush.radius = (self.brush.radius * 1.18).min(600.0);
            }
        });
        // Mesh editing keys: Q adds a vertex at the cursor, W deletes the one under it.
        if self.tool == Tool::Mesh && !ui.ctx().wants_keyboard_input() {
            let (add, remove) = ui.input(|i| (i.key_pressed(egui::Key::Q), i.key_pressed(egui::Key::W)));
            if add || remove {
                if let Some(pos) = response.hover_pos() {
                    let world = self.to_world(rect, pos);
                    if add {
                        self.mesh_add_at(world, pose);
                    } else {
                        self.mesh_delete_at(world, pose);
                    }
                }
            }
        }
    }

    /// Add a mesh vertex at a world point (Q in the mesh tool).
    pub fn mesh_add_at(&mut self, world: (f64, f64), pose: &Pose) {
        let Some((slot, att)) = self.selected_attachment(pose) else {
            self.status = "select an attachment first".into();
            return;
        };
        let Some(slot_index) = pose.slot_index(&slot) else { return };
        let mat = pose.bones[pose.slots[slot_index].bone].mat;
        self.snapshot();
        let mut added = None;
        if let Some(attachment) = self.attachment_mut(&slot, &att) {
            added = if ops::path_editable(attachment) {
                ops::add_path_vertex(&mat, attachment, world.0, world.1)
            } else {
                ops::add_mesh_vertex(&mat, attachment, world.0, world.1)
            };
        }
        match added {
            Some(index) => {
                self.status = format!("added vertex {index} to {att}");
                self.refresh();
            }
            None => {
                self.undo.pop();
                self.status = "select a mesh or path attachment first".into();
            }
        }
    }

    /// Delete the mesh vertex nearest a world point (W in the mesh tool).
    pub fn mesh_delete_at(&mut self, world: (f64, f64), pose: &Pose) {
        let Some((slot, att)) = self.selected_attachment(pose) else {
            self.status = "select an attachment first".into();
            return;
        };
        let Some(slot_index) = pose.slot_index(&slot) else { return };
        let index = match pose.geometry_for(slot_index) {
            Some(AttachmentGeometry::Mesh { world: vertices, .. }) | Some(AttachmentGeometry::Outline { world: vertices, .. }) => {
                let tolerance = 10.0 / self.camera.zoom;
                (0..vertices.len() / 2).find(|&v| {
                    ((vertices[v * 2] - world.0).powi(2) + (vertices[v * 2 + 1] - world.1).powi(2)).sqrt() <= tolerance
                })
            }
            _ => None,
        };
        let Some(index) = index else {
            self.status = "no vertex under the cursor".into();
            return;
        };
        self.snapshot();
        let mut removed = false;
        if let Some(attachment) = self.attachment_mut(&slot, &att) {
            removed = if ops::path_editable(attachment) {
                ops::delete_path_vertex(attachment, index)
            } else {
                ops::delete_mesh_vertex(attachment, index)
            };
        }
        if removed {
            self.status = format!("deleted vertex {index} from {att}");
            self.refresh();
        } else {
            self.undo.pop();
        }
    }

    pub fn begin_drag(&mut self, rect: Rect, pointer: Pos2, pose: &Pose) -> Option<Drag> {
        let world = self.to_world(rect, pointer);
        match self.tool {
            Tool::Weights => {
                let (slot, att) = self.selected_attachment(pose)?;
                self.snapshot();
                self.brush_last = None;
                self.brush.bone = self.brush_bone.clone();
                Some(Drag::Paint { slot, att })
            }
            Tool::Mesh => {
                let (slot, att) = self.selected_attachment(pose)?;
                let slot_index = pose.slot_index(&slot)?;
                let geo = pose.geometry_for(slot_index)?;
                let vertices: &[f64] = match geo {
                    AttachmentGeometry::Mesh { world, .. } | AttachmentGeometry::Outline { world, .. } => world,
                    _ => return None,
                };
                let tolerance = 12.0 / self.camera.zoom;
                let found = (0..vertices.len() / 2).find(|&v| {
                    let dx = vertices[v * 2] - world.0;
                    let dy = vertices[v * 2 + 1] - world.1;
                    (dx * dx + dy * dy).sqrt() <= tolerance
                });
                let index = found?;
                self.snapshot();
                Some(Drag::Vertex { slot, att, index })
            }
            Tool::Create => {
                // Create tool: a drag from empty space makes a new bone whose length
                // is the drag distance, exactly like dragging in Spine's setup pose.
                let parent = self.selected_bone_name();
                let parent_xy = parent
                    .as_deref()
                    .and_then(|p| self.project.bones.iter().find(|b| b.name == p))
                    .map(|b| (b.x(), b.y()))
                    .unwrap_or((0.0, 0.0));
                self.snapshot();
                let name = ops::add_bone(&mut self.project, "bone", parent.as_deref());
                if let Some(bone) = self.project.bones.iter_mut().find(|b| b.name == name) {
                    bone.x = Some(world.0 - parent_xy.0);
                    bone.y = Some(world.1 - parent_xy.1);
                }
                let name_copy = name.clone();
                self.selection = Some(Selection::Bone(name.clone()));
                self.status = format!("created bone {name_copy}");
                self.refresh();
                let bone_index = pose.bone_index(&name).or(self.project.bones.iter().position(|b| b.name == name));
                let bone_index = bone_index?;
                let bone = &pose.bones.get(bone_index)?;
                let parent_inv = bone.parent.map(|p| pose.bones[p].mat);
                let (gx, gy) = match parent_inv {
                    Some(mat) => mat.inverse_point(world.0, world.1),
                    None => world,
                };
                Some(Drag::Bone {
                    name: name.clone(),
                    grab: (gx, gy),
                    base_x: 0.0,
                    base_y: 0.0,
                    base_rotation: 0.0,
                    base_scale: (1.0, 1.0),
                    start_world: world,
                })
            }
            Tool::Pose => {
                // Pose tool: rotate the chain that reaches the grabbed bone, like
                // Spine's multi-bone IK posing, by driving the parent of the hit bone.
                let bone_index = self.bone_at(pose, world).or_else(|| self.selected_bone_index(pose))?;
                let target = pose.bones[bone_index].parent.unwrap_or(bone_index);
                let bone = &pose.bones[target];
                let name = bone.name.clone();
                let (x, y, rotation, scale_x, scale_y) = self.bone_edit_values(&name);
                self.snapshot();
                Some(Drag::Bone {
                    name,
                    grab: (0.0, 0.0),
                    base_x: x,
                    base_y: y,
                    base_rotation: rotation,
                    base_scale: (scale_x, scale_y),
                    start_world: world,
                })
            }
            Tool::Move | Tool::Rotate | Tool::Scale | Tool::Shear | Tool::Select => {
                let bone_index = self.bone_at(pose, world).or_else(|| self.selected_bone_index(pose))?;
                let bone = &pose.bones[bone_index];
                let name = bone.name.clone();
                let (x, y, rotation, scale_x, scale_y) = self.bone_edit_values(&name);
                let parent_inv = bone.parent.map(|p| pose.bones[p].mat);
                let (gx, gy) = match parent_inv {
                    Some(mat) => mat.inverse_point(world.0, world.1),
                    None => world,
                };
                self.snapshot();
                Some(Drag::Bone {
                    name,
                    grab: (gx - x, gy - y),
                    base_x: x,
                    base_y: y,
                    base_rotation: rotation,
                    base_scale: (scale_x, scale_y),
                    start_world: world,
                })
            }
        }
    }

    fn apply_drag(&mut self, world: (f64, f64), pose: &Pose) {
        match self.drag.take() {
            Some(Drag::Vertex { slot, att, index }) => {
                let Some(slot_index) = pose.slot_index(&slot) else { return };
                let mat = pose.bones[pose.slots[slot_index].bone].mat;
                if let Some(attachment) = self.attachment_mut(&slot, &att) {
                    if ops::path_editable(attachment) {
                        ops::move_path_vertex(&mat, attachment, index, world.0, world.1);
                    } else {
                        ops::move_mesh_vertex(&mat, attachment, index, world.0, world.1);
                    }
                }
                self.drag = Some(Drag::Vertex { slot, att, index });
                self.refresh();
            }
            Some(Drag::Paint { slot, att }) => {
                let Some(slot_index) = pose.slot_index(&slot) else { return };
                let bone = pose.slots[slot_index].bone;
                let mat = pose.bones[bone].mat;
                let context = ops::PaintContext { world: self.mesh_world_of(pose, slot_index), bone_mat: mat };
                let brush = self.brush.clone();
                let last = self.brush_last;
                if let Some(attachment) = self.attachment_mut(&slot, &att) {
                    let touched = ops::paint_weights_with(attachment, &context, world.0, world.1, &brush, last);
                    if touched > 0 {
                        self.status = format!("painted {touched} vertices with {}", brush.bone);
                    }
                }
                self.brush_last = Some(world);
                self.drag = Some(Drag::Paint { slot, att });
                self.refresh();
            }
            Some(mut drag @ Drag::Bone { .. }) => {
                if let Drag::Bone { name, grab, base_x, base_y, base_rotation, base_scale, start_world } = &mut drag {
                    match self.tool {
                        Tool::Rotate => {
                            let bone_index = pose.bone_index(name);
                            let origin = bone_index.map(|i| (pose.bones[i].mat.world_x, pose.bones[i].mat.world_y)).unwrap_or((0.0, 0.0));
                            let a0 = (start_world.1 - origin.1).atan2(start_world.0 - origin.0);
                            let a1 = (world.1 - origin.1).atan2(world.0 - origin.0);
                            let next = *base_rotation + (a1 - a0).to_degrees();
                            self.write_bone_rotation(name, next);
                        }
                        Tool::Pose => {
                            let bone_index = pose.bone_index(name);
                            let origin = bone_index.map(|i| (pose.bones[i].mat.world_x, pose.bones[i].mat.world_y)).unwrap_or((0.0, 0.0));
                            let a0 = (start_world.1 - origin.1).atan2(start_world.0 - origin.0);
                            let a1 = (world.1 - origin.1).atan2(world.0 - origin.0);
                            let next = *base_rotation + (a1 - a0).to_degrees();
                            self.write_bone_rotation(name, next);
                        }
                        Tool::Scale => {
                            let bone_index = pose.bone_index(name);
                            let origin = bone_index.map(|i| (pose.bones[i].mat.world_x, pose.bones[i].mat.world_y)).unwrap_or((0.0, 0.0));
                            let d0 = ((start_world.0 - origin.0).powi(2) + (start_world.1 - origin.1).powi(2)).sqrt().max(1e-3);
                            let d1 = ((world.0 - origin.0).powi(2) + (world.1 - origin.1).powi(2)).sqrt();
                            let ratio = (d1 / d0).clamp(0.05, 20.0);
                            self.write_bone_scale(name, base_scale.0 * ratio, base_scale.1 * ratio);
                        }
                        Tool::Shear => {
                            let bone_index = pose.bone_index(name);
                            let origin = bone_index.map(|i| (pose.bones[i].mat.world_x, pose.bones[i].mat.world_y)).unwrap_or((0.0, 0.0));
                            let a0 = (start_world.1 - origin.1).atan2(start_world.0 - origin.0);
                            let a1 = (world.1 - origin.1).atan2(world.0 - origin.0);
                            let shear = (a1 - a0).to_degrees();
                            self.write_bone_shear(name, shear);
                        }
                        _ => {
                            let parent = pose.bone_index(name).and_then(|i| pose.bones[i].parent);
                            let (lx, ly) = match parent {
                                Some(p) => pose.bones[p].mat.inverse_point(world.0, world.1),
                                None => world,
                            };
                            let _ = (base_x, base_y);
                            self.write_bone_xy(name, lx - grab.0, ly - grab.1);
                        }
                    }
                }
                self.drag = Some(drag);
                self.refresh();
            }
            None => {}
        }
    }

    fn mesh_world_of(&self, pose: &Pose, slot: usize) -> Vec<f64> {
        match pose.geometry_for(slot) {
            Some(AttachmentGeometry::Mesh { world, .. }) => world.clone(),
            _ => Vec::new(),
        }
    }

    fn click_select(&mut self, world: (f64, f64), pose: &Pose) {
        if self.show_bones {
            if let Some(index) = self.bone_at(pose, world) {
                let name = pose.bones[index].name.clone();
                self.selection = Some(Selection::Bone(name));
                self.status = format!("selected bone {}", pose.bones[index].name);
                return;
            }
        }
        for slot in pose.draw_order.clone().into_iter().rev() {
            let Some(geo) = pose.geometry_for(slot) else { continue };
            if geometry_hit(geo, world, 6.0 / self.camera.zoom) {
                let slot_name = pose.slots[slot].name.clone();
                self.selection = Some(Selection::Slot(slot_name.clone()));
                if let Some(name) = &pose.slots[slot].attachment {
                    self.selection = Some(Selection::Attachment(slot_name.clone(), name.clone()));
                }
                self.status = format!("selected slot {slot_name}");
                return;
            }
        }
        self.selection = None;
    }

    fn bone_at(&self, pose: &Pose, world: (f64, f64)) -> Option<usize> {
        let tolerance = 12.0 / self.camera.zoom;
        let mut best: Option<(usize, f64)> = None;
        for (i, bone) in pose.bones.iter().enumerate() {
            let (tx, ty) = bone.mat.apply(bone.length, 0.0);
            let d = segment_distance(world.0, world.1, bone.mat.world_x, bone.mat.world_y, tx, ty);
            if d <= tolerance && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((i, d));
            }
        }
        best.map(|(i, _)| i)
    }

    fn selected_bone_index(&self, pose: &Pose) -> Option<usize> {
        self.selected_bone_name().and_then(|name| pose.bone_index(&name))
    }

    fn selected_attachment(&self, pose: &Pose) -> Option<(String, String)> {
        match &self.selection {
            Some(Selection::Attachment(slot, att)) => Some((slot.clone(), att.clone())),
            Some(Selection::Slot(slot)) => {
                let index = pose.slot_index(slot)?;
                pose.slots[index].attachment.clone().map(|att| (slot.clone(), att))
            }
            _ => None,
        }
    }

    // --- writing edits ------------------------------------------------------

    /// Current editable values of a bone: the key at this frame when the channel
    /// is keyed here, otherwise the setup pose.
    pub fn bone_edit_values(&self, name: &str) -> (f64, f64, f64, f64, f64) {
        let mut out = self
            .project
            .bones
            .iter()
            .find(|b| b.name == name)
            .map(|b| (b.x(), b.y(), b.rotation(), b.scale_x(), b.scale_y()))
            .unwrap_or((0.0, 0.0, 0.0, 1.0, 1.0));
        let fps = self.fps();
        let time = keys::quantize(self.time, fps);
        if let Some(anim) = self.project.animations.get(&self.animation) {
            for channel in keys::animation_channels(anim) {
                if channel.owner != name {
                    continue;
                }
                let Some(index) = (0..channel.keys.len()).find(|&i| (channel.keys.time_at(i) - time).abs() < 1e-6) else { continue };
                match channel.channel {
                    "rotate" => {
                        if let Some(v) = channel.keys.value_at(index, "angle") {
                            out.2 = v;
                        }
                    }
                    "translate" => {
                        if let Some(v) = channel.keys.value_at(index, "x") {
                            out.0 = v;
                        }
                        if let Some(v) = channel.keys.value_at(index, "y") {
                            out.1 = v;
                        }
                    }
                    "scale" => {
                        if let Some(v) = channel.keys.value_at(index, "x") {
                            out.3 = v;
                        }
                        if let Some(v) = channel.keys.value_at(index, "y") {
                            out.4 = v;
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    }

    pub fn write_bone_xy(&mut self, bone: &str, x: f64, y: f64) {
        if self.write_keyed(bone, "translate", "x", x) && self.write_keyed(bone, "translate", "y", y) {
            if self.autokey {
                self.key_pose();
            }
            return;
        }
        if let Some(b) = self.project.bones.iter_mut().find(|b| b.name == bone) {
            b.x = Some(ops::round_to(x, 4));
            b.y = Some(ops::round_to(y, 4));
        }
        if self.autokey {
            self.key_pose();
        }
    }

    pub fn write_bone_rotation(&mut self, bone: &str, degrees: f64) {
        if self.write_keyed(bone, "rotate", "angle", degrees) {
            if self.autokey {
                self.key_pose();
            }
            return;
        }
        if let Some(b) = self.project.bones.iter_mut().find(|b| b.name == bone) {
            b.rotation = Some(ops::round_to(degrees, 4));
        }
        if self.autokey {
            self.key_pose();
        }
    }

    pub fn write_bone_scale(&mut self, bone: &str, sx: f64, sy: f64) {
        if self.write_keyed(bone, "scale", "x", sx) && self.write_keyed(bone, "scale", "y", sy) {
            if self.autokey {
                self.key_pose();
            }
            return;
        }
        if let Some(b) = self.project.bones.iter_mut().find(|b| b.name == bone) {
            b.scale_x = Some(ops::round_to(sx, 4));
            b.scale_y = Some(ops::round_to(sy, 4));
        }
        if self.autokey {
            self.key_pose();
        }
    }

    /// Write into the key at this frame, if the channel has one. Returns whether
    /// it did (so the caller falls back to the setup pose when it did not).
    fn write_keyed(&mut self, bone: &str, channel: &str, prop: &str, value: f64) -> bool {
        let fps = self.fps();
        let time = keys::quantize(self.time, fps);
        let Some(anim) = self.project.animations.get_mut(&self.animation) else { return false };
        let Some(mut keys) = keys::channel_keys_mut(anim, "bones", channel, bone, None) else { return false };
        let Some(index) = (0..keys.len()).find(|&i| (keys.time_at(i) - time).abs() < 1e-6) else { return false };
        keys.set_value(index, prop, ops::round_to(value, 4))
    }

    /// Shear tool: accumulates the drag angle into the bone's `shearY`.
    pub fn write_bone_shear(&mut self, bone: &str, degrees: f64) {
        let current = self.project.bones.iter().find(|b| b.name == bone).map(|b| b.shear_y()).unwrap_or(0.0);
        let value = current + degrees;
        if let Some(b) = self.project.bones.iter_mut().find(|b| b.name == bone) {
            b.shear_y = Some(ops::round_to(value, 4));
        }
        if self.autokey {
            self.key_pose();
        }
    }

}

fn segment_distance(px: f64, py: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = dx * dx + dy * dy;
    let t = if len != 0.0 { (((px - x1) * dx + (py - y1) * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
    ((px - (x1 + t * dx)).powi(2) + (py - (y1 + t * dy)).powi(2)).sqrt()
}

fn geometry_hit(geo: &AttachmentGeometry, world: (f64, f64), tolerance: f64) -> bool {
    match geo {
        AttachmentGeometry::Region { matrix, width, height, .. } => {
            let (lx, ly) = matrix.inverse_point(world.0, world.1);
            lx.abs() <= width / 2.0 + tolerance && ly.abs() <= height / 2.0 + tolerance
        }
        AttachmentGeometry::Mesh { world: vertices, triangles, .. } => {
            for t in triangles.chunks(3) {
                if t.len() < 3 {
                    continue;
                }
                let (i0, i1, i2) = (t[0] as usize, t[1] as usize, t[2] as usize);
                if point_in_triangle(
                    world.0,
                    world.1,
                    vertices[i0 * 2],
                    vertices[i0 * 2 + 1],
                    vertices[i1 * 2],
                    vertices[i1 * 2 + 1],
                    vertices[i2 * 2],
                    vertices[i2 * 2 + 1],
                ) {
                    return true;
                }
            }
            false
        }
        AttachmentGeometry::Outline { world: vertices, .. } => (2..vertices.len()).step_by(2).any(|i| {
            segment_distance(world.0, world.1, vertices[i - 2], vertices[i - 1], vertices[i], vertices[i + 1]) <= tolerance
        }),
        AttachmentGeometry::Point { world: point, .. } => (point[0] - world.0).hypot(point[1] - world.1) <= tolerance,
        AttachmentGeometry::Missing { .. } => false,
    }
}

fn point_in_triangle(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> bool {
    let d1 = (px - bx) * (ay - by) - (ax - bx) * (py - by);
    let d2 = (px - cx) * (by - cy) - (bx - cx) * (py - cy);
    let d3 = (px - ax) * (cy - ay) - (cx - ax) * (py - ay);
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

fn stroke_polygon(painter: &egui::Painter, points: &[Pos2], highlighted: bool) {
    if points.len() < 2 {
        return;
    }
    let mut closed = points.to_vec();
    closed.push(points[0]);
    let color = if highlighted { Color32::from_rgb(127, 212, 255) } else { Color32::from_rgba_unmultiplied(200, 200, 200, 90) };
    painter.add(Shape::line(closed, Stroke::new(1.0_f32, color)));
}

/// Mesh wireframe: triangle edges, highlighted when the attachment is selected.
fn stroke_mesh(painter: &egui::Painter, triangles: &[u32], world: &[f64], to_screen: impl Fn(f64, f64) -> Pos2, highlighted: bool) {
    let color = if highlighted { Color32::from_rgb(127, 212, 255) } else { Color32::from_rgba_unmultiplied(120, 200, 255, 120) };
    let stroke = Stroke::new(1.0_f32, color);
    for t in triangles.chunks(3) {
        if t.len() < 3 {
            continue;
        }
        let points: Vec<Pos2> = t
            .iter()
            .map(|&i| to_screen(world[i as usize * 2], world[i as usize * 2 + 1]))
            .collect();
        let mut closed = points.clone();
        closed.push(points[0]);
        painter.add(Shape::line(closed, stroke));
    }
}

/// Blue → green → red as the weight goes 0 → 0.5 → 1.
fn weight_color(weight: f64) -> Color32 {
    let w = weight.clamp(0.0, 1.0);
    let alpha = (60.0 + 160.0 * w) as u8;
    if w < 0.5 {
        Color32::from_rgba_unmultiplied((40.0 + 120.0 * (w * 2.0)) as u8, (120.0 + 120.0 * (w * 2.0)) as u8, 230, alpha)
    } else {
        Color32::from_rgba_unmultiplied(230, (240.0 - 200.0 * ((w - 0.5) * 2.0)) as u8, (230.0 - 180.0 * ((w - 0.5) * 2.0)) as u8, alpha)
    }
}
