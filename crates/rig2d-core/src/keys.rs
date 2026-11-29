//! Timeline writing — the editor half of the model: keying a live pose, moving
//! and deleting keys, and flattening an animation into channels for the views.
use crate::curve::{
    set_curve, AngleKey, ColorKey, ConstraintKey, Curve, DeformKey, DrawOrderKey, EventKey, Keyframe, NameKey, SlotOffset, TwoColorKey, XYKey,
};
use crate::model::{Animation, Project};
use crate::runtime::ConstraintKind;

pub fn quantize(time: f64, fps: f64) -> f64 {
    (time * fps).round() / fps
}

pub fn anim_fps(project: &Project) -> f64 {
    project.skeleton.fps.unwrap_or(30.0)
}

/// The key at `time`, created if this is a new time. Times snap to the frame grid.
fn slot<'a, K: Keyframe>(keys: &'a mut Vec<K>, time: f64, fps: f64) -> &'a mut K {
    let t = quantize(time.max(0.0), fps);
    if let Some(i) = keys.iter().position(|k| (k.time() - t).abs() < 1e-6) {
        return &mut keys[i];
    }
    keys.push(K::at(t));
    sort_keys(keys);
    let i = keys.iter().position(|k| (k.time() - t).abs() < 1e-6).unwrap_or(keys.len() - 1);
    &mut keys[i]
}

fn sort_keys<K: Keyframe>(keys: &mut [K]) {
    keys.sort_by(|a, b| a.time().partial_cmp(&b.time()).unwrap_or(std::cmp::Ordering::Equal));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BoneChannel {
    Rotate,
    Translate,
    Scale,
    Shear,
}

impl BoneChannel {
    pub const ALL: [BoneChannel; 4] = [BoneChannel::Rotate, BoneChannel::Translate, BoneChannel::Scale, BoneChannel::Shear];
    pub fn name(&self) -> &'static str {
        match self {
            BoneChannel::Rotate => "rotate",
            BoneChannel::Translate => "translate",
            BoneChannel::Scale => "scale",
            BoneChannel::Shear => "shear",
        }
    }
    /// Properties this channel writes, matching the file format's key fields.
    pub fn props(&self) -> &'static [&'static str] {
        match self {
            BoneChannel::Rotate => &["angle"],
            _ => &["x", "y"],
        }
    }
}

pub fn key_bone_rotate(project: &mut Project, anim: &str, bone: &str, time: f64, angle: f64, curve: Option<&Curve>) {
    let fps = anim_fps(project);
    let Some(a) = project.animations.get_mut(anim) else { return };
    let tl = a.bones.entry(bone.to_string()).or_default();
    let k = slot(tl.rotate.get_or_insert_with(Vec::new), time, fps);
    k.angle = angle;
    set_curve(k, curve);
}

pub fn key_bone_xy(project: &mut Project, anim: &str, bone: &str, channel: BoneChannel, time: f64, x: f64, y: f64, curve: Option<&Curve>) {
    let fps = anim_fps(project);
    let Some(a) = project.animations.get_mut(anim) else { return };
    let tl = a.bones.entry(bone.to_string()).or_default();
    let keys = match channel {
        BoneChannel::Translate => tl.translate.get_or_insert_with(Vec::new),
        BoneChannel::Scale => tl.scale.get_or_insert_with(Vec::new),
        BoneChannel::Shear => tl.shear.get_or_insert_with(Vec::new),
        BoneChannel::Rotate => return,
    };
    let k = slot(keys, time, fps);
    k.x = x;
    k.y = y;
    set_curve(k, curve);
}

/// 4.1+ keeps attachment timelines under `attachments.<slot>`.
pub fn key_slot_attachment(project: &mut Project, anim: &str, slot_name: &str, time: f64, name: Option<&str>) {
    let fps = anim_fps(project);
    let Some(a) = project.animations.get_mut(anim) else { return };
    let keys = a.attachments.entry(slot_name.to_string()).or_default();
    let k = slot(keys, time, fps);
    k.name = name.map(|n| n.to_string());
    set_curve(k, Some(&Curve::Stepped));
}

