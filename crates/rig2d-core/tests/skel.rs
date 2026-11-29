//! Conformance tests for the binary `.skel` reader and writer.
//!
//! Two halves:
//!
//! * the reference fixtures in `tests/data/` are real Spine 4.2.22 exports read by
//!   the official runtimes, so decoding them pins the wire format down, and
//!   rewriting them pins the encoder;
//! * a synthetic rig built in Rust covers every attachment kind and every
//!   timeline channel, including the ones no bundled fixture happens to use.
//!
//! Floats are compared with [`TOLERANCE`] relative tolerance: the format stores
//! `f32`, the model stores `f64`, so a value like `0.1` cannot survive the round
//! trip bit-exactly. Everything else — names, ordering, integer counts, enum
//! spellings — is compared exactly.

use std::collections::BTreeMap;
use std::path::PathBuf;

use rig2d_core::curve::{
    AngleKey, ColorKey, ConstraintKey, Curve, DeformKey, DrawOrderKey, EventKey, NameKey, SlotOffset, TwoColorKey, XYKey,
};
use rig2d_core::model::{
    Animation, AttachmentData, BoneData, BoneTimelines, ConstraintTimelines, EventData, IkData, PathData, PhysicsData, Project,
    Skin, SlotData, SlotTimelines, TransformData,
};
use rig2d_core::skel::{read_skel, write_skel};

/// Relative tolerance used for every decoded float.
const TOLERANCE: f64 = 1e-5;

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(data(name)).unwrap_or_else(|e| panic!("fixture {name} is missing: {e}"))
}

// --- comparison -------------------------------------------------------------

/// Differences between two JSON views, with float tolerance and a path
/// blacklist. The blacklist exists only for fields the writer deliberately
/// normalises (see the module docs of `skel`).
fn differences(a: &serde_json::Value, b: &serde_json::Value, path: &str, exempt: &[&str], out: &mut Vec<String>) {
    if out.len() >= 12 {
        return;
    }
    if exempt.contains(&path) {
        return;
    }
    match (a, b) {
        (serde_json::Value::Object(ma), serde_json::Value::Object(mb)) => {
            let mut keys: Vec<&String> = ma.keys().chain(mb.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                let child = format!("{path}.{k}");
                match (ma.get(k), mb.get(k)) {
                    (Some(x), Some(y)) => differences(x, y, &child, exempt, out),
                    (Some(x), None) => out.push(format!("{child}: only before = {x}")),
                    (None, Some(y)) => out.push(format!("{child}: only after = {y}")),
                    _ => {}
                }
            }
        }
        (serde_json::Value::Array(xa), serde_json::Value::Array(xb)) => {
            if xa.len() != xb.len() {
                out.push(format!("{path}: length {} vs {}", xa.len(), xb.len()));
                return;
            }
            for (i, (x, y)) in xa.iter().zip(xb).enumerate() {
                differences(x, y, &format!("{path}[{i}]"), exempt, out);
            }
        }
        (x, y) => {
            let equal = match (x.as_f64(), y.as_f64()) {
                (Some(p), Some(q)) => {
                    let scale = p.abs().max(q.abs()).max(1.0);
                    (p - q).abs() <= TOLERANCE * scale
                }
                _ => x == y,
            };
            if !equal {
                out.push(format!("{path}: {x} vs {y}"));
            }
        }
    }
}

fn assert_same(label: &str, a: &Project, b: &Project, exempt: &[&str]) {
    let a = serde_json::to_value(a).expect("project serialises");
    let b = serde_json::to_value(b).expect("project serialises");
    let mut diffs = Vec::new();
    differences(&a, &b, "", exempt, &mut diffs);
    assert!(diffs.is_empty(), "{label}: {} difference(s):\n  {}", diffs.len(), diffs.join("\n  "));
}

/// Rewrite, re-read, and require the result to be semantically identical, the
/// encoder to be deterministic, and the encoding to be a fixed point (the second
/// write of the decoded project equals the first).
fn assert_round_trip(label: &str, project: &Project, exempt: &[&str]) -> Vec<u8> {
    let first = write_skel(project).unwrap_or_else(|e| panic!("{label}: write failed: {e}"));
    let decoded = read_skel(&first).unwrap_or_else(|e| panic!("{label}: re-read failed: {e}"));
    assert_same(label, project, &decoded, exempt);

    let again = write_skel(project).unwrap();
    assert_eq!(first, again, "{label}: writing the same project twice must produce identical bytes");

    let second = write_skel(&decoded).unwrap();
    assert_eq!(first, second, "{label}: the encoding is not a fixed point under read→write");
    first
}

// --- reference fixtures -----------------------------------------------------

/// Counts read off the real exports, cross-checked against `spine-core` 4.2.
struct Fixture {
    file: &'static str,
    bones: usize,
    slots: usize,
    skins: usize,
    attachments: usize,
    ik: usize,
    transform: usize,
    path: usize,
    physics: usize,
    events: usize,
    animations: usize,
}

const FIXTURES: &[Fixture] = &[
    Fixture { file: "coin-pro.skel", bones: 7, slots: 6, skins: 1, attachments: 8, ik: 0, transform: 0, path: 0, physics: 0, events: 0, animations: 1 },
    Fixture { file: "tank-pro.skel", bones: 115, slots: 200, skins: 1, attachments: 272, ik: 2, transform: 6, path: 1, physics: 0, events: 0, animations: 2 },
    Fixture { file: "spineboy-pro.skel", bones: 67, slots: 52, skins: 1, attachments: 80, ik: 7, transform: 8, path: 0, physics: 0, events: 1, animations: 11 },
    Fixture { file: "raptor-pro.skel", bones: 76, slots: 36, skins: 1, attachments: 39, ik: 9, transform: 0, path: 0, physics: 0, events: 1, animations: 5 },
    Fixture { file: "owl-pro.skel", bones: 20, slots: 27, skins: 1, attachments: 27, ik: 0, transform: 1, path: 0, physics: 0, events: 0, animations: 6 },
    Fixture { file: "goblins-pro.skel", bones: 21, slots: 23, skins: 3, attachments: 44, ik: 0, transform: 0, path: 0, physics: 0, events: 0, animations: 1 },
    Fixture { file: "spinosaurus-ess.skel", bones: 6, slots: 6, skins: 1, attachments: 5, ik: 0, transform: 0, path: 0, physics: 0, events: 0, animations: 1 },
];

