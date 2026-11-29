// Golden-vector generator for the Rust port.
//
// The JavaScript engine in ../rig2d is the verified reference implementation
// (26 engine + 14 UI self-checks). This script evaluates a set of scenarios with
// that engine and writes testdata/golden.json; crates/rig2d-core/tests/golden.rs
// loads the same projects with the Rust engine and must reproduce every number.
//
//   node tools/golden.mjs
import { writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { newProject, addBone, addSlot, addAnimation, keyBone, keyDeform, keySlotAttachment, keySlotColor, keyDrawOrder, keyEvent, keyConstraint, skinAttachments, setAttachment } from "../reference/rig2d-js/src/model.js";
import { Skeleton } from "../reference/rig2d-js/src/runtime.js";
import { exportSkeletonJSON } from "../reference/rig2d-js/src/io.js";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

// --- fixtures ---------------------------------------------------------------

// A rich rig: two-bone IK, a weighted mesh, a linked mesh, a path attachment
// with a path constraint, a transform constraint, a bounding box and a point.
function richRig() {
  const p = newProject("rich");
  p.bones = [];
  addBone(p, { name: "root", length: 0 });
  addBone(p, { name: "hip", parent: "root", y: 60, length: 100 });
  addBone(p, { name: "knee", parent: "hip", x: 100, length: 100 });
  addBone(p, { name: "foot", parent: "knee", x: 100, length: 40 });
  addBone(p, { name: "ikTarget", parent: "root", x: 120, y: 40 });
  addBone(p, { name: "follow", parent: "root", x: 0, y: -80, length: 60 });
  addBone(p, { name: "pathBone", parent: "root", length: 30 });
  addBone(p, { name: "pathBone2", parent: "pathBone", x: 30, length: 30 });

  p.slots = [];
  addSlot(p, { name: "body", bone: "hip", attachment: "box" });
  addSlot(p, { name: "limb", bone: "knee", attachment: "legMesh" });
  addSlot(p, { name: "guide", bone: "root", attachment: "rails" });
  addSlot(p, { name: "box", bone: "foot", attachment: "bounds" });
  addSlot(p, { name: "marker", bone: "foot", attachment: "pin" });

  const att = (slot, name, data) => setAttachment(p, slot, name, data);
  att("body", "box", { type: "region", x: 4, y: 2, width: 40, height: 24, rotation: 12, color: "88aaffff" });
  att("limb", "legMesh", {
    type: "mesh",
    width: 80,
    height: 30,
    uvs: [0, 1, 1, 1, 1, 0, 0, 0],
    triangles: [0, 1, 2, 2, 3, 0],
    vertices: [0, -15, 80, -15, 80, 15, 0, 15],
  });
  att("limb", "legWeighted", {
    type: "weightedmesh",
    bones: ["hip", "knee"],
    uvs: [0, 1, 1, 1, 1, 0, 0, 0],
    triangles: [0, 1, 2, 2, 3, 0],
    vertices: [
      2, 0, 0, 0, 0.25, 1, 100, 0, 0.75,
      2, 0, 0, -15, 0.25, 1, 100, -15, 0.75,
      2, 0, 0, 15, 0.25, 1, 100, 15, 0.75,
      2, 1, 0, 0, 0.6, 1, 100, 0, 0.4,
    ],
  });
  // Two linked meshes of the same parent, on the parent's own slot: that is how
  // skins reuse mesh data with a different image.
  att("limb", "legLinked", { type: "linkedmesh", parent: "legMesh", path: "limb.png", deform: false });
  att("limb", "legLinkedDeform", { type: "linkedmesh", parent: "legMesh", path: "limb2.png" });
  att("guide", "rails", {
    type: "path",
    closed: false,
    constantSpeed: false,
    vertices: [0, -60, 60, -20, 130, 10, 200, -10],
    lengths: [63.245, 76.157, 72.801],
  });
  att("box", "bounds", { type: "boundingbox", vertices: [-20, -20, 20, -20, 20, 20, -20, 20] });
  att("marker", "pin", { type: "point", x: 30, y: 5, rotation: 15 });

  p.ik = [{ name: "legIK", bones: ["hip", "knee"], target: "ikTarget", mix: 1, bendPositive: true, softness: 0.2 }];
  p.transform = [{ name: "copy", bones: ["follow"], target: "foot", rotateMix: 1, translateMix: 1, scaleMix: 0.5, shearMix: 0.5, relative: true }];
  p.path = [{ name: "rails", bones: ["pathBone", "pathBone2"], target: "guide", position: 20, spacing: 26, rotateMix: 1, translateMix: 1 }];

  addAnimation(p, "pose", 2);
  keyBone(p, "pose", "hip", "rotate", 0, 0);
  keyBone(p, "pose", "hip", "rotate", 1, 75, [0.25, 0, 0.75, 1]);
  keyBone(p, "pose", "hip", "translate", 0.5, [12, 60]);
  keyBone(p, "pose", "knee", "scale", 1, [1.4, 0.6]);
  keyBone(p, "pose", "foot", "shear", 1, [10, -5]);
  keyBone(p, "pose", "follow", "rotate", 0, -30);
  keyBone(p, "pose", "follow", "rotate", 1.5, 30, "stepped");
  keyBone(p, "pose", "pathBone", "rotate", 0, 0);
  keyBone(p, "pose", "pathBone", "rotate", 1, 20);
  keySlotColor(p, "pose", "body", 0, "ffffffFF");
  keySlotColor(p, "pose", "body", 1, "ff0000ff");
  keySlotAttachment(p, "pose", "limb", 0, "legMesh");
  keySlotAttachment(p, "pose", "limb", 0.5, "legLinked");
  keySlotAttachment(p, "pose", "limb", 1, "legWeighted");
  keySlotAttachment(p, "pose", "limb", 1.5, "legLinkedDeform");
  keyDeform(p, "pose", "limb", "legMesh", 0, [0, 0, 0, 0, 0, 0, 0, 0]);
  keyDeform(p, "pose", "limb", "legMesh", 1, [6, 4, -4, 4, -4, -4, 6, -4]);
  keyDeform(p, "pose", "limb", "legWeighted", 0, [0, 0, 0, 0, 0, 0, 0, 0]);
  keyDeform(p, "pose", "limb", "legWeighted", 1, [8, 2, -2, 2, -2, -2, 8, -2]);
  keyConstraint(p, "pose", "ik", "legIK", 0, { mix: 1, softness: 0.2, bendPositive: true });
  keyConstraint(p, "pose", "ik", "legIK", 1, { mix: 0.4, softness: 0.6, bendPositive: false });
  keyConstraint(p, "pose", "transform", "copy", 1, { rotateMix: 0.8, translateMix: 0.5, scaleMix: 0.25, shearMix: 0.5 });
  keyConstraint(p, "pose", "path", "rails", 1, { position: 40, spacing: 30, rotateMix: 0.7, translateMix: 0.9 });
  keyDrawOrder(p, "pose", 0.75, [{ slot: "guide", offset: -3 }]);
  keyEvent(p, "pose", 1, { name: "step", int: 3, float: 1.5, string: "hit" });
  return p;
}

// A rig whose animation exercises every timeline kind, including slot colour and
// attachment switches driven by stepped keys.
function timelineRig() {
  const p = newProject("timelines");
  p.bones = [];
  addBone(p, { name: "root" });
  addBone(p, { name: "a", parent: "root", length: 50 });
  addBone(p, { name: "b", parent: "a", x: 50, length: 50 });
  p.slots = [];
  addSlot(p, { name: "one", bone: "a", attachment: "r1" });
  addSlot(p, { name: "two", bone: "b", attachment: "r2" });
  setAttachment(p, "one", "r1", { type: "region", width: 20, height: 20 });
  setAttachment(p, "one", "r1b", { type: "region", width: 40, height: 10 });
  setAttachment(p, "two", "r2", { type: "region", width: 15, height: 30, color: "00ff00ff" });
  addAnimation(p, "all", 1);
  keyBone(p, "all", "a", "rotate", 0, 0);
  keyBone(p, "all", "a", "rotate", 1, 45, "stepped");
  keyBone(p, "all", "a", "translate", 0, [0, 0]);
  keyBone(p, "all", "a", "translate", 1, [10, -5]);
  keyBone(p, "all", "b", "scale", 0, [1, 1]);
  keyBone(p, "all", "b", "scale", 1, [2, 0.5], [0.4, 0, 0.6, 1]);
  keyBone(p, "all", "b", "shear", 0, [0, 0]);
  keyBone(p, "all", "b", "shear", 1, [12, -8]);
  keySlotColor(p, "all", "two", 0, "ffffff00");
  keySlotColor(p, "all", "two", 1, "0000ffff");
  keySlotAttachment(p, "all", "one", 0, "r1");
  keySlotAttachment(p, "all", "one", 1, "r1b");
  keyDrawOrder(p, "all", 1, [{ slot: "one", offset: 1 }]);
  keyEvent(p, "all", 0.5, { name: "mid", float: 0.25 });
  return p;
}

// Raw imported JSON: verifies the importer against a hand-written document using
// the 3.8 and 4.1 shapes at once.
const IMPORTED = {
  skeleton: { x: 5, y: 6, width: 100, height: 100, fps: 24 },
  bones: [
    { name: "root" },
    { name: "torso", parent: "root", length: 80, rotation: 90 },
    { name: "arm", parent: "torso", x: 80, length: 60, rotation: -45, scaleX: 1.1, scaleY: 0.9, shearY: 5 },
  ],
  slots: [
    { name: "torso", bone: "torso", attachment: "torsoRegion", color: "ccccccff" },
    { name: "arm", bone: "torso", attachment: "armRegion", blend: "add" },
  ],
  ik: [{ name: "ikt", bones: ["torso", "arm"], target: "root", mix: 0.5, bendPositive: false }],
  skins: [
    {
      name: "default",
      attachments: {
        torso: { torsoRegion: { x: 0, y: 0, width: 60, height: 20, color: "ff00ffff" } },
        arm: {
          armRegion: { width: 40, height: 12 },
          armMesh: { type: "mesh", width: 40, height: 12, uvs: [0, 1, 1, 1, 1, 0, 0, 0], triangles: [0, 1, 2, 2, 3, 0], vertices: [-20, -6, 20, -6, 20, 6, -20, 6] },
        },
      },
    },
    { name: "alt", attachments: { arm: { armRegion: { width: 80, height: 24 } } } },
  ],
  events: [{ name: "ping", int: 1 }],
  animations: {
    mix: {
      bones: { arm: { rotate: [{ time: 0, angle: -45 }, { time: 2, angle: 45 }] } },
      slots: {
        torso: { color: [{ time: 0, color: "ccccccff" }, { time: 1, color: "003366ff", curve: "stepped" }] },
      },
      attachments: { arm: [{ time: 0, name: "armRegion" }, { time: 1.5, name: "armMesh" }] },
      drawOrder: [{ time: 0.5, offsets: [{ slot: "arm", offset: -1 }] }],
      events: [{ time: 1, name: "ping", int: 7 }],
    },
  },
};

// --- sampling ---------------------------------------------------------------

const TIMES = [0, 0.25, 0.5, 0.75, 1, 1.5];

function sample(project, animation) {
  const sk = new Skeleton(project);
  return TIMES.filter((t) => t <= Math.max(0.0001, animationDurationOf(project, animation))).map((time) => {
    const events = sk.applyAnimation(animation, time);
    const bones = sk.order.map((bone) => ({
      name: bone.data.name,
      x: bone.worldX,
      y: bone.worldY,
      a: bone.a,
      b: bone.b,
      c: bone.c,
      d: bone.d,
    }));
    const slots = sk.drawOrderSlots().map((slot) => {
      const geo = sk.attachmentGeometry(slot);
      const entry = { name: slot.data.name, attachment: slot.attachmentName ?? null, type: geo?.type ?? "none", color: slot.color };
      if (geo?.matrix) {
        entry.matrix = [geo.matrix.a, geo.matrix.b, geo.matrix.c, geo.matrix.d, geo.matrix.worldX, geo.matrix.worldY];
        entry.width = geo.width;
        entry.height = geo.height;
      }
      if (geo?.world) entry.world = geo.world;
      if (geo?.uvs) entry.uvs = geo.uvs;
      if (geo?.triangles) entry.triangles = geo.triangles;
      return entry;
    });
    return {
      animation,
      time,
      bones,
      slots,
      drawOrder: sk.drawOrderSlots().map((s) => s.data.name),
      events: (events || []).map((e) => e.name),
    };
  });
}

function animationDurationOf(project, name) {
  const anim = project.animations[name];
  if (!anim) return 0;
  let max = 0;
  const walk = (v) => {
    if (Array.isArray(v)) {
      for (const k of v) if (typeof k?.time === "number") max = Math.max(max, k.time);
    } else if (v && typeof v === "object") {
      for (const x of Object.values(v)) walk(x);
    }
  };
  walk(anim);
  return max;
}

const scenarios = [];
for (const [name, project, animations] of [
  ["rich", richRig(), ["pose"]],
  ["timelines", timelineRig(), ["all"]],
  ["imported", IMPORTED, ["mix"]],
]) {
  console.error(`golden: ${name} covers ${animationDurationOf(project, animations[0]).toFixed(2)}s`);
  const normalized = JSON.parse(exportSkeletonJSON(project));
  scenarios.push({
    name,
    project: normalized,
    samples: animations.flatMap((animation) => sample(project, animation)),
  });
}

const out = {
  generator: "rig2d-rs/tools/golden.mjs",
  reference: "rig2d (JavaScript engine) — verified by rig2d/test/*.test.js",
  tolerance: 1e-6,
  scenarios,
};

mkdirSync(join(root, "testdata"), { recursive: true });
const file = join(root, "testdata", "golden.json");
writeFileSync(file, JSON.stringify(out, null, 1));
const samples = scenarios.reduce((n, s) => n + s.samples.length, 0);
console.log(`wrote ${file}: ${scenarios.length} scenarios, ${samples} samples, ${scenarios.reduce((n, s) => n + s.samples.length * s.samples[0].bones.length, 0)} bone poses`);
