//! The three ways a Spine document can come back "wrong when opened in Spine"
//! without any number changing: a timeline value applied as an absolute instead
//! of an offset, a key that means "hide this" written away, and a skeleton that
//! does not say which layout it is.
//!
//! Each test here is a guard on one of those, using the project shipped with the
//! repository that first exposed it.

use rig2d_core::curve::{eval_name, AngleKey, Curve, NameKey, XYKey};
use rig2d_core::model::{Project, SPINE_VERSION};
use rig2d_core::runtime::Skeleton;

const REAL: &str = include_str!("data/1_Khunglong_rt.json");
/// Spine's own 4.2 export of the example rig, used as the authority on layout.
const OFFICIAL: &str = include_str!("data/spineboy-official-4.2.json");

fn real() -> Project {
    let mut p = Project::from_json_str(REAL).expect("the shipped project parses");
    p.normalize("khunglong");
    p
}

fn official() -> Project {
    let mut p = Project::from_json_str(OFFICIAL).expect("Spine's own export parses");
    p.normalize("spineboy");
    p
}

#[test]
fn bone_timeline_values_are_offsets_from_the_setup_pose() {
    // `hip` binds at 135° and its idle keys are small numbers around zero. If a key
    // were written as the absolute angle, the whole rig would snap flat.
    let p = real();
    let mut sk = Skeleton::new(&p);
    let hip = sk.bone_index("hip").expect("hip");
    let setup = sk.bones[hip].setup.rotation;
    assert!(setup > 100.0, "the bind pose is a big angle: {setup}");

    sk.apply_animation("idle", 0.0);
    let key = p.animations["idle"].bones["hip"]
        .rotate
        .as_ref()
        .and_then(|k| k.first())
        .map(|k| k.angle)
        .unwrap_or(0.0);
    let got = sk.bones[hip].pose.rotation;
    assert!(
        (got - (setup + key)).abs() < 1e-6,
        "rotation {got} should be setup {setup} + key {key}"
    );
    assert!(got > 100.0, "the bone must keep its bind angle, got {got}");
}

#[test]
fn translate_keys_are_offsets_and_scale_keys_are_factors() {
    let p = real();
    let mut sk = Skeleton::new(&p);
    sk.apply_animation("idle", 0.0);

    // A bound offset must survive a timeline that only nudges the bone.
    let all_than = sk.bone_index("all_than").expect("all_than");
    let setup = sk.bones[all_than].setup;
    let pose = sk.bones[all_than].pose;
    assert!(
        (pose.x - setup.x).abs() < 1.0 && (pose.y - setup.y).abs() < 6.0,
        "the translate key moves the bone by its own value, not to it: {setup:?} -> {pose:?}"
    );

    // The mirrored parent keeps its sign through a scale timeline.
    let all = sk.bone_index("All").expect("All");
    assert_eq!(sk.bones[all].setup.scale_x, -1.0);
    assert!(
        sk.bones[all].pose.scale_x < 0.0,
        "a mirrored bone stays mirrored: {}",
        sk.bones[all].pose.scale_x
    );
}

#[test]
fn a_null_attachment_key_survives_a_json_round_trip() {
    // `{"time":0.5,"name":null}` hides the attachment; dropping the field turns it
    // into "keep the previous one", which is a different animation.
    let p = real();
    let keys = p.animations["atk"].slots["SparkA"]
        .attachment
        .as_ref()
        .expect("SparkA has an attachment timeline");
    assert!(
        keys.iter().any(|k| k.name.is_none()),
        "the fixture hides the attachment at some point"
    );

    let json = p.to_skeleton_json(false, SPINE_VERSION).unwrap();
    assert!(
        json.contains("\"name\":null"),
        "a hiding key keeps its null name"
    );
    let back = Project::from_json_str(&json).unwrap();
    let round = back.animations["atk"].slots["SparkA"]
        .attachment
        .as_ref()
        .expect("the timeline came back");
    assert_eq!(round.len(), keys.len());
    assert!(round.iter().any(|k| k.name.is_none()), "the hiding key came back");
    // And it still evaluates to "hidden" rather than to the previous attachment.
    // The outer option means "a key covers this time", the inner one is the name.
    let last = round.last().map(|k| k.time).unwrap_or(0.0);
    assert_eq!(eval_name(round, last), Some(None), "hiding is what the key says");
}

