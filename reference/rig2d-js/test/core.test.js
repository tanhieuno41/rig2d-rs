// rig2d core self-check — no framework, run with: node test/core.test.js
import assert from "node:assert/strict";
import { newProject, addAnimation, keyBone, keyDeform, keySlotAttachment, keySlotColor, animationChannels } from "../src/model.js";
import { Skeleton, evalProp, evalArray, evalColor, evalDiscrete, parseColor, formatColor, animationDuration } from "../src/runtime.js";
import { normalizeProject, exportSkeletonJSON, projectToJSON, projectFromJSON, parseAtlas, writeAtlas, packRects } from "../src/io.js";
import * as OPS from "../src/ops.js";

let pass = 0, fail = 0;
const test = (name, fn) => {
  try {
    fn();
    pass++;
    console.log(`  ok   ${name}`);
  } catch (e) {
    fail++;
    console.error(`  FAIL ${name}\n       ${e.message}`);
  }
};

// --- fixtures --------------------------------------------------------------
function rig({ withIk = false } = {}) {
  const p = newProject("fixture");
  p.bones = [
    { name: "root" },
    { name: "hip", parent: "root", rotation: 0, length: 100 },
    { name: "knee", parent: "hip", x: 100, length: 100 },
    { name: "target", parent: "root", x: 120, y: 40 },
  ];
  p.slots = [
    { name: "body", bone: "hip", attachment: "box" },
    { name: "extra", bone: "knee", attachment: "quad" },
  ];
  p.skins = [
    {
      name: "default",
      attachments: {
        body: { box: { type: "region", x: 10, y: 0, width: 40, height: 20 } },
        extra: {
          quad: {
            type: "mesh",
            uvs: [0, 1, 1, 1, 1, 0, 0, 0],
            triangles: [0, 1, 2, 2, 3, 0],
            vertices: [0, 0, 40, 0, 40, 20, 0, 20],
            width: 40,
            height: 20,
          },
          weighted: {
            type: "weightedmesh",
            bones: ["hip", "knee"],
            uvs: [0, 1, 1, 1, 1, 0, 0, 0],
            triangles: [0, 1, 2, 2, 3, 0],
            vertices: [1, 0, 0, 0, 1, 1, 1, 100, 0, 1, 1, 1, 100, 0, 1, 1, 0, 0, 100, 1],
          },
        },
      },
    },
  ];
  if (withIk) p.ik = [{ name: "legIK", bones: ["hip", "knee"], target: "target", mix: 1, bendPositive: true }];
  addAnimation(p, "walk", 2);
  keyBone(p, "walk", "hip", "rotate", 0, 0);
  keyBone(p, "walk", "hip", "rotate", 1, 90, [0.25, 0, 0.75, 1]);
  keyBone(p, "walk", "hip", "translate", 0.5, [12, -3]);
  keySlotAttachment(p, "walk", "body", 0, "box");
  return p;
}

// --- tests -----------------------------------------------------------------
test("bone hierarchy composes world transforms", () => {
  const p = rig();
  p.bones[1].rotation = 90; // hip
  const sk = new Skeleton(p);
  const hip = sk.boneByName.get("hip");
  const knee = sk.boneByName.get("knee");
  assert.ok(Math.abs(hip.worldX) < 1e-9 && Math.abs(hip.worldY) < 1e-9, "hip at origin");
  assert.ok(Math.abs(knee.worldX - 0) < 1e-9, `knee.x=${knee.worldX}`);
  assert.ok(Math.abs(knee.worldY - 100) < 1e-9, `knee.y=${knee.worldY}`);
  assert.ok(Math.abs(hip.worldAngle - Math.PI / 2) < 1e-9, "worldAngle follows rotation");
});

test("region attachment matrix carries offset + bone transform", () => {
  const p = rig();
  const sk = new Skeleton(p);
  const geo = sk.attachmentGeometry(sk.slotByName.get("body"));
  assert.equal(geo.type, "region");
  assert.ok(Math.abs(geo.matrix.worldX - 10) < 1e-9, "offset x");
  assert.equal(geo.width, 40);
});

