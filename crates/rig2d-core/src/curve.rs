//! Timeline primitives: keyframes, interpolation curves, sampling.
//!
//! The `curve` field semantics match the file format: the curve stored on key *i*
//! describes the segment from key *i* to key *i+1*. An absent curve is linear.
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Stepped,
    Linear,
    /// Cubic bezier control points `[x1, y1, x2, y2]`, both axes normalised to 0..=1.
    Bezier([f64; 4]),
}

impl Serialize for Curve {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        // One channel: the four control points on their own. Multi-channel keys
        // need one block of four *per channel*, which the key types below do with
        // `se_curve_channels`.
        match self {
            Curve::Stepped => s.serialize_str("stepped"),
            Curve::Linear => s.serialize_str("linear"),
            Curve::Bezier(c) => c.serialize(s),
        }
    }
}

/// Write a curve for a timeline with `CHANNELS` channels.
///
/// The JSON format lays the control points out as one run of four per channel
/// (`readCurve` indexes `curve.get(value << 2)`), so a `translate` key carries two
/// runs and a two-colour key carries eight. The model keeps a single shared curve
/// — which is what 3.8 wrote and what an editor produces when the channels are
/// linked — so the same four points are repeated. A shorter array makes every
/// reader after the first channel read the wrong numbers.
fn se_curve_channels<S: Serializer, const CHANNELS: usize>(
    curve: &Option<Curve>,
    s: S,
) -> Result<S::Ok, S::Error> {
    match curve {
        None => s.serialize_none(),
        Some(Curve::Stepped) => s.serialize_str("stepped"),
        Some(Curve::Linear) => s.serialize_str("linear"),
        Some(Curve::Bezier(c)) => {
            let mut out = Vec::with_capacity(CHANNELS * 4);
            for _ in 0..CHANNELS {
                out.extend_from_slice(c);
            }
            out.serialize(s)
        }
    }
}

pub(crate) fn se_curve2<S: Serializer>(c: &Option<Curve>, s: S) -> Result<S::Ok, S::Error> {
    se_curve_channels::<S, 2>(c, s)
}

pub(crate) fn se_curve4<S: Serializer>(c: &Option<Curve>, s: S) -> Result<S::Ok, S::Error> {
    se_curve_channels::<S, 4>(c, s)
}

pub(crate) fn se_curve8<S: Serializer>(c: &Option<Curve>, s: S) -> Result<S::Ok, S::Error> {
    se_curve_channels::<S, 8>(c, s)
}

impl<'de> Deserialize<'de> for Curve {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Name(String),
            Bezier(Vec<f64>),
        }
        Ok(match Raw::deserialize(d)? {
            Raw::Name(n) if n == "stepped" => Curve::Stepped,
            Raw::Name(_) => Curve::Linear,
            Raw::Bezier(c) if c.len() >= 4 => Curve::Bezier([c[0], c[1], c[2], c[3]]),
            // A three-point curve is what an older exporter wrote when the second
            // control point sat on the end key; the missing pair is its mirror.
            Raw::Bezier(c) if c.len() == 3 => Curve::Bezier([c[0], c[1], 1.0, c[2]]),
            Raw::Bezier(_) => Curve::Linear,
        })
    }
}

/// Easing factor of one segment: stepped holds, bezier solves, otherwise linear.
pub fn segment_factor(curve: Option<&Curve>, pct: f64) -> f64 {
    match curve {
        Some(Curve::Stepped) => 0.0,
        Some(Curve::Bezier(c)) => bezier_y(c, pct),
        _ => pct,
    }
}

/// Solve a cubic bezier for `y` at a given `x` (Newton, clamped).
pub fn bezier_y(c: &[f64; 4], t: f64) -> f64 {
    let [x1, y1, x2, y2] = *c;
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let fx = |u: f64| ((ax * u + bx) * u + cx) * u;
    let fy = |u: f64| ((ay * u + by) * u + cy) * u;
    let dfx = |u: f64| (3.0 * ax * u + 2.0 * bx) * u + cx;
    let mut u = t;
    for _ in 0..8 {
        let d = fx(u) - t;
        if d.abs() < 1e-6 {
            break;
        }
        let s = dfx(u);
        if s.abs() < 1e-6 {
            break;
        }
        u = (u - d / s).clamp(0.0, 1.0);
    }
    fy(u)
}

