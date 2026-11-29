//! Spine's dark interface: palette, spacing, fonts and icon glyphs.
//!
//! The colours are read off the Spine editor's own look — a very dark warm grey
//! chrome, a blue accent for the selection and the active tool, and the orange
//! bone/wire colour in the viewport.
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals};

/// Chrome background (menus, toolbars, panel headers).
pub const CHROME: Color32 = Color32::from_rgb(45, 45, 45);
/// Deeper background behind lists and fields.
pub const CHROME_DARK: Color32 = Color32::from_rgb(34, 34, 34);
/// Panel body.
pub const PANEL: Color32 = Color32::from_rgb(52, 52, 52);
/// Row background of a panel list.
pub const ROW: Color32 = Color32::from_rgb(58, 58, 58);
/// Slightly raised control face.
pub const CONTROL: Color32 = Color32::from_rgb(68, 68, 68);
pub const CONTROL_HOVER: Color32 = Color32::from_rgb(82, 82, 82);
pub const CONTROL_ACTIVE: Color32 = Color32::from_rgb(96, 96, 96);
/// Borders and separators.
pub const LINE: Color32 = Color32::from_rgb(28, 28, 28);
pub const LINE_SOFT: Color32 = Color32::from_rgb(74, 74, 74);
/// Text.
pub const TEXT: Color32 = Color32::from_rgb(206, 206, 206);
pub const TEXT_DIM: Color32 = Color32::from_rgb(148, 148, 148);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(116, 116, 116);
/// Selection and the active tool.
pub const ACCENT: Color32 = Color32::from_rgb(86, 150, 214);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(56, 92, 132);
/// Key diamonds and the playhead.
pub const KEY: Color32 = Color32::from_rgb(126, 190, 255);
pub const PLAYHEAD: Color32 = Color32::from_rgb(226, 92, 84);
/// Bone yellow in the viewport, and the selected bone blue.
pub const BONE: Color32 = Color32::from_rgb(222, 186, 118);
pub const BONE_SELECTED: Color32 = Color32::from_rgb(120, 200, 255);
/// Mesh wireframe.
pub const MESH: Color32 = Color32::from_rgb(110, 172, 226);
/// Viewport background, the checkerboard of Spine's editor view.
pub const VIEW_BG: Color32 = Color32::from_rgb(38, 38, 38);
pub const CHECKER_A: Color32 = Color32::from_rgb(43, 43, 43);
pub const CHECKER_B: Color32 = Color32::from_rgb(50, 50, 50);
pub const GRID: Color32 = Color32::from_rgb(63, 63, 63);
pub const GRID_AXIS: Color32 = Color32::from_rgb(96, 96, 96);

/// Height of a tree/list row, matching Spine's `rowHeight: 23`.
pub const ROW_HEIGHT: f32 = 20.0;

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    let mut style = (*ctx.style()).clone();
    style.visuals = visuals();
    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    style.spacing.button_padding = egui::vec2(7.0, 3.0);
    style.spacing.menu_margin = egui::Margin::symmetric(4.0, 4.0);
    style.spacing.indent = 14.0;
    style.spacing.interact_size.y = 20.0;
    style.spacing.scroll.bar_width = 10.0;
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(11.0)),
        (TextStyle::Body, FontId::proportional(13.0)),
        (TextStyle::Button, FontId::proportional(13.0)),
        (TextStyle::Heading, FontId::proportional(14.0)),
        (TextStyle::Monospace, FontId::monospace(12.0)),
    ]
    .into();
    ctx.set_style(style);
}

/// A tighter dark theme than egui's default so the chrome reads like Spine's.
fn visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.override_text_color = Some(TEXT);
    v.panel_fill = PANEL;
    v.window_fill = CHROME;
    v.extreme_bg_color = CHROME_DARK;
    v.faint_bg_color = ROW;
    v.window_stroke = Stroke::new(1.0_f32, LINE);
    v.window_rounding = 0.0.into();
    v.menu_rounding = 0.0.into();
    v.selection.bg_fill = ACCENT_SOFT;
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.hyperlink_color = ACCENT;
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.weak_bg_fill = PANEL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_DIM);
    v.widgets.inactive.bg_fill = CONTROL;
    v.widgets.inactive.weak_bg_fill = CONTROL;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.hovered.bg_fill = CONTROL_HOVER;
    v.widgets.hovered.weak_bg_fill = CONTROL_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, LINE_SOFT);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.active.bg_fill = CONTROL_ACTIVE;
    v.widgets.active.weak_bg_fill = CONTROL_ACTIVE;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.open.bg_fill = CONTROL_HOVER;
    v.widgets.open.weak_bg_fill = CONTROL_HOVER;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, LINE_SOFT);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v
}

/// Embed a UI face if one is present beside the executable or in `assets/`, and
/// keep egui's own fonts as the fallback so a checkout without assets still runs.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut added = false;
    for (name, file) in [("spine-ui", "ui.ttf"), ("spine-mono", "ui-mono.ttf")] {
        let candidates = [
            std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("assets").join(file))),
            Some(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets").join(file)),
        ];
        for path in candidates.into_iter().flatten() {
            let Ok(bytes) = std::fs::read(&path) else { continue };
            fonts.font_data.insert(name.to_string(), FontData::from_owned(bytes));
            let family = if name.ends_with("mono") { FontFamily::Monospace } else { FontFamily::Proportional };
            fonts.families.entry(family).or_default().insert(0, name.to_string());
            added = true;
            break;
        }
    }
    if added {
        ctx.set_fonts(fonts);
    }
}