test("weighted mesh vertices follow per-bone weights", () => {
  const p = rig();
  p.bones[1].rotation = 90; // hip
  p.slots[1].attachment = "weighted";
  const sk = new Skeleton(p);
  const geo = sk.attachmentGeometry(sk.slotByName.get("extra"));
  assert.equal(geo.type, "weightedmesh");
  // vertex 0: bone hip, local (0,0) -> hip origin
  assert.ok(Math.hypot(geo.world[0] - 0, geo.world[1] - 0) < 1e-6, "v0 at hip origin");
  // vertex 1: bone knee, local (100,0) -> knee origin + 100 along knee x axis
  const knee = sk.boneByName.get("knee");
  const ex = knee.worldX + knee.a * 100;
  const ey = knee.worldY + knee.c * 100;
  assert.ok(Math.hypot(geo.world[2] - ex, geo.world[3] - ey) < 1e-6, `v1 ${geo.world[2]},${geo.world[3]} vs ${ex},${ey}`);
});

test("IK chain reaches its target", () => {
  const p = rig({ withIk: true });
  const sk = new Skeleton(p);
  const knee = sk.boneByName.get("knee");
  const tipX = knee.worldX + knee.a * 100;
  const tipY = knee.worldY + knee.c * 100;
  const d = Math.hypot(tipX - 120, tipY - 40);
  assert.ok(d < 0.5, `distance to target ${d.toFixed(4)}`);
});

test("IK honours bendPositive (mirrored solution)", () => {
  const a = new Skeleton(rig({ withIk: true }));
  const p = rig({ withIk: true });
  p.ik[0].bendPositive = false;
  const b = new Skeleton(p);
  const ka = a.boneByName.get("knee"), kb = b.boneByName.get("knee");
  assert.ok(Math.abs(ka.worldY - kb.worldY) > 1, "solutions differ");
});

test("keyframe interpolation: linear, bezier, stepped", () => {
  const keys = [{ time: 0, angle: 0 }, { time: 1, angle: 90, curve: [0.25, 0, 0.75, 1] }];
  const mid = evalProp(keys, "angle", 0.5);
  assert.ok(Math.abs(mid - 45) < 1e-3, `bezier midpoint ${mid}`);
  assert.equal(evalProp(keys, "angle", 0), 0);
  assert.equal(evalProp(keys, "angle", 1), 90);
  // In Spine JSON the `curve` on key i describes the segment i -> i+1.
  const stepped = [{ time: 0, angle: 5, curve: "stepped" }, { time: 1, angle: 90 }];
  assert.equal(evalProp(stepped, "angle", 0.5), 5, "stepped holds previous");
  assert.equal(evalProp(stepped, "angle", 1), 90, "endpoint exact");
});

test("animation application drives the pose", () => {
  const p = rig();
  const sk = new Skeleton(p);
  sk.applyAnimation("walk", 1);
  assert.ok(Math.abs(sk.boneByName.get("hip").rotation - 90) < 1e-6, "rotation keyed");
  sk.applyAnimation("walk", 0.5);
  assert.ok(Math.abs(sk.boneByName.get("knee").x - 100) < 1e-9);
  sk.setToSetupPose();
  assert.equal(sk.boneByName.get("hip").rotation, 0, "setup pose restores");
});

test("deform timeline offsets mesh vertices", () => {
  const plain = rig();
  plain.slots[1].attachment = "quad";
  const base = new Skeleton(plain);
  base.applyAnimation("walk", 0);
  const g0 = base.attachmentGeometry(base.slotByName.get("extra"));

  const p = rig();
  p.slots[1].attachment = "quad";
  keyDeform(p, "walk", "extra", "quad", 0, [5, 0]);
  const sk = new Skeleton(p);
  sk.applyAnimation("walk", 0);
  const geo = sk.attachmentGeometry(sk.slotByName.get("extra"));

  // The offset is in the slot bone's space, so the world delta is the bone matrix applied to it.
  const bone = sk.slotByName.get("extra").bone;
  assert.ok(Math.abs(geo.world[0] - g0.world[0] - bone.a * 5) < 1e-6, `dx ${geo.world[0] - g0.world[0]}`);
  assert.ok(Math.abs(geo.world[1] - g0.world[1] - bone.c * 5) < 1e-6, `dy ${geo.world[1] - g0.world[1]}`);
});