fn attachment_count(project: &Project) -> usize {
    project.skins.iter().map(|s| s.attachments.values().map(|g| g.len()).sum::<usize>()).sum()
}

#[test]
fn reference_skel_fixtures_decode() {
    for f in FIXTURES {
        let project = read_skel(&fixture(f.file)).unwrap_or_else(|e| panic!("{}: {e}", f.file));
        let counts = (
            project.bones.len(),
            project.slots.len(),
            project.skins.len(),
            attachment_count(&project),
            project.ik.len(),
            project.transform.len(),
            project.path.len(),
            project.physics.len(),
            project.events.len(),
            project.animations.len(),
        );
        let expected = (f.bones, f.slots, f.skins, f.attachments, f.ik, f.transform, f.path, f.physics, f.events, f.animations);
        assert_eq!(
            counts, expected,
            "{}: (bones, slots, skins, attachments, ik, transform, path, physics, events, animations)",
            f.file
        );
    }
}

#[test]
fn reference_skel_fixtures_report_the_42_version() {
    for f in FIXTURES {
        let project = read_skel(&fixture(f.file)).unwrap();
        let version = project.skeleton.spine.as_deref().unwrap_or_default();
        assert!(version.starts_with("4.2."), "{}: version {version:?}", f.file);
        // The hash the reader exposes is the base64url form of the file's leading
        // 8-byte hash, which the writer must re-encode to the same bytes.
        assert!(project.skeleton.hash.is_some(), "{}: hash missing", f.file);
    }
}

#[test]
fn reference_skel_fixtures_round_trip_losslessly() {
    for f in FIXTURES {
        let bytes = fixture(f.file);
        let project = read_skel(&bytes).unwrap();
        let out = assert_round_trip(f.file, &project, &[".editor"]);
        // Rewriting an export does not always reproduce the original bytes — the
        // editor picks different but equivalent encodings (zero-run trimming in
        // deform keys, one curve per channel) — but it must stay in the same
        // size class and keep every semantic field.
        assert!(
            out.len() as f64 > bytes.len() as f64 * 0.8 && out.len() as f64 <= bytes.len() as f64 * 1.2,
            "{}: wrote {} bytes from a {} byte export",
            f.file,
            out.len(),
            bytes.len()
        );
    }
}

#[test]
fn spineboy_animation_names_survive() {
    let project = read_skel(&fixture("spineboy-pro.skel")).unwrap();
    let names: Vec<&str> = project.animations.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        ["aim", "death", "hoverboard", "idle", "idle-turn", "jump", "portal", "run", "run-to-idle", "shoot", "walk"]
    );
    // Spot-check a channel the encoder has to special-case: spineboy's `jump` has
    // bezier handles on an ik timeline, stored ahead of the next frame's values.
    let jump = &project.animations["jump"];
    let ik = jump.ik["front-foot-ik"].timeline.as_ref().unwrap();
    assert!(ik.len() > 1);
    assert!(matches!(ik[0].curve, Some(Curve::Bezier(_))), "expected a bezier ik segment, got {:?}", ik[0].curve);
}

#[test]
fn tank_animation_keeps_negative_draw_order_offsets() {
    let project = read_skel(&fixture("tank-pro.skel")).unwrap();
    let shoot = &project.animations["shoot"];
    let order = shoot.draw_order.as_ref().expect("shoot has a draw order timeline");
    assert_eq!(order.len(), 6);
    let negatives = order[0].offsets.iter().filter(|o| o.offset < 0).count();
    assert_eq!(negatives, 2, "frame 0 should keep two negative offsets: {:?}", order[0].offsets);
    let out = assert_round_trip("tank-pro.skel", &project, &[]);
    let again = read_skel(&out).unwrap();
    assert_eq!(again.animations["shoot"].draw_order.as_ref(), Some(order));
}

#[test]
fn goblins_multiple_skins_and_linked_meshes_survive() {
    let project = read_skel(&fixture("goblins-pro.skel")).unwrap();
    let names: Vec<&str> = project.skins.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    let linked = project
        .skins
        .iter()
        .flat_map(|s| s.attachments.values())
        .flat_map(|g| g.values())
        .filter(|a| {
            matches!(
                a.kind(),
                rig2d_core::model::AttachmentKind::Linkedmesh | rig2d_core::model::AttachmentKind::Weightedlinkedmesh
            )
        })
        .count();
    assert!(linked > 0, "goblins should contain linked meshes");
    assert_round_trip("goblins-pro.skel", &project, &[]);
}

// --- synthetic rig ----------------------------------------------------------

fn region(width: f64, height: f64) -> AttachmentData {
    AttachmentData {
        kind: Some(rig2d_core::model::AttachmentKind::Region),
        width: Some(width),
        height: Some(height),
        ..Default::default()
    }
}

fn put(project: &mut Project, slot_name: &str, att_name: &str, att: AttachmentData) {
    let skin = project.skins.iter_mut().find(|s| s.name == "default").expect("default skin");
    skin.attachments
        .entry(slot_name.to_string())
        .or_default()
        .insert(att_name.to_string(), att);
}

