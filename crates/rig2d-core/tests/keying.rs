//! Keying a pose must not move the rig.
//!
//! The classic failure: the editor samples the live pose and writes it into the
//! animation as-is. The file, though, stores what a key *adds* to the bind pose
//! (and scale as a *factor*), so the keyed animation plays back a rig whose bind
//! pose has been applied twice. These tests key a pose and check that evaluating
//! the animation at that time reproduces the pose exactly.

use rig2d_core::model::Project;
use rig2d_core::keys::BoneChannel;
use rig2d_core::ops::{self, PoseSample};
use rig2d_core::runtime::Skeleton;

const REAL: &str = include_str!("data/1_Khunglong_rt.json");

fn real() -> Project {
    let mut p = Project::from_json_str(REAL).expect("parse");
    p.normalize("khunglong");
    p
}

fn bone_pose(sk: &Skeleton, name: &str) -> (f64, f64, f64, f64, f64) {
    let i = sk.bone_index(name).expect(name);
    let b = &sk.bones[i];
    (b.pose.rotation, b.pose.x, b.pose.y, b.pose.scale_x, b.pose.scale_y)
}

#[test]
fn keying_a_pose_and_replaying_it_reproduces_the_pose() {
    let mut p = real();
    // A bind pose that is nowhere near identity, which is where the bug shows.
    let mut sk = Skeleton::new(&p);
    sk.apply_animation("idle", 0.0);
    let hip = sk.bone_index("hip").unwrap();
    let body = sk.bone_index("body").unwrap();
    sk.bones[hip].pose.rotation += 12.0;
    sk.bones[body].pose.x += 7.5;
    sk.update_world_transform();

    let names: Vec<String> = p.bones.iter().map(|b| b.name.clone()).collect();
    let before: Vec<_> = names.iter().map(|n| bone_pose(&sk, n)).collect();
    let sample = ops::sample_pose(&sk, &names, &[], &[]);

    p.animations.insert("keyed".into(), Default::default());
    let written = ops::key_pose(&mut p, "keyed", &sample, 0.0, None);
    assert!(written > 0, "the pose was keyed");

    let mut check = Skeleton::new(&p);
    check.apply_animation("keyed", 0.0);
    for (name, want) in names.iter().zip(before) {
        let got = bone_pose(&check, name);
        assert!(
            (got.0 - want.0).abs() < 1e-3,
            "{name} rotation {} != {} (a key is an offset, not an absolute pose)",
            got.0,
            want.0
        );
        assert!((got.1 - want.1).abs() < 1e-3, "{name} x {} != {}", got.1, want.1);
        assert!((got.2 - want.2).abs() < 1e-3, "{name} y {} != {}", got.2, want.2);
        assert!(
            (got.3 - want.3).abs() < 1e-3,
            "{name} scaleX {} != {} (a scale key is a factor)",
            got.3,
            want.3
        );
    }
}

#[test]
fn a_key_stores_the_delta_and_not_the_absolute_value() {
    let mut p = real();
    let setup = p.bones.iter().find(|b| b.name == "hip").unwrap().rotation();
    assert!(setup > 100.0, "the bind angle is large: {setup}");
    p.animations.insert("one".into(), Default::default());

    let sample = PoseSample {
        bones: vec![("hip".into(), setup + 15.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0)],
        ..Default::default()
    };
    ops::key_pose(&mut p, "one", &sample, 0.25, None);
    let key = &p.animations["one"].bones["hip"].rotate.as_ref().unwrap()[0];
    assert!(
        (key.angle - 15.0).abs() < 1e-3,
        "the key holds the offset from the bind pose, got {}",
        key.angle
    );
}

#[test]
fn a_scale_key_is_a_factor_of_the_bind_scale() {
    let mut p = Project::new("scale");
    p.bones.clear(); // `Project::new` already seeds a `root` bone with a unit scale.
    p.bones.push(rig2d_core::model::BoneData {
        name: "root".into(),
        scale_x: Some(-1.0),
        scale_y: Some(2.0),
        ..Default::default()
    });
    p.animations.insert("a".into(), Default::default());
    // The pose has the bone at twice its bind scale, mirrored.
    let sample = PoseSample {
        bones: vec![("root".into(), 0.0, 0.0, 0.0, -2.0, 4.0, 0.0, 0.0)],
        ..Default::default()
    };
    ops::key_pose(&mut p, "a", &sample, 0.0, None);
    let key = &p.animations["a"].bones["root"].scale.as_ref().unwrap()[0];
    // The bind scale is (-1, 2) and the pose is (-2, 4), so the factor is 2 on both
    // axes; the mirror lives in the bind pose, not in the key.
    assert!((key.x - 2.0).abs() < 1e-3, "scaleX factor is 2, got {}", key.x);
    assert!((key.y - 2.0).abs() < 1e-3, "scaleY factor is 2, got {}", key.y);

    let mut sk = Skeleton::new(&p);
    sk.apply_animation("a", 0.0);
    let i = sk.bone_index("root").unwrap();
    assert!((sk.bones[i].pose.scale_x + 2.0).abs() < 1e-6, "mirrored and doubled");
    assert!((sk.bones[i].pose.scale_y - 4.0).abs() < 1e-6, "doubled from 2 to 4");
}

#[test]
fn every_bone_channel_round_trips_through_a_key() {
    let mut p = Project::new("ch");
    p.bones.clear();
    p.bones.push(rig2d_core::model::BoneData {
        name: "b".into(),
        rotation: Some(30.0),
        x: Some(10.0),
        y: Some(-4.0),
        shear_x: Some(3.0),
        shear_y: Some(-2.0),
        ..Default::default()
    });
    p.animations.insert("a".into(), Default::default());
    let sample = PoseSample {
        bones: vec![("b".into(), 55.0, 12.5, -1.0, 1.5, 0.5, 8.0, 4.0)],
        ..Default::default()
    };
    ops::key_pose(&mut p, "a", &sample, 0.0, None);
    let mut sk = Skeleton::new(&p);
    sk.apply_animation("a", 0.0);
    let (rot, x, y, sx, sy) = bone_pose(&sk, "b");
    assert!((rot - 55.0).abs() < 1e-6, "rotation {rot}");
    assert!((x - 12.5).abs() < 1e-6 && (y + 1.0).abs() < 1e-6, "translate {x},{y}");
    assert!((sx - 1.5).abs() < 1e-6 && (sy - 0.5).abs() < 1e-6, "scale {sx},{sy}");
    let i = sk.bone_index("b").unwrap();
    assert!((sk.bones[i].pose.shear_x - 8.0).abs() < 1e-6, "shear x");
    assert!((sk.bones[i].pose.shear_y - 4.0).abs() < 1e-6, "shear y");
    let _ = BoneChannel::Rotate;
}
