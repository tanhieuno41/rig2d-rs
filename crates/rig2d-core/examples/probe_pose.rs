// Print a bone's local pose, to see where a bad world transform comes from.
use rig2d_core::model::Project;
use rig2d_core::runtime::Skeleton;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = &args[1];
    let anim = &args[2];
    let want = &args[3];
    let times: Vec<f64> = args.iter().skip(4).filter_map(|t| t.parse().ok()).collect();

    let text = std::fs::read_to_string(path).expect("read");
    let mut project = Project::from_json_str(&text).expect("parse");
    project.normalize("dump");
    let mut sk = Skeleton::new(&project);
    let bone = sk.bone_index(want).expect("bone");

    for time in times {
        sk.apply_animation(anim, time);
        let p = sk.bones[bone].pose;
        let m = sk.bones[bone].mat;
        println!(
            "t={time:<8} pose x={:>12.3} y={:>12.3} rot={:>10.3} sx={:>9.3} sy={:>9.3} | world {:>12.3},{:>12.3}",
            p.x, p.y, p.rotation, p.scale_x, p.scale_y, m.world_x, m.world_y
        );
    }
}