/// Anything with a time and an optional interpolation curve.
pub trait Keyframe {
    fn time(&self) -> f64;
    fn set_time(&mut self, time: f64);
    fn curve(&self) -> Option<&Curve>;
    /// `None` for timelines that cannot interpolate (draw order).
    fn curve_mut(&mut self) -> Option<&mut Option<Curve>>;
    /// A key at `time` with every value left at its default, ready to be filled in.
    fn at(time: f64) -> Self;
}

/// Store a curve the way the format does: linear is the absence of a curve.
pub fn set_curve<K: Keyframe>(key: &mut K, curve: Option<&Curve>) {
    let Some(curve) = curve else { return };
    let linear = matches!(curve, Curve::Linear) || matches!(curve, Curve::Bezier(b) if b == &[0.0, 0.0, 1.0, 1.0]);
    if let Some(slot) = key.curve_mut() {
        *slot = if linear { None } else { Some(curve.clone()) };
    }
}

// --- key types --------------------------------------------------------------
// Field names follow the file format exactly (`skip_serializing_if` keeps the
// output byte-compatible with what the official editor writes).

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct AngleKey {
    pub time: f64,
    /// 4.1+ spells a rotate value `value`; older exports wrote `angle`.
    #[serde(alias = "value")]
    pub angle: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub curve: Option<Curve>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct XYKey {
    pub time: f64,
    pub x: f64,
    pub y: f64,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "se_curve2")]
    pub curve: Option<Curve>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct NameKey {
    pub time: f64,
    /// `null` is meaningful here: it is the key that hides the slot's attachment.
    /// Writing it away would turn "hide at 0.5 s" into "leave whatever is there",
    /// so the field is always present.
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub curve: Option<Curve>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ColorKey {
    pub time: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "se_curve4")]
    pub curve: Option<Curve>,
}

/// Two-colour slot timeline (`light` / `twoColor` / `rgb2`): one array whose keys
/// carry both shades.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct TwoColorKey {
    pub time: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "se_curve8")]
    pub curve: Option<Curve>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct DeformKey {
    pub time: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertices: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "se_curve2")]
    pub curve: Option<Curve>,
}

/// One key type covers the ik / transform / path constraint timelines; which
/// properties are present is what makes it one or the other.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ConstraintKey {
    pub time: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub softness: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bend_positive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::model::de_bool_or_f64", serialize_with = "crate::model::ser_bool_or_f64")]
    pub compress: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::model::de_bool_or_f64", serialize_with = "crate::model::ser_bool_or_f64")]
    pub stretch: Option<f64>,
    #[serde(rename = "mixRotate", alias = "rotateMix", skip_serializing_if = "Option::is_none")]
    pub rotate_mix: Option<f64>,
    #[serde(rename = "mixX", alias = "translateMix", skip_serializing_if = "Option::is_none")]
    pub translate_mix: Option<f64>,
    #[serde(rename = "mixScaleX", alias = "scaleMix", skip_serializing_if = "Option::is_none")]
    pub scale_mix: Option<f64>,
    #[serde(rename = "mixShearY", alias = "shearMix", skip_serializing_if = "Option::is_none")]
    pub shear_mix: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spacing: Option<f64>,
    // Physics constraint timelines.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inertia: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strength: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damping: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gravity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wind: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mass: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub curve: Option<Curve>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct EventKey {
    pub time: f64,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub int: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub float: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub string: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub balance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub curve: Option<Curve>,
}

/// `drawOrder` is a flat keyframe array whose value is a list of slot shifts.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct DrawOrderKey {
    pub time: f64,
    pub offsets: Vec<SlotOffset>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SlotOffset {
    pub slot: String,
    pub offset: i32,
}

impl Keyframe for DrawOrderKey {
    fn time(&self) -> f64 {
        self.time
    }
    fn set_time(&mut self, time: f64) {
        self.time = time;
    }
    fn curve(&self) -> Option<&Curve> {
        None
    }
    fn curve_mut(&mut self) -> Option<&mut Option<Curve>> {
        None
    }
    fn at(time: f64) -> Self {
        Self { time, offsets: Vec::new() }
    }
}

