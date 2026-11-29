//! A small dependency free vector icon set, painted straight into an
//! [`egui::Painter`].
//!
//! Every icon is drawn from lines, triangles, circles, sampled arcs and
//! rectangles inside the rect it is handed, so the same drawing works as a
//! 14 px tree row glyph and as an 18 px toolbar glyph. Coordinates in the
//! drawing code are unit coordinates: `(0.0, 0.0)` is the top left of the
//! inset drawing box and `(1.0, 1.0)` its bottom right.
#![allow(dead_code)]

use egui::{Color32, Pos2, Shape, Stroke, Vec2};

use crate::theme;

/// Fraction of the icon box left empty on every side, so strokes never touch
/// the widget edge.
const INSET: f32 = 0.15;
/// Hairline: fine details (ticks, seams).
const HAIR: f32 = 0.075;
/// Regular icon stroke.
const LINE: f32 = 0.095;
/// Emphasised stroke: arrow shafts, diamond outlines, bars.
const BOLD: f32 = 0.13;

/// Size of a flat toolbar button, matching Spine's 22 px toolbar buttons.
const BUTTON_SIZE: f32 = 22.0;
/// Inner padding of a toolbar button around its glyph.
const BUTTON_PAD: f32 = 2.0;

/// The icons the editor can draw.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Play, Pause, PlayBack, StepBack, StepForward, FirstFrame, LastFrame, PrevKey, NextKey, Loop, Repeat,
    Key, KeyAdd, KeyRemove, Save, SaveAs, Open, NewFile, Folder, Undo, Redo, Gear, Search, Filter,
    Bone, Slot, Mesh, Weights, Constraint, Physics, Skin, Animation, Event, Path, BoundingBox, Clipping,
    Eye, EyeOff, Lock, Unlock, Plus, Minus, ChevronDown, ChevronRight, Trash, Duplicate, Rename,
    Grid, Ghost, Ruler, Camera, ZoomIn, ZoomOut, ZoomFit, Check, Cross, Dot, Playhead, Curve, Stepped, Linear,
}

/// Every icon exactly once, in declaration order. Used by the tests and handy
/// for icon pickers.
pub const ALL: [Icon; 61] = [
    Icon::Play, Icon::Pause, Icon::PlayBack, Icon::StepBack, Icon::StepForward, Icon::FirstFrame,
    Icon::LastFrame, Icon::PrevKey, Icon::NextKey, Icon::Loop, Icon::Repeat,
    Icon::Key, Icon::KeyAdd, Icon::KeyRemove, Icon::Save, Icon::SaveAs, Icon::Open, Icon::NewFile,
    Icon::Folder, Icon::Undo, Icon::Redo, Icon::Gear, Icon::Search, Icon::Filter,
    Icon::Bone, Icon::Slot, Icon::Mesh, Icon::Weights, Icon::Constraint, Icon::Physics, Icon::Skin,
    Icon::Animation, Icon::Event, Icon::Path, Icon::BoundingBox, Icon::Clipping,
    Icon::Eye, Icon::EyeOff, Icon::Lock, Icon::Unlock, Icon::Plus, Icon::Minus, Icon::ChevronDown,
    Icon::ChevronRight, Icon::Trash, Icon::Duplicate, Icon::Rename,
    Icon::Grid, Icon::Ghost, Icon::Ruler, Icon::Camera, Icon::ZoomIn, Icon::ZoomOut, Icon::ZoomFit,
    Icon::Check, Icon::Cross, Icon::Dot, Icon::Playhead, Icon::Curve, Icon::Stepped, Icon::Linear,
];

/// Draw `icon` filled into `rect`, in `color`.
pub fn paint(painter: &egui::Painter, rect: egui::Rect, icon: Icon, color: egui::Color32) {
    if !rect.is_positive() {
        return;
    }
    let side = rect.width().min(rect.height());
    // Square drawing box, centred: an icon never stretches to a wide rect.
    let box_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(side));
    let pen = Pen {
        painter,
        rect: box_rect.shrink(side * INSET),
        color,
        side: (side * (1.0 - 2.0 * INSET)).max(1.0),
    };
    draw(&pen, icon);
}

/// A flat toolbar button that draws the icon and shows `tooltip` on hover.
/// `active` draws the pressed/accent state.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str, active: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(BUTTON_SIZE), egui::Sense::click());
    let hovered = response.hovered();
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, button_face(active, hovered));
        painter.rect_stroke(rect.shrink(0.5_f32), 0.0, Stroke::new(1.0_f32, theme::LINE));
        let color = if active || hovered { Color32::WHITE } else { theme::TEXT };
        paint(painter, rect.shrink(BUTTON_PAD), icon, color);
    }
    response.on_hover_text(tooltip)
}

