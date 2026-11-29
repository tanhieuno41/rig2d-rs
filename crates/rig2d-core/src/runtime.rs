//! Pose evaluation: bone world transforms, constraint solving, attachment geometry.
//!
//! Pure math over a borrowed [`Project`]; no filesystem, no GUI. The solver
//! behaviour mirrors the reference implementation documented in the JS engine
//! (`rig2d/src/runtime.ts` equivalent), and the differential test in
//! `tests/golden.rs` pins the two together.
use std::collections::{BTreeMap, HashMap};

use crate::color::parse_color;
use crate::curve::{eval_bool, eval_color, eval_deform, eval_f64, eval_name, eval_two_color, BoolProp, DeformProp, EventKey, F64Prop, NameKey, SlotOffset};
use crate::model::{AttachmentData, AttachmentKind, Project};

pub const RAD: f64 = std::f64::consts::PI / 180.0;
pub const DEG: f64 = 180.0 / std::f64::consts::PI;

pub fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Wrap to (-pi, pi].
pub fn shortest(rad: f64) -> f64 {
    let mut r = rad;
    while r > std::f64::consts::PI {
        r -= 2.0 * std::f64::consts::PI;
    }
    while r < -std::f64::consts::PI {
        r += 2.0 * std::f64::consts::PI;
    }
    r
}

/// Local bone pose: the animated values before hierarchy composition.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub rotation: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub shear_x: f64,
    pub shear_y: f64,
}

impl Pose {
    fn from_data(data: &crate::model::BoneData) -> Self {
        Self {
            x: data.x(),
            y: data.y(),
            rotation: data.rotation(),
            scale_x: data.scale_x(),
            scale_y: data.scale_y(),
            shear_x: data.shear_x(),
            shear_y: data.shear_y(),
        }
    }
}

/// 2D affine transform: local point (u, v) maps to `(a·u + b·v + world_x, c·u + d·v + world_y)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub world_x: f64,
    pub world_y: f64,
}

impl Default for Mat {
    fn default() -> Self {
        Self { a: 1.0, b: 0.0, c: 0.0, d: 1.0, world_x: 0.0, world_y: 0.0 }
    }
}

impl Mat {
    /// Angle of the local +X axis in world space.
    pub fn world_angle(&self) -> f64 {
        self.c.atan2(self.a)
    }

    pub fn apply(&self, u: f64, v: f64) -> (f64, f64) {
        (self.a * u + self.b * v + self.world_x, self.c * u + self.d * v + self.world_y)
    }

    /// Inverse transform of a world point (used to place things in a parent's space).
    pub fn inverse_point(&self, x: f64, y: f64) -> (f64, f64) {
        let det = self.a * self.d - self.b * self.c;
        let det = if det == 0.0 { 1e-9 } else { det };
        let dx = x - self.world_x;
        let dy = y - self.world_y;
        ((dx * self.d - dy * self.b) / det, (dy * self.a - dx * self.c) / det)
    }
}

#[derive(Clone, Debug)]
pub struct Bone {
    pub index: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub length: f64,
    pub setup: Pose,
    pub pose: Pose,
    pub mat: Mat,
    pub setup_world: Mat,
}

impl Bone {
    pub fn world_x(&self) -> f64 {
        self.mat.world_x
    }
    pub fn world_y(&self) -> f64 {
        self.mat.world_y
    }
    pub fn world_angle(&self) -> f64 {
        self.mat.world_angle()
    }
    /// Tip position, i.e. `world` + length along the local +X axis.
    pub fn tip(&self) -> (f64, f64) {
        self.mat.apply(self.length, 0.0)
    }
}

/// Persistent state of the physics solver: one entry per constraint, because the
/// integrator needs the previous step's offsets and velocities. Keep one per
/// playback session; [`PhysicsState::reset`] re-seeds from the animated pose.
#[derive(Clone, Debug, Default)]
pub struct PhysicsState {
    constraints: HashMap<String, PhysicsRuntime>,
}

/// The per-constraint integrator state — the field set of the reference runtime's
/// `PhysicsConstraint`.
#[derive(Clone, Copy, Debug, Default)]
struct PhysicsRuntime {
    remaining: f64,
    ux: f64,
    uy: f64,
    cx: f64,
    cy: f64,
    tx: f64,
    ty: f64,
    x_offset: f64,
    x_velocity: f64,
    y_offset: f64,
    y_velocity: f64,
    rotate_offset: f64,
    rotate_velocity: f64,
    scale_offset: f64,
    scale_velocity: f64,
    /// False until the first step seeds the offsets from the animated pose.
    seeded: bool,
}

impl PhysicsState {
    /// Forget the simulation: the next step re-seeds from the animated pose.
    pub fn reset(&mut self) {
        self.constraints.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.constraints.is_empty()
    }
}

/// World scale along a bone's local +X axis (`Bone.getWorldScaleX`).
fn world_scale_x(mat: &Mat) -> f64 {
    (mat.a * mat.a + mat.c * mat.c).sqrt()
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub index: usize,
    pub data_index: usize,
    pub bone: usize,
    pub setup_attachment: Option<String>,
    pub setup_color: [f64; 4],
    pub setup_dark: Option<[f64; 4]>,
    pub attachment_name: Option<String>,
    pub color: [f64; 4],
    pub dark: Option<[f64; 4]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConstraintKind {
    Ik,
    Transform,
    Path,
}

/// Values a constraint timeline may override on a given frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct LiveMix {
    pub mix: Option<f64>,
    pub softness: Option<f64>,
    pub bend_positive: Option<bool>,
    pub compress: Option<f64>,
    pub stretch: Option<f64>,
    pub rotate_mix: Option<f64>,
    pub translate_mix: Option<f64>,
    pub scale_mix: Option<f64>,
    pub shear_mix: Option<f64>,
    pub position: Option<f64>,
    pub spacing: Option<f64>,
    pub rotation: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Constraint {
    pub kind: ConstraintKind,
    pub name: String,
    pub data_index: usize,
    pub order: i32,
    pub seq: usize,
    pub bones: Vec<usize>,
    pub target: Option<usize>,
    /// Path constraints target a slot instead of a bone.
    pub slot: Option<usize>,
    pub live: LiveMix,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum CacheItem {
    Bone(usize),
    Constraint(usize),
}

/// Attachment geometry ready for a renderer: everything is resolved to world space.
#[derive(Clone, Debug, PartialEq)]
pub enum AttachmentGeometry {
    Region {
        slot: usize,
        name: String,
        path: String,
        color: [f64; 4],
        matrix: Mat,
        width: f64,
        height: f64,
    },
    Mesh {
        slot: usize,
        name: String,
        path: String,
        color: [f64; 4],
        kind: AttachmentKind,
        world: Vec<f64>,
        uvs: Vec<f64>,
        triangles: Vec<u32>,
    },
    Outline {
        slot: usize,
        name: String,
        color: [f64; 4],
        kind: AttachmentKind,
        world: Vec<f64>,
    },
    Point {
        slot: usize,
        name: String,
        color: [f64; 4],
        world: [f64; 2],
        rotation: f64,
    },
    Missing {
        slot: usize,
        name: String,
    },
}

impl AttachmentGeometry {
    pub fn slot(&self) -> usize {
        match self {
            AttachmentGeometry::Region { slot, .. }
            | AttachmentGeometry::Mesh { slot, .. }
            | AttachmentGeometry::Outline { slot, .. }
            | AttachmentGeometry::Point { slot, .. }
            | AttachmentGeometry::Missing { slot, .. } => *slot,
        }
    }
    pub fn name(&self) -> &str {
        match self {
            AttachmentGeometry::Region { name, .. }
            | AttachmentGeometry::Mesh { name, .. }
            | AttachmentGeometry::Outline { name, .. }
            | AttachmentGeometry::Point { name, .. }
            | AttachmentGeometry::Missing { name, .. } => name,
        }
    }

    /// Attachment colour, already resolved against the slot's colour.
    pub fn color(&self) -> [f64; 4] {
        match self {
            AttachmentGeometry::Region { color, .. }
            | AttachmentGeometry::Mesh { color, .. }
            | AttachmentGeometry::Outline { color, .. }
            | AttachmentGeometry::Point { color, .. } => *color,
            AttachmentGeometry::Missing { .. } => [1.0, 1.0, 1.0, 1.0],
        }
    }

    /// The `type` string the file format uses, so tooling can report it back.
    pub fn type_name(&self) -> &'static str {        match self {
            AttachmentGeometry::Region { .. } => "region",
            AttachmentGeometry::Mesh { kind, .. } => match kind {
                AttachmentKind::Weightedmesh | AttachmentKind::Weightedlinkedmesh => "weightedmesh",
                _ => "mesh",
            },
            AttachmentGeometry::Outline { kind, .. } => match kind {
                AttachmentKind::Boundingbox => "boundingbox",
                AttachmentKind::Path => "path",
                _ => "clipping",
            },
            AttachmentGeometry::Point { .. } => "point",
            AttachmentGeometry::Missing { .. } => "missing",
        }
    }
}