/// A project that exercises every attachment kind and every timeline channel the
/// codec claims to support.
fn rich_rig() -> Project {
    let mut p = Project::new("rich");
    p.skeleton.x = -12.5;
    p.skeleton.y = 34.25;
    p.skeleton.width = 640.0;
    p.skeleton.height = 480.0;
    p.skeleton.fps = Some(24.0);
    p.skeleton.reference_scale = Some(100.0);
    p.skeleton.images = Some("./images/".into());
    p.skeleton.audio = Some("./audio/".into());

    // --- bones: a plain chain plus the optional per-bone knobs ---------------
    p.bones.clear();
    p.bones.push(BoneData { name: "root".into(), ..Default::default() });
    p.bones.push(BoneData {
        name: "torso".into(),
        parent: Some("root".into()),
        length: Some(90.0),
        x: Some(4.0),
        y: Some(120.0),
        rotation: Some(90.0),
        scale_x: Some(1.25),
        scale_y: Some(0.75),
        shear_x: Some(3.0),
        shear_y: Some(-2.0),
        inherit_rotation: Some(true),
        inherit_scale: Some(false),
        // The 4.2 layout stores the inherit mode as a single `transform` byte, so
        // that is what round-trips; the legacy booleans above are ignored.
        transform: Some("noScale".into()),
        ..Default::default()
    });
    p.bones.push(BoneData {
        name: "arm".into(),
        parent: Some("torso".into()),
        length: Some(62.0),
        x: Some(70.0),
        rotation: Some(-20.0),
        transform: Some("noRotationOrReflection".into()),
        ..Default::default()
    });

    // --- slots: colour, dark/light, blend mode ------------------------------
    p.slots.clear();
    p.slots.push(SlotData {
        name: "body".into(),
        bone: "torso".into(),
        attachment: Some("body-region".into()),
        color: Some("ff8800cc".into()),
        ..Default::default()
    });
    p.slots.push(SlotData {
        name: "glow".into(),
        bone: "torso".into(),
        attachment: Some("glow-region".into()),
        blend: Some("additive".into()),
        // A slot carries one colour plus a dark shade; the light shade lives in
        // `color` (there is no separate light field on the wire).
        color: Some("ffffff80".into()),
        dark: Some("40201060".into()),
        ..Default::default()
    });
    p.slots.push(SlotData {
        name: "clip".into(),
        bone: "arm".into(),
        attachment: Some("clip".into()),
        ..Default::default()
    });
    p.slots.push(SlotData {
        name: "trail".into(),
        bone: "arm".into(),
        attachment: Some("trail-path".into()),
        ..Default::default()
    });
    p.slots.push(SlotData {
        name: "marker".into(),
        bone: "arm".into(),
        attachment: Some("marker".into()),
        blend: Some("multiply".into()),
        ..Default::default()
    });

    // --- constraints --------------------------------------------------------
    p.ik.push(IkData {
        name: "arm-ik".into(),
        bones: vec!["torso".into(), "arm".into()],
        target: "arm".into(),
        mix: Some(0.8),
        softness: Some(12.0),
        bend_positive: Some(false),
        compress: Some(1.0),
        stretch: Some(0.0),
        ..Default::default()
    });
    p.transform.push(TransformData {
        name: "torso-transform".into(),
        bones: vec!["torso".into()],
        target: "arm".into(),
        rotation: Some(45.0),
        x: Some(3.0),
        y: Some(-4.0),
        scale_x: Some(1.5),
        scale_y: Some(0.5),
        shear_y: Some(10.0),
        rotate_mix: Some(0.9),
        translate_mix: Some(0.4),
        scale_mix: Some(0.3),
        shear_mix: Some(0.2),
        ..Default::default()
    });
    p.path.push(PathData {
        name: "trail-path".into(),
        bones: vec!["torso".into()],
        target: "trail".into(),
        position_mode: Some("percent".into()),
        spacing_mode: Some("proportional".into()),
        rotate_mode: Some("chainScale".into()),
        rotation: Some(7.0),
        position: Some(0.25),
        spacing: Some(0.5),
        rotate_mix: Some(0.6),
        translate_mix: Some(0.7),
        ..Default::default()
    });
    p.physics.push(PhysicsData {
        name: "hair-physics".into(),
        bone: Some("arm".into()),
        x: Some(0.5),
        y: Some(0.25),
        rotate: Some(1.0),
        scale_x: Some(0.0),
        shear_x: Some(0.75),
        limit: Some(250.0),
        fps: Some(45),
        inertia: Some(1.5),
        strength: Some(0.75),
        damping: Some(0.4),
        mass: Some(2.5),
        wind: Some(3.0),
        gravity: Some(9.0),
        mix: Some(0.85),
        ..Default::default()
    });

    // --- events -------------------------------------------------------------
    p.events.push(EventData {
        name: "footstep".into(),
        int: Some(7),
        float: Some(0.5),
        string: Some("dirt".into()),
        audio: Some("step.ogg".into()),
        volume: Some(0.8),
        balance: Some(-0.25),
    });
    p.events.push(EventData { name: "ping".into(), ..Default::default() });

    // --- skins --------------------------------------------------------------
    p.skins = vec![Skin { name: "default".into(), attachments: BTreeMap::new() }];
    p.skins.push(Skin { name: "alt".into(), attachments: BTreeMap::new() });

    put(&mut p, "body", "body-region", AttachmentData { path: Some("body/body".into()), ..region(120.0, 44.0) });
    put(&mut p, "glow", "glow-region", region(64.0, 64.0));
    // Bounding box, plain and weighted.
    put(
        &mut p,
        "body",
        "body-bbox",
        AttachmentData {
            kind: Some(rig2d_core::model::AttachmentKind::Boundingbox),
            vertices: Some(vec![0.0, 0.0, 10.0, 0.0, 10.0, 10.0]),
            ..Default::default()
        },
    );
    put(
        &mut p,
        "body",
        "body-bbox-weighted",
        AttachmentData {
            kind: Some(rig2d_core::model::AttachmentKind::Boundingbox),
            bones: Some(vec!["torso".into()]),
            // [boneCount, boneIndex, x, y, weight] per vertex
            vertices: Some(vec![1.0, 0.0, 1.0, 2.0, 1.0, 1.0, 0.0, 3.0, 4.0, 1.0]),
            ..Default::default()
        },
    );
    // Quad mesh: 4 vertices, hull 0..4, 2 triangles, with edges.
    put(
        &mut p,
        "body",
        "body-mesh",
        AttachmentData {
            kind: Some(rig2d_core::model::AttachmentKind::Mesh),
            path: Some("body/body".into()),
            vertices: Some(vec![0.0, 0.0, 40.0, 0.0, 40.0, 30.0, 0.0, 30.0]),
            uvs: Some(vec![0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0]),
            triangles: Some(vec![0, 1, 2, 2, 3, 0]),
            hull: Some(vec![0, 1, 2, 3]),
            edges: Some(vec![0, 1, 1, 2, 2, 3, 3, 0]),
            width: Some(40.0),
            height: Some(30.0),
            color: Some("ffffff80".into()),
            ..Default::default()
        },
    );
    // Weighted mesh: 3 vertices weighted to a single bone.
    put(
        &mut p,
        "body",
        "body-mesh-weighted",
        AttachmentData {
            kind: Some(rig2d_core::model::AttachmentKind::Weightedmesh),
            bones: Some(vec!["torso".into()]),
            vertices: Some(vec![
                1.0, 0.0, 1.0, 1.0, 1.0, //
                1.0, 0.0, 2.0, 2.0, 1.0, //
                1.0, 0.0, 3.0, 3.0, 1.0,
            ]),
            uvs: Some(vec![0.0, 1.0, 0.5, 0.0, 1.0, 1.0]),
            triangles: Some(vec![0, 1, 2]),
            hull: Some(vec![0, 1, 2]),
            width: Some(10.0),
            height: Some(10.0),
            ..Default::default()
        },
    );
    // Linked mesh pointing at the plain quad, and its weighted twin.
    put(
        &mut p,
        "body",
        "body-mesh-linked",
        AttachmentData {
            kind: Some(rig2d_core::model::AttachmentKind::Linkedmesh),
            parent: Some("body-mesh".into()),
            deform: Some(false),
            width: Some(40.0),
            height: Some(30.0),
            color: Some("00ff00ff".into()),
            ..Default::default()
        },
    );
    put(
        &mut p,
        "body",
        "body-mesh-linked-weighted",
        AttachmentData {
            kind: Some(rig2d_core::model::AttachmentKind::Weightedlinkedmesh),
            parent: Some("body-mesh-weighted".into()),
            skin: Some("alt".into()),
            deform: Some(true),
            width: Some(10.0),
            height: Some(10.0),
            ..Default::default()
        },
    );
    // Path: 6 vertices so there are 2 lengths.
    put(
        &mut p,
        "trail",
        "trail-path",
        AttachmentData {
            kind: Some(rig2d_core::model::AttachmentKind::Path),
            closed: Some(true),
            constant_speed: Some(true),
            color: Some("ff00ffff".into()),
            vertices: Some(vec![0.0, 0.0, 20.0, 10.0, 40.0, 0.0, 60.0, -10.0, 80.0, 0.0, 100.0, 10.0]),
            lengths: Some(vec![26.0, 90.0]),
            ..Default::default()
        },
    );
    // Point attachment.
    put(
        &mut p,
        "marker",
        "marker",
        AttachmentData {
            kind: Some(rig2d_core::model::AttachmentKind::Point),
            rotation: Some(33.0),
            x: Some(5.0),
            y: Some(-6.0),
            color: Some("3366ffff".into()),
            ..Default::default()
        },
    );
    // Clipping attachment ending at the same slot.
    put(
        &mut p,
        "clip",
        "clip",
        AttachmentData {
            kind: Some(rig2d_core::model::AttachmentKind::Clipping),
            end: Some("trail".into()),
            color: Some("80808080".into()),
            vertices: Some(vec![0.0, 0.0, 50.0, 0.0, 50.0, 50.0, 0.0, 50.0]),
            ..Default::default()
        },
    );

    // --- one animation touching every channel -------------------------------
    let mut anim = Animation::default();
    anim.bones.insert(
        "torso".into(),
        BoneTimelines {
            rotate: Some(vec![
                AngleKey { time: 0.0, angle: 0.0, curve: None },
                AngleKey { time: 0.25, angle: 15.0, curve: Some(Curve::Bezier(vec![0.25, 0.1, 0.25, 1.0])) },
                AngleKey { time: 0.5, angle: -5.0, curve: Some(Curve::Stepped) },
                AngleKey { time: 0.75, angle: 30.0, curve: None },
            ]),
            translate: Some(vec![
                XYKey { time: 0.0, x: 0.0, y: 0.0, curve: None },
                XYKey { time: 0.5, x: 10.0, y: -20.0, curve: None },
            ]),
            scale: Some(vec![
                XYKey { time: 0.0, x: 1.0, y: 1.0, curve: Some(Curve::Bezier(vec![0.1, 0.2, 0.8, 0.9])) },
                XYKey { time: 0.5, x: 1.5, y: 0.5, curve: None },
            ]),
            shear: Some(vec![
                XYKey { time: 0.0, x: 0.0, y: 0.0, curve: None },
                XYKey { time: 0.5, x: 4.0, y: -4.0, curve: None },
            ]),
        },
    );
    anim.slots.insert(
        "glow".into(),
        SlotTimelines {
            color: Some(vec![
                ColorKey { time: 0.0, color: Some("ffffff80".into()), curve: Some(Curve::Bezier(vec![0.4, 0.0, 0.6, 1.0])) },
                ColorKey { time: 0.4, color: Some("ff000040".into()), curve: None },
            ]),
            light: Some(vec![
                TwoColorKey { time: 0.0, light: Some("ffffffff".into()), dark: Some("000000ff".into()), curve: Some(Curve::Stepped) },
                TwoColorKey { time: 0.5, light: Some("80ff00ff".into()), dark: Some("402000ff".into()), curve: None },
            ]),
            ..Default::default()
        },
    );
    anim.slots.insert(
        "body".into(),
        SlotTimelines {
            attachment: Some(vec![
                NameKey { time: 0.0, name: Some("body-region".into()), curve: None },
                NameKey { time: 0.5, name: Some("body-mesh".into()), curve: None },
                NameKey { time: 1.0, name: None, curve: None },
            ]),
            ..Default::default()
        },
    );
    anim.ik.insert(
        "arm-ik".into(),
        ConstraintTimelines {
            timeline: Some(vec![
                ConstraintKey { time: 0.0, mix: Some(1.0), softness: Some(0.0), bend_positive: Some(true), compress: Some(0.0), stretch: Some(0.0), curve: None, ..Default::default() },
                // A bezier segment on an ik timeline: the handles are stored ahead
                // of the next frame's values, which is what makes this channel
                // special.
                ConstraintKey {
                    time: 0.5,
                    mix: Some(0.5),
                    softness: Some(8.0),
                    bend_positive: Some(false),
                    compress: Some(1.0),
                    stretch: Some(1.0),
                    curve: Some(Curve::Bezier(vec![0.3, 0.7, 0.6, 0.9])),
                    ..Default::default()
                },
                ConstraintKey { time: 1.0, mix: Some(0.0), softness: Some(4.0), bend_positive: Some(true), compress: Some(0.0), stretch: Some(0.0), curve: None, ..Default::default() },
            ]),
        },
    );
    anim.transform.insert(
        "torso-transform".into(),
        ConstraintTimelines {
            timeline: Some(vec![
                ConstraintKey {
                    time: 0.0,
                    rotate_mix: Some(1.0),
                    translate_mix: Some(1.0),
                    scale_mix: Some(1.0),
                    shear_mix: Some(1.0),
                    curve: Some(Curve::Stepped),
                    ..Default::default()
                },
                ConstraintKey {
                    time: 0.6,
                    rotate_mix: Some(0.5),
                    translate_mix: Some(0.25),
                    scale_mix: Some(0.75),
                    shear_mix: Some(0.125),
                    ..Default::default()
                },
            ]),
        },
    );
    // Path and physics timelines: the model keeps one timeline per constraint,
    // and the wire gives each channel its own timeline, so a key list carries a
    // single channel (see `single_channel_constraint_timelines`).
    anim.path.insert(
        "trail-path".into(),
        ConstraintTimelines {
            timeline: Some(vec![
                ConstraintKey { time: 0.0, position: Some(0.0), curve: Some(Curve::Bezier(vec![0.2, 0.0, 0.8, 1.0])), ..Default::default() },
                ConstraintKey { time: 0.5, position: Some(0.75), ..Default::default() },
            ]),
        },
    );
    anim.physics.insert(
        "hair-physics".into(),
        ConstraintTimelines {
            timeline: Some(vec![
                ConstraintKey { time: 0.0, inertia: Some(1.0), curve: Some(Curve::Stepped), ..Default::default() },
                ConstraintKey { time: 0.5, inertia: Some(0.5), ..Default::default() },
            ]),
        },
    );
    // Deform: a non-weighted quad (4 vertices) and the weighted triangle.
    anim.deform.insert(
        "body".into(),
        [
            (
                "body-mesh".to_string(),
                vec![
                    // Every frame starts and ends on a non-zero offset so the
                    // encoder's zero-run trimming reproduces the list verbatim.
                    DeformKey { time: 0.0, offset: Some(vec![0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.25]), vertices: None, curve: Some(Curve::Stepped) },
                    DeformKey { time: 0.5, offset: Some(vec![1.0, -1.0, 2.0, 0.0, -2.0, 1.0, 0.5, -0.5]), vertices: None, curve: None },
                    DeformKey { time: 1.0, offset: Some(vec![0.25, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.75]), vertices: None, curve: None },
                ],
            ),
            (
                "body-mesh-weighted".to_string(),
                vec![
                    DeformKey { time: 0.0, offset: Some(vec![0.5, 0.0, 1.0, 2.0, 3.0, 0.25]), vertices: None, curve: Some(Curve::Bezier(vec![0.5, 0.0, 0.5, 1.0])) },
                    DeformKey { time: 0.5, offset: Some(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]), vertices: None, curve: None },
                ],
            ),
        ]
        .into_iter()
        .collect(),
    );
    anim.draw_order = Some(vec![
        DrawOrderKey { time: 0.0, offsets: vec![] },
        DrawOrderKey {
            time: 0.5,
            offsets: vec![
                SlotOffset { slot: "trail".into(), offset: 2 },
                SlotOffset { slot: "marker".into(), offset: -2 },
            ],
        },
    ]);
    anim.events = Some(vec![
        EventKey { time: 0.0, name: "footstep".into(), int: Some(3), float: Some(0.25), string: Some("grass".into()), volume: Some(0.6), balance: Some(0.1), curve: None },
        EventKey { time: 0.75, name: "ping".into(), int: Some(0), float: Some(0.0), string: None, volume: None, balance: None, curve: None },
    ]);
    p.animations.insert("full".into(), anim);

    p
}

