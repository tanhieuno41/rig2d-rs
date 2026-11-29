// rig2d — project data model.
//
// A "project" IS the documented Spine JSON skeleton structure
// (skeleton / bones / slots / ik / transform / path / skins / events / animations)
// plus an `editor` namespace that holds editor-only state (image bitmaps, atlas,
// selection). `editor` is stripped on export, so import/export is a passthrough —
// one data model, no translation layer.

export const SPINE_VERSION = "4.2.43";

export function newProject(name = "skeleton") {
  return {
    skeleton: { spine: SPINE_VERSION, x: 0, y: 0, width: 0, height: 0, fps: 30, images: "./images/" },
    bones: [{ name: "root" }],
    slots: [],
    ik: [],
    transform: [],
    path: [],
    physics: [],
    skins: [{ name: "default", attachments: {} }],
    events: [],
    animations: {},
    editor: { name, images: {}, atlas: null, activeSkin: "default", selection: [] },
  };
}

export const clone = (o) => structuredClone(o);

export function uniqueName(list, base, key = "name") {
  const used = new Set(list.map((x) => x[key]));
  if (!used.has(base)) return base;
  for (let i = 2; ; i++) if (!used.has(base + i)) return base + i;
}

// --- lookups ---------------------------------------------------------------
export const findBone = (p, n) => p.bones.find((b) => b.name === n);
export const findSlot = (p, n) => p.slots.find((s) => s.name === n);
export const findConstraint = (p, kind, n) => (p[kind] || []).find((c) => c.name === n);
export const boneIndex = (p, n) => p.bones.findIndex((b) => b.name === n);
export const slotIndex = (p, n) => p.slots.findIndex((s) => s.name === n);

export function findSkin(p, name) {
  return p.skins.find((s) => s.name === (name ?? p.editor?.activeSkin)) || p.skins[0];
}
export function skinAttachments(p, skinName, slotName) {
  const skin = findSkin(p, skinName);
  return (skin.attachments[slotName] ||= {});
}
export function findAttachment(p, slotName, attName, skinName) {
  return skinAttachments(p, skinName, slotName)[attName] || null;
}

// --- creation / mutation ---------------------------------------------------
export function addBone(p, { name, parent, x = 0, y = 0, rotation = 0, length = 0 } = {}) {
  const bone = { name: uniqueName(p.bones, name || (parent ? parent + "2" : "bone")) };
  if (parent) bone.parent = parent;
  if (x) bone.x = x;
  if (y) bone.y = y;
  if (rotation) bone.rotation = rotation;
  if (length) bone.length = length;
  p.bones.push(bone);
  return bone;
}

export function addSlot(p, { name, bone, attachment } = {}) {
  const slot = { name: uniqueName(p.slots, name || "slot"), bone: bone || p.bones[0].name };
  if (attachment) slot.attachment = attachment;
  p.slots.push(slot);
  return slot;
}

export function addConstraint(p, kind, { name, bones = [], target, ...rest } = {}) {
  const c = { name: uniqueName(p[kind] || (p[kind] = []), name || kind), bones: [...bones], target, ...rest };
  p[kind].push(c);
  return c;
}

export function addAnimation(p, name, duration = 1) {
  const n = uniqueName(Object.keys(p.animations).map((name) => ({ name })), name || "animation");
  p.animations[n] = { duration };
  return n;
}

export function addEvent(p, name) {
  const e = { name: uniqueName(p.events, name || "event") };
  p.events.push(e);
  return e;
}

export function addSkin(p, name) {
  const skin = { name: uniqueName(p.skins, name || "skin"), attachments: {} };
  p.skins.push(skin);
  return skin;
}

// Remove an object and every reference to it: children re-parent, timelines drop,
// draw-order offsets drop, attachments drop.
export function removeObject(p, kind, name) {
  const dropTimeline = (group, key) => {
    for (const anim of Object.values(p.animations)) if (anim[group]) delete anim[group][key];
  };
  if (kind === "bones") {
    const dead = findBone(p, name);
    if (!dead) return;
    for (const b of p.bones) if (b.parent === name) b.parent = dead.parent;
    for (const s of p.slots) if (s.bone === name) s.bone = dead.parent || p.bones[0]?.name;
    p.bones = p.bones.filter((b) => b !== dead);
    dropTimeline("bones", name);
    for (const k of ["ik", "transform", "path", "physics"]) {
      for (const c of p[k] || []) {
        c.bones = (c.bones || []).filter((n) => n !== name);
        if (c.target === name) c.target = undefined;
      }
      p[k] = (p[k] || []).filter((c) => c.bones.length || c.type === "physics");
      dropTimeline(k, name);
    }
    for (const s of p.slots) dropDeform(p, s.name, name);
  } else if (kind === "slots") {
    p.slots = p.slots.filter((s) => s.name !== name);
    dropTimeline("slots", name);
    dropTimeline("deform", name);
    dropTimeline("attachments", name);
    for (const anim of Object.values(p.animations))
      for (const k of anim.drawOrder || []) k.offsets = (k.offsets || []).filter((o) => o.slot !== name);
    for (const skin of p.skins) delete skin.attachments[name];
  } else if (kind === "skins") {
    p.skins = p.skins.filter((s) => s.name !== name || s.name === "default");
  } else if (kind === "events") {
    p.events = p.events.filter((e) => e.name !== name);
  } else {
    p[kind] = (p[kind] || []).filter((c) => c.name !== name);
    dropTimeline(kind, name);
  }
}