test("draw order offsets reorder slots", () => {
  const p = rig();
  p.slots.push({ name: "third", bone: "hip" });
  const sk = new Skeleton(p);
  sk.drawOrder = [{ slot: "third", offset: -2 }];
  assert.deepEqual(sk.drawOrderSlots().map((s) => s.data.name), ["third", "body", "extra"]);
});

test("animation duration and channel inventory", () => {
  const p = rig();
  assert.ok(Math.abs(animationDuration(p, "walk") - 2) < 1e-9, "explicit duration wins");
  delete p.animations.walk.duration;
  assert.ok(Math.abs(animationDuration(p, "walk") - 1) < 1e-9, "duration falls back to last key");
  const chans = animationChannels(p.animations.walk, 30);
  assert.ok(chans.some((c) => c.label === "hip · rotate"), "rotate channel listed");
  assert.ok(chans.some((c) => c.kind === "slots"), "attachment channel listed");
  assert.ok(chans.every((c) => c.keys.length > 0));
});

test("export/import round trip preserves the skeleton", () => {
  const p = rig({ withIk: true });
  const json = exportSkeletonJSON(p);
  const parsed = JSON.parse(json);
  assert.equal(parsed.editor, undefined, "editor state stripped");
  const back = normalizeProject(JSON.parse(json), "roundtrip");
  assert.equal(back.bones.length, 4);
  assert.equal(back.ik.length, 1);
  assert.deepEqual(Object.keys(back.animations), ["walk"]);
  assert.equal(back.animations.walk.bones.hip.rotate.length, 2);
  assert.deepEqual(back.animations.walk.attachments.body[0].name, "box");
  assert.ok(back.skins.some((s) => s.name === "default"));
});

test("project file round trip keeps editor state, drops bitmaps", () => {
  const p = rig();
  p.editor.images = { "box.png": { fake: "bitmap" } };
  const back = projectFromJSON(projectToJSON(p));
  assert.deepEqual(back.editor.images, {});
  assert.equal(back.editor.activeSkin, "default");
});

test("atlas parse and write round trip", () => {
  const text = [
    "pack.png",
    "size: 256,128",
    "filter: Linear,Linear",
    "repeat: none",
    "hero_head",
    "  rotate: false",
    "  xy: 2, 4",
    "  size: 64, 32",
    "  orig: 70, 40",
    "  offset: 3, 4",
    "  index: -1",
    "hero_body",
    "  rotate: true",
    "  xy: 80, 4",
    "  size: 32, 64",
  ].join("\n");
  const { pages, regions } = parseAtlas(text);
  assert.equal(pages.length, 1);
  assert.equal(pages[0].file, "pack.png");
  assert.equal(regions.length, 2);
  assert.deepEqual([regions[0].x, regions[0].y, regions[0].w, regions[0].h], [2, 4, 64, 32]);
  assert.equal(regions[0].origW, 70);
  assert.equal(regions[1].rotate, true);
  const out = writeAtlas([{ file: "pack.png", width: 256, height: 128, regions }]);
  const again = parseAtlas(out);
  assert.equal(again.regions.length, 2);
  assert.deepEqual([again.regions[1].x, again.regions[1].y], [80, 4]);
  assert.equal(again.regions[1].rotate, true);
});

test("atlas packer stays inside the page and never overlaps", () => {
  const rects = Array.from({ length: 24 }, (_, i) => ({ name: "r" + i, w: 40 + (i % 5) * 8, h: 30 + (i % 3) * 12 }));
  const pages = packRects(rects, { maxWidth: 256, maxHeight: 256, padding: 2, rotation: true, pot: true });
  assert.ok(pages.length >= 1);
  const seen = new Set();
  pages.forEach((page, pi) => {
    assert.ok(page.width <= 256 && page.height <= 256, `page ${page.width}x${page.height} within 256`);
    assert.equal(page.width & (page.width - 1), 0, "power of two width");
    for (const r of page.regions) {
      assert.ok(r.x >= 0 && r.y >= 0 && r.x + r.w <= page.width && r.y + r.h <= page.height, `${r.name} inside`);
      for (let y = r.y; y < r.y + r.h; y++)
        for (let x = r.x; x < r.x + r.w; x++) {
          const key = `${pi}|${x},${y}`;
          assert.ok(!seen.has(key), `overlap at ${x},${y}`);
          seen.add(key);
        }
    }
  });
  assert.equal(seen.size, rects.reduce((a, r) => a + r.w * r.h, 0), "every pixel of every rect placed once");
});