pub struct Skeleton<'a> {
    pub project: &'a Project,
    pub fps: f64,
    pub bones: Vec<Bone>,
    pub slots: Vec<Slot>,
    pub constraints: Vec<Constraint>,
    /// Topological bone order (parents before children) — what a file is required
    /// to be, but repaired here so a hand-edited file cannot crash the engine.
    pub order: Vec<usize>,
    cache: Vec<CacheItem>,
    bone_by_name: HashMap<String, usize>,
    slot_by_name: HashMap<String, usize>,
    resolved: HashMap<(usize, String), AttachmentData>,
    pub deform: BTreeMap<String, BTreeMap<String, Vec<f64>>>,
    pub draw_order_offsets: Option<Vec<SlotOffset>>,
    pub events: Vec<EventKey>,
}

impl<'a> Skeleton<'a> {
    pub fn new(project: &'a Project) -> Self {
        let mut bones: Vec<Bone> = project
            .bones
            .iter()
            .enumerate()
            .map(|(index, data)| Bone {
                index,
                parent: None,
                children: Vec::new(),
                length: data.length(),
                setup: Pose::from_data(data),
                pose: Pose::from_data(data),
                mat: Mat::default(),
                setup_world: Mat::default(),
            })
            .collect();
        let bone_by_name: HashMap<String, usize> =
            project.bones.iter().enumerate().map(|(i, b)| (b.name.clone(), i)).collect();
        for (i, data) in project.bones.iter().enumerate() {
            if let Some(parent) = data.parent.as_ref().and_then(|p| bone_by_name.get(p)).copied() {
                bones[i].parent = Some(parent);
                bones[parent].children.push(i);
            }
        }
        let order = topo_order(&bones);

        let slots: Vec<Slot> = project
            .slots
            .iter()
            .enumerate()
            .map(|(index, data)| {
                let bone = bone_by_name.get(&data.bone).copied().unwrap_or(0);
                let color = parse_color(data.color.as_deref());
                let dark = data.dark.as_deref().map(|c| parse_color(Some(c)));
                Slot {
                    index,
                    data_index: index,
                    bone,
                    setup_attachment: data.attachment.clone(),
                    setup_color: color,
                    setup_dark: dark,
                    attachment_name: data.attachment.clone(),
                    color,
                    dark,
                }
            })
            .collect();
        let slot_by_name: HashMap<String, usize> =
            project.slots.iter().enumerate().map(|(i, s)| (s.name.clone(), i)).collect();

        let mut constraints: Vec<Constraint> = Vec::new();
        let mut seq = 0usize;
        let mut push = |kind: ConstraintKind, name: &str, data_index: usize, order: i32, bones_named: &[String], target: Option<&str>, slot: Option<usize>| {
            let bones = bones_named.iter().filter_map(|n| bone_by_name.get(n).copied()).collect();
            let target = target.and_then(|t| bone_by_name.get(t).copied());
            constraints.push(Constraint { kind, name: name.to_string(), data_index, order, seq, bones, target, slot, live: LiveMix::default() });
            seq += 1;
        };
        for (i, c) in project.ik.iter().enumerate() {
            push(ConstraintKind::Ik, &c.name, i, c.order.unwrap_or(0), &c.bones, Some(&c.target), None);
        }
        for (i, c) in project.transform.iter().enumerate() {
            push(ConstraintKind::Transform, &c.name, i, c.order.unwrap_or(0), &c.bones, Some(&c.target), None);
        }
        for (i, c) in project.path.iter().enumerate() {
            let slot = slot_by_name.get(&c.target).copied();
            push(ConstraintKind::Path, &c.name, i, c.order.unwrap_or(0), &c.bones, None, slot);
        }

        // Bones first, then constraints, stable by `order` — the documented ordering.
        let mut cache: Vec<(i32, usize, CacheItem)> = Vec::new();
        for (n, &b) in order.iter().enumerate() {
            cache.push((project.bones[b].order.unwrap_or(0), n, CacheItem::Bone(b)));
        }
        for c in &constraints {
            cache.push((c.order, order.len() + c.seq, CacheItem::Constraint(c.seq)));
        }
        cache.sort_by_key(|(order, tie, _)| (*order, *tie));
        let cache = cache.into_iter().map(|(_, _, item)| item).collect();

        let mut sk = Self {
            project,
            fps: project.skeleton.fps(),
            bones,
            slots,
            constraints,
            order,
            cache,
            bone_by_name,
            slot_by_name,
            resolved: HashMap::new(),
            deform: BTreeMap::new(),
            draw_order_offsets: None,
            events: Vec::new(),
        };
        sk.resolve_linked_meshes();
        sk.set_to_setup_pose();
        // Setup poses come from the bone hierarchy alone: constraints read
        // `setup_world` to compute their relative offsets, so they must not run first.
        sk.update_bones_only();
        for b in &mut sk.bones {
            b.setup_world = b.mat;
        }
        sk.update_world_transform();
        sk
    }

    pub fn bone_index(&self, name: &str) -> Option<usize> {
        self.bone_by_name.get(name).copied()
    }

    pub fn slot_index(&self, name: &str) -> Option<usize> {
        self.slot_by_name.get(name).copied()
    }

    /// A linked mesh borrows geometry from its parent and keeps its own identity.
    /// Resolved once, following the same skin-chain lookup the format specifies.
    fn resolve_linked_meshes(&mut self) {
        let mut cache: HashMap<(usize, String), AttachmentData> = HashMap::new();
        for slot in &self.slots {
            let slot_name = &self.project.slots[slot.data_index].name;
            let names: Vec<String> = self
                .project
                .skin_chain()
                .iter()
                .filter_map(|s| s.attachments.get(slot_name))
                .flat_map(|group| group.keys().cloned())
                .collect();
            for name in names {
                let Some(raw) = self.raw_attachment(slot.index, &name) else { continue };
                if raw.kind() != AttachmentKind::Linkedmesh {
                    continue;
                }
                let mut current = raw.clone();
                for _ in 0..8 {
                    if current.kind() != AttachmentKind::Linkedmesh {
                        break;
                    }
                    let parent_name = current.parent.clone().unwrap_or_default();
                    let named_skin = current.skin.clone();
                    let mut groups: Vec<&crate::model::Skin> = Vec::new();
                    if let Some(skin_name) = named_skin.as_deref() {
                        if let Some(s) = self.project.skins.iter().find(|s| s.name == skin_name) {
                            groups.push(s);
                        }
                    }
                    groups.extend(self.project.skin_chain());
                    let parent = groups
                        .iter()
                        .find_map(|s| s.attachments.get(slot_name).and_then(|g| g.get(&parent_name)))
                        .cloned();
                    let Some(parent) = parent else { break };
                    let mut merged = parent.clone();
                    merged.kind = Some(parent.kind());
                    merged.name = current.name.clone();
                    merged.path = current.path.clone().or(parent.path.clone());
                    merged.color = current.color.clone();
                    merged.deform = current.deform;
                    merged.width = current.width.or(parent.width);
                    merged.height = current.height.or(parent.height);
                    merged.parent = current.parent.clone();
                    merged.skin = current.skin.clone();
                    current = merged;
                }
                cache.insert((slot.index, name), current);
            }
        }
        self.resolved = cache;
    }

    fn raw_attachment(&self, slot: usize, name: &str) -> Option<&AttachmentData> {
        let slot_name = &self.project.slots[self.slots[slot].data_index].name;
        self.project
            .skin_chain()
            .iter()
            .find_map(|s| s.attachments.get(slot_name).and_then(|g| g.get(name)))
    }

    /// The attachment a slot currently shows, after linked-mesh resolution.
    pub fn attachment(&self, slot: usize) -> Option<(String, &AttachmentData)> {
        let name = self.slots[slot].attachment_name.clone()?;
        if let Some(att) = self.resolved.get(&(slot, name.clone())) {
            return Some((name, att));
        }
        self.raw_attachment(slot, &name).map(|att| (name, att))
    }

    /// Deform keys are authored per attachment name; the slot's current name is it.
    pub fn attachment_name_of(&self, slot: usize) -> Option<&str> {
        self.slots[slot].attachment_name.as_deref()
    }