/// A toolbar button with an icon and a text label after it, same active and
/// tooltip behaviour as [`icon_button`].
pub fn icon_text_button(ui: &mut egui::Ui, icon: Icon, label: &str, tooltip: &str, active: bool) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui.fonts(|f| f.layout_no_wrap(label.to_owned(), font, theme::TEXT));
    let text_size = galley.size();
    let width = (BUTTON_SIZE + BUTTON_PAD * 2.0 + 3.0 + text_size.x).max(BUTTON_SIZE);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, BUTTON_SIZE), egui::Sense::click());
    let hovered = response.hovered();
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, button_face(active, hovered));
        painter.rect_stroke(rect.shrink(0.5_f32), 0.0, Stroke::new(1.0_f32, theme::LINE));
        let color = if active || hovered { Color32::WHITE } else { theme::TEXT };
        let glyph = BUTTON_SIZE - BUTTON_PAD * 2.0;
        let icon_rect = egui::Rect::from_min_size(
            Pos2::new(rect.left() + BUTTON_PAD, rect.center().y - glyph * 0.5),
            Vec2::splat(glyph),
        );
        paint(painter, icon_rect, icon, color);
        let text_pos = Pos2::new(icon_rect.right() + 3.0, rect.center().y - text_size.y * 0.5);
        painter.galley_with_override_text_color(text_pos, galley, color);
    }
    response.on_hover_text(tooltip)
}

/// A small square toggle used in tree rows (the visibility eye, the lock).
pub fn toggle(ui: &mut egui::Ui, icon: Icon, on: bool, tooltip: &str, size: f32) -> egui::Response {
    let size = size.max(8.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let hovered = response.hovered();
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let face = if hovered {
            theme::CONTROL_HOVER
        } else if on {
            theme::CONTROL
        } else {
            Color32::TRANSPARENT
        };
        if face != Color32::TRANSPARENT {
            painter.rect_filled(rect, 0.0, face);
            painter.rect_stroke(rect.shrink(0.5_f32), 0.0, Stroke::new(1.0_f32, theme::LINE));
        }
        let color = if on || hovered { theme::TEXT } else { theme::TEXT_FAINT };
        paint(painter, rect.shrink((size * 0.12).max(1.0)), icon, color);
    }
    response.on_hover_text(tooltip)
}

fn button_face(active: bool, hovered: bool) -> Color32 {
    if active {
        theme::ACCENT_SOFT
    } else if hovered {
        theme::CONTROL_HOVER
    } else {
        theme::CONTROL
    }
}

/// Unit coordinate of a drawing.
type Pt = (f32, f32);

/// A painter restricted to one icon box, with unit coordinates and stroke
/// widths relative to the box size.
struct Pen<'a> {
    painter: &'a egui::Painter,
    rect: egui::Rect,
    color: Color32,
    side: f32,
}

impl<'a> Pen<'a> {
    fn at(&self, p: Pt) -> Pos2 {
        Pos2::new(
            self.rect.left() + p.0 * self.rect.width(),
            self.rect.top() + p.1 * self.rect.height(),
        )
    }

    fn pts(&self, ps: &[Pt]) -> Vec<Pos2> {
        ps.iter().map(|&p| self.at(p)).collect()
    }

    fn stroke(&self, k: f32) -> Stroke {
        Stroke::new((self.side * k).max(0.85), self.color)
    }

    fn path(&self, ps: &[Pt], k: f32) {
        if ps.len() < 2 {
            return;
        }
        self.painter.add(Shape::line(self.pts(ps), self.stroke(k)));
    }

    fn outline(&self, ps: &[Pt], k: f32) {
        if ps.len() < 2 {
            return;
        }
        self.painter.add(Shape::closed_line(self.pts(ps), self.stroke(k)));
    }

    fn fill(&self, ps: &[Pt]) {
        if ps.len() < 3 {
            return;
        }
        self.painter.add(Shape::convex_polygon(self.pts(ps), self.color, Stroke::NONE));
    }

    /// A filled polygon with a same coloured hairline rim, which keeps small
    /// filled shapes crisp at 14 px.
    fn solid(&self, ps: &[Pt], k: f32) {
        if ps.len() < 3 {
            return;
        }
        self.painter.add(Shape::convex_polygon(self.pts(ps), self.color, self.stroke(k)));
    }

    fn box_outline(&self, a: Pt, b: Pt, k: f32) {
        self.outline(&[(a.0, a.1), (b.0, a.1), (b.0, b.1), (a.0, b.1)], k);
    }

    fn box_fill(&self, a: Pt, b: Pt) {
        self.fill(&[(a.0, a.1), (b.0, a.1), (b.0, b.1), (a.0, b.1)]);
    }

    fn disc(&self, c: Pt, r: f32) {
        self.painter.circle_filled(self.at(c), r * self.side, self.color);
    }

    fn ring(&self, c: Pt, r: f32, k: f32) {
        self.painter.circle_stroke(self.at(c), r * self.side, self.stroke(k));
    }

    fn arc(&self, c: Pt, r: f32, a0: f32, a1: f32, k: f32) {
        let ps = self.arc_pts(c, r, r, a0, a1, 20);
        self.path(&ps, k);
    }

