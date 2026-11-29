//! Editor operations: the demo rig, keying a live pose, weight binding and
//! painting, mesh editing and triangulation.
//!
//! Everything here is two-phase: read from a [`Skeleton`] (which borrows the
//! project), then write to the project. That is what keeps a `&mut Project`
//! available while the numbers being written come from the evaluated pose.
use crate::curve::{set_curve, AngleKey, ConstraintKey, Curve, Keyframe, XYKey};
use crate::keys::{self, BoneChannel};
use crate::model::{Animation, AttachmentData, AttachmentKind, BoneData, Project, Skin, SlotData};
use crate::runtime::{clamp, ConstraintKind, Mat, Skeleton};

pub fn round_to(value: f64, places: i32) -> f64 {
    let factor = 10f64.powi(places);
    (value * factor).round() / factor
}

pub fn unique_name<'a>(existing: impl Iterator<Item = &'a str>, base: &str) -> String {
    let used: Vec<&str> = existing.collect();
    if !used.contains(&base) {
        return base.to_string();
    }
    let mut i = 2usize;
    loop {
        let candidate = format!("{base}{i}");
        if !used.contains(&candidate.as_str()) {
            return candidate;
        }
        i += 1;
    }
}

pub fn bone_names(project: &Project) -> Vec<String> {
    project.bones.iter().map(|b| b.name.clone()).collect()
}

pub fn add_bone(project: &mut Project, name: &str, parent: Option<&str>) -> String {
    let name = unique_name(project.bones.iter().map(|b| b.name.as_str()), name);
    project.bones.push(BoneData { name: name.clone(), parent: parent.map(|p| p.to_string()), ..Default::default() });
    name
}

pub fn add_slot(project: &mut Project, name: &str, bone: &str) -> String {
    let name = unique_name(project.slots.iter().map(|s| s.name.as_str()), name);
    project.slots.push(SlotData { name: name.clone(), bone: bone.to_string(), ..Default::default() });
    name
}

pub fn add_animation(project: &mut Project, name: &str) -> String {
    let name = unique_name(project.animations.keys().map(|k| k.as_str()), name);
    project.animations.insert(name.clone(), Animation::default());
    name
}

/// The skin an attachment is authored in, preferring the active one.
pub fn attachment_skin(project: &Project, slot: &str, name: &str) -> Option<String> {
    let has = |s: &Skin| s.attachments.get(slot).is_some_and(|g| g.contains_key(name));
    let active = project.skins.iter().find(|s| s.name == project.editor.active_skin && has(s));
    active.or_else(|| project.skins.iter().find(|s| has(s))).map(|s| s.name.clone())
}

pub fn set_attachment(project: &mut Project, skin: &str, slot: &str, name: &str, att: AttachmentData) {
    if !project.skins.iter().any(|s| s.name == skin) {
        project.skins.push(Skin { name: skin.to_string(), ..Default::default() });
    }
    let skin = project.skins.iter_mut().find(|s| s.name == skin).unwrap();
    skin.attachments.entry(slot.to_string()).or_default().insert(name.to_string(), att);
}

pub fn attachment_mut<'p>(project: &'p mut Project, slot: &str, name: &str) -> Option<&'p mut AttachmentData> {
    let skin = attachment_skin(project, slot, name)?;
    project.skins.iter_mut().find(|s| s.name == skin)?.attachments.get_mut(slot)?.get_mut(name)
}

// --- demo rig ---------------------------------------------------------------

/// A small biped so the editor is usable — and verifiable — with no assets at all.
pub fn demo_rig() -> Project {
    let mut p = Project::new("demo");
    p.bones.clear();
    let bone = |p: &mut Project, name: &str, parent: Option<&str>, x: f64, y: f64, rotation: f64, length: f64| {
        let name = add_bone(p, name, parent);
        let b = p.bones.last_mut().unwrap();
        b.x = Some(x);
        b.y = Some(y);
        b.rotation = Some(rotation);
        b.length = Some(length);
        name
    };
    bone(&mut p, "root", None, 0.0, 0.0, 0.0, 0.0);
    bone(&mut p, "hip", Some("root"), 0.0, 120.0, 90.0, 24.0);
    bone(&mut p, "torso", Some("hip"), 24.0, 0.0, 0.0, 90.0);
    bone(&mut p, "head", Some("torso"), 90.0, 0.0, 0.0, 46.0);
    bone(&mut p, "armFront", Some("torso"), 70.0, 0.0, -20.0, 62.0);
    bone(&mut p, "forearmFront", Some("armFront"), 62.0, 0.0, 0.0, 56.0);
    bone(&mut p, "armBack", Some("torso"), 70.0, -14.0, 190.0, 62.0);
    bone(&mut p, "forearmBack", Some("armBack"), 62.0, 0.0, 0.0, 56.0);
    bone(&mut p, "legFront", Some("hip"), 0.0, 0.0, -95.0, 90.0);
    bone(&mut p, "shinFront", Some("legFront"), 90.0, 0.0, 0.0, 88.0);
    bone(&mut p, "legBack", Some("hip"), 0.0, -10.0, -105.0, 90.0);
    bone(&mut p, "shinBack", Some("legBack"), 90.0, 0.0, 0.0, 88.0);

    let limb = |p: &mut Project, name: &str, bone: &str, w: f64, h: f64, color: &str, y: f64| {
        add_slot(p, name, bone);
        let slot_name = p.slots.last().unwrap().name.clone();
        let b = p.slots.last_mut().unwrap();
        b.attachment = Some(slot_name.clone());
        set_attachment(
            p,
            "default",
            &slot_name,
            &slot_name,
            AttachmentData {
                kind: Some(AttachmentKind::Region),
                width: Some(w),
                height: Some(h),
                y: Some(y),
                color: Some(color.to_string()),
                ..Default::default()
            },
        );
    };
    limb(&mut p, "legBack", "legBack", 26.0, 90.0, "4a5568ff", 0.0);
    limb(&mut p, "shinBack", "shinBack", 22.0, 88.0, "4a5568ff", 0.0);
    limb(&mut p, "armBack", "armBack", 20.0, 62.0, "5a6b8cff", 0.0);
    limb(&mut p, "forearmBack", "forearmBack", 18.0, 56.0, "6b7fa3ff", 0.0);
    limb(&mut p, "torso", "torso", 54.0, 90.0, "8fa1c7ff", 0.0);
    limb(&mut p, "hipSl", "hip", 40.0, 26.0, "74809bff", 0.0);
    limb(&mut p, "head", "head", 52.0, 46.0, "cbd5e1ff", 0.0);
    limb(&mut p, "armFront", "armFront", 20.0, 62.0, "8fa1c7ff", 0.0);
    limb(&mut p, "forearmFront", "forearmFront", 18.0, 56.0, "a9b8d8ff", 0.0);
    limb(&mut p, "legFront", "legFront", 26.0, 90.0, "64748bff", 0.0);
    limb(&mut p, "shinFront", "shinFront", 22.0, 88.0, "64748bff", 0.0);

    add_animation(&mut p, "idle");
    add_animation(&mut p, "wave");
    add_animation(&mut p, "walk");
    let bezier = Some(Curve::Bezier(vec![0.4, 0.0, 0.6, 1.0]));
    for (anim, frames) in [
        ("idle", vec![(0.0, 0.0), (1.0, 3.0), (2.0, 0.0)]),
        ("wave", vec![(0.0, 0.0), (0.5, 12.0), (1.0, -6.0), (1.5, 0.0)]),
    ] {
        for (t, deg) in frames {
            keys::key_bone_rotate(&mut p, anim, "torso", t, deg, bezier.as_ref());
            keys::key_bone_rotate(&mut p, anim, "armFront", t, -deg * 1.5 - 20.0, bezier.as_ref());
            keys::key_bone_rotate(&mut p, anim, "armBack", t, deg * 1.5, bezier.as_ref());
        }
    }
    // These are offsets from the setup pose, which is how the format stores bone
    // rotation: a leg whose bind angle is -95 is swung by the key value, not set to
    // it.
    for (t, deg) in [(0.0, 0.0), (0.25, 22.0), (0.5, 0.0), (0.75, -22.0), (1.0, 0.0)] {
        keys::key_bone_rotate(&mut p, "walk", "legFront", t, deg, None);
        keys::key_bone_rotate(&mut p, "walk", "legBack", t, -deg, None);
        keys::key_bone_rotate(&mut p, "walk", "shinFront", t, (-deg).max(0.0), None);
        keys::key_bone_rotate(&mut p, "walk", "shinBack", t, deg.max(0.0), None);
        keys::key_bone_xy(
            &mut p,
            "walk",
            "hip",
            BoneChannel::Translate,
            t,
            ((t * std::f64::consts::PI * 2.0) / 1.0).sin() * 2.0,
            120.0 + deg.abs() * 0.4,
            None,
        );
    }
    keys::key_slot_color(&mut p, "idle", "head", 0.0, "cbd5e1ff", None, None);
    keys::key_slot_color(&mut p, "idle", "head", 1.0, "ffd7c2ff", None, None);
    keys::key_slot_color(&mut p, "idle", "head", 2.0, "cbd5e1ff", None, None);
    p.normalize("demo");
    p
}

// --- keying a live pose -----------------------------------------------------