    /// The logical vertex count of a mesh-like attachment: the uv count when the
    /// uvs are present, since that is what the editor, the runtimes and the wire
    /// all agree on. A project whose `vertices` array is longer (an older export
    /// that carried interior vertices) is trimmed to it.
    pub fn vertex_count(att: &AttachmentData) -> usize {
        if att.is_weighted() {
            let groups = att.vertices.clone().unwrap_or_default();
            let mut count = 0usize;
            let mut i = 0usize;
            while i < groups.len() {
                let n = groups[i].max(0.0) as usize;
                i += 1 + n * 4;
                count += 1;
            }
            return count;
        }
        let uv = att.uvs.as_ref().map(|u| u.len() / 2).unwrap_or(0);
        let flat = att.vertices.as_ref().map(|v| v.len() / 2).unwrap_or(0);
        if uv > 0 {
            uv
        } else {
            flat
        }
    }

    pub fn deform_for(&self, slot: usize, att: &AttachmentData) -> Option<&Vec<f64>> {
        if att.deform == Some(false) {
            return None;
        }
        let name = self.slots[slot].attachment_name.as_ref()?;
        let slot_name = &self.project.slots[self.slots[slot].data_index].name;
        self.deform.get(slot_name).and_then(|m| m.get(name))
    }

    pub fn set_to_setup_pose(&mut self) {
        for b in &mut self.bones {
            b.pose = b.setup;
        }
        for s in &mut self.slots {
            s.attachment_name = s.setup_attachment.clone();
            s.color = s.setup_color;
            s.dark = s.setup_dark;
        }
        for c in &mut self.constraints {
            c.live = LiveMix::default();
        }
        self.deform.clear();
        self.draw_order_offsets = None;
        self.events.clear();
    }

    pub fn update_world_transform(&mut self) {
        for i in 0..self.cache.len() {
            match self.cache[i] {
                CacheItem::Bone(b) => self.compute_world(b),
                CacheItem::Constraint(seq) => {
                    let kind = self.constraints[seq].kind;
                    match kind {
                        ConstraintKind::Ik => self.apply_ik(seq),
                        ConstraintKind::Transform => self.apply_transform(seq),
                        ConstraintKind::Path => self.apply_path(seq),
                    }
                }
            }
        }
    }

    /// Bone hierarchy only, no constraints — used to capture the setup pose.
    pub fn update_bones_only(&mut self) {
        for i in 0..self.order.len() {
            let bone = self.order[i];
            self.compute_world(bone);
        }
    }

    pub fn compute_world(&mut self, bone: usize) {
        let (rotation, shear_x, shear_y, scale_x, scale_y, x, y) = {
            let p = &self.bones[bone].pose;
            (p.rotation, p.shear_x, p.shear_y, p.scale_x, p.scale_y, p.x, p.y)
        };
        let rot_y = (rotation + 90.0 + shear_y) * RAD;
        let rot_x = (rotation + shear_x) * RAD;
        let la = rot_x.cos() * scale_x;
        let lb = rot_y.cos() * scale_y;
        let lc = rot_x.sin() * scale_x;
        let ld = rot_y.sin() * scale_y;
        let parent = self.bones[bone].parent;
        let mat = match parent {
            Some(pi) => {
                let pm = self.bones[pi].mat;
                Mat {
                    a: pm.a * la + pm.b * lc,
                    b: pm.a * lb + pm.b * ld,
                    c: pm.c * la + pm.d * lc,
                    d: pm.c * lb + pm.d * ld,
                    world_x: pm.a * x + pm.b * y + pm.world_x,
                    world_y: pm.c * x + pm.d * y + pm.world_y,
                }
            }
            None => Mat { a: la, b: lb, c: lc, d: ld, world_x: x, world_y: y },
        };
        self.bones[bone].mat = mat;
    }

    /// Recompute a bone and everything hanging off it (constraints change the hierarchy).
    pub fn update_from(&mut self, bone: usize) {
        self.compute_world(bone);
        let children = self.bones[bone].children.clone();
        for child in children {
            self.update_from(child);
        }
    }

    // --- physics ------------------------------------------------------------
    /// Advance every physics constraint by `dt` seconds. Call right after
    /// `apply_animation`: the animated pose is what the constraint carries inertia
    /// from and what `mix` blends back to.
    ///
    /// This is a faithful port of the reference runtime's `PhysicsConstraint.update`
    /// (`Physics.update` case): the same fixed `step`, `limit`, `inertia`,
    /// `strength`, `damping`, `mass`, `wind` and `gravity` math, so a rig simulated
    /// here moves like it does in Spine. See `THIRD_PARTY_LICENSES.md`.
    pub fn step_physics(&mut self, state: &mut PhysicsState, dt: f64) {
        if dt <= 0.0 || self.project.physics.is_empty() {
            return;
        }
        // Constraints run in `order`, then in setup order.
        let mut sequence: Vec<usize> = (0..self.project.physics.len()).collect();
        sequence.sort_by_key(|&i| (self.project.physics[i].order.unwrap_or(0), i));
        for &i in &sequence {
            let data = self.project.physics[i].clone();
            self.step_physics_one(state, &data, dt);
        }
    }

    fn step_physics_one(&mut self, state: &mut PhysicsState, data: &crate::model::PhysicsData, dt: f64) {
        let mix = data.mix.unwrap_or(1.0);
        if mix == 0.0 {
            return;
        }
        let Some(bone_name) = data.bone.clone() else { return };
        let Some(b) = self.bone_index(&bone_name) else { return };

        // Which channels the constraint drives (a channel is off when its weight is 0).
        let w_x = data.x.unwrap_or(0.0) > 0.0;
        let w_y = data.y.unwrap_or(0.0) > 0.0;
        let w_rotate = data.rotate.unwrap_or(0.0) > 0.0 || data.shear_x.unwrap_or(0.0) > 0.0;
        let w_scale = data.scale_x.unwrap_or(0.0) > 0.0;

        let l = self.bones[b].length;
        let f = self.project.skeleton.reference_scale();
        let scale: f64 = 1.0; // skeleton.scaleX == scaleY == 1

        let bx = self.bones[b].mat.world_x;
        let by = self.bones[b].mat.world_y;

        let e = state.constraints.entry(data.name.clone()).or_default();
        e.remaining += dt;

        // Seed on the first step: the reference sets `reset = false` and only records
        // the bone position, so a cold start never jumps.
        if !e.seeded {
            e.seeded = true;
            e.ux = bx;
            e.uy = by;
            e.cx = bx;
            e.cy = by;
            e.tx = l * self.bones[b].mat.a;
            e.ty = l * self.bones[b].mat.c;
            return;
        }

        let inertia = data.inertia.unwrap_or(1.0);
        let strength = data.strength.unwrap_or(100.0);
        let damping = data.damping.unwrap_or(1.0);
        let mass_inverse = 1.0 / data.mass.unwrap_or(1.0);
        let wind = data.wind.unwrap_or(0.0);
        let gravity = data.gravity.unwrap_or(0.0);
        let limit = data.limit.unwrap_or(5000.0);
        let step = 1.0 / (data.fps.unwrap_or(60).max(1)) as f64;
        let w_xv = data.x.unwrap_or(0.0);
        let w_yv = data.y.unwrap_or(0.0);
        let w_rotv = data.rotate.unwrap_or(0.0);
        let w_shearv = data.shear_x.unwrap_or(0.0);
        let w_scalev = data.scale_x.unwrap_or(0.0);

        let mut qx = limit * dt * scale.abs();
        let qy = qx * scale.abs();
        qx *= scale.abs();

        // One shared `a` and `d`, mirroring the reference's single locals.
        let mut a = e.remaining;
        let mut d = -1.0f64;

        if w_x || w_y {
            if w_x {
                let u = (e.ux - bx) * inertia;
                e.x_offset += clamp(u, -qx, qx);
                e.ux = bx;
            }
            if w_y {
                let u = (e.uy - by) * inertia;
                e.y_offset += clamp(u, -qy, qy);
                e.uy = by;
            }
            if a >= step {
                d = damping.powf(60.0 * step);
                let m = mass_inverse * step;
                let w = wind * f * scale;
                let g = gravity * f * scale;
                loop {
                    if w_x {
                        e.x_velocity += (w - e.x_offset * strength) * m;
                        e.x_offset += e.x_velocity * step;
                        e.x_velocity *= d;
                    }
                    if w_y {
                        e.y_velocity -= (g + e.y_offset * strength) * m;
                        e.y_offset += e.y_velocity * step;
                        e.y_velocity *= d;
                    }
                    a -= step;
                    if a < step {
                        break;
                    }
                }
            }
            self.bones[b].mat.world_x += e.x_offset * mix * w_xv;
            self.bones[b].mat.world_y += e.y_offset * mix * w_yv;
        }

        if w_rotate || w_scale {
            let ca = self.bones[b].mat.c.atan2(self.bones[b].mat.a);
            let mut c = ca.cos();
            let mut s = ca.sin();
            let mut mr = 0.0;
            let dx = clamp(e.cx - self.bones[b].mat.world_x, -qx, qx);
            let dy = clamp(e.cy - self.bones[b].mat.world_y, -qy, qy);
            if w_rotate {
                mr = (w_rotv + w_shearv) * mix;
                let mut r = (dy + e.ty).atan2(dx + e.tx) - ca - e.rotate_offset * mr;
                r -= (r * (1.0 / std::f64::consts::TAU) - 0.5).ceil() * std::f64::consts::TAU;
                e.rotate_offset += r * inertia;
                let r2 = e.rotate_offset * mr + ca;
                c = r2.cos();
                s = r2.sin();
                if w_scale {
                    let rr = l * world_scale_x(&self.bones[b].mat);
                    if rr > 0.0 {
                        e.scale_offset += (dx * c + dy * s) * inertia / rr;
                    }
                }
            } else {
                let rr = l * world_scale_x(&self.bones[b].mat);
                if rr > 0.0 {
                    e.scale_offset += (dx * c + dy * s) * inertia / rr;
                }
            }
            a = e.remaining;
            if a >= step {
                if d == -1.0 {
                    d = damping.powf(60.0 * step);
                }
                let m = mass_inverse * step;
                let w = wind;
                let g = gravity;
                let h = l / f;
                loop {
                    a -= step;
                    if w_scale {
                        e.scale_velocity += (w * c - g * s - e.scale_offset * strength) * m;
                        e.scale_offset += e.scale_velocity * step;
                        e.scale_velocity *= d;
                    }
                    if w_rotate {
                        e.rotate_velocity -= ((w * s + g * c) * h + e.rotate_offset * strength) * m;
                        e.rotate_offset += e.rotate_velocity * step;
                        e.rotate_velocity *= d;
                        if a < step {
                            break;
                        }
                        let r = e.rotate_offset * mr + ca;
                        c = r.cos();
                        s = r.sin();
                    } else if a < step {
                        break;
                    }
                }
            }
        }
        e.remaining = a;
        e.cx = self.bones[b].mat.world_x;
        e.cy = self.bones[b].mat.world_y;

        // Apply the accumulated rotate/shear/scale offsets to the world matrix.
        if w_rotate {
            let o = e.rotate_offset * mix;
            if w_shearv > 0.0 {
                let mut r = 0.0;
                if w_rotv > 0.0 {
                    r = o * w_rotv;
                    let (s, c) = r.sin_cos();
                    let a = self.bones[b].mat.b;
                    self.bones[b].mat.b = c * a - s * self.bones[b].mat.d;
                    self.bones[b].mat.d = s * a + c * self.bones[b].mat.d;
                }
                r += o * w_shearv;
                let (s, c) = r.sin_cos();
                let a = self.bones[b].mat.a;
                self.bones[b].mat.a = c * a - s * self.bones[b].mat.c;
                self.bones[b].mat.c = s * a + c * self.bones[b].mat.c;
            } else {
                let o = o * w_rotv;
                let (s, c) = o.sin_cos();
                let a = self.bones[b].mat.a;
                self.bones[b].mat.a = c * a - s * self.bones[b].mat.c;
                self.bones[b].mat.c = s * a + c * self.bones[b].mat.c;
                let a = self.bones[b].mat.b;
                self.bones[b].mat.b = c * a - s * self.bones[b].mat.d;
                self.bones[b].mat.d = s * a + c * self.bones[b].mat.d;
            }
        }
        if w_scale {
            let s = 1.0 + e.scale_offset * mix * w_scalev;
            self.bones[b].mat.a *= s;
            self.bones[b].mat.c *= s;
        }
        e.tx = l * self.bones[b].mat.a;
        e.ty = l * self.bones[b].mat.c;

        self.apply_world_to_pose(b);
        self.update_from(b);
    }

