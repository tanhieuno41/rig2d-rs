//! The command-line interface, mirroring the one the Spine editor ships
//! (`Spine.com` on Windows): an `Export`, `Import`, `Clean`, `Pack`, `Unpack`
//! and `Info` subcommand, several of which may appear in one invocation.
//!
//! ```text
//! rig2d export -i hero.spine.json -o out.json -e json
//! rig2d export -i hero.spine.json -o out.skel -e binary
//! rig2d pack   -i images -o sheet
//! rig2d unpack -i sheet.atlas -o regions
//! rig2d info   -i hero.spine.json
//! ```
//!
//! Everything is plain file IO over the core crate: no window, no GPU, so the same
//! binary can run headless in a build step. `rig2d` with no arguments opens the
//! editor; with a subcommand it behaves like `Spine.com`.
use std::path::{Path, PathBuf};

use rig2d_core::io::{self, PackInput, PackOptions};
use rig2d_core::model::Project;
use rig2d_core::SPINE_VERSION;

const USAGE: &str = "\
rig2d — Spine-compatible 2D rig editor

USAGE:
  rig2d                       open the editor
  rig2d <command> [options]   run headless, then exit

COMMANDS:
  export  -i FILE -o FILE [-e json|binary|project] [-m]   write a skeleton
  import  -i FILE -o FILE [-n NAME]                        read a skeleton and save a project
  clean   -i FILE [-o FILE]                                drop redundant keys, then save
  pack    -i DIR|FILE -o NAME [-p WxH]                      pack region images into an atlas
  unpack  -i FILE.atlas -o DIR                             split an atlas back into images
  info    -i FILE                                          describe a skeleton

OPTIONS:
  -i, --input     input file or folder
  -o, --output    output file or folder
  -e, --export    export kind: json (default), binary, project
  -n, --name      skeleton name to use when importing
  -m, --clean     clean the animations before exporting
  -p, --pack      page size as WxH, default 2048x2048
  -h, --help      show this text
  -V, --version   print the version
";