test("colour helpers round trip", () => {
  const c = parseColor("ff880080");
  assert.ok(Math.abs(c[0] - 1) < 1e-6 && Math.abs(c[1] - 136 / 255) < 1e-6 && Math.abs(c[3] - 128 / 255) < 1e-6);
  assert.equal(formatColor(c), "ff880080");
  assert.deepEqual(parseColor(undefined), [1, 1, 1, 1]);
});

test("normalizeProject repairs broken references", () => {
  const p = normalizeProject({ bones: [{ name: "a" }, { name: "b", parent: "ghost" }], slots: [{ name: "s", bone: "ghost" }] });
  assert.equal(p.bones[1].parent, undefined);
  assert.equal(p.slots[0].bone, "a");
  assert.ok(p.skins.some((s) => s.name === "default"));
  assert.equal(p.editor.activeSkin, "default");
});

test("demo rig is coherent and animatable", () => {
  const p = OPS.demoRig();
  const sk = new Skeleton(p);
  assert.ok(p.bones.length >= 10, "bones");
  assert.ok(sk.slots.length >= 8, "slots");
  assert.equal(Object.keys(p.animations).length, 3);
  for (const slot of sk.slots) assert.ok(sk.attachment(slot), `attachment for ${slot.data.name}`);
  sk.applyAnimation("walk", 0.25);
  const firstStep = p.animations.walk.bones.legFront.rotate[1].time; // frame-quantised key time
  assert.ok(Math.abs(firstStep - 8 / 30) < 1e-9, "keys snap to frames");
  sk.applyAnimation("walk", firstStep);
  assert.ok(Math.abs(sk.boneByName.get("legFront").rotation - -73) < 1e-6, "keyed leg angle");
  assert.equal(sk.attachmentGeometries().length, sk.slots.length, "every slot yields geometry");
});

test("keyPose keys every channel of the selected bones", () => {
  const p = OPS.demoRig();
  const sk = new Skeleton(p);
  sk.applyAnimation("walk", 0.5);
  const n = OPS.keyPose(p, "walk", sk, 0.9, { bones: ["torso"] });
  assert.equal(n, 4, "four bone channels keyed");
  const tl = p.animations.walk.bones.torso;
  for (const prop of ["rotate", "translate", "scale", "shear"]) assert.ok(tl[prop].some((k) => Math.abs(k.time - 0.9) < 1e-6), `${prop} keyed`);
});

test("regionToMesh bakes the region transform into vertices", () => {
  const att = { type: "region", x: 10, y: 5, rotation: 90, width: 40, height: 20 };
  OPS.regionToMesh(att);
  assert.equal(att.type, "mesh");
  assert.equal(att.x, undefined);
  // corner (-20,-10) rotated 90° is (10,-20), plus the (10,5) offset
  assert.ok(Math.abs(att.vertices[0] - 20) < 1e-6, `vx ${att.vertices[0]}`);
  assert.ok(Math.abs(att.vertices[1] - -15) < 1e-6, `vy ${att.vertices[1]}`);
  assert.deepEqual(att.triangles, [0, 1, 2, 2, 3, 0]);
});

test("autoBind keeps vertex positions and normalises weights", () => {
  const p = rig();
  p.slots[1].attachment = "quad";
  const sk = new Skeleton(p);
  const slot = sk.slotByName.get("extra");
  const att = sk.attachment(slot).att;
  const before = sk.meshWorldVertices(slot, att);
  const n = OPS.autoBind(sk, slot, att);
  assert.equal(att.type, "weightedmesh");
  assert.equal(n, before.length / 2);
  assert.ok(att.bones.length >= 1);
  const after = sk.meshWorldVertices(slot, att);
  for (let i = 0; i < before.length; i++) assert.ok(Math.abs(before[i] - after[i]) < 1e-3, `vertex ${i / 2} moved`);
  for (const group of OPS.parseWeightGroups(att)) {
    const sum = group.reduce((a, r) => a + r.weight, 0);
    assert.ok(Math.abs(sum - 1) < 1e-4, `weights sum ${sum}`);
  }
});