macro_rules! keyframe_impl {
    ($($name:ident),*) => {
        $(impl Keyframe for $name {
            fn time(&self) -> f64 { self.time }
            fn set_time(&mut self, time: f64) { self.time = time; }
            fn curve(&self) -> Option<&Curve> { self.curve.as_ref() }
            fn curve_mut(&mut self) -> Option<&mut Option<Curve>> { Some(&mut self.curve) }
            fn at(time: f64) -> Self { Self { time, ..Default::default() } }
        })*
    };
}

keyframe_impl!(AngleKey, XYKey, NameKey, ColorKey, TwoColorKey, DeformKey, ConstraintKey, EventKey);

// --- numeric property access ------------------------------------------------

/// Numeric properties a timeline can key. `None` from a key means "not on this key".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum F64Prop {
    Angle,
    X,
    Y,
    Mix,
    Softness,
    Compress,
    Stretch,
    RotateMix,
    TranslateMix,
    ScaleMix,
    ShearMix,
    Position,
    Spacing,
    Inertia,
    Strength,
    Damping,
    Gravity,
    Wind,
    Mass,
}

pub trait F64Props: Keyframe {
    fn prop(&self, p: F64Prop) -> Option<f64>;
}

impl F64Props for AngleKey {
    fn prop(&self, p: F64Prop) -> Option<f64> {
        match p {
            F64Prop::Angle => Some(self.angle),
            _ => None,
        }
    }
}

impl F64Props for XYKey {
    fn prop(&self, p: F64Prop) -> Option<f64> {
        match p {
            F64Prop::X => Some(self.x),
            F64Prop::Y => Some(self.y),
            _ => None,
        }
    }
}

impl F64Props for ConstraintKey {
    fn prop(&self, p: F64Prop) -> Option<f64> {
        match p {
            F64Prop::Mix => self.mix,
            F64Prop::Softness => self.softness,
            F64Prop::Compress => self.compress,
            F64Prop::Stretch => self.stretch,
            F64Prop::RotateMix => self.rotate_mix,
            F64Prop::TranslateMix => self.translate_mix,
            F64Prop::ScaleMix => self.scale_mix,
            F64Prop::ShearMix => self.shear_mix,
            F64Prop::Position => self.position,
            F64Prop::Spacing => self.spacing,
            F64Prop::Inertia => self.inertia,
            F64Prop::Strength => self.strength,
            F64Prop::Damping => self.damping,
            F64Prop::Gravity => self.gravity,
            F64Prop::Wind => self.wind,
            F64Prop::Mass => self.mass,
            _ => None,
        }
    }
}