#[test]
fn rich_rig_round_trips() {
    // A hand-built project omits fields the binary always stores (a bone rotation,
    // a slot colour, ...), so the first decode fills them in. That normalisation
    // is a reader property pinned by `missing_fields_come_back_as_defaults`; from
    // there the round trip has to be exact.
    let canonical = read_skel(&write_skel(&rich_rig()).unwrap()).unwrap();
    assert_round_trip("rich rig", &canonical, &[]);
}

#[test]
fn rich_rig_keeps_every_attachment_kind() {
    use rig2d_core::model::AttachmentKind;
    let decoded = read_skel(&write_skel(&rich_rig()).unwrap()).unwrap();
    let kinds: Vec<AttachmentKind> = decoded
        .skins
        .iter()
        .flat_map(|s| s.attachments.values())
        .flat_map(|g| g.values())
        .map(|a| a.kind())
        .collect();
    for expected in [
        AttachmentKind::Region,
        AttachmentKind::Boundingbox,
        AttachmentKind::Mesh,
        AttachmentKind::Weightedmesh,
        AttachmentKind::Linkedmesh,
        AttachmentKind::Path,
        AttachmentKind::Point,
        AttachmentKind::Clipping,
    ] {
        assert!(kinds.contains(&expected), "missing {expected:?} in {kinds:?}");
    }
    // `Weightedlinkedmesh` is absent on purpose: the wire has a single linked-mesh
    // type and inherits the weighting from the parent mesh, so both variants
    // decode as `Linkedmesh` (documented in the module docs).
    let weighted_linked = &decoded.skins[0].attachments["body"]["body-mesh-linked-weighted"];
    assert_eq!(weighted_linked.parent.as_deref(), Some("body-mesh-weighted"));
    // Vertex payloads must survive byte-for-byte, including the weighted forms.
    let mesh = &decoded.skins[0].attachments["body"]["body-mesh"];
    assert_eq!(mesh.uvs.as_ref().unwrap().len(), 8);
    assert_eq!(mesh.triangles.as_ref().unwrap(), &vec![0, 1, 2, 2, 3, 0]);
    assert_eq!(mesh.hull.as_ref().unwrap(), &vec![0, 1, 2, 3]);
    assert_eq!(mesh.edges.as_ref().unwrap(), &vec![0, 1, 1, 2, 2, 3, 3, 0]);
    let weighted = &decoded.skins[0].attachments["body"]["body-mesh-weighted"];
    assert!(weighted.is_weighted());
    assert_eq!(weighted.vertices.as_ref().unwrap().len(), 15);
    let path = &decoded.skins[0].attachments["trail"]["trail-path"];
    assert_eq!(path.lengths.as_ref().unwrap().len(), 2);
    assert_eq!(path.closed, Some(true));
}