test("weights brush replaces a vertex weight with the painted bone", () => {
  const p = rig();
  const sk = new Skeleton(p);
  const slot = sk.slotByName.get("extra");
  const att = sk.attachment(slot).att;
  OPS.autoBind(sk, slot, att);
  const before = sk.meshWorldVertices(slot, att);
  const brush = { bone: "hip", radius: 200, strength: 0.5, mode: "replace" };
  const touched = OPS.paintWeights(sk, slot, att, before[0], before[1], brush, null);
  assert.ok(touched > 0, "vertices touched");
  const groups = OPS.parseWeightGroups(att);
  assert.deepEqual(groups[0].map((r) => r.bone), ["hip"], "vertex 0 bound to the painted bone only");
  const after = sk.meshWorldVertices(slot, att);
  assert.ok(Math.abs(after[0] - before[0]) < 1e-3, "no pop");
});

test("draw order moves, duplicates copy, stats count", () => {
  const p = OPS.demoRig();
  const first = p.slots[0].name;
  assert.ok(OPS.moveDrawOrder(p, first, 2));
  assert.equal(p.slots[2].name, first);
  const copy = OPS.duplicateObject(p, "slots", first);
  assert.ok(copy && copy !== first);
  assert.ok(p.slots.some((s) => s.name === copy));
  const m = OPS.meshStats(p);
  assert.equal(m.slots, p.slots.length);
  assert.ok(m.attachments >= p.slots.length - 1);
});

test("mesh editing: move, add with interpolated uv, delete, triangulate", () => {
  const p = rig();
  p.slots[1].attachment = "quad";
  const sk = new Skeleton(p);
  const slot = sk.slotByName.get("extra");
  const att = sk.attachment(slot).att;
  assert.ok(OPS.meshEditable(att), "mesh is editable");

  assert.ok(OPS.moveMeshVertex(sk, slot, att, 0, 50, 10));
  let world = sk.meshWorldVertices(slot, att);
  assert.ok(Math.abs(world[0] - 50) < 1e-6 && Math.abs(world[1] - 10) < 1e-6, "vertex moved to the cursor");
  assert.equal(OPS.meshVertexAt(sk, slot, att, 50, 10, 4), 0, "vertex hit test");

  assert.equal(OPS.triangulateMesh(att), 2, "quad hull triangulates into two triangles");
  assert.deepEqual(att.hull, [0, 1, 2, 3]);

  const index = OPS.addMeshVertex(sk, slot, att, 20, 10);
  assert.equal(index, 4);
  assert.equal(att.uvs.length, 10, "uv added for the new vertex");
  assert.ok(att.uvs[8] >= 0 && att.uvs[8] <= 1 && att.uvs[9] >= 0 && att.uvs[9] <= 1, "uv interpolated inside the mesh");

  assert.ok(OPS.deleteMeshVertex(att, 4));
  assert.equal(att.vertices.length / 2, 4);
  assert.equal(att.uvs.length, 8);
  assert.equal(OPS.deleteMeshVertex(att, 0), true);
  assert.equal(att.vertices.length / 2, 3);
  world = sk.meshWorldVertices(slot, att);
  assert.equal(world.length, 6);
});

test("ear clipping triangulates a concave polygon", () => {
  const points = [0, 0, 40, 0, 40, 15, 15, 15, 15, 40, 0, 40]; // an L
  const tris = OPS.triangulatePolygon(points);
  assert.equal(tris.length, 12, "4 triangles for 6 points");
  for (let i = 0; i < tris.length; i += 3) {
    const [a, b, c] = [tris[i], tris[i + 1], tris[i + 2]];
    const area = (points[b * 2] - points[a * 2]) * (points[c * 2 + 1] - points[a * 2 + 1]) - (points[b * 2 + 1] - points[a * 2 + 1]) * (points[c * 2] - points[a * 2]);
    assert.ok(area > 0, `triangle ${i / 3} is CCW`);
  }
  const total = tris.reduce((sum, _v, i) => (i % 3 === 0 ? sum + 1 : sum), 0);
  assert.equal(total, 4);
  assert.deepEqual(OPS.triangulatePolygon([0, 0, 1, 0]), [], "degenerate input");
});

