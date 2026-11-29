// rig2d — editor operations, DOM-free so they can be unit tested in node.
// The demo rig, keying from the live pose, weights binding/painting, mesh creation.
import { newProject, addBone, addAnimation, keyBone, keySlotAttachment, keySlotColor, keyConstraint, uniqueName, findBone, skinAttachments } from "./model.js";
import { clamp, formatColor } from "./runtime.js";

// --- demo rig --------------------------------------------------------------
// A small biped so the editor is usable (and verifiable) with no assets at all.
export function demoRig() {
  const p = newProject("demo");
  const bone = (name, parent, x, y, rotation, length) => addBone(p, { name, parent, x, y, rotation, length });
  bone("root", null, 0, 0, 0, 0);
  bone("hip", "root", 0, 120, 90, 24);
  bone("torso", "hip", 24, 0, 0, 90);
  bone("head", "torso", 90, 0, 0, 46);
  bone("armFront", "torso", 70, 0, -20, 62);
  bone("forearmFront", "armFront", 62, 0, 0, 56);
  bone("armBack", "torso", 70, -14, 190, 62);
  bone("forearmBack", "armBack", 62, 0, 0, 56);
  bone("legFront", "hip", 0, 0, -95, 90);
  bone("shinFront", "legFront", 90, 0, 0, 88);
  bone("legBack", "hip", 0, -10, -105, 90);
  bone("shinBack", "legBack", 90, 0, 0, 88);

  const skin = p.skins[0];
  const limb = (name, boneName, w, h, color, y = 0) => {
    p.slots.push({ name, bone: boneName, attachment: name });
    skinAttachments(p, "default", name)[name] = { type: "region", width: w, height: h, y, color };
  };
  limb("legBack", "legBack", 26, 90, "4a5568ff");
  limb("shinBack", "shinBack", 22, 88, "4a5568ff");
  limb("armBack", "armBack", 20, 62, "5a6b8cff");
  limb("forearmBack", "forearmBack", 18, 56, "6b7fa3ff");
  limb("torso", "torso", 54, 90, "8fa1c7ff");
  limb("hipSl", "hip", 40, 26, "74809bff");
  limb("head", "head", 52, 46, "cbd5e1ff");
  limb("armFront", "armFront", 20, 62, "8fa1c7ff");
  limb("forearmFront", "forearmFront", 18, 56, "a9b8d8ff");
  limb("legFront", "legFront", 26, 90, "64748bff");
  limb("shinFront", "shinFront", 22, 88, "64748bff");

  addAnimation(p, "idle", 2);
  addAnimation(p, "wave", 1.5);
  addAnimation(p, "walk", 1);
  const fps = p.skeleton.fps;
  for (const [anim, frames] of [["idle", [[0, 0], [1, 3], [2, 0]]], ["wave", [[0, 0], [0.5, 12], [1, -6], [1.5, 0]]]])
    for (const [t, deg] of frames) {
      keyBone(p, anim, "torso", "rotate", t, deg, [0.4, 0, 0.6, 1]);
      keyBone(p, anim, "armFront", "rotate", t, -deg * 1.5 - 20, [0.4, 0, 0.6, 1]);
      keyBone(p, anim, "armBack", "rotate", t, deg * 1.5 + 190, [0.4, 0, 0.6, 1]);
    }
  for (const [t, deg] of [[0, 0], [0.25, 22], [0.5, 0], [0.75, -22], [1, 0]]) {
    keyBone(p, "walk", "legFront", "rotate", t, -95 + deg);
    keyBone(p, "walk", "legBack", "rotate", t, -105 - deg);
    keyBone(p, "walk", "shinFront", "rotate", t, Math.max(0, -deg));
    keyBone(p, "walk", "shinBack", "rotate", t, Math.max(0, deg));
    keyBone(p, "walk", "hip", "translate", t, [Math.sin((t * Math.PI * 2) / 1) * 2, 120 + Math.abs(deg) * 0.4]);
  }
  keySlotColor(p, "idle", "head", 0, "cbd5e1ff");
  keySlotColor(p, "idle", "head", 1, "ffd7c2ff");
  keySlotColor(p, "idle", "head", 2, "cbd5e1ff");
  return p;
}