#[test]
fn rich_rig_keeps_every_timeline_channel() {
    let decoded = read_skel(&write_skel(&rich_rig()).unwrap()).unwrap();
    let anim = &decoded.animations["full"];

    // Bones: four channels, with stepped/linear/bezier segments preserved.
    let torso = &anim.bones["torso"];
    assert_eq!(torso.rotate.as_ref().unwrap().len(), 4);
    match torso.rotate.as_ref().unwrap()[1].curve.as_ref().unwrap() {
        Curve::Bezier(c) => {
            for (got, want) in c.iter().zip([0.25, 0.1, 0.25, 1.0]) {
                assert!((got - want).abs() < 1e-5, "rotate bezier {c:?}");
            }
        }
        other => panic!("expected a bezier segment, got {other:?}"),
    }
    assert_eq!(torso.rotate.as_ref().unwrap()[2].curve, Some(Curve::Stepped));
    assert_eq!(torso.translate.as_ref().unwrap().len(), 2);
    assert_eq!(torso.scale.as_ref().unwrap()[1].x, 1.5);
    assert_eq!(torso.shear.as_ref().unwrap()[1].y, -4.0);

    // Slots: attachment + single colour + two colour, on separate slots.
    assert_eq!(anim.slots["body"].attachment.as_ref().unwrap().len(), 3);
    assert!(anim.slots["body"].attachment.as_ref().unwrap()[2].name.is_none());
    assert_eq!(anim.slots["glow"].color.as_ref().unwrap().len(), 2);
    assert_eq!(anim.slots["glow"].color.as_ref().unwrap()[1].color.as_deref(), Some("ff000040"));
    assert_eq!(anim.slots["glow"].light.as_ref().unwrap().len(), 2);
    assert_eq!(anim.slots["glow"].light.as_ref().unwrap()[1].dark.as_deref(), Some("402000ff"));

    // Constraints: ik keeps softness/compress/stretch and its bezier segment.
    let ik = anim.ik["arm-ik"].timeline.as_ref().unwrap();
    assert_eq!(ik.len(), 3);
    assert_eq!(ik[1].mix, Some(0.5));
    assert_eq!(ik[1].softness, Some(8.0));
    assert_eq!(ik[1].bend_positive, Some(false));
    assert_eq!(ik[1].compress, Some(1.0));
    assert_eq!(ik[1].stretch, Some(1.0));
    match ik[1].curve.as_ref().unwrap() {
        Curve::Bezier(c) => {
            for (got, want) in c.iter().zip([0.3, 0.7, 0.6, 0.9]) {
                assert!((got - want).abs() < 1e-5, "ik bezier {c:?}");
            }
        }
        other => panic!("expected a bezier segment, got {other:?}"),
    }
    assert_eq!(anim.transform["torso-transform"].timeline.as_ref().unwrap()[0].curve, Some(Curve::Stepped));
    let path = anim.path["trail-path"].timeline.as_ref().unwrap();
    assert!((path[1].position.unwrap() - 0.75).abs() < 1e-5);
    let physics = anim.physics["hair-physics"].timeline.as_ref().unwrap();
    assert!((physics[0].inertia.unwrap() - 1.0).abs() < 1e-5);

    // Deform, draw order and events.
    assert_eq!(anim.deform["body"]["body-mesh"].len(), 3);
    assert_eq!(anim.deform["body"]["body-mesh"][1].offset.as_ref().unwrap()[0], 1.0);
    assert_eq!(anim.draw_order.as_ref().unwrap().len(), 2);
    assert_eq!(anim.draw_order.as_ref().unwrap()[1].offsets[1].offset, -2);
    assert_eq!(anim.events.as_ref().unwrap()[0].name, "footstep");
    assert_eq!(anim.events.as_ref().unwrap()[0].string.as_deref(), Some("grass"));
}