test("graph curve modes reshape a channel", () => {
  const p = OPS.demoRig();
  const keys = p.animations.walk.bones.legFront.rotate;
  assert.equal(OPS.curveMode(keys, "angle", "stepped"), keys.length - 1);
  assert.ok(keys.slice(0, -1).every((k) => k.curve === "stepped"));
  OPS.curveMode(keys, "angle", "linear");
  assert.ok(keys.slice(0, -1).every((k) => k.curve === undefined));
  OPS.curveMode(keys, "angle", "flat");
  assert.deepEqual(keys[0].curve, [0.3333, 0, 0.6667, 0]);
  OPS.curveMode(keys, "angle", "auto");
  assert.ok(Array.isArray(keys[0].curve) && keys[0].curve[0] === 0.3333);
  // auto handles are smooth: the value at the key stays exact and the segment eases
  const mid = evalProp(keys, "angle", (keys[1].time + keys[2].time) / 2);
  const linearMid = (keys[1].angle + keys[2].angle) / 2;
  assert.ok(Math.abs(mid - linearMid) < 12, "auto curve stays near the linear midpoint");
  assert.equal(evalProp(keys, "angle", keys[1].time), keys[1].angle, "keys are interpolated exactly");
});

test("linked meshes borrow parent geometry and honour deform:false", () => {
  const build = (att, opts = {}, withKey = true) => {
    const p = rig();
    if (att !== "quad") p.skins[0].attachments.extra[att] = { type: "linkedmesh", parent: "quad", path: "quad.png", ...opts };
    p.slots[1].attachment = att;
    if (withKey) keyDeform(p, "walk", "extra", att, 0, [5, 0]);
    const sk = new Skeleton(p);
    sk.applyAnimation("walk", 0);
    return sk.attachmentGeometry(sk.slotByName.get("extra"));
  };
  const control = build("quad", {}, false);
  const linked = build("quad2", { deform: false });
  const linkedDeform = build("quad3");

  assert.equal(linked.type, "mesh");
  assert.equal(linked.path, "quad.png", "linked mesh keeps its own image path");
  assert.deepEqual(linked.triangles, control.triangles);
  assert.equal(linked.world.length, 8);
  for (let i = 0; i < linked.world.length; i++)
    assert.ok(Math.abs(linked.world[i] - control.world[i]) < 1e-6, `linked vertex ${i / 2} matches the parent`);
  assert.ok(Math.abs(linkedDeform.world[0] - control.world[0] - 5) < 1e-6, "deform applies when not opted out");
});

// --- timeline sampling edge cases (mirrored by the Rust port's curve tests) ---

test("partial keys interpolate over the keys that define the property", () => {
  const keys = [{ time: 0, mix: 1 }, { time: 1, softness: 0.5 }, { time: 2, mix: 0 }];
  assert.equal(evalProp(keys, "mix", 1), 0.5);
  assert.equal(evalProp(keys, "softness", 1), 0.5);
  assert.equal(evalProp(keys, "compress", 1), undefined);
});

test("flat arrays interpolate component-wise", () => {
  const keys = [{ time: 0, offset: [0, 0, 4, 4] }, { time: 1, offset: [10, 20, -4, 8] }];
  assert.deepEqual(evalArray(keys, "offset", 0.5), [5, 10, 0, 6]);
  assert.deepEqual(evalArray(keys, "offset", 1), [10, 20, -4, 8]);
  assert.deepEqual(evalArray(keys, "offset", -1), [0, 0, 4, 4]);
  assert.equal(evalArray([], "offset", 0), undefined);
  const mismatched = [{ time: 0, offset: [0, 0] }, { time: 1, offset: [1, 1, 1, 1] }];
  assert.deepEqual(evalArray(mismatched, "offset", 0.5), [0, 0], "unblendable arrays hold the first key");
});

