//! Atlas import/export and texture packing.
//!
//! The `.atlas` text format is parsed with a line scanner (no regex crate) and
//! written back in the same layout Spine's packer emits, so files round-trip.
use crate::model::{AtlasFile, AtlasPage, AtlasRegion};

#[derive(Clone, Debug)]
pub struct AtlasWriteOptions {
    pub filter_min: String,
    pub filter_mag: String,
    pub wrap_x: String,
    pub wrap_y: String,
    pub premultiply_alpha: bool,
}

impl Default for AtlasWriteOptions {
    fn default() -> Self {
        Self {
            filter_min: "Linear".into(),
            filter_mag: "Linear".into(),
            wrap_x: "none".into(),
            wrap_y: "none".into(),
            premultiply_alpha: false,
        }
    }
}

fn is_page_file(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".ktx"].iter().any(|e| lower.ends_with(e))
}

/// Parse `.atlas` text into pages and regions. Region names keep their `index`
/// separately, exactly as the format stores them.
pub fn parse_atlas(text: &str) -> AtlasFile {
    let mut atlas = AtlasFile::default();
    let mut current_page: Option<usize> = None;
    let mut current_region: Option<AtlasRegion> = None;

    let flush = |atlas: &mut AtlasFile, region: &mut Option<AtlasRegion>| {
        if let Some(mut r) = region.take() {
            if r.orig_w == 0.0 {
                r.orig_w = r.w;
            }
            if r.orig_h == 0.0 {
                r.orig_h = r.h;
            }
            atlas.regions.push(r);
        }
    };

    for raw in text.split('\n') {
        let line = raw.trim_end_matches('\r').trim();
        if line.is_empty() {
            continue;
        }
        let Some(colon) = line.find(':') else {
            // A bare line: either a page image or a region name.
            flush(&mut atlas, &mut current_region);
            if is_page_file(line) {
                atlas.pages.push(AtlasPage { file: line.to_string(), ..Default::default() });
                current_page = Some(atlas.pages.len() - 1);
            } else {
                let page = current_page.map(|i| atlas.pages[i].file.clone());
                current_region = Some(AtlasRegion { name: line.to_string(), page, index: -1, ..Default::default() });
            }
            continue;
        };
        let key = line[..colon].trim();
        let value = line[colon + 1..].trim();
        let nums: Vec<&str> = value.split(',').map(|v| v.trim()).collect();
        let n = |i: usize| nums.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);

        if let Some(r) = current_region.as_mut() {
            match key {
                "size" => {
                    r.w = n(0);
                    r.h = n(1);
                }
                "xy" => {
                    r.x = n(0);
                    r.y = n(1);
                }
                // 4.2 exports write one packed ounds: x, y, w, h line where older
                // ones wrote xy and size.
                "bounds" => {
                    r.x = n(0);
                    r.y = n(1);
                    r.w = n(2);
                    r.h = n(3);
                }
                "orig" => {
                    r.orig_w = n(0);
                    r.orig_h = n(1);
                }
                "offset" => {
                    r.offset_x = n(0);
                    r.offset_y = n(1);
                }
                "rotate" => r.rotate = nums.first().is_some_and(|v| *v == "true" || *v == "90"),
                "index" => r.index = n(0) as i32,
                "splits" => r.splits = nums.iter().filter_map(|v| v.parse().ok()).collect(),
                "pads" => r.pads = nums.iter().filter_map(|v| v.parse().ok()).collect(),
                _ => {}
            }
            continue;
        }
        if let Some(p) = current_page.map(|i| &mut atlas.pages[i]) {
            match key {
                "size" => {
                    p.width = n(0);
                    p.height = n(1);
                }
                "format" => p.format = nums.first().map(|v| v.to_string()),
                "filter" => p.filter = nums.iter().map(|v| v.to_string()).collect(),
                "repeat" => p.repeat = nums.first().map(|v| v.to_string()),
                "pma" => p.pma = Some(nums.first().is_some_and(|v| *v == "true")),
                _ => {}
            }
        }
    }
    flush(&mut atlas, &mut current_region);
    atlas
}

