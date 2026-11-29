//! Spine binary skeleton (`.skel`) reader and writer.
//!
//! The binary format is Spine's compact serialisation of exactly the same
//! "skeleton data" the JSON document holds, so this module is a second codec for
//! [`crate::model::Project`] and nothing else — there is no second data model.
//!
//! Wire format reference: `SkeletonBinary.java` from spine-runtimes 4.2, plus the
//! published "Binary export format" page. Everything is **big endian**: a `float`
//! is a 32 bit IEEE-754 value in 4 big-endian bytes, an `int` is 4 big-endian
//! bytes, `byte`/`boolean` is one byte. The two variable-length integer encodings
//! are libgdx's `DataInput.readInt`:
//!
//! * `varint+` (`read_int(true)`) — 7 bits per byte, low groups first, MSB set
//!   while more bytes follow. Used for counts, indices and lengths.
//! * `varint-` (`read_int(false)`) — the same encoding of the zig-zag mapped
//!   value, used where negatives are common (event integers).
//!
//! A **string** is a `varint+` byte count: `0` is `null`, `1` is `""`, otherwise
//! `count - 1` UTF-8 bytes. A **ref string** is a `varint+` index into the shared
//! string table that follows the header: `0` is `null`, else `table[index - 1]`.
//!
//! Timeline frames are *interleaved*: the reference reader consumes frame `i`,
//! then frame `i + 1`, then the curve that spans them. This module reads and
//! writes in exactly that order.
//!
//! # Version support
//!
//! * **`4.2.x` — read and write.** That is the layout implemented here: bones
//!   carry an `inherit` byte, the header carries `referenceScale`, constraints
//!   use packed flag bytes, the `inherit` bone timeline and physics constraints
//!   exist, and sequences carry no presence flag.
//! * An absent/empty version string is read and written as 4.2 — the reference
//!   reader has no version gate, it simply follows its own 4.2 layout.
//! * `3.8.x`, `4.0.x` and `4.1.x` are **rejected with a readable error** instead
//!   of being mis-parsed, because those layouts differ structurally and not just
//!   numerically: 3.x/4.0 store a `transform` enum varint per bone and send the
//!   vertex count outside the vertex block, while 4.1 writes a presence boolean
//!   before every sequence, orders mesh fields differently, and encodes IK
//!   constraints as loose booleans. Running this reader over them would produce
//!   silent garbage rather than an error. Re-export such projects from Spine 4.2.
//!
//! # Deliberate limitations
//!
//! The model is JSON-shaped; a few binary fields have no home in it and are
//! dropped or normalised (everything else in the format is preserved). Each item
//! below is pinned by a test in `tests/skel.rs`.
//!
//! Dropped on read:
//!
//! * `visible` on bones and slots, bone `icon`, skin colours.
//! * Per-skin bone and constraint requirements (`skinRequired` / skin `bones`).
//! * Attachment sequences (`count`/`start`/`digits`/`setup`) and the sequence
//!   timeline — the model has no sequence fields.
//! * The `inherit` bone timeline (no model channel for it).
//! * The legacy 3.8 `inheritRotation`/`inheritScale` bone booleans: the 4.2 wire
//!   carries the single `inherit` byte that the model stores as `transform`, so a
//!   decoded bone reports the mode and leaves the booleans unset.
//! * `scaleX`/`scaleY` on path constraints: the model has no fields for the
//!   constraint's own scale, so they are not written.
//! * Per-channel Bézier curves: the model stores one `curve` per key, so a
//!   multi-channel timeline keeps channel 0's handles and the writer repeats them
//!   for every channel (which is what the editor produces when the handles match).
//! * A curve set on the **last** key of a timeline: there is no segment after it,
//!   so the wire has nowhere to put it and it reads back as `None`.
//! * More than one timeline channel per path or physics constraint: the model
//!   keeps a single `timeline` array per constraint, while the wire gives
//!   `position`/`spacing`/`mix` (and the eight physics channels) their own
//!   timelines. The last one read wins.
//! * The weighting of a linked mesh: the wire has one linked-mesh type and
//!   inherits the weights from the parent mesh, so a weighted linked mesh reads
//!   back as `Linkedmesh` (the parent still identifies it).
//! * Alpha on the dark shade of a slot or of a two-colour timeline key: the wire
//!   stores three bytes, so the alpha always reads back as fully opaque. A slot's
//!   *light* shade is its `color`; there is no separate light field.
//!
//! Normalised on read (the value is preserved, the spelling is not):
//!
//! * Deform keys: the wire stores a start index plus the run of non-zero offsets,
//!   so a frame of zeroes comes back as an empty offset list and leading/trailing
//!   zeroes are trimmed. A missing offset means zero, so playback is unchanged.
//! * Event `int`/`float` are unconditional on the wire, so they always read back
//!   as numbers (the defaults being `0`); `string`/`volume`/`balance` stay optional.
//! * Fields the wire always carries (a bone transform, a slot colour, mesh edges,
//!   image sizes) come back filled in even when the source project left them out.
//! * A physics constraint's `fps` is stored as an unsigned byte, so values above
//!   255 cannot be represented.
//!
//! Attachment timelines are written from `animation.slots.<slot>.attachment` and
//! from `animation.attachments.<slot>` (both are the same binary block); on read
//! they land in `animation.slots.<slot>.attachment`, which is what the runtime
//! already consults.

use crate::color::{format_color, parse_color};
use crate::curve::{AngleKey, ColorKey, ConstraintKey, Curve, DeformKey, DrawOrderKey, EventKey, NameKey, SlotOffset, TwoColorKey, XYKey};
use crate::model::{
    Animation, AttachmentData, AttachmentKind, BoneData, BoneTimelines, ConstraintTimelines, EditorState, EventData, IkData, PathData,
    PhysicsData, Project, SkeletonHeader, Skin, SlotData, SlotTimelines, TransformData, SPINE_VERSION,
};
use std::collections::BTreeMap;

// --- constants (SkeletonBinary.java) ----------------------------------------

const BONE_ROTATE: u8 = 0;
const BONE_TRANSLATE: u8 = 1;
const BONE_SCALE: u8 = 4;
const BONE_SHEAR: u8 = 7;
const BONE_INHERIT: u8 = 10;

const SLOT_ATTACHMENT: u8 = 0;
const SLOT_RGBA: u8 = 1;
const SLOT_RGB: u8 = 2;
const SLOT_RGBA2: u8 = 3;
const SLOT_RGB2: u8 = 4;
const SLOT_ALPHA: u8 = 5;

const ATTACHMENT_DEFORM: u8 = 0;
const ATTACHMENT_SEQUENCE: u8 = 1;

const PATH_POSITION: u8 = 0;
const PATH_SPACING: u8 = 1;
const PATH_MIX: u8 = 2;

const PHYSICS_INERTIA: u8 = 0;
const PHYSICS_STRENGTH: u8 = 1;
const PHYSICS_DAMPING: u8 = 2;
const PHYSICS_MASS: u8 = 4;
const PHYSICS_WIND: u8 = 5;
const PHYSICS_GRAVITY: u8 = 6;
const PHYSICS_MIX: u8 = 7;
const PHYSICS_RESET: u8 = 8;

const CURVE_LINEAR: u8 = 0;
const CURVE_STEPPED: u8 = 1;
const CURVE_BEZIER: u8 = 2;

const ATTACHMENT_REGION: u8 = 0;
const ATTACHMENT_BOUNDINGBOX: u8 = 1;
const ATTACHMENT_MESH: u8 = 2;
const ATTACHMENT_LINKEDMESH: u8 = 3;
const ATTACHMENT_PATH: u8 = 4;
const ATTACHMENT_POINT: u8 = 5;
const ATTACHMENT_CLIPPING: u8 = 6;

/// Bit 8: a separate attachment `name` follows. Bit 16/32/64/128 mean different
/// things per attachment type, so they are named per use below.
const AF_NAME: u8 = 8;

const INHERIT_NAMES: [&str; 5] = ["normal", "onlyTranslation", "noRotationOrReflection", "noScale", "noScaleOrReflection"];
const BLEND_NAMES: [&str; 4] = ["normal", "additive", "multiply", "screen"];
const POSITION_MODES: [&str; 2] = ["fixed", "percent"];
const SPACING_MODES: [&str; 4] = ["length", "fixed", "percent", "proportional"];
const ROTATE_MODES: [&str; 3] = ["tangent", "chain", "chainScale"];

fn index_of(table: &[&str], name: Option<&str>, fallback: usize) -> usize {
    name.and_then(|n| table.iter().position(|e| e.eq_ignore_ascii_case(n))).unwrap_or(fallback)
}

fn name_at(table: &[&str], index: usize) -> String {
    table.get(index).copied().unwrap_or(table[0]).to_string()
}