// --- keying ----------------------------------------------------------------
// Key the live pose of the given targets into an animation. channels: subset of
// ["rotate","translate","scale","shear"] — defaults to Spine's "key edited" set.
export function keyPose(project, animName, sk, time, { bones = [], slots = [], constraints = [] }, curve = "linear") {
  const anim = project.animations[animName];
  if (!anim) return 0;
  let n = 0;
  for (const name of bones) {
    const bone = sk.boneByName.get(name);
    if (!bone) continue;
    keyBone(project, animName, name, "rotate", time, round(bone.rotation), curve);
    keyBone(project, animName, name, "translate", time, [round(bone.x), round(bone.y)], curve);
    keyBone(project, animName, name, "scale", time, [round(bone.scaleX, 3), round(bone.scaleY, 3)], curve);
    keyBone(project, animName, name, "shear", time, [round(bone.shearX), round(bone.shearY)], curve);
    n += 4;
  }
  for (const name of slots) {
    const slot = sk.slotByName.get(name);
    if (!slot) continue;
    keySlotAttachment(project, animName, name, time, slot.attachmentName);
    keySlotColor(project, animName, name, time, formatColor(slot.color), slot.dark ? formatColor(slot.dark) : undefined, curve);
    n += 2;
  }
  for (const [kind, name] of constraints) {
    const c = sk.constraints.find((c) => c.kind === kind && c.data.name === name);
    if (!c) continue;
    if (kind === "ik") keyConstraint(project, animName, kind, name, time, { mix: c.live.mix ?? c.data.mix ?? 1, softness: c.live.softness ?? c.data.softness ?? 0, bendPositive: c.live.bendPositive ?? c.data.bendPositive !== false }, curve);
    else if (kind === "transform") keyConstraint(project, animName, kind, name, time, { rotateMix: c.live.rotateMix ?? c.data.rotateMix ?? 0, translateMix: c.live.translateMix ?? c.data.translateMix ?? 0, scaleMix: c.live.scaleMix ?? c.data.scaleMix ?? 0, shearMix: c.live.shearMix ?? c.data.shearMix ?? 0 }, curve);
    else keyConstraint(project, animName, kind, name, time, { position: c.live.position ?? c.data.position ?? 0, spacing: c.live.spacing ?? c.data.spacing ?? 0, rotateMix: c.live.rotateMix ?? c.data.rotateMix ?? 1, translateMix: c.live.translateMix ?? c.data.translateMix ?? 1 }, curve);
    n++;
  }
  return n;
}

const round = (v, p = 4) => {
  const f = 10 ** p;
  return Math.round(v * f) / f;
};

// --- curve shaping (graph view) --------------------------------------------
// Rewrites every segment curve of one property. "auto" fits Catmull-Rom style
// tangents through the neighbouring keys, which is what Spine's Auto handle does.
export function curveMode(keys, prop, mode) {
  const ks = keys.filter((k) => typeof k[prop] === "number");
  for (let i = 0; i < ks.length - 1; i++) {
    const k0 = ks[i];
    const k1 = ks[i + 1];
    if (mode === "stepped") {
      k0.curve = "stepped";
      continue;
    }
    if (mode === "linear") {
      delete k0.curve;
      continue;
    }
    const dt = k1.time - k0.time;
    const dv = k1[prop] - k0[prop];
    if (mode === "flat" || Math.abs(dv) < 1e-9 || dt <= 0) {
      k0.curve = [round(1 / 3), 0, round(2 / 3), 0];
      continue;
    }
    const prev = ks[i - 1];
    const next = ks[i + 2];
    const slope0 = prev ? (k1[prop] - prev[prop]) / (k1.time - prev.time) : dv / dt;
    const slope1 = next ? (next[prop] - k0[prop]) / (next.time - k0.time) : dv / dt;
    k0.curve = [round(1 / 3), round(clamp((slope0 * dt) / (3 * dv), -4, 4)), round(2 / 3), round(1 - clamp((slope1 * dt) / (3 * dv), -4, 4))];
  }
  return ks.length - 1;
}