/// Write the `.atlas` text, grouping regions under the page they belong to.
pub fn write_atlas(atlas: &AtlasFile, opts: &AtlasWriteOptions) -> String {
    let mut lines: Vec<String> = Vec::new();
    for page in &atlas.pages {
        lines.push(String::new());
        lines.push(page.file.clone());
        lines.push(format!("size: {},{}", page.width, page.height));
        if let Some(format) = &page.format {
            lines.push(format!("format: {format}"));
        }
        lines.push(format!("filter: {},{}", opts.filter_min, opts.filter_mag));
        lines.push(format!("repeat: {},{}", opts.wrap_x, opts.wrap_y));
        if opts.premultiply_alpha {
            lines.push("pma: true".into());
        }
        for r in atlas.regions.iter().filter(|r| r.page.as_deref() == Some(page.file.as_str())) {
            lines.push(r.name.clone());
            if r.rotate {
                lines.push("  rotate: true".into());
            }
            lines.push(format!("  xy: {}, {}", r.x, r.y));
            lines.push(format!("  size: {}, {}", r.w, r.h));
            if r.orig_w != r.w || r.orig_h != r.h {
                lines.push(format!("  orig: {}, {}", r.orig_w, r.orig_h));
            }
            if r.offset_x != 0.0 || r.offset_y != 0.0 {
                lines.push(format!("  offset: {}, {}", r.offset_x, r.offset_y));
            }
            if r.index != -1 {
                lines.push(format!("  index: {}", r.index));
            }
        }
    }
    let mut out = lines.join("\n");
    while out.starts_with('\n') {
        out.remove(0);
    }
    out.push('\n');
    out
}

#[derive(Clone, Debug)]
pub struct PackOptions {
    pub max_width: f64,
    pub max_height: f64,
    pub padding: f64,
    pub edge_padding: bool,
    pub rotation: bool,
    pub pot: bool,
    pub square: bool,
    pub multiple_of_four: bool,
    pub min_width: f64,
    pub min_height: f64,
    /// First page is `<page_name>.png`, later pages `<stem>2.png`, `<stem>3.png`…
    pub page_name: String,
}

impl Default for PackOptions {
    fn default() -> Self {
        Self {
            max_width: 2048.0,
            max_height: 2048.0,
            padding: 2.0,
            edge_padding: true,
            rotation: true,
            pot: false,
            square: false,
            multiple_of_four: false,
            min_width: 16.0,
            min_height: 16.0,
            page_name: "atlas".into(),
        }
    }
}

/// A rectangle to pack: a region name and the size it wants to occupy.
#[derive(Clone, Debug, PartialEq)]
pub struct PackInput {
    pub name: String,
    pub w: f64,
    pub h: f64,
}

/// Shelf packer with optional 90° rotation and power-of-two output sizes.
///
/// Skipped: MaxRects placement — shelves are a few percent less dense on awkward
/// inputs but are 40 lines instead of 400 and never produce unsortable output.
/// Add a MaxRects pass here if a project ever needs the last few percent.
pub fn pack_rects(rects: &[PackInput], opts: &PackOptions) -> Result<AtlasFile, String> {
    let pad = |v: f64| if opts.edge_padding { v } else { 0.0 };
    let mut items: Vec<&PackInput> = rects.iter().collect();
    items.sort_by(|a, b| b.h.total_cmp(&a.h).then(b.w.total_cmp(&a.w)));

    struct Open {
        x: f64,
        y: f64,
        used_w: f64,
        shelf: f64,
        regions: Vec<AtlasRegion>,
    }
    let mut pages: Vec<Open> = Vec::new();

    for item in items {
        let variants: Vec<(f64, f64, bool)> = if opts.rotation && item.w != item.h {
            vec![(item.w, item.h, false), (item.h, item.w, true)]
        } else {
            vec![(item.w, item.h, false)]
        };
        let mut placed = false;
        for (w, h, rot) in variants {
            let pw = w + pad(opts.padding) * 2.0;
            let ph = h + pad(opts.padding) * 2.0;
            if pw > opts.max_width || ph > opts.max_height {
                continue;
            }
            if pages.is_empty() {
                pages.push(Open { x: 0.0, y: 0.0, used_w: 0.0, shelf: 0.0, regions: Vec::new() });
            }
            if pages.last().unwrap().x + pw > opts.max_width {
                let page = pages.last_mut().unwrap();
                page.y += page.shelf;
                page.x = 0.0;
                page.shelf = 0.0;
            }
            if pages.last().unwrap().y + ph > opts.max_height {
                pages.push(Open { x: 0.0, y: 0.0, used_w: 0.0, shelf: 0.0, regions: Vec::new() });
            }
            let page = pages.last_mut().unwrap();
            if page.x + pw > opts.max_width || page.y + ph > opts.max_height {
                continue;
            }
            let (px, py) = (page.x, page.y);
            page.regions.push(AtlasRegion {
                name: item.name.clone(),
                x: px + pad(opts.padding),
                y: py + pad(opts.padding),
                w,
                h,
                orig_w: item.w,
                orig_h: item.h,
                rotate: rot,
                index: -1,
                ..Default::default()
            });
            page.x += pw;
            page.used_w = page.used_w.max(page.x);
            page.shelf = page.shelf.max(ph);
            placed = true;
            break;
        }
        if !placed {
            return Err(format!("atlas too small for region {}", item.name));
        }
    }

    let stem = opts.page_name.strip_suffix(".png").unwrap_or(&opts.page_name).to_string();
    let mut atlas = AtlasFile::default();
    for (i, page) in pages.into_iter().enumerate() {
        let mut w = page.used_w.max(opts.min_width);
        let mut h = (page.y + page.shelf).max(opts.min_height);
        if opts.multiple_of_four {
            w = (w / 4.0).ceil() * 4.0;
            h = (h / 4.0).ceil() * 4.0;
        }
        if opts.pot {
            w = 2f64.powf((w.log2()).ceil());
            h = 2f64.powf((h.log2()).ceil());
        }
        if opts.square {
            let side = w.max(h);
            w = side;
            h = side;
        }
        let file = if i == 0 { format!("{stem}.png") } else { format!("{stem}{}.png", i + 1) };
        for r in page.regions {
            atlas.regions.push(AtlasRegion { page: Some(file.clone()), ..r });
        }
        atlas.pages.push(AtlasPage { file, width: w, height: h, ..Default::default() });
    }
    Ok(atlas)
}