    /// Derive a bone's local pose from its (modified) world matrix — the reference
    /// runtime's `Bone.updateAppliedTransform`.
    fn apply_world_to_pose(&mut self, bone: usize) {
        let m = self.bones[bone].mat;
        let parent = self.bones[bone].parent;
        let (x, y, rotation, mut scale_x, scale_y, shear_x, shear_y);
        match parent {
            None => {
                let p = self.bones[bone].pose;
                x = m.world_x;
                y = m.world_y;
                rotation = p.rotation;
                scale_x = p.scale_x;
                scale_y = p.scale_y;
                shear_x = p.shear_x;
                shear_y = p.shear_y;
            }
            Some(pi) => {
                let pm = self.bones[pi].mat;
                let det = pm.a * pm.d - pm.b * pm.c;
                let pid = if det == 0.0 { 1e-9 } else { 1.0 / det };
                let dx = m.world_x - pm.world_x;
                let dy = m.world_y - pm.world_y;
                x = dx * pm.d * pid - dy * pm.b * pid;
                y = dy * pm.a * pid - dx * pm.c * pid;
                let ia = pid * pm.d;
                let id = pid * pm.a;
                let ib = pid * pm.b;
                let ic = pid * pm.c;
                let ra = ia * m.a - ib * m.c;
                let rb = ia * m.b - ib * m.d;
                let rc = ic * m.a - id * m.c;
                let rd = ic * m.b - id * m.d;
                shear_x = 0.0;
                scale_x = (ra * ra + rc * rc).sqrt();
                if scale_x > 0.0001 {
                    let dd = ra * rd - rb * rc;
                    scale_y = dd / scale_x;
                    shear_y = (ra * rb + rc * rd).atan2(dd);
                    rotation = rc.atan2(ra);
                } else {
                    scale_x = 0.0;
                    scale_y = 0.0;
                    shear_y = 0.0;
                    rotation = 0.0;
                }
            }
        }
        let pose = &mut self.bones[bone].pose;
        pose.x = x;
        pose.y = y;
        pose.rotation = rotation * DEG;
        pose.scale_x = scale_x;
        pose.scale_y = scale_y;
        pose.shear_x = shear_x;
        pose.shear_y = shear_y * DEG;
    }

    // --- constraints --------------------------------------------------------
    fn apply_ik(&mut self, seq: usize) {
        let c = self.constraints[seq].clone();
        let Some(&b1) = c.bones.first() else { return };
        let Some(target) = c.target else { return };
        let data = &self.project.ik[c.data_index];
        let mix = c.live.mix.or(data.mix).unwrap_or(1.0);
        if mix <= 0.0 {
            return;
        }
        let bend_positive = c.live.bend_positive.or(data.bend_positive).unwrap_or(true);
        let softness = clamp(c.live.softness.or(data.softness).unwrap_or(0.0), 0.0, 1.0);
        let compress = c.live.compress.or(data.compress).unwrap_or(0.0);
        let stretch = c.live.stretch.or(data.stretch).unwrap_or(0.0);

        let (tw_x, tw_y) = (self.bones[target].mat.world_x, self.bones[target].mat.world_y);
        let parent = self.bones[b1].parent;
        let (lx, ly) = match parent {
            Some(pi) => self.bones[pi].mat.inverse_point(tw_x, tw_y),
            None => (tw_x, tw_y),
        };
        let (bx, by) = (self.bones[b1].pose.x, self.bones[b1].pose.y);
        let (dx, dy) = (lx - bx, ly - by);
        let ang = dy.atan2(dx);
        let base = parent.map(|pi| self.bones[pi].mat.world_angle()).unwrap_or(0.0);
        let shear_x = self.bones[b1].pose.shear_x;

        match c.bones.get(1).copied() {
            None => {
                let want = ang - base - shear_x * RAD;
                let cur = self.bones[b1].pose.rotation * RAD;
                self.bones[b1].pose.rotation += shortest(want - cur) * DEG * mix;
                self.update_from(b1);
            }
            Some(b2) => {
                let l1 = self.bones[b1].length.abs().max(1e-3);
                let l2 = self.bones[b2].length.abs().max(1e-3);
                let min_d = ((l1 - l2).abs() * (1.0 - compress)).max(1e-4);
                let max_d = ((l1 + l2) * (1.0 + stretch)).max(min_d + 1e-4);
                let dist = clamp((dx * dx + dy * dy).sqrt().max(1e-4), min_d, max_d);
                let a1 = clamp((l1 * l1 + dist * dist - l2 * l2) / (2.0 * l1 * dist), -1.0, 1.0).acos();
                let a2 = clamp((l1 * l1 + l2 * l2 - dist * dist) / (2.0 * l1 * l2), -1.0, 1.0).acos();
                let sign = if bend_positive { 1.0 } else { -1.0 };
                let want1 = ang - sign * a1 - base - shear_x * RAD;
                let want2 = sign * (std::f64::consts::PI - a2);
                let cur1 = self.bones[b1].pose.rotation * RAD;
                let cur2 = self.bones[b2].pose.rotation * RAD;
                self.bones[b1].pose.rotation += shortest(want1 - cur1) * DEG * mix;
                self.bones[b2].pose.rotation += shortest(want2 - cur2) * DEG * mix * (1.0 - softness);
                self.update_from(b1);
            }
        }
    }