// --- mesh creation / binding ----------------------------------------------
// Region -> mesh, baking the region transform into the vertices.
export function regionToMesh(att) {
  const w = att.width || 64, h = att.height || 64;
  const rad = ((att.rotation || 0) * Math.PI) / 180;
  const cos = Math.cos(rad), sin = Math.sin(rad);
  const sx = att.scaleX ?? 1, sy = att.scaleY ?? 1;
  const ox = att.x || 0, oy = att.y || 0;
  const vertices = [];
  for (const [u, v] of [[-w / 2, -h / 2], [w / 2, -h / 2], [w / 2, h / 2], [-w / 2, h / 2]]) {
    const lx = u * sx, ly = v * sy;
    vertices.push(round(ox + lx * cos - ly * sin), round(oy + lx * sin + ly * cos));
  }
  const out = {
    type: "mesh",
    width: w,
    height: h,
    uvs: att.uvs || [0, 1, 1, 1, 1, 0, 0, 0],
    triangles: att.triangles || [0, 1, 2, 2, 3, 0],
    vertices,
  };
  for (const k of ["x", "y", "rotation", "scaleX", "scaleY"]) delete att[k];
  return Object.assign(att, out);
}

// Mesh -> weighted mesh with distance-falloff weights to the nearest bones.
export function autoBind(sk, slot, att, { maxBones = 3, curve = 2 } = {}) {
  if (!att.triangles || !att.vertices) return 0;
  const world = sk.meshWorldVertices(slot, att);
  const boneNames = sk.order.map((b) => b.data.name);
  const groups = [];
  for (let v = 0; v < world.length; v += 2) {
    const scores = [];
    for (const bone of sk.order) {
      if (!bone.length) continue;
      const d = segmentDistance(world[v], world[v + 1], bone) || 1e-3;
      scores.push({ bone, score: 1 / d ** curve });
    }
    scores.sort((a, b) => b.score - a.score);
    const top = scores.slice(0, maxBones);
    const total = top.reduce((a, s) => a + s.score, 0) || 1;
    const refs = [];
    for (const { bone, score } of top) {
      const w = score / total;
      if (w < 0.01) continue;
      const [lx, ly] = worldToBone(bone, world[v], world[v + 1]);
      refs.push({ bone: bone.data.name, x: round(lx), y: round(ly), weight: round(w, 5) });
    }
    if (!refs.length) {
      const b = scores[0].bone;
      const [lx, ly] = worldToBone(b, world[v], world[v + 1]);
      refs.push({ bone: b.data.name, x: round(lx), y: round(ly), weight: 1 });
    }
    // normalise after the 0.01 cut
    const sum = refs.reduce((a, r) => a + r.weight, 0);
    for (const r of refs) r.weight = round(r.weight / sum, 5);
    groups.push(refs);
  }
  const bones = [...new Set(groups.flat().map((r) => r.bone))];
  const flat = [];
  for (const refs of groups) {
    flat.push(refs.length);
    for (const r of refs) flat.push(bones.indexOf(r.bone), r.x, r.y, r.weight);
  }
  att.type = "weightedmesh";
  att.bones = bones;
  att.vertices = flat;
  return groups.length;
}

// Weights brush. mode: add | replace | remove. Mutates the weighted mesh in place.
export function paintWeights(sk, slot, att, wx, wy, brush, last) {
  if (!att || (att.type !== "weightedmesh" && att.type !== "weightedlinkedmesh")) return 0;
  const boneName = brush.bone;
  if (!boneName) return 0;
  const world = sk.meshWorldVertices(slot, att);
  const groups = parseWeightGroups(att);
  const radius = brush.radius || 24;
  let touched = 0;
  for (let v = 0; v < groups.length; v++) {
    const vx = world[v * 2], vy = world[v * 2 + 1];
    const d = distanceToSegment(wx, wy, vx, vy, last?.[0] ?? wx, last?.[1] ?? wy);
    if (d > radius) continue;
    const falloff = 1 - d / radius;
    const refs = groups[v];
    const existing = refs.find((r) => r.bone === boneName);
    if (brush.mode === "remove") {
      if (existing) existing.weight = round(Math.max(0, existing.weight - falloff * brush.strength), 5);
    } else if (brush.mode === "replace") {
      for (const r of refs) r.weight = 0;
      setRef(refs, boneName, sk, vx, vy, falloff * brush.strength);
    } else {
      const w = Math.min(1, (existing?.weight || 0) + falloff * brush.strength);
      setRef(refs, boneName, sk, vx, vy, w);
    }
    prune(refs);
    touched++;
  }
  if (touched) writeWeightGroups(att, groups);
  return touched;
}