test("discrete timelines hold the key in effect", () => {
  const keys = [{ time: 0, offsets: [] }, { time: 1, offsets: [{ slot: "a", offset: 1 }] }];
  assert.equal(evalDiscrete(keys, 0.5).time, 0);
  assert.equal(evalDiscrete(keys, 1).time, 1);
  assert.equal(evalDiscrete(keys, 5).time, 1);
  assert.equal(evalDiscrete([], 0), undefined);
});

test("colour timelines interpolate per channel, including light/dark keys", () => {
  const keys = [{ time: 0, color: "ffffffff" }, { time: 1, color: "ff0000ff" }];
  assert.equal(formatColor(evalColor(keys, 0.5)), "ff8080ff");
  const light = [{ time: 0, light: "ffffffff" }, { time: 1, light: "000000ff" }];
  assert.equal(formatColor(evalColor(light, 0.5, "light")), "808080ff");
  const dark = [{ time: 0, light: "ffffffff", dark: "ffffffff" }, { time: 1, light: "ffffffff", dark: "000000ff" }];
  assert.equal(formatColor(evalColor(dark, 1, "dark")), "000000ff");
});

test("the engine applies an interpolated deform offset to a mesh", () => {
  const p = rig();
  keyDeform(p, "walk", "extra", "quad", 0, [0, 0, 0, 0, 0, 0, 0, 0]);
  keyDeform(p, "walk", "extra", "quad", 1, [10, 4, 10, 4, 10, 4, 10, 4]);
  const posed = (t, keepDeform) => {
    const sk = new Skeleton(p);
    sk.applyAnimation("walk", t);
    if (!keepDeform) sk.deform = {};
    return { world: sk.attachmentGeometry(sk.slotByName.get("extra")).world, bone: sk.slotByName.get("extra").bone };
  };
  for (const [t, dx, dy] of [[1, 10, 4], [0.5, 5, 2]]) {
    const d = posed(t, true), plain = posed(t, false).world;
    assert.ok(Math.abs(d.world[0] - plain[0] - (d.bone.a * dx + d.bone.b * dy)) < 1e-6, `x offset at ${t}`);
    assert.ok(Math.abs(d.world[1] - plain[1] - (d.bone.c * dx + d.bone.d * dy)) < 1e-6, `y offset at ${t}`);
  }
});

test("draw order and slot colour timelines drive the pose", () => {
  const p = rig();
  p.animations.walk.drawOrder = [{ time: 0, offsets: [] }, { time: 1, offsets: [{ slot: "extra", offset: -1 }] }];
  p.animations.walk.slots = { body: { color: [{ time: 0, color: "ffffffff" }, { time: 1, color: "ff0000ff" }] } };
  const sk = new Skeleton(p);
  const names = () => sk.drawOrderSlots().map((s) => s.data.name).join(",");
  sk.applyAnimation("walk", 0.5);
  assert.equal(names(), "body,extra", "before the draw order key");
  assert.equal(formatColor(sk.slotByName.get("body").color), "ff8080ff", "colour half-way");
  sk.applyAnimation("walk", 1);
  assert.equal(names(), "extra,body", "after the draw order key");
  assert.equal(formatColor(sk.slotByName.get("body").color), "ff0000ff");
});

test("two-colour slots animate both shades from one timeline", () => {
  const p = rig();
  keySlotColor(p, "walk", "body", 0, "ffffffff", "ff0000ff");
  keySlotColor(p, "walk", "body", 1, "000000ff", "00ff00ff");
  assert.deepEqual(Object.keys(p.animations.walk.slots.body), ["light"], "both shades live on the light timeline");
  const sk = new Skeleton(p);
  sk.applyAnimation("walk", 0);
  assert.equal(formatColor(sk.slotByName.get("body").color), "ffffffff");
  assert.equal(formatColor(sk.slotByName.get("body").dark), "ff0000ff");
  sk.applyAnimation("walk", 0.5);
  assert.equal(formatColor(sk.slotByName.get("body").color), "808080ff", "light shade blends");
  assert.equal(formatColor(sk.slotByName.get("body").dark), "808000ff", "dark shade blends red into green");
  sk.applyAnimation("walk", 1);
  assert.equal(formatColor(sk.slotByName.get("body").color), "000000ff");
  assert.equal(formatColor(sk.slotByName.get("body").dark), "00ff00ff");
});

console.log(`\n${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);