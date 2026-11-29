// Dump bone world matrices at several animation times, so the sampler and the
// transform math can be compared against the reference port frame by frame.
use rig2d_core::model::Project;
use rig2d_core::runtime::Skeleton;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("usage: dump_pose FILE.json ANIMATION t...");
    let anim = args.get(2).cloned().unwrap_or_else(|| "idle".into());
    let times: Vec<f64> = args.iter().skip(3).filter_map(|t| t.parse().ok()).collect();
    let times = if times.is_empty() { vec![0.0] } else { times };

    let text = std::fs::read_to_string(path).expect("read");
    let mut project = Project::from_json_str(&text).expect("parse");
    project.normalize("dump");
    let mut sk = Skeleton::new(&project);

    for time in times {
        sk.apply_animation(&anim, time);
        println!("# t={time}");
        for bone in &sk.bones {
            let data = &project.bones[bone.index];
            println!(
                "{:<24} {:>10.3} {:>10.3} {:>9.5} {:>9.5} {:>9.5} {:>9.5}",
                data.name,
                bone.mat.world_x,
                bone.mat.world_y,
                bone.mat.a,
                bone.mat.b,
                bone.mat.c,
                bone.mat.d
            );
        }
    }
}