pub fn key_slot_color(project: &mut Project, anim: &str, slot_name: &str, time: f64, color: &str, dark: Option<&str>, curve: Option<&Curve>) {
    let fps = anim_fps(project);
    let Some(a) = project.animations.get_mut(anim) else { return };
    let tl = a.slots.entry(slot_name.to_string()).or_default();
    match dark {
        // Two-colour slots keep both shades on one `light` timeline, as the format does.
        Some(dark) => {
            let k = slot(tl.light.get_or_insert_with(Vec::new), time, fps);
            k.light = Some(color.to_string());
            k.dark = Some(dark.to_string());
            set_curve(k, curve);
        }
        None => {
            let k = slot(tl.color.get_or_insert_with(Vec::new), time, fps);
            k.color = Some(color.to_string());
            set_curve(k, curve);
        }
    }
}

pub fn key_draw_order(project: &mut Project, anim: &str, time: f64, offsets: Vec<SlotOffset>) {
    let fps = anim_fps(project);
    let Some(a) = project.animations.get_mut(anim) else { return };
    let k = slot(a.draw_order.get_or_insert_with(Vec::new), time, fps);
    k.offsets = offsets;
}

pub fn key_deform(project: &mut Project, anim: &str, slot_name: &str, att_name: &str, time: f64, offset: Vec<f64>, curve: Option<&Curve>) {
    let fps = anim_fps(project);
    let Some(a) = project.animations.get_mut(anim) else { return };
    let group = a.deform.entry(slot_name.to_string()).or_default();
    let k = slot(group.entry(att_name.to_string()).or_default(), time, fps);
    k.offset = Some(offset);
    set_curve(k, curve);
}

/// Write the properties a constraint key defines. Absent (`None`) fields leave
/// whatever the key already had, mirroring how the editor merges keyed props.
pub fn key_constraint(project: &mut Project, anim: &str, kind: ConstraintKind, name: &str, time: f64, props: &ConstraintKey, curve: Option<&Curve>) {
    let fps = anim_fps(project);
    let Some(a) = project.animations.get_mut(anim) else { return };
    let map = match kind {
        ConstraintKind::Ik => &mut a.ik,
        ConstraintKind::Transform => &mut a.transform,
        ConstraintKind::Path => &mut a.path,
    };
    let tl = map.entry(name.to_string()).or_default();
    let k = slot(tl.timeline.get_or_insert_with(Vec::new), time, fps);
    macro_rules! copy {
        ($($field:ident),* $(,)?) => {
            $(if props.$field.is_some() { k.$field = props.$field; })*
        };
    }
    copy!(mix, softness, bend_positive, compress, stretch, rotate_mix, translate_mix, scale_mix, shear_mix, position, spacing, inertia, strength, damping, gravity, wind, mass);
    set_curve(k, curve);
}

/// Physics timelines live under their own map, so they get their own writer.
pub fn key_physics(project: &mut Project, anim: &str, name: &str, time: f64, props: &ConstraintKey, curve: Option<&Curve>) {
    let fps = anim_fps(project);
    let Some(a) = project.animations.get_mut(anim) else { return };
    let tl = a.physics.entry(name.to_string()).or_default();
    let k = slot(tl.timeline.get_or_insert_with(Vec::new), time, fps);
    macro_rules! copy {
        ($($field:ident),* $(,)?) => {
            $(if props.$field.is_some() { k.$field = props.$field; })*
        };
    }
    copy!(mix, inertia, strength, damping, gravity, wind, mass);
    set_curve(k, curve);
}