/// Overlap check used by the packer self-check and by the GUI before writing.
pub fn regions_overlap(a: &AtlasRegion, b: &AtlasRegion) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// Where one atlas region sits inside its page, in image space: `v0` is the top
/// edge, `v1` the bottom, because image rows run downwards.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionUv {
    pub page: String,
    pub u0: f64,
    pub v0: f64,
    pub u1: f64,
    pub v1: f64,
    /// The region is stored rotated 90° clockwise in the page.
    pub rotate: bool,
}

impl RegionUv {
    /// Map a logical attachment UV (u right, v down from the image top) to page UV.
    ///
    /// `region.degrees == 90` in the reference assigns the four corners
    /// `(u2,v2) (u,v2) (u,v) (u2,v)` to bottom-left, top-left, top-right and
    /// bottom-right. Solving that for the logical axes gives `u` running down the
    /// page rect and `v` running back across it — the opposite of the guess that
    /// logical x runs down and y across.
    pub fn map(&self, u: f64, v: f64) -> (f32, f32) {
        if self.rotate {
            let x = self.u0 + (self.u1 - self.u0) * v;
            let y = self.v0 + (self.v1 - self.v0) * (1.0 - u);
            (x as f32, y as f32)
        } else {
            let x = self.u0 + (self.u1 - self.u0) * u;
            let y = self.v0 + (self.v1 - self.v0) * v;
            (x as f32, y as f32)
        }
    }
}

/// UV rect of a named region, using the page's own pixel size for normalisation.
/// `index` picks an animation frame variant (`name`, `name2`, …); pass -1 for the
/// plain region.
pub fn region_uv(atlas: &AtlasFile, name: &str, index: i32, page_w: f64, page_h: f64) -> Option<RegionUv> {
    if page_w <= 0.0 || page_h <= 0.0 {
        return None;
    }
    let wanted = if index < 0 { name.to_string() } else { format!("{name}{}", index + 1) };
    let region = atlas
        .regions
        .iter()
        .find(|r| r.name == wanted)
        .or_else(|| atlas.regions.iter().find(|r| r.name == name))?;
    let page = region.page.clone().unwrap_or_default();
    // `bounds` gives the region's size in its own orientation. When it is stored
    // rotated the page rect has width and height swapped, which is what the
    // reference does when it computes `u2`/`v2`.
    let (pw, ph) = if region.rotate { (region.h, region.w) } else { (region.w, region.h) };
    Some(RegionUv {
        page,
        u0: region.x / page_w,
        v0: region.y / page_h,
        u1: (region.x + pw) / page_w,
        v1: (region.y + ph) / page_h,
        rotate: region.rotate,
    })
}

