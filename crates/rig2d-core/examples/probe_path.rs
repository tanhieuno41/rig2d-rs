// Print the flattened path a slot produces, to compare with the JS reference.
use rig2d_core::model::Project;
use rig2d_core::runtime::Skeleton;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("usage: probe_path FILE.json SLOT");
    let want = args.get(2).cloned().unwrap_or_default();
    let text = std::fs::read_to_string(path).expect("read");
    let mut project = Project::from_json_str(&text).expect("parse");
    project.normalize("probe");
    let sk = Skeleton::new(&project);
    let slot = sk.slot_index(&want).expect("slot");
    match sk.path_points(slot) {
        Some((pts, lengths, total)) => {
            println!("points {}", pts.len() / 2);
            println!("total {total:.4}");
            println!("segments {}", lengths.len());
            for (i, p) in pts.chunks(2).enumerate().take(14) {
                println!("  {i:>2}: ({:.4}, {:.4})", p[0], p[1]);
            }
            println!("first lengths: {:?}", &lengths[..lengths.len().min(6)]);
        }
        None => println!("no path for slot {want}"),
    }
}