fn channel_byte(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn rgba8888_to_hex(value: i32) -> String {
    let v = value as u32;
    format!("{:02x}{:02x}{:02x}{:02x}", (v >> 24) & 0xff, (v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff)
}

fn rgb888_to_hex(value: i32) -> String {
    let v = value as u32;
    format!("{:02x}{:02x}{:02x}", (v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff)
}

fn hex_to_rgba8888(hex: Option<&str>) -> i32 {
    let c = parse_color(hex);
    ((channel_byte(c[0]) as i32) << 24) | ((channel_byte(c[1]) as i32) << 16) | ((channel_byte(c[2]) as i32) << 8) | channel_byte(c[3]) as i32
}

fn hex_to_rgb888(hex: &str) -> i32 {
    let c = parse_color(Some(hex));
    ((channel_byte(c[0]) as i32) << 16) | ((channel_byte(c[1]) as i32) << 8) | channel_byte(c[2]) as i32
}

// --- hash <-> text ----------------------------------------------------------

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(B64[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(B64[n as usize & 63] as char);
        }
    }
    out
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for byte in text.bytes().filter(|b| *b != b'=' && !b.is_ascii_whitespace()) {
        let value = B64.iter().position(|c| *c == byte)? as u32;
        acc = acc << 6 | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// The header hash is an 8 byte value. Spine's JSON stores it base64url without
/// padding (`"dr3Kr/vMgPA"`); the Java reader exposes it as a decimal `long`.
/// Both spellings are accepted; anything unparseable becomes `0` (= absent).
fn encode_hash(text: Option<&str>) -> i64 {
    let Some(text) = text.map(str::trim).filter(|t| !t.is_empty()) else { return 0 };
    if let Some(bytes) = base64_decode(text) {
        if bytes.len() == 8 {
            let mut buf = [0u8; 8];
            buf.copy_from_slice(&bytes);
            return i64::from_be_bytes(buf);
        }
    }
    text.parse::<i64>().unwrap_or(0)
}

fn decode_hash(value: i64) -> Option<String> {
    (value != 0).then(|| base64_encode(&value.to_be_bytes()))
}

/// Reject layouts this codec does not implement, with a readable reason.
fn check_version(version: &str) -> Result<(), String> {
    if version.is_empty() {
        return Ok(());
    }
    let mut parts = version.split('.');
    let major = parts.next().and_then(|p| p.parse::<u32>().ok());
    let minor = parts.next().and_then(|p| p.parse::<u32>().ok());
    match (major, minor) {
        (Some(4), Some(2)) => Ok(()),
        (Some(3), _) | (Some(4), Some(0)) | (Some(4), Some(1)) => Err(format!(
            "skel: Spine {version} uses an older binary layout (per-bone transform varint, per-sequence presence flag, \
             different mesh field order) that this reader does not decode; only 4.2.x is supported. \
             Re-export the project from Spine 4.2."
        )),
        _ => Err(format!(
            "skel: Spine {version} is not supported; this codec implements the 4.2 binary format \
             (4.2.x is accepted, as is an absent version string)."
        )),
    }
}

// --- reader -----------------------------------------------------------------

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
    strings: Vec<String>,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0, strings: Vec::new() }
    }

    fn need(&self, n: usize) -> Result<(), String> {
        if self.offset + n > self.bytes.len() {
            return Err(format!(
                "skel: unexpected end of file at byte {} (needed {n} more bytes, file is {})",
                self.offset,
                self.bytes.len()
            ));
        }
        Ok(())
    }

    fn byte(&mut self) -> Result<u8, String> {
        self.need(1)?;
        let b = self.bytes[self.offset];
        self.offset += 1;
        Ok(b)
    }

    fn boolean(&mut self) -> Result<bool, String> {
        Ok(self.byte()? != 0)
    }

    fn int(&mut self) -> Result<i32, String> {
        self.need(4)?;
        let b = &self.bytes[self.offset..self.offset + 4];
        self.offset += 4;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn long(&mut self) -> Result<i64, String> {
        self.need(8)?;
        let b = &self.bytes[self.offset..self.offset + 8];
        self.offset += 8;
        Ok(i64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }

    fn f32(&mut self) -> Result<f64, String> {
        self.need(4)?;
        let b = &self.bytes[self.offset..self.offset + 4];
        self.offset += 4;
        Ok(f32::from_bits(u32::from_be_bytes([b[0], b[1], b[2], b[3]])) as f64)
    }

    /// libgdx `DataInput.readInt(optimizePositive)`.
    fn raw_varint(&mut self) -> Result<u32, String> {
        let mut b = self.byte()? as u32;
        let mut value = b & 0x7F;
        if b & 0x80 != 0 {
            b = self.byte()? as u32;
            value |= (b & 0x7F) << 7;
            if b & 0x80 != 0 {
                b = self.byte()? as u32;
                value |= (b & 0x7F) << 14;
                if b & 0x80 != 0 {
                    b = self.byte()? as u32;
                    value |= (b & 0x7F) << 21;
                    if b & 0x80 != 0 {
                        b = self.byte()? as u32;
                        value |= (b & 0x7F) << 28;
                    }
                }
            }
        }
        Ok(value)
    }

    /// `varint+`: counts, indices, lengths.
    fn vuint(&mut self) -> Result<usize, String> {
        Ok(self.raw_varint()? as usize)
    }

    /// `varint-`: zig-zag decoded.
    fn vint(&mut self) -> Result<i32, String> {
        let value = self.raw_varint()? as i32;
        Ok((value >> 1) ^ -(value & 1))
    }

    /// `varint+` byte count: `0` = null, `1` = "", else `count - 1` bytes of UTF-8.
    fn string(&mut self) -> Result<Option<String>, String> {
        let count = self.vuint()?;
        match count {
            0 => Ok(None),
            1 => Ok(Some(String::new())),
            n => {
                let len = n - 1;
                self.need(len)?;
                let slice = &self.bytes[self.offset..self.offset + len];
                self.offset += len;
                String::from_utf8(slice.to_vec())
                    .map(Some)
                    .map_err(|e| format!("skel: string at byte {} is not valid UTF-8: {e}", self.offset - len))
            }
        }
    }

    /// Non-optional string, `null` folded to `""`.
    fn text(&mut self) -> Result<String, String> {
        Ok(self.string()?.unwrap_or_default())
    }

    fn string_ref(&mut self) -> Result<Option<String>, String> {
        let index = self.vuint()?;
        if index == 0 {
            return Ok(None);
        }
        let found = self.strings.get(index - 1).cloned();
        found.map(Some).ok_or_else(|| format!("skel: shared string index {index} is out of range ({} strings)", self.strings.len()))
    }

    fn text_ref(&mut self) -> Result<String, String> {
        Ok(self.string_ref()?.unwrap_or_default())
    }

    /// One scalar channel: a `float`, or a single colour byte.
    fn scalar(&mut self, byte: bool) -> Result<f64, String> {
        if byte {
            Ok(self.byte()? as f64)
        } else {
            self.f32()
        }
    }

    /// One timeline frame: a time followed by `channels` values.
    fn frame(&mut self, channels: usize, byte: bool) -> Result<(f64, Vec<f64>), String> {
        let time = self.f32()?;
        let mut values = Vec::with_capacity(channels);
        for _ in 0..channels {
            values.push(self.scalar(byte)?);
        }
        Ok((time, values))
    }

    /// A whole curve-timeline body: frame 0, then (next frame, curve) pairs.
    ///
    /// The returned curve list has one entry per sample — the last key has no
    /// segment after it, so it gets `None`. That keeps every `zip` over the two
    /// lists lossless.
    fn frames(&mut self, count: usize, channels: usize, byte: bool) -> Result<(Vec<(f64, Vec<f64>)>, Vec<Option<Curve>>), String> {
        let mut samples = Vec::with_capacity(count);
        let mut curves = Vec::with_capacity(count);
        if count == 0 {
            return Ok((samples, curves));
        }
        samples.push(self.frame(channels, byte)?);
        for _ in 0..count - 1 {
            samples.push(self.frame(channels, byte)?);
            curves.push(self.curve(channels)?);
        }
        curves.push(None);
        Ok((samples, curves))
    }

    /// `CURVE_*` byte, then 4 handles per channel for a Bézier segment.
    ///
    /// Frame *values* are colour bytes on colour timelines, but the Bézier
    /// handles are always `float` (the reference calls `readFloat` for them
    /// unconditionally). The handles are absolute (time, value) pairs exactly as
    /// the JSON format stores them, so the model keeps channel 0 verbatim and both
    /// codecs agree.
    fn curve(&mut self, channels: usize) -> Result<Option<Curve>, String> {
        match self.byte()? {
            CURVE_STEPPED => Ok(Some(Curve::Stepped)),
            CURVE_BEZIER => {
                let mut first = [0.0f64; 4];
                for channel in 0..channels.max(1) {
                    for slot in 0..4 {
                        let value = self.f32()?;
                        if channel == 0 {
                            first[slot] = value;
                        }
                    }
                }
                Ok(Some(Curve::Bezier(first.to_vec())))
            }
            CURVE_LINEAR => Ok(None),
            other => Err(format!("skel: unknown curve type {other} at byte {}", self.offset)),
        }
    }
}

fn read_vertices(r: &mut Reader, bones: &[BoneData], weighted: bool) -> Result<(usize, Vec<f64>, Option<Vec<String>>), String> {
    let count = r.vuint()?;
    if !weighted {
        let mut flat = Vec::with_capacity(count * 2);
        for _ in 0..count * 2 {
            flat.push(r.f32()?);
        }
        return Ok((count, flat, None));
    }
    let mut flat: Vec<f64> = Vec::with_capacity(count * 4);
    let mut names: Vec<String> = Vec::new();
    for _ in 0..count {
        let bone_count = r.vuint()?;
        flat.push(bone_count as f64);
        for _ in 0..bone_count {
            let index = r.vuint()?;
            let bone = bones
                .get(index)
                .map(|b| b.name.clone())
                .ok_or_else(|| format!("skel: a weighted vertex names bone index {index} of {}", bones.len()))?;
            if !names.contains(&bone) {
                names.push(bone.clone());
            }
            flat.push(names.iter().position(|n| n == &bone).unwrap_or(0) as f64);
            flat.push(r.f32()?);
            flat.push(r.f32()?);
            flat.push(r.f32()?);
        }
    }
    Ok((count, flat, Some(names)))
}

/// Read a whole `.skel` file into the project model.
///
/// Errors rather than guessing on a truncated file, an unsupported Spine version,
/// an out-of-range index, a mesh whose declared hull exceeds its vertices, or a
/// mesh whose triangle count does not match the vertex data it declares.
pub fn read_skel(bytes: &[u8]) -> Result<Project, String> {
    let mut r = Reader::new(bytes);

    let hash = r.long()?;
    let version = r.text()?;
    check_version(&version)?;

    let mut header = SkeletonHeader {
        hash: decode_hash(hash),
        spine: (!version.is_empty()).then_some(version.clone()),
        ..Default::default()
    };
    header.x = r.f32()?;
    header.y = r.f32()?;
    header.width = r.f32()?;
    header.height = r.f32()?;
    header.reference_scale = Some(r.f32()?);

    let nonessential = r.boolean()?;
    if nonessential {
        header.fps = Some(r.f32()?);
        header.images = r.string()?.filter(|s| !s.is_empty());
        header.audio = r.string()?.filter(|s| !s.is_empty());
    }

    let string_count = r.vuint()?;
    for _ in 0..string_count {
        let value = r.text()?;
        r.strings.push(value);
    }

    // Bones.
    let bone_count = r.vuint()?;
    let mut bones: Vec<BoneData> = Vec::with_capacity(bone_count);
    for i in 0..bone_count {
        let name = r.text()?;
        let parent = if i == 0 {
            None
        } else {
            let index = r.vuint()?;
            Some(bones.get(index).map(|b| b.name.clone()).ok_or_else(|| {
                format!("skel: bone {name:?} names parent index {index} of {bone_count}")
            })?)
        };
        let rotation = r.f32()?;
        let x = r.f32()?;
        let y = r.f32()?;
        let scale_x = r.f32()?;
        let scale_y = r.f32()?;
        let shear_x = r.f32()?;
        let shear_y = r.f32()?;
        let length = r.f32()?;
        let inherit = name_at(&INHERIT_NAMES, r.byte()? as usize);
        let _skin_required = r.boolean()?;
        let mut color = None;
        if nonessential {
            color = Some(rgba8888_to_hex(r.int()?));
            let _icon = r.text()?;
            let _visible = r.boolean()?;
        }
        bones.push(BoneData {
            name,
            parent,
            length: Some(length),
            x: Some(x),
            y: Some(y),
            rotation: Some(rotation),
            scale_x: Some(scale_x),
            scale_y: Some(scale_y),
            shear_x: Some(shear_x),
            shear_y: Some(shear_y),
            transform: Some(inherit),
            color,
            ..Default::default()
        });
    }

    // Slots.
    let slot_count = r.vuint()?;
    let mut slots: Vec<SlotData> = Vec::with_capacity(slot_count);
    for _ in 0..slot_count {
        let name = r.text()?;
        let index = r.vuint()?;
        let bone = bones
            .get(index)
            .map(|b| b.name.clone())
            .ok_or_else(|| format!("skel: slot {name:?} names bone index {index} of {bone_count}"))?;
        let mut slot = SlotData { name, bone, ..Default::default() };
        slot.color = Some(rgba8888_to_hex(r.int()?));
        let dark = r.int()?;
        if dark != -1 {
            slot.dark = Some(rgb888_to_hex(dark));
        }
        slot.attachment = r.string_ref()?;
        let blend = name_at(&BLEND_NAMES, r.vuint()?);
        if blend != "normal" {
            slot.blend = Some(blend);
        }
        if nonessential {
            let _visible = r.boolean()?;
        }
        slots.push(slot);
    }

    // IK constraints.
    let ik_count = r.vuint()?;
    let mut ik: Vec<IkData> = Vec::with_capacity(ik_count);
    for _ in 0..ik_count {
        let name = r.text()?;
        let order = r.vuint()? as i32;
        let count = r.vuint()?;
        let mut names = Vec::with_capacity(count);
        for _ in 0..count {
            let index = r.vuint()?;
            names.push(bones.get(index).map(|b| b.name.clone()).ok_or_else(|| format!("skel: ik {name:?} names bone {index}"))?);
        }
        let target = r.vuint()?;
        let target = bones.get(target).map(|b| b.name.clone()).ok_or_else(|| format!("skel: ik {name:?} names target {target}"))?;
        let flags = r.byte()?;
        let _skin_required = flags & 1 != 0;
        let mix = if flags & 32 != 0 {
            if flags & 64 != 0 {
                r.f32()?
            } else {
                1.0
            }
        } else {
            0.0
        };
        let softness = if flags & 128 != 0 { r.f32()? } else { 0.0 };
        ik.push(IkData {
            name,
            bones: names,
            target,
            order: Some(order),
            mix: Some(mix),
            softness: Some(softness),
            bend_positive: Some(flags & 2 != 0),
            compress: Some(if flags & 4 != 0 { 1.0 } else { 0.0 }),
            stretch: Some(if flags & 8 != 0 { 1.0 } else { 0.0 }),
            uniform: Some(flags & 16 != 0),
        });
    }

    // Transform constraints.
    let transform_count = r.vuint()?;
    let mut transform: Vec<TransformData> = Vec::with_capacity(transform_count);
    for _ in 0..transform_count {
        let name = r.text()?;
        let order = r.vuint()? as i32;
        let count = r.vuint()?;
        let mut names = Vec::with_capacity(count);
        for _ in 0..count {
            let index = r.vuint()?;
            names.push(bones.get(index).map(|b| b.name.clone()).ok_or_else(|| format!("skel: transform {name:?} names bone {index}"))?);
        }
        let target = r.vuint()?;
        let target = bones
            .get(target)
            .map(|b| b.name.clone())
            .ok_or_else(|| format!("skel: transform {name:?} names target {target}"))?;
        let flags = r.byte()?;
        let _skin_required = flags & 1 != 0;
        let rotation = if flags & 8 != 0 { r.f32()? } else { 0.0 };
        let x = if flags & 16 != 0 { r.f32()? } else { 0.0 };
        let y = if flags & 32 != 0 { r.f32()? } else { 0.0 };
        let scale_x = if flags & 64 != 0 { r.f32()? } else { 0.0 };
        let scale_y = if flags & 128 != 0 { r.f32()? } else { 0.0 };
        let flags2 = r.byte()?;
        let shear_y = if flags2 & 1 != 0 { r.f32()? } else { 0.0 };
        let rotate_mix = if flags2 & 2 != 0 { r.f32()? } else { 1.0 };
        let translate_mix = if flags2 & 4 != 0 { r.f32()? } else { 1.0 };
        let _mix_y = if flags2 & 8 != 0 { r.f32()? } else { translate_mix };
        let scale_mix = if flags2 & 16 != 0 { r.f32()? } else { 1.0 };
        let _mix_scale_y = if flags2 & 32 != 0 { r.f32()? } else { scale_mix };
        let shear_mix = if flags2 & 64 != 0 { r.f32()? } else { 1.0 };
        transform.push(TransformData {
            mix_y: None,
            mix_scale_y: None,
            name,
            bones: names,
            target,
            order: Some(order),
            rotation: Some(rotation),
            x: Some(x),
            y: Some(y),
            scale_x: Some(scale_x),
            scale_y: Some(scale_y),
            shear_y: Some(shear_y),
            rotate_mix: Some(rotate_mix),
            translate_mix: Some(translate_mix),
            scale_mix: Some(scale_mix),
            shear_mix: Some(shear_mix),
            relative: Some(flags & 4 != 0),
            local: Some(flags & 2 != 0),
            uniform: None,
        });
    }

    // Path constraints.
    let path_count = r.vuint()?;
    let mut path: Vec<PathData> = Vec::with_capacity(path_count);
    for _ in 0..path_count {
        let name = r.text()?;
        let order = r.vuint()? as i32;
        let _skin_required = r.boolean()?;
        let count = r.vuint()?;
        let mut names = Vec::with_capacity(count);
        for _ in 0..count {
            let index = r.vuint()?;
            names.push(bones.get(index).map(|b| b.name.clone()).ok_or_else(|| format!("skel: path {name:?} names bone {index}"))?);
        }
        let target = r.vuint()?;
        let target = slots
            .get(target)
            .map(|s| s.name.clone())
            .ok_or_else(|| format!("skel: path {name:?} names slot {target} of {}", slots.len()))?;
        let flags = r.byte()?;
        let position_mode = name_at(&POSITION_MODES, (flags & 1) as usize);
        let spacing_mode = name_at(&SPACING_MODES, ((flags >> 1) & 3) as usize);
        let rotate_mode = name_at(&ROTATE_MODES, ((flags >> 3) & 3) as usize);
        let rotation = if flags & 128 != 0 { r.f32()? } else { 0.0 };
        let position = r.f32()?;
        let spacing = r.f32()?;
        let rotate_mix = r.f32()?;
        let translate_mix = r.f32()?;
        let _mix_y = r.f32()?;
        path.push(PathData {
            name,
            bones: names,
            target,
            order: Some(order),
            position_mode: Some(position_mode),
            spacing_mode: Some(spacing_mode),
            rotate_mode: Some(rotate_mode),
            rotation: Some(rotation),
            position: Some(position),
            spacing: Some(spacing),
            rotate_mix: Some(rotate_mix),
            translate_mix: Some(translate_mix),
        });
    }

    // Physics constraints.
    let physics_count = r.vuint()?;
    let mut physics: Vec<PhysicsData> = Vec::with_capacity(physics_count);
    for _ in 0..physics_count {
        let name = r.text()?;
        let order = r.vuint()? as i32;
        let index = r.vuint()?;
        let bone = bones.get(index).map(|b| b.name.clone()).ok_or_else(|| format!("skel: physics {name:?} names bone {index}"))?;
        let flags = r.byte()?;
        let _skin_required = flags & 1 != 0;
        let x = if flags & 2 != 0 { r.f32()? } else { 0.0 };
        let y = if flags & 4 != 0 { r.f32()? } else { 0.0 };
        let rotate = if flags & 8 != 0 { r.f32()? } else { 0.0 };
        let scale_x = if flags & 16 != 0 { r.f32()? } else { 0.0 };
        let shear_x = if flags & 32 != 0 { r.f32()? } else { 0.0 };
        let limit = if flags & 64 != 0 { r.f32()? } else { 5000.0 };
        let step = r.byte()?;
        // The wire byte is the solver rate itself; the step is `1 / fps`.
        let fps = step as i32;
        let inertia = r.f32()?;
        let strength = r.f32()?;
        let damping = r.f32()?;
        let mass_inverse = if flags & 128 != 0 { r.f32()? } else { 1.0 };
        let wind = r.f32()?;
        let gravity = r.f32()?;
        let flags2 = r.byte()?;
        let mix = if flags2 & 128 != 0 { r.f32()? } else { 1.0 };
        physics.push(PhysicsData {
            name,
            bone: Some(bone),
            order: Some(order),
            x: Some(x),
            y: Some(y),
            rotate: Some(rotate),
            scale_x: Some(scale_x),
            shear_x: Some(shear_x),
            limit: Some(limit),
            fps: Some(fps),
            inertia: Some(inertia),
            strength: Some(strength),
            damping: Some(damping),
            mass: Some(if mass_inverse == 0.0 { 0.0 } else { 1.0 / mass_inverse }),
            wind: Some(wind),
            gravity: Some(gravity),
            mix: Some(mix),
            inertia_global: Some(flags2 & 1 != 0),
            strength_global: Some(flags2 & 2 != 0),
            damping_global: Some(flags2 & 4 != 0),
            mass_global: Some(flags2 & 8 != 0),
            wind_global: Some(flags2 & 16 != 0),
            gravity_global: Some(flags2 & 32 != 0),
            mix_global: Some(flags2 & 64 != 0),
            extra: BTreeMap::new(),
        });
    }

    // The default skin, then the named skins.
    let mut skins: Vec<Skin> = Vec::new();
    if let Some(skin) = read_skin(&mut r, &bones, &slots, nonessential, true)? {
        skins.push(skin);
    }
    let skin_count = r.vuint()?;
    for _ in 0..skin_count {
        if let Some(skin) = read_skin(&mut r, &bones, &slots, nonessential, false)? {
            skins.push(skin);
        }
    }

    // Events.
    let event_count = r.vuint()?;
    let mut events: Vec<EventData> = Vec::with_capacity(event_count);
    for _ in 0..event_count {
        let name = r.text()?;
        let int = r.vint()?;
        let float = r.f32()?;
        let string = r.string()?;
        let audio = r.string()?;
        let (volume, balance) = if audio.is_some() { (Some(r.f32()?), Some(r.f32()?)) } else { (None, None) };
        events.push(EventData { name, int: Some(int), float: Some(float), string, audio, volume, balance });
    }

    // Animations.
    let animation_count = r.vuint()?;
    let mut animations: BTreeMap<String, Animation> = BTreeMap::new();
    for _ in 0..animation_count {
        let name = r.text()?;
        let animation = read_animation(&mut r, &bones, &slots, &ik, &transform, &path, &physics, &skins, &events)?;
        animations.insert(name, animation);
    }

    if r.offset != bytes.len() {
        return Err(format!("skel: {} trailing bytes after the last animation", bytes.len() - r.offset));
    }

    Ok(Project {
        skeleton: header,
        bones,
        slots,
        ik,
        transform,
        path,
        physics,
        skins,
        events,
        animations,
        editor: EditorState::default(),
    })
}

fn read_skin(
    r: &mut Reader,
    bones: &[BoneData],
    slots: &[SlotData],
    nonessential: bool,
    default_skin: bool,
) -> Result<Option<Skin>, String> {
    let mut skin = Skin { name: "default".into(), ..Default::default() };
    let slot_count;
    if default_skin {
        slot_count = r.vuint()?;
        if slot_count == 0 {
            return Ok(None);
        }
    } else {
        skin.name = r.text()?;
        if nonessential {
            let _color = r.int()?;
        }
        for _ in 0..r.vuint()? {
            let index = r.vuint()?;
            if index >= bones.len() {
                return Err(format!("skel: skin {:?} requires bone index {index} of {}", skin.name, bones.len()));
            }
        }
        for _ in 0..4 {
            for _ in 0..r.vuint()? {
                let _index = r.vuint()?;
            }
        }
        slot_count = r.vuint()?;
    }

    for _ in 0..slot_count {
        let index = r.vuint()?;
        let slot = slots
            .get(index)
            .map(|s| s.name.clone())
            .ok_or_else(|| format!("skel: skin {:?} lists slot index {index} of {}", skin.name, slots.len()))?;
        let attachment_count = r.vuint()?;
        let group = skin.attachments.entry(slot).or_default();
        for _ in 0..attachment_count {
            let placeholder = r.text_ref()?;
            let (kind, attachment) = read_attachment(r, bones, slots, &placeholder, nonessential)?;
            group.insert(placeholder, AttachmentData { kind: Some(kind), ..attachment });
        }
    }
    Ok(Some(skin))
}

fn read_attachment(
    r: &mut Reader,
    bones: &[BoneData],
    slots: &[SlotData],
    placeholder: &str,
    nonessential: bool,
) -> Result<(AttachmentKind, AttachmentData), String> {
    let flags = r.byte()?;
    let kind_index = flags & 0b111;
    let name = if flags & AF_NAME != 0 { r.string_ref()? } else { None };
    let mut att = AttachmentData { name, ..Default::default() };

    match kind_index {
        ATTACHMENT_REGION => {
            // 16 = separate path, 32 = colour, 64 = sequence, 128 = rotation.
            let path = if flags & 16 != 0 { r.string_ref()? } else { Some(placeholder.to_string()) };
            let color = if flags & 32 != 0 { r.int()? } else { -1 };
            if flags & 64 != 0 {
                read_sequence(r)?;
            }
            let rotation = if flags & 128 != 0 { r.f32()? } else { 0.0 };
            att.path = path;
            att.color = Some(rgba8888_to_hex(color));
            att.rotation = Some(rotation);
            att.x = Some(r.f32()?);
            att.y = Some(r.f32()?);
            att.scale_x = Some(r.f32()?);
            att.scale_y = Some(r.f32()?);
            att.width = Some(r.f32()?);
            att.height = Some(r.f32()?);
            Ok((AttachmentKind::Region, att))
        }
        ATTACHMENT_BOUNDINGBOX => {
            // 16 = weighted vertices.
            let (_, flat, names) = read_vertices(r, bones, flags & 16 != 0)?;
            let color = if nonessential { r.int()? } else { 0 };
            att.vertices = Some(flat);
            att.bones = names;
            att.color = Some(rgba8888_to_hex(color));
            Ok((AttachmentKind::Boundingbox, att))
        }
        ATTACHMENT_MESH => {
            // 16 = separate path, 32 = colour, 64 = sequence, 128 = weighted.
            let path = if flags & 16 != 0 { r.string_ref()? } else { Some(placeholder.to_string()) };
            let color = if flags & 32 != 0 { r.int()? } else { -1 };
            if flags & 64 != 0 {
                read_sequence(r)?;
            }
            let hull_length = r.vuint()?;
            let weighted = flags & 128 != 0;
            let (vertex_count, flat, names) = read_vertices(r, bones, weighted)?;
            let uv_count = vertex_count * 2;
            let mut uvs = Vec::with_capacity(uv_count);
            for _ in 0..uv_count {
                uvs.push(r.f32()?);
            }
            let triangle_indices = (uv_count as i64) - (hull_length as i64) - 2;
            if triangle_indices < 0 {
                return Err(format!(
                    "skel: mesh {placeholder:?} declares a hull of {hull_length} vertices but only has {uv_count} vertex values"
                ));
            }
            let mut triangles = Vec::with_capacity(triangle_indices as usize * 3);
            for _ in 0..(triangle_indices as usize) * 3 {
                triangles.push(r.vuint()? as u32);
            }
            att.path = path;
            att.color = Some(rgba8888_to_hex(color));
            att.uvs = Some(uvs);
            att.triangles = Some(triangles);
            att.vertices = Some(flat);
            att.bones = names;
            att.hull = Some((0..hull_length as u32).collect());
            if nonessential {
                let edge_count = r.vuint()?;
                let mut edges = Vec::with_capacity(edge_count);
                for _ in 0..edge_count {
                    edges.push(r.vuint()? as u32);
                }
                att.edges = Some(edges);
                att.width = Some(r.f32()?);
                att.height = Some(r.f32()?);
            }
            let kind = if weighted { AttachmentKind::Weightedmesh } else { AttachmentKind::Mesh };
            Ok((kind, att))
        }
        ATTACHMENT_LINKEDMESH => {
            // 16 = separate path, 32 = colour, 64 = sequence, 128 = inherit timelines.
            let path = if flags & 16 != 0 { r.string_ref()? } else { Some(placeholder.to_string()) };
            let color = if flags & 32 != 0 { r.int()? } else { -1 };
            if flags & 64 != 0 {
                read_sequence(r)?;
            }
            let inherit_timelines = flags & 128 != 0;
            let skin = r.vuint()?;
            att.path = path;
            att.color = Some(rgba8888_to_hex(color));
            att.parent = r.string_ref()?;
            // deform is only spelled out when the linked mesh does *not* inherit
            // its parent's timelines, so a default needs no field of its own.
            att.deform = None;
            let _ = inherit_timelines;
            att.skin = (skin != 0).then(|| format!("{skin}"));
            if nonessential {
                att.width = Some(r.f32()?);
                att.height = Some(r.f32()?);
            }
            Ok((AttachmentKind::Linkedmesh, att))
        }
        ATTACHMENT_PATH => {
            // 16 = closed, 32 = constant speed, 64 = weighted vertices.
            let closed = flags & 16 != 0;
            let constant_speed = flags & 32 != 0;
            let (vertex_count, flat, names) = read_vertices(r, bones, flags & 64 != 0)?;
            // A path has 3 values per vertex, so the wire writes one length per
            // third of the vertex count.
            let mut lengths = Vec::with_capacity(vertex_count / 3);
            for _ in 0..vertex_count / 3 {
                lengths.push(r.f32()?);
            }
            let color = if nonessential { r.int()? } else { 0 };
            att.closed = Some(closed);
            att.constant_speed = Some(constant_speed);
            att.vertices = Some(flat);
            att.bones = names;
            att.lengths = Some(lengths);
            att.color = Some(rgba8888_to_hex(color));
            Ok((AttachmentKind::Path, att))
        }
        ATTACHMENT_POINT => {
            att.rotation = Some(r.f32()?);
            att.x = Some(r.f32()?);
            att.y = Some(r.f32()?);
            let color = if nonessential { r.int()? } else { 0 };
            att.color = Some(rgba8888_to_hex(color));
            Ok((AttachmentKind::Point, att))
        }
        ATTACHMENT_CLIPPING => {
            // 16 = weighted vertices.
            let end = r.vuint()?;
            let end = slots
                .get(end)
                .map(|s| s.name.clone())
                .ok_or_else(|| format!("skel: clipping {placeholder:?} ends at slot index {end} of {}", slots.len()))?;
            let (_, flat, names) = read_vertices(r, bones, flags & 16 != 0)?;
            let color = if nonessential { r.int()? } else { 0 };
            att.vertices = Some(flat);
            att.bones = names;
            att.color = Some(rgba8888_to_hex(color));
            att.end = Some(end);
            Ok((AttachmentKind::Clipping, att))
        }
        other => Err(format!("skel: attachment {placeholder:?} has unknown type {other}")),
    }
}

/// Sequences are skipped: the model has no fields for them. The block is still
/// consumed so the reader stays in sync.
fn read_sequence(r: &mut Reader) -> Result<(), String> {
    let _count = r.vuint()?;
    let _start = r.vuint()?;
    let _digits = r.vuint()?;
    let _setup = r.vuint()?;
    Ok(())
}

fn read_animation(
    r: &mut Reader,
    bones: &[BoneData],
    slots: &[SlotData],
    ik: &[IkData],
    transform: &[TransformData],
    path: &[PathData],
    physics: &[PhysicsData],
    skins: &[Skin],
    events: &[EventData],
) -> Result<Animation, String> {
    let mut a = Animation::default();
    let _capacity = r.vuint()?;

    // Slot timelines.
    for _ in 0..r.vuint()? {
        let index = r.vuint()?;
        let slot = slots.get(index).map(|s| s.name.clone()).ok_or_else(|| format!("skel: timeline names slot {index}"))?;
        for _ in 0..r.vuint()? {
            let kind = r.byte()?;
            let frames = r.vuint()?;
            match kind {
                SLOT_ATTACHMENT => {
                    let mut keys = Vec::with_capacity(frames);
                    for _ in 0..frames {
                        keys.push(NameKey { time: r.f32()?, name: r.string_ref()?, curve: None });
                    }
                    a.slots.entry(slot.clone()).or_default().attachment = Some(keys);
                }
                SLOT_RGBA | SLOT_RGB | SLOT_ALPHA => {
                    let _beziers = r.vuint()?;
                    let channels = channels_of_color(kind);
                    let (samples, curves) = r.frames(frames, channels, true)?;
                    let mut keys: Vec<ColorKey> = Vec::with_capacity(samples.len());
                    for ((time, values), curve) in samples.into_iter().zip(curves) {
                        keys.push(ColorKey { time, color: Some(format_color(color_channels(kind, &values))), curve });
                    }
                    a.slots.entry(slot.clone()).or_default().color = Some(keys);
                }
                SLOT_RGBA2 | SLOT_RGB2 => {
                    let _beziers = r.vuint()?;
                    let channels = channels_of_two_color(kind);
                    let (samples, curves) = r.frames(frames, channels, true)?;
                    let mut keys: Vec<TwoColorKey> = Vec::with_capacity(samples.len());
                    for ((time, values), curve) in samples.into_iter().zip(curves) {
                        let split = if kind == SLOT_RGBA2 { 4 } else { 3 };
                        let light = format_color(color_channels(kind, &values[..split]));
                        let dark = format_color([values[split] / 255.0, values[split + 1] / 255.0, values[split + 2] / 255.0, 1.0]);
                        keys.push(TwoColorKey { time, light: Some(light), dark: Some(dark), curve });
                    }
                    let target = a.slots.entry(slot.clone()).or_default();
                    if kind == SLOT_RGBA2 {
                        target.light = Some(keys);
                    } else {
                        target.rgb2 = Some(keys);
                    }
                }
                other => return Err(format!("skel: slot {slot:?} has unknown timeline type {other}")),
            }
        }
    }

    // Bone timelines.
    for _ in 0..r.vuint()? {
        let index = r.vuint()?;
        let bone = bones.get(index).map(|b| b.name.clone()).ok_or_else(|| format!("skel: timeline names bone {index}"))?;
        for _ in 0..r.vuint()? {
            let kind = r.byte()?;
            let frames = r.vuint()?;
            if kind == BONE_INHERIT {
                for _ in 0..frames {
                    let _time = r.f32()?;
                    let _inherit = r.byte()?;
                }
                continue;
            }
            let _beziers = r.vuint()?;
            let channels = match kind {
                BONE_ROTATE => 1,
                BONE_TRANSLATE | BONE_SCALE | BONE_SHEAR => 2,
                other => return Err(format!("skel: bone {bone:?} has unknown timeline type {other}")),
            };
            let (samples, curves) = r.frames(frames, channels, false)?;
            let default = if kind == BONE_SCALE { 1.0 } else { 0.0 };
            let target = a.bones.entry(bone.clone()).or_default();
            match kind {
                BONE_ROTATE => {
                    target.rotate = Some(
                        samples
                            .into_iter()
                            .zip(curves)
                            .map(|((time, values), curve)| AngleKey { time, angle: values[0], curve })
                            .collect(),
                    );
                }
                _ => {
                    let keys: Vec<XYKey> = samples
                        .into_iter()
                        .zip(curves)
                        .map(|((time, values), curve)| XYKey {
                            time,
                            x: values.first().copied().unwrap_or(default),
                            y: values.get(1).copied().unwrap_or(default),
                            curve,
                        })
                        .collect();
                    match kind {
                        BONE_TRANSLATE => target.translate = Some(keys),
                        BONE_SCALE => target.scale = Some(keys),
                        _ => target.shear = Some(keys),
                    }
                }
            }
        }
    }

    // IK constraint timelines: this timeline packs the *previous* frame's curve
    // kind into the next frame's packed flags byte.
    for _ in 0..r.vuint()? {
        let index = r.vuint()?;
        if index >= ik.len() {
            return Err(format!("skel: ik timeline names constraint {index} of {}", ik.len()));
        }
        let frames = r.vuint()?;
        let _beziers = r.vuint()?;
        let mut keys: Vec<ConstraintKey> = Vec::with_capacity(frames);
        let mut curves: Vec<Option<Curve>> = Vec::with_capacity(frames.saturating_sub(1));
        let mut flags = r.byte()?;
        for frame in 0..frames {
            let time = r.f32()?;
            let mix = if flags & 1 != 0 {
                if flags & 2 != 0 {
                    r.f32()?
                } else {
                    1.0
                }
            } else {
                0.0
            };
            let softness = if flags & 4 != 0 { r.f32()? } else { 0.0 };
            keys.push(ConstraintKey {
                time,
                mix: Some(mix),
                softness: Some(softness),
                bend_positive: Some(flags & 8 != 0),
                compress: Some(if flags & 16 != 0 { 1.0 } else { 0.0 }),
                stretch: Some(if flags & 32 != 0 { 1.0 } else { 0.0 }),
                curve: None,
                ..Default::default()
            });
            if frame + 1 == frames {
                break;
            }
            // The next frame's flags byte comes first and carries this segment's
            // curve kind in bits 64/128; the handles follow this frame's values.
            flags = r.byte()?;
            if flags & 64 != 0 {
                curves.push(Some(Curve::Stepped));
            } else if flags & 128 != 0 {
                let mut first = [0.0f64; 4];
                for channel in 0..2 {
                    for slot in 0..4 {
                        let value = r.f32()?;
                        if channel == 0 {
                            first[slot] = value;
                        }
                    }
                }
                curves.push(Some(Curve::Bezier(first.to_vec())));
            } else {
                curves.push(None);
            }
        }
        for (key, curve) in keys.iter_mut().zip(curves) {
            key.curve = curve;
        }
        a.ik.insert(ik[index].name.clone(), ConstraintTimelines { timeline: Some(keys) });
    }

    // Transform constraint timelines.
    for _ in 0..r.vuint()? {
        let index = r.vuint()?;
        if index >= transform.len() {
            return Err(format!("skel: transform timeline names constraint {index} of {}", transform.len()));
        }
        let frames = r.vuint()?;
        let _beziers = r.vuint()?;
        let (samples, curves) = r.frames(frames, 6, false)?;
        let keys: Vec<ConstraintKey> = samples
            .into_iter()
            .zip(curves)
            .map(|((time, v), curve)| ConstraintKey {
                time,
                rotate_mix: Some(v[0]),
                translate_mix: Some(v[1]),
                scale_mix: Some(v[3]),
                shear_mix: Some(v[5]),
                curve,
                ..Default::default()
            })
            .collect();
        a.transform.insert(transform[index].name.clone(), ConstraintTimelines { timeline: Some(keys) });
    }

    // Path constraint timelines.
    for _ in 0..r.vuint()? {
        let index = r.vuint()?;
        if index >= path.len() {
            return Err(format!("skel: path timeline names constraint {index} of {}", path.len()));
        }
        for _ in 0..r.vuint()? {
            let kind = r.byte()?;
            let frames = r.vuint()?;
            let _beziers = r.vuint()?;
            let channels = if kind == PATH_MIX { 3 } else { 1 };
            let (samples, curves) = r.frames(frames, channels, false)?;
            let keys: Vec<ConstraintKey> = samples
                .into_iter()
                .zip(curves)
                .map(|((time, v), curve)| match kind {
                    PATH_POSITION => ConstraintKey { time, position: Some(v[0]), curve, ..Default::default() },
                    PATH_SPACING => ConstraintKey { time, spacing: Some(v[0]), curve, ..Default::default() },
                    _ => ConstraintKey { time, rotate_mix: Some(v[0]), translate_mix: Some(v[1]), curve, ..Default::default() },
                })
                .collect();
            a.path.insert(path[index].name.clone(), ConstraintTimelines { timeline: Some(keys) });
        }
    }

    // Physics constraint timelines: index 0 means "all physics constraints".
    for _ in 0..r.vuint()? {
        let raw = r.vuint()?;
        let name = if raw == 0 {
            String::new()
        } else {
            physics
                .get(raw - 1)
                .map(|c| c.name.clone())
                .ok_or_else(|| format!("skel: physics timeline names constraint {} of {}", raw - 1, physics.len()))?
        };
        for _ in 0..r.vuint()? {
            let kind = r.byte()?;
            let frames = r.vuint()?;
            if kind == PHYSICS_RESET {
                for _ in 0..frames {
                    let _time = r.f32()?;
                }
                continue;
            }
            let _beziers = r.vuint()?;
            let (samples, curves) = r.frames(frames, 1, false)?;
            let mut keys: Vec<ConstraintKey> = Vec::with_capacity(samples.len());
            for ((time, v), curve) in samples.into_iter().zip(curves) {
                let mut key = ConstraintKey { time, curve, ..Default::default() };
                match kind {
                    PHYSICS_INERTIA => key.inertia = Some(v[0]),
                    PHYSICS_STRENGTH => key.strength = Some(v[0]),
                    PHYSICS_DAMPING => key.damping = Some(v[0]),
                    PHYSICS_MASS => key.mass = Some(v[0]),
                    PHYSICS_WIND => key.wind = Some(v[0]),
                    PHYSICS_GRAVITY => key.gravity = Some(v[0]),
                    PHYSICS_MIX => key.mix = Some(v[0]),
                    other => return Err(format!("skel: physics timeline type {other}")),
                }
                keys.push(key);
            }
            a.physics.insert(name.clone(), ConstraintTimelines { timeline: Some(keys) });
        }
    }

    // Attachment timelines (deform). Sequences are consumed and dropped.
    for _ in 0..r.vuint()? {
        let index = r.vuint()?;
        if index >= skins.len() {
            return Err(format!("skel: attachment timeline names skin {index} of {}", skins.len()));
        }
        for _ in 0..r.vuint()? {
            let index = r.vuint()?;
            let slot = slots.get(index).map(|s| s.name.clone()).ok_or_else(|| format!("skel: timeline names slot {index}"))?;
            for _ in 0..r.vuint()? {
                let attachment = r.text_ref()?;
                let kind = r.byte()?;
                let frames = r.vuint()?;
                match kind {
                    ATTACHMENT_DEFORM => {
                        let _beziers = r.vuint()?;
                        let mut keys: Vec<DeformKey> = Vec::with_capacity(frames);
                        let mut time = r.f32()?;
                        for frame in 0..frames {
                            let end = r.vuint()?;
                            // The wire stores a start index plus the run of non-zero
                            // offsets; the model keeps the authored offsets, so the
                            // run is materialised back into place.
                            let mut values: Vec<f64> = Vec::new();
                            if end != 0 {
                                let start = r.vuint()?;
                                values = vec![0.0; start];
                                for _ in 0..end {
                                    values.push(r.f32()?);
                                }
                            }
                            keys.push(DeformKey { time, offset: Some(values), vertices: None, curve: None });
                            if frame + 1 == frames {
                                break;
                            }
                            // One time per frame: it is written at the end of the
                            // frame loop, right before the segment's curve.
                            time = r.f32()?;
                            let curve = r.curve(1)?;
                            keys.last_mut().unwrap().curve = curve;
                        }
                        a.deform.entry(slot.clone()).or_default().insert(attachment, keys);
                    }
                    ATTACHMENT_SEQUENCE => {
                        for _ in 0..frames {
                            let _time = r.f32()?;
                            let _mode_and_index = r.int()?;
                            let _delay = r.f32()?;
                        }
                    }
                    other => return Err(format!("skel: attachment {attachment:?} has unknown timeline type {other}")),
                }
            }
        }
    }

    // Draw order timeline.
    let draw_order_count = r.vuint()?;
    if draw_order_count > 0 {
        let mut keys: Vec<DrawOrderKey> = Vec::with_capacity(draw_order_count);
        for _ in 0..draw_order_count {
            let time = r.f32()?;
            let change_count = r.vuint()?;
            let mut offsets = Vec::with_capacity(change_count);
            for _ in 0..change_count {
                let index = r.vuint()?;
                let slot = slots
                    .get(index)
                    .map(|s| s.name.clone())
                    .ok_or_else(|| format!("skel: draw order names slot {index}"))?;
                // An int32 through the unsigned varint path: a negative offset
                // arrives sign-extended over five bytes and reads back as `i32`.
                let offset = r.vuint()? as u32 as i32;
                offsets.push(SlotOffset { slot, offset });
            }
            keys.push(DrawOrderKey { time, offsets });
        }
        a.draw_order = Some(keys);
    }

    // Event timeline.
    let event_count = r.vuint()?;
    if event_count > 0 {
        let mut keys: Vec<EventKey> = Vec::with_capacity(event_count);
        for _ in 0..event_count {
            let time = r.f32()?;
            let index = r.vuint()?;
            let data = events.get(index).ok_or_else(|| format!("skel: event timeline names event {index} of {}", events.len()))?;
            let int = r.vint()?;
            let float = r.f32()?;
            let string = r.string()?;
            let (volume, balance) = if data.audio.is_some() { (Some(r.f32()?), Some(r.f32()?)) } else { (None, None) };
            keys.push(EventKey {
                time,
                name: data.name.clone(),
                int: Some(int),
                float: Some(float),
                string,
                volume,
                balance,
                curve: None,
            });
        }
        a.events = Some(keys);
    }

    Ok(a)
}

fn channels_of_color(kind: u8) -> usize {
    match kind {
        SLOT_RGBA => 4,
        SLOT_RGB => 3,
        _ => 1,
    }
}

fn channels_of_two_color(kind: u8) -> usize {
    if kind == SLOT_RGBA2 { 7 } else { 6 }
}

/// Colour bytes on the wire are 0..255 alphas of each channel.
///
/// `SLOT_RGBA2`/`SLOT_RGB2` describe the light half of a two colour timeline, so
/// they map exactly like `SLOT_RGBA`/`SLOT_RGB`.
fn color_channels(kind: u8, values: &[f64]) -> [f64; 4] {
    match kind {
        SLOT_RGBA | SLOT_RGBA2 => [values[0] / 255.0, values[1] / 255.0, values[2] / 255.0, values[3] / 255.0],
        SLOT_RGB | SLOT_RGB2 => [values[0] / 255.0, values[1] / 255.0, values[2] / 255.0, 1.0],
        // An alpha-only timeline still needs a colour: hold white, drive alpha.
        _ => [1.0, 1.0, 1.0, values[0] / 255.0],
    }
}

// --- writer -----------------------------------------------------------------

struct Writer {
    out: Vec<u8>,
    strings: Vec<String>,
}

impl Writer {
    fn new(strings: Vec<String>) -> Self {
        Self { out: Vec::new(), strings }
    }

    fn byte(&mut self, v: u8) {
        self.out.push(v);
    }

    fn boolean(&mut self, v: bool) {
        self.out.push(u8::from(v));
    }

    fn int(&mut self, v: i32) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }

    fn long(&mut self, v: i64) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }

    fn f32(&mut self, v: f64) {
        self.out.extend_from_slice(&(v as f32).to_bits().to_be_bytes());
    }

    fn raw_varint(&mut self, mut value: u32) {
        loop {
            if value >> 7 == 0 {
                self.out.push(value as u8);
                return;
            }
            self.out.push(((value & 0x7F) | 0x80) as u8);
            value >>= 7;
        }
    }

    fn vuint(&mut self, v: usize) {
        self.raw_varint(v as u32);
    }

    fn vint(&mut self, v: i32) {
        self.raw_varint(((v << 1) ^ (v >> 31)) as u32);
    }

    fn string(&mut self, value: Option<&str>) {
        match value {
            None => self.vuint(0),
            Some("") => self.vuint(1),
            Some(s) => {
                self.vuint(s.len() + 1);
                self.out.extend_from_slice(s.as_bytes());
            }
        }
    }

    fn text(&mut self, value: &str) {
        self.string(Some(value));
    }

    fn string_ref(&mut self, value: Option<&str>) -> Result<(), String> {
        let Some(value) = value else {
            self.vuint(0);
            return Ok(());
        };
        match self.strings.iter().position(|e| e == value) {
            Some(index) => {
                self.vuint(index + 1);
                Ok(())
            }
            None => Err(format!("skel: string {value:?} is missing from the shared string table")),
        }
    }

    fn text_ref(&mut self, value: &str) -> Result<(), String> {
        self.string_ref(Some(value))
    }

    /// One scalar channel: a `float`, or a single colour byte.
    fn scalar(&mut self, value: f64, byte: bool) {
        if byte {
            self.byte(channel_byte(value));
        } else {
            self.f32(value);
        }
    }

    /// Write one timeline frame: time followed by the channel values.
    fn frame(&mut self, time: f64, values: &[f64], byte: bool) {
        self.f32(time);
        for v in values {
            self.scalar(*v, byte);
        }
    }

    /// Write a whole curve timeline body: frame 0, then (next frame, curve) pairs.
    fn frames(&mut self, keys: &[Vec<f64>], times: &[f64], curves: &[Option<Curve>], channels: usize, byte: bool) -> Result<(), String> {
        if keys.is_empty() {
            return Ok(());
        }
        self.frame(times[0], &keys[0], byte);
        for i in 1..keys.len() {
            self.frame(times[i], &keys[i], byte);
            self.curve(curves.get(i - 1).and_then(|c| c.as_ref()), channels)?;
        }
        Ok(())
    }

    /// `CURVE_*` byte, then 4 absolute handles per channel.
    ///
    /// The model holds one curve per key, so every channel is written with the
    /// same handles — where the channels share a shape this is lossless, and it
    /// is what the editor itself produces for a single handle set.
    fn curve(&mut self, curve: Option<&Curve>, channels: usize) -> Result<(), String> {
        match curve {
            Some(Curve::Stepped) => {
                self.byte(CURVE_STEPPED);
                Ok(())
            }
            Some(Curve::Bezier(c)) => {
                self.byte(CURVE_BEZIER);
                for _ in 0..channels.max(1) {
                    for v in c {
                        self.f32(*v);
                    }
                }
                Ok(())
            }
            _ => {
                self.byte(CURVE_LINEAR);
                Ok(())
            }
        }
    }
}

/// Every string the file will reference, in first-seen order. The reference
/// implementation builds the same table while walking the data; indices only have
/// to be consistent within one file.
fn collect_strings(project: &Project) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |value: &str| {
        if !out.iter().any(|e| e == value) {
            out.push(value.to_string());
        }
    };
    for slot in &project.slots {
        if let Some(name) = &slot.attachment {
            push(name);
        }
    }
    for skin in &project.skins {
        for (_, group) in &skin.attachments {
            for (placeholder, att) in group {
                push(placeholder);
                if let Some(name) = &att.name {
                    push(name);
                }
                if let Some(path) = &att.path {
                    push(path);
                }
                if let Some(parent) = &att.parent {
                    push(parent);
                }
            }
        }
    }
    for animation in project.animations.values() {
        for timeline in animation.slots.values() {
            for key in timeline.attachment.iter().flatten() {
                if let Some(name) = &key.name {
                    push(name);
                }
            }
        }
        for keys in animation.attachments.values() {
            for key in keys {
                if let Some(name) = &key.name {
                    push(name);
                }
            }
        }
        for group in animation.deform.values() {
            for name in group.keys() {
                push(name);
            }
        }
    }
    out
}