function setRef(refs, boneName, sk, wx, wy, weight) {
  const bone = sk.boneByName.get(boneName);
  const [x, y] = worldToBone(bone, wx, wy);
  const existing = refs.find((r) => r.bone === boneName);
  if (existing) existing.weight = round(clamp(weight, 0, 1), 5);
  else refs.push({ bone: boneName, x: round(x), y: round(y), weight: round(clamp(weight, 0, 1), 5) });
}

function prune(refs) {
  for (let i = refs.length - 1; i >= 0; i--) if (refs[i].weight <= 0.001) refs.splice(i, 1);
  if (!refs.length) return;
  if (refs.length > 4) {
    refs.sort((a, b) => b.weight - a.weight);
    refs.length = 4;
  }
  let sum = refs.reduce((a, r) => a + r.weight, 0);
  if (sum > 1) for (const r of refs) r.weight = round(r.weight / sum, 5);
  else {
    // normalise up to 1 so the vertex does not shrink
    const top = refs.reduce((a, r) => (r.weight > a.weight ? r : a), refs[0]);
    top.weight = round(top.weight + (1 - sum), 5);
  }
}

export function parseWeightGroups(att) {
  const flat = att.vertices || [];
  const names = att.bones || [];
  const groups = [];
  let i = 0;
  while (i < flat.length) {
    const n = flat[i++];
    const refs = [];
    for (let j = 0; j < n; j++) {
      const index = flat[i++], x = flat[i++], y = flat[i++], weight = flat[i++];
      refs.push({ index, bone: names[index], x, y, weight });
    }
    groups.push(refs);
  }
  return groups;
}

export function writeWeightGroups(att, groups) {
  const bones = [];
  for (const refs of groups)
    for (const r of refs) {
      if (typeof r.bone === "string") {
        if (!bones.includes(r.bone)) bones.push(r.bone);
      }
    }
  const known = att.bones || [];
  for (const name of known) if (!bones.includes(name)) bones.push(name);
  att.bones = bones;
  const flat = [];
  for (const refs of groups) {
    const live = refs.filter((r) => r.weight > 0.001);
    const use = live.length ? live : refs.slice(0, 1);
    flat.push(use.length);
    for (const r of use) {
      const name = typeof r.bone === "string" ? r.bone : known[r.index] ?? known[0];
      const index = bones.indexOf(name);
      flat.push(index < 0 ? 0 : index, r.x, r.y, r.weight);
    }
  }
  att.vertices = flat;
}

function worldToBone(bone, wx, wy) {
  if (!bone) return [wx, wy];
  const det = bone.a * bone.d - bone.b * bone.c || 1e-9;
  const dx = wx - bone.worldX, dy = wy - bone.worldY;
  return [(dx * bone.d - dy * bone.b) / det, (dy * bone.a - dx * bone.c) / det];
}

function segmentDistance(x, y, bone) {
  const x2 = bone.worldX + bone.a * bone.length;
  const y2 = bone.worldY + bone.c * bone.length;
  return distanceToSegment(x, y, bone.worldX, bone.worldY, x2, y2);
}

function distanceToSegment(px, py, x1, y1, x2, y2) {
  const dx = x2 - x1, dy = y2 - y1;
  const len = dx * dx + dy * dy;
  const t = len ? clamp(((px - x1) * dx + (py - y1) * dy) / len, 0, 1) : 0;
  return Math.hypot(px - (x1 + t * dx), py - (y1 + t * dy));
}

// --- mesh editing ----------------------------------------------------------
// Editing operates on unweighted meshes only: a weighted vertex has no single
// position to drag (its position is the bone-blended result), which is why Spine
// makes you unbind or use the deformed view first.
export const meshEditable = (att) => !!att?.vertices && !att.type?.startsWith("weighted");

export function meshVertexAt(sk, slot, att, wx, wy, radius) {
  if (!meshEditable(att)) return -1;
  const world = sk.meshWorldVertices(slot, att);
  let best = -1, bestD = radius;
  for (let i = 0; i < world.length; i += 2) {
    const d = Math.hypot(world[i] - wx, world[i + 1] - wy);
    if (d <= bestD) {
      bestD = d;
      best = i / 2;
    }
  }
  return best;
}