pub fn key_event(project: &mut Project, anim: &str, time: f64, event: &EventKey) {    let fps = anim_fps(project);
    let Some(a) = project.animations.get_mut(anim) else { return };
    let k = slot(a.events.get_or_insert_with(Vec::new), time, fps);
    k.name = event.name.clone();
    k.int = event.int;
    k.float = event.float;
    k.string = event.string.clone();
    k.volume = event.volume;
    k.balance = event.balance;
    set_curve(k, Some(&Curve::Stepped));
}

pub fn delete_key<K: Keyframe>(keys: &mut Vec<K>, time: f64, fps: f64) -> bool {
    let t = quantize(time, fps);
    match keys.iter().position(|k| (k.time() - t).abs() < 1e-6) {
        Some(i) => {
            keys.remove(i);
            true
        }
        None => false,
    }
}

/// Retime a key, replacing whatever sat on the destination time.
pub fn move_key<K: Keyframe + Clone>(keys: &mut Vec<K>, from: f64, to: f64, fps: f64) -> bool {
    let t_from = quantize(from, fps);
    let Some(i) = keys.iter().position(|k| (k.time() - t_from).abs() < 1e-6) else { return false };
    let mut moved = keys.remove(i);
    let carried_curve = moved.curve().cloned();
    moved.set_time(quantize(to.max(0.0), fps));
    match keys.iter_mut().find(|k| (k.time() - moved.time()).abs() < 1e-6) {
        Some(existing) => {
            // The destination keeps its own curve when the moved key has none.
            let mut curve = existing.curve().cloned();
            if carried_curve.is_some() {
                curve = carried_curve;
            }
            *existing = moved;
            set_curve(existing, curve.as_ref());
        }
        None => {
            keys.push(moved);
            sort_keys(keys);
        }
    }
    true
}

// --- flat views for the dopesheet / graph -----------------------------------

