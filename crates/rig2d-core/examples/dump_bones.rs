// Dump every bone's world matrix at the setup pose, for comparison with the
// reference port in `tools/reference_bones.py`.
use rig2d_core::model::Project;
use rig2d_core::runtime::Skeleton;

fn main() {
    let path = std::env::args().nth(1).expect("usage: dump_bones FILE.json");
    let text = std::fs::read_to_string(&path).expect("read");
    let mut project = Project::from_json_str(&text).expect("parse");
    project.normalize("dump");
    let sk = Skeleton::new(&project);
    println!(
        "{:<24} {:>10} {:>10} {:>9} {:>9} {:>9} {:>9}  inherit",
        "bone", "worldX", "worldY", "a", "b", "c", "d"
    );
    for bone in &sk.bones {
        let data = &project.bones[bone.index];
        println!(
            "{:<24} {:>10.3} {:>10.3} {:>9.5} {:>9.5} {:>9.5} {:>9.5}  {}",
            data.name,
            bone.mat.world_x,
            bone.mat.world_y,
            bone.mat.a,
            bone.mat.b,
            bone.mat.c,
            bone.mat.d,
            data.transform.clone().unwrap_or_else(|| "normal".into())
        );
    }
}