export function moveMeshVertex(sk, slot, att, index, wx, wy) {
  if (!meshEditable(att) || index < 0 || index >= att.vertices.length / 2) return false;
  const [lx, ly] = worldToBone(slot.bone, wx, wy);
  att.vertices[index * 2] = round(lx);
  att.vertices[index * 2 + 1] = round(ly);
  return true;
}

// New vertex gets the UV of its position inside the nearest triangle, so the
// texture keeps looking right while the mesh is re-shaped.
export function addMeshVertex(sk, slot, att, wx, wy) {
  if (!meshEditable(att)) return -1;
  const [lx, ly] = worldToBone(slot.bone, wx, wy);
  const index = att.vertices.length / 2;
  att.vertices.push(round(lx), round(ly));
  const uv = att.triangles ? barycentricUV(att, lx, ly) : [0.5, 0.5];
  att.uvs = (att.uvs || []).concat(uv.map((v) => round(v, 5)));
  return index;
}

export function deleteMeshVertex(att, index) {
  if (!meshEditable(att) || index < 0 || index >= att.vertices.length / 2) return false;
  att.vertices.splice(index * 2, 2);
  att.uvs?.splice(index * 2, 2);
  if (att.triangles) {
    const out = [];
    for (let i = 0; i < att.triangles.length; i += 3) {
      const t = [att.triangles[i], att.triangles[i + 1], att.triangles[i + 2]];
      if (t.includes(index)) continue;
      out.push(...t.map((v) => (v > index ? v - 1 : v)));
    }
    att.triangles = out;
    att.hull = att.hull ? remapIndices(att.hull, index) : att.hull;
  }
  return true;
}

const remapIndices = (list, removed) => list.filter((i) => i !== removed).map((i) => (i > removed ? i - 1 : i));

export function barycentricUV(att, x, y) {
  const vs = att.vertices, uv = att.uvs || [];
  for (let t = 0; t < (att.triangles?.length || 0); t += 3) {
    const [i0, i1, i2] = [att.triangles[t], att.triangles[t + 1], att.triangles[t + 2]];
    const x0 = vs[i0 * 2], y0 = vs[i0 * 2 + 1];
    const x1 = vs[i1 * 2], y1 = vs[i1 * 2 + 1];
    const x2 = vs[i2 * 2], y2 = vs[i2 * 2 + 1];
    const den = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
    if (!den) continue;
    const a = ((y1 - y2) * (x - x2) + (x2 - x1) * (y - y2)) / den;
    const b = ((y2 - y0) * (x - x2) + (x0 - x2) * (y - y2)) / den;
    const c = 1 - a - b;
    if (a < -1e-6 || b < -1e-6 || c < -1e-6) continue;
    if (!uv.length) return [0.5, 0.5];
    return [a * uv[i0 * 2] + b * uv[i1 * 2] + c * uv[i2 * 2], a * uv[i0 * 2 + 1] + b * uv[i1 * 2 + 1] + c * uv[i2 * 2 + 1]];
  }
  return [0.5, 0.5];
}

// Ear clipping over the hull (or the vertex order when no hull is recorded).
export function triangulateMesh(att) {
  if (!att?.vertices || att.vertices.length < 6) return 0;
  const count = att.vertices.length / 2;
  const order = (att.hull?.length ? att.hull : [...Array(count).keys()]).filter((i) => i < count);
  const points = [];
  for (const i of order) points.push(att.vertices[i * 2], att.vertices[i * 2 + 1]);
  const tris = triangulatePolygon(points).map((i) => order[i]);
  att.triangles = tris;
  att.hull = order;
  return tris.length / 3;
}

export function triangulatePolygon(points) {
  const n = points.length / 2;
  if (n < 3) return [];
  const idx = [...Array(n).keys()];
  if (signedArea(points, idx) < 0) idx.reverse();
  const out = [];
  let guard = n * n;
  while (idx.length > 3 && guard-- > 0) {
    let clipped = false;
    for (let i = 0; i < idx.length; i++) {
      const a = idx[(i + idx.length - 1) % idx.length];
      const b = idx[i];
      const c = idx[(i + 1) % idx.length];
      if (!isEar(points, idx, a, b, c)) continue;
      out.push(a, b, c);
      idx.splice(i, 1);
      clipped = true;
      break;
    }
    if (!clipped) return out; // non-simple polygon: keep what we managed to clip
  }
  if (idx.length === 3) out.push(idx[0], idx[1], idx[2]);
  return out;
}