    fn apply_transform(&mut self, seq: usize) {
        let c = self.constraints[seq].clone();
        let Some(target) = c.target else { return };
        let data = &self.project.transform[c.data_index];
        let rotate_mix = c.live.rotate_mix.or(data.rotate_mix).unwrap_or(0.0);
        let translate_mix = c.live.translate_mix.or(data.translate_mix).unwrap_or(0.0);
        let scale_mix = c.live.scale_mix.or(data.scale_mix).unwrap_or(0.0);
        let shear_mix = c.live.shear_mix.or(data.shear_mix).unwrap_or(0.0);
        let relative = data.relative.unwrap_or(false);
        let local = data.local.unwrap_or(false);
        let uniform = data.uniform.unwrap_or(false);
        let add_rotation = c.live.rotation.or(data.rotation).unwrap_or(0.0) * RAD;

        let t_angle = self.bones[target].mat.world_angle();
        let t_setup_angle = self.bones[target].setup_world.world_angle();
        let rot_delta = t_angle - t_setup_angle;
        let want_angle = t_angle + add_rotation;

        for &b in &c.bones.clone() {
            let parent = self.bones[b].parent;
            let base = parent.map(|pi| self.bones[pi].mat.world_angle()).unwrap_or(0.0);
            if rotate_mix > 0.0 {
                if relative {
                    self.bones[b].pose.rotation += rot_delta * DEG * rotate_mix;
                } else {
                    let shear_x = self.bones[b].pose.shear_x;
                    let cur = self.bones[b].pose.rotation * RAD;
                    self.bones[b].pose.rotation += shortest(want_angle - base - shear_x * RAD - cur) * DEG * rotate_mix;
                }
            }
            if translate_mix > 0.0 {
                if local {
                    let (tx, ty) = (self.bones[target].pose.x, self.bones[target].pose.y);
                    self.bones[b].pose.x = lerp(self.bones[b].pose.x, tx, translate_mix);
                    self.bones[b].pose.y = lerp(self.bones[b].pose.y, ty, translate_mix);
                } else {
                    let (wx, wy) = (self.bones[target].mat.world_x, self.bones[target].mat.world_y);
                    let (tx, ty) = match parent {
                        Some(pi) => self.bones[pi].mat.inverse_point(wx, wy),
                        None => (wx, wy),
                    };
                    self.bones[b].pose.x = lerp(self.bones[b].pose.x, tx, translate_mix);
                    self.bones[b].pose.y = lerp(self.bones[b].pose.y, ty, translate_mix);
                }
            }
            if scale_mix > 0.0 {
                let (t_sx, t_sy) = (self.bones[target].pose.scale_x, self.bones[target].pose.scale_y);
                let (s_sx, s_sy) = (self.bones[target].setup.scale_x, self.bones[target].setup.scale_y);
                let (sx, sy) = if relative {
                    (if s_sx != 0.0 { t_sx / s_sx } else { 1.0 }, if s_sy != 0.0 { t_sy / s_sy } else { 1.0 })
                } else {
                    (t_sx, t_sy)
                };
                if uniform {
                    let k = (sx + sy) * 0.5;
                    self.bones[b].pose.scale_x = lerp(self.bones[b].pose.scale_x, self.bones[b].pose.scale_x * k, scale_mix);
                } else {
                    self.bones[b].pose.scale_x = lerp(self.bones[b].pose.scale_x, self.bones[b].pose.scale_x * sx, scale_mix);
                    self.bones[b].pose.scale_y = lerp(self.bones[b].pose.scale_y, self.bones[b].pose.scale_y * sy, scale_mix);
                }
            }
            if shear_mix > 0.0 {
                let want = if relative {
                    self.bones[b].pose.shear_y + (self.bones[target].pose.shear_y - self.bones[target].setup.shear_y)
                } else {
                    self.bones[target].pose.shear_y
                };
                self.bones[b].pose.shear_y = lerp(self.bones[b].pose.shear_y, want, shear_mix);
            }
            self.update_from(b);
        }
    }

    /// Path sampling in world space, returned as a dense polyline of the path's
    /// cubic Bézier curves: `(points, per-segment lengths, total length)`.
    ///
    /// A Spine path is piecewise cubic Béziers, *not* a polyline through its
    /// control points: `curveCount = worldVertices / 6`, each curve
    /// `(p0, c1, c2, p1)` with the end point shared with the next curve (and
    /// wrapping back to the first for a closed path). We sample `STEPS` points per
    /// curve — Spine samples 10 for a constant-speed path — so the arc-length walk
    /// in `apply_path` follows the real curve instead of the control polygon.
    pub fn path_points(&self, slot: usize) -> Option<(Vec<f64>, Vec<f64>, f64)> {
        let (_, att) = self.attachment(slot)?;
        if att.kind() != AttachmentKind::Path {
            return None;
        }
        // World Bézier control points (handles weighted paths and deform too).
        let w = self.mesh_world_vertices(slot, att);
        let n = w.len();
        let closed = att.closed.unwrap_or(false);
        let curves = if closed { n / 6 } else { n.saturating_sub(2) / 6 };

        let mut pts: Vec<f64> = Vec::new();
        if curves == 0 {
            // Fewer than one full cubic: fall back to the raw control points.
            pts = w;
        } else {
            const STEPS: usize = 10;
            pts.reserve(curves * STEPS * 2 + 2);
            pts.push(w[0]);
            pts.push(w[1]);
            for k in 0..curves {
                let base = k * 6;
                let (x0, y0) = (w[base], w[base + 1]);
                let (x1, y1) = (w[base + 2], w[base + 3]);
                let (x2, y2) = (w[base + 4], w[base + 5]);
                let (x3, y3) = if closed {
                    (w[(base + 6) % n], w[(base + 7) % n])
                } else {
                    (w[base + 6], w[base + 7])
                };
                for s in 1..=STEPS {
                    let t = s as f64 / STEPS as f64;
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    pts.push(a * x0 + b * x1 + c * x2 + d * x3);
                    pts.push(a * y0 + b * y1 + c * y2 + d * y3);
                }
            }
        }

        let mut lengths = Vec::with_capacity(pts.len() / 2);
        let mut total = 0.0;
        for i in (2..pts.len()).step_by(2) {
            let l = ((pts[i] - pts[i - 2]).powi(2) + (pts[i + 1] - pts[i - 1]).powi(2)).sqrt();
            lengths.push(l);
            total += l;
        }
        Some((pts, lengths, total))
    }

    fn apply_path(&mut self, seq: usize) {
        let c = self.constraints[seq].clone();
        let Some(slot) = c.slot else { return };
        let Some((pts, lengths, total)) = self.path_points(slot) else { return };
        if pts.is_empty() {
            return;
        }
        let data = &self.project.path[c.data_index];
        let rotate_mix = c.live.rotate_mix.or(data.rotate_mix).unwrap_or(1.0);
        let translate_mix = c.live.translate_mix.or(data.translate_mix).unwrap_or(1.0);
        let position_mode = data.position_mode.clone().unwrap_or_else(|| "fixed".into());
        let spacing_mode = data.spacing_mode.clone().unwrap_or_else(|| "length".into());
        let rotate_mode = data.rotate_mode.clone().unwrap_or_else(|| "tangent".into());
        let mut position = c.live.position.or(data.position).unwrap_or(0.0);
        let spacing = c.live.spacing.or(data.spacing).unwrap_or(0.0);
        if position_mode == "percent" {
            position *= total;
        }
        let at = |dist: f64| -> (f64, f64, f64) {
            let mut remain = clamp(dist, 0.0, total);
            for i in 0..lengths.len() {
                if remain <= lengths[i] || i == lengths.len() - 1 {
                    let f = if lengths[i] != 0.0 { remain / lengths[i] } else { 0.0 };
                    let (x0, y0) = (pts[i * 2], pts[i * 2 + 1]);
                    let (x1, y1) = (pts[i * 2 + 2], pts[i * 2 + 3]);
                    return (lerp(x0, x1, f), lerp(y0, y1, f), (y1 - y0).atan2(x1 - x0));
                }
                remain -= lengths[i];
            }
            (pts[0], pts[1], 0.0)
        };
        let mut offset = position;
        for &b in &c.bones.clone() {
            let length = self.bones[b].length;
            let probe = if rotate_mode == "tangent" { offset + length * 0.5 } else { offset };
            let (px, py, pangle) = at(probe);
            let parent = self.bones[b].parent;
            if translate_mix > 0.0 {
                let (lx, ly) = match parent {
                    Some(pi) => self.bones[pi].mat.inverse_point(px, py),
                    None => (px, py),
                };
                self.bones[b].pose.x = lerp(self.bones[b].pose.x, lx, translate_mix);
                self.bones[b].pose.y = lerp(self.bones[b].pose.y, ly, translate_mix);
            }
            if rotate_mix > 0.0 {
                let base = parent.map(|pi| self.bones[pi].mat.world_angle()).unwrap_or(0.0);
                let shear_x = self.bones[b].pose.shear_x;
                let cur = self.bones[b].pose.rotation * RAD;
                self.bones[b].pose.rotation += shortest(pangle - base - shear_x * RAD - cur) * DEG * rotate_mix;
            }
            self.update_from(b);
            offset += if spacing_mode == "percent" {
                spacing / 100.0 * total
            } else if spacing_mode == "fixed" {
                spacing * length
            } else {
                spacing
            };
        }
    }