#[test]
fn rich_rig_header_and_constraints_survive() {
    let decoded = read_skel(&write_skel(&rich_rig()).unwrap()).unwrap();
    let h = &decoded.skeleton;
    assert_eq!(h.x, -12.5);
    assert_eq!(h.y, 34.25);
    assert_eq!(h.width, 640.0);
    assert_eq!(h.height, 480.0);
    assert_eq!(h.fps, Some(24.0));
    assert_eq!(h.reference_scale, Some(100.0));
    assert_eq!(h.images.as_deref(), Some("./images/"));
    assert_eq!(h.audio.as_deref(), Some("./audio/"));

    let torso = &decoded.bones[1];
    assert_eq!(torso.parent.as_deref(), Some("root"));
    assert_eq!(torso.shear_x, Some(3.0));
    // `inheritScale: false` is spelled `noScale` in the 4.2 transform mode.
    assert_eq!(torso.transform.as_deref(), Some("noScale"));
    assert_eq!(decoded.bones[2].transform.as_deref(), Some("noRotationOrReflection"));
    assert_eq!(decoded.bones[0].transform.as_deref(), Some("normal"));

    assert_eq!(decoded.slots[0].color.as_deref(), Some("ff8800cc"));
    assert_eq!(decoded.slots[1].blend.as_deref(), Some("additive"));
    assert_eq!(decoded.slots[1].color.as_deref(), Some("ffffff80"));
    // The dark shade is RGB only, so the `60` alpha of the fixture is dropped.
    assert_eq!(decoded.slots[1].dark.as_deref(), Some("402010"));
    assert_eq!(decoded.slots[4].blend.as_deref(), Some("multiply"));

    assert_eq!(decoded.ik[0].bones, vec!["torso".to_string(), "arm".to_string()]);
    assert_eq!(decoded.ik[0].compress, Some(1.0));
    assert!((decoded.transform[0].shear_mix.unwrap() - 0.2).abs() < 1e-5);
    assert_eq!(decoded.path[0].position_mode.as_deref(), Some("percent"));
    assert_eq!(decoded.path[0].rotate_mode.as_deref(), Some("chainScale"));
    let physics = &decoded.physics[0];
    assert_eq!(physics.bone.as_deref(), Some("arm"));
    assert_eq!(physics.fps, Some(45));
    assert!((physics.limit.unwrap() - 250.0).abs() < 1e-5);
    assert!((physics.mass.unwrap() - 2.5).abs() < 1e-5);

    assert_eq!(decoded.events[0].audio.as_deref(), Some("step.ogg"));
    assert_eq!(decoded.events[0].int, Some(7));
}

