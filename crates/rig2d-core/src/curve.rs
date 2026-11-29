//! Timeline primitives: keyframes, interpolation curves, sampling.
//!
//! The `curve` field semantics match the file format: the curve stored on key *i*
//! describes the segment from key *i* to key *i+1*. An absent curve is linear.
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Stepped,
    Linear,
    /// 3.8 wrote one run of four **normalised** handles shared by every channel
    /// (`setCurve` works with unit endpoints). 4.x writes absolute coordinates, one
    /// run per channel. Mixing the two conventions is why a 3.8 rig animated
    /// smoothly in the old build and jumped in the new one, and vice versa.
    BezierUnit(Vec<f64>),
    /// Cubic bezier control points, both axes normalised to 0..=1.
    ///
    /// A multi-channel timeline stores one run of four *per channel*
    /// (`readCurve` indexes `curve.get(value << 2)`), so a `translate` key holds
    /// eight numbers. Keeping only the first four silently gave the `y` channel the
    /// `x` channel's easing.
    Bezier(Vec<f64>),
}

impl Curve {
    /// Control points of one channel, or `None` when this curve has no such channel.
    pub fn channel(&self, ch: usize) -> Option<[f64; 4]> {
        match self {
            Curve::BezierUnit(c) => {
                if c.len() >= 4 {
                    Some([c[0], c[1], c[2], c[3]])
                } else {
                    None
                }
            }
            Curve::Bezier(c) => {
                let o = ch * 4;
                if c.len() >= o + 4 {
                    Some([c[o], c[o + 1], c[o + 2], c[o + 3]])
                } else if c.len() >= 4 {
                    // Shorter than the timeline's channel count: the writer shared one
                    // run across every channel.
                    Some([c[0], c[1], c[2], c[3]])
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

impl Serialize for Curve {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        // One channel: the four control points on their own. Multi-channel keys
        // need one block of four *per channel*, which the key types below do with
        // `se_curve_channels`.
        match self {
            Curve::Stepped => s.serialize_str("stepped"),
            Curve::Linear => s.serialize_str("linear"),
            Curve::BezierUnit(c) => c.serialize(s),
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
        // A 3.8 curve is one shared run, written back the way 3.8 wrote it.
        Some(Curve::BezierUnit(c)) => c.serialize(s),
        Some(Curve::Bezier(c)) => {
            let mut out = Vec::with_capacity(CHANNELS * 4);
            for ch in 0..CHANNELS {
                match Curve::Bezier(c.clone()).channel(ch) {
                    Some(q) => out.extend_from_slice(&q),
                    None => out.extend_from_slice(&[c[0], c[1], c[2], c[3]]),
                }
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
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Marked {
            Unit { unit: Vec<f64> },
        }
        let raw = serde_json::Value::deserialize(d)?;
        if let Ok(m @ Marked::Unit { .. }) = Marked::deserialize(raw.clone()) {
            let Marked::Unit { unit } = m;
            return Ok(Curve::BezierUnit(unit));
        }
        Ok(match Raw::deserialize(raw).map_err(|e| serde::de::Error::custom(e.to_string()))? {
            Raw::Name(n) if n == "stepped" => Curve::Stepped,
            Raw::Name(_) => Curve::Linear,
            Raw::Bezier(c) if c.len() >= 4 => Curve::Bezier(c),
            // A three-point curve is what an older exporter wrote when the second
            // control point sat on the end key; the missing pair is its mirror.
            Raw::Bezier(c) if c.len() == 3 => Curve::Bezier(vec![c[0], c[1], 1.0, c[2]]),
            Raw::Bezier(_) => Curve::Linear,
        })
    }
}

/// Evaluate a cubic bezier whose control points live in **time/value space**.
///
/// The file stores `[cx1, cy1, cx2, cy2]` as absolute coordinates, not the
/// normalised 0..1 handles a CSS-style easing would use: a rotate key from -32.82°
/// to -70.59° carries `cy1 = -42.69`. The reference (`CurveTimeline.setBezier`)
/// flattens the curve into nine samples by forward differencing, then
/// (`getBezierValue`) reads them back with plain linear interpolation — which is
/// what a player actually shows. Reproducing that here keeps the editor and the
/// game in step; solving the cubic analytically instead drifts far from it when the
/// handles are steep, and a steep handle is exactly what a hand-tuned ease-out has.
pub fn bezier_value(q: [f64; 4], time1: f64, value1: f64, time2: f64, value2: f64, time: f64) -> f64 {
    let [cx1, cy1, cx2, cy2] = q;
    let tmpx = (time1 - cx1 * 2.0 + cx2) * 0.03;
    let tmpy = (value1 - cy1 * 2.0 + cy2) * 0.03;
    let dddx = ((cx1 - cx2) * 3.0 - time1 + time2) * 0.006;
    let dddy = ((cy1 - cy2) * 3.0 - value1 + value2) * 0.006;
    let mut ddx = tmpx * 2.0 + dddx;
    let mut ddy = tmpy * 2.0 + dddy;
    let mut dx = (cx1 - time1) * 0.3 + tmpx + dddx * 0.16666667;
    let mut dy = (cy1 - value1) * 0.3 + tmpy + dddy * 0.16666667;
    let mut x = time1 + dx;
    let mut y = value1 + dy;

    let mut sx = [0.0f64; 9];
    let mut sy = [0.0f64; 9];
    for i in 0..9 {
        sx[i] = x;
        sy[i] = y;
        dx += ddx;
        dy += ddy;
        ddx += dddx;
        ddy += dddy;
        x += dx;
        y += dy;
    }

    let along = |x0: f64, y0: f64, x1: f64, y1: f64| -> f64 {
        let span = x1 - x0;
        if span.abs() < 1e-12 {
            y1
        } else {
            y0 + (time - x0) / span * (y1 - y0)
        }
    };

    if sx[0] > time {
        return along(time1, value1, sx[0], sy[0]);
    }
    for i in 1..9 {
        if sx[i] >= time {
            return along(sx[i - 1], sy[i - 1], sx[i], sy[i]);
        }
    }
    along(sx[8], sy[8], time2, value2)
}

/// Value of one channel of the segment between keys `a` and `b`.
pub fn segment_value<K: F64Props>(
    keys: &[K],
    a: usize,
    b: usize,
    time: f64,
    prop: F64Prop,
    default: f64,
) -> f64 {
    let t0 = keys[a].time();
    let t1 = keys[b].time();
    let v0 = keys[a].prop(prop).unwrap_or(default);
    let v1 = keys[b].prop(prop).unwrap_or(default);
    match keys[a].curve() {
        Some(Curve::Stepped) => v0,
        Some(c @ Curve::BezierUnit(_)) => match c.channel(0) {
            Some(q) => {
                let f = bezier_value(q, 0.0, 0.0, 1.0, 1.0, linear_pct(t0, t1, time));
                v0 + (v1 - v0) * f
            }
            None => v0 + (v1 - v0) * linear_pct(t0, t1, time),
        },
        Some(c @ Curve::Bezier(_)) => match c.channel(prop.channel()) {
            Some(q) => bezier_value(q, t0, v0, t1, v1, time),
            None => v0 + (v1 - v0) * linear_pct(t0, t1, time),
        },
        _ => v0 + (v1 - v0) * linear_pct(t0, t1, time),
    }
}

fn linear_pct(t0: f64, t1: f64, time: f64) -> f64 {
    let span = t1 - t0;
    if span == 0.0 {
        0.0
    } else {
        (time - t0) / span
    }
}

/// Kept for the graph view, which draws normalised easing.
pub fn segment_factor(curve: Option<&Curve>, channel: usize, pct: f64) -> f64 {
    match curve {
        Some(Curve::Stepped) => 0.0,
        Some(c @ Curve::BezierUnit(_)) => match c.channel(0) {
            Some(q) => bezier_value(q, 0.0, 0.0, 1.0, 1.0, pct),
            None => pct,
        },
        Some(c @ Curve::Bezier(_)) => match c.channel(channel) {
            Some(q) => bezier_value(q, 0.0, 0.0, 1.0, 1.0, pct),
            None => pct,
        },
        _ => pct,
    }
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
    let linear = matches!(curve, Curve::Linear)
        || matches!(curve, Curve::Bezier(_) if curve.channel(0) == Some([0.0, 0.0, 1.0, 1.0]));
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
impl F64Prop {
    /// Which channel of the timeline's curve this property reads.
    ///
    /// Bone timelines carry one run for `x` and another for `y`. Constraint
    /// timelines carry one run **per property**, in the order the reference reads
    /// them: an IK key with eight numbers is `mix` then `softness`, and reading
    /// `softness` off channel 0 gives it the `mix` easing.
    pub fn channel(self) -> usize {
        match self {
            F64Prop::Y | F64Prop::Softness | F64Prop::TranslateMix | F64Prop::Spacing => 1,
            F64Prop::ScaleMix => 2,
            F64Prop::ShearMix => 3,
            _ => 0,
        }
    }

    /// `compress` and `stretch` are booleans in the reference: `IkConstraintTimeline`
    /// takes the frame's value as is and never interpolates it.
    pub fn stepped(self) -> bool {
        matches!(self, F64Prop::Compress | F64Prop::Stretch)
    }
}

/// Every key in the timeline.
///
/// A key that omits a channel does not skip that channel: the format means the
/// value is the timeline's default there (0, or 1 for scale). Keeping only the keys
/// that spell the property out makes the sampler interpolate across the missing
/// frames, which is what "the animation jumps around" looks like.
fn defining<K: F64Props>(keys: &[K], _prop: F64Prop) -> Vec<usize> {
    (0..keys.len()).collect()
}

/// Index pair of the keys that bracket 	ime, without any easing applied.
fn segment_idx<K: Keyframe>(idx: &[usize], keys: &[K], time: f64) -> Option<(usize, usize)> {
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
    Some((idx[lo], idx[hi]))
}

fn segment<K: Keyframe>(keys: &[K], idx: &[usize], time: f64, channel: usize) -> Option<(usize, usize, f64)> {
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
    Some((a, b, segment_factor(keys[a].curve(), channel, pct)))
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
    let (a, b) = segment_idx(&idx, keys, time)?;
    Some(segment_value(keys, a, b, time, prop, default))
}

/// The value in force at `time` for a channel the reference never interpolates.
pub fn eval_f64_stepped<K: F64Props>(keys: &[K], prop: F64Prop, time: f64, default: f64) -> Option<f64> {
    if keys.is_empty() {
        return None;
    }
    let mut value = keys[0].prop(prop).unwrap_or(default);
    for k in keys {
        if k.time() > time {
            break;
        }
        value = k.prop(prop).unwrap_or(default);
    }
    Some(value)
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
    let (a, b, f) = segment(keys, &idx, time, 0)?;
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
    let (a, b, f) = segment(keys, &idx, time, 0)?;
    if f >= 1.0 {
        Some(keys[b].name.clone())
    } else {
        Some(keys[a].name.clone())
    }
}

/// Sample a colour timeline with per-channel interpolation (what Spine renders).
pub fn eval_color(keys: &[ColorKey], time: f64) -> Option<[f64; 4]> {
    sample_color(keys, time, 0, |k| k.color.as_deref())
}

/// Sample one shade of a two-colour timeline (`false` picks the dark shade).
pub fn eval_two_color(keys: &[TwoColorKey], dark: bool, time: f64) -> Option<[f64; 4]> {
    // A two-colour key lays out the light shade's four runs first, then the dark's.
    let base = if dark { 4 } else { 0 };
    sample_color(keys, time, base, move |k| if dark { k.dark.as_deref() } else { k.light.as_deref() })
}

fn sample_color<K: Keyframe>(
    keys: &[K],
    time: f64,
    base_channel: usize,
    pick: impl Fn(&K) -> Option<&str>,
) -> Option<[f64; 4]> {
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
    let (a, b, _) = segment(keys, &idx, time, 0)?;
    let ca = parse(&keys[a]);
    let cb = parse(&keys[b]);
    let mut out = [0.0f64; 4];
    for ch in 0..4 {
        let f = segment_factor(keys[a].curve(), base_channel + ch, {
            // Recompute the segment's `pct` for this channel's own easing.
            let span = keys[b].time() - keys[a].time();
            if span == 0.0 {
                0.0
            } else {
                (time - keys[a].time()) / span
            }
        });
        out[ch] = ca[ch] + (cb[ch] - ca[ch]) * f;
    }
    Some(out)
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
    let (a, b, f) = segment(keys, &idx, time, 0)?;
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
    fn bezier_handles_live_in_time_value_space() {
        // A real spineboy key: rotate -32.82 to -70.59 over 0.1 s, handles
        // [0.035, -42.69, 0.057, -70.49]. The handle values are degrees, not 0..1
        // fractions, which is the whole point.
        let q = [0.035, -42.69, 0.057, -70.49];
        let at = |t: f64| bezier_value(q, 0.0, -32.82, 0.1, -70.59, t);
        assert!((at(0.0) + 32.82).abs() < 1e-6, "start {}", at(0.0));
        assert!((at(0.1) + 70.59).abs() < 1e-4, "end {}", at(0.1));
        // Monotone and inside the key range: this curve is an ease, not an overshoot.
        let mut prev = at(0.0);
        for i in 1..=20 {
            let v = at(i as f64 / 200.0);
            assert!(v <= prev + 1e-6, "not monotone at {i}: {v} after {prev}");
            assert!((-70.59..=-32.82).contains(&v));
            prev = v;
        }
    }

    #[test]
    fn a_curve_without_handles_is_linear() {
        let keys = vec![
            AngleKey { time: 0.0, angle: 0.0, curve: None },
            AngleKey { time: 1.0, angle: 90.0, curve: None },
        ];
        assert!((eval_f64(&keys, F64Prop::Angle, 0.5).unwrap() - 45.0).abs() < 1e-9);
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
        assert_eq!(serde_json::to_string(&Curve::Bezier(vec![0.25, 0.0, 0.75, 1.0])).unwrap(), "[0.25,0.0,0.75,1.0]");
        let parsed: Curve = serde_json::from_str("\"linear\"").unwrap();
        assert_eq!(parsed, Curve::Linear);
        let keys: Vec<AngleKey> =
            serde_json::from_str(r#"[{"time":0,"angle":0},{"time":1,"angle":90,"curve":[0.25,0,0.75,1]}]"#).unwrap();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[1].curve, Some(Curve::Bezier(vec![0.25, 0.0, 0.75, 1.0])));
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