/// The live values of the targets, copied out of a skeleton so the project can
/// then be mutated.
#[derive(Clone, Debug, Default)]
pub struct PoseSample {
    /// name, rotation, x, y, scaleX, scaleY, shearX, shearY
    pub bones: Vec<(String, f64, f64, f64, f64, f64, f64, f64)>,
    /// name, attachment, color, dark
    pub slots: Vec<(String, Option<String>, [f64; 4], Option<[f64; 4]>)>,
    /// kind, name, key
    pub constraints: Vec<(ConstraintKind, String, ConstraintKey)>,
}

pub fn sample_pose(sk: &Skeleton, bones: &[String], slots: &[String], constraints: &[(ConstraintKind, String)]) -> PoseSample {
    let mut sample = PoseSample::default();
    for name in bones {
        let Some(i) = sk.bone_index(name) else { continue };
        let pose = sk.bones[i].pose;
        sample.bones.push((
            name.clone(),
            pose.rotation,
            pose.x,
            pose.y,
            pose.scale_x,
            pose.scale_y,
            pose.shear_x,
            pose.shear_y,
        ));
    }
    for name in slots {
        let Some(i) = sk.slot_index(name) else { continue };
        sample.slots.push((name.clone(), sk.slots[i].attachment_name.clone(), sk.slots[i].color, sk.slots[i].dark));
    }
    for (kind, name) in constraints {
        let Some(c) = sk.constraints.iter().find(|c| c.kind == *kind && c.name == *name) else { continue };
        let live = c.live;
        let mut key = ConstraintKey::default();
        match kind {
            ConstraintKind::Ik => {
                let data = &sk.project.ik[c.data_index];
                key.mix = Some(live.mix.or(data.mix).unwrap_or(1.0));
                key.softness = Some(live.softness.or(data.softness).unwrap_or(0.0));
                key.bend_positive = Some(live.bend_positive.or(data.bend_positive).unwrap_or(true));
            }
            ConstraintKind::Transform => {
                let data = &sk.project.transform[c.data_index];
                key.rotate_mix = Some(live.rotate_mix.or(data.rotate_mix).unwrap_or(0.0));
                key.translate_mix = Some(live.translate_mix.or(data.translate_mix).unwrap_or(0.0));
                key.scale_mix = Some(live.scale_mix.or(data.scale_mix).unwrap_or(0.0));
                key.shear_mix = Some(live.shear_mix.or(data.shear_mix).unwrap_or(0.0));
            }
            ConstraintKind::Path => {
                let data = &sk.project.path[c.data_index];
                key.position = Some(live.position.or(data.position).unwrap_or(0.0));
                key.spacing = Some(live.spacing.or(data.spacing).unwrap_or(0.0));
                key.rotate_mix = Some(live.rotate_mix.or(data.rotate_mix).unwrap_or(1.0));
                key.translate_mix = Some(live.translate_mix.or(data.translate_mix).unwrap_or(1.0));
            }
        }
        sample.constraints.push((*kind, name.clone(), key));
    }
    sample
}

/// Write a sampled pose into an animation. Returns the number of values keyed.
pub fn key_pose(project: &mut Project, anim: &str, sample: &PoseSample, time: f64, curve: Option<&Curve>) -> usize {
    if !project.animations.contains_key(anim) {
        return 0;
    }
    let mut n = 0;
    for (name, rotation, x, y, scale_x, scale_y, shear_x, shear_y) in &sample.bones {
        // The sample holds the *pose*, while the file stores what a key adds to the
        // bind pose: rotation/translate/shear are offsets and scale is a factor. A
        // key written from the absolute pose folds the bind pose into the animation,
        // so the same rig snaps to a different shape the moment it is played back.
        let setup = project
            .bones
            .iter()
            .find(|b| &b.name == name)
            .map(|b| (b.rotation(), b.x(), b.y(), b.scale_x(), b.scale_y(), b.shear_x(), b.shear_y()));
        let Some((s_rot, s_x, s_y, s_sx, s_sy, s_shx, s_shy)) = setup else { continue };
        keys::key_bone_rotate(project, anim, name, time, round_to(rotation - s_rot, 4), curve);
        keys::key_bone_xy(
            project,
            anim,
            name,
            BoneChannel::Translate,
            time,
            round_to(x - s_x, 4),
            round_to(y - s_y, 4),
            curve,
        );
        keys::key_bone_xy(
            project,
            anim,
            name,
            BoneChannel::Scale,
            time,
            round_to(if s_sx != 0.0 { scale_x / s_sx } else { *scale_x }, 4),
            round_to(if s_sy != 0.0 { scale_y / s_sy } else { *scale_y }, 4),
            curve,
        );
        keys::key_bone_xy(
            project,
            anim,
            name,
            BoneChannel::Shear,
            time,
            round_to(shear_x - s_shx, 4),
            round_to(shear_y - s_shy, 4),
            curve,
        );
        n += 4;
    }
    for (name, attachment, color, dark) in &sample.slots {
        keys::key_slot_attachment(project, anim, name, time, attachment.as_deref());
        let light = crate::color::format_color(*color);
        let dark = dark.map(crate::color::format_color);
        keys::key_slot_color(project, anim, name, time, &light, dark.as_deref(), curve);
        n += 2;
    }
    for (kind, name, props) in &sample.constraints {
        keys::key_constraint(project, anim, *kind, name, time, props, curve);
        n += 1;
    }
    n
}

// --- curve shaping (graph view) --------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CurveMode {
    Auto,
    Flat,
    Stepped,
    Linear,
}

/// Keys of a numeric property, addressable by the graph view.
pub trait CurveTarget: Keyframe {
    fn value(&self, prop: &str) -> Option<f64>;
}

impl CurveTarget for AngleKey {
    fn value(&self, prop: &str) -> Option<f64> {
        (prop == "angle").then_some(self.angle)
    }
}

impl CurveTarget for XYKey {
    fn value(&self, prop: &str) -> Option<f64> {
        match prop {
            "x" => Some(self.x),
            "y" => Some(self.y),
            _ => None,
        }
    }
}

impl CurveTarget for ConstraintKey {
    fn value(&self, prop: &str) -> Option<f64> {
        self.f64_prop(prop)
    }
}

/// Rewrite every segment curve of one property. `Auto` fits Catmull-Rom style
/// tangents through the neighbouring keys, which is what Spine's Auto handle does.
pub fn curve_mode<K: CurveTarget>(keys: &mut [K], prop: &str, mode: CurveMode) -> usize {
    let index: Vec<usize> = (0..keys.len()).filter(|&i| keys[i].value(prop).is_some()).collect();
    if index.len() < 2 {
        return 0;
    }
    let points: Vec<(f64, f64)> = index.iter().map(|&i| (keys[i].time(), keys[i].value(prop).unwrap())).collect();
    let mut curves: Vec<Option<Curve>> = Vec::with_capacity(points.len() - 1);
    for i in 0..points.len() - 1 {
        let (t0, v0) = points[i];
        let (t1, v1) = points[i + 1];
        let curve = match mode {
            CurveMode::Stepped => Curve::Stepped,
            CurveMode::Linear => Curve::Linear,
            _ => {
                let dt = t1 - t0;
                let dv = v1 - v0;
                if mode == CurveMode::Flat || dv.abs() < 1e-9 || dt <= 0.0 {
                    Curve::Bezier(vec![round_to(1.0 / 3.0, 4), 0.0, round_to(2.0 / 3.0, 4), 0.0])
                } else {
                    let slope0 = match i.checked_sub(1).map(|p| points[p]) {
                        Some((tp, vp)) => (v1 - vp) / (t1 - tp),
                        None => dv / dt,
                    };
                    let slope1 = match points.get(i + 2) {
                        Some((tn, vn)) => (vn - v0) / (tn - t0),
                        None => dv / dt,
                    };
                    Curve::Bezier(vec![
                        round_to(1.0 / 3.0, 4),
                        round_to(clamp((slope0 * dt) / (3.0 * dv), -4.0, 4.0), 4),
                        round_to(2.0 / 3.0, 4),
                        round_to(1.0 - clamp((slope1 * dt) / (3.0 * dv), -4.0, 4.0), 4),
                    ])
                }
            }
        };
        curves.push(Some(curve));
    }
    for (n, &i) in index.iter().enumerate() {
        if let Some(curve) = curves.get(n) {
            set_curve(&mut keys[i], curve.as_ref());
        }
    }
    points.len() - 1
}

// --- mesh creation / binding -----------------------------------------------

/// Region -> mesh, baking the region transform into the vertices.
pub fn region_to_mesh(att: &mut AttachmentData) {
    let w = if att.width() != 0.0 { att.width() } else { 64.0 };
    let h = if att.height() != 0.0 { att.height() } else { 64.0 };
    let rad = att.rotation() * crate::runtime::RAD;
    let (cos, sin) = (rad.cos(), rad.sin());
    let (sx, sy) = (att.scale_x(), att.scale_y());
    let (ox, oy) = (att.x(), att.y());
    let mut vertices = Vec::with_capacity(8);
    for (u, v) in [(-w / 2.0, -h / 2.0), (w / 2.0, -h / 2.0), (w / 2.0, h / 2.0), (-w / 2.0, h / 2.0)] {
        let (lx, ly) = (u * sx, v * sy);
        vertices.push(round_to(ox + lx * cos - ly * sin, 4));
        vertices.push(round_to(oy + lx * sin + ly * cos, 4));
    }
    att.uvs.get_or_insert_with(|| vec![0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0]);
    att.triangles.get_or_insert_with(|| vec![0, 1, 2, 2, 3, 0]);
    att.kind = Some(AttachmentKind::Mesh);
    att.vertices = Some(vertices);
    att.x = None;
    att.y = None;
    att.rotation = None;
    att.scale_x = None;
    att.scale_y = None;
}