fn color_bytes(color: [f64; 4], kind: u8) -> Vec<f64> {
    match kind {
        // Normalised: `Writer::scalar` performs the final 0..255 conversion.
        SLOT_RGBA | SLOT_RGBA2 => color.iter().map(|v| v.clamp(0.0, 1.0)).collect(),
        SLOT_RGB | SLOT_RGB2 => color[..3].iter().map(|v| v.clamp(0.0, 1.0)).collect(),
        _ => vec![color[3].clamp(0.0, 1.0)],
    }
}

fn two_color_bytes(light: [f64; 4], dark: [f64; 4], kind: u8) -> Vec<f64> {
    let mut out = color_bytes(light, kind);
    out.extend(dark[..3].iter().map(|v| v.clamp(0.0, 1.0)));
    out
}

fn bezier_count(curves: &[Option<Curve>], channels: usize) -> usize {
    curves.iter().filter(|c| matches!(c, Some(Curve::Bezier(_)))).count() * channels
}

/// The packed IK flags byte: which of this frame's values are present, plus the
/// bend / compress / stretch switches.
fn ik_flags(key: &ConstraintKey) -> u8 {
    let mut flags = 0u8;
    if key.mix.is_some() {
        flags |= 1;
        if key.mix != Some(1.0) {
            flags |= 2;
        }
    }
    if key.softness.is_some() {
        flags |= 4;
    }
    if key.bend_positive.unwrap_or(true) {
        flags |= 8;
    }
    if key.compress.unwrap_or(0.0) != 0.0 {
        flags |= 16;
    }
    if key.stretch.unwrap_or(0.0) != 0.0 {
        flags |= 32;
    }
    flags
}