/// Look up a region by attachment name, falling back to the file stem of its path.
pub fn region_uv_for(atlas: &AtlasFile, attachment_path: &str, page_w: f64, page_h: f64) -> Option<RegionUv> {
    region_uv(atlas, attachment_path, -1, page_w, page_h).or_else(|| {
        let stem = attachment_path.rsplit('/').next().unwrap_or(attachment_path);
        let stem = stem.rsplit_once('.').map(|(head, _)| head).unwrap_or(stem);
        region_uv(atlas, stem, -1, page_w, page_h)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
hero.png
size: 1024,512
format: RGBA8888
filter: Linear,Linear
repeat: none
body
  rotate: false
  xy: 2, 2
  size: 200, 100
  orig: 210, 110
  offset: 5, 5
  index: -1
head
  rotate: 90
  xy: 210, 2
  size: 60, 80
hero2.png
size: 512,512
pma: true
tail
  xy: 1, 1
  size: 30, 40
"#;

    #[test]
    fn atlas_parses_pages_regions_and_defaults() {
        let atlas = parse_atlas(SAMPLE);
        assert_eq!(atlas.pages.len(), 2);
        assert_eq!(atlas.pages[0].file, "hero.png");
        assert_eq!(atlas.pages[0].width, 1024.0);
        assert_eq!(atlas.pages[0].filter, vec!["Linear", "Linear"]);
        assert_eq!(atlas.pages[1].pma, Some(true));
        assert_eq!(atlas.regions.len(), 3);

        let body = &atlas.regions[0];
        assert_eq!(body.name, "body");
        assert_eq!(body.page.as_deref(), Some("hero.png"));
        assert_eq!((body.x, body.y, body.w, body.h), (2.0, 2.0, 200.0, 100.0));
        assert_eq!((body.orig_w, body.orig_h), (210.0, 110.0));
        assert_eq!((body.offset_x, body.offset_y), (5.0, 5.0));
        assert_eq!(body.index, -1);

        let head = &atlas.regions[1];
        assert!(head.rotate);
        assert_eq!((head.orig_w, head.orig_h), (60.0, 80.0), "orig defaults to size");

        let tail = &atlas.regions[2];
        assert_eq!(tail.page.as_deref(), Some("hero2.png"));
        assert!(!tail.rotate);
    }

    #[test]
    fn atlas_text_round_trips() {
        let atlas = parse_atlas(SAMPLE);
        let text = write_atlas(&atlas, &AtlasWriteOptions::default());
        let again = parse_atlas(&text);
        assert_eq!(again.pages.len(), atlas.pages.len());
        assert_eq!(again.regions, atlas.regions);
        assert!(text.contains("  rotate: true\n  xy: 210, 2"));
    }

    #[test]
    fn packer_places_everything_without_overlap() {
        let rects = vec![
            PackInput { name: "a".into(), w: 100.0, h: 40.0 },
            PackInput { name: "b".into(), w: 40.0, h: 100.0 },
            PackInput { name: "c".into(), w: 33.0, h: 17.0 },
            PackInput { name: "d".into(), w: 200.0, h: 200.0 },
        ];
        let atlas = pack_rects(&rects, &PackOptions::default()).unwrap();
        assert_eq!(atlas.regions.len(), 4, "every rect placed");
        assert_eq!(atlas.pages.len(), 1);
        let page = &atlas.pages[0];
        assert!(page.width <= 2048.0 && page.height <= 2048.0);
        for (i, r) in atlas.regions.iter().enumerate() {
            assert!(r.x >= 0.0 && r.y >= 0.0);
            assert!(r.x + r.w <= page.width && r.y + r.h <= page.height, "{r:?} fits in {page:?}");
            assert!((r.orig_w - rects.iter().find(|p| p.name == r.name).unwrap().w).abs() < 1e-9);
            for other in atlas.regions.iter().skip(i + 1) {
                assert!(!regions_overlap(r, other), "{r:?} overlaps {other:?}");
            }
        }
        assert!(atlas.regions.iter().all(|r| !r.rotate), "nothing needs rotating at this size");
    }

    #[test]
    fn packer_rotates_to_fit_a_short_page() {        let rects = vec![PackInput { name: "tall".into(), w: 100.0, h: 1000.0 }];
        let atlas = pack_rects(&rects, &PackOptions { max_width: 1024.0, max_height: 128.0, ..Default::default() }).unwrap();
        let r = &atlas.regions[0];
        assert!(r.rotate, "rotated to fit the page");
        assert_eq!((r.w, r.h), (1000.0, 100.0));
        assert_eq!((r.orig_w, r.orig_h), (100.0, 1000.0), "original size is preserved for the loader");
    }

    #[test]
    fn packer_sizes_pages_and_reports_impossible_input() {
        let rects = vec![PackInput { name: "big".into(), w: 3000.0, h: 10.0 }];
        let err = pack_rects(&rects, &PackOptions::default()).unwrap_err();
        assert!(err.contains("big"), "{err}");

        let small = vec![PackInput { name: "tiny".into(), w: 8.0, h: 8.0 }];
        let pot = pack_rects(
            &small,
            &PackOptions { pot: true, square: true, ..Default::default() },
        )
        .unwrap();
        assert_eq!(pot.pages[0].width, pot.pages[0].height);
        assert_eq!(pot.pages[0].width, 16.0, "rounded up to a power of two, at least min size");

        let many: Vec<PackInput> = (0..5).map(|i| PackInput { name: format!("r{i}"), w: 900.0, h: 900.0 }).collect();
        let multi = pack_rects(&many, &PackOptions::default()).unwrap();
        assert_eq!(multi.pages.len(), 2, "four 900px rects fill a 2048px page");
        assert_eq!(multi.pages[1].file, "atlas2.png");
        assert_eq!(multi.regions.iter().filter(|r| r.page.as_deref() == Some("atlas2.png")).count(), 1);
    }

    #[test]
    fn region_uv_maps_logical_uv_into_the_page() {
        let atlas = AtlasFile {
            pages: vec![AtlasPage { file: "hero.png".into(), width: 100.0, height: 50.0, ..Default::default() }],
            regions: vec![
                AtlasRegion { name: "plain".into(), page: Some("hero.png".into()), x: 10.0, y: 5.0, w: 20.0, h: 10.0, index: -1, ..Default::default() },
                AtlasRegion { name: "turned".into(), page: Some("hero.png".into()), x: 40.0, y: 5.0, w: 10.0, h: 20.0, rotate: true, index: -1, ..Default::default() },
                AtlasRegion { name: "walk".into(), page: Some("hero.png".into()), x: 0.0, y: 20.0, w: 10.0, h: 10.0, index: -1, ..Default::default() },
                AtlasRegion { name: "walk2".into(), page: Some("hero.png".into()), x: 0.0, y: 30.0, w: 10.0, h: 10.0, index: -1, ..Default::default() },
            ],
            ..Default::default()
        };

        let plain = region_uv(&atlas, "plain", -1, 100.0, 50.0).unwrap();
        assert_eq!((plain.u0, plain.v0, plain.u1, plain.v1), (0.1, 0.1, 0.3, 0.3));
        assert!(!plain.rotate);
        // Corners: top-left, bottom-right.
        assert_eq!(plain.map(0.0, 0.0), (0.1, 0.1));
        let (u, v) = plain.map(1.0, 1.0);
        assert!((u - 0.3).abs() < 1e-6 && (v - 0.3).abs() < 1e-6, "{u},{v}");

        // A rotated region: the page rect has width and height swapped, because
        // `bounds` gives the size in the region's own orientation.
        let turned = region_uv(&atlas, "turned", -1, 100.0, 50.0).unwrap();
        assert!(turned.rotate);
        assert_eq!(
            (turned.u0, turned.v0, turned.u1, turned.v1),
            (0.4, 0.1, 0.6, 0.3),
            "20 wide by 10 tall on the page, not 10 by 20"
        );
        // The four corners must land where the reference puts them:
        // bottom-left (u2,v2), top-left (u,v2), top-right (u,v), bottom-right (u2,v).
        let close = |got: (f32, f32), want: (f64, f64)| {
            (got.0 as f64 - want.0).abs() < 1e-6 && (got.1 as f64 - want.1).abs() < 1e-6
        };
        assert!(close(turned.map(0.0, 1.0), (0.6, 0.3)), "bottom-left: {:?}", turned.map(0.0, 1.0));
        assert!(close(turned.map(0.0, 0.0), (0.4, 0.3)), "top-left: {:?}", turned.map(0.0, 0.0));
        assert!(close(turned.map(1.0, 0.0), (0.4, 0.1)), "top-right: {:?}", turned.map(1.0, 0.0));
        assert!(close(turned.map(1.0, 1.0), (0.6, 0.1)), "bottom-right: {:?}", turned.map(1.0, 1.0));

        // Frame variants and path stems.
        assert_eq!(region_uv(&atlas, "walk", 1, 100.0, 50.0).unwrap().v0, 0.6);
        assert_eq!(region_uv(&atlas, "walk", 0, 100.0, 50.0).unwrap().v0, 0.4);
        assert_eq!(region_uv_for(&atlas, "images/plain.png", 100.0, 50.0).unwrap().u0, 0.1);
        assert!(region_uv(&atlas, "missing", -1, 100.0, 50.0).is_none());
        assert!(region_uv(&atlas, "plain", -1, 0.0, 0.0).is_none());
    }
}
