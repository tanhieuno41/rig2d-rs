//! Project data model.
//!
//! A project *is* the documented Spine JSON skeleton document — `skeleton`,
//! `bones`, `slots`, `ik`, `transform`, `path`, `physics`, `skins`, `events`,
//! `animations` — plus an `editor` namespace for editor-only state. Import and
//! export are therefore the same structs, not a translation layer.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::curve::{AngleKey, ColorKey, ConstraintKey, DeformKey, DrawOrderKey, EventKey, NameKey, TwoColorKey, XYKey};

pub const SPINE_VERSION: &str = "4.2.43";

/// IK `compress`/`stretch` are booleans in the 4.2 JSON; older exports wrote them as
/// numbers. Accept either and normalise to 0.0 / 1.0 so the solver stays numeric.
pub(crate) fn de_bool_or_f64<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum BoolOrF64 {
        Bool(bool),
        F64(f64),
    }
    Ok(Option::<BoolOrF64>::deserialize(deserializer)?.map(|v| match v {
        BoolOrF64::Bool(b) => {
            if b {
                1.0
            } else {
                0.0
            }
        }
        BoolOrF64::F64(f) => f,
    }))
}

/// Write `compress`/`stretch` back as the 4.2 booleans when they are exactly 0/1.
pub(crate) fn ser_bool_or_f64<S>(value: &Option<f64>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    match value {
        None => serializer.serialize_none(),
        Some(v) if *v == 1.0 => serializer.serialize_bool(true),
        Some(v) if *v == 0.0 => serializer.serialize_bool(false),
        Some(v) => serializer.serialize_f64(*v),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SkeletonHeader {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spine: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    /// World units per JSON unit for physics gravity and wind (Spine default 100).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_scale: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

impl Default for SkeletonHeader {
    fn default() -> Self {
        Self { spine: Some(SPINE_VERSION.into()), x: 0.0, y: 0.0, width: 0.0, height: 0.0, fps: None, reference_scale: None, images: None, audio: None, hash: None }
    }
}

impl SkeletonHeader {
    pub fn fps(&self) -> f64 {
        self.fps.unwrap_or(30.0)
    }

    pub fn reference_scale(&self) -> f64 {
        self.reference_scale.unwrap_or(100.0)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BoneData {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shear_x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shear_y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inherit_rotation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inherit_scale: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
}

impl BoneData {
    pub fn length(&self) -> f64 {
        self.length.unwrap_or(0.0)
    }
    pub fn x(&self) -> f64 {
        self.x.unwrap_or(0.0)
    }
    pub fn y(&self) -> f64 {
        self.y.unwrap_or(0.0)
    }
    pub fn rotation(&self) -> f64 {
        self.rotation.unwrap_or(0.0)
    }
    pub fn scale_x(&self) -> f64 {
        self.scale_x.unwrap_or(1.0)
    }
    pub fn scale_y(&self) -> f64 {
        self.scale_y.unwrap_or(1.0)
    }
    pub fn shear_x(&self) -> f64 {
        self.shear_x.unwrap_or(0.0)
    }
    pub fn shear_y(&self) -> f64 {
        self.shear_y.unwrap_or(0.0)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SlotData {
    pub name: String,
    pub bone: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blend: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct IkData {
    pub name: String,
    pub bones: Vec<String>,
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub softness: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bend_positive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "de_bool_or_f64", serialize_with = "ser_bool_or_f64")]
    pub compress: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "de_bool_or_f64", serialize_with = "ser_bool_or_f64")]
    pub stretch: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uniform: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TransformData {
    pub name: String,
    pub bones: Vec<String>,
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shear_y: Option<f64>,
    #[serde(rename = "mixRotate", alias = "rotateMix", skip_serializing_if = "Option::is_none")]
    pub rotate_mix: Option<f64>,
    #[serde(rename = "mixX", alias = "translateMix", skip_serializing_if = "Option::is_none")]
    pub translate_mix: Option<f64>,
    #[serde(rename = "mixScaleX", alias = "scaleMix", skip_serializing_if = "Option::is_none")]
    pub scale_mix: Option<f64>,
    #[serde(rename = "mixShearY", alias = "shearMix", skip_serializing_if = "Option::is_none")]
    pub shear_mix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relative: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uniform: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PathData {
    pub name: String,
    pub bones: Vec<String>,
    /// Path constraints target a *slot* (the slot holding the path attachment).
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spacing_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotate_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spacing: Option<f64>,
    #[serde(rename = "mixRotate", alias = "rotateMix", skip_serializing_if = "Option::is_none")]
    pub rotate_mix: Option<f64>,
    #[serde(rename = "mixX", alias = "translateMix", skip_serializing_if = "Option::is_none")]
    pub translate_mix: Option<f64>,
}

/// A physics constraint (Spine 4.2). It constrains a *single* bone; chain several
/// to make a chain. Field names and defaults follow the 4.2 JSON format.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PhysicsData {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
    /// 0..1 weights selecting which channels the constraint drives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotate: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shear_x: Option<f64>,
    /// Largest offset per step, in world units (default 5000).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<f64>,
    /// Solver steps per second; the fixed step is `1 / fps` (default 60).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inertia: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strength: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damping: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mass: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wind: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gravity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inertia_global: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strength_global: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damping_global: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mass_global: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wind_global: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gravity_global: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mix_global: Option<bool>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum AttachmentKind {
    #[default]
    Region,
    Mesh,
    Weightedmesh,
    Linkedmesh,
    Weightedlinkedmesh,
    Boundingbox,
    Path,
    Point,
    Clipping,
}

/// One struct covers every attachment type: the format is a flat bag of optional
/// fields whose meaning depends on `type`, and keeping it flat means an unknown
/// future field still round-trips instead of failing to parse.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AttachmentData {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<AttachmentKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uvs: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub triangles: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertices: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bones: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hull: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edges: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deform: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constant_speed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lengths: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    /// Anything a newer editor version adds, preserved verbatim.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl AttachmentData {
    pub fn kind(&self) -> AttachmentKind {
        self.kind.clone().unwrap_or(AttachmentKind::Region)
    }
    pub fn width(&self) -> f64 {
        self.width.unwrap_or(0.0)
    }
    pub fn height(&self) -> f64 {
        self.height.unwrap_or(0.0)
    }
    pub fn x(&self) -> f64 {
        self.x.unwrap_or(0.0)
    }
    pub fn y(&self) -> f64 {
        self.y.unwrap_or(0.0)
    }
    pub fn rotation(&self) -> f64 {
        self.rotation.unwrap_or(0.0)
    }
    pub fn scale_x(&self) -> f64 {
        self.scale_x.unwrap_or(1.0)
    }
    pub fn scale_y(&self) -> f64 {
        self.scale_y.unwrap_or(1.0)
    }
    pub fn is_weighted(&self) -> bool {
        matches!(self.kind(), AttachmentKind::Weightedmesh | AttachmentKind::Weightedlinkedmesh)
    }
}

pub type AttachmentMap = BTreeMap<String, BTreeMap<String, AttachmentData>>;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Skin {
    pub name: String,
    pub attachments: BTreeMap<String, BTreeMap<String, AttachmentData>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct EventData {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub int: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub float: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub string: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub balance: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BoneTimelines {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotate: Option<Vec<AngleKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translate: Option<Vec<XYKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<Vec<XYKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shear: Option<Vec<XYKey>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SlotTimelines {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Vec<ColorKey>>,
    /// 3.8 name for the same timeline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rgba: Option<Vec<ColorKey>>,
    /// Two-colour slots: one array whose keys carry `light` and `dark` (4.1+ name).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<Vec<TwoColorKey>>,
    /// 3.8 names for the same timeline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rgb2: Option<Vec<TwoColorKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub two_color: Option<Vec<TwoColorKey>>,
    /// 3.8 kept attachment timelines on the slot; 4.1+ moved them to `attachments`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachment: Option<Vec<NameKey>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ConstraintTimelines {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeline: Option<Vec<ConstraintKey>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Animation {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bones: BTreeMap<String, BoneTimelines>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<String, SlotTimelines>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ik: BTreeMap<String, ConstraintTimelines>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub transform: BTreeMap<String, ConstraintTimelines>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub path: BTreeMap<String, ConstraintTimelines>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub physics: BTreeMap<String, ConstraintTimelines>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub deform: BTreeMap<String, BTreeMap<String, Vec<DeformKey>>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attachments: BTreeMap<String, Vec<NameKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draw_order: Option<Vec<DrawOrderKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<EventKey>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AtlasPage {
    pub file: String,
    pub width: f64,
    pub height: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filter: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pma: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AtlasRegion {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub orig_w: f64,
    pub orig_h: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub rotate: bool,
    pub index: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub splits: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pads: Vec<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AtlasFile {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<AtlasPage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<AtlasRegion>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct EditorState {
    pub name: String,
    pub active_skin: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub atlas: Option<AtlasFile>,
    #[serde(skip)]
    pub selection: Vec<String>,
}

impl EditorState {
    /// A blank editor namespace is omitted from exported skeletons, exactly like
    /// the reference implementation deleting the key before writing.
    pub fn is_blank(&self) -> bool {
        self.name.is_empty() && self.active_skin.is_empty() && self.atlas.is_none() && self.selection.is_empty()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Project {
    pub skeleton: SkeletonHeader,
    pub bones: Vec<BoneData>,
    pub slots: Vec<SlotData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ik: Vec<IkData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transform: Vec<TransformData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<PathData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub physics: Vec<PhysicsData>,
    pub skins: Vec<Skin>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<EventData>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub animations: BTreeMap<String, Animation>,
    #[serde(skip_serializing_if = "EditorState::is_blank")]
    pub editor: EditorState,
}

impl Project {
    pub fn new(name: &str) -> Self {
        Self {
            skeleton: SkeletonHeader::default(),
            bones: vec![BoneData { name: "root".into(), ..Default::default() }],
            slots: Vec::new(),
            ik: Vec::new(),
            transform: Vec::new(),
            path: Vec::new(),
            physics: Vec::new(),
            skins: vec![Skin { name: "default".into(), ..Default::default() }],
            events: Vec::new(),
            animations: BTreeMap::new(),
            editor: EditorState { name: name.into(), active_skin: "default".into(), ..Default::default() },
        }
    }

    pub fn from_json_str(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }

    /// Repair broken references so the engine never has to defend against them,
    /// mirroring what the reference implementation normalises on import.
    pub fn normalize(&mut self, name: &str) {
        if self.skeleton.spine.is_none() {
            self.skeleton.spine = Some(SPINE_VERSION.into());
        }
        if self.bones.iter().all(|b| b.name.is_empty()) {
            self.bones = vec![BoneData { name: "root".into(), ..Default::default() }];
        }
        self.bones.retain(|b| !b.name.is_empty());
        let known: Vec<String> = self.bones.iter().map(|b| b.name.clone()).collect();
        for b in &mut self.bones {
            if let Some(parent) = &b.parent {
                if !known.contains(parent) {
                    b.parent = None;
                }
            }
        }
        let fallback = self.bones.first().map(|b| b.name.clone()).unwrap_or_else(|| "root".into());
        self.slots.retain(|s| !s.name.is_empty());
        for s in &mut self.slots {
            if !known.contains(&s.bone) {
                s.bone = fallback.clone();
            }
        }
        self.ik.retain(|c| !c.name.is_empty() && !c.target.is_empty());
        self.transform.retain(|c| !c.name.is_empty() && !c.target.is_empty());
        self.path.retain(|c| !c.name.is_empty() && !c.target.is_empty());
        if self.skins.is_empty() {
            self.skins.push(Skin { name: "default".into(), ..Default::default() });
        }
        if !self.skins.iter().any(|s| s.name == "default") {
            self.skins.push(Skin { name: "default".into(), ..Default::default() });
        }
        if self.editor.name.is_empty() {
            self.editor.name = name.into();
        }
        if self.editor.active_skin.is_empty() || !self.skins.iter().any(|s| s.name == self.editor.active_skin) {
            self.editor.active_skin = "default".into();
        }
    }

    /// Export exactly what the editor writes: no editor state, no empty groups.
    pub fn to_skeleton_json(&self, pretty: bool, version: &str) -> Result<String, serde_json::Error> {
        let mut out = self.clone();
        out.editor = EditorState::default();
        out.skeleton.spine = if version == SPINE_VERSION { None } else { Some(version.to_string()) };
        if pretty {
            serde_json::to_string_pretty(&out)
        } else {
            serde_json::to_string(&out)
        }
    }

    /// Project files keep editor state (bitmaps are re-linked on open, not embedded).
    pub fn to_project_json(&self, pretty: bool) -> Result<String, serde_json::Error> {
        if pretty {
            serde_json::to_string_pretty(self)
        } else {
            serde_json::to_string(self)
        }
    }

    pub fn find_bone(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }

    pub fn find_slot(&self, name: &str) -> Option<usize> {
        self.slots.iter().position(|s| s.name == name)
    }

    pub fn skin(&self, name: Option<&str>) -> Option<&Skin> {
        let want = name.unwrap_or(&self.editor.active_skin);
        self.skins.iter().find(|s| s.name == want).or_else(|| self.skins.first())
    }

    /// The skin an attachment is authored in: active skin first, then `default`.
    pub fn skin_chain(&self) -> Vec<&Skin> {
        let active = self.skins.iter().find(|s| s.name == self.editor.active_skin);
        let default = self.skins.iter().find(|s| s.name == "default");
        match (active, default) {
            (Some(a), Some(d)) if a.name != d.name => vec![a, d],
            (Some(a), _) => vec![a],
            (None, Some(d)) => vec![d],
            (None, None) => Vec::new(),
        }
    }

    pub fn animation_duration(&self, name: &str) -> f64 {
        let Some(anim) = self.animations.get(name) else { return 0.0 };
        let mut max = 0.0_f64;
        let mut bump = |keys: &dyn Fn() -> Vec<f64>| {
            for t in keys() {
                max = max.max(t);
            }
        };
        for tl in anim.bones.values() {
            bump(&|| tl.rotate.as_ref().map(|k| k.iter().map(|k| k.time).collect()).unwrap_or_default());
            for group in [&tl.translate, &tl.scale, &tl.shear].into_iter().flatten() {
                bump(&|| group.iter().map(|k| k.time).collect());
            }
        }
        for tl in anim.slots.values() {
            for group in [&tl.color, &tl.rgba].into_iter().flatten() {
                bump(&|| group.iter().map(|k| k.time).collect());
            }
            for group in [&tl.light, &tl.rgb2, &tl.two_color].into_iter().flatten() {
                bump(&|| group.iter().map(|k| k.time).collect());
            }
            if let Some(keys) = &tl.attachment {
                bump(&|| keys.iter().map(|k| k.time).collect());
            }
        }
        for group in [&anim.ik, &anim.transform, &anim.path, &anim.physics] {
            for tl in group.values() {
                if let Some(keys) = &tl.timeline {
                    bump(&|| keys.iter().map(|k| k.time).collect());
                }
            }
        }
        for slot in anim.deform.values() {
            for keys in slot.values() {
                bump(&|| keys.iter().map(|k| k.time).collect());
            }
        }
        for keys in anim.attachments.values() {
            bump(&|| keys.iter().map(|k| k.time).collect());
        }
        if let Some(keys) = &anim.draw_order {
            bump(&|| keys.iter().map(|k| k.time).collect());
        }
        if let Some(keys) = &anim.events {
            bump(&|| keys.iter().map(|k| k.time).collect());
        }
        max
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_normalisation() {
        let mut p = Project::new("t");
        assert_eq!(p.skeleton.fps(), 30.0);
        assert_eq!(p.skeleton.spine.as_deref(), Some(SPINE_VERSION));
        p.bones.push(BoneData { name: "orphan".into(), parent: Some("ghost".into()), ..Default::default() });
        p.slots.push(SlotData { name: "s".into(), bone: "ghost".into(), ..Default::default() });
        p.editor.active_skin = "nope".into();
        p.normalize("t");
        assert_eq!(p.bones[1].parent, None);
        assert_eq!(p.slots[0].bone, "root");
        assert_eq!(p.editor.active_skin, "default");
    }

    #[test]
    fn skeleton_export_drops_editor_state_and_empty_groups() {
        let p = Project::new("t");
        let json = p.to_skeleton_json(false, SPINE_VERSION).unwrap();
        assert!(!json.contains("editor"));
        assert!(!json.contains("animations"));
        assert!(!json.contains("ik"));
        assert!(!json.contains("spine"), "version is implied when it matches: {json}");
        let other = p.to_skeleton_json(false, "4.1.24").unwrap();
        assert!(other.contains("\"spine\":\"4.1.24\""));
        let back = Project::from_json_str(&json).unwrap();
        assert_eq!(back.bones.len(), 1);
        assert_eq!(back.skins.len(), 1);
    }

    #[test]
    fn linked_and_weighted_kinds_parse() {
        let att: AttachmentData =
            serde_json::from_str(r#"{"type":"weightedmesh","bones":["a"],"vertices":[1,0,0,0,1],"uvs":[0,1],"triangles":[0,0,0]}"#).unwrap();
        assert!(att.is_weighted());
        assert_eq!(att.bones.as_ref().unwrap().len(), 1);
        let region: AttachmentData = serde_json::from_str(r#"{"x":1,"y":2,"width":8,"height":9}"#).unwrap();
        assert_eq!(region.kind(), AttachmentKind::Region);
        assert!(region.kind.is_none());
        let linked: AttachmentData = serde_json::from_str(r#"{"type":"linkedmesh","parent":"body","deform":false}"#).unwrap();
        assert_eq!(linked.kind(), AttachmentKind::Linkedmesh);
        assert_eq!(linked.deform, Some(false));
    }

    #[test]
    fn physics_constraints_and_their_timelines_round_trip() {
        let json = r#"{
          "bones":[{"name":"root"},{"name":"tail","parent":"root","length":40}],
          "slots":[{"name":"s","bone":"tail"}],
          "skins":[{"name":"default","attachments":{}}],
          "physics":[{"name":"phys","bone":"tail","x":1,"y":1,"limit":5000,"fps":60,"mix":0.8,"inertia":1,"strength":100,"damping":0.5,"gravity":10,"wind":2,"mass":1,"somethingNew":42}],
          "animations":{"a":{"physics":{"phys":{"timeline":[{"time":0,"mix":1,"inertia":0.5,"strength":90,"damping":1,"gravity":0,"wind":0,"mass":2}]}}}}
        }"#;
        let mut p = Project::from_json_str(json).unwrap();
        p.normalize("t");
        assert_eq!(p.physics.len(), 1);
        assert_eq!(p.physics[0].bone.as_deref(), Some("tail"), "4.2 physics constrains one bone");
        assert_eq!(p.physics[0].x, Some(1.0));
        assert_eq!(p.physics[0].fps, Some(60));
        assert_eq!(p.physics[0].gravity, Some(10.0));
        assert_eq!(p.physics[0].strength, Some(100.0));
        assert_eq!(p.physics[0].extra.get("somethingNew").and_then(|v| v.as_f64()), Some(42.0), "unknown fields survive");
        let keys = p.animations["a"].physics["phys"].timeline.as_ref().unwrap();
        assert_eq!(keys[0].strength, Some(90.0));
        assert_eq!(keys[0].mass, Some(2.0));

        let text = p.to_skeleton_json(false, SPINE_VERSION).unwrap();
        let back = Project::from_json_str(&text).unwrap();
        assert_eq!(back.physics, p.physics, "physics data survives export/import");
        assert_eq!(back.animations["a"].physics, p.animations["a"].physics, "physics timelines survive too");
    }

    #[test]
    fn reads_the_42_constraint_field_names() {
        // Spine 4.2 renamed the transform/path mix fields and made IK compress/stretch
        // booleans; a file exported by the editor must import cleanly.
        let json = r#"{
          "bones":[{"name":"root"},{"name":"a","parent":"root"},{"name":"b","parent":"a"},{"name":"t","parent":"root"},{"name":"guide","parent":"root"}],
          "slots":[{"name":"g","bone":"guide"}],
          "skins":[{"name":"default","attachments":{}}],
          "ik":[{"name":"ik","bones":["a","b"],"target":"t","compress":true,"stretch":false,"uniform":true}],
          "transform":[{"name":"tc","bones":["a"],"target":"b","mixRotate":0.8,"mixX":0.5,"mixScaleX":0.25,"mixShearY":0.6}],
          "path":[{"name":"pc","bones":["a"],"target":"g","mixRotate":0.7,"mixX":0.9}],
          "animations":{"m":{"transform":{"tc":{"mixRotate":[{"time":0,"value":1}]}}}}
        }"#;
        let p = Project::from_json_str(json).unwrap();
        assert_eq!(p.ik[0].compress, Some(1.0), "bool compress normalises to 1.0");
        assert_eq!(p.ik[0].stretch, Some(0.0));
        assert_eq!(p.transform[0].rotate_mix, Some(0.8), "mixRotate reads");
        assert_eq!(p.transform[0].translate_mix, Some(0.5), "mixX reads");
        assert_eq!(p.transform[0].scale_mix, Some(0.25), "mixScaleX reads");
        assert_eq!(p.transform[0].shear_mix, Some(0.6), "mixShearY reads");
        assert_eq!(p.path[0].rotate_mix, Some(0.7));
        assert_eq!(p.path[0].translate_mix, Some(0.9));

        // The timeline key and the data fields go back out with the 4.2 spellings.
        let text = p.to_skeleton_json(false, SPINE_VERSION).unwrap();
        assert!(text.contains("\"mixRotate\""), "transform mix exports as mixRotate");
        assert!(text.contains("\"compress\":true"), "compress exports as a bool");
    }
}