/// An IK frame's values, which follow its flags byte.
fn write_ik_values(w: &mut Writer, key: &ConstraintKey, flags: u8) {
    w.f32(key.time);
    if flags & 2 != 0 {
        w.f32(key.mix.unwrap_or(1.0));
    }
    if flags & 4 != 0 {
        w.f32(key.softness.unwrap_or(0.0));
    }
}

/// Write a project as a `.skel` file.
///
/// `nonessential` is always written as `true`, so bone colours, mesh edges and
/// image sizes survive a round trip; the reader accepts both settings. Errors on
/// a dangling reference (a timeline naming a bone that does not exist, a weighted
/// vertex naming an unknown bone, a clipping attachment without an end slot, …)
/// instead of writing a file that the official runtimes would reject.
pub fn write_skel(project: &Project) -> Result<Vec<u8>, String> {
    let strings = collect_strings(project);
    let mut w = Writer::new(strings.clone());

    // --- header ---
    // Whatever the project was imported from, these are 4.2 bytes. A project that
    // already declares a 4.2.x version keeps it (so a 4.2.22 file round-trips
    // without a gratuitous bump); anything older would make the runtime apply the
    // wrong parsing rules, so it is stamped with the layout actually written.
    let version = project
        .skeleton
        .spine
        .clone()
        .filter(|v| v.starts_with("4.2."))
        .unwrap_or_else(|| SPINE_VERSION.to_string());
    w.long(encode_hash(project.skeleton.hash.as_deref()));
    w.text(&version);
    w.f32(project.skeleton.x);
    w.f32(project.skeleton.y);
    w.f32(project.skeleton.width);
    w.f32(project.skeleton.height);
    w.f32(project.skeleton.reference_scale());
    w.boolean(true);
    w.f32(project.skeleton.fps());
    w.text(project.skeleton.images.as_deref().unwrap_or(""));
    w.text(project.skeleton.audio.as_deref().unwrap_or(""));

    w.vuint(strings.len());
    for s in &strings {
        w.text(s);
    }

    let bone_index = |name: &str| project.bones.iter().position(|b| b.name == name);
    let need_bone = |name: &str| bone_index(name).ok_or_else(|| format!("skel: bone {name:?} is referenced but does not exist"));

    // --- bones ---
    w.vuint(project.bones.len());
    for (i, bone) in project.bones.iter().enumerate() {
        w.text(&bone.name);
        if i != 0 {
            let parent = match bone.parent.as_deref() {
                Some(parent) => need_bone(parent)?,
                None => 0,
            };
            w.vuint(parent);
        }
        w.f32(bone.rotation());
        w.f32(bone.x());
        w.f32(bone.y());
        w.f32(bone.scale_x());
        w.f32(bone.scale_y());
        w.f32(bone.shear_x());
        w.f32(bone.shear_y());
        w.f32(bone.length());
        w.byte(index_of(&INHERIT_NAMES, bone.transform.as_deref(), 0) as u8);
        w.boolean(false);
        w.int(hex_to_rgba8888(bone.color.as_deref()));
        w.string(None);
        w.boolean(true);
    }

    // --- slots ---
    w.vuint(project.slots.len());
    for slot in &project.slots {
        w.text(&slot.name);
        w.vuint(need_bone(&slot.bone)?);
        w.int(hex_to_rgba8888(slot.color.as_deref()));
        w.int(slot.dark.as_deref().map(hex_to_rgb888).unwrap_or(-1));
        w.string_ref(slot.attachment.as_deref())?;
        w.vuint(index_of(&BLEND_NAMES, slot.blend.as_deref(), 0));
        w.boolean(true);
    }

    // --- ik constraints ---
    w.vuint(project.ik.len());
    for c in &project.ik {
        w.text(&c.name);
        w.vuint(c.order.unwrap_or(0).max(0) as usize);
        w.vuint(c.bones.len());
        for bone in &c.bones {
            w.vuint(need_bone(bone)?);
        }
        w.vuint(need_bone(&c.target)?);
        let mut flags = 0u8;
        if c.bend_positive.unwrap_or(true) {
            flags |= 2;
        }
        if c.compress.unwrap_or(0.0) != 0.0 {
            flags |= 4;
        }
        if c.stretch.unwrap_or(0.0) != 0.0 {
            flags |= 8;
        }
        if c.uniform.unwrap_or(false) {
            flags |= 16;
        }
        if c.mix.is_some() {
            flags |= 32;
            if c.mix != Some(1.0) {
                flags |= 64;
            }
        }
        if c.softness.is_some() {
            flags |= 128;
        }
        w.byte(flags);
        if let Some(mix) = c.mix {
            if mix != 1.0 {
                w.f32(mix);
            }
        }
        if let Some(softness) = c.softness {
            w.f32(softness);
        }
    }

    // --- transform constraints ---
    w.vuint(project.transform.len());
    for c in &project.transform {
        w.text(&c.name);
        w.vuint(c.order.unwrap_or(0).max(0) as usize);
        w.vuint(c.bones.len());
        for bone in &c.bones {
            w.vuint(need_bone(bone)?);
        }
        w.vuint(need_bone(&c.target)?);
        let mut flags = 0u8;
        if c.local.unwrap_or(false) {
            flags |= 2;
        }
        if c.relative.unwrap_or(false) {
            flags |= 4;
        }
        let offsets = [(8u8, c.rotation), (16, c.x), (32, c.y), (64, c.scale_x), (128, c.scale_y)];
        for (bit, value) in offsets {
            if value.is_some() && value != Some(0.0) {
                flags |= bit;
            }
        }
        w.byte(flags);
        for (bit, value) in offsets {
            if flags & bit != 0 {
                w.f32(value.unwrap_or(0.0));
            }
        }
        let mut flags2 = 0u8;
        if c.shear_y.is_some() && c.shear_y != Some(0.0) {
            flags2 |= 1;
        }
        let mixes = [(2u8, c.rotate_mix), (4, c.translate_mix), (16, c.scale_mix), (64, c.shear_mix)];
        for (bit, value) in mixes {
            if value.is_some_and(|v| v != 1.0) {
                flags2 |= bit;
            }
        }
        w.byte(flags2);
        if flags2 & 1 != 0 {
            w.f32(c.shear_y.unwrap_or(0.0));
        }
        for (bit, value) in mixes {
            if flags2 & bit != 0 {
                w.f32(value.unwrap_or(1.0));
            }
        }
    }

    // --- path constraints ---
    w.vuint(project.path.len());
    for c in &project.path {
        w.text(&c.name);
        w.vuint(c.order.unwrap_or(0).max(0) as usize);
        w.boolean(false);
        w.vuint(c.bones.len());
        for bone in &c.bones {
            w.vuint(need_bone(bone)?);
        }
        w.vuint(
            project
                .slots
                .iter()
                .position(|s| s.name == c.target)
                .ok_or_else(|| format!("skel: path constraint {:?} targets unknown slot {:?}", c.name, c.target))?,
        );
        let position_mode = index_of(&POSITION_MODES, c.position_mode.as_deref(), 1) as u8;
        let spacing_mode = index_of(&SPACING_MODES, c.spacing_mode.as_deref(), 0) as u8;
        let rotate_mode = index_of(&ROTATE_MODES, c.rotate_mode.as_deref(), 0) as u8;
        let mut flags = position_mode & 1;
        flags |= (spacing_mode & 3) << 1;
        flags |= (rotate_mode & 3) << 3;
        if c.rotation.is_some_and(|v| v != 0.0) {
            flags |= 128;
        }
        w.byte(flags);
        if flags & 128 != 0 {
            w.f32(c.rotation.unwrap_or(0.0));
        }
        w.f32(c.position.unwrap_or(0.0));
        w.f32(c.spacing.unwrap_or(0.0));
        w.f32(c.rotate_mix.unwrap_or(1.0));
        w.f32(c.translate_mix.unwrap_or(1.0));
        w.f32(c.translate_mix.unwrap_or(1.0));
    }

    // --- physics constraints ---
    w.vuint(project.physics.len());
    for c in &project.physics {
        w.text(&c.name);
        w.vuint(c.order.unwrap_or(0).max(0) as usize);
        w.vuint(need_bone(c.bone.as_deref().unwrap_or(""))?);
        let mut flags = 0u8;
        let channels = [(2u8, c.x), (4, c.y), (8, c.rotate), (16, c.scale_x), (32, c.shear_x)];
        for (bit, value) in channels {
            if value.is_some() && value != Some(0.0) {
                flags |= bit;
            }
        }
        if c.limit.is_some_and(|v| v != 5000.0) {
            flags |= 64;
        }
        if c.mass.is_some_and(|v| v != 1.0) {
            flags |= 128;
        }
        w.byte(flags);
        for (bit, value) in channels {
            if flags & bit != 0 {
                w.f32(value.unwrap_or(0.0));
            }
        }
        if flags & 64 != 0 {
            w.f32(c.limit.unwrap_or(5000.0));
        }
        // The wire stores the solver step as an integer frame rate.
        w.byte(c.fps.unwrap_or(60).clamp(1, 255) as u8);
        w.f32(c.inertia.unwrap_or(1.0));
        w.f32(c.strength.unwrap_or(100.0));
        w.f32(c.damping.unwrap_or(1.0));
        if flags & 128 != 0 {
            let mass = c.mass.unwrap_or(1.0);
            w.f32(if mass == 0.0 { 0.0 } else { 1.0 / mass });
        }
        w.f32(c.wind.unwrap_or(0.0));
        w.f32(c.gravity.unwrap_or(0.0));
        let mut flags2 = 0u8;
        let globals = [
            (1u8, c.inertia_global),
            (2, c.strength_global),
            (4, c.damping_global),
            (8, c.mass_global),
            (16, c.wind_global),
            (32, c.gravity_global),
            (64, c.mix_global),
        ];
        for (bit, value) in globals {
            if value.unwrap_or(false) {
                flags2 |= bit;
            }
        }
        if c.mix.is_some_and(|v| v != 1.0) {
            flags2 |= 128;
        }
        w.byte(flags2);
        if flags2 & 128 != 0 {
            w.f32(c.mix.unwrap_or(1.0));
        }
    }

    // --- skins (default first, then the named ones) ---
    let default_skin = project.skins.iter().find(|s| s.name == "default");
    write_skin(&mut w, project, default_skin, true)?;
    let named: Vec<&Skin> = project.skins.iter().filter(|s| s.name != "default").collect();
    w.vuint(named.len());
    for skin in &named {
        write_skin(&mut w, project, Some(skin), false)?;
    }

    // --- events ---
    w.vuint(project.events.len());
    for event in &project.events {
        w.text(&event.name);
        w.vint(event.int.unwrap_or(0));
        w.f32(event.float.unwrap_or(0.0));
        w.string(event.string.as_deref());
        w.string(event.audio.as_deref());
        if event.audio.is_some() {
            w.f32(event.volume.unwrap_or(1.0));
            w.f32(event.balance.unwrap_or(0.0));
        }
    }

    // --- animations ---
    w.vuint(project.animations.len());
    for (name, animation) in &project.animations {
        w.text(name);
        write_animation(&mut w, project, animation)?;
    }

    Ok(w.out)
}