#[test]
fn an_exported_skeleton_names_its_layout() {
    let p = real();
    let json = p.to_skeleton_json(true, SPINE_VERSION).unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        value["skeleton"]["spine"], SPINE_VERSION,
        "a reader that cannot version the file has to guess at the layout"
    );
}

#[test]
fn the_shipped_project_keeps_its_rig_and_animations() {
    let p = real();
    assert_eq!(p.bones.len(), 29);
    assert_eq!(p.slots.len(), 18);
    assert_eq!(p.ik.len(), 2);
    let names: Vec<&str> = p.animations.keys().map(|s| s.as_str()).collect();
    for want in ["atk", "die", "hit", "idle", "walk"] {
        assert!(names.contains(&want), "{want} is missing from {names:?}");
    }
    // The meshes with the odd legacy vertex arrays must still report their real
    // triangle count, which is what a renderer uses.
    let skin = &p.skins[0];
    let mesh = &skin.attachments["duoi"]["duoi"];
    assert_eq!(mesh.triangles.as_ref().map(|t| t.len()).unwrap_or(0), 255);
    assert_eq!(mesh.uvs.as_ref().map(|u| u.len()).unwrap_or(0), 174);
}

#[test]
fn a_name_key_writes_null_and_not_an_absent_field() {
    let key = NameKey { time: 1.0, name: None, curve: None };
    let json = serde_json::to_string(&key).unwrap();
    assert_eq!(json, r#"{"time":1.0,"name":null}"#);
    let back: NameKey = serde_json::from_str(&json).unwrap();
    assert_eq!(back, key);
}



#[test]
fn a_curve_writes_one_block_of_four_per_channel() {
    // Spine's reader indexes the control points as `curve.get(value << 2)`, so a
    // two-channel timeline needs two blocks. Writing one block makes the second
    // channel read past the end, and the rig then "does not assemble" even though
    // every key and every value in the file is correct.
    let bezier = Some(Curve::Bezier(vec![0.25, 0.1, 0.75, 0.9]));
    let one = serde_json::to_value(AngleKey { time: 0.0, angle: 1.0, curve: bezier.clone() }).unwrap();
    assert_eq!(one["curve"], serde_json::json!([0.25, 0.1, 0.75, 0.9]));

    let two = serde_json::to_value(XYKey { time: 0.0, x: 1.0, y: 2.0, curve: bezier }).unwrap();
    let curve = two["curve"].as_array().expect("a bezier array");
    assert_eq!(curve.len(), 8, "translate/scale/shear carry two channels: {curve:?}");
    assert_eq!(&curve[..4], &curve[4..], "the linked channels share their points");

    // The official 4.2 export is the authority on those counts.
    let raw: serde_json::Value = serde_json::from_str(OFFICIAL).unwrap();
    for (anim, body) in raw["animations"].as_object().unwrap() {
        for (bone, tl) in body["bones"].as_object().unwrap() {
            for (kind, keys) in tl.as_object().unwrap() {
                let Some(keys) = keys.as_array() else { continue };
                for key in keys {
                    let Some(c) = key.get("curve").and_then(|c| c.as_array()) else { continue };
                    let want = if kind == "rotate" { 4 } else { 8 };
                    assert_eq!(
                        c.len(),
                        want,
                        "{anim}.{bone}.{kind} has {} control points, Spine expects {want}",
                        c.len()
                    );
                }
            }
        }
    }
}

#[test]
fn spine_official_export_imports_with_its_bones_and_animations() {
    let p = official();
    assert_eq!(p.skeleton.spine.as_deref(), Some("4.2.22"));
    assert_eq!(p.bones.len(), 67);
    for want in ["aim", "death", "hoverboard", "idle", "jump", "portal", "run", "shoot", "walk"] {
        assert!(p.animations.contains_key(want), "{want} missing");
    }
    let head = p.bones.iter().find(|b| b.name == "head").expect("head");
    assert!((head.x() - 27.66).abs() < 1e-6 && (head.y() + 0.26).abs() < 1e-6);
    // And it survives our own export: same rig, same animation count.
    let json = p.to_skeleton_json(false, SPINE_VERSION).unwrap();
    let mut back = Project::from_json_str(&json).unwrap();
    back.normalize("spineboy");
    assert_eq!(back.bones.len(), 67);
    assert_eq!(back.animations.len(), p.animations.len());
}