// --- format edges -----------------------------------------------------------

#[test]
fn writing_is_deterministic() {
    // Determinism starts from the canonical form: a hand-built project omits
    // fields the binary always stores, so the first decode fills them in and the
    // string table grows. From there the bytes are a fixed point.
    let project = read_skel(&write_skel(&rich_rig()).unwrap()).unwrap();
    let a = write_skel(&project).unwrap();
    let b = write_skel(&project).unwrap();
    assert_eq!(a, b, "writing the same project twice must be byte identical");
    let decoded = read_skel(&a).unwrap();
    let again = write_skel(&decoded).unwrap();
    if again != a {
        let at = a.iter().zip(&again).position(|(x, y)| x != y).unwrap_or(a.len().min(again.len()));
        let lo = at.saturating_sub(20);
        panic!(
            "not a fixed point: differs at byte {at} (lengths {} vs {})\n  first: {:02x?}\n  again: {:02x?}",
            a.len(),
            again.len(),
            &a[lo..(at + 20).min(a.len())],
            &again[lo..(at + 20).min(again.len())]
        );
    }
}

#[test]
fn deform_zero_runs_are_normalised() {
    // The wire stores a start index plus the run of non-zero offsets, so a frame
    // of only zeroes has no representation beyond "empty". A project that spells
    // out zeroes therefore comes back with an empty offset list — a documented,
    // value-preserving normalisation (a missing offset means zero).
    let mut p = Project::new("deform");
    p.bones = vec![BoneData { name: "root".into(), ..Default::default() }];
    p.slots = vec![SlotData { name: "s".into(), bone: "root".into(), ..Default::default() }];
    p.skins = vec![Skin { name: "default".into(), ..Default::default() }];
    put(
        &mut p,
        "s",
        "m",
        AttachmentData {
            kind: Some(rig2d_core::model::AttachmentKind::Mesh),
            vertices: Some(vec![0.0, 0.0, 4.0, 0.0, 4.0, 4.0]),
            uvs: Some(vec![0.0, 1.0, 0.5, 0.0, 1.0, 1.0]),
            triangles: Some(vec![0, 1, 2]),
            width: Some(4.0),
            height: Some(4.0),
            ..Default::default()
        },
    );
    let mut anim = Animation::default();
    anim.deform.insert(
        "s".into(),
        [(
            "m".to_string(),
            vec![
                DeformKey { time: 0.0, offset: Some(vec![0.0; 6]), vertices: None, curve: None },
                DeformKey { time: 1.0, offset: Some(vec![0.0, 5.0, 0.0, 0.0, 0.0, 0.0]), vertices: None, curve: None },
            ],
        )]
        .into_iter()
        .collect(),
    );
    p.animations.insert("a".into(), anim);

    let decoded = read_skel(&write_skel(&p).unwrap()).unwrap();
    let keys = &decoded.animations["a"].deform["s"]["m"];
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0].offset.as_deref(), Some(&[][..]), "all-zero frame collapses to empty");
    assert_eq!(keys[1].offset.as_deref(), Some(&[0.0, 5.0][..]), "leading and trailing zeroes are dropped");
}

#[test]
fn empty_project_round_trips() {
    let p = Project::new("empty");
    let bytes = write_skel(&p).unwrap();
    let decoded = read_skel(&bytes).unwrap();
    assert_eq!(decoded.bones.len(), p.bones.len());
    assert!(decoded.slots.is_empty());
    assert!(decoded.animations.is_empty());
    assert_eq!(write_skel(&decoded).unwrap(), bytes);
}

#[test]
fn truncated_input_is_reported_not_panicked() {
    let bytes = fixture("coin-pro.skel");
    for cut in [0usize, 1, 4, 8, 9, 12, 32, 64, 200, 1000, bytes.len() - 1] {
        match read_skel(&bytes[..cut]) {
            Ok(_) => panic!("truncating to {cut} bytes should not decode"),
            Err(message) => assert!(!message.is_empty(), "truncating to {cut} bytes gave an empty error"),
        }
    }
}

#[test]
fn corrupt_input_is_reported_not_panicked() {
    // Sweep single-byte corruptions through a whole export. Any of them may fail
    // to decode — that is the point — but none may panic, and no corrupt file may
    // decode into something with the wrong number of bones.
    let bytes = fixture("coin-pro.skel");
    let bones = read_skel(&bytes).unwrap().bones.len();
    let mut rejected = 0usize;
    let mut index = 16;
    while index < bytes.len() {
        let mut broken = bytes.clone();
        broken[index] ^= 0x5a;
        match read_skel(&broken) {
            Ok(project) => assert_eq!(project.bones.len(), bones, "byte {index} decoded into a different skeleton"),
            Err(message) => {
                assert!(!message.is_empty(), "byte {index} gave an empty error");
                rejected += 1;
            }
        }
        index += 3;
    }
    assert!(rejected > 40, "only {rejected} corruptions were detected; the reader is too permissive");
}

#[test]
fn missing_fields_come_back_as_defaults() {
    // The binary always stores a bone transform and a slot colour, so a project
    // that leaves them `None` decodes with the format defaults filled in.
    let mut p = Project::new("defaults");
    p.bones = vec![BoneData { name: "root".into(), ..Default::default() }];
    p.slots = vec![SlotData { name: "s".into(), bone: "root".into(), ..Default::default() }];
    p.skins = vec![Skin { name: "default".into(), ..Default::default() }];
    let decoded = read_skel(&write_skel(&p).unwrap()).unwrap();
    let bone = &decoded.bones[0];
    assert_eq!(bone.rotation, Some(0.0));
    assert_eq!(bone.scale_x, Some(1.0));
    assert_eq!(bone.scale_y, Some(1.0));
    assert_eq!(bone.transform.as_deref(), Some("normal"));
    assert_eq!(decoded.slots[0].color.as_deref(), Some("ffffffff"));
}