    // --- animation ----------------------------------------------------------
    /// Apply every timeline of `name` at `time`. Returns the events on that frame.
    pub fn apply_animation(&mut self, name: &str, time: f64) -> Vec<EventKey> {
        self.set_to_setup_pose();
        let Some(anim) = self.project.animations.get(name) else {
            self.update_world_transform();
            return Vec::new();
        };
        let mut events = Vec::new();
        if let Some(keys) = &anim.draw_order {
            if let Some(k) = crate::curve::eval_discrete(keys, time) {
                self.draw_order_offsets = Some(k.offsets.clone());
            }
        }
        for (bone_name, tl) in &anim.bones {
            let Some(&bi) = self.bone_by_name.get(bone_name) else { continue };
            // The three "relative" channels are offsets from the setup pose, and the
            // one "scale" channel is a multiplier — exactly like the reference
            // runtime's `getRelativeValue` / `getScaleValue`. Writing the key as an
            // absolute value instead folds the bind pose away (a bone with a 135°
            // setup angle and a 0.04° key would snap to 0.04°), which throws the
            // whole rig apart on any project whose rest pose is not identity.
            let setup = self.bones[bi].setup;
            if let Some(keys) = &tl.rotate {
                if let Some(v) = eval_f64(keys, F64Prop::Angle, time) {
                    self.bones[bi].pose.rotation = setup.rotation + v;
                }
            }
            if let Some(keys) = &tl.translate {
                if let Some(v) = eval_f64(keys, F64Prop::X, time) {
                    self.bones[bi].pose.x = setup.x + v;
                }
                if let Some(v) = eval_f64(keys, F64Prop::Y, time) {
                    self.bones[bi].pose.y = setup.y + v;
                }
            }
            if let Some(keys) = &tl.scale {
                // A scale key is a factor of the setup scale. The runtime keeps the
                // sign of the setup value when mixing, so a mirrored bone stays
                // mirrored.
                if let Some(v) = eval_f64(keys, F64Prop::X, time) {
                    self.bones[bi].pose.scale_x = v * setup.scale_x;
                }
                if let Some(v) = eval_f64(keys, F64Prop::Y, time) {
                    self.bones[bi].pose.scale_y = v * setup.scale_y;
                }
            }
            if let Some(keys) = &tl.shear {
                if let Some(v) = eval_f64(keys, F64Prop::X, time) {
                    self.bones[bi].pose.shear_x = setup.shear_x + v;
                }
                if let Some(v) = eval_f64(keys, F64Prop::Y, time) {
                    self.bones[bi].pose.shear_y = setup.shear_y + v;
                }
            }
        }
        for (slot_name, tl) in &anim.slots {
            let Some(&si) = self.slot_by_name.get(slot_name) else { continue };
            if let Some(keys) = tl.color.as_ref().or(tl.rgba.as_ref()) {
                if let Some(c) = eval_color(keys, time) {
                    self.slots[si].color = c;
                }
            }
            if let Some(keys) = tl.light.as_ref().or(tl.rgb2.as_ref()).or(tl.two_color.as_ref()) {
                if let Some(c) = eval_two_color(keys, false, time) {
                    self.slots[si].color = c;
                }
                if let Some(c) = eval_two_color(keys, true, time) {
                    self.slots[si].dark = Some(c);
                }
            }
        }
        // Attachment timelines: 3.8 kept them on the slot, 4.1+ moved them under `attachments`.
        let mut groups: Vec<(&String, &Vec<NameKey>)> = anim.attachments.iter().collect();
        for (slot_name, tl) in &anim.slots {
            if let Some(keys) = &tl.attachment {
                groups.push((slot_name, keys));
            }
        }
        for (slot_name, keys) in groups {
            let Some(&si) = self.slot_by_name.get(slot_name) else { continue };
            if let Some(v) = eval_name(keys, time) {
                self.slots[si].attachment_name = v;
            }
        }
        for c in self.constraints.clone() {
            let container = match c.kind {
                ConstraintKind::Ik => &anim.ik,
                ConstraintKind::Transform => &anim.transform,
                ConstraintKind::Path => &anim.path,
            };
            let Some(keys) = container.get(&c.name).and_then(|tl| tl.timeline.as_ref()) else { continue };
            let apply = |prop: F64Prop, set: &mut Option<f64>| {
                if let Some(v) = eval_f64(keys, prop, time) {
                    *set = Some(v);
                }
            };
            let live = &mut self.constraints[c.seq].live;
            match c.kind {
                ConstraintKind::Ik => {
                    apply(F64Prop::Mix, &mut live.mix);
                    apply(F64Prop::Softness, &mut live.softness);
                    apply(F64Prop::Compress, &mut live.compress);
                    apply(F64Prop::Stretch, &mut live.stretch);
                    if let Some(v) = eval_bool(keys, BoolProp::BendPositive, time) {
                        live.bend_positive = Some(v);
                    }
                }
                ConstraintKind::Transform => {
                    apply(F64Prop::RotateMix, &mut live.rotate_mix);
                    apply(F64Prop::TranslateMix, &mut live.translate_mix);
                    apply(F64Prop::ScaleMix, &mut live.scale_mix);
                    apply(F64Prop::ShearMix, &mut live.shear_mix);
                }
                ConstraintKind::Path => {
                    apply(F64Prop::Position, &mut live.position);
                    apply(F64Prop::Spacing, &mut live.spacing);
                    apply(F64Prop::RotateMix, &mut live.rotate_mix);
                    apply(F64Prop::TranslateMix, &mut live.translate_mix);
                }
            }
        }
        for (slot_name, group) in &anim.deform {
            for (att_name, keys) in group {
                if let Some(values) = eval_deform(keys, DeformProp::Offset, time) {
                    self.deform.entry(slot_name.clone()).or_default().insert(att_name.clone(), values);
                }
            }
        }
        if let Some(keys) = &anim.events {
            for k in keys {
                if (k.time - time).abs() < 1e-6 {
                    events.push(k.clone());
                }
            }
            self.events = events.clone();
        }
        self.update_world_transform();
        events
    }

    // --- draw order ---------------------------------------------------------
    pub fn draw_order_slots(&self) -> Vec<usize> {
        let mut slots: Vec<usize> = (0..self.slots.len()).collect();
        let Some(offsets) = &self.draw_order_offsets else { return slots };
        for so in offsets {
            let Some(i) = slots.iter().position(|&s| self.project.slots[self.slots[s].data_index].name == so.slot) else { continue };
            let s = slots.remove(i);
            let at = clamp((i as f64) + (so.offset as f64), 0.0, slots.len() as f64) as usize;
            slots.insert(at, s);
        }
        slots
    }

    // --- geometry -----------------------------------------------------------
    pub fn att_local_vertices(&self, slot: usize, att: &AttachmentData) -> Vec<f64> {
        let mut src = att.vertices.clone().unwrap_or_default();
        let count = Self::vertex_count(att);
        if !att.is_weighted() && count > 0 && src.len() > count * 2 {
            src.truncate(count * 2);
        }
        let Some(deform) = self.deform_for(slot, att) else { return src };
        // Weighted meshes carry bone weights in `vertices`; their deform offset is
        // applied in bone space while skinning (see `mesh_world_vertices`).
        if deform.is_empty() || att.is_weighted() {
            return src;
        }
        src.iter().enumerate().map(|(i, v)| v + deform.get(i).copied().unwrap_or(0.0)).collect()
    }