fn write_skin(w: &mut Writer, project: &Project, skin: Option<&Skin>, default_skin: bool) -> Result<(), String> {
    let empty: BTreeMap<String, BTreeMap<String, AttachmentData>> = BTreeMap::new();
    let attachments = skin.map(|s| &s.attachments).unwrap_or(&empty);
    let populated: Vec<(&String, &BTreeMap<String, AttachmentData>)> = attachments.iter().filter(|(_, g)| !g.is_empty()).collect();

    if !default_skin {
        w.text(skin.map(|s| s.name.as_str()).unwrap_or("default"));
        w.int(-1);
        w.vuint(0); // required bones
        w.vuint(0); // required ik constraints
        w.vuint(0); // required transform constraints
        w.vuint(0); // required path constraints
        w.vuint(0); // required physics constraints
    }
    w.vuint(populated.len());
    for (slot_name, group) in populated {
        let index = project
            .slots
            .iter()
            .position(|s| &s.name == slot_name)
            .ok_or_else(|| format!("skel: skin attachment slot {slot_name:?} does not exist"))?;
        w.vuint(index);
        w.vuint(group.len());
        for (placeholder, att) in group {
            w.text_ref(placeholder)?;
            write_attachment(&mut *w, project, placeholder, att)?;
        }
    }
    Ok(())
}