function dropDeform(p, slotName, attName) {
  for (const anim of Object.values(p.animations)) {
    if (anim.deform?.[slotName]) delete anim.deform[slotName][attName];
  }
}

export function setAttachment(p, slotName, attName, att, skinName) {
  skinAttachments(p, skinName, slotName)[attName] = att;
  return att;
}

export function removeAttachment(p, slotName, attName, skinName) {
  delete skinAttachments(p, skinName, slotName)[attName];
  for (const s of p.slots) if (s.attachment === attName) delete s.attachment;
  dropDeform(p, slotName, attName);
}

export function renameObject(p, kind, from, to) {
  to = to.trim();
  if (!to || to === from) return from;
  if (kind === "bones") {
    if (findBone(p, to)) return from;
    const b = findBone(p, from);
    if (!b) return from;
    b.name = to;
    for (const o of p.bones) if (o.parent === from) o.parent = to;
    for (const s of p.slots) if (s.bone === from) s.bone = to;
    for (const k of ["ik", "transform", "path", "physics"])
      for (const c of p[k] || []) {
        c.bones = (c.bones || []).map((n) => (n === from ? to : n));
        if (c.target === from) c.target = to;
      }
    renameTimelineGroup(p, "bones", from, to);
  } else if (kind === "slots") {
    if (findSlot(p, to)) return from;
    const s = findSlot(p, from);
    if (!s) return from;
    s.name = to;
    for (const skin of p.skins) if (skin.attachments[from]) skin.attachments[to] = skin.attachments[from], delete skin.attachments[from];
    renameTimelineGroup(p, "slots", from, to);
    renameTimelineGroup(p, "deform", from, to);
    renameTimelineGroup(p, "attachments", from, to);
    for (const anim of Object.values(p.animations))
      for (const k of anim.drawOrder || []) for (const o of k.offsets || []) if (o.slot === from) o.slot = to;
  } else if (kind === "animations") {
    if (p.animations[to]) return from;
    p.animations[to] = p.animations[from];
    delete p.animations[from];
  } else if (kind === "skins") {
    const s = findSkin(p, from);
    if (s && !p.skins.some((o) => o.name === to)) s.name = to;
  } else {
    const c = findConstraint(p, kind, from);
    if (c && !findConstraint(p, kind, to)) c.name = to;
    renameTimelineGroup(p, kind, from, to);
  }
  return to;
}

function renameTimelineGroup(p, group, from, to) {
  for (const anim of Object.values(p.animations)) {
    if (!anim[group]?.[from]) continue;
    anim[group][to] = anim[group][from];
    delete anim[group][from];
  }
}

// --- keying (writer side; sampling lives in runtime.js) --------------------
export const AXIS = { rotate: ["angle"], translate: ["x", "y"], scale: ["x", "y"], shear: ["x", "y"] };

export const quantize = (time, fps) => Math.round(time * fps) / fps;

function insertKey(keys, time, props, value, curve, fps) {
  time = quantize(Math.max(0, time), fps);
  let k = keys.find((k) => Math.abs(k.time - time) < 1e-6);
  if (!k) {
    k = { time };
    keys.push(k);
    keys.sort((a, b) => a.time - b.time);
  }
  props.forEach((pr, i) => (k[pr] = Array.isArray(value) ? value[i] : value));
  setCurve(k, curve);
  return k;
}

export function setCurve(key, curve) {
  if (curve === undefined) return;
  const linear = curve === "linear" || (Array.isArray(curve) && curve.join() === "0,0,1,1");
  if (linear) delete key.curve;
  else key.curve = curve;
}

export function animGroup(anim, group, name) {
  const g = (anim[group] ||= {});
  return (g[name] ||= {});
}