    /// World vertices of a mesh-like attachment (mesh, weighted mesh, bbox, path).
    pub fn mesh_world_vertices(&self, slot: usize, att: &AttachmentData) -> Vec<f64> {
        let bone = &self.bones[self.slots[slot].bone];
        let mut out: Vec<f64> = Vec::new();
        if att.is_weighted() {
            let groups = att.vertices.clone().unwrap_or_default();
            let bone_refs: Vec<Option<usize>> = att
                .bones
                .as_ref()
                .map(|names| names.iter().map(|n| self.bone_by_name.get(n).copied()).collect())
                .unwrap_or_default();
            let mut i = 0usize;
            while i < groups.len() {
                let n = groups[i].max(0.0) as usize;
                i += 1;
                let (mut x, mut y) = (0.0, 0.0);
                for _ in 0..n {
                    if i + 3 >= groups.len() {
                        break;
                    }
                    let bi = groups[i].max(0.0) as usize;
                    let (vx, vy, w) = (groups[i + 1], groups[i + 2], groups[i + 3]);
                    i += 4;
                    // The index addresses this attachment's own ones list. When a
                    // 4.2 mesh carries no such list the file stores skeleton bone
                    // indices instead, so fall back to the skeleton order — without
                    // it every vertex collapses onto the origin.
                    let b = bone_refs
                        .get(bi)
                        .and_then(|o| *o)
                        .and_then(|ix| self.bones.get(ix))
                        .or_else(|| self.bones.get(bi));
                    if let Some(b) = b {
                        x += (b.mat.a * vx + b.mat.b * vy + b.mat.world_x) * w;
                        y += (b.mat.c * vx + b.mat.d * vy + b.mat.world_y) * w;
                    }
                }
                out.push(x);
                out.push(y);
            }
            if let Some(deform) = self.deform_for(slot, att) {
                if deform.len() == out.len() {
                    for k in (0..out.len()).step_by(2) {
                        out[k] += bone.mat.a * deform[k] + bone.mat.b * deform[k + 1];
                        out[k + 1] += bone.mat.c * deform[k] + bone.mat.d * deform[k + 1];
                    }
                }
            }
            return out;
        }
        let vs = self.att_local_vertices(slot, att);
        for i in (0..vs.len()).step_by(2) {
            let (x, y) = bone.mat.apply(vs[i], vs[i + 1]);
            out.push(x);
            out.push(y);
        }
        out
    }

    /// Region quad transform: bone world matrix × translate/rotate/scale.
    pub fn region_matrix(&self, slot: usize, att: &AttachmentData) -> Mat {
        let b = &self.bones[self.slots[slot].bone];
        let rad = att.rotation() * RAD;
        let (cos, sin) = (rad.cos(), rad.sin());
        let (sx, sy) = (att.scale_x(), att.scale_y());
        let (la, lb, lc, ld) = (cos * sx, -sin * sy, sin * sx, cos * sy);
        Mat {
            a: b.mat.a * la + b.mat.b * lc,
            b: b.mat.a * lb + b.mat.b * ld,
            c: b.mat.c * la + b.mat.d * lc,
            d: b.mat.c * lb + b.mat.d * ld,
            world_x: b.mat.a * att.x() + b.mat.b * att.y() + b.mat.world_x,
            world_y: b.mat.c * att.x() + b.mat.d * att.y() + b.mat.world_y,
        }
    }

    pub fn attachment_geometry(&self, slot: usize) -> Option<AttachmentGeometry> {
        let (name, att) = self.attachment(slot)?;
        let color = att.color.as_deref().map(|c| parse_color(Some(c))).unwrap_or(self.slots[slot].color);
        let path = att.path.clone().unwrap_or_else(|| name.clone());
        Some(match att.kind() {
            AttachmentKind::Region => AttachmentGeometry::Region {
                slot,
                name,
                path,
                color,
                matrix: self.region_matrix(slot, att),
                width: att.width(),
                height: att.height(),
            },
            AttachmentKind::Mesh | AttachmentKind::Weightedmesh | AttachmentKind::Weightedlinkedmesh => {
                AttachmentGeometry::Mesh {
                    slot,
                    name,
                    path,
                    color,
                    kind: att.kind(),
                    world: self.mesh_world_vertices(slot, att),
                    uvs: att.uvs.clone().unwrap_or_default(),
                    triangles: att.triangles.clone().unwrap_or_default(),
                }
            }
            kind @ (AttachmentKind::Boundingbox | AttachmentKind::Path | AttachmentKind::Clipping) => AttachmentGeometry::Outline {
                slot,
                name,
                color,
                kind,
                world: self.mesh_world_vertices(slot, att),
            },
            AttachmentKind::Point => {
                let b = &self.bones[self.slots[slot].bone];
                let (x, y) = b.mat.apply(att.x(), att.y());
                AttachmentGeometry::Point { slot, name, color, world: [x, y], rotation: att.rotation() }
            }
            AttachmentKind::Linkedmesh => AttachmentGeometry::Missing { slot, name },
        })
    }

    /// Every visible attachment as world geometry, in draw order.
    pub fn attachment_geometries(&self) -> Vec<AttachmentGeometry> {
        self.draw_order_slots().into_iter().filter_map(|s| self.attachment_geometry(s)).collect()
    }
}