fn write_attachment(w: &mut Writer, project: &Project, placeholder: &str, att: &AttachmentData) -> Result<(), String> {
    let kind = att.kind();
    let (type_index, weighted) = match kind {
        AttachmentKind::Region => (ATTACHMENT_REGION, false),
        AttachmentKind::Boundingbox => (ATTACHMENT_BOUNDINGBOX, false),
        AttachmentKind::Mesh => (ATTACHMENT_MESH, att.bones.is_some()),
        AttachmentKind::Weightedmesh => (ATTACHMENT_MESH, true),
        AttachmentKind::Linkedmesh | AttachmentKind::Weightedlinkedmesh => (ATTACHMENT_LINKEDMESH, false),
        AttachmentKind::Path => (ATTACHMENT_PATH, false),
        AttachmentKind::Point => (ATTACHMENT_POINT, false),
        AttachmentKind::Clipping => (ATTACHMENT_CLIPPING, false),
    };
    let has_explicit_path = matches!(
        kind,
        AttachmentKind::Region
            | AttachmentKind::Mesh
            | AttachmentKind::Weightedmesh
            | AttachmentKind::Linkedmesh
            | AttachmentKind::Weightedlinkedmesh
    ) && att.path.as_deref().is_some_and(|p| p != placeholder);

    let mut flags = type_index;
    if att.name.as_deref().is_some_and(|n| n != placeholder) {
        flags |= AF_NAME;
    }
    match kind {
        AttachmentKind::Region => {
            if has_explicit_path {
                flags |= 16;
            }
            if att.color.is_some() {
                flags |= 32;
            }
            if att.rotation.is_some_and(|v| v != 0.0) {
                flags |= 128;
            }
        }
        AttachmentKind::Mesh | AttachmentKind::Weightedmesh => {
            if has_explicit_path {
                flags |= 16;
            }
            if att.color.is_some() {
                flags |= 32;
            }
            if weighted {
                flags |= 128;
            }
        }
        AttachmentKind::Linkedmesh | AttachmentKind::Weightedlinkedmesh => {
            if has_explicit_path {
                flags |= 16;
            }
            if att.color.is_some() {
                flags |= 32;
            }
            if weighted {
                flags |= 128;
            }
        }
        AttachmentKind::Path => {
            // 16 = closed, 32 = constant speed, 64 = weighted vertices.
            if att.closed.unwrap_or(false) {
                flags |= 16;
            }
            if att.constant_speed.unwrap_or(false) {
                flags |= 32;
            }
            if is_weighted_wire(att) {
                flags |= 64;
            }
        }
        AttachmentKind::Boundingbox => {
            if has_explicit_path {
                flags |= 16;
            }
            if att.color.is_some() {
                flags |= 32;
            }
        }
        AttachmentKind::Clipping => {
            // 16 = weighted vertices; the end slot and colour are unconditional.
            if is_weighted_wire(att) {
                flags |= 16;
            }
        }
        AttachmentKind::Point => {}
    }
    w.byte(flags);
    if flags & AF_NAME != 0 {
        w.text_ref(att.name.as_deref().unwrap_or(placeholder))?;
    }
    if has_explicit_path {
        w.text_ref(att.path.as_deref().unwrap_or(placeholder))?;
    }

    match kind {
        AttachmentKind::Region => {
            if flags & 32 != 0 {
                w.int(hex_to_rgba8888(att.color.as_deref()));
            }
            if flags & 128 != 0 {
                w.f32(att.rotation());
            }
            w.f32(att.x());
            w.f32(att.y());
            w.f32(att.scale_x());
            w.f32(att.scale_y());
            w.f32(att.width());
            w.f32(att.height());
        }
        AttachmentKind::Boundingbox => {
            write_vertices(&mut *w, project, att, flags & 16 != 0)?;
            w.int(hex_to_rgba8888(att.color.as_deref()));
        }
        AttachmentKind::Mesh | AttachmentKind::Weightedmesh => {
            if flags & 32 != 0 {
                w.int(hex_to_rgba8888(att.color.as_deref()));
            }
            // The wire hull is a vertex count; the model's `hull` is the same list.
            //
            // `vertices` and `uvs` are two views of the same vertex list, and older
            // exporters sometimes let them drift apart. The uv list is what the
            // runtime counts, so the vertex block is written from a copy trimmed to
            // exactly that many entries.
            let stored = mesh_vertex_count(att)?;
            let uv_pairs = att.uvs.as_ref().map(|u| u.len() / 2).unwrap_or(0);
            let vertex_count = if uv_pairs > 0 { uv_pairs } else { stored };
            let hull_length = att.hull.as_ref().map(|h| h.len()).unwrap_or(vertex_count).min(vertex_count);
            let mut trimmed = att.clone();
            if !weighted {
                let mut flat = att.vertices.clone().unwrap_or_default();
                flat.resize(vertex_count * 2, 0.0);
                flat.truncate(vertex_count * 2);
                trimmed.vertices = Some(flat);
            } else {
                let mut groups = crate::ops::parse_weight_groups(att);
                groups.resize_with(vertex_count, Vec::new);
                groups.truncate(vertex_count);
                let bones = att.bones.clone().unwrap_or_default();
                let mut flat: Vec<f64> = Vec::with_capacity(vertex_count * 4);
                for refs in &groups {
                    flat.push(refs.len() as f64);
                    for r in refs {
                        flat.push(r.index as f64);
                        flat.push(r.x);
                        flat.push(r.y);
                        flat.push(r.weight);
                    }
                }
                trimmed.vertices = Some(flat);
                trimmed.bones = Some(bones);
            }
            w.vuint(hull_length);
            write_vertices(&mut *w, project, &trimmed, weighted)?;
            let uv_count = vertex_count * 2;
            let uvs = att.uvs.clone().unwrap_or_default();
            for i in 0..uv_count {
                w.f32(uvs.get(i).copied().unwrap_or(0.0));
            }
            let triangle_indices = (uv_count as i64) - (hull_length as i64) - 2;
            if triangle_indices < 0 {
                return Err(format!(
                    "skel: mesh {placeholder:?} declares a hull of {hull_length} vertices but only has {vertex_count} vertices"
                ));
            }
            let expected = triangle_indices as usize * 3;
            let triangles = att.triangles.clone().unwrap_or_default();
            if !triangles.is_empty() && triangles.len() != expected {
                return Err(format!(
                    "skel: mesh {placeholder:?} has {} triangle indices, but {vertex_count} vertices with a \
                     {hull_length} vertex hull imply {expected}",
                    triangles.len()
                ));
            }
            for i in 0..expected {
                w.vuint(triangles.get(i).copied().unwrap_or(0) as usize);
            }
            let edges = att.edges.clone().unwrap_or_default();
            w.vuint(edges.len());
            for edge in &edges {
                w.vuint(*edge as usize);
            }
            w.f32(att.width());
            w.f32(att.height());
        }
        AttachmentKind::Linkedmesh | AttachmentKind::Weightedlinkedmesh => {
            if flags & 32 != 0 {
                w.int(hex_to_rgba8888(att.color.as_deref()));
            }
            // The wire carries a skin *index*; 0 is the default skin.
            let skin = match att.skin.as_deref() {
                Some(name) if name != "default" => match name.parse::<usize>() {
                    Ok(index) if index < project.skins.len() => index,
                    _ => project
                        .skins
                        .iter()
                        .position(|s| s.name == name)
                        .ok_or_else(|| format!("skel: linked mesh {placeholder:?} names unknown skin {name:?}"))?,
                },
                _ => 0,
            };
            w.vuint(skin);
            w.string_ref(att.parent.as_deref())?;
            w.f32(att.width());
            w.f32(att.height());
        }
        AttachmentKind::Path => {
            write_vertices(&mut *w, project, att, flags & 64 != 0)?;
            // One length per three vertices.
            let count = mesh_vertex_count(att)? / 3;
            let lengths = att.lengths.clone().unwrap_or_default();
            for i in 0..count {
                w.f32(lengths.get(i).copied().unwrap_or(0.0));
            }
            w.int(hex_to_rgba8888(att.color.as_deref()));
        }
        AttachmentKind::Point => {
            w.f32(att.rotation());
            w.f32(att.x());
            w.f32(att.y());
            w.int(hex_to_rgba8888(att.color.as_deref()));
        }
        AttachmentKind::Clipping => {
            let end = att
                .end
                .as_deref()
                .and_then(|name| project.slots.iter().position(|s| s.name == name))
                .ok_or_else(|| {
                    format!("skel: clipping attachment {placeholder:?} has no resolvable end slot {:?}", att.end)
                })?;
            w.vuint(end);
            write_vertices(&mut *w, project, att, flags & 16 != 0)?;
            w.int(hex_to_rgba8888(att.color.as_deref()));
        }
    }
    Ok(())
}