function signedArea(points, idx) {
  let sum = 0;
  for (let i = 0; i < idx.length; i++) {
    const [x1, y1] = [points[idx[i] * 2], points[idx[i] * 2 + 1]];
    const j = (i + 1) % idx.length;
    const [x2, y2] = [points[idx[j] * 2], points[idx[j] * 2 + 1]];
    sum += x1 * y2 - x2 * y1;
  }
  return sum / 2;
}

function isEar(points, idx, a, b, c) {
  const [ax, ay] = [points[a * 2], points[a * 2 + 1]];
  const [bx, by] = [points[b * 2], points[b * 2 + 1]];
  const [cx, cy] = [points[c * 2], points[c * 2 + 1]];
  const cross = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
  if (cross <= 0) return false;
  for (const i of idx) {
    if (i === a || i === b || i === c) continue;
    if (pointInTriangle(points[i * 2], points[i * 2 + 1], ax, ay, bx, by, cx, cy)) return false;
  }
  return true;
}

function pointInTriangle(px, py, ax, ay, bx, by, cx, cy) {
  const d1 = (px - bx) * (ay - by) - (ax - bx) * (py - by);
  const d2 = (px - cx) * (by - cy) - (bx - cx) * (py - cy);
  const d3 = (px - ax) * (cy - ay) - (cx - ax) * (py - ay);
  const neg = d1 < 0 || d2 < 0 || d3 < 0;
  const pos = d1 > 0 || d2 > 0 || d3 > 0;
  return !(neg && pos);
}

// Per-vertex weight of one bone, for the weights overlay.
export function vertexWeights(sk, slot, att, boneName) {
  return parseWeightGroups(att).map((refs) => refs.find((r) => r.bone === boneName)?.weight || 0);
}

// --- structural edits ------------------------------------------------------
export function moveDrawOrder(project, slotName, delta) {
  const i = project.slots.findIndex((s) => s.name === slotName);
  if (i < 0) return false;
  const j = clamp(i + delta, 0, project.slots.length - 1);
  if (i === j) return false;
  const [slot] = project.slots.splice(i, 1);
  project.slots.splice(j, 0, slot);
  return true;
}

export function duplicateObject(project, kind, name) {
  if (kind === "bones") {
    const src = findBone(project, name);
    if (!src) return null;
    const copy = { ...src, name: uniqueName(project.bones, name + "2") };
    project.bones.push(copy);
    return copy.name;
  }
  if (kind === "slots") {
    const i = project.slots.findIndex((s) => s.name === name);
    if (i < 0) return null;
    const copy = { ...project.slots[i], name: uniqueName(project.slots, name + "2") };
    project.slots.splice(i + 1, 0, copy);
    for (const skin of project.skins) if (skin.attachments[name]) skin.attachments[copy.name] = structuredClone(skin.attachments[name]);
    return copy.name;
  }
  if (kind === "animations") {
    if (!project.animations[name]) return null;
    const copyName = uniqueName(Object.keys(project.animations).map((name) => ({ name })), name + "2");
    project.animations[copyName] = structuredClone(project.animations[name]);
    return copyName;
  }
  return null;
}

export function meshStats(project) {
  let slots = 0, verts = 0, tris = 0, weighted = 0;
  for (const skin of project.skins)
    for (const slot of Object.values(skin.attachments))
      for (const att of Object.values(slot)) {
        slots++;
        if (att.triangles) {
          tris += att.triangles.length / 3;
          verts += att.type?.startsWith("weighted") ? parseWeightGroups(att).length : (att.vertices?.length || 0) / 2;
          if (att.type?.startsWith("weighted")) weighted++;
        }
      }
  return { bones: project.bones.length, slots: project.slots.length, animations: Object.keys(project.animations).length, attachments: slots, vertices: verts, triangles: tris, weighted };
}