    /// Points along an elliptical arc, angles in degrees, y pointing down.
    fn arc_pts(&self, c: Pt, rx: f32, ry: f32, a0: f32, a1: f32, steps: usize) -> Vec<Pt> {
        let n = steps.max(2);
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let a = (a0 + (a1 - a0) * t).to_radians();
                (c.0 + rx * a.cos(), c.1 + ry * a.sin())
            })
            .collect()
    }

    fn quad(&self, p0: Pt, p1: Pt, p2: Pt, steps: usize) -> Vec<Pt> {
        let n = steps.max(2);
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let u = 1.0 - t;
                (
                    u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
                    u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
                )
            })
            .collect()
    }

    fn cubic(&self, p0: Pt, p1: Pt, p2: Pt, p3: Pt, steps: usize) -> Vec<Pt> {
        let n = steps.max(3);
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let u = 1.0 - t;
                let (u2, t2) = (u * u, t * t);
                (
                    u2 * u * p0.0 + 3.0 * u2 * t * p1.0 + 3.0 * u * t2 * p2.0 + t2 * t * p3.0,
                    u2 * u * p0.1 + 3.0 * u2 * t * p1.1 + 3.0 * u * t2 * p2.1 + t2 * t * p3.1,
                )
            })
            .collect()
    }

    /// A filled arrow head with its tip at `tip`, pointing along `dir`.
    fn head(&self, tip: Pt, dir: Pt, len: f32, half: f32) {
        let d = Vec2::new(dir.0, dir.1).normalized();
        if d == Vec2::ZERO {
            return;
        }
        let n = Vec2::new(-d.y, d.x);
        let tip_p = self.at(tip);
        let base = tip_p - d * (len * self.side);
        let offset = n * (half * self.side);
        self.painter.add(Shape::convex_polygon(
            vec![tip_p, base + offset, base - offset],
            self.color,
            Stroke::NONE,
        ));
    }

    fn dashed(&self, a: Pt, b: Pt, k: f32) {
        let p0 = self.at(a);
        let p1 = self.at(b);
        let len = (p1 - p0).length();
        if len <= 0.5 {
            return;
        }
        let dash = (self.side * 0.14).max(1.0);
        let dir = (p1 - p0) / len;
        let mut t = 0.0;
        while t < len {
            let t1 = (t + dash).min(len);
            self.painter
                .line_segment([p0 + dir * t, p0 + dir * t1], self.stroke(k));
            t += dash * 2.0;
        }
    }
}