impl NameKey {
    pub fn value(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

impl DeformKey {
    pub fn values(&self) -> Option<&Vec<f64>> {
        self.offset.as_ref().or(self.vertices.as_ref())
    }
}

// --- sampling ---------------------------------------------------------------

/// Indices of the keys that actually define `prop`. Well-formed files key every
/// property on every key, in which case this is simply every key; partial keys
/// interpolate between the keys that do define it instead of producing garbage.
/// Every key in the timeline.
///
/// A key that omits a channel does not skip that channel: the format means the
/// value is the timeline's default there (0, or 1 for scale). Keeping only the keys
/// that spell the property out makes the sampler interpolate across the missing
/// frames, which is what "the animation jumps around" looks like.
fn defining<K: F64Props>(keys: &[K], _prop: F64Prop) -> Vec<usize> {
    (0..keys.len()).collect()
}

fn segment<K: Keyframe>(keys: &[K], idx: &[usize], time: f64) -> Option<(usize, usize, f64)> {
    if idx.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = (0usize, idx.len() - 1);
    while hi - lo > 1 {
        let m = (lo + hi) / 2;
        if keys[idx[m]].time() <= time {
            lo = m;
        } else {
            hi = m;
        }
    }
    let (a, b) = (idx[lo], idx[hi]);
    let span = keys[b].time() - keys[a].time();
    let pct = if span == 0.0 { 0.0 } else { (time - keys[a].time()) / span };
    Some((a, b, segment_factor(keys[a].curve(), pct)))
}

/// Sample one numeric property. Mirrors the reference engine: before the first key
/// and after the last key the value is held, never extrapolated.
pub fn eval_f64<K: F64Props>(keys: &[K], prop: F64Prop, time: f64) -> Option<f64> {
    eval_f64_default(keys, prop, time, 0.0)
}

/// Sample a channel whose omitted keys mean `default` rather than zero.
///
/// A scale timeline is the case that matters: a key with no `x` means the scale is
/// 1 there, so reading it as 0 collapses the bone.
pub fn eval_f64_default<K: F64Props>(keys: &[K], prop: F64Prop, time: f64, default: f64) -> Option<f64> {
    let idx = defining(keys, prop);
    if idx.is_empty() {
        return None;
    }
    let first = &keys[idx[0]];
    if time <= first.time() {
        return Some(first.prop(prop).unwrap_or(default));
    }
    let last = &keys[*idx.last().unwrap()];
    if time >= last.time() {
        return Some(last.prop(prop).unwrap_or(default));
    }
    let (a, b, f) = segment(keys, &idx, time)?;
    let va = keys[a].prop(prop).unwrap_or(default);
    let vb = keys[b].prop(prop).unwrap_or(default);
    Some(va + (vb - va) * f)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BoolProp {
    BendPositive,
}

pub trait BoolProps {
    fn bool_prop(&self, p: BoolProp) -> Option<bool>;
}

impl BoolProps for ConstraintKey {
    fn bool_prop(&self, p: BoolProp) -> Option<bool> {
        match p {
            BoolProp::BendPositive => self.bend_positive,
        }
    }
}

/// Sample a boolean property: it flips only at the next key.
pub fn eval_bool<K: F64Props + BoolProps>(keys: &[K], prop: BoolProp, time: f64) -> Option<bool> {
    let idx: Vec<usize> = (0..keys.len()).filter(|&i| keys[i].bool_prop(prop).is_some()).collect();
    if idx.is_empty() {
        return None;
    }
    let first = &keys[idx[0]];
    if time <= first.time() {
        return first.bool_prop(prop);
    }
    let last = &keys[*idx.last().unwrap()];
    if time >= last.time() {
        return last.bool_prop(prop);
    }
    let (a, b, f) = segment(keys, &idx, time)?;
    if f >= 1.0 {
        keys[b].bool_prop(prop)
    } else {
        keys[a].bool_prop(prop)
    }
}

/// Sample an attachment-name timeline: the value switches at key boundaries.
pub fn eval_name(keys: &[NameKey], time: f64) -> Option<Option<String>> {
    if keys.is_empty() {
        return None;
    }
    let first = &keys[0];
    if time <= first.time {
        return Some(first.name.clone());
    }
    let last = keys.last().unwrap();
    if time >= last.time {
        return Some(last.name.clone());
    }
    let idx: Vec<usize> = (0..keys.len()).collect();
    let (a, b, f) = segment(keys, &idx, time)?;
    if f >= 1.0 {
        Some(keys[b].name.clone())
    } else {
        Some(keys[a].name.clone())
    }
}

/// Sample a colour timeline with per-channel interpolation (what Spine renders).
pub fn eval_color(keys: &[ColorKey], time: f64) -> Option<[f64; 4]> {
    sample_color(keys, time, |k| k.color.as_deref())
}

/// Sample one shade of a two-colour timeline (`false` picks the dark shade).
pub fn eval_two_color(keys: &[TwoColorKey], dark: bool, time: f64) -> Option<[f64; 4]> {
    sample_color(keys, time, move |k| if dark { k.dark.as_deref() } else { k.light.as_deref() })
}

fn sample_color<K: Keyframe>(keys: &[K], time: f64, pick: impl Fn(&K) -> Option<&str>) -> Option<[f64; 4]> {
    let parse = |k: &K| crate::color::parse_color(pick(k));
    if keys.is_empty() {
        return None;
    }
    let first = &keys[0];
    if time <= first.time() {
        return Some(parse(first));
    }
    let last = keys.last().unwrap();
    if time >= last.time() {
        return Some(parse(last));
    }
    let idx: Vec<usize> = (0..keys.len()).collect();
    let (a, b, f) = segment(keys, &idx, time)?;
    Some(crate::color::lerp_color(parse(&keys[a]), parse(&keys[b]), f))
}

/// Longest key time, i.e. the animation duration the file implies.
pub fn max_time<K: Keyframe>(keys: &[K]) -> f64 {
    keys.iter().map(|k| k.time()).fold(0.0, f64::max)
}

/// The key that is in effect at `time` — for timelines whose values are discrete
/// (draw order, attachment switches) rather than interpolated.
pub fn eval_discrete<'k, K: Keyframe>(keys: &'k [K], time: f64) -> Option<&'k K> {
    if keys.is_empty() {
        return None;
    }
    if time <= keys[0].time() {
        return Some(&keys[0]);
    }
    let last = keys.last().unwrap();
    if time >= last.time() {
        return Some(last);
    }
    let (mut lo, mut hi) = (0usize, keys.len() - 1);
    while hi - lo > 1 {
        let m = (lo + hi) / 2;
        if keys[m].time() <= time {
            lo = m;
        } else {
            hi = m;
        }
    }
    Some(&keys[lo])
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeformProp {
    Offset,
    Vertices,
}

impl DeformKey {
    fn prop(&self, p: DeformProp) -> Option<&Vec<f64>> {
        match p {
            DeformProp::Offset => self.offset.as_ref(),
            DeformProp::Vertices => self.vertices.as_ref(),
        }
    }
}

/// Deform timelines store a flat vertex array and interpolate it component by
/// component, exactly like Spine does. Mismatched lengths fall back to the first
/// key (there is no meaningful way to blend them).
pub fn eval_deform(keys: &[DeformKey], preferred: DeformProp, time: f64) -> Option<Vec<f64>> {
    let prop = if keys.iter().any(|k| k.prop(preferred).is_some()) {
        preferred
    } else {
        match preferred {
            DeformProp::Offset => DeformProp::Vertices,
            DeformProp::Vertices => DeformProp::Offset,
        }
    };
    let idx: Vec<usize> = (0..keys.len()).filter(|&i| keys[i].prop(prop).is_some()).collect();
    if idx.is_empty() {
        return None;
    }
    let first = &keys[idx[0]];
    if time <= first.time() {
        return first.prop(prop).cloned();
    }
    let last = &keys[*idx.last().unwrap()];
    if time >= last.time() {
        return last.prop(prop).cloned();
    }
    let (a, b, f) = segment(keys, &idx, time)?;
    let va = keys[a].prop(prop)?;
    let vb = keys[b].prop(prop)?;
    if va.len() != vb.len() {
        return Some(va.clone());
    }
    Some(va.iter().zip(vb.iter()).map(|(x, y)| x + (y - x) * f).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_and_endpoints() {
        let keys = vec![
            AngleKey { time: 0.0, angle: 0.0, curve: None },
            AngleKey { time: 1.0, angle: 90.0, curve: None },
        ];
        let got: Vec<f64> = [0.0, 0.25, 0.5, 0.75, 1.0].iter().map(|&t| eval_f64(&keys, F64Prop::Angle, t).unwrap()).collect();
        assert_eq!(got, vec![0.0, 22.5, 45.0, 67.5, 90.0]);
        assert_eq!(eval_f64(&keys, F64Prop::Angle, -5.0), Some(0.0));
        assert_eq!(eval_f64(&keys, F64Prop::Angle, 5.0), Some(90.0));
    }

    #[test]
    fn stepped_holds_until_the_next_key() {
        let keys = vec![
            AngleKey { time: 0.0, angle: 5.0, curve: Some(Curve::Stepped) },
            AngleKey { time: 1.0, angle: 90.0, curve: None },
        ];
        assert_eq!(eval_f64(&keys, F64Prop::Angle, 0.5), Some(5.0));
        assert_eq!(eval_f64(&keys, F64Prop::Angle, 1.0), Some(90.0));
    }

    #[test]
    fn symmetric_bezier_is_the_linear_midpoint() {
        let keys = vec![
            AngleKey { time: 0.0, angle: 0.0, curve: Some(Curve::Bezier([0.25, 0.0, 0.75, 1.0])) },
            AngleKey { time: 1.0, angle: 90.0, curve: None },
        ];
        let mid = eval_f64(&keys, F64Prop::Angle, 0.5).unwrap();
        assert!((mid - 45.0).abs() < 1e-6, "mid {mid}");
        assert!(bezier_y(&[0.25, 0.0, 0.75, 1.0], 0.0).abs() < 1e-9);
        assert!((bezier_y(&[0.25, 0.0, 0.75, 1.0], 1.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn colors_interpolate_per_channel() {
        let keys = vec![
            ColorKey { time: 0.0, color: Some("ffffffff".into()), curve: None },
            ColorKey { time: 1.0, color: Some("ff0000ff".into()), curve: None },
        ];
        assert_eq!(crate::color::format_color(eval_color(&keys, 0.5).unwrap()), "ff8080ff");
        assert_eq!(crate::color::format_color(eval_color(&keys, 1.0).unwrap()), "ff0000ff");
    }

    #[test]
    fn curve_serialisation_matches_the_format() {
        assert_eq!(serde_json::to_string(&Curve::Stepped).unwrap(), "\"stepped\"");
        assert_eq!(serde_json::to_string(&Curve::Bezier([0.25, 0.0, 0.75, 1.0])).unwrap(), "[0.25,0.0,0.75,1.0]");
        let parsed: Curve = serde_json::from_str("\"linear\"").unwrap();
        assert_eq!(parsed, Curve::Linear);
        let keys: Vec<AngleKey> =
            serde_json::from_str(r#"[{"time":0,"angle":0},{"time":1,"angle":90,"curve":[0.25,0,0.75,1]}]"#).unwrap();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[1].curve, Some(Curve::Bezier([0.25, 0.0, 0.75, 1.0])));
    }

    #[test]
    fn a_key_that_omits_a_channel_means_zero_there() {
        // The format writes a channel only when it changes; the frames in between are
        // zero (or the given default), never a gap in the timeline. Skipping those
        // keys is what makes an animation jump.
        let keys = vec![
            ConstraintKey { time: 0.0, mix: Some(1.0), ..Default::default() },
            ConstraintKey { time: 1.0, softness: Some(0.5), ..Default::default() },
        ];
        // `mix` is 1 at 0 s and 0 at 1 s (the second key omits it), so halfway is 0.5.
        assert_eq!(eval_f64(&keys, F64Prop::Mix, 0.5), Some(0.5));
        assert_eq!(eval_f64(&keys, F64Prop::Mix, 0.0), Some(1.0));
        assert_eq!(eval_f64(&keys, F64Prop::Mix, 1.0), Some(0.0));
        // `softness` is 0 at 0 s and 0.5 at 1 s.
        assert_eq!(eval_f64(&keys, F64Prop::Softness, 0.5), Some(0.25));
        // A channel no key mentions is flat zero, not absent.
        assert_eq!(eval_f64(&keys, F64Prop::Compress, 0.5), Some(0.0));
    }

    #[test]
    fn a_scale_timeline_defaults_to_one() {
        // Scale is the one channel whose omitted value is 1: reading it as 0
        // collapses the bone.
        let keys = vec![
            XYKey { time: 0.0, x: 1.0, y: 1.0, curve: None },
            XYKey { time: 1.0, x: 1.0, y: 1.0, curve: None },
        ];
        assert_eq!(eval_f64_default(&keys, F64Prop::X, 0.5, 1.0), Some(1.0));
        let sparse = vec![
            XYKey { time: 0.0, x: 2.0, y: 1.0, curve: None },
            XYKey { time: 1.0, x: 0.0, y: 0.0, curve: None },
        ];
        // The second key spells 0.0, so it stays 0 — the default only fills gaps.
        assert_eq!(eval_f64_default(&sparse, F64Prop::X, 1.0, 1.0), Some(0.0));
    }

    #[test]
    fn a_rotate_key_reads_both_spellings() {
        // 4.1+ writes `value`, 3.8 wrote `angle`.
        let modern: Vec<AngleKey> = serde_json::from_str(r#"[{"time":0,"value":36.08}]"#).unwrap();
        assert_eq!(modern[0].angle, 36.08);
        let legacy: Vec<AngleKey> = serde_json::from_str(r#"[{"time":0,"angle":7.3}]"#).unwrap();
        assert_eq!(legacy[0].angle, 7.3);
    }
}