/// Whether the attachment's `vertices` are stored as weight groups.
///
/// A mesh says so through its kind (`weightedmesh`), while a bounding box, path
/// or clipping attachment has only a single kind in the model and marks weights
/// with the presence of `bones` — which is exactly the reference runtime's test
/// (`getBones() != null`).
fn is_weighted_wire(att: &AttachmentData) -> bool {
    att.is_weighted() || att.bones.is_some()
}

/// Number of logical vertices, whichever way `vertices` is encoded.
fn mesh_vertex_count(att: &AttachmentData) -> Result<usize, String> {
    if is_weighted_wire(att) {
        Ok(crate::ops::parse_weight_groups(att).len())
    } else {
        Ok(att.vertices.as_ref().map(|v| v.len() / 2).unwrap_or(0))
    }
}

fn write_vertices(w: &mut Writer, project: &Project, att: &AttachmentData, weighted: bool) -> Result<(), String> {
    if !weighted {
        // Written at the count the caller asked for: the wire's own vertex count is
        // whatever the uvs imply, so anything beyond it is dropped and anything
        // missing is padded rather than shifting every later field.
        let vertices = att.vertices.clone().unwrap_or_default();
        w.vuint(vertices.len() / 2);
        for v in &vertices {
            w.f32(*v);
        }
        return Ok(());
    }
    let groups = crate::ops::parse_weight_groups(att);
    w.vuint(groups.len());
    for refs in &groups {
        w.vuint(refs.len());
        for r in refs {
            let index = project
                .bones
                .iter()
                .position(|b| b.name == r.bone)
                .ok_or_else(|| format!("skel: a weighted vertex names unknown bone {:?}", r.bone))?;
            w.vuint(index);
            w.f32(r.x);
            w.f32(r.y);
            w.f32(r.weight);
        }
    }
    Ok(())
}

