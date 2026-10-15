//! Differential test: the Rust engine must reproduce the JavaScript reference
//! engine number for number.
//!
//! `tools/golden.mjs` evaluates every scenario with the verified JS engine and
//! writes `testdata/golden.json`. This test loads the *same projects* through the
//! Rust importer, evaluates the same times, and compares every world transform,
//! attachment vertex, colour, draw order and event.
//!
//! Regenerate the reference with: `node tools/golden.mjs`
use std::path::PathBuf;

use rig2d_core::runtime::AttachmentGeometry;
use rig2d_core::{Project, Skeleton};
use serde::Deserialize;

#[derive(Deserialize)]
struct Golden {
    scenarios: Vec<Scenario>,
    tolerance: Option<f64>,
}

#[derive(Deserialize)]
struct Scenario {
    name: String,
    project: serde_json::Value,
    samples: Vec<Sample>,
}

#[derive(Deserialize)]
struct Sample {
    animation: String,
    time: f64,
    bones: Vec<BoneExpect>,
    slots: Vec<SlotExpect>,
    #[serde(rename = "drawOrder")]
    draw_order: Vec<String>,
    events: Vec<String>,
}

#[derive(Deserialize)]
struct BoneExpect {
    name: String,
    x: f64,
    y: f64,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
}

#[derive(Deserialize)]
struct SlotExpect {
    name: String,
    attachment: Option<String>,
    #[serde(rename = "type")]
    kind: String,
    color: Vec<f64>,
    matrix: Option<Vec<f64>>,
    width: Option<f64>,
    height: Option<f64>,
    world: Option<Vec<f64>>,
    uvs: Option<Vec<f64>>,
    triangles: Option<Vec<u32>>,
}

struct Report {
    checks: usize,
    failures: Vec<String>,
}

impl Report {
    fn eq(&mut self, what: &str, got: f64, want: f64, tol: f64) {
        self.checks += 1;
        if (got - want).abs() > tol {
            self.failures.push(format!("{what}: got {got}, reference {want}"));
        }
    }
    fn same(&mut self, what: &str, got: String, want: String) {
        self.checks += 1;
        if got != want {
            self.failures.push(format!("{what}: got {got}, reference {want}"));
        }
    }
}

#[test]
fn rust_engine_matches_the_reference_engine() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/golden.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} is missing ({e}) — run `node tools/golden.mjs`", path.display()));
    let golden: Golden = serde_json::from_str(&text).expect("golden.json parses");
    let tol = golden.tolerance.unwrap_or(1e-6);
    let mut report = Report { checks: 0, failures: Vec::new() };

    for scenario in &golden.scenarios {
        let mut project: Project = serde_json::from_value(scenario.project.clone())
            .unwrap_or_else(|e| panic!("{} did not import: {e}", scenario.name));
        project.normalize(&scenario.name);
        let mut sk = Skeleton::new(&project);

        for sample in &scenario.samples {
            let where_ = format!("{}[{} @ {}s]", scenario.name, sample.animation, sample.time);
            let events = sk.apply_animation(&sample.animation, sample.time);

            for expect in &sample.bones {
                let Some(i) = sk.bone_index(&expect.name) else {
                    report.failures.push(format!("{where_}: no bone {}", expect.name));
                    continue;
                };
                let m = sk.bones[i].mat;
                report.eq(&format!("{where_} bone {}.x", expect.name), m.world_x, expect.x, tol);
                report.eq(&format!("{where_} bone {}.y", expect.name), m.world_y, expect.y, tol);
                report.eq(&format!("{where_} bone {}.a", expect.name), m.a, expect.a, tol);
                report.eq(&format!("{where_} bone {}.b", expect.name), m.b, expect.b, tol);
                report.eq(&format!("{where_} bone {}.c", expect.name), m.c, expect.c, tol);
                report.eq(&format!("{where_} bone {}.d", expect.name), m.d, expect.d, tol);
            }

            let order: Vec<String> = sk
                .draw_order_slots()
                .iter()
                .map(|&s| project.slots[sk.slots[s].data_index].name.clone())
                .collect();
            report.same(&format!("{where_} draw order"), order.join(","), sample.draw_order.join(","));

            for expect in &sample.slots {
                let Some(slot) = sk.slot_index(&expect.name) else {
                    report.failures.push(format!("{where_}: no slot {}", expect.name));
                    continue;
                };
                report.same(
                    &format!("{where_} slot {} attachment", expect.name),
                    sk.slots[slot].attachment_name.clone().unwrap_or_default(),
                    expect.attachment.clone().unwrap_or_default(),
                );
                let color = sk.slots[slot].color;
                for (i, want) in expect.color.iter().enumerate().take(4) {
                    report.eq(&format!("{where_} slot {} color[{i}]", expect.name), color[i], *want, tol);
                }
                let Some(geo) = sk.attachment_geometry(slot) else {
                    report.failures.push(format!("{where_}: slot {} has no geometry", expect.name));
                    continue;
                };
                report.same(&format!("{where_} slot {} type", expect.name), geo.type_name().to_string(), expect.kind.clone());
                if let Some(matrix) = &expect.matrix {
                    if let AttachmentGeometry::Region { matrix: m, width, height, .. } = geo {
                        for (i, want) in matrix.iter().enumerate() {
                            let got = [m.a, m.b, m.c, m.d, m.world_x, m.world_y][i];
                            report.eq(&format!("{where_} slot {} matrix[{i}]", expect.name), got, *want, tol);
                        }
                        report.eq(&format!("{where_} slot {} width", expect.name), width, expect.width.unwrap_or(0.0), tol);
                        report.eq(&format!("{where_} slot {} height", expect.name), height, expect.height.unwrap_or(0.0), tol);
                    }
                }
                if let Some(world) = &expect.world {
                    let got: Vec<f64> = match &geo {
                        AttachmentGeometry::Mesh { world, .. } | AttachmentGeometry::Outline { world, .. } => world.clone(),
                        AttachmentGeometry::Point { world, .. } => world.to_vec(),
                        _ => Vec::new(),
                    };
                    report.eq(&format!("{where_} slot {} vertex count", expect.name), got.len() as f64, world.len() as f64, 0.0);
                    for (i, want) in world.iter().enumerate() {
                        if let Some(g) = got.get(i) {
                            report.eq(&format!("{where_} slot {} vertex[{i}]", expect.name), *g, *want, tol);
                        }
                    }
                }
                if let Some(uvs) = &expect.uvs {
                    if let AttachmentGeometry::Mesh { uvs: got, .. } = &geo {
                        for (i, want) in uvs.iter().enumerate() {
                            report.eq(&format!("{where_} slot {} uv[{i}]", expect.name), got.get(i).copied().unwrap_or(f64::NAN), *want, tol);
                        }
                    }
                }
                if let Some(triangles) = &expect.triangles {
                    if let AttachmentGeometry::Mesh { triangles: got, .. } = &geo {
                        report.same(
                            &format!("{where_} slot {} triangles", expect.name),
                            got.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(","),
                            triangles.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(","),
                        );
                    }
                }
            }

            let event_names: Vec<String> = events.iter().map(|e| e.name.clone()).collect();
            report.same(&format!("{where_} events"), event_names.join(","), sample.events.join(","));
        }
    }

    assert!(
        report.failures.is_empty(),
        "{} of {} checks diverged from the reference engine:\n{}",
        report.failures.len(),
        report.checks,
        report.failures.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
    eprintln!("golden: {} checks matched the reference within {tol}", report.checks);
}