fn draw(pen: &Pen<'_>, icon: Icon) {
    match icon {
        // -- transport ---------------------------------------------------
        Icon::Play => pen.solid(&[(0.24, 0.10), (0.88, 0.50), (0.24, 0.90)], HAIR),
        Icon::Pause => {
            pen.box_fill((0.22, 0.12), (0.40, 0.88));
            pen.box_fill((0.60, 0.12), (0.78, 0.88));
        }
        Icon::PlayBack => pen.solid(&[(0.76, 0.10), (0.12, 0.50), (0.76, 0.90)], HAIR),
        Icon::StepBack => {
            pen.box_fill((0.10, 0.12), (0.22, 0.88));
            pen.solid(&[(0.86, 0.12), (0.34, 0.50), (0.86, 0.88)], HAIR);
        }
        Icon::StepForward => {
            pen.box_fill((0.78, 0.12), (0.90, 0.88));
            pen.solid(&[(0.14, 0.12), (0.66, 0.50), (0.14, 0.88)], HAIR);
        }
        Icon::FirstFrame => {
            pen.box_fill((0.08, 0.10), (0.20, 0.90));
            pen.solid(&[(0.56, 0.12), (0.26, 0.50), (0.56, 0.88)], HAIR);
            pen.solid(&[(0.90, 0.12), (0.60, 0.50), (0.90, 0.88)], HAIR);
        }
        Icon::LastFrame => {
            pen.box_fill((0.80, 0.10), (0.92, 0.90));
            pen.solid(&[(0.12, 0.12), (0.42, 0.50), (0.12, 0.88)], HAIR);
            pen.solid(&[(0.46, 0.12), (0.76, 0.50), (0.46, 0.88)], HAIR);
        }
        Icon::PrevKey => {
            pen.solid(&[(0.68, 0.28), (0.92, 0.50), (0.68, 0.72), (0.44, 0.50)], HAIR);
            pen.path(&[(0.42, 0.50), (0.20, 0.50)], LINE);
            pen.head((0.10, 0.50), (-1.0, 0.0), 0.16, 0.12);
        }
        Icon::NextKey => {
            pen.solid(&[(0.32, 0.28), (0.56, 0.50), (0.32, 0.72), (0.08, 0.50)], HAIR);
            pen.path(&[(0.58, 0.50), (0.80, 0.50)], LINE);
            pen.head((0.90, 0.50), (1.0, 0.0), 0.16, 0.12);
        }
        Icon::Loop => {
            pen.arc((0.50, 0.50), 0.34, 25.0, 320.0, LINE);
            let a = 320.0_f32.to_radians();
            let tip = (0.50 + 0.34 * a.cos(), 0.50 + 0.34 * a.sin());
            pen.head(tip, (-a.sin(), a.cos()), 0.22, 0.13);
        }
        Icon::Repeat => {
            pen.path(&[(0.20, 0.24), (0.80, 0.24), (0.80, 0.44)], LINE);
            pen.head((0.80, 0.52), (0.0, 1.0), 0.16, 0.12);
            pen.path(&[(0.80, 0.76), (0.20, 0.76), (0.20, 0.56)], LINE);
            pen.head((0.20, 0.48), (0.0, -1.0), 0.16, 0.12);
        }

        // -- animation / file --------------------------------------------
        Icon::Key => pen.outline(&[(0.50, 0.08), (0.92, 0.50), (0.50, 0.92), (0.08, 0.50)], BOLD),
        Icon::KeyAdd => {
            pen.outline(&[(0.40, 0.06), (0.76, 0.42), (0.40, 0.78), (0.04, 0.42)], LINE);
            pen.path(&[(0.66, 0.80), (0.94, 0.80)], LINE);
            pen.path(&[(0.80, 0.66), (0.80, 0.94)], LINE);
        }
        Icon::KeyRemove => {
            pen.outline(&[(0.40, 0.06), (0.76, 0.42), (0.40, 0.78), (0.04, 0.42)], LINE);
            pen.path(&[(0.66, 0.80), (0.94, 0.80)], LINE);
        }
        Icon::Save => {
            pen.outline(
                &[(0.12, 0.10), (0.72, 0.10), (0.90, 0.28), (0.90, 0.90), (0.12, 0.90)],
                LINE,
            );
            pen.box_outline((0.30, 0.10), (0.62, 0.38), LINE);
            pen.box_outline((0.24, 0.54), (0.78, 0.90), LINE);
        }
        Icon::SaveAs => {
            pen.outline(
                &[(0.08, 0.08), (0.54, 0.08), (0.68, 0.22), (0.68, 0.66), (0.08, 0.66)],
                LINE,
            );
            pen.box_outline((0.20, 0.08), (0.44, 0.28), LINE);
            pen.solid(&[(0.58, 0.80), (0.84, 0.54), (0.94, 0.64), (0.68, 0.90)], HAIR);
            pen.fill(&[(0.58, 0.80), (0.68, 0.90), (0.44, 0.86)]);
        }
        Icon::Open => {
            pen.outline(
                &[(0.08, 0.80), (0.08, 0.20), (0.34, 0.20), (0.42, 0.30), (0.82, 0.30), (0.82, 0.44)],
                LINE,
            );
            pen.outline(&[(0.08, 0.80), (0.22, 0.46), (0.96, 0.46), (0.82, 0.80)], LINE);
        }
        Icon::NewFile => {
            pen.outline(
                &[(0.22, 0.08), (0.64, 0.08), (0.80, 0.24), (0.80, 0.92), (0.22, 0.92)],
                LINE,
            );
            pen.path(&[(0.64, 0.08), (0.64, 0.24), (0.80, 0.24)], HAIR);
            pen.path(&[(0.51, 0.44), (0.51, 0.72)], LINE);
            pen.path(&[(0.37, 0.58), (0.65, 0.58)], LINE);
        }
        Icon::Folder => {
            pen.outline(
                &[(0.08, 0.84), (0.08, 0.18), (0.38, 0.18), (0.46, 0.28), (0.92, 0.28), (0.92, 0.84)],
                LINE,
            );
            pen.path(&[(0.08, 0.30), (0.46, 0.30)], HAIR);
        }
        Icon::Undo => {
            pen.head((0.10, 0.28), (-1.0, 0.0), 0.20, 0.13);
            let mut ps = vec![(0.28, 0.28), (0.76, 0.28)];
            ps.extend(pen.quad((0.76, 0.28), (0.92, 0.28), (0.92, 0.50), 8));
            ps.extend(pen.quad((0.92, 0.50), (0.92, 0.74), (0.76, 0.74), 8));
            ps.push((0.50, 0.74));
            pen.path(&ps, LINE);
        }
        Icon::Redo => {
            pen.head((0.90, 0.28), (1.0, 0.0), 0.20, 0.13);
            let mut ps = vec![(0.72, 0.28), (0.24, 0.28)];
            ps.extend(pen.quad((0.24, 0.28), (0.08, 0.28), (0.08, 0.50), 8));
            ps.extend(pen.quad((0.08, 0.50), (0.08, 0.74), (0.24, 0.74), 8));
            ps.push((0.50, 0.74));
            pen.path(&ps, LINE);
        }
        Icon::Gear => {
            pen.ring((0.50, 0.50), 0.28, LINE);
            pen.ring((0.50, 0.50), 0.11, LINE);
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                let (s, c) = (a.sin(), a.cos());
                pen.path(
                    &[
                        (0.50 + 0.34 * c, 0.50 + 0.34 * s),
                        (0.50 + 0.50 * c, 0.50 + 0.50 * s),
                    ],
                    BOLD,
                );
            }
        }
        Icon::Search => {
            pen.ring((0.42, 0.42), 0.28, LINE);
            pen.path(&[(0.62, 0.62), (0.92, 0.92)], BOLD);
        }
        Icon::Filter => pen.outline(
            &[(0.08, 0.14), (0.92, 0.14), (0.60, 0.52), (0.60, 0.92), (0.40, 0.78), (0.40, 0.52)],
            LINE,
        ),

        // -- rig parts ---------------------------------------------------
        Icon::Bone => {
            pen.path(&[(0.26, 0.74), (0.74, 0.26)], BOLD);
            pen.ring((0.18, 0.72), 0.11, LINE);
            pen.ring((0.30, 0.84), 0.11, LINE);
            pen.ring((0.70, 0.16), 0.11, LINE);
            pen.ring((0.82, 0.28), 0.11, LINE);
        }
        Icon::Slot => {
            // An attachment frame with the image inside it, like Spine's slot rows.
            pen.box_outline((0.06, 0.16), (0.94, 0.86), LINE);
            pen.outline(&[(0.18, 0.74), (0.40, 0.42), (0.58, 0.74)], HAIR);
            pen.outline(&[(0.48, 0.74), (0.68, 0.48), (0.86, 0.74)], HAIR);
            pen.disc((0.74, 0.34), 0.08);
        }
        Icon::Mesh => {
            let a = (0.50, 0.06);
            let b = (0.94, 0.90);
            let c = (0.06, 0.90);
            pen.outline(&[a, b, c], LINE);
            pen.path(&[a, (0.50, 0.90)], HAIR);
            pen.path(&[b, (0.28, 0.48)], HAIR);
            pen.path(&[c, (0.72, 0.48)], HAIR);
            for p in [a, b, c] {
                pen.disc(p, 0.05);
            }
        }
        Icon::Weights => {
            // A weight brush dabbing a vertex: painting the skin weights.
            pen.path(&[(0.76, 0.20), (0.36, 0.66)], BOLD);
            pen.outline(&[(0.76, 0.20), (0.86, 0.06), (0.96, 0.14), (0.86, 0.30)], HAIR);
            pen.path(&[(0.10, 0.90), (0.60, 0.90)], LINE);
            pen.disc((0.30, 0.56), 0.10);
            pen.disc((0.20, 0.76), 0.06);
        }
        Icon::Constraint => {
            // Two bones chained by a joint: the classic IK setup.
            pen.box_outline((0.04, 0.64), (0.44, 0.90), LINE);
            pen.box_outline((0.56, 0.10), (0.96, 0.36), LINE);
            pen.path(&[(0.44, 0.64), (0.56, 0.36)], BOLD);
            pen.ring((0.50, 0.50), 0.09, LINE);
        }
        Icon::Physics => {
            // A weight hanging from a spring: the physics constraint.
            pen.path(&[(0.32, 0.04), (0.68, 0.04)], BOLD);
            pen.path(&[(0.50, 0.04), (0.50, 0.12)], LINE);
            pen.path(
                &[(0.50, 0.12), (0.82, 0.20), (0.18, 0.34), (0.82, 0.48), (0.50, 0.56)],
                LINE,
            );
            pen.path(&[(0.50, 0.56), (0.50, 0.62)], LINE);
            pen.box_outline((0.28, 0.62), (0.72, 0.96), LINE);
        }
        Icon::Skin => {
            for i in 0..3 {
                let cy = 0.26 + i as f32 * 0.24;
                pen.outline(
                    &[(0.50, cy - 0.16), (0.92, cy), (0.50, cy + 0.16), (0.08, cy)],
                    LINE,
                );
            }
        }
        Icon::Animation => {
            pen.box_outline((0.08, 0.20), (0.92, 0.80), LINE);
            for i in 0..5 {
                let x = 0.16 + i as f32 * 0.16;
                pen.box_fill((x, 0.22), (x + 0.09, 0.32));
                pen.box_fill((x, 0.68), (x + 0.09, 0.78));
            }
        }
        Icon::Event => {
            pen.fill(&[(0.60, 0.04), (0.24, 0.58), (0.52, 0.58)]);
            pen.fill(&[(0.40, 0.42), (0.76, 0.42), (0.34, 0.96)]);
        }
        Icon::Path => {
            let nodes = [(0.10, 0.80), (0.42, 0.34), (0.62, 0.62), (0.90, 0.22)];
            pen.path(&nodes, LINE);
            for p in nodes {
                pen.box_outline((p.0 - 0.07, p.1 - 0.07), (p.0 + 0.07, p.1 + 0.07), LINE);
            }
        }
        Icon::BoundingBox => {
            let a = (0.16, 0.18);
            let b = (0.84, 0.18);
            let c = (0.84, 0.82);
            let d = (0.16, 0.82);
            pen.dashed(a, b, LINE);
            pen.dashed(b, c, LINE);
            pen.dashed(c, d, LINE);
            pen.dashed(d, a, LINE);
            for p in [a, b, c, d] {
                pen.box_fill((p.0 - 0.06, p.1 - 0.06), (p.0 + 0.06, p.1 + 0.06));
            }
        }
        Icon::Clipping => {
            pen.ring((0.26, 0.78), 0.12, LINE);
            pen.ring((0.26, 0.22), 0.12, LINE);
            pen.path(&[(0.36, 0.28), (0.90, 0.86)], LINE);
            pen.path(&[(0.36, 0.72), (0.90, 0.14)], LINE);
        }

        // -- tree row affordances ---------------------------------------
        Icon::Eye => {
            let top = pen.quad((0.08, 0.50), (0.50, 0.10), (0.92, 0.50), 18);
            let bottom = pen.quad((0.08, 0.50), (0.50, 0.90), (0.92, 0.50), 18);
            pen.path(&top, LINE);
            pen.path(&bottom, LINE);
            pen.disc((0.50, 0.50), 0.14);
        }
        Icon::EyeOff => {
            let top = pen.quad((0.08, 0.50), (0.50, 0.10), (0.92, 0.50), 18);
            let bottom = pen.quad((0.08, 0.50), (0.50, 0.90), (0.92, 0.50), 18);
            pen.path(&top, LINE);
            pen.path(&bottom, LINE);
            pen.disc((0.50, 0.50), 0.14);
            pen.path(&[(0.12, 0.12), (0.88, 0.88)], LINE);
        }
        Icon::Lock => {
            pen.box_outline((0.18, 0.44), (0.82, 0.92), LINE);
            pen.arc((0.50, 0.44), 0.20, 180.0, 360.0, LINE);
            pen.disc((0.50, 0.60), 0.05);
            pen.path(&[(0.50, 0.64), (0.50, 0.78)], LINE);
        }
        Icon::Unlock => {
            pen.box_outline((0.18, 0.44), (0.82, 0.92), LINE);
            pen.arc((0.58, 0.42), 0.18, 180.0, 320.0, LINE);
            pen.disc((0.50, 0.60), 0.05);
            pen.path(&[(0.50, 0.64), (0.50, 0.78)], LINE);
        }
        Icon::Plus => {
            pen.path(&[(0.50, 0.12), (0.50, 0.88)], BOLD);
            pen.path(&[(0.12, 0.50), (0.88, 0.50)], BOLD);
        }
        Icon::Minus => pen.path(&[(0.12, 0.50), (0.88, 0.50)], BOLD),
        Icon::ChevronDown => pen.path(&[(0.16, 0.34), (0.50, 0.66), (0.84, 0.34)], LINE),
        Icon::ChevronRight => pen.path(&[(0.34, 0.16), (0.66, 0.50), (0.34, 0.84)], LINE),
        Icon::Trash => {
            pen.path(&[(0.08, 0.24), (0.92, 0.24)], LINE);
            pen.path(&[(0.36, 0.24), (0.36, 0.10), (0.64, 0.10), (0.64, 0.24)], LINE);
            pen.path(&[(0.22, 0.24), (0.28, 0.92), (0.72, 0.92), (0.78, 0.24)], LINE);
            pen.path(&[(0.42, 0.36), (0.42, 0.80)], HAIR);
            pen.path(&[(0.58, 0.36), (0.58, 0.80)], HAIR);
        }
        Icon::Duplicate => {
            pen.box_outline((0.08, 0.08), (0.62, 0.62), LINE);
            pen.box_outline((0.38, 0.38), (0.92, 0.92), LINE);
        }
        Icon::Rename => {
            pen.solid(&[(0.30, 0.62), (0.62, 0.18), (0.80, 0.32), (0.48, 0.76)], HAIR);
            pen.fill(&[(0.30, 0.62), (0.48, 0.76), (0.24, 0.86)]);
            pen.path(&[(0.10, 0.94), (0.90, 0.94)], LINE);
        }

        // -- viewport chrome --------------------------------------------
        Icon::Grid => {
            pen.box_outline((0.08, 0.08), (0.92, 0.92), LINE);
            pen.path(&[(0.36, 0.08), (0.36, 0.92)], LINE);
            pen.path(&[(0.64, 0.08), (0.64, 0.92)], LINE);
            pen.path(&[(0.08, 0.36), (0.92, 0.36)], LINE);
            pen.path(&[(0.08, 0.64), (0.92, 0.64)], LINE);
        }
        Icon::Ghost => {
            // Onion skin: the current frame over two faded ones behind it.
            pen.box_outline((0.02, 0.02), (0.60, 0.60), HAIR);
            pen.box_outline((0.19, 0.19), (0.77, 0.77), HAIR);
            pen.box_outline((0.36, 0.36), (0.94, 0.94), LINE);
            pen.path(&[(0.44, 0.60), (0.44, 0.44), (0.60, 0.44)], HAIR);
        }
        Icon::Ruler => {
            // A diagonal measuring rule with ticks, the usual scale tool.
            pen.outline(&[(0.12, 0.72), (0.28, 0.88), (0.88, 0.28), (0.72, 0.12)], LINE);
            for i in 0..4 {
                let t = 0.18 + i as f32 * 0.17;
                let len = if i % 2 == 0 { 0.18 } else { 0.11 };
                pen.path(
                    &[(0.12 + t, 0.72 - t), (0.12 + t + len * 0.5, 0.72 - t + len * 0.5)],
                    HAIR,
                );
            }
        }
        Icon::Camera => {
            pen.box_outline((0.06, 0.30), (0.94, 0.86), LINE);
            pen.path(&[(0.32, 0.30), (0.38, 0.16), (0.62, 0.16), (0.68, 0.30)], LINE);
            pen.ring((0.50, 0.58), 0.16, LINE);
            pen.disc((0.82, 0.40), 0.04);
        }
        Icon::ZoomIn => {
            pen.ring((0.42, 0.42), 0.28, LINE);
            pen.path(&[(0.62, 0.62), (0.92, 0.92)], BOLD);
            pen.path(&[(0.42, 0.28), (0.42, 0.56)], LINE);
            pen.path(&[(0.28, 0.42), (0.56, 0.42)], LINE);
        }
        Icon::ZoomOut => {
            pen.ring((0.42, 0.42), 0.28, LINE);
            pen.path(&[(0.62, 0.62), (0.92, 0.92)], BOLD);
            pen.path(&[(0.28, 0.42), (0.56, 0.42)], LINE);
        }
        Icon::ZoomFit => {
            pen.path(&[(0.12, 0.40), (0.12, 0.12), (0.40, 0.12)], LINE);
            pen.path(&[(0.60, 0.12), (0.88, 0.12), (0.88, 0.40)], LINE);
            pen.path(&[(0.88, 0.60), (0.88, 0.88), (0.60, 0.88)], LINE);
            pen.path(&[(0.40, 0.88), (0.12, 0.88), (0.12, 0.60)], LINE);
            pen.path(&[(0.50, 0.32), (0.50, 0.68)], HAIR);
            pen.path(&[(0.32, 0.50), (0.68, 0.50)], HAIR);
        }
        Icon::Check => pen.path(&[(0.12, 0.52), (0.38, 0.80), (0.88, 0.20)], BOLD),
        Icon::Cross => {
            pen.path(&[(0.14, 0.14), (0.86, 0.86)], BOLD);
            pen.path(&[(0.86, 0.14), (0.14, 0.86)], BOLD);
        }
        Icon::Dot => pen.disc((0.50, 0.50), 0.22),
        Icon::Playhead => {
            // The dopesheet marker: a vertical rule under a downward flag.
            pen.path(&[(0.50, 0.24), (0.50, 0.96)], BOLD);
            pen.solid(&[(0.22, 0.04), (0.78, 0.04), (0.50, 0.30)], HAIR);
        }
        Icon::Curve => {
            // An ease in/out curve, the shape of a bezier key.
            let curve = pen.cubic((0.10, 0.88), (0.56, 0.88), (0.44, 0.14), (0.90, 0.14), 30);
            pen.path(&[(0.06, 0.94), (0.94, 0.94)], HAIR);
            pen.path(&curve, LINE);
            pen.disc((0.10, 0.88), 0.08);
            pen.disc((0.90, 0.14), 0.08);
        }
        Icon::Stepped => pen.path(
            &[
                (0.08, 0.86),
                (0.08, 0.62),
                (0.36, 0.62),
                (0.36, 0.40),
                (0.64, 0.40),
                (0.64, 0.18),
                (0.94, 0.18),
            ],
            LINE,
        ),
        Icon::Linear => {
            pen.path(&[(0.10, 0.86), (0.90, 0.18)], LINE);
            pen.disc((0.10, 0.86), 0.07);
            pen.disc((0.90, 0.18), 0.07);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_input(events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(360.0, 200.0),
            )),
            events,
            ..Default::default()
        }
    }

    fn press(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// Paint one icon into `rect` on a fresh context and report how many
    /// shapes it produced and the union of their bounds.
    fn paint_into(icon: Icon, rect: egui::Rect) -> (usize, egui::Rect) {
        let ctx = egui::Context::default();
        let out = ctx.run(raw_input(Vec::new()), |ctx| {
            let painter = ctx
                .layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("icon-paint")));
            paint(&painter, rect, icon, Color32::WHITE);
        });
        let mut count = 0;
        let mut bounds = egui::Rect::NOTHING;
        for clipped in &out.shapes {
            let rect = clipped.shape.visual_bounding_rect();
            if rect.is_positive() {
                count += 1;
                bounds = bounds.union(rect);
            }
        }
        (count, bounds)
    }

    fn icon_rect(size: f32) -> egui::Rect {
        egui::Rect::from_min_size(Pos2::new(8.0, 8.0), Vec2::splat(size))
    }

    /// Every variant paints real geometry, stays inside its rect, and `ALL`
    /// lists each one exactly once.
    #[test]
    fn every_icon_paints_inside_its_rect() {
        assert_eq!(ALL.len(), 61, "ALL must cover every variant");
        let mut seen = std::collections::HashSet::new();
        for icon in ALL {
            assert!(seen.insert(format!("{icon:?}")), "{icon:?} listed twice in ALL");
            for size in [14.0_f32, 18.0] {
                let rect = icon_rect(size);
                let (count, bounds) = paint_into(icon, rect);
                assert!(count > 0, "{icon:?} painted no shapes at {size} px");
                assert!(bounds.is_positive(), "{icon:?} painted empty bounds at {size} px");
                assert!(
                    rect.expand(0.75).contains_rect(bounds),
                    "{icon:?} at {size} px left its rect: {bounds:?}"
                );
            }
        }
    }

    /// A non-square rect keeps the icon square and inside it, and a degenerate
    /// rect draws nothing instead of panicking.
    #[test]
    fn paint_is_safe_in_odd_rects() {
        let wide = egui::Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(60.0, 20.0));
        let (count, bounds) = paint_into(Icon::Bone, wide);
        assert!(count > 0, "a wide rect still draws");
        assert!(wide.expand(0.75).contains_rect(bounds), "wide rect kept: {bounds:?}");
        assert!(
            (bounds.width() - bounds.height()).abs() < 8.0,
            "the icon stayed square instead of stretching: {bounds:?}"
        );

        for degenerate in [
            egui::Rect::NOTHING,
            egui::Rect::from_min_size(Pos2::new(5.0, 5.0), Vec2::ZERO),
            egui::Rect::from_min_size(Pos2::new(5.0, 5.0), Vec2::splat(1.0)),
        ] {
            let _ = paint_into(Icon::Gear, degenerate);
        }
    }

    /// The same icon at two sizes is drawn at two sizes.
    #[test]
    fn icon_size_changes_the_drawing() {
        let (small_count, small) = paint_into(Icon::Gear, icon_rect(14.0));
        let (large_count, large) = paint_into(Icon::Gear, icon_rect(18.0));
        assert!(small_count > 0 && large_count > 0);
        assert!(
            (small.width() - large.width()).abs() > 1.0,
            "14 px bounds {small:?} and 18 px bounds {large:?} are the same drawing"
        );
        assert!(small.width() < large.width(), "the larger icon must draw larger");
        assert!((small.height() - large.height()).abs() > 1.0);
    }

    /// `icon_button` paints, hovers, holds the press and reports the click.
    #[test]
    fn icon_button_reports_clicks() {
        let ctx = egui::Context::default();
        let run = |events: Vec<egui::Event>| -> (egui::Rect, bool, bool, bool) {
            let mut state = (egui::Rect::NOTHING, false, false, false);
            let _ = ctx.run(raw_input(events), |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| {
                        let response = icon_button(ui, Icon::Play, "play", false);
                        state = (
                            response.rect,
                            response.hovered(),
                            response.clicked(),
                            response.is_pointer_button_down_on(),
                        );
                    });
            });
            state
        };

        let (rect, ..) = run(Vec::new());
        assert!(rect.is_positive(), "the button must occupy a rect");
        assert!(rect.width() >= 22.0 && rect.height() >= 22.0, "Spine's toolbar size: {rect:?}");

        let center = rect.center();
        let (_, hovered, _, _) = run(vec![egui::Event::PointerMoved(center)]);
        assert!(hovered, "the button reports hover under the pointer");

        // A click spans frames: move, press, settle, release — egui resolves the
        // click against the whole interaction, so drive it like a real pointer.
        let mut clicked = false;
        let mut held = false;
        for events in [
            vec![egui::Event::PointerMoved(center)],
            vec![press(center, true)],
            vec![egui::Event::PointerMoved(center), press(center, true)],
            vec![press(center, false)],
            vec![egui::Event::PointerMoved(center), press(center, false)],
        ] {
            let (_, _, c, down) = run(events);
            clicked |= c;
            held |= down;
        }
        assert!(clicked, "a press and release inside the button reports a click");
        assert!(held, "the press is held on the button while the pointer is down");
    }

    /// The remaining button flavours allocate sane rects and take an active
    /// state without panicking.
    #[test]
    fn text_button_and_toggle_geometry() {
        let ctx = egui::Context::default();
        let mut rects = Vec::new();
        let _ = ctx.run(raw_input(Vec::new()), |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::none())
                .show(ctx, |ui| {
                    let plain = icon_button(ui, Icon::Save, "save", false);
                    let active = icon_button(ui, Icon::Save, "save", true);
                    let text = icon_text_button(ui, Icon::Open, "Open", "open project", false);
                    let on = toggle(ui, Icon::Eye, true, "visible", 14.0);
                    let off = toggle(ui, Icon::EyeOff, false, "hidden", 14.0);
                    rects = vec![plain.rect, active.rect, text.rect, on.rect, off.rect];
                });
        });
        assert_eq!(rects.len(), 5);
        assert!(rects.iter().all(|r| r.is_positive()), "every control has a rect");
        assert!(rects[0].width() >= 22.0 && rects[0].height() >= 22.0);
        assert_eq!(rects[0].size(), rects[1].size(), "active state does not resize the button");
        assert!(rects[2].width() > rects[0].width(), "the text button is wider than the icon button");
        assert!((rects[3].width() - 14.0).abs() < 0.01 && (rects[4].width() - 14.0).abs() < 0.01);
    }
}