fn write_animation(w: &mut Writer, project: &Project, animation: &Animation) -> Result<(), String> {
    let bone_index = |name: &str| project.bones.iter().position(|b| b.name == name);
    let slot_index = |name: &str| project.slots.iter().position(|s| s.name == name);

    // Slot timelines: `attachments.<slot>` (4.1+) and `slots.<slot>.attachment`
    // (3.8) are the same binary block, so merge them with the newer name winning.
    let mut slot_attachments: BTreeMap<String, Vec<NameKey>> = animation.attachments.clone();
    for (slot, timeline) in &animation.slots {
        if let Some(keys) = &timeline.attachment {
            slot_attachments.insert(slot.clone(), keys.clone());
        }
    }

    let slot_groups: Vec<(&String, &SlotTimelines)> = animation
        .slots
        .iter()
        .filter(|(slot, tl)| {
            tl.color.is_some()
                || tl.rgba.is_some()
                || tl.light.is_some()
                || tl.rgb2.is_some()
                || tl.two_color.is_some()
                || slot_attachments.get(*slot).is_some_and(|k| !k.is_empty())
        })
        .collect();

    let capacity = animation
        .bones
        .values()
        .map(|tl| [tl.rotate.is_some(), tl.translate.is_some(), tl.scale.is_some(), tl.shear.is_some()].iter().filter(|v| **v).count())
        .sum::<usize>()
        + slot_groups.len()
        + [&animation.ik, &animation.transform, &animation.path, &animation.physics]
            .into_iter()
            .map(|g| g.values().filter(|tl| tl.timeline.is_some()).count())
            .sum::<usize>()
        + animation.deform.values().map(|g| g.len()).sum::<usize>()
        + usize::from(animation.draw_order.is_some())
        + usize::from(animation.events.is_some());
    w.vuint(capacity);

    // --- slot timelines ---
    w.vuint(slot_groups.len());
    for (slot, tl) in slot_groups {
        w.vuint(slot_index(slot).ok_or_else(|| format!("skel: a slot timeline names unknown slot {slot:?}"))?);
        let attachment_keys = slot_attachments.get(slot).cloned().unwrap_or_default();
        let color_keys = tl.color.clone().or_else(|| tl.rgba.clone()).unwrap_or_default();
        let two_keys = tl.light.clone().or_else(|| tl.rgb2.clone()).or_else(|| tl.two_color.clone()).unwrap_or_default();
        w.vuint(usize::from(!attachment_keys.is_empty()) + usize::from(!color_keys.is_empty()) + usize::from(!two_keys.is_empty()));

        if !attachment_keys.is_empty() {
            w.byte(SLOT_ATTACHMENT);
            w.vuint(attachment_keys.len());
            for key in &attachment_keys {
                w.f32(key.time);
                w.string_ref(key.name.as_deref())?;
            }
        }
        if !color_keys.is_empty() {
            let values: Vec<Vec<f64>> = color_keys.iter().map(|k| color_bytes(parse_color(k.color.as_deref()), SLOT_RGBA)).collect();
            let times: Vec<f64> = color_keys.iter().map(|k| k.time).collect();
            let curves: Vec<Option<Curve>> = color_keys.iter().map(|k| k.curve.clone()).collect();
            w.byte(SLOT_RGBA);
            w.vuint(color_keys.len());
            w.vuint(bezier_count(&curves, 4));
            w.frames(&values, &times, &curves, 4, true)?;
        }
        if !two_keys.is_empty() {
            let values: Vec<Vec<f64>> = two_keys
                .iter()
                .map(|k| two_color_bytes(parse_color(k.light.as_deref()), parse_color(k.dark.as_deref()), SLOT_RGBA2))
                .collect();
            let times: Vec<f64> = two_keys.iter().map(|k| k.time).collect();
            let curves: Vec<Option<Curve>> = two_keys.iter().map(|k| k.curve.clone()).collect();
            w.byte(SLOT_RGBA2);
            w.vuint(two_keys.len());
            w.vuint(bezier_count(&curves, 7));
            w.frames(&values, &times, &curves, 7, true)?;
        }
    }

    // --- bone timelines ---
    let bone_groups: Vec<(&String, &BoneTimelines)> = animation
        .bones
        .iter()
        .filter(|(_, tl)| tl.rotate.is_some() || tl.translate.is_some() || tl.scale.is_some() || tl.shear.is_some())
        .collect();
    w.vuint(bone_groups.len());
    for (bone, tl) in bone_groups {
        w.vuint(bone_index(bone).ok_or_else(|| format!("skel: a bone timeline names unknown bone {bone:?}"))?);
        w.vuint([tl.rotate.is_some(), tl.translate.is_some(), tl.scale.is_some(), tl.shear.is_some()].iter().filter(|v| **v).count());
        if let Some(keys) = &tl.rotate {
            let values: Vec<Vec<f64>> = keys.iter().map(|k| vec![k.angle]).collect();
            let times: Vec<f64> = keys.iter().map(|k| k.time).collect();
            let curves: Vec<Option<Curve>> = keys.iter().map(|k| k.curve.clone()).collect();
            w.byte(BONE_ROTATE);
            w.vuint(keys.len());
            w.vuint(bezier_count(&curves, 1));
            w.frames(&values, &times, &curves, 1, false)?;
        }
        for (group, timeline_type) in [(&tl.translate, BONE_TRANSLATE), (&tl.scale, BONE_SCALE), (&tl.shear, BONE_SHEAR)] {
            let Some(keys) = group else { continue };
            let values: Vec<Vec<f64>> = keys.iter().map(|k| vec![k.x, k.y]).collect();
            let times: Vec<f64> = keys.iter().map(|k| k.time).collect();
            let curves: Vec<Option<Curve>> = keys.iter().map(|k| k.curve.clone()).collect();
            w.byte(timeline_type);
            w.vuint(keys.len());
            w.vuint(bezier_count(&curves, 2));
            w.frames(&values, &times, &curves, 2, false)?;
        }
    }

    // --- ik timelines ---
    let ik_groups: Vec<(&String, &ConstraintTimelines)> = animation.ik.iter().filter(|(_, tl)| tl.timeline.is_some()).collect();
    w.vuint(ik_groups.len());
    for (name, tl) in ik_groups {
        let index = project
            .ik
            .iter()
            .position(|c| &c.name == name)
            .ok_or_else(|| format!("skel: an ik timeline names unknown constraint {name:?}"))?;
        let keys = tl.timeline.clone().unwrap_or_default();
        w.vuint(index);
        w.vuint(keys.len());
        // Only segments carry a curve, so the last key contributes none.
        let curves: Vec<Option<Curve>> =
            keys.iter().take(keys.len().saturating_sub(1)).map(|k| k.curve.clone()).collect();
        w.vuint(bezier_count(&curves, 2));
        if let Some(first) = keys.first() {
            let flags = ik_flags(first);
            w.byte(flags);
            write_ik_values(w, first, flags);
        }
        for frame in 0..keys.len().saturating_sub(1) {
            // The next frame's flags byte sits before that frame's values and
            // carries this segment's curve kind in bits 64/128; the handles are
            // written between the two frames.
            let mut flags = ik_flags(&keys[frame + 1]);
            let curve = keys[frame].curve.clone();
            match curve {
                Some(Curve::Stepped) => flags |= 64,
                Some(Curve::Bezier(_)) => flags |= 128,
                _ => {}
            }
            w.byte(flags);
            if let Some(Curve::Bezier(c)) = curve {
                for _ in 0..2 {
                    for v in c.iter().take(4) {
                        w.f32(*v);
                    }
                }
            }
            write_ik_values(w, &keys[frame + 1], flags);
        }
    }

    // --- transform constraint timelines ---
    let transform_groups: Vec<(&String, &ConstraintTimelines)> = animation.transform.iter().filter(|(_, tl)| tl.timeline.is_some()).collect();
    w.vuint(transform_groups.len());
    for (name, tl) in transform_groups {
        let index = project
            .transform
            .iter()
            .position(|c| &c.name == name)
            .ok_or_else(|| format!("skel: a transform timeline names unknown constraint {name:?}"))?;
        let keys = tl.timeline.clone().unwrap_or_default();
        w.vuint(index);
        w.vuint(keys.len());
        let curves: Vec<Option<Curve>> = keys.iter().map(|k| k.curve.clone()).collect();
        w.vuint(bezier_count(&curves, 6));
        let values: Vec<Vec<f64>> = keys
            .iter()
            .map(|k| {
                let translate = k.translate_mix.unwrap_or(1.0);
                let scale = k.scale_mix.unwrap_or(1.0);
                vec![k.rotate_mix.unwrap_or(1.0), translate, translate, scale, scale, k.shear_mix.unwrap_or(1.0)]
            })
            .collect();
        let times: Vec<f64> = keys.iter().map(|k| k.time).collect();
        w.frames(&values, &times, &curves, 6, false)?;
    }

    // --- path constraint timelines ---
    let path_groups: Vec<(&String, &ConstraintTimelines)> = animation.path.iter().filter(|(_, tl)| tl.timeline.is_some()).collect();
    w.vuint(path_groups.len());
    for (name, tl) in path_groups {
        let index = project
            .path
            .iter()
            .position(|c| &c.name == name)
            .ok_or_else(|| format!("skel: a path timeline names unknown constraint {name:?}"))?;
        let keys = tl.timeline.clone().unwrap_or_default();
        let defined: [(bool, u8, usize); 3] = [
            (keys.iter().any(|k| k.position.is_some()), PATH_POSITION, 1),
            (keys.iter().any(|k| k.spacing.is_some()), PATH_SPACING, 1),
            (keys.iter().any(|k| k.rotate_mix.is_some() || k.translate_mix.is_some()), PATH_MIX, 3),
        ];
        w.vuint(index);
        w.vuint(defined.iter().filter(|(present, _, _)| *present).count());
        for (present, timeline_type, channels) in defined {
            if !present {
                continue;
            }
            let subset: Vec<ConstraintKey> = keys
                .iter()
                .filter(|k| match timeline_type {
                    PATH_POSITION => k.position.is_some(),
                    PATH_SPACING => k.spacing.is_some(),
                    _ => k.rotate_mix.is_some() || k.translate_mix.is_some(),
                })
                .cloned()
                .collect();
            let values: Vec<Vec<f64>> = subset
                .iter()
                .map(|k| match timeline_type {
                    PATH_POSITION => vec![k.position.unwrap_or(0.0)],
                    PATH_SPACING => vec![k.spacing.unwrap_or(0.0)],
                    _ => {
                        let translate = k.translate_mix.unwrap_or(1.0);
                        vec![k.rotate_mix.unwrap_or(1.0), translate, translate]
                    }
                })
                .collect();
            let times: Vec<f64> = subset.iter().map(|k| k.time).collect();
            let curves: Vec<Option<Curve>> = subset.iter().map(|k| k.curve.clone()).collect();
            w.byte(timeline_type);
            w.vuint(subset.len());
            w.vuint(bezier_count(&curves, channels));
            w.frames(&values, &times, &curves, channels, false)?;
        }
    }

    // --- physics timelines ---
    let physics_groups: Vec<(&String, &ConstraintTimelines)> =
        animation.physics.iter().filter(|(_, tl)| tl.timeline.is_some()).collect();
    w.vuint(physics_groups.len());
    let physics_channels: [(u8, fn(&ConstraintKey) -> Option<f64>); 7] = [
        (PHYSICS_INERTIA, |k| k.inertia),
        (PHYSICS_STRENGTH, |k| k.strength),
        (PHYSICS_DAMPING, |k| k.damping),
        (PHYSICS_MASS, |k| k.mass),
        (PHYSICS_WIND, |k| k.wind),
        (PHYSICS_GRAVITY, |k| k.gravity),
        (PHYSICS_MIX, |k| k.mix),
    ];
    for (name, tl) in physics_groups {
        let raw = if name.is_empty() {
            0
        } else {
            project
                .physics
                .iter()
                .position(|c| &c.name == name)
                .ok_or_else(|| format!("skel: a physics timeline names unknown constraint {name:?}"))?
                + 1
        };
        w.vuint(raw);
        let keys = tl.timeline.clone().unwrap_or_default();
        let present: Vec<u8> = physics_channels
            .iter()
            .filter(|(_, get)| keys.iter().any(|k| get(k).is_some()))
            .map(|(kind, _)| *kind)
            .collect();
        w.vuint(present.len());
        for kind in present {
            let get = physics_channels.iter().find(|(t, _)| *t == kind).map(|(_, g)| *g).unwrap();
            let subset: Vec<&ConstraintKey> = keys.iter().filter(|k| get(k).is_some()).collect();
            let values: Vec<Vec<f64>> = subset.iter().map(|k| vec![get(k).unwrap_or(0.0)]).collect();
            let times: Vec<f64> = subset.iter().map(|k| k.time).collect();
            let curves: Vec<Option<Curve>> = subset.iter().map(|k| k.curve.clone()).collect();
            w.byte(kind);
            w.vuint(subset.len());
            w.vuint(bezier_count(&curves, 1));
            w.frames(&values, &times, &curves, 1, false)?;
        }
    }

    // --- attachment (deform) timelines ---
    let deform_groups: Vec<(&String, &BTreeMap<String, Vec<DeformKey>>)> =
        animation.deform.iter().filter(|(_, group)| !group.is_empty()).collect();
    let deform_skin = if deform_groups.is_empty() {
        None
    } else {
        Some(
            project
                .skins
                .iter()
                .position(|s| s.name == "default")
                .ok_or_else(|| "skel: deform timelines require a default skin".to_string())?,
        )
    };
    match deform_skin {
        None => w.vuint(0),
        Some(skin) => {
            w.vuint(1);
            w.vuint(skin);
            w.vuint(deform_groups.len());
            for (slot, group) in deform_groups {
                w.vuint(slot_index(slot).ok_or_else(|| format!("skel: a deform timeline names unknown slot {slot:?}"))?);
                w.vuint(group.len());
                for (attachment, keys) in group {
                    w.text_ref(attachment)?;
                    w.byte(ATTACHMENT_DEFORM);
                    w.vuint(keys.len());
                    let curves: Vec<Option<Curve>> = keys.iter().map(|k| k.curve.clone()).collect();
                    w.vuint(bezier_count(&curves, 1));
                    // One time for the whole timeline: it is written before the
                    // first frame, then again per segment right before its curve.
                    if let Some(first) = keys.first() {
                        w.f32(first.time);
                    }
                    for (frame, key) in keys.iter().enumerate() {
                        // The format stores a start index plus the run of non-zero
                        // offsets, so a zero offset run collapses to a single 0.
                        let values = key.values().cloned().unwrap_or_default();
                        match (values.iter().position(|v| *v != 0.0), values.iter().rposition(|v| *v != 0.0)) {
                            (Some(first), Some(last)) => {
                                let slice = &values[first..=last];
                                w.vuint(slice.len());
                                w.vuint(first);
                                for v in slice {
                                    w.f32(*v);
                                }
                            }
                            _ => w.vuint(0),
                        }
                        if frame + 1 < keys.len() {
                            w.f32(keys[frame + 1].time);
                            w.curve(curves[frame].as_ref(), 1)?;
                        }
                    }
                }
            }
        }
    }

    // --- draw order ---
    let draw_order = animation.draw_order.clone().unwrap_or_default();
    w.vuint(draw_order.len());
    for key in &draw_order {
        w.f32(key.time);
        w.vuint(key.offsets.len());
        for offset in &key.offsets {
            w.vuint(slot_index(&offset.slot).ok_or_else(|| format!("skel: a draw order key names unknown slot {:?}", offset.slot))?);
            w.vuint(offset.offset as u32 as usize);
        }
    }

    // --- events ---
    let events = animation.events.clone().unwrap_or_default();
    w.vuint(events.len());
    for key in &events {
        let index = project
            .events
            .iter()
            .position(|e| e.name == key.name)
            .ok_or_else(|| format!("skel: an event timeline names unknown event {:?}", key.name))?;
        w.f32(key.time);
        w.vuint(index);
        w.vint(key.int.unwrap_or(0));
        w.f32(key.float.unwrap_or(0.0));
        w.string(key.string.as_deref());
        if project.events[index].audio.is_some() {
            w.f32(key.volume.unwrap_or(1.0));
            w.f32(key.balance.unwrap_or(0.0));
        }
    }

    Ok(())
}
