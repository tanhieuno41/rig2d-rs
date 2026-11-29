// Dump bone world matrices over a dense time range, so a discontinuity between
// adjacent frames can be found without needing an external reference pose.
use rig2d_core::model::Project;
use rig2d_core::runtime::Skeleton;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("usage: dump_pose FILE.json ANIMATION [t...] | [range:START:END:FPS]");
    let anim = args.get(2).cloned().unwrap_or_else(|| "idle".into());
    let mut times: Vec<f64> = Vec::new();
    if let Some(spec) = args.get(3).filter(|s| s.starts_with("range:")) {
        let parts: Vec<f64> = spec[6..].split(':').filter_map(|p| p.parse().ok()).collect();
        let (start, end, fps) = (parts[0], parts[1], parts[2]);
        let frames = ((end - start) * fps).round() as usize;
        for i in 0..=frames {
            times.push(start + i as f64 / fps);
        }
    } else {
        times = args.iter().skip(3).filter_map(|t| t.parse().ok()).collect();
        if times.is_empty() {
            times.push(0.0);
        }
    }

    let text = std::fs::read_to_string(path).expect("read");
    let mut project = Project::from_json_str(&text).expect("parse");
    project.normalize("dump");
    let mut sk = Skeleton::new(&project);

    for time in times {
        sk.apply_animation(&anim, time);
        println!("# t={time:.5}");
        for bone in &sk.bones {
            let data = &project.bones[bone.index];
            println!(
                "{}\t{:.5}\t{:.5}\t{:.5}\t{:.5}\t{:.5}\t{:.5}",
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