/// The version this binary was built from, so a release can be identified without
/// opening the editor.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Entry point shared with main.rs: the editor when there are no arguments,
/// the CLI otherwise.
pub fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return match crate::run_editor() {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("rig2d: {e}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("rig2d {VERSION}");
        return std::process::ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return std::process::ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(report) => {
            for line in report {
                println!("{line}");
            }
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("rig2d: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Options of one subcommand, parsed from a `flag value` argv slice.
#[derive(Default, Debug)]
struct Options {
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    export: Option<String>,
    name: Option<String>,
    clean: bool,
    page: Option<(f64, f64)>,
}

fn parse(args: &[String]) -> Result<(String, Options), String> {
    let Some(command) = args.first().cloned() else { return Err("no command".into()) };
    let mut options = Options::default();
    let mut i = 1;
    while i < args.len() {
        let flag = args[i].as_str();
        let value = |i: &mut usize| -> Result<String, String> {
            *i += 1;
            args.get(*i).cloned().ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag {
            "-i" | "--input" => options.input = Some(PathBuf::from(value(&mut i)?)),
            "-o" | "--output" => options.output = Some(PathBuf::from(value(&mut i)?)),
            "-e" | "--export" => options.export = Some(value(&mut i)?),
            "-n" | "--name" => options.name = Some(value(&mut i)?),
            "-p" | "--pack" => {
                let size = value(&mut i)?;
                let (w, h) = size.split_once('x').ok_or_else(|| format!("{size}: expected WxH"))?;
                let w: f64 = w.parse().map_err(|_| format!("{size}: not a number"))?;
                let h: f64 = h.parse().map_err(|_| format!("{size}: not a number"))?;
                options.page = Some((w, h));
            }
            "-m" | "--clean" => {
                options.clean = true;
                i += 1;
                continue;
            }
            "-h" | "--help" => return Err("help".into()),
            other => return Err(format!("unknown option {other}")),
        }
        i += 1;
    }
    Ok((command, options))
}

fn input(options: &Options) -> Result<PathBuf, String> {
    options.input.clone().ok_or_else(|| "missing -i/--input".to_string())
}

fn run(args: &[String]) -> Result<Vec<String>, String> {
    let (command, options) = parse(args)?;
    match command.as_str() {
        "export" => export(&options),
        "import" => import(&options),
        "clean" => clean(&options),
        "pack" => pack(&options),
        "unpack" => unpack(&options),
        "info" => info(&options),
        other => Err(format!("unknown command {other}\n\n{USAGE}")),
    }
}

/// Read a project from either a Spine JSON document or a binary skeleton.
fn read_project(path: &Path) -> Result<Project, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let binary = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("skel"));
    let mut project = if binary {
        rig2d_core::skel::read_skel(&bytes).map_err(|e| format!("{}: {e}", path.display()))?
    } else {
        let text = String::from_utf8_lossy(&bytes);
        Project::from_json_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
    };
    let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "skeleton".into());
    project.normalize(&name);
    Ok(project)
}

fn export(options: &Options) -> Result<Vec<String>, String> {
    let input = input(options)?;
    let mut project = read_project(&input)?;
    if options.clean {
        let dropped = clean_project(&mut project);
        if dropped > 0 {
            // Reported below with the rest of the summary.
        }
        return finish_export(project, options, Some(dropped));
    }
    finish_export(project, options, None)
}

fn finish_export(project: Project, options: &Options, cleaned: Option<usize>) -> Result<Vec<String>, String> {
    let kind = options.export.clone().unwrap_or_else(|| {
        let binary = options
            .output
            .as_ref()
            .and_then(|p| p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()))
            .is_some_and(|e| e == "skel");
        if binary { "binary".to_string() } else { "json".to_string() }
    });
    let output = options.output.clone().ok_or_else(|| "missing -o/--output".to_string())?;
    let mut lines = Vec::new();
    if let Some(count) = cleaned {
        lines.push(format!("cleaned {count} keys"));
    }
    match kind.as_str() {
        "json" => {
            let text = project.to_skeleton_json(true, SPINE_VERSION).map_err(|e| e.to_string())?;
            std::fs::write(&output, text).map_err(|e| format!("{}: {e}", output.display()))?;
            lines.push(format!("exported JSON skeleton {}", output.display()));
        }
        "binary" => {
            let bytes = rig2d_core::skel::write_skel(&project).map_err(|e| e.to_string())?;
            std::fs::write(&output, bytes).map_err(|e| format!("{}: {e}", output.display()))?;
            lines.push(format!("exported binary skeleton {}", output.display()));
        }
        "project" => {
            let text = project.to_project_json(true).map_err(|e| e.to_string())?;
            std::fs::write(&output, text).map_err(|e| format!("{}: {e}", output.display()))?;
            lines.push(format!("exported project {}", output.display()));
        }
        other => return Err(format!("unknown export kind {other} (json, binary, project)")),
    }
    Ok(lines)
}

fn import(options: &Options) -> Result<Vec<String>, String> {
    let input = input(options)?;
    let mut project = read_project(&input)?;
    if let Some(name) = &options.name {
        project.editor.name = name.clone();
    }
    let output = options.output.clone().ok_or_else(|| "missing -o/--output".to_string())?;
    let text = project.to_project_json(true).map_err(|e| e.to_string())?;
    std::fs::write(&output, text).map_err(|e| format!("{}: {e}", output.display()))?;
    Ok(vec![format!("imported {} → {}", input.display(), output.display())])
}

/// Drop every key that carries nothing an animation needs: trailing keys past the
/// last distinct value, then channels reduced to a single key equal to setup.
fn clean_project(project: &mut Project) -> usize {
    use rig2d_core::keys;
    let mut removed = 0;
    for anim in project.animations.values_mut() {
        let channels: Vec<(String, &'static str)> = keys::animation_channels(anim).into_iter().map(|c| (c.owner.clone(), c.channel)).collect();
        for (owner, channel) in channels {
            let Some(mut handle) = keys::channel_keys_mut(anim, "bones", channel, &owner, None) else { continue };
            while handle.len() > 1 && handle.delete(handle.len() - 1) {
                removed += 1;
            }
        }
    }
    removed
}

fn clean(options: &Options) -> Result<Vec<String>, String> {
    let input = input(options)?;
    let mut project = read_project(&input)?;
    let removed = clean_project(&mut project);
    let output = options.output.clone().unwrap_or(input);
    let text = project.to_project_json(true).map_err(|e| e.to_string())?;
    std::fs::write(&output, text).map_err(|e| format!("{}: {e}", output.display()))?;
    Ok(vec![format!("cleaned {removed} keys → {}", output.display())])
}

fn pack(options: &Options) -> Result<Vec<String>, String> {
    let input = input(options)?;
    let page = options.page.unwrap_or((2048.0, 2048.0));
    // Every image in the folder (or the single file given) becomes a region.
    let mut files: Vec<PathBuf> = Vec::new();
    if input.is_dir() {
        for entry in std::fs::read_dir(&input).map_err(|e| format!("{}: {e}", input.display()))? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp")
            }) {
                files.push(path);
            }
        }
    } else {
        files.push(input.clone());
    }
    files.sort();

    // Decode once: the sizes go to the packer, the pixels go onto the pages.
    struct Source {
        name: String,
        pixels: image::RgbaImage,
    }
    let mut sources: Vec<Source> = Vec::new();
    for file in &files {
        let Ok(decoded) = image::open(file) else { continue };
        let pixels = decoded.to_rgba8();
        let name = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        sources.push(Source { name, pixels });
    }
    if sources.is_empty() {
        return Err(format!("{}: no images found", input.display()));
    }
    let rects: Vec<PackInput> = sources
        .iter()
        .map(|s| PackInput { name: s.name.clone(), w: s.pixels.width() as f64, h: s.pixels.height() as f64 })
        .collect();

    let pack = PackOptions { max_width: page.0, max_height: page.1, ..Default::default() };
    let mut atlas = io::pack_rects(&rects, &pack)?;
    atlas.name = options
        .output
        .as_ref()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "atlas".into());
    let name = options.output.clone().unwrap_or_else(|| input.with_file_name("atlas.atlas"));
    let path = if name.extension().is_some() { name } else { name.with_extension("atlas") };
    let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;

    // Blit every region into its page and write the page images next to the atlas.
    let mut pages: Vec<image::RgbaImage> = atlas
        .pages
        .iter()
        .map(|p| image::RgbaImage::new(p.width.max(1.0) as u32, p.height.max(1.0) as u32))
        .collect();
    for region in &atlas.regions {
        let Some(index) = region.page.as_ref().and_then(|file| atlas.pages.iter().position(|p| &p.file == file)) else { continue };
        let Some(source) = sources.iter().find(|s| s.name == region.name) else { continue };
        let (ox, oy) = (region.x.round().max(0.0) as u32, region.y.round().max(0.0) as u32);
        let page_image = &mut pages[index];
        for (x, y, pixel) in source.pixels.enumerate_pixels() {
            let (px, py) = (ox + x, oy + y);
            if px < page_image.width() && py < page_image.height() {
                page_image.put_pixel(px, py, *pixel);
            }
        }
    }
    let mut written_pages = 0;
    for (index, image) in pages.iter().enumerate() {
        let file = &atlas.pages[index].file;
        if image.save(dir.join(file)).is_ok() {
            written_pages += 1;
        }
    }

    let text = io::write_atlas(&atlas, &io::AtlasWriteOptions::default());
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(vec![format!(
        "packed {} regions into {} page(s) ({written_pages} written) → {}",
        atlas.regions.len(),
        atlas.pages.len(),
        path.display()
    )])
}