export function keyBone(p, animName, boneName, prop, time, value, curve) {
  const anim = p.animations[animName];
  if (!anim) return;
  const tl = animGroup(anim, "bones", boneName);
  insertKey((tl[prop] ||= []), time, AXIS[prop], value, curve, animFps(p));
}

// 4.1+ format: animations.<name>.attachments.<slot> = [{time, name}]
export function keySlotAttachment(p, animName, slotName, time, name) {
  const anim = p.animations[animName];
  if (!anim) return;
  const group = (anim.attachments ||= {});
  insertKey((group[slotName] ||= []), time, ["name"], name ?? null, "stepped", animFps(p));
}

export function keySlotColor(p, animName, slotName, time, color, dark, curve) {
  const anim = p.animations[animName];
  if (!anim) return;
  const tl = animGroup(anim, "slots", slotName);
  const props = dark ? ["light", "dark"] : ["color"];
  insertKey((tl[props[0]] ||= []), time, props, dark ? [color, dark] : color, curve, animFps(p));
}

// Spine JSON stores drawOrder as a flat keyframe array on the animation itself.
export function keyDrawOrder(p, animName, time, offsets) {
  const anim = p.animations[animName];
  if (!anim) return;
  insertKey((anim.drawOrder ||= []), time, ["offsets"], [offsets], "stepped", animFps(p));
}

export function keyDeform(p, animName, slotName, attName, time, offset, curve) {
  const anim = p.animations[animName];
  if (!anim) return;
  const tl = animGroup(anim, "deform", slotName);
  insertKey((tl[attName] ||= []), time, ["offset"], [offset], curve, animFps(p));
}

export function keyConstraint(p, animName, kind, name, time, props, curve) {
  const anim = p.animations[animName];
  if (!anim) return;
  const tl = animGroup(anim, kind, name);
  const tls = tl.timeline || (tl.timeline = []);
  insertKey(tls, time, Object.keys(props), Object.values(props), curve, animFps(p));
}

export function keyEvent(p, animName, time, event) {
  const anim = p.animations[animName];
  if (!anim) return;
  insertKey((anim.events ||= []), time, ["name"], event.name, "stepped", animFps(p));
  const k = anim.events.find((k) => Math.abs(k.time - quantize(time, animFps(p))) < 1e-6);
  for (const f of ["int", "float", "string", "volume", "balance"]) delete k[f];
  Object.assign(k, event);
}

export function deleteKey(keys, time) {
  const i = keys.findIndex((k) => Math.abs(k.time - time) < 1e-6);
  if (i >= 0) keys.splice(i, 1);
}

export function moveKey(keys, from, to, fps) {
  const k = keys.find((k) => Math.abs(k.time - from) < 1e-6);
  if (!k) return;
  keys.splice(keys.indexOf(k), 1);
  insertKey(keys, to, Object.keys(k).filter((f) => f !== "time" && f !== "curve"), Object.keys(k).filter((f) => f !== "time" && f !== "curve").map((f) => k[f]), k.curve, fps);
}

export const animFps = (p) => p.skeleton?.fps || 30;

// All timelines of an animation, flattened for the dopesheet/graph views.
export function animationChannels(anim, fps = 30) {
  const out = [];
  const push = (label, kind, keys, props) => {
    if (keys?.length) out.push({ label, kind, keys, props, duration: (keys[keys.length - 1]?.time || 0) * fps });
  };
  for (const [bone, tl] of Object.entries(anim.bones || {}))
    for (const prop of ["rotate", "translate", "scale", "shear"]) push(`${bone} · ${prop}`, "bones", tl[prop], AXIS[prop]);
  for (const [slot, tl] of Object.entries(anim.slots || {})) {
    push(`${slot} · color`, "slots", tl.color || tl.rgba, ["color"]);
    push(`${slot} · twoColor`, "slots", tl.light || tl.rgb2 || tl.twoColor, ["light", "dark"]);
  }
  for (const [slot, keys] of Object.entries(anim.attachments || {})) push(`${slot} · attachment`, "slots", keys, ["name"]);
  for (const [kind, group] of [["ik", "ik"], ["transform", "transform"], ["path", "path"], ["physics", "physics"]])
    for (const [name, tl] of Object.entries(anim[kind] || {})) push(`${name} · ${kind}`, kind, tl.timeline, Object.keys(tl.timeline?.[0] || {}).filter((f) => f !== "time" && f !== "curve"));
  for (const [slot, group] of Object.entries(anim.deform || {}))
    for (const [att, keys] of Object.entries(group)) push(`${slot}/${att} · deform`, "deform", keys, ["offset"]);
  push("draw order", "drawOrder", anim.drawOrder, ["offsets"]);
  push("events", "events", anim.events, ["name"]);
  return out;
}