/// Borrowed view of one timeline's keys, whatever type they are.
#[derive(Clone, Copy)]
pub enum ChannelKeys<'a> {
    Angle(&'a [AngleKey]),
    XY(&'a [XYKey]),
    Name(&'a [NameKey]),
    Color(&'a [ColorKey]),
    TwoColor(&'a [TwoColorKey]),
    Deform(&'a [DeformKey]),
    Constraint(&'a [ConstraintKey]),
    DrawOrder(&'a [DrawOrderKey]),
    Event(&'a [EventKey]),
}

impl ChannelKeys<'_> {
    pub fn len(&self) -> usize {
        match self {
            ChannelKeys::Angle(k) => k.len(),
            ChannelKeys::XY(k) => k.len(),
            ChannelKeys::Name(k) => k.len(),
            ChannelKeys::Color(k) => k.len(),
            ChannelKeys::TwoColor(k) => k.len(),
            ChannelKeys::Deform(k) => k.len(),
            ChannelKeys::Constraint(k) => k.len(),
            ChannelKeys::DrawOrder(k) => k.len(),
            ChannelKeys::Event(k) => k.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn time_at(&self, i: usize) -> f64 {
        match self {
            ChannelKeys::Angle(k) => k[i].time,
            ChannelKeys::XY(k) => k[i].time,
            ChannelKeys::Name(k) => k[i].time,
            ChannelKeys::Color(k) => k[i].time,
            ChannelKeys::TwoColor(k) => k[i].time,
            ChannelKeys::Deform(k) => k[i].time,
            ChannelKeys::Constraint(k) => k[i].time,
            ChannelKeys::DrawOrder(k) => k[i].time,
            ChannelKeys::Event(k) => k[i].time,
        }
    }
    pub fn curve_at(&self, i: usize) -> Option<&Curve> {
        match self {
            ChannelKeys::Angle(k) => k[i].curve.as_ref(),
            ChannelKeys::XY(k) => k[i].curve.as_ref(),
            ChannelKeys::Name(k) => k[i].curve.as_ref(),
            ChannelKeys::Color(k) => k[i].curve.as_ref(),
            ChannelKeys::TwoColor(k) => k[i].curve.as_ref(),
            ChannelKeys::Deform(k) => k[i].curve.as_ref(),
            ChannelKeys::Constraint(k) => k[i].curve.as_ref(),
            ChannelKeys::DrawOrder(_) => None,
            ChannelKeys::Event(k) => k[i].curve.as_ref(),
        }
    }
    /// Numeric value of `prop` on key `i`, for the graph view.
    pub fn value_at(&self, i: usize, prop: &str) -> Option<f64> {
        let channel = |hex: Option<&str>, which: usize| crate::color::parse_color(hex)[which];
        match self {
            ChannelKeys::Angle(k) => (prop == "angle").then_some(k[i].angle),
            ChannelKeys::XY(k) => match prop {
                "x" => Some(k[i].x),
                "y" => Some(k[i].y),
                _ => None,
            },
            ChannelKeys::Constraint(k) => k[i].f64_prop(prop),
            ChannelKeys::Color(k) => match prop {
                "color" => Some(crate::color::parse_color(k[i].color.as_deref())[0]),
                "r" => Some(channel(k[i].color.as_deref(), 0)),
                "g" => Some(channel(k[i].color.as_deref(), 1)),
                "b" => Some(channel(k[i].color.as_deref(), 2)),
                "a" => Some(channel(k[i].color.as_deref(), 3)),
                _ => None,
            },
            ChannelKeys::TwoColor(k) => match prop {
                "light" => Some(crate::color::parse_color(k[i].light.as_deref())[0]),
                "dark" => Some(crate::color::parse_color(k[i].dark.as_deref())[0]),
                _ => None,
            },
            _ => None,
        }
    }
}

impl ConstraintKey {
    /// Named numeric access used by the graph view and the generic key menu.
    pub fn f64_prop(&self, prop: &str) -> Option<f64> {
        match prop {
            "mix" => self.mix,
            "softness" => self.softness,
            "compress" => self.compress,
            "stretch" => self.stretch,
            "mixRotate" => self.rotate_mix,
            "mixX" => self.translate_mix,
            "mixScaleX" => self.scale_mix,
            "mixShearY" => self.shear_mix,
            "position" => self.position,
            "spacing" => self.spacing,
            "inertia" => self.inertia,
            "strength" => self.strength,
            "damping" => self.damping,
            "gravity" => self.gravity,
            "wind" => self.wind,
            "mass" => self.mass,
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct Channel<'a> {
    pub label: String,
    /// How the channel is reached for mutation: "bones" | "slots" | "ik" | … | "drawOrder".
    pub kind: &'static str,
    /// Which timeline within the owner: "rotate" | "color" | "timeline" | "deform" | …
    pub channel: &'static str,
    pub owner: String,
    /// Deform timelines are per attachment.
    pub sub: Option<String>,
    pub props: Vec<&'static str>,
    pub keys: ChannelKeys<'a>,
}

impl Channel<'_> {
    pub fn last_time(&self) -> f64 {
        if self.keys.is_empty() {
            0.0
        } else {
            self.keys.time_at(self.keys.len() - 1)
        }
    }
}

/// Mutable handle on one channel's keys, for the dopesheet and graph views.
pub enum KeysMut<'a> {
    Angle(&'a mut Vec<AngleKey>),
    XY(&'a mut Vec<XYKey>),
    Name(&'a mut Vec<NameKey>),
    Color(&'a mut Vec<ColorKey>),
    TwoColor(&'a mut Vec<TwoColorKey>),
    Deform(&'a mut Vec<DeformKey>),
    Constraint(&'a mut Vec<ConstraintKey>),
    DrawOrder(&'a mut Vec<DrawOrderKey>),
    Event(&'a mut Vec<EventKey>),
}

macro_rules! with_keys {
    ($this:expr, $k:ident => $body:expr) => {
        match $this {
            KeysMut::Angle($k) => $body,
            KeysMut::XY($k) => $body,
            KeysMut::Name($k) => $body,
            KeysMut::Color($k) => $body,
            KeysMut::TwoColor($k) => $body,
            KeysMut::Deform($k) => $body,
            KeysMut::Constraint($k) => $body,
            KeysMut::DrawOrder($k) => $body,
            KeysMut::Event($k) => $body,
        }
    };
}

impl KeysMut<'_> {
    pub fn len(&self) -> usize {
        with_keys!(self, k => k.len())
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn time_at(&self, index: usize) -> f64 {
        with_keys!(self, k => k[index].time())
    }
    pub fn delete(&mut self, index: usize) -> bool {
        with_keys!(self, k => {
            if index < k.len() {
                k.remove(index);
                true
            } else {
                false
            }
        })
    }
    pub fn move_time(&mut self, from: f64, to: f64, fps: f64) -> bool {
        with_keys!(self, k => move_key(k, from, to, fps))
    }
    pub fn shift_times(&mut self, delta: f64, fps: f64) {
        with_keys!(self, k => {
            for key in k.iter_mut() {
                key.set_time(quantize((key.time() + delta).max(0.0), fps));
            }
            sort_keys(k);
        })
    }
    pub fn curve_mode(&mut self, prop: &str, mode: crate::ops::CurveMode) -> usize {
        match self {
            KeysMut::Angle(k) => crate::ops::curve_mode(k, "angle", mode),
            KeysMut::XY(k) => crate::ops::curve_mode(k, prop, mode),
            KeysMut::Constraint(k) => crate::ops::curve_mode(k, prop, mode),
            _ => 0,
        }
    }
    /// Replace the interpolation curve stored on one key — what dragging a bezier
    /// handle in the graph does.
    pub fn set_curve_at(&mut self, index: usize, curve: Option<Curve>) -> bool {
        with_keys!(self, k => match k.get_mut(index) {
            Some(key) => {
                set_curve(key, curve.as_ref());
                true
            }
            None => false,
        })
    }
    /// Set one numeric value of a key — what dragging a key in the graph does.
    pub fn set_value(&mut self, index: usize, prop: &str, value: f64) -> bool {
        macro_rules! f64_field {
            ($key:expr, $($name:literal => $field:ident),* $(,)?) => {
                match prop { $($name => { $key.$field = value; true })* _ => false }
            };
        }
        macro_rules! opt_field {
            ($key:expr, $($name:literal => $field:ident),* $(,)?) => {
                match prop { $($name => { $key.$field = Some(value); true })* _ => false }
            };
        }
        match self {
            KeysMut::Angle(k) => match k.get_mut(index) {
                Some(key) => f64_field!(key, "angle" => angle),
                None => false,
            },
            KeysMut::XY(k) => match k.get_mut(index) {
                Some(key) => f64_field!(key, "x" => x, "y" => y),
                None => false,
            },
            KeysMut::Constraint(k) => match k.get_mut(index) {
                Some(key) => opt_field!(
                    key,
                    "mix" => mix,
                    "softness" => softness,
                    "compress" => compress,
                    "stretch" => stretch,
                    "mixRotate" => rotate_mix,
                    "mixX" => translate_mix,
                    "mixScaleX" => scale_mix,
                    "mixShearY" => shear_mix,
                    "position" => position,
                    "spacing" => spacing,
                    "inertia" => inertia,
                    "strength" => strength,
                    "damping" => damping,
                    "gravity" => gravity,
                    "wind" => wind,
                    "mass" => mass,
                ),
                None => false,
            },
            _ => false,
        }
    }
}

/// Reach the keys of a channel for editing.
pub fn channel_keys_mut<'a>(anim: &'a mut Animation, kind: &str, channel: &str, owner: &str, sub: Option<&str>) -> Option<KeysMut<'a>> {
    match kind {
        "bones" => {
            let tl = anim.bones.get_mut(owner)?;
            Some(match channel {
                "rotate" => KeysMut::Angle(tl.rotate.as_mut()?),
                "translate" => KeysMut::XY(tl.translate.as_mut()?),
                "scale" => KeysMut::XY(tl.scale.as_mut()?),
                "shear" => KeysMut::XY(tl.shear.as_mut()?),
                _ => return None,
            })
        }
        "slots" => {
            if channel == "attachment" {
                if let Some(keys) = anim.attachments.get_mut(owner) {
                    return Some(KeysMut::Name(keys));
                }
                return anim.slots.get_mut(owner)?.attachment.as_mut().map(KeysMut::Name);
            }
            let tl = anim.slots.get_mut(owner)?;
            Some(match channel {
                "color" => KeysMut::Color(tl.color.as_mut().or(tl.rgba.as_mut())?),
                "twoColor" => KeysMut::TwoColor(tl.light.as_mut().or(tl.rgb2.as_mut()).or(tl.two_color.as_mut())?),
                _ => return None,
            })
        }
        "ik" | "transform" | "path" | "physics" => {
            let map = match kind {
                "ik" => &mut anim.ik,
                "transform" => &mut anim.transform,
                "path" => &mut anim.path,
                _ => &mut anim.physics,
            };
            map.get_mut(owner)?.timeline.as_mut().map(KeysMut::Constraint)
        }
        "deform" => {
            let sub = sub?;
            anim.deform.get_mut(owner)?.get_mut(sub).map(KeysMut::Deform)
        }
        "drawOrder" => anim.draw_order.as_mut().map(KeysMut::DrawOrder),
        "events" => anim.events.as_mut().map(KeysMut::Event),
        _ => None,
    }
}

fn constraint_props(keys: &[ConstraintKey]) -> Vec<&'static str> {
    let Some(first) = keys.first() else { return Vec::new() };
    let all: [(&'static str, bool); 16] = [
        ("mix", first.mix.is_some()),
        ("softness", first.softness.is_some()),
        ("compress", first.compress.is_some()),
        ("stretch", first.stretch.is_some()),
        ("mixRotate", first.rotate_mix.is_some()),
        ("mixX", first.translate_mix.is_some()),
        ("mixScaleX", first.scale_mix.is_some()),
        ("mixShearY", first.shear_mix.is_some()),
        ("position", first.position.is_some()),
        ("spacing", first.spacing.is_some()),
        ("inertia", first.inertia.is_some()),
        ("strength", first.strength.is_some()),
        ("damping", first.damping.is_some()),
        ("gravity", first.gravity.is_some()),
        ("wind", first.wind.is_some()),
        ("mass", first.mass.is_some()),
    ];
    all.iter().filter(|(_, present)| *present).map(|(name, _)| *name).collect()
}

/// Every timeline of an animation, flattened for the dopesheet and graph views.
pub fn animation_channels(anim: &Animation) -> Vec<Channel<'_>> {
    macro_rules! push {
        ($out:expr, $label:expr, $kind:expr, $channel:expr, $owner:expr, $sub:expr, $props:expr, $keys:expr) => {
            if !$keys.is_empty() {
                $out.push(Channel {
                    label: $label,
                    kind: $kind,
                    channel: $channel,
                    owner: $owner.to_string(),
                    sub: $sub.map(|s: &str| s.to_string()),
                    props: $props,
                    keys: $keys,
                });
            }
        };
    }
    let mut out: Vec<Channel> = Vec::new();
    for (bone, tl) in &anim.bones {
        if let Some(k) = &tl.rotate {
            push!(out, format!("{bone} · rotate"), "bones", "rotate", bone, None, vec!["angle"], ChannelKeys::Angle(k));
        }
        for (name, keys) in [("translate", &tl.translate), ("scale", &tl.scale), ("shear", &tl.shear)] {
            if let Some(k) = keys {
                push!(out, format!("{bone} · {name}"), "bones", name, bone, None, vec!["x", "y"], ChannelKeys::XY(k));
            }
        }
    }
    for (slot, tl) in &anim.slots {
        if let Some(k) = tl.color.as_ref().or(tl.rgba.as_ref()) {
            push!(out, format!("{slot} · color"), "slots", "color", slot, None, vec!["color"], ChannelKeys::Color(k));
        }
        if let Some(k) = &tl.light {
            push!(out, format!("{slot} · twoColor"), "slots", "twoColor", slot, None, vec!["light", "dark"], ChannelKeys::TwoColor(k));
        }
        if let Some(k) = &tl.attachment {
            push!(out, format!("{slot} · attachment"), "slots", "attachment", slot, None, vec!["name"], ChannelKeys::Name(k));
        }
    }
    for (slot, keys) in &anim.attachments {
        push!(out, format!("{slot} · attachment"), "slots", "attachment", slot, None, vec!["name"], ChannelKeys::Name(keys));
    }
    for (kind, group) in [("ik", &anim.ik), ("transform", &anim.transform), ("path", &anim.path), ("physics", &anim.physics)] {
        for (name, tl) in group {
            if let Some(keys) = &tl.timeline {
                let props = constraint_props(keys);
                push!(out, format!("{name} · {kind}"), kind_static(kind), "timeline", name, None, props, ChannelKeys::Constraint(keys));
            }
        }
    }
    for (slot, group) in &anim.deform {
        for (att, keys) in group {
            push!(out, format!("{slot}/{att} · deform"), "deform", "deform", slot, Some(att.as_str()), vec!["offset"], ChannelKeys::Deform(keys));
        }
    }
    if let Some(keys) = &anim.draw_order {
        push!(out, "draw order".to_string(), "drawOrder", "drawOrder", "", None, vec!["offsets"], ChannelKeys::DrawOrder(keys));
    }
    if let Some(keys) = &anim.events {
        push!(out, "events".to_string(), "events", "events", "", None, vec!["name"], ChannelKeys::Event(keys));
    }
    out
}

fn kind_static(kind: &str) -> &'static str {
    match kind {
        "ik" => "ik",
        "transform" => "transform",
        "path" => "path",
        "physics" => "physics",
        _ => "bones",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Animation;

    #[test]
    fn keys_snap_to_the_frame_grid_and_replace() {
        let mut p = Project::new("t");
        p.animations.insert("a".into(), Animation::default());
        key_bone_rotate(&mut p, "a", "b", 0.0333, 10.0, None);
        key_bone_rotate(&mut p, "a", "b", 0.034, 20.0, None);
        let keys = &p.animations["a"].bones["b"].rotate.as_ref().unwrap();
        assert_eq!(keys.len(), 1, "same frame replaces instead of stacking");
        assert_eq!(keys[0].angle, 20.0);
        assert!((keys[0].time - 1.0 / 30.0).abs() < 1e-9);
    }

    #[test]
    fn linear_curves_are_stored_as_absence() {
        let mut p = Project::new("t");
        p.animations.insert("a".into(), Animation::default());
        key_bone_rotate(&mut p, "a", "b", 0.0, 0.0, Some(&Curve::Linear));
        key_bone_rotate(&mut p, "a", "b", 1.0, 90.0, Some(&Curve::Bezier(vec![0.25, 0.0, 0.75, 1.0])));
        key_bone_rotate(&mut p, "a", "b", 1.0, 90.0, Some(&Curve::Bezier(vec![0.0, 0.0, 1.0, 1.0])));
        let keys = p.animations["a"].bones["b"].rotate.as_ref().unwrap();
        assert!(keys[0].curve.is_none());
        assert!(keys[1].curve.is_none(), "identity bezier counts as linear");
        key_bone_rotate(&mut p, "a", "b", 1.0, 90.0, Some(&Curve::Stepped));
        assert_eq!(p.animations["a"].bones["b"].rotate.as_ref().unwrap()[1].curve, Some(Curve::Stepped));
    }

    #[test]
    fn move_and_delete_keys() {
        let mut p = Project::new("t");
        p.animations.insert("a".into(), Animation::default());
        key_bone_rotate(&mut p, "a", "b", 0.0, 5.0, Some(&Curve::Stepped));
        key_bone_rotate(&mut p, "a", "b", 1.0, 40.0, None);
        let keys = p.animations.get_mut("a").unwrap().bones.get_mut("b").unwrap().rotate.get_or_insert_with(Vec::new);
        assert!(move_key(keys, 0.0, 0.5, 30.0));
        let keys = p.animations["a"].bones["b"].rotate.as_ref().unwrap();
        assert_eq!(keys.len(), 2);
        assert!((keys[0].time - 0.5).abs() < 1e-9);
        assert_eq!(keys[0].angle, 5.0, "values travel with the key");
        assert_eq!(keys[0].curve, Some(Curve::Stepped), "the curve travels too");
        let keys = p.animations.get_mut("a").unwrap().bones.get_mut("b").unwrap().rotate.get_or_insert_with(Vec::new);
        assert!(delete_key(keys, 0.5, 30.0));
        assert_eq!(p.animations["a"].bones["b"].rotate.as_ref().unwrap().len(), 1);
    }

    #[test]
    fn set_curve_at_replaces_one_segment_only() {
        let mut p = Project::new("t");
        p.animations.insert("a".into(), Animation::default());
        key_bone_rotate(&mut p, "a", "b", 0.0, 0.0, None);
        key_bone_rotate(&mut p, "a", "b", 1.0, 10.0, None);
        key_bone_rotate(&mut p, "a", "b", 2.0, 20.0, None);
        let anim = p.animations.get_mut("a").unwrap();
        let mut keys = channel_keys_mut(anim, "bones", "rotate", "b", None).unwrap();
        assert!(keys.set_curve_at(1, Some(Curve::Bezier(vec![0.2, 0.1, 0.8, 0.9]))));
        assert!(!keys.set_curve_at(9, Some(Curve::Stepped)), "out of range changes nothing");
        let stored = p.animations["a"].bones["b"].rotate.as_ref().unwrap();
        assert_eq!(stored[0].curve, None);
        assert_eq!(stored[1].curve, Some(Curve::Bezier(vec![0.2, 0.1, 0.8, 0.9])));
        assert_eq!(stored[2].curve, None);
    }

    #[test]
    fn channels_flatten_the_animation() {
        let mut p = Project::new("t");
        p.animations.insert("a".into(), Animation::default());
        key_bone_rotate(&mut p, "a", "hip", 0.0, 0.0, None);
        key_bone_xy(&mut p, "a", "hip", BoneChannel::Translate, 0.5, 3.0, 4.0, None);
        key_slot_attachment(&mut p, "a", "body", 1.0, Some("box"));
        key_slot_color(&mut p, "a", "body", 0.0, "ffffffff", None, None);
        key_event(&mut p, "a", 0.25, &EventKey { time: 0.25, name: "hit".into(), ..Default::default() });
        key_constraint(
            &mut p,
            "a",
            ConstraintKind::Ik,
            "ik",
            0.0,
            &ConstraintKey { mix: Some(0.5), softness: Some(0.1), ..Default::default() },
            None,
        );
        let channels = animation_channels(&p.animations["a"]);
        let labels: Vec<&str> = channels.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, vec!["hip · rotate", "hip · translate", "body · color", "body · attachment", "ik · ik", "events"]);

        let translate = channels.iter().find(|c| c.label == "hip · translate").unwrap();
        assert_eq!(translate.props, vec!["x", "y"]);
        assert_eq!(translate.keys.value_at(0, "y"), Some(4.0));
        assert_eq!(translate.last_time(), 0.5);

        let ik = channels.iter().find(|c| c.label == "ik · ik").unwrap();
        assert_eq!(ik.props, vec!["mix", "softness"]);
        assert_eq!(ik.keys.value_at(0, "softness"), Some(0.1));

        let color = channels.iter().find(|c| c.label == "body · color").unwrap();
        assert_eq!(color.keys.value_at(0, "a"), Some(1.0));
    }
}