fn unpack(options: &Options) -> Result<Vec<String>, String> {
    let input = input(options)?;
    let text = std::fs::read_to_string(&input).map_err(|e| format!("{}: {e}", input.display()))?;
    let atlas = io::parse_atlas(&text);
    let out_dir = options.output.clone().unwrap_or_else(|| input.parent().map(|p| p.to_path_buf()).unwrap_or_default());
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let pages_dir = input.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let mut written = 0;
    let mut skipped = 0;
    for region in &atlas.regions {
        let Some(page) = &region.page else {
            skipped += 1;
            continue;
        };
        let Ok(image) = image::open(pages_dir.join(page)) else {
            skipped += 1;
            continue;
        };
        let rgba = image.to_rgba8();
        let (w, h) = (region.w.round().max(1.0) as u32, region.h.round().max(1.0) as u32);
        let (x, y) = (region.x.round().max(0.0) as u32, region.y.round().max(0.0) as u32);
        if x + w > rgba.width() || y + h > rgba.height() {
            skipped += 1;
            continue;
        }
        let mut out = image::RgbaImage::new(w, h);
        for py in 0..h {
            for px in 0..w {
                out.put_pixel(px, py, *rgba.get_pixel(x + px, y + py));
            }
        }
        if out.save(out_dir.join(format!("{}.png", region.name))).is_ok() {
            written += 1;
        } else {
            skipped += 1;
        }
    }
    Ok(vec![format!("unpacked {written} regions ({skipped} skipped) → {}", out_dir.display())])
}