#[test]
fn two_colour_dark_has_no_alpha_on_the_wire() {
    // Both the two-colour timeline and the slot dark shade store only three bytes,
    // so their alpha reads back as fully opaque; only the light shade has alpha.
    let decoded = read_skel(&write_skel(&rich_rig()).unwrap()).unwrap();
    let light = &decoded.animations["full"].slots["glow"].light.as_ref().unwrap();
    assert_eq!(light[0].dark.as_deref(), Some("000000ff"));
    assert_eq!(light[0].light.as_deref(), Some("ffffffff"));
    assert_eq!(decoded.slots[1].dark.as_deref(), Some("402010"));
}

#[test]
fn trailing_curve_is_not_representable() {
    // A timeline's last key has no segment after it, so a curve set there has no
    // place on the wire and comes back as `None`. Keys before it keep theirs.
    let mut p = Project::new("trailing");
    p.bones = vec![BoneData { name: "root".into(), ..Default::default() }];
    p.skins = vec![Skin { name: "default".into(), ..Default::default() }];
    let keys = vec![
        AngleKey { time: 0.0, angle: 0.0, curve: Some(Curve::Stepped) },
        AngleKey { time: 1.0, angle: 45.0, curve: Some(Curve::Bezier(vec![0.1, 0.1, 0.9, 0.9])) },
    ];
    let mut anim = Animation::default();
    anim.bones.insert("root".into(), BoneTimelines { rotate: Some(keys), ..Default::default() });
    p.animations.insert("a".into(), anim);

    let decoded = read_skel(&write_skel(&p).unwrap()).unwrap();
    let rotate = decoded.animations["a"].bones["root"].rotate.as_ref().unwrap();
    assert_eq!(rotate[0].curve, Some(Curve::Stepped), "a segment curve survives");
    assert_eq!(rotate[1].curve, None, "the trailing curve is dropped");
}

#[test]
fn single_channel_constraint_timelines() {
    // Path and physics constraints have several timeline channels on the wire, but
    // the model keeps one timeline per constraint, so only one channel is carried.
    // Writing then reading is nevertheless stable.
    let mut p = Project::new("channels");
    p.bones = vec![BoneData { name: "root".into(), ..Default::default() }];
    p.slots = vec![SlotData { name: "s".into(), bone: "root".into(), ..Default::default() }];
    p.skins = vec![Skin { name: "default".into(), ..Default::default() }];
    p.path.push(PathData { name: "pc".into(), bones: vec!["root".into()], target: "s".into(), ..Default::default() });
    p.physics.push(PhysicsData { name: "ph".into(), bone: Some("root".into()), ..Default::default() });
    let mut anim = Animation::default();
    anim.path.insert(
        "pc".into(),
        ConstraintTimelines {
            timeline: Some(vec![
                ConstraintKey { time: 0.0, spacing: Some(0.1), ..Default::default() },
                ConstraintKey { time: 1.0, spacing: Some(0.9), ..Default::default() },
            ]),
        },
    );
    anim.physics.insert(
        "ph".into(),
        ConstraintTimelines {
            timeline: Some(vec![
                ConstraintKey { time: 0.0, gravity: Some(1.5), ..Default::default() },
                ConstraintKey { time: 1.0, gravity: Some(-1.5), ..Default::default() },
            ]),
        },
    );
    p.animations.insert("a".into(), anim);

    let bytes = write_skel(&p).unwrap();
    let decoded = read_skel(&bytes).unwrap();
    let path = decoded.animations["a"].path["pc"].timeline.as_ref().unwrap();
    assert_eq!(path.len(), 2);
    assert!((path[1].spacing.unwrap() - 0.9).abs() < 1e-5);
    let physics = decoded.animations["a"].physics["ph"].timeline.as_ref().unwrap();
    assert!((physics[1].gravity.unwrap() + 1.5).abs() < 1e-5);
    assert_eq!(write_skel(&decoded).unwrap(), bytes);
}

#[test]
fn older_projects_are_upgraded_to_the_42_layout_on_write() {
    let mut p = rich_rig();
    for version in ["4.2.0", "4.2.22", "4.2.43", "3.8.75", "3.8.99", "4.0.64", "4.1.24"] {
        p.skeleton.spine = Some(version.into());
        let bytes = write_skel(&p).with_context(|| format!("{version} should be writable")).unwrap();
        // The header names the layout the bytes actually use, whatever the source
        // project was saved as.
        let text = String::from_utf8_lossy(&bytes[4..40.min(bytes.len())]).to_string();
        assert!(text.contains("4.2."), "{version} wrote a header without 4.2: {text:?}");
        let back = read_skel(&bytes).unwrap();
        assert_eq!(back.bones.len(), p.bones.len(), "{version} round trip");
    }
}

trait WithContext<T> {
    fn with_context(self, message: impl FnOnce() -> String) -> Result<T, String>;
}

impl<T> WithContext<T> for Result<T, String> {
    fn with_context(self, message: impl FnOnce() -> String) -> Result<T, String> {
        self.map_err(|e| format!("{}: {e}", message()))
    }
}

#[test]
fn writer_rejects_dangling_references() {
    // A timeline naming a bone that does not exist must fail loudly instead of
    // producing a file the official runtimes reject.
    let mut p = Project::new("dangling");
    let mut anim = Animation::default();
    anim.bones.insert(
        "ghost".into(),
        BoneTimelines { rotate: Some(vec![AngleKey { time: 0.0, angle: 0.0, curve: None }]), ..Default::default() },
    );
    p.animations.insert("a".into(), anim);
    let err = write_skel(&p).expect_err("unknown bone must be rejected");
    assert!(err.contains("ghost"), "{err}");
}

#[test]
fn nonessential_block_is_written_so_editor_data_survives() {
    let decoded = read_skel(&write_skel(&rich_rig()).unwrap()).unwrap();
    // Bone colours, mesh edges and image sizes only exist in the non-essential
    // block; if it were skipped these would come back empty.
    let mesh = &decoded.skins[0].attachments["body"]["body-mesh"];
    assert_eq!(mesh.edges.as_ref().unwrap().len(), 8);
    assert_eq!(mesh.width, Some(40.0));
    assert_eq!(mesh.height, Some(30.0));
}