fn topo_order(bones: &[Bone]) -> Vec<usize> {
    let mut out = Vec::with_capacity(bones.len());
    let mut seen = vec![false; bones.len()];
    fn visit(i: usize, bones: &[Bone], seen: &mut Vec<bool>, out: &mut Vec<usize>) {
        if seen[i] {
            return;
        }
        if let Some(p) = bones[i].parent {
            visit(p, bones, seen, out);
        }
        seen[i] = true;
        out.push(i);
    }
    for i in 0..bones.len() {
        visit(i, bones, &mut seen, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AttachmentData, BoneData, Project, Skin, SlotData};

    fn rig() -> Project {
        let mut p = Project::new("rig");
        p.bones = vec![
            BoneData { name: "root".into(), ..Default::default() },
            BoneData { name: "hip".into(), parent: Some("root".into()), length: Some(100.0), ..Default::default() },
            BoneData { name: "knee".into(), parent: Some("hip".into()), x: Some(100.0), length: Some(100.0), ..Default::default() },
            BoneData { name: "target".into(), parent: Some("root".into()), x: Some(120.0), y: Some(40.0), ..Default::default() },
        ];
        p.slots = vec![SlotData { name: "body".into(), bone: "hip".into(), attachment: Some("box".into()), ..Default::default() }];
        let mut attachments = BTreeMap::new();
        let mut body = BTreeMap::new();
        body.insert(
            "box".to_string(),
            AttachmentData { kind: None, x: Some(10.0), width: Some(40.0), height: Some(20.0), ..Default::default() },
        );
        attachments.insert("body".to_string(), body);
        p.skins = vec![Skin { name: "default".into(), attachments }];
        p.normalize("rig");
        p
    }

    #[test]
    fn hierarchy_composes_world_transforms() {
        let mut p = rig();
        p.bones[1].rotation = Some(90.0);
        let sk = Skeleton::new(&p);
        let hip = &sk.bones[1];
        let knee = &sk.bones[2];
        assert!(hip.world_x().abs() < 1e-9);
        assert!(knee.world_x().abs() < 1e-9, "knee x {}", knee.world_x());
        assert!((knee.world_y() - 100.0).abs() < 1e-9, "knee y {}", knee.world_y());
        assert!((hip.world_angle() - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    }

    #[test]
    fn region_matrix_carries_offset() {
        let p = rig();
        let sk = Skeleton::new(&p);
        let geo = sk.attachment_geometry(0).unwrap();
        match geo {
            AttachmentGeometry::Region { matrix, width, .. } => {
                assert!((matrix.world_x - 10.0).abs() < 1e-9);
                assert_eq!(width, 40.0);
            }
            other => panic!("expected a region, got {other:?}"),
        }
    }

    #[test]
    fn ik_chain_reaches_the_target() {
        let mut p = rig();
        p.ik = vec![crate::model::IkData {
            name: "legIK".into(),
            bones: vec!["hip".into(), "knee".into()],
            target: "target".into(),
            mix: Some(1.0),
            bend_positive: Some(true),
            ..Default::default()
        }];
        let sk = Skeleton::new(&p);
        let (tx, ty) = sk.bones[2].tip();
        let d = ((tx - 120.0).powi(2) + (ty - 40.0).powi(2)).sqrt();
        assert!(d < 0.5, "distance to target {d}");
    }

    #[test]
    fn ik_bend_positive_mirrors_the_solution() {
        let mut a = rig();
        a.ik = vec![crate::model::IkData {
            name: "ik".into(),
            bones: vec!["hip".into(), "knee".into()],
            target: "target".into(),
            bend_positive: Some(true),
            ..Default::default()
        }];
        let mut b = rig();
        b.ik = vec![crate::model::IkData {
            name: "ik".into(),
            bones: vec!["hip".into(), "knee".into()],
            target: "target".into(),
            bend_positive: Some(false),
            ..Default::default()
        }];
        let sa = Skeleton::new(&a);
        let sb = Skeleton::new(&b);
        assert!((sa.bones[2].world_y() - sb.bones[2].world_y()).abs() > 1.0);
    }

    #[test]
    fn draw_order_offsets_reorder_slots() {
        let mut p = rig();
        p.slots.push(SlotData { name: "third".into(), bone: "hip".into(), ..Default::default() });
        let mut sk = Skeleton::new(&p);
        sk.draw_order_offsets = Some(vec![SlotOffset { slot: "third".into(), offset: -2 }]);
        let names: Vec<String> = sk
            .draw_order_slots()
            .iter()
            .map(|&s| p.slots[sk.slots[s].data_index].name.clone())
            .collect();
        assert_eq!(names, vec!["third", "body"]);
    }

    /// A three-bone chain hanging off an animated root, with the physics constraints
    /// given as the contents of the `physics` array.
    fn hair_rig(physics: &str) -> Project {
        let json = format!(
            r#"{{
              "skeleton": {{"spine": "4.2.43"}},
              "bones": [
                {{"name":"root"}},
                {{"name":"hair1","parent":"root","length":30}},
                {{"name":"hair2","parent":"hair1","x":30,"length":30}}
              ],
              "slots": [],
              "skins": [{{"name":"default","attachments":{{}}}}],
              "physics": [{physics}],
              "animations": {{"a": {{"bones": {{"root": {{"rotate": [{{"time":0,"angle":0}},{{"time":1,"angle":90}}]}}}}}}}}
            }}"#
        );
        Project::from_json_str(&json).expect("hair rig")
    }

    fn hair2_angle(sk: &Skeleton) -> f64 {
        sk.bones[sk.bone_index("hair2").unwrap()].mat.world_angle()
    }

    #[test]
    fn physics_lags_the_animation_and_is_deterministic() {
        // Translate-only constraint: the bone's world position trails the animation.
        let p = hair_rig(r#"{"name":"hair","bone":"hair2","x":1,"y":1,"limit":5000,"fps":60,"inertia":1,"strength":0,"damping":1,"mass":1,"wind":0,"gravity":0,"mix":1}"#);
        let mut sk = Skeleton::new(&p);
        let mut state = PhysicsState::default();
        sk.apply_animation("a", 0.0);
        sk.step_physics(&mut state, 1.0 / 30.0);
        assert!(!state.is_empty(), "the solver recorded the constraint");

        for frame in 1..=15 {
            sk.apply_animation("a", frame as f64 / 30.0);
            sk.step_physics(&mut state, 1.0 / 30.0);
        }
        let mut plain = Skeleton::new(&p);
        plain.apply_animation("a", 0.5);
        let i = sk.bone_index("hair2").unwrap();
        let ip = plain.bone_index("hair2").unwrap();
        let dx = sk.bones[i].mat.world_x - plain.bones[ip].mat.world_x;
        let dy = sk.bones[i].mat.world_y - plain.bones[ip].mat.world_y;
        assert!((dx * dx + dy * dy).sqrt() > 1.0, "the bone trails the animation by {dx},{dy}");

        // The same steps give the same numbers, and a reset re-seeds cleanly.
        let mut again = Skeleton::new(&p);
        let mut state2 = PhysicsState::default();
        again.apply_animation("a", 0.0);
        again.step_physics(&mut state2, 1.0 / 30.0);
        for frame in 1..=15 {
            again.apply_animation("a", frame as f64 / 30.0);
            again.step_physics(&mut state2, 1.0 / 30.0);
        }
        assert_eq!(again.bones[again.bone_index("hair2").unwrap()].mat.world_x, sk.bones[i].mat.world_x, "deterministic");
        state.reset();
        assert!(state.is_empty());

        // A cold start only seeds: it must not move the bone.
        let mut fresh = Skeleton::new(&p);
        let mut state3 = PhysicsState::default();
        fresh.apply_animation("a", 0.5);
        let before = fresh.bones[fresh.bone_index("hair2").unwrap()].mat;
        fresh.step_physics(&mut state3, 1.0 / 30.0);
        let after = fresh.bones[fresh.bone_index("hair2").unwrap()].mat;
        assert!((after.world_x - before.world_x).abs() < 1e-9, "a cold start does not jump");
        assert!((after.world_y - before.world_y).abs() < 1e-9);
    }

    #[test]
    fn physics_gravity_sags_the_bone_and_mix_blends_it_away() {
        // gravity is in referenceScale units (the format's default 100), so 1 is a
        // realistic pull. strength 0 leaves gravity unopposed.
        let p = hair_rig(r#"{"name":"hair","bone":"hair2","x":1,"y":1,"limit":5000,"fps":60,"mix":1,"inertia":1,"strength":0,"damping":1,"gravity":1,"wind":0,"mass":1}"#);
        let mut sk = Skeleton::new(&p);
        let mut state = PhysicsState::default();
        sk.apply_animation("a", 0.0);
        let i = sk.bone_index("hair2").unwrap();
        let start_y = sk.bones[i].mat.world_y;
        for _ in 0..60 {
            sk.step_physics(&mut state, 1.0 / 30.0);
        }
        let sagged = sk.bones[sk.bone_index("hair2").unwrap()].mat.world_y;
        assert!(sagged < start_y - 1.0, "gravity pulls the bone down: {start_y} → {sagged}");

        // mix = 0 keeps the animated pose bit for bit.
        let p0 = hair_rig(r#"{"name":"hair","bone":"hair2","x":1,"y":1,"mix":0,"inertia":1,"strength":0,"damping":1,"gravity":1,"wind":0,"mass":1}"#);
        let mut sk0 = Skeleton::new(&p0);
        let mut state0 = PhysicsState::default();
        sk0.apply_animation("a", 0.25);
        let mut plain = Skeleton::new(&p0);
        plain.apply_animation("a", 0.25);
        for _ in 0..30 {
            sk0.step_physics(&mut state0, 1.0 / 30.0);
        }
        assert_eq!(hair2_angle(&sk0), hair2_angle(&plain), "mix 0 is pure animation");
        let y0 = sk0.bones[sk0.bone_index("hair2").unwrap()].mat.world_y;
        let yp = plain.bones[plain.bone_index("hair2").unwrap()].mat.world_y;
        assert_eq!(y0, yp);
    }

    /// One slot carrying a path attachment whose four control points form a
    /// single cubic arch.
    fn path_rig() -> Project {
        let json = r#"{
          "skeleton": {"spine": "4.2.43"},
          "bones": [{"name":"root"}],
          "slots": [{"name":"path1","bone":"root","attachment":"path1"}],
          "skins": [{"name":"default","attachments":{
            "path1": {"path1": {"type":"path","closed":false,"constantSpeed":true,"vertexCount":4,"vertices":[0,0, 0,10, 10,10, 10,0]}}
          }}]
        }"#;
        Project::from_json_str(json).expect("path rig")
    }

    #[test]
    fn path_follows_cubic_beziers_not_the_control_polygon() {
        let p = path_rig();
        let mut sk = Skeleton::new(&p);
        sk.apply_animation("none", 0.0); // setup pose + world transform
        let slot = sk
            .slots
            .iter()
            .position(|s| p.slots[s.data_index].name == "path1")
            .expect("path slot");
        let (pts, _lengths, total) = sk.path_points(slot).expect("path points");

        // Control points (0,0),(0,10),(10,10),(10,0): the cubic's midpoint (t=0.5)
        // is (5, 7.5) by hand. The control polygon would instead pass through
        // (0,10) and (10,10), so this tells Bézier from polyline. With 10 samples
        // per curve, s=5 (t=0.5) lands at pts index 10,11.
        assert!((pts[10] - 5.0).abs() < 1e-9, "mid x = {}", pts[10]);
        assert!((pts[11] - 7.5).abs() < 1e-9, "mid y = {}", pts[11]);

        // The curve never reaches the control hull's peak at y = 10.
        let max_y = pts.iter().skip(1).step_by(2).cloned().fold(f64::MIN, f64::max);
        assert!(max_y < 9.0, "bézier stays below the control hull: peak y = {max_y}");

        // Arc length exceeds the straight chord (10) but is well under the control
        // polygon perimeter (30).
        assert!(total > 10.0 && total < 20.0, "arc length = {total}");
    }

    #[test]
    fn physics_ignores_a_zero_time_step_and_a_constraint_without_a_bone() {
        let mut p = hair_rig(r#"{"name":"hair","bone":"hair2","x":1,"y":1,"mix":1}"#);
        p.physics[0].bone = None;
        let mut sk = Skeleton::new(&p);
        let mut state = PhysicsState::default();
        sk.apply_animation("a", 0.1);
        let before = hair2_angle(&sk);
        sk.step_physics(&mut state, 0.0);
        sk.step_physics(&mut state, 1.0 / 30.0);
        assert_eq!(hair2_angle(&sk), before);
        assert!(state.is_empty());
    }
}