/// Convert a region into a closed path over its corners — the usual way to start
/// a path, mirroring `region_to_mesh`.
pub fn region_to_path(att: &mut AttachmentData) {
    region_to_mesh(att);
    att.kind = Some(AttachmentKind::Path);
    att.uvs = None;
    att.triangles = None;
    att.closed = Some(true);
    sync_path_lengths(att);
}

#[derive(Clone, Copy, Debug)]
pub struct AutoBindOptions {    pub max_bones: usize,
    /// Falloff exponent: higher favours the nearest bone more strongly.
    pub curve: f64,
}

impl Default for AutoBindOptions {
    fn default() -> Self {
        Self { max_bones: 3, curve: 2.0 }
    }
}

/// Attach a mesh to the skeleton with distance-falloff weights. Returns the
/// number of vertices bound.
pub fn auto_bind(project: &mut Project, slot_name: &str, att_name: &str, opts: AutoBindOptions) -> usize {
    let Some(slot) = Skeleton::new(project).slot_index(slot_name) else { return 0 };
    // Read phase: world vertices plus the bones that can carry weight.
    let (world, bones) = {
        let sk = Skeleton::new(project);
        // Bind the attachment that was asked for, not whatever the slot happens to
        // show: a slot can hold several attachments of different shapes.
        let Some(att) = attachment_skin(project, slot_name, att_name)
            .and_then(|skin| project.skins.iter().find(|s| s.name == skin))
            .and_then(|skin| skin.attachments.get(slot_name))
            .and_then(|group| group.get(att_name))
            .cloned()
        else {
            return 0;
        };
        if att.triangles.is_none() || att.vertices.is_none() {
            return 0;
        }
        let world = sk.mesh_world_vertices(slot, &att);
        let bones: Vec<(String, f64, Mat)> = sk
            .order
            .iter()
            .filter(|&&i| sk.bones[i].length != 0.0)
            .map(|&i| (project.bones[i].name.clone(), sk.bones[i].length, sk.bones[i].mat))
            .collect();
        (world, bones)
    };
    if bones.is_empty() {
        return 0;
    }

    let mut groups: Vec<Vec<BoneRef>> = Vec::new();
    for v in (0..world.len()).step_by(2) {
        let (wx, wy) = (world[v], world[v + 1]);
        let mut scores: Vec<(usize, f64)> = bones
            .iter()
            .enumerate()
            .map(|(i, (_, length, mat))| {
                let d = segment_distance(wx, wy, mat, *length).max(1e-3);
                (i, 1.0 / d.powf(opts.curve))
            })
            .collect();
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        let total: f64 = scores.iter().take(opts.max_bones).map(|(_, s)| s).sum::<f64>().max(1.0);
        let mut refs: Vec<BoneRef> = Vec::new();
        for (i, score) in scores.iter().take(opts.max_bones) {
            let weight = score / total;
            if weight < 0.01 {
                continue;
            }
            let (lx, ly) = world_to_bone(&bones[*i].2, wx, wy);
            refs.push(BoneRef { index: *i, bone: bones[*i].0.clone(), x: round_to(lx, 4), y: round_to(ly, 4), weight: round_to(weight, 5) });
        }
        if refs.is_empty() {
            let (i, _) = scores[0];
            let (lx, ly) = world_to_bone(&bones[i].2, wx, wy);
            refs.push(BoneRef { index: i, bone: bones[i].0.clone(), x: round_to(lx, 4), y: round_to(ly, 4), weight: 1.0 });
        }
        // Normalise after the 0.01 cut so the vertex does not shrink.
        let sum: f64 = refs.iter().map(|r| r.weight).sum();
        for r in &mut refs {
            r.weight = round_to(r.weight / sum, 5);
        }
        groups.push(refs);
    }

    let count = groups.len();
    let Some(att) = attachment_mut(project, slot_name, att_name) else { return 0 };
    att.kind = Some(AttachmentKind::Weightedmesh);
    write_weight_groups(att, &groups);
    count
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoneRef {
    /// Index into the attachment's bone list (`bones` is rebuilt on write).
    pub index: usize,
    pub bone: String,
    pub x: f64,
    pub y: f64,
    pub weight: f64,
}

pub fn world_to_bone(mat: &Mat, wx: f64, wy: f64) -> (f64, f64) {
    mat.inverse_point(wx, wy)
}

/// Decode the flat `vertices` array of a weighted mesh into per-vertex bone refs.
pub fn parse_weight_groups(att: &AttachmentData) -> Vec<Vec<BoneRef>> {
    let flat = att.vertices.clone().unwrap_or_default();
    let names = att.bones.clone().unwrap_or_default();
    let mut groups = Vec::new();
    let mut i = 0usize;
    while i < flat.len() {
        let n = flat[i].max(0.0) as usize;
        i += 1;
        let mut refs = Vec::new();
        for _ in 0..n {
            if i + 3 >= flat.len() {
                break;
            }
            let index = flat[i].max(0.0) as usize;
            refs.push(BoneRef {
                index,
                bone: names.get(index).cloned().unwrap_or_default(),
                x: flat[i + 1],
                y: flat[i + 2],
                weight: flat[i + 3],
            });
            i += 4;
        }
        groups.push(refs);
    }
    groups
}

/// Encode per-vertex bone refs back into the flat `vertices` array.
pub fn write_weight_groups(att: &mut AttachmentData, groups: &[Vec<BoneRef>]) {
    let mut names: Vec<String> = Vec::new();
    for refs in groups {
        for r in refs {
            if !r.bone.is_empty() && !names.contains(&r.bone) {
                names.push(r.bone.clone());
            }
        }
    }
    if let Some(known) = &att.bones {
        for name in known {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    let flat: Vec<f64> = groups
        .iter()
        .flat_map(|refs| {
            let live: Vec<&BoneRef> = refs.iter().filter(|r| r.weight > 0.001).collect();
            let mut out: Vec<f64> = Vec::new();
            if live.is_empty() {
                out.push(refs.len().min(1) as f64);
                if let Some(first) = refs.first() {
                    out.extend([0.0, first.x, first.y, first.weight]);
                }
                return out;
            }
            out.push(live.len() as f64);
            for r in live {
                let index = names.iter().position(|n| n == &r.bone).unwrap_or(0);
                out.extend([index as f64, r.x, r.y, r.weight]);
            }
            out
        })
        .collect();
    att.bones = Some(names);
    att.vertices = Some(flat);
}

#[derive(Clone, Debug)]
pub struct Brush {
    pub bone: String,
    pub radius: f64,
    pub strength: f64,
    pub mode: BrushMode,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BrushMode {
    Add,
    Replace,
    Remove,
}

/// Weights brush. Returns how many vertices the stroke touched.
/// What a paint pass needs from the evaluated pose: world vertices and the
/// matrix of the bone being painted. Lets the GUI reuse a pose it already has.
#[derive(Clone, Debug)]
pub struct PaintContext {
    pub world: Vec<f64>,
    pub bone_mat: Mat,
}

pub fn paint_weights(
    project: &mut Project,
    slot_name: &str,
    att_name: &str,
    wx: f64,
    wy: f64,
    brush: &Brush,
    last: Option<(f64, f64)>,
) -> usize {
    let prepared = {
        let sk = Skeleton::new(project);
        let Some(slot) = sk.slot_index(slot_name) else { return 0 };
        let Some((_, att)) = sk.attachment(slot) else { return 0 };
        if !att.is_weighted() {
            return 0;
        }
        sk.bone_index(&brush.bone).map(|bi| PaintContext { world: sk.mesh_world_vertices(slot, att), bone_mat: sk.bones[bi].mat })
    };
    let Some(context) = prepared else { return 0 };
    let Some(att) = attachment_mut(project, slot_name, att_name) else { return 0 };
    paint_weights_with(att, &context, wx, wy, brush, last)
}

/// Weights brush over a prepared context. Returns how many vertices were touched.
pub fn paint_weights_with(
    att: &mut AttachmentData,
    context: &PaintContext,
    wx: f64,
    wy: f64,
    brush: &Brush,
    last: Option<(f64, f64)>,
) -> usize {
    if !att.is_weighted() {
        return 0;
    }
    let world = &context.world;
    let bone_mat = &context.bone_mat;
    let mut groups = parse_weight_groups(att);
    let (lx1, ly1) = last.unwrap_or((wx, wy));
    let radius = if brush.radius != 0.0 { brush.radius } else { 24.0 };
    let mut touched = 0usize;
    for (v, refs) in groups.iter_mut().enumerate() {
        let (Some(&vx), Some(&vy)) = (world.get(v * 2), world.get(v * 2 + 1)) else { break };
        let d = distance_to_segment(wx, wy, vx, vy, lx1, ly1);
        if d > radius {
            continue;
        }
        let falloff = 1.0 - d / radius;
        let existing = refs.iter().position(|r| r.bone == brush.bone);
        match brush.mode {
            BrushMode::Remove => {
                if let Some(i) = existing {
                    refs[i].weight = round_to((refs[i].weight - falloff * brush.strength).max(0.0), 5);
                }
            }
            BrushMode::Replace => {
                for r in refs.iter_mut() {
                    r.weight = 0.0;
                }
                set_ref(refs, &brush.bone, bone_mat, vx, vy, falloff * brush.strength);
            }
            BrushMode::Add => {
                let w = (existing.map(|i| refs[i].weight).unwrap_or(0.0) + falloff * brush.strength).min(1.0);
                set_ref(refs, &brush.bone, bone_mat, vx, vy, w);
            }
        }
        prune(refs);
        touched += 1;
    }
    if touched > 0 {
        write_weight_groups(att, &groups);
    }
    touched
}

fn set_ref(refs: &mut Vec<BoneRef>, bone: &str, mat: &Mat, wx: f64, wy: f64, weight: f64) {
    let (x, y) = world_to_bone(mat, wx, wy);
    let weight = round_to(clamp(weight, 0.0, 1.0), 5);
    match refs.iter_mut().find(|r| r.bone == bone) {
        Some(existing) => existing.weight = weight,
        None => refs.push(BoneRef { index: 0, bone: bone.to_string(), x: round_to(x, 4), y: round_to(y, 4), weight }),
    }
}

/// Spine allows at most four influences per vertex; drop the rest and renormalise.
fn prune(refs: &mut Vec<BoneRef>) {
    refs.retain(|r| r.weight > 0.001);
    if refs.is_empty() {
        return;
    }
    if refs.len() > 4 {
        refs.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        refs.truncate(4);
    }
    let sum: f64 = refs.iter().map(|r| r.weight).sum();
    if sum > 1.0 {
        for r in refs.iter_mut() {
            r.weight = round_to(r.weight / sum, 5);
        }
    } else if let Some(top) = refs.iter_mut().max_by(|a, b| a.weight.total_cmp(&b.weight)) {
        // Normalise up to 1 so the vertex does not shrink.
        top.weight = round_to(top.weight + (1.0 - sum), 5);
    }
}

fn segment_distance(x: f64, y: f64, mat: &Mat, length: f64) -> f64 {
    let (x2, y2) = mat.apply(length, 0.0);
    distance_to_segment(x, y, mat.world_x, mat.world_y, x2, y2)
}

fn distance_to_segment(px: f64, py: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = dx * dx + dy * dy;
    let t = if len != 0.0 { clamp(((px - x1) * dx + (py - y1) * dy) / len, 0.0, 1.0) } else { 0.0 };
    ((px - (x1 + t * dx)).powi(2) + (py - (y1 + t * dy)).powi(2)).sqrt()
}

/// Per-vertex weight of one bone — what the weights overlay draws.
pub fn vertex_weights(att: &AttachmentData, bone: &str) -> Vec<f64> {
    parse_weight_groups(att).iter().map(|refs| refs.iter().find(|r| r.bone == bone).map(|r| r.weight).unwrap_or(0.0)).collect()
}

// --- mesh editing -----------------------------------------------------------

/// Editing works on unweighted meshes: a weighted vertex has no single position
/// to drag (its position is the bone-blended result).
pub fn mesh_editable(att: &AttachmentData) -> bool {
    att.vertices.is_some() && !att.is_weighted()
}

pub fn mesh_vertex_count(att: &AttachmentData) -> usize {
    att.vertices.as_ref().map(|v| v.len() / 2).unwrap_or(0)
}

/// Index of the vertex within `radius` of a world point, or `None`.
pub fn mesh_vertex_at(sk: &Skeleton, slot: usize, att: &AttachmentData, wx: f64, wy: f64, radius: f64) -> Option<usize> {
    if !mesh_editable(att) {
        return None;
    }
    let world = sk.mesh_world_vertices(slot, att);
    let mut best: Option<usize> = None;
    let mut best_d = radius;
    for i in (0..world.len()).step_by(2) {
        let d = ((world[i] - wx).powi(2) + (world[i + 1] - wy).powi(2)).sqrt();
        if d <= best_d {
            best_d = d;
            best = Some(i / 2);
        }
    }
    best
}

pub fn move_mesh_vertex(mat: &Mat, att: &mut AttachmentData, index: usize, wx: f64, wy: f64) -> bool {
    if !mesh_editable(att) || index >= mesh_vertex_count(att) {
        return false;
    }
    let (lx, ly) = world_to_bone(mat, wx, wy);
    let Some(vertices) = att.vertices.as_mut() else { return false };
    vertices[index * 2] = round_to(lx, 4);
    vertices[index * 2 + 1] = round_to(ly, 4);
    true
}

/// A new vertex gets the UV of its position inside the nearest triangle, so the
/// texture keeps looking right while the mesh is re-shaped.
pub fn add_mesh_vertex(mat: &Mat, att: &mut AttachmentData, wx: f64, wy: f64) -> Option<usize> {
    if !mesh_editable(att) {
        return None;
    }
    let (lx, ly) = world_to_bone(mat, wx, wy);
    let index = mesh_vertex_count(att);
    att.vertices.as_mut()?.extend([round_to(lx, 4), round_to(ly, 4)]);
    let uv = if att.triangles.is_some() { barycentric_uv(att, lx, ly) } else { [0.5, 0.5] };
    let uvs = att.uvs.get_or_insert_with(Vec::new);
    uvs.extend([round_to(uv[0], 5), round_to(uv[1], 5)]);
    Some(index)
}

pub fn delete_mesh_vertex(att: &mut AttachmentData, index: usize) -> bool {
    if !mesh_editable(att) || index >= mesh_vertex_count(att) {
        return false;
    }
    if let Some(vertices) = att.vertices.as_mut() {
        vertices.drain(index * 2..index * 2 + 2);
    }
    if let Some(uvs) = att.uvs.as_mut() {
        if uvs.len() >= index * 2 + 2 {
            uvs.drain(index * 2..index * 2 + 2);
        }
    }
    if let Some(triangles) = att.triangles.take() {
        let mut out = Vec::with_capacity(triangles.len());
        for t in triangles.chunks(3) {
            if t.len() < 3 || t.contains(&(index as u32)) {
                continue;
            }
            for v in t {
                out.push(if *v > index as u32 { v - 1 } else { *v });
            }
        }
        att.triangles = Some(out);
        if let Some(hull) = att.hull.take() {
            att.hull = Some(hull.iter().filter(|i| **i != index as u32).map(|i| if *i > index as u32 { i - 1 } else { *i }).collect());
        }
    }
    true
}

/// UV of a point inside the mesh, from the triangle that contains it.
pub fn barycentric_uv(att: &AttachmentData, x: f64, y: f64) -> [f64; 2] {
    let Some(vertices) = &att.vertices else { return [0.5, 0.5] };
    let uvs = att.uvs.clone().unwrap_or_default();
    let Some(triangles) = &att.triangles else { return [0.5, 0.5] };
    for t in triangles.chunks(3) {
        if t.len() < 3 {
            continue;
        }
        let (i0, i1, i2) = (t[0] as usize, t[1] as usize, t[2] as usize);
        let (x0, y0) = (vertices[i0 * 2], vertices[i0 * 2 + 1]);
        let (x1, y1) = (vertices[i1 * 2], vertices[i1 * 2 + 1]);
        let (x2, y2) = (vertices[i2 * 2], vertices[i2 * 2 + 1]);
        let den = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
        if den == 0.0 {
            continue;
        }
        let a = ((y1 - y2) * (x - x2) + (x2 - x1) * (y - y2)) / den;
        let b = ((y2 - y0) * (x - x2) + (x0 - x2) * (y - y2)) / den;
        let c = 1.0 - a - b;
        if a < -1e-6 || b < -1e-6 || c < -1e-6 {
            continue;
        }
        if uvs.is_empty() {
            return [0.5, 0.5];
        }
        return [
            a * uvs[i0 * 2] + b * uvs[i1 * 2] + c * uvs[i2 * 2],
            a * uvs[i0 * 2 + 1] + b * uvs[i1 * 2 + 1] + c * uvs[i2 * 2 + 1],
        ];
    }
    [0.5, 0.5]
}

/// Retriangulate a mesh from its hull (or its vertex order). Returns the triangle count.
// --- weights ----------------------------------------------------------------

/// Bind-pose world position of a weighted vertex: the weighted sum of each
/// influence evaluated in its own bone's setup space.
pub fn bind_position(sk: &Skeleton, refs: &[BoneRef]) -> Option<(f64, f64)> {
    let mut sum = (0.0, 0.0);
    let mut total = 0.0;
    for r in refs.iter().filter(|r| r.weight > 0.0) {
        let i = sk.bone_index(&r.bone)?;
        let (x, y) = sk.bones[i].setup_world.apply(r.x, r.y);
        sum.0 += x * r.weight;
        sum.1 += y * r.weight;
        total += r.weight;
    }
    (total > 1e-9).then(|| (sum.0 / total, sum.1 / total))
}

/// One influence on a bind-pose world point, ready to store.
fn influence(sk: &Skeleton, bone: &str, world: (f64, f64), weight: f64) -> Option<BoneRef> {
    let i = sk.bone_index(bone)?;
    let (x, y) = sk.bones[i].setup_world.inverse_point(world.0, world.1);
    Some(BoneRef { index: 0, bone: bone.to_string(), x: round_to(x, 4), y: round_to(y, 4), weight })
}

fn weight_sum(refs: &[BoneRef]) -> f64 {
    refs.iter().map(|r| r.weight.max(0.0)).sum()
}

/// Scale every vertex's weights to sum to 1 — Weights ▸ Normalize.
pub fn normalize_weights(att: &mut AttachmentData) -> usize {
    if !att.is_weighted() {
        return 0;
    }
    let mut groups = parse_weight_groups(att);
    let mut touched = 0;
    for refs in groups.iter_mut() {
        if refs.is_empty() {
            continue;
        }
        let total = weight_sum(refs);
        if total <= 1e-9 {
            for r in refs.iter_mut() {
                r.weight = 0.0;
            }
            refs[0].weight = 1.0;
        } else {
            for r in refs.iter_mut() {
                r.weight = round_to(r.weight.max(0.0) / total, 6);
            }
        }
        touched += 1;
    }
    write_weight_groups(att, &groups);
    touched
}

/// Keep the `max` heaviest influences per vertex — Weights ▸ Limit 4.
pub fn limit_weights(att: &mut AttachmentData, max: usize) -> usize {
    if !att.is_weighted() || max == 0 {
        return 0;
    }
    let mut groups = parse_weight_groups(att);
    let mut touched = 0;
    for refs in groups.iter_mut() {
        if refs.len() <= max {
            continue;
        }
        refs.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        refs.truncate(max);
        touched += 1;
    }
    if touched > 0 {
        write_weight_groups(att, &groups);
        normalize_weights(att);
    }
    touched
}

/// Blend every vertex's weights toward the average of its triangle neighbours.
/// Weights ▸ Smooth.
pub fn smooth_weights(sk: &Skeleton, att: &mut AttachmentData, iterations: usize) -> usize {
    if !att.is_weighted() || iterations == 0 {
        return 0;
    }
    let Some(triangles) = att.triangles.clone() else { return 0 };
    let groups = parse_weight_groups(att);
    let count = groups.len();
    if count == 0 {
        return 0;
    }
    let mut neighbours: Vec<Vec<usize>> = vec![Vec::new(); count];
    for t in triangles.chunks(3) {
        if t.len() < 3 {
            continue;
        }
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        if a.max(b).max(c) >= count {
            continue;
        }
        for (i, j) in [(a, b), (a, c), (b, c)] {
            neighbours[i].push(j);
            neighbours[j].push(i);
        }
    }
    let mut current = groups;
    let mut touched = 0;
    for _ in 0..iterations {
        let previous = current.clone();
        for v in 0..count {
            if neighbours[v].is_empty() {
                continue;
            }
            let Some(world) = bind_position(sk, &previous[v]) else { continue };
            // The vertex keeps its own weight twice, then averages its neighbours.
            let mut sums: std::collections::BTreeMap<String, f64> = std::collections::BTreeMap::new();
            for r in &previous[v] {
                *sums.entry(r.bone.clone()).or_default() += r.weight * 2.0;
            }
            for &n in &neighbours[v] {
                for r in &previous[n] {
                    *sums.entry(r.bone.clone()).or_default() += r.weight;
                }
            }
            let total: f64 = sums.values().sum();
            if total <= 1e-9 {
                continue;
            }
            current[v] = sums
                .into_iter()
                .filter(|(_, w)| *w / total > 0.001)
                .filter_map(|(bone, w)| influence(sk, &bone, world, round_to(w / total, 6)))
                .collect();
            touched += 1;
        }
    }
    if touched > 0 {
        write_weight_groups(att, &current);
    }
    touched
}

/// Drop the weights: keep the bind-pose positions as a plain mesh — Weights ▸ Clear.
pub fn unweight(sk: &Skeleton, slot: &str, att: &mut AttachmentData) -> bool {
    if !att.is_weighted() {
        return false;
    }
    let Some(slot_index) = sk.slot_index(slot) else { return false };
    let bone = sk.bones[sk.slots[slot_index].bone].setup_world;
    let groups = parse_weight_groups(att);
    let mut vertices = Vec::with_capacity(groups.len() * 2);
    for refs in &groups {
        let (wx, wy) = bind_position(sk, refs).unwrap_or((0.0, 0.0));
        let (lx, ly) = bone.inverse_point(wx, wy);
        vertices.push(round_to(lx, 4));
        vertices.push(round_to(ly, 4));
    }
    att.vertices = Some(vertices);
    att.bones = None;
    att.kind = Some(match att.kind() {
        AttachmentKind::Weightedlinkedmesh => AttachmentKind::Linkedmesh,
        _ => AttachmentKind::Mesh,
    });
    true
}

// --- authoring --------------------------------------------------------------

/// A fresh attachment of the requested kind, added to a slot and made its
/// attachment. Defaults are a 64×64 region at the slot's origin.
pub fn new_attachment(project: &mut Project, slot: &str, kind: AttachmentKind, name: &str) -> Option<String> {
    let skin_name = attachment_skin(project, slot, "").unwrap_or_else(|| project.editor.active_skin.clone());
    let existing: Vec<String> = project
        .skins
        .iter()
        .filter(|s| s.name == skin_name)
        .filter_map(|s| s.attachments.get(slot))
        .flat_map(|group| group.keys().cloned())
        .collect();
    let name = unique_name(existing.iter().map(|s| s.as_str()), name);
    let mut att = AttachmentData { kind: Some(kind), width: Some(64.0), height: Some(64.0), ..Default::default() };
    match kind {
        AttachmentKind::Mesh => region_to_mesh(&mut att),
        AttachmentKind::Path => region_to_path(&mut att),
        AttachmentKind::Boundingbox | AttachmentKind::Clipping => {
            region_to_mesh(&mut att);
            att.kind = Some(kind);
            att.uvs = None;
            att.triangles = None;
        }
        AttachmentKind::Point => {
            att.vertices = None;
            att.width = None;
            att.height = None;
        }
        _ => {}
    }
    set_attachment(project, &skin_name, slot, &name, att);
    if let Some(s) = project.slots.iter_mut().find(|s| s.name == slot) {
        s.attachment = Some(name.clone());
    }
    Some(name)
}

/// A bone hanging off `parent`, placed at the parent's tip with a default length.
pub fn add_child_bone(project: &mut Project, parent: &str, name: &str) -> String {
    let offset = project.bones.iter().find(|b| b.name == parent).map(|b| b.length()).unwrap_or(0.0);
    let name = unique_name(project.bones.iter().map(|b| b.name.as_str()), name);
    project.bones.push(BoneData {
        name: name.clone(),
        parent: Some(parent.to_string()),
        x: Some(round_to(offset, 4)),
        length: Some(30.0),
        ..Default::default()
    });
    name
}

// --- path editing -----------------------------------------------------------

pub fn path_editable(att: &AttachmentData) -> bool {
    att.kind() == AttachmentKind::Path && path_vertex_count(att) >= 2
}

pub fn path_vertex_count(att: &AttachmentData) -> usize {
    att.vertices.as_ref().map(|v| v.len() / 2).unwrap_or(0)
}

fn path_segment_count(att: &AttachmentData) -> usize {
    let count = path_vertex_count(att);
    if count == 0 {
        0
    } else if att.closed.unwrap_or(false) {
        count
    } else {
        count - 1
    }
}

/// Recompute every segment length. Used when the vertex list itself changes, where
/// the stored lengths have to shift with it.
fn sync_path_lengths(att: &mut AttachmentData) {
    let count = path_vertex_count(att);
    let segments = path_segment_count(att);
    let vertices = att.vertices.clone().unwrap_or_default();
    let lengths = att.lengths.get_or_insert_with(Vec::new);
    lengths.clear();
    for i in 0..segments {
        let a = i * 2;
        let b = ((i + 1) % count) * 2;
        lengths.push(segment_length(&vertices, a, b));
    }
}

fn segment_length(vertices: &[f64], a: usize, b: usize) -> f64 {
    round_to(((vertices[b] - vertices[a]).powi(2) + (vertices[b + 1] - vertices[a + 1]).powi(2)).sqrt(), 4)
}

/// Recompute only the segments touching a vertex, so hand-tuned lengths elsewhere
/// survive a drag.
fn refresh_path_segments(att: &mut AttachmentData, index: usize) {
    let count = path_vertex_count(att);
    let segments = path_segment_count(att);
    if count == 0 || segments == 0 {
        return;
    }
    let vertices = att.vertices.clone().unwrap_or_default();
    let mut touching = [index, if index == 0 { segments - 1 } else { index - 1 }];
    touching.sort_unstable();
    let lengths = att.lengths.get_or_insert_with(Vec::new);
    lengths.resize(segments, 0.0);
    for i in touching {
        if i < segments {
            let a = i * 2;
            let b = ((i + 1) % count) * 2;
            lengths[i] = segment_length(&vertices, a, b);
        }
    }
}

/// Rebuild a path's segment lengths from its points. Public so an editor that
/// wrote vertices or `closed` directly can restore the invariant.
pub fn normalize_path_lengths(att: &mut AttachmentData) {
    if att.kind() == AttachmentKind::Path {
        sync_path_lengths(att);
    }
}

pub fn move_path_vertex(mat: &Mat, att: &mut AttachmentData, index: usize, wx: f64, wy: f64) -> bool {
    if !path_editable(att) || index >= path_vertex_count(att) {
        return false;
    }
    let (lx, ly) = world_to_bone(mat, wx, wy);
    let Some(vertices) = att.vertices.as_mut() else { return false };
    vertices[index * 2] = round_to(lx, 4);
    vertices[index * 2 + 1] = round_to(ly, 4);
    refresh_path_segments(att, index);
    true
}

/// Append a vertex at a world point — what the mesh tool's Q key does on a path.
pub fn add_path_vertex(mat: &Mat, att: &mut AttachmentData, wx: f64, wy: f64) -> Option<usize> {
    if !path_editable(att) {
        return None;
    }
    let (lx, ly) = world_to_bone(mat, wx, wy);
    let vertices = att.vertices.as_mut()?;
    vertices.push(round_to(lx, 4));
    vertices.push(round_to(ly, 4));
    let index = vertices.len() / 2 - 1;
    sync_path_lengths(att);
    Some(index)
}

pub fn delete_path_vertex(att: &mut AttachmentData, index: usize) -> bool {
    if !path_editable(att) || path_vertex_count(att) <= 2 || index >= path_vertex_count(att) {
        return false;
    }
    let Some(vertices) = att.vertices.as_mut() else { return false };
    vertices.remove(index * 2 + 1);
    vertices.remove(index * 2);
    sync_path_lengths(att);
    true
}

pub fn set_path_closed(att: &mut AttachmentData, closed: bool) -> bool {
    if att.kind() != AttachmentKind::Path {
        return false;
    }
    if att.closed.unwrap_or(false) == closed {
        return false;
    }
    att.closed = Some(closed);
    sync_path_lengths(att);
    true
}

pub fn triangulate_mesh(att: &mut AttachmentData) -> usize {
    let count = mesh_vertex_count(att);
    if count < 3 {
        return 0;
    }
    let order: Vec<usize> = match &att.hull {
        Some(hull) if !hull.is_empty() => hull.iter().map(|i| *i as usize).filter(|i| *i < count).collect(),
        _ => (0..count).collect(),
    };
    let vertices = att.vertices.clone().unwrap_or_default();
    let points: Vec<f64> = order.iter().flat_map(|i| [vertices[i * 2], vertices[i * 2 + 1]]).collect();
    let triangles: Vec<u32> = triangulate_polygon(&points).into_iter().map(|i| order[i] as u32).collect();
    att.hull = Some(order.into_iter().map(|i| i as u32).collect());
    let n = triangles.len() / 3;
    att.triangles = Some(triangles);
    n
}

/// Ear clipping over a single closed polygon of flat x,y points.
pub fn triangulate_polygon(points: &[f64]) -> Vec<usize> {
    let n = points.len() / 2;
    if n < 3 {
        return Vec::new();
    }
    let mut idx: Vec<usize> = (0..n).collect();
    if signed_area(points, &idx) < 0.0 {
        idx.reverse();
    }
    let mut out = Vec::new();
    let mut guard = n * n;
    while idx.len() > 3 && guard > 0 {
        guard -= 1;
        let mut clipped = false;
        for i in 0..idx.len() {
            let a = idx[(i + idx.len() - 1) % idx.len()];
            let b = idx[i];
            let c = idx[(i + 1) % idx.len()];
            if !is_ear(points, &idx, a, b, c) {
                continue;
            }
            out.extend([a, b, c]);
            idx.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            // Non-simple polygon: keep what we managed to clip.
            return out;
        }
    }
    if idx.len() == 3 {
        out.extend([idx[0], idx[1], idx[2]]);
    }
    out
}

fn signed_area(points: &[f64], idx: &[usize]) -> f64 {
    let mut sum = 0.0;
    for i in 0..idx.len() {
        let j = (i + 1) % idx.len();
        sum += points[idx[i] * 2] * points[idx[j] * 2 + 1] - points[idx[j] * 2] * points[idx[i] * 2 + 1];
    }
    sum / 2.0
}

fn is_ear(points: &[f64], idx: &[usize], a: usize, b: usize, c: usize) -> bool {
    let (ax, ay) = (points[a * 2], points[a * 2 + 1]);
    let (bx, by) = (points[b * 2], points[b * 2 + 1]);
    let (cx, cy) = (points[c * 2], points[c * 2 + 1]);
    let cross = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
    if cross <= 0.0 {
        return false;
    }
    for &i in idx {
        if i == a || i == b || i == c {
            continue;
        }
        if point_in_triangle(points[i * 2], points[i * 2 + 1], ax, ay, bx, by, cx, cy) {
            return false;
        }
    }
    true
}

fn point_in_triangle(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> bool {
    let d1 = (px - bx) * (ay - by) - (ax - bx) * (py - by);
    let d2 = (px - cx) * (by - cy) - (bx - cx) * (py - cy);
    let d3 = (px - ax) * (cy - ay) - (cx - ax) * (py - ay);
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

// --- structural edits -------------------------------------------------------

pub fn move_draw_order(project: &mut Project, slot_name: &str, delta: i32) -> bool {
    let Some(i) = project.slots.iter().position(|s| s.name == slot_name) else { return false };
    let j = (i as i32 + delta).clamp(0, project.slots.len() as i32 - 1) as usize;
    if i == j {
        return false;
    }
    let slot = project.slots.remove(i);
    project.slots.insert(j, slot);
    true
}

/// Copy a bone, slot (with its attachments) or animation under a new name.
pub fn duplicate_object(project: &mut Project, kind: &str, name: &str) -> Option<String> {
    match kind {
        "bones" => {
            let src = project.bones.iter().find(|b| b.name == name)?.clone();
            let copy = unique_name(project.bones.iter().map(|b| b.name.as_str()), &format!("{name}2"));
            project.bones.push(BoneData { name: copy.clone(), ..src });
            Some(copy)
        }
        "slots" => {
            let i = project.slots.iter().position(|s| s.name == name)?;
            let copy = unique_name(project.slots.iter().map(|s| s.name.as_str()), &format!("{name}2"));
            let source = project.slots[i].clone();
            project.slots.insert(i + 1, SlotData { name: copy.clone(), ..source });
            for skin in project.skins.iter_mut() {
                if let Some(group) = skin.attachments.get(name) {
                    skin.attachments.insert(copy.clone(), group.clone());
                }
            }
            Some(copy)
        }
        "animations" => {
            let src = project.animations.get(name)?.clone();
            let copy = unique_name(project.animations.keys().map(|k| k.as_str()), &format!("{name}2"));
            project.animations.insert(copy.clone(), src);
            Some(copy)
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeshStats {
    pub bones: usize,
    pub slots: usize,
    pub animations: usize,
    pub attachments: usize,
    pub vertices: usize,
    pub triangles: usize,
    pub weighted: usize,
}

pub fn mesh_stats(project: &Project) -> MeshStats {
    let mut stats = MeshStats {
        bones: project.bones.len(),
        slots: project.slots.len(),
        animations: project.animations.len(),
        ..Default::default()
    };
    for skin in &project.skins {
        for group in skin.attachments.values() {
            for att in group.values() {
                stats.attachments += 1;
                if att.triangles.is_some() {
                    stats.triangles += att.triangles.as_ref().map(|t| t.len()).unwrap_or(0) / 3;
                    if att.is_weighted() {
                        stats.vertices += parse_weight_groups(att).len();
                        stats.weighted += 1;
                    } else {
                        stats.vertices += mesh_vertex_count(att);
                    }
                }
            }
        }
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AttachmentKind;

    #[test]
    fn demo_rig_is_complete_and_animates() {
        let p = demo_rig();
        let stats = mesh_stats(&p);
        assert_eq!(stats.bones, 12);
        assert_eq!(stats.slots, 11);
        assert_eq!(stats.attachments, 11);
        assert_eq!(stats.animations, 3);
        assert!(p.animations.contains_key("walk"));
        let mut sk = Skeleton::new(&p);
        sk.apply_animation("walk", 0.0);
        let a = sk.bones[sk.bone_index("legFront").unwrap()].mat;
        sk.apply_animation("walk", 0.25);
        let b = sk.bones[sk.bone_index("legFront").unwrap()].mat;
        assert!((a.c - b.c).abs() > 0.01, "the walk moves the leg");
        let geo = sk.attachment_geometries();
        assert_eq!(geo.len(), 11, "every slot has geometry");
    }

    #[test]
    fn region_to_mesh_bakes_the_region_transform() {
        let mut att = AttachmentData {
            kind: Some(AttachmentKind::Region),
            x: Some(10.0),
            y: Some(-5.0),
            width: Some(40.0),
            height: Some(20.0),
            rotation: Some(90.0),
            ..Default::default()
        };
        region_to_mesh(&mut att);
        assert_eq!(att.kind, Some(AttachmentKind::Mesh));
        assert_eq!(att.triangles.as_ref().unwrap().len(), 6, "two triangles");
        let v = att.vertices.as_ref().unwrap();
        assert_eq!(v.len(), 8);
        // Corner (-20,-10) rotated 90° about the region origin.
        assert!((v[0] - (10.0 + 10.0)).abs() < 1e-6 && (v[1] - (-5.0 - 20.0)).abs() < 1e-6, "{v:?}");
        assert!(att.x.is_none() && att.rotation.is_none(), "the region transform is consumed");
    }

    #[test]
    fn auto_bind_reskins_without_moving_the_mesh() {
        let mut p = demo_rig();
        let slot = Skeleton::new(&p).slot_index("torso").unwrap();
        let mut att = {
            let sk = Skeleton::new(&p);
            sk.attachment(slot).unwrap().1.clone()
        };
        region_to_mesh(&mut att);
        set_attachment(&mut p, "default", "torso", "torso", att);
        let mesh_world = {
            let sk = Skeleton::new(&p);
            sk.mesh_world_vertices(slot, sk.attachment(slot).unwrap().1)
        };

        let bound = auto_bind(&mut p, "torso", "torso", AutoBindOptions::default());
        assert_eq!(bound, 4, "four mesh vertices");
        let sk = Skeleton::new(&p);
        let (_, att) = sk.attachment(slot).unwrap();
        assert!(att.is_weighted());
        assert!(!att.bones.as_ref().unwrap().is_empty());
        let refs = parse_weight_groups(att);
        assert_eq!(refs.len(), 4);
        for group in &refs {
            let sum: f64 = group.iter().map(|r| r.weight).sum();
            assert!((sum - 1.0).abs() < 1e-4, "weights normalised: {group:?}");
            assert!(group.len() <= 4);
        }
        let after = sk.mesh_world_vertices(slot, att);
        assert_eq!(after.len(), mesh_world.len());
        for i in 0..after.len() {
            assert!((after[i] - mesh_world[i]).abs() < 0.05, "vertex {i}: {} vs {}", after[i], mesh_world[i]);
        }
    }

    #[test]
    fn the_weights_brush_paints_and_prunes() {
        let mut p = demo_rig();
        let sk = Skeleton::new(&p);
        let slot = sk.slot_index("torso").unwrap();
        let mut att = sk.attachment(slot).unwrap().1.clone();
        region_to_mesh(&mut att);
        set_attachment(&mut p, "default", "torso", "torso", att);
        assert_eq!(auto_bind(&mut p, "torso", "torso", AutoBindOptions::default()), 4);

        let sk = Skeleton::new(&p);
        let world = sk.mesh_world_vertices(slot, sk.attachment(slot).unwrap().1);
        let brush = Brush { bone: "head".into(), radius: 40.0, strength: 1.0, mode: BrushMode::Add };
        let touched = paint_weights(&mut p, "torso", "torso", world[0], world[1], &brush, None);
        assert!(touched >= 1, "the brush reached at least one vertex");
        let sk = Skeleton::new(&p);
        let weights = vertex_weights(sk.attachment(slot).unwrap().1, "head");
        assert!(weights.iter().any(|w| *w > 0.0), "head gained weight: {weights:?}");

        let remove = Brush { bone: "head".into(), radius: 60.0, strength: 1.0, mode: BrushMode::Remove };
        paint_weights(&mut p, "torso", "torso", world[0], world[1], &remove, None);
        let sk = Skeleton::new(&p);
        let weights = vertex_weights(sk.attachment(slot).unwrap().1, "head");
        assert!(weights.iter().all(|w| *w < 0.001), "removed again: {weights:?}");
    }

    #[test]
    fn mesh_editing_keeps_uvs_and_triangles_consistent() {
        let mut att = AttachmentData { vertices: Some(vec![0.0, 0.0, 10.0, 0.0, 10.0, 10.0]), uvs: Some(vec![0.0, 1.0, 1.0, 1.0, 1.0, 0.0]), ..Default::default() };
        assert!(mesh_editable(&att));
        assert_eq!(triangulate_mesh(&mut att), 1, "a triangle triangulates to itself");
        assert_eq!(att.triangles.as_ref().unwrap().len(), 3);

        let mat = Mat::default();
        let index = add_mesh_vertex(&mat, &mut att, 0.0, 5.0).unwrap();
        assert_eq!(index, 3);
        assert_eq!(att.uvs.as_ref().unwrap().len(), 8, "the new vertex gets a UV");
        assert!(move_mesh_vertex(&mat, &mut att, 3, 2.0, 6.0));
        assert_eq!(&att.vertices.as_ref().unwrap()[6..8], &[2.0, 6.0]);

        assert!(delete_mesh_vertex(&mut att, 0));
        assert_eq!(mesh_vertex_count(&att), 3);
        assert_eq!(att.uvs.as_ref().unwrap().len(), 6);
    }

    #[test]
    fn ear_clipping_triangulates_a_concave_polygon() {
        // An L shape: 6 vertices, must produce 4 triangles.
        let points = [0.0, 0.0, 4.0, 0.0, 4.0, 2.0, 2.0, 2.0, 2.0, 4.0, 0.0, 4.0];
        let tris = triangulate_polygon(&points);
        assert_eq!(tris.len(), 12, "4 triangles");
        let area: f64 = tris.chunks(3).map(|t| {
            let (x0, y0) = (points[t[0] * 2], points[t[0] * 2 + 1]);
            let (x1, y1) = (points[t[1] * 2], points[t[1] * 2 + 1]);
            let (x2, y2) = (points[t[2] * 2], points[t[2] * 2 + 1]);
            ((x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0)).abs() / 2.0
        }).sum();
        assert!((area - 12.0).abs() < 1e-9, "triangles cover the polygon: {area}");
        assert_eq!(triangulate_polygon(&[0.0, 0.0, 1.0, 1.0]).len(), 0, "too few points");
    }

    #[test]
    fn curve_modes_reshape_a_channel() {
        let mut keys = vec![
            AngleKey { time: 0.0, angle: 0.0, curve: None },
            AngleKey { time: 1.0, angle: 10.0, curve: None },
            AngleKey { time: 2.0, angle: 30.0, curve: None },
        ];
        assert_eq!(curve_mode(&mut keys, "angle", CurveMode::Flat), 2);
        assert_eq!(keys[0].curve, Some(Curve::Bezier(vec![0.3333, 0.0, 0.6667, 0.0])));
        assert_eq!(curve_mode(&mut keys, "angle", CurveMode::Stepped), 2);
        assert_eq!(keys[0].curve, Some(Curve::Stepped));
        assert_eq!(curve_mode(&mut keys, "angle", CurveMode::Linear), 2);
        assert_eq!(keys[0].curve, None);

        assert_eq!(curve_mode(&mut keys, "angle", CurveMode::Auto), 2);
        let Some(Curve::Bezier(auto)) = keys[0].curve.clone() else { panic!("auto curve: {:?}", keys[0].curve) };
        assert!((auto[0] - 0.3333).abs() < 1e-4 && (auto[2] - 0.6667).abs() < 1e-4);
        assert!(auto[1] > 0.0 && auto[3] > 0.0, "eases out then in: {auto:?}");
        assert!(auto[1] <= 4.0 && auto[3] <= 4.0);
    }

    #[test]
    fn keying_a_pose_writes_channels_for_every_target() {
        let mut p = demo_rig();
        let sample = {
            let mut sk = Skeleton::new(&p);
            sk.apply_animation("walk", 0.25);
            sample_pose(
                &sk,
                &["hip".into(), "legFront".into()],
                &["head".into()],
                &[(ConstraintKind::Ik, "nope".into())],
            )
        };
        let n = key_pose(&mut p, "idle", &sample, 0.5, None);
        assert_eq!(n, 2 * 4 + 2, "four channels per bone, two per slot");
        let channels = keys::animation_channels(&p.animations["idle"]);
        let labels: Vec<&str> = channels.iter().map(|c| c.label.as_str()).collect();
        for expected in ["hip · rotate", "hip · translate", "hip · scale", "hip · shear", "legFront · rotate", "head · attachment", "head · color"] {
            assert!(labels.contains(&expected), "{expected} missing from {labels:?}");
        }
        let rotate = channels.iter().find(|c| c.label == "hip · rotate").unwrap();
        assert_eq!(rotate.keys.time_at(rotate.keys.len() - 1), 0.5);
        assert_eq!(key_pose(&mut p, "missing", &sample, 0.0, None), 0, "unknown animation writes nothing");
    }

    #[test]
    fn structural_edits_rename_and_prune() {
        let mut p = demo_rig();
        assert!(move_draw_order(&mut p, "head", -1));
        assert_eq!(p.slots[5].name, "head");
        assert_eq!(p.slots[6].name, "hipSl");
        assert!(!move_draw_order(&mut p, "head", 0), "no movement, no change");

        let copy = duplicate_object(&mut p, "slots", "head").unwrap();
        assert_eq!(copy, "head2");
        assert!(project_has_attachment(&p, "head2"));
        assert_eq!(duplicate_object(&mut p, "animations", "walk").unwrap(), "walk2");
        assert_eq!(duplicate_object(&mut p, "bones", "torso").unwrap(), "torso2");
        assert!(duplicate_object(&mut p, "skins", "default").is_none());
        assert_eq!(unique_name(["a".to_string(), "a2".to_string()].iter().map(|s| s.as_str()), "a"), "a3");
    }

    fn project_has_attachment(p: &Project, slot: &str) -> bool {
        p.skins.iter().any(|s| s.attachments.contains_key(slot))
    }

    #[test]
    fn weight_tools_normalize_limit_smooth_and_clear() {
        // A triangle bound to two bones (b sits at the tip of a) with weights that do
        // not sum to 1. Each entry is (bone index, x, y, weight).
        let json = r#"{
          "bones":[{"name":"root"},{"name":"a","parent":"root","length":40},{"name":"b","parent":"a","x":40,"length":40}],
          "slots":[{"name":"s","bone":"a","attachment":"m"}],
          "skins":[{"name":"default","attachments":{"s":{"m":{"type":"weightedmesh","bones":["a","b"],
            "vertices":[2, 0,0,20,0.8, 1,-40,20,0.4,
                        2, 0,20,0,0.5, 1,-20,0,0.0,
                        2, 0,40,20,0.25, 1,0,20,0.25],
            "uvs":[0,0,1,0,0.5,1],"triangles":[0,1,2]}}}}],
          "animations":{}
        }"#;
        let mut p = Project::from_json_str(json).unwrap();
        p.normalize("t");
        let att = p.skin(None).and_then(|s| s.attachments.get("s")).and_then(|g| g.get("m")).cloned().unwrap();
        assert!(att.is_weighted());
        let sums = |att: &AttachmentData| parse_weight_groups(att).iter().map(|r| r.iter().map(|b| b.weight).sum::<f64>()).collect::<Vec<_>>();
        assert_eq!(sums(&att).len(), 3, "three vertices, three weight groups");
        assert!(sums(&att)[0] > 1.1, "the fixture starts out unnormalised");

        let mut att = att;
        assert_eq!(normalize_weights(&mut att), 3);
        for sum in sums(&att) {
            assert!((sum - 1.0).abs() < 1e-5, "every vertex sums to 1, got {sum}");
        }
        assert!((parse_weight_groups(&att)[0][0].weight - 0.666667).abs() < 1e-5);

        // Smoothing spreads influence: the middle vertex had none on b.
        let sk = Skeleton::new(&p);
        let before = parse_weight_groups(&att)[1].iter().find(|r| r.bone == "b").map(|r| r.weight).unwrap_or(0.0);
        assert_eq!(before, 0.0);
        assert!(smooth_weights(&sk, &mut att, 2) > 0);
        let groups = parse_weight_groups(&att);
        let after = groups[1].iter().find(|r| r.bone == "b").map(|r| r.weight).unwrap_or(0.0);
        assert!(after > 0.0, "smoothing gave the middle vertex some of b");
        for refs in &groups {
            assert!((refs.iter().map(|r| r.weight).sum::<f64>() - 1.0).abs() < 1e-5, "smoothing keeps weights normalised");
            let world = bind_position(&sk, refs).unwrap();
            for r in refs {
                let i = sk.bone_index(&r.bone).unwrap();
                let (x, y) = sk.bones[i].setup_world.apply(r.x, r.y);
                assert!((x - world.0).abs() < 1e-3 && (y - world.1).abs() < 1e-3, "each influence reproduces the bind point");
            }
        }

        // Limit to one influence: the heaviest bone carries the whole vertex and the
        // result is normalised again.
        assert_eq!(limit_weights(&mut att, 1), 3);
        let groups = parse_weight_groups(&att);
        for refs in &groups {
            assert_eq!(refs.len(), 1);
            assert!((refs[0].weight - 1.0).abs() < 1e-6);
            let world = bind_position(&sk, refs).unwrap();
            let i = sk.bone_index(&refs[0].bone).unwrap();
            let (x, y) = sk.bones[i].setup_world.apply(refs[0].x, refs[0].y);
            assert!((x - world.0).abs() < 1e-3 && (y - world.1).abs() < 1e-3, "the kept influence still sits on the vertex");
        }
        assert_eq!(limit_weights(&mut att, 4), 0, "nothing to limit");

        // Clear: the same shape as a plain mesh, positioned at the bind pose.
        let world: Vec<f64> = parse_weight_groups(&att).iter().flat_map(|refs| bind_position(&sk, refs).map(|(x, y)| [x, y])).flatten().collect();
        assert!(unweight(&sk, "s", &mut att));
        assert!(!att.is_weighted());
        assert!(att.bones.is_none());
        assert_eq!(att.kind(), AttachmentKind::Mesh);
        assert_eq!(mesh_vertex_count(&att), 3);
        assert_eq!(att.triangles.clone().unwrap(), vec![0, 1, 2]);
        assert_eq!(att.uvs.clone().unwrap().len(), 6, "uvs are untouched");
        // The plain mesh sits where the weighted one was bound, in the slot bone's space.
        let slot_bone = sk.bones[sk.slots[sk.slot_index("s").unwrap()].bone].setup_world;
        let flat = att.vertices.clone().unwrap();
        for v in 0..3 {
            let (wx, wy) = slot_bone.apply(flat[v * 2], flat[v * 2 + 1]);
            assert!((wx - world[v * 2]).abs() < 1e-3 && (wy - world[v * 2 + 1]).abs() < 1e-3, "vertex {v} keeps its bind position");
        }
        assert!(!unweight(&sk, "s", &mut att), "already a plain mesh");
    }

    #[test]
    fn attachments_and_child_bones_can_be_authored() {
        let mut p = Project::new("authored");
        p.bones.clear();
        p.slots.clear();
        p.skins.clear();
        p.bones.push(BoneData { name: "root".into(), length: Some(25.0), ..Default::default() });
        p.slots.push(SlotData { name: "s".into(), bone: "root".into(), ..Default::default() });
        p.skins.push(Skin { name: "default".into(), ..Default::default() });

        for (kind, expect_bones, expect_vertices) in [
            (AttachmentKind::Region, false, 0),
            (AttachmentKind::Mesh, false, 4),
            (AttachmentKind::Path, false, 4),
            (AttachmentKind::Boundingbox, false, 4),
            (AttachmentKind::Point, false, 0),
            (AttachmentKind::Clipping, false, 4),
        ] {
            let name = new_attachment(&mut p, "s", kind, "art").unwrap();
            let att = p.skin(None).unwrap().attachments["s"][&name].clone();
            assert_eq!(att.kind(), kind, "{kind:?} keeps its kind");
            assert_eq!(mesh_vertex_count(&att), expect_vertices, "{kind:?} vertex count");
            assert_eq!(att.bones.is_some(), expect_bones);
            if kind == AttachmentKind::Path {
                assert_eq!(att.closed, Some(true));
                assert_eq!(att.lengths.as_ref().map(|l| l.len()), Some(4), "closed quads have one length per point");
            }
            if matches!(kind, AttachmentKind::Boundingbox | AttachmentKind::Clipping) {
                assert!(att.uvs.is_none() && att.triangles.is_none(), "{kind:?} carries no triangles");
            }
        }
        assert_eq!(p.slots[0].attachment.as_deref(), Some("art6"), "the newest attachment is attached");
        assert_eq!(p.skin(None).unwrap().attachments["s"].len(), 6, "unique names");

        let child = add_child_bone(&mut p, "root", "arm");
        assert_eq!(child, "arm");
        let bone = p.bones.iter().find(|b| b.name == "arm").unwrap();
        assert_eq!(bone.parent.as_deref(), Some("root"));
        assert_eq!(bone.x, Some(25.0), "placed at the parent's tip");
        assert_eq!(bone.length, Some(30.0));
        assert_eq!(add_child_bone(&mut p, "arm", "arm"), "arm2");
    }

    #[test]
    fn path_vertices_edit_and_keep_their_lengths_in_step() {
        // A hand-written path: three points, two segments, one hand-tuned length.
        let mut att: AttachmentData = serde_json::from_str(
            r#"{"type":"path","vertices":[0,0,10,0,10,10],"lengths":[10,10],"closed":false}"#,
        )
        .unwrap();
        let mat = Mat::default();
        assert!(path_editable(&att));
        assert_eq!(path_vertex_count(&att), 3);

        // Moving a point refreshes only the touching segments.
        assert!(move_path_vertex(&mat, &mut att, 1, 20.0, 0.0));
        let lengths = att.lengths.clone().unwrap();
        assert_eq!(lengths, vec![20.0, round_to((10f64.powi(2) + 10f64.powi(2)).sqrt(), 4)]);
        assert_eq!(att.vertices.clone().unwrap()[2..4], [20.0, 0.0]);
        assert!(!move_path_vertex(&mat, &mut att, 9, 0.0, 0.0), "out of range");

        // Closing adds the closing segment, opening removes it again.
        assert!(set_path_closed(&mut att, true));
        assert_eq!(att.lengths.clone().unwrap().len(), 3, "a closed path has one length per point");
        assert!(!set_path_closed(&mut att, true), "no change, no edit");
        assert!(set_path_closed(&mut att, false));
        assert_eq!(att.lengths.clone().unwrap().len(), 2);

        // Adding and deleting keep vertices and lengths in step.
        assert_eq!(add_path_vertex(&mat, &mut att, 5.0, -5.0), Some(3));
        assert_eq!(path_vertex_count(&att), 4);
        assert_eq!(att.lengths.clone().unwrap().len(), 3);
        assert!(delete_path_vertex(&mut att, 3));
        assert_eq!(path_vertex_count(&att), 3);
        assert_eq!(att.lengths.clone().unwrap().len(), 2);
        assert!(delete_path_vertex(&mut att, 0));
        assert!(!delete_path_vertex(&mut att, 0), "two points is the floor");
        assert_eq!(path_vertex_count(&att), 2);

        // A non-path attachment is left alone.
        let mut region: AttachmentData = serde_json::from_str(r#"{"x":1,"y":2,"width":4,"height":4}"#).unwrap();
        assert!(!path_editable(&region));
        assert_eq!(add_path_vertex(&mat, &mut region, 0.0, 0.0), None);
        assert!(!delete_path_vertex(&mut region, 0));
        assert!(!set_path_closed(&mut region, true));
    }
}