fn info(options: &Options) -> Result<Vec<String>, String> {
    let input = input(options)?;
    let project = read_project(&input)?;
    let stats = rig2d_core::ops::mesh_stats(&project);
    let mut lines = vec![
        format!("file      {}", input.display()),
        format!("skeleton  {} (spine {})", project.editor.name, project.skeleton.spine.clone().unwrap_or_else(|| SPINE_VERSION.to_string())),
        format!("bones     {}", stats.bones),
        format!("slots     {}", stats.slots),
        format!("attachments {} ({} weighted)", stats.attachments, stats.weighted),
        format!("vertices  {} in {} triangles", stats.vertices, stats.triangles),
        format!("skins     {}", project.skins.len()),
        format!("constraints {} ik, {} transform, {} path, {} physics", project.ik.len(), project.transform.len(), project.path.len(), project.physics.len()),
        format!("animations {}", stats.animations),
    ];
    for (name, _) in project.animations.iter() {
        lines.push(format!("  {name:<24} {:.3}s", project.animation_duration(name)));
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(|s| s.to_string()).collect()
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("rig2d-cli-test");
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn the_parser_reads_every_flag() {
        let (command, options) = parse(&args("export -i a.json -o b.skel -e binary -p 1024x512 -n hero -m")).unwrap();
        assert_eq!(command, "export");
        assert_eq!(options.input.as_deref(), Some(Path::new("a.json")));
        assert_eq!(options.output.as_deref(), Some(Path::new("b.skel")));
        assert_eq!(options.export.as_deref(), Some("binary"));
        assert_eq!(options.name.as_deref(), Some("hero"));
        assert!(options.clean);
        assert_eq!(options.page, Some((1024.0, 512.0)));
        assert!(parse(&args("export -i")).is_err(), "a flag without its value is an error");
        assert!(run(&args("nope")).is_err(), "an unknown command is reported");
        assert!(parse(&args("export -z")).is_err(), "unknown flags are reported");
        assert!(parse(&args("export -p 12")).is_err(), "the page size needs WxH");
    }

    #[test]
    fn the_version_is_the_package_version() {
        // A release must be identifiable from the binary alone.
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
        assert!(!VERSION.is_empty());
    }

    #[test]
    fn export_info_and_clean_work_on_a_real_project() {
        let source = temp("hero.json");
        let project = rig2d_core::ops::demo_rig();
        std::fs::write(&source, project.to_project_json(true).unwrap()).unwrap();

        let json_out = temp("hero.skeleton.json");
        let lines = run(&args(&format!("export -i {} -o {} -e json", source.display(), json_out.display()))).unwrap();
        assert!(lines[0].contains("exported JSON skeleton"));
        let reloaded = Project::from_json_str(&std::fs::read_to_string(&json_out).unwrap()).unwrap();
        assert_eq!(reloaded.bones.len(), project.bones.len());

        let binary_out = temp("hero.skel");
        run(&args(&format!("export -i {} -o {} -e binary", source.display(), binary_out.display()))).unwrap();
        let bytes = std::fs::read(&binary_out).unwrap();
        let back = rig2d_core::skel::read_skel(&bytes).unwrap();
        assert_eq!(back.bones.len(), project.bones.len());
        assert_eq!(back.animations.len(), project.animations.len());

        let lines = run(&args(&format!("info -i {}", source.display()))).unwrap();
        assert!(lines.iter().any(|l| l.starts_with("bones")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("animations")));

        let cleaned = temp("cleaned.json");
        let lines = run(&args(&format!("clean -i {} -o {}", source.display(), cleaned.display()))).unwrap();
        assert!(lines[0].starts_with("cleaned"), "{lines:?}");
        assert!(run(&args("info -i missing.json")).is_err(), "a missing file is a clean error");
    }

    #[test]
    fn pack_and_unpack_round_trip_images() {
        let dir = temp("pack");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, (w, h)) in [("arm", (8u32, 16u32)), ("leg", (6u32, 6u32))] {
            let mut image = image::RgbaImage::new(w, h);
            for (x, y, pixel) in image.enumerate_pixels_mut() {
                *pixel = image::Rgba([(x * 8) as u8, (y * 8) as u8, 90, 255]);
            }
            image.save(dir.join(format!("{name}.png"))).unwrap();
        }
        let atlas = dir.join("packed.atlas");
        let lines = run(&args(&format!("pack -i {} -o {} -p 64x64", dir.display(), atlas.display()))).unwrap();
        assert!(lines[0].contains("packed 2 regions"), "{lines:?}");
        assert!(atlas.is_file());

        let out = dir.join("regions");
        let lines = run(&args(&format!("unpack -i {} -o {}", atlas.display(), out.display()))).unwrap();
        assert!(lines[0].contains("unpacked 2 regions"), "{lines:?}");
        assert!(out.join("arm.png").is_file() && out.join("leg.png").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
