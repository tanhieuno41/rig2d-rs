// rig2d — runtime: pose evaluation, constraint solving, attachment geometry.
// Pure math, no DOM: the same module drives the viewport, the preview and the node self-check.
//
// ponytail: the constraint solvers are behavioural approximations of the documented feature set.
// The exact Spine IK softness/compress/stretch math is unknown (docs/rea-findings.md §4); what is
// implemented here is the standard law-of-cosines 2-bone solve plus mix blending. Upgrading means
// touching applyIk / applyTransform / applyPath only.

const RAD = Math.PI / 180;
const DEG = 180 / Math.PI;
export const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
export const lerp = (a, b, t) => a + (b - a) * t;
export const shortest = (rad) => {
  while (rad > Math.PI) rad -= 2 * Math.PI;
  while (rad < -Math.PI) rad += 2 * Math.PI;
  return rad;
};
// Fold degrees into (-180, 180], the way the reference does before an IK correction.
export const wrap180 = (deg) => {
  if (deg > 180) deg -= 360;
  else if (deg < -180) deg += 360;
  return deg;
};
export const atan2Deg = (y, x) => Math.atan2(y, x) / DEG;
export const wrapPi = (r) => {
  while (r > Math.PI) r -= 2 * Math.PI;
  while (r < -Math.PI) r += 2 * Math.PI;
  return r;
};

// --- colour ----------------------------------------------------------------
// Accepts "rrggbbaa" / "rrggbb" hex, ["ff0000ff", ...], or [r,g,b,a] floats.
export function parseColor(v) {
  if (!v) return [1, 1, 1, 1];
  if (Array.isArray(v)) return [hexToFloat(v[0]), hexToFloat(v[1]), hexToFloat(v[2]), v[3] === undefined ? 1 : hexToFloat(v[3])];
  if (typeof v === "string") {
    const h = v.replace("#", "");
    return [hexToFloat(h.slice(0, 2)), hexToFloat(h.slice(2, 4)), hexToFloat(h.slice(4, 6)), h.length >= 8 ? hexToFloat(h.slice(6, 8)) : 1];
  }
  return [1, 1, 1, 1];
}
function hexToFloat(x) {
  if (typeof x === "number") return x;
  if (x === undefined || x === null) return 1;
  const n = parseInt(String(x).replace("#", "").slice(0, 2), 16);
  return Number.isFinite(n) ? n / 255 : 1;
}
export const formatColor = (c) =>
  c.map((x) => Math.round(clamp(x, 0, 1) * 255).toString(16).padStart(2, "0")).join("");
export const cssColor = (c, mul = 1) =>
  `rgba(${Math.round(clamp(c[0] * mul, 0, 1) * 255)},${Math.round(clamp(c[1] * mul, 0, 1) * 255)},${Math.round(clamp(c[2] * mul, 0, 1) * 255)},${clamp(c[3], 0, 1)})`;

// --- matrix helpers --------------------------------------------------------
export const inversePoint = (m, x, y) => {
  const det = m.a * m.d - m.b * m.c || 1e-9;
  const dx = x - m.worldX;
  const dy = y - m.worldY;
  return [(dx * m.d - dy * m.b) / det, (dy * m.a - dx * m.c) / det];
};

// --- curve / keyframe sampling --------------------------------------------

/** Evaluate a cubic bezier whose handles live in time/value space.
 *
 * The file stores `[cx1, cy1, cx2, cy2]` as absolute coordinates, not normalised
 * handles: a rotate key from -32.82 to -70.59 carries cy1 = -42.69. The reference
 * flattens each curve into nine samples by forward differencing and then reads them
 * back linearly, so that is what happens here.
 */
export function bezierValue(curve, ch, time1, value1, time2, value2, time) {
  const o = ch * 4;
  const cx1 = curve[o];
  const cy1 = curve[o + 1];
  const cx2 = curve[o + 2];
  const cy2 = curve[o + 3];
  const tmpx = (time1 - cx1 * 2 + cx2) * 0.03, tmpy = (value1 - cy1 * 2 + cy2) * 0.03;
  const dddx = ((cx1 - cx2) * 3 - time1 + time2) * 0.006, dddy = ((cy1 - cy2) * 3 - value1 + value2) * 0.006;
  let ddx = tmpx * 2 + dddx, ddy = tmpy * 2 + dddy;
  let dx = (cx1 - time1) * 0.3 + tmpx + dddx * 0.16666667;
  let dy = (cy1 - value1) * 0.3 + tmpy + dddy * 0.16666667;
  let x = time1 + dx, y = value1 + dy;
  const sx = [], sy = [];
  for (let i = 0; i < 9; i++) {
    sx.push(x);
    sy.push(y);
    dx += ddx;
    dy += ddy;
    ddx += dddx;
    ddy += dddy;
    x += dx;
    y += dy;
  }
  const along = (x0, y0, x1, y1) => {
    const span = x1 - x0;
    return Math.abs(span) < 1e-12 ? y1 : y0 + ((time - x0) / span) * (y1 - y0);
  };
  if (sx[0] > time) return along(time1, value1, sx[0], sy[0]);
  for (let i = 1; i < 9; i++) {
    if (sx[i] >= time) return along(sx[i - 1], sy[i - 1], sx[i], sy[i]);
  }
  return along(sx[8], sy[8], time2, value2);
}

/** Channel index of a property inside a multi-channel curve run. */
const channelOf = (prop) => (prop === "y" ? 1 : 0);

/** Value of one property over the whole timeline.
 *
 * Every key takes part: a key that omits a channel means that channel's default
 * there, never a gap in the timeline.
 */
export function evalProp(keys, prop, time, defaultValue = 0) {
  if (!keys?.length) return undefined;
  if (time <= keys[0].time) return keys[0][prop] ?? defaultValue;
  const last = keys[keys.length - 1];
  if (time >= last.time) return last[prop] ?? defaultValue;
  let lo = 0, hi = keys.length - 1;
  while (hi - lo > 1) {
    const m = (lo + hi) >> 1;
    if (keys[m].time <= time) lo = m;
    else hi = m;
  }
  const k0 = keys[lo], k1 = keys[hi];
  const a = k0[prop] ?? defaultValue;
  const b = k1[prop] ?? defaultValue;
  if (typeof a === "string" || typeof a === "boolean" || a === null) return a;
  if (k0.curve === "stepped") return a;
  if (Array.isArray(k0.curve)) {
    return bezierValue(k0.curve, channelOf(prop), k0.time, a, k1.time, b, time);
  }
  const span = k1.time - k0.time;
  const pct = span ? (time - k0.time) / span : 0;
  return a + (b - a) * pct;
}

// Flat vertex arrays (deform offsets, mesh vertices) interpolate component-wise,
// which is what the format specifies and what the renderer needs.
export function evalArray(keys, prop, time) {
  if (!keys?.length) return undefined;
  if (time <= keys[0].time) return [...keys[0][prop]];
  const last = keys[keys.length - 1];
  if (time >= last.time) return [...last[prop]];
  let lo = 0, hi = keys.length - 1;
  while (hi - lo > 1) {
    const m = (lo + hi) >> 1;
    if (keys[m].time <= time) lo = m;
    else hi = m;
  }
  const k0 = keys[lo], k1 = keys[hi];
  const a = k0[prop] ?? [], b = k1[prop] ?? [];
  if (a.length !== b.length) return [...a];
  const span = k1.time - k0.time;
  const pct = span ? (time - k0.time) / span : 0;
  // Deform keys carry one curve run per component.
  return a.map((v, i) => {
    if (k0.curve === "stepped") return v;
    if (Array.isArray(k0.curve)) return bezierValue(k0.curve, i, k0.time, v, k1.time, b[i], time);
    return v + (b[i] - v) * pct;
  });
}

// Values that switch rather than blend: the key in effect at `time`.
export function evalDiscrete(keys, time) {
  if (!keys?.length) return undefined;
  if (time <= keys[0].time) return keys[0];
  const last = keys[keys.length - 1];
  if (time >= last.time) return last;
  let lo = 0, hi = keys.length - 1;
  while (hi - lo > 1) {
    const m = (lo + hi) >> 1;
    if (keys[m].time <= time) lo = m;
    else hi = m;
  }
  return keys[lo];
}

// Colour timelines interpolate per channel between two hex colours. `field` picks
// which value of the key to read: "color", or "light"/"dark" in two-colour keys.
export function evalColor(keys, time, field = "color") {
  const pick = (k) => parseColor(k[field] ?? k.color);
  if (!keys?.length) return undefined;
  if (time <= keys[0].time) return pick(keys[0]);
  const last = keys[keys.length - 1];
  if (time >= last.time) return pick(last);
  let lo = 0, hi = keys.length - 1;
  while (hi - lo > 1) {
    const m = (lo + hi) >> 1;
    if (keys[m].time <= time) lo = m;
    else hi = m;
  }
  const k0 = keys[lo], k1 = keys[hi];
  const a = pick(k0), b = pick(k1);
  const span = k1.time - k0.time;
  const pct = span ? (time - k0.time) / span : 0;
  // RGBA keys ease each channel on its own run; a two-colour key starts the dark
  // shade at channel four.
  const base = field === "dark" ? 4 : 0;
  return a.map((v, i) => {
    if (k0.curve === "stepped") return v;
    if (Array.isArray(k0.curve)) return bezierValue(k0.curve, base + i, k0.time, v, k1.time, b[i], time);
    return v + (b[i] - v) * pct;
  });
}

export function evalTimeline(keys, props, time, defaults = {}) {
  const out = {};
  let any = false;
  for (const p of props) {
    const v = evalProp(keys, p, time, defaults[p] ?? 0);
    if (v !== undefined) out[p] = v, (any = true);
  }
  return any ? out : null;
}

// --- runtime objects -------------------------------------------------------
class Bone {
  constructor(data) {
    this.data = data;
    this.length = data.length || 0;
    // The format default is normal; leaving it undefined makes IK skip the bone.
    this.inherit = data.inherit || 'normal';
    this.setup = {
      x: data.x || 0,
      y: data.y || 0,
      rotation: data.rotation || 0,
      scaleX: data.scaleX ?? 1,
      scaleY: data.scaleY ?? 1,
      shearX: data.shearX || 0,
      shearY: data.shearY || 0,
    };
    this.a = 1; this.b = 0; this.c = 0; this.d = 1;
    this.worldX = 0; this.worldY = 0;
    this.setToSetupPose();
  }
  setToSetupPose() {
    Object.assign(this, this.setup);
    this.worldRotation = this.rotation;
  }
  get worldAngle() { return Math.atan2(this.c, this.a); }
}

class Slot {
  constructor(data, bone) {
    this.data = data;
    this.bone = bone;
    this.attachmentName = data.attachment ?? null;
    this.color = parseColor(data.color);
    this.dark = data.dark ? parseColor(data.dark) : null;
  }
}

export class Skeleton {
  constructor(project) {
    this.data = project;
    this.fps = project.skeleton?.fps || 30;
    this.bones = (project.bones || []).map((d) => new Bone(d));
    this.boneByName = new Map(this.bones.map((b) => [b.data.name, b]));
    this.bones.forEach((b) => {
      b.parent = b.data.parent ? this.boneByName.get(b.data.parent) || null : null;
      b.children = [];
    });
    this.bones.forEach((b) => b.parent?.children.push(b));
    this.order = topoSort(this.bones);
    this.slots = (project.slots || []).map((d) => new Slot(d, this.boneByName.get(d.bone) || this.bones[0]));
    this.slotByName = new Map(this.slots.map((s) => [s.data.name, s]));

    this.constraints = [];
    let seq = 0;
    for (const kind of ["ik", "transform", "path", "physics"]) {
      for (const d of project[kind] || []) {
        const c = { kind, data: d, order: d.order || 0, seq: seq++, live: {} };
        c.bones = (d.bones || []).map((n) => this.boneByName.get(n)).filter(Boolean);
        if (kind === "path") c.slot = this.slotByName.get(d.target);
        else c.target = this.boneByName.get(d.target);
        this.constraints.push(c);
      }
    }
    // Bones first, then constraints, stable by `order` — the documented order semantics.
    this.cache = [
      ...this.order.map((b) => ({ bone: b, order: b.data.order || 0 })),
      ...this.constraints.map((c) => ({ constraint: c, order: c.order })),
    ];
    this.cache.sort((x, y) => x.order - y.order);

    this.setToSetupPose();
    // Setup poses are captured from bones alone, before any constraint runs —
    // constraints read `setupWorld` to compute relative offsets.
    this.updateBonesOnly();
    for (const b of this.bones)
      b.setupWorld = { a: b.a, b: b.b, c: b.c, d: b.d, x: b.worldX, y: b.worldY, angle: b.worldAngle };
    this.updateWorldTransform();
  }

  get activeSkin() { return this.data.editor?.activeSkin; }

  // Skin resolution: active skin first, then "default" (documented Spine behaviour).
  skinChain() {
    const skins = this.data.skins || [];
    const active = skins.find((s) => s.name === this.activeSkin);
    const def = skins.find((s) => s.name === "default");
    return active && active !== def ? [active, def] : [active || def].filter(Boolean);
  }

  attachment(slot) {
    const name = slot.attachmentName;
    if (!name) return null;
    for (const skin of this.skinChain()) {
      const a = skin.attachments?.[slot.data.name]?.[name];
      if (a) return { name, att: a };
    }
    return { name, att: MISSING };
  }

  setToSetupPose() {
    for (const b of this.bones) b.setToSetupPose();
    for (const s of this.slots) {
      s.attachmentName = s.data.attachment ?? null;
      s.color = parseColor(s.data.color);
      s.dark = s.data.dark ? parseColor(s.data.dark) : null;
    }
    for (const c of this.constraints) c.live = {};
    this.deform = {};
    this.drawOrder = null;
    this.events = [];
  }

  updateWorldTransform() {
    for (const item of this.cache) {
      if (item.bone) this.computeWorld(item.bone);
      else {
        const c = item.constraint;
        if (c.kind === "ik") this.applyIk(c);
        else if (c.kind === "transform") this.applyTransform(c);
        else if (c.kind === "path") this.applyPath(c);
      }
    }
  }

  /// Bone hierarchy only, no constraints — used to capture the setup pose.
  updateBonesOnly() {
    for (const bone of this.order) this.computeWorld(bone);
  }

  computeWorld(bone) {
    const p = bone.parent;
    const rotY = (bone.rotation + 90 + bone.shearY) * RAD;
    const rotX = (bone.rotation + bone.shearX) * RAD;
    const la = Math.cos(rotX) * bone.scaleX;
    const lb = Math.cos(rotY) * bone.scaleY;
    const lc = Math.sin(rotX) * bone.scaleX;
    const ld = Math.sin(rotY) * bone.scaleY;
    if (p) {
      bone.worldX = p.a * bone.x + p.b * bone.y + p.worldX;
      bone.worldY = p.c * bone.x + p.d * bone.y + p.worldY;
      bone.a = p.a * la + p.b * lc;
      bone.b = p.a * lb + p.b * ld;
      bone.c = p.c * la + p.d * lc;
      bone.d = p.c * lb + p.d * ld;
    } else {
      bone.worldX = bone.x;
      bone.worldY = bone.y;
      bone.a = la; bone.b = lb; bone.c = lc; bone.d = ld;
    }
  }


  // Ported from Bone.updateAppliedTransform: recover the local pose after a
  // constraint has edited the world matrix, so the next constraint and the children
  // read a pose that matches.
  updateAppliedTransform(bone) {
    const parent = bone.parent;
    if (!parent) {
      bone.x = bone.worldX;
      bone.y = bone.worldY;
      bone.rotation = atan2Deg(bone.c, bone.a);
      bone.scaleX = Math.hypot(bone.a, bone.c);
      bone.scaleY = Math.hypot(bone.b, bone.d);
      bone.shearX = 0;
      bone.shearY = atan2Deg(bone.a * bone.b + bone.c * bone.d, bone.a * bone.d - bone.b * bone.c);
      return;
    }
    let pa = parent.a, pb = parent.b, pc = parent.c, pd = parent.d;
    let pid = 1 / (pa * pd - pb * pc);
    let ia = pd * pid, ib = pb * pid, ic = pc * pid, id = pa * pid;
    const dx = bone.worldX - parent.worldX, dy = bone.worldY - parent.worldY;
    bone.x = dx * ia - dy * ib;
    bone.y = dy * id - dx * ic;
    let ra, rb, rc, rd;
    if (bone.inherit === 'onlyTranslation') {
      ra = bone.a; rb = bone.b; rc = bone.c; rd = bone.d;
    } else {
      if (bone.inherit === 'noRotationOrReflection') {
        const s = Math.abs(pa * pd - pb * pc) / (pa * pa + pc * pc);
        pb = -pc * s;
        pd = pa * s;
        pid = 1 / (pa * pd - pb * pc);
        ia = pd * pid;
        ib = pb * pid;
      } else if (bone.inherit === 'noScale' || bone.inherit === 'noScaleOrReflection') {
        const cos = Math.cos(bone.rotation * RAD), sin = Math.sin(bone.rotation * RAD);
        pa = pa * cos + pb * sin;
        pc = pc * cos + pd * sin;
        let s = Math.hypot(pa, pc);
        if (s > 0.00001) s = 1 / s;
        pa *= s;
        pc *= s;
        s = Math.hypot(pa, pc);
        if (bone.inherit === 'noScale' && pid < 0) s = -s;
        const r = Math.PI / 2 + Math.atan2(pc, pa);
        pb = Math.cos(r) * s;
        pd = Math.sin(r) * s;
        pid = 1 / (pa * pd - pb * pc);
        ia = pd * pid;
        ib = pb * pid;
        ic = pc * pid;
        id = pa * pid;
      }
      ra = ia * bone.a - ib * bone.c;
      rb = ia * bone.b - ib * bone.d;
      rc = id * bone.c - ic * bone.a;
      rd = id * bone.d - ic * bone.b;
    }
    bone.shearX = 0;
    bone.scaleX = Math.hypot(ra, rc);
    if (bone.scaleX > 0.0001) {
      const det = ra * rd - rb * rc;
      bone.scaleY = det / bone.scaleX;
      bone.shearY = -atan2Deg(ra * rb + rc * rd, det);
      bone.rotation = atan2Deg(rc, ra);
    } else {
      bone.scaleX = 0;
      bone.scaleY = Math.hypot(rb, rd);
      bone.shearY = 0;
      bone.rotation = 90 - atan2Deg(rd, rb);
    }
  }

  updateFrom(bone) {
    this.computeWorld(bone);
    for (const child of bone.children) this.updateFrom(child);
  }

  // --- constraints (approximations, see header) ----------------------------
  // Ported from IkConstraint.apply in the reference runtimes: two-bone IK works in
  // the grandparent's space, folds a negative scale into os1/os2/s2, switches to a
  // quartic solve under non-uniform scale, tapers with softness and zeroes the
  // parent's shear. A simplified triangle solve lands the bones close but not equal.
  applyIk(c) {
    const b1 = c.bones[0];
    if (!b1 || b1.data.disabled) return;
    const d = c.data, live = c.live;
    const mix = live.mix ?? d.mix ?? 1;
    if (mix <= 0) return;
    const bendPositive = (live.bendPositive ?? d.bendPositive) !== false;
    const softness = clamp(live.softness ?? d.softness ?? 0, 0, 1);
    const compress = (live.compress ?? d.compress ?? 0) > 0;
    const stretch = (live.stretch ?? d.stretch ?? 0) > 0;
    const uniform = !!d.uniform;
    const target = c.target;
    if (!target) return;
    const bendDir = bendPositive ? 1 : -1;
    const b2 = c.bones[1];
    if (!b2 || b2.data.disabled) {
      this.ikOne(b1, target.worldX, target.worldY, compress, stretch, uniform, mix);
      return;
    }
    this.ikTwo(b1, b2, target.worldX, target.worldY, bendDir, stretch, uniform, softness, mix);
  }

  ikOne(bone, tx, ty, compress, stretch, uniform, alpha) {
    const p = bone.parent;
    const pa = p.a, pb = p.b, pc = p.c, pd = p.d;
    let rotationIK = -bone.shearX - bone.rotation;
    let dx, dy;
    if (bone.inherit === 'onlyTranslation') {
      dx = tx - bone.worldX;
      dy = ty - bone.worldY;
    } else {
      const x = tx - p.worldX, y = ty - p.worldY;
      const det = pa * pd - pb * pc;
      if (Math.abs(det) <= 0.0001) {
        dx = 0;
        dy = 0;
      } else {
        dx = (x * pd - y * pb) / det - bone.x;
        dy = (y * pa - x * pc) / det - bone.y;
      }
    }
    rotationIK += atan2Deg(dy, dx);
    if (bone.scaleX < 0) rotationIK += 180;
    rotationIK = wrap180(rotationIK);
    let sx = bone.scaleX, sy = bone.scaleY;
    if (compress || stretch) {
      const len = (bone.length || 0) * sx;
      if (len > 0.0001) {
        const dd = dx * dx + dy * dy;
        if ((compress && dd < len * len) || (stretch && dd > len * len)) {
          const s = (Math.sqrt(dd) / len - 1) * alpha + 1;
          sx *= s;
          if (uniform) sy *= s;
        }
      }
    }
    bone.rotation += rotationIK * alpha;
    bone.scaleX = sx;
    bone.scaleY = sy;
    this.updateFrom(bone);
  }

  ikTwo(parent, child, txWorld, tyWorld, bendDir, stretch, uniform, softness, alpha) {
    if (parent.inherit !== 'normal' || child.inherit !== 'normal') return;
    const px = parent.x, py = parent.y;
    let psx = parent.scaleX, psy = parent.scaleY;
    let sx = psx, sy = psy;
    let csx = child.scaleX;
    let os1, s2, os2;
    if (psx < 0) {
      psx = -psx;
      os1 = 180;
      s2 = -1;
    } else {
      os1 = 0;
      s2 = 1;
    }
    if (psy < 0) {
      psy = -psy;
      s2 = -s2;
    }
    if (csx < 0) {
      csx = -csx;
      os2 = 180;
    } else os2 = 0;

    const cx = child.x;
    let cy, cwx, cwy;
    let a = parent.a, b = parent.b, c = parent.c, dd = parent.d;
    const u = Math.abs(psx - psy) <= 0.0001;
    if (!u || stretch) {
      cy = 0;
      cwx = a * cx + parent.worldX;
      cwy = c * cx + parent.worldY;
    } else {
      cy = child.y;
      cwx = a * cx + b * cy + parent.worldX;
      cwy = c * cx + dd * cy + parent.worldY;
    }

    const pp = parent.parent;
    a = pp.a;
    b = pp.b;
    c = pp.c;
    dd = pp.d;
    let id = a * dd - b * c;
    const x0 = cwx - pp.worldX, y0 = cwy - pp.worldY;
    id = Math.abs(id) <= 0.0001 ? 0 : 1 / id;
    const dx0 = (x0 * dd - y0 * b) * id - px;
    const dy0 = (y0 * a - x0 * c) * id - py;
    const l1 = Math.hypot(dx0, dy0);
    let l2 = (child.length || 0) * csx;

    if (l1 < 0.0001) {
      this.ikOne(parent, txWorld, tyWorld, false, stretch, false, alpha);
      child.rotation = 0;
      this.updateFrom(parent);
      return;
    }

    const x = txWorld - pp.worldX;
    const y = tyWorld - pp.worldY;
    let tx = (x * dd - y * b) * id - px;
    let ty = (y * a - x * c) * id - py;
    let dist2 = tx * tx + ty * ty;

    if (softness !== 0) {
      const soft = softness * psx * (csx + 1) * 0.5;
      const td = Math.sqrt(dist2);
      const sd = td - l1 - l2 * psx + soft;
      if (sd > 0) {
        let q = Math.min(1, sd / (soft * 2)) - 1;
        q = (sd - soft * (1 - q * q)) / td;
        tx -= q * tx;
        ty -= q * ty;
        dist2 = tx * tx + ty * ty;
      }
    }

    let a1, a2;
    if (u) {
      l2 *= psx;
      let cos = (dist2 - l1 * l1 - l2 * l2) / (2 * l1 * l2);
      if (cos < -1) {
        cos = -1;
        a2 = Math.PI * bendDir;
      } else if (cos > 1) {
        cos = 1;
        a2 = 0;
        if (stretch) {
          const k = (Math.sqrt(dist2) / (l1 + l2) - 1) * alpha + 1;
          sx *= k;
          if (uniform) sy *= k;
        }
      } else a2 = Math.acos(cos) * bendDir;
      const aq = l1 + l2 * cos;
      const bq = l2 * Math.sin(a2);
      a1 = Math.atan2(ty * aq - tx * bq, tx * aq + ty * bq);
    } else {
      const aq = psx * l2;
      const bq = psy * l2;
      const aa = aq * aq, bb = bq * bq;
      const ta = Math.atan2(ty, tx);
      let cq = bb * l1 * l1 + aa * dist2 - aa * bb;
      const c1 = -2 * bb * l1, c2 = bb - aa;
      const dd2 = c1 * c1 - 4 * c2 * cq;
      let solved = false;
      a1 = 0;
      a2 = 0;
      if (dd2 >= 0) {
        let q = Math.sqrt(dd2);
        if (c1 < 0) q = -q;
        q = -(c1 + q) * 0.5;
        const r0v = q / c2, r1v = cq / q;
        const r = Math.abs(r0v) < Math.abs(r1v) ? r0v : r1v;
        const rem = dist2 - r * r;
        if (rem >= 0) {
          const yy = Math.sqrt(rem) * bendDir;
          a1 = ta - Math.atan2(yy, r);
          a2 = Math.atan2(yy / psy, (r - l1) / psx);
          solved = true;
        }
      }
      if (!solved) {
        let minAngle = Math.PI, minX = l1 - aq, minDist = minX * minX, minY = 0;
        let maxAngle = 0, maxX = l1 + aq, maxDist = maxX * maxX, maxY = 0;
        cq = (-aq * l1) / (aa - bb);
        if (cq >= -1 && cq <= 1) {
          cq = Math.acos(cq);
          const xx = aq * Math.cos(cq) + l1;
          const yy = bq * Math.sin(cq);
          const dq = xx * xx + yy * yy;
          if (dq < minDist) {
            minAngle = cq;
            minDist = dq;
            minX = xx;
            minY = yy;
          }
          if (dq > maxDist) {
            maxAngle = cq;
            maxDist = dq;
            maxX = xx;
            maxY = yy;
          }
        }
        if (dist2 <= (minDist + maxDist) * 0.5) {
          a1 = ta - Math.atan2(minY * bendDir, minX);
          a2 = minAngle * bendDir;
        } else {
          a1 = ta - Math.atan2(maxY * bendDir, maxX);
          a2 = maxAngle * bendDir;
        }
      }
    }

    const os = Math.atan2(cy, cx) * s2;
    let rotation = parent.rotation;
    let d1 = (a1 - os) * DEG + os1 - rotation;
    d1 = wrap180(d1);
    parent.rotation = rotation + d1 * alpha;
    parent.x = px;
    parent.y = py;
    parent.scaleX = sx;
    parent.scaleY = sy;
    parent.shearX = 0;
    parent.shearY = 0;
    this.updateFrom(parent);

    rotation = child.rotation;
    let d2 = ((a2 + os) * DEG - child.shearX) * s2 + os2 - rotation;
    d2 = wrap180(d2);
    child.rotation = rotation + d2 * alpha;
    child.x = cx;
    child.y = cy;
    this.updateFrom(child);
  }

  // Ported from TransformConstraint.update: the world matrix is edited and the local
  // pose recovered with updateAppliedTransform, like the reference.
  applyTransform(c) {
    const t = c.target;
    if (!t) return;
    const d = c.data, live = c.live;
    const mixRotate = live.rotateMix ?? d.mixRotate ?? 0;
    const mixX = live.translateMix ?? d.mixX ?? 0;
    const mixY = d.mixY ?? mixX;
    const mixScaleX = live.scaleMix ?? d.mixScaleX ?? 0;
    const mixScaleY = d.mixScaleY ?? mixScaleX;
    const mixShearY = live.shearMix ?? d.mixShearY ?? 0;
    if (!mixRotate && !mixX && !mixY && !mixScaleX && !mixScaleY && !mixShearY) return;

    for (const b of c.bones) {
      if (b.data.disabled) continue;
      if (d.local) {
        if (d.relative) this.transformRelativeLocal(b, t, d, mixRotate, mixX, mixY, mixScaleX, mixScaleY, mixShearY);
        else this.transformAbsoluteLocal(b, t, d, mixRotate, mixX, mixY, mixScaleX, mixScaleY, mixShearY);
      } else if (d.relative) {
        this.transformRelativeWorld(b, t, d, mixRotate, mixX, mixY, mixScaleX, mixScaleY, mixShearY);
      } else {
        this.transformAbsoluteWorld(b, t, d, mixRotate, mixX, mixY, mixScaleX, mixScaleY, mixShearY);
      }
    }
  }

  transformAbsoluteWorld(bone, target, d, mixRotate, mixX, mixY, mixScaleX, mixScaleY, mixShearY) {
    const ta = target.a, tb = target.b, tc = target.c, td = target.d;
    const reflect = ta * td - tb * tc > 0 ? 1 : -1;
    const offsetRotation = (d.rotation || 0) * reflect * RAD;
    const offsetShearY = (d.shearY || 0) * reflect * RAD;
    const translate = mixX !== 0 || mixY !== 0;
    let a = bone.a, b = bone.b, cc = bone.c, dd = bone.d;
    let wx = bone.worldX, wy = bone.worldY;
    if (mixRotate !== 0) {
      let r = wrapPi(Math.atan2(tc, ta) - Math.atan2(cc, a) + offsetRotation) * mixRotate;
      const cos = Math.cos(r), sin = Math.sin(r);
      const na = cos * a - sin * cc, nb = cos * b - sin * dd;
      a = na;
      b = nb;
      cc = sin * a + cos * cc;
      dd = sin * b + cos * dd;
    }
    if (translate) {
      const ox = d.x || 0, oy = d.y || 0;
      wx += (ta * ox + tb * oy + target.worldX - wx) * mixX;
      wy += (tc * ox + td * oy + target.worldY - wy) * mixY;
    }
    if (mixScaleX !== 0) {
      let s = Math.hypot(a, cc);
      if (s !== 0) s = (s + (Math.hypot(ta, tc) - s + (d.scaleX || 0)) * mixScaleX) / s;
      a *= s;
      cc *= s;
    }
    if (mixScaleY !== 0) {
      let s = Math.hypot(b, dd);
      if (s !== 0) s = (s + (Math.hypot(tb, td) - s + (d.scaleY || 0)) * mixScaleY) / s;
      b *= s;
      dd *= s;
    }
    if (mixShearY > 0) {
      const by = Math.atan2(dd, b);
      let r = Math.atan2(td, tb) - Math.atan2(tc, ta) - (by - Math.atan2(cc, a));
      r = by + (wrapPi(r) + offsetShearY) * mixShearY;
      const s = Math.hypot(b, dd);
      b = Math.cos(r) * s;
      dd = Math.sin(r) * s;
    }
    bone.a = a; bone.b = b; bone.c = cc; bone.d = dd;
    bone.worldX = wx; bone.worldY = wy;
    this.updateAppliedTransform(bone);
  }

  transformRelativeWorld(bone, target, d, mixRotate, mixX, mixY, mixScaleX, mixScaleY, mixShearY) {
    const ta = target.a, tb = target.b, tc = target.c, td = target.d;
    const reflect = ta * td - tb * tc > 0 ? 1 : -1;
    const offsetRotation = (d.rotation || 0) * reflect * RAD;
    const offsetShearY = (d.shearY || 0) * reflect * RAD;
    const translate = mixX !== 0 || mixY !== 0;
    let a = bone.a, b = bone.b, cc = bone.c, dd = bone.d;
    let wx = bone.worldX, wy = bone.worldY;
    if (mixRotate !== 0) {
      const r = wrapPi(Math.atan2(tc, ta) + offsetRotation) * mixRotate;
      const cos = Math.cos(r), sin = Math.sin(r);
      const na = cos * a - sin * cc, nb = cos * b - sin * dd;
      a = na;
      b = nb;
      cc = sin * a + cos * cc;
      dd = sin * b + cos * dd;
    }
    if (translate) {
      const ox = d.x || 0, oy = d.y || 0;
      wx += (ta * ox + tb * oy + target.worldX) * mixX;
      wy += (tc * ox + td * oy + target.worldY) * mixY;
    }
    if (mixScaleX !== 0) {
      const s = (Math.hypot(ta, tc) - 1 + (d.scaleX || 0)) * mixScaleX + 1;
      a *= s;
      cc *= s;
    }
    if (mixScaleY !== 0) {
      const s = (Math.hypot(tb, td) - 1 + (d.scaleY || 0)) * mixScaleY + 1;
      b *= s;
      dd *= s;
    }
    if (mixShearY > 0) {
      let r = wrapPi(Math.atan2(td, tb) - Math.atan2(tc, ta));
      const by = Math.atan2(dd, b);
      r = by + (r - Math.PI / 2 + offsetShearY) * mixShearY;
      const s = Math.hypot(b, dd);
      b = Math.cos(r) * s;
      dd = Math.sin(r) * s;
    }
    bone.a = a; bone.b = b; bone.c = cc; bone.d = dd;
    bone.worldX = wx; bone.worldY = wy;
    this.updateAppliedTransform(bone);
  }

  transformAbsoluteLocal(bone, target, d, mixRotate, mixX, mixY, mixScaleX, mixScaleY, mixShearY) {
    let rotation = bone.rotation;
    if (mixRotate !== 0) rotation += (target.rotation - rotation + (d.rotation || 0)) * mixRotate;
    let x = bone.x, y = bone.y;
    x += (target.x - x + (d.x || 0)) * mixX;
    y += (target.y - y + (d.y || 0)) * mixY;
    let scaleX = bone.scaleX, scaleY = bone.scaleY;
    if (mixScaleX !== 0 && scaleX !== 0) scaleX = (scaleX + (target.scaleX - scaleX + (d.scaleX || 0)) * mixScaleX) / scaleX;
    if (mixScaleY !== 0 && scaleY !== 0) scaleY = (scaleY + (target.scaleY - scaleY + (d.scaleY || 0)) * mixScaleY) / scaleY;
    let shearY = bone.shearY;
    if (mixShearY !== 0) shearY += (target.shearY - shearY + (d.shearY || 0)) * mixShearY;
    bone.x = x; bone.y = y; bone.rotation = rotation;
    bone.scaleX = scaleX; bone.scaleY = scaleY; bone.shearY = shearY;
    this.updateFrom(bone);
  }

  transformRelativeLocal(bone, target, d, mixRotate, mixX, mixY, mixScaleX, mixScaleY, mixShearY) {
    bone.rotation += (target.rotation + (d.rotation || 0)) * mixRotate;
    bone.x += (target.x + (d.x || 0)) * mixX;
    bone.y += (target.y + (d.y || 0)) * mixY;
    bone.scaleX *= (target.scaleX - 1 + (d.scaleX || 0)) * mixScaleX + 1;
    bone.scaleY *= (target.scaleY - 1 + (d.scaleY || 0)) * mixScaleY + 1;
    bone.shearY += (target.shearY + (d.shearY || 0)) * mixShearY;
    this.updateFrom(bone);
  }


  // World-space samples of a path attachment, in the attachment's own curve order.
  //
  // A Spine path is a run of cubic Beziers: `curveCount = worldVertices / 6`, each
  // curve `(p0, c1, c2, p1)` sharing endpoints. Walking the control polygon instead
  // of the curve puts the bones in the wrong place, so each curve is flattened with
  // a fixed number of steps.
  pathPoints(c) {
    const slot = c.slot || this.slotByName.get(c.data.target);
    if (!slot) return null;
    const name = slot.attachmentName || slot.data.attachment;
    const skins = this.data.skins || [];
    let att = null;
    for (const skin of skins) {
      const group = (skin.attachments || {})[slot.data.name] || {};
      if (group[name]) { att = group[name]; break; }
    }
    if (!att || att.type !== 'path') return null;
    const local = att.vertices || [];
    // World-space control points, transformed through the slot's bone.
    const bone = slot.bone;
    const world = [];
    for (let i = 0; i + 1 < local.length; i += 2) {
      world.push(bone.a * local[i] + bone.b * local[i + 1] + bone.worldX);
      world.push(bone.c * local[i] + bone.d * local[i + 1] + bone.worldY);
    }
    const closed = !!att.closed;
    const curveCount = Math.floor(world.length / 6);
    if (curveCount === 0) return null;
    const pts = [];
    const lengths = [];
    // The reference samples a path curve 10 times.
    const STEPS = 10;
    let total = 0;
    for (let ci = 0; ci < curveCount; ci++) {
      const o = ci * 6;
      const x1 = world[o], y1 = world[o + 1];
      const cx1 = world[o + 2], cy1 = world[o + 3];
      const cx2 = world[o + 4], cy2 = world[o + 5];
      // The end point is the next curve's first point; the last one is explicit.
      const endIndex = o + 6;
      const x2 = endIndex < world.length ? world[endIndex] : world[0];
      const y2 = endIndex + 1 < world.length ? world[endIndex + 1] : world[1];
      const seg = [];
      let segLength = 0;
      let prevX = x1, prevY = y1;
      for (let s = 0; s <= STEPS; s++) {
        const u = s / STEPS;
        const uu = u * u, uuu = uu * u;
        const mu = 1 - u, mumu = mu * mu, mumumu = mumu * mu;
        const x = mumumu * x1 + 3 * mumu * u * cx1 + 3 * mu * uu * cx2 + uuu * x2;
        const y = mumumu * y1 + 3 * mumu * u * cy1 + 3 * mu * uu * cy2 + uuu * y2;
        if (s > 0) {
          segLength += Math.hypot(x - prevX, y - prevY);
        }
        seg.push(x, y);
        prevX = x;
        prevY = y;
      }
      for (let s = 0; s < seg.length; s += 2) {
        if (ci > 0 && s === 0) continue; // shared endpoint
        pts.push(seg[s], seg[s + 1]);
      }
    }
    if (closed) {
      pts.push(pts[0], pts[1]);
    }
    // One length per segment, so lengths[i] spans pts[i] to pts[i + 1]. Keeping a
    // per-curve length here while indexing by point shifted the whole chain.
    for (let i = 2; i < pts.length; i += 2) {
      const l = Math.hypot(pts[i] - pts[i - 2], pts[i + 1] - pts[i - 1]);
      lengths.push(l);
      total += l;
    }
    return { pts, lengths, total };
  }

  applyPath(c) {
    const path = this.pathPoints(c);
    if (!path?.pts.length) return;
    const d = c.data, live = c.live;
    const rotateMix = live.rotateMix ?? d.rotateMix ?? 1;
    const translateMix = live.translateMix ?? d.translateMix ?? 1;
    const positionMode = d.positionMode || "fixed";
    const spacingMode = d.spacingMode || "length";
    const rotateMode = d.rotateMode || "tangent";
    let position = live.position ?? d.position ?? 0;
    const spacing = live.spacing ?? d.spacing ?? 0;
    if (positionMode === "percent") position *= path.total;
    const at = (dist) => {
      let remain = clamp(dist, 0, path.total);
      for (let i = 0; i < path.lengths.length; i++) {
        if (remain <= path.lengths[i] || i === path.lengths.length - 1) {
          const f = path.lengths[i] ? remain / path.lengths[i] : 0;
          const x0 = path.pts[i * 2], y0 = path.pts[i * 2 + 1];
          const x1 = path.pts[i * 2 + 2], y1 = path.pts[i * 2 + 3];
          return { x: lerp(x0, x1, f), y: lerp(y0, y1, f), angle: Math.atan2(y1 - y0, x1 - x0) };
        }
        remain -= path.lengths[i];
      }
      return { x: path.pts[0], y: path.pts[1], angle: 0 };
    };
    let offset = position;
    for (const b of c.bones) {
      if (b.data.disabled) continue;
      const pt = at(rotateMode === "tangent" ? offset + (b.length || 0) * 0.5 : offset);
      if (translateMix > 0) {
        const p = b.parent;
        const [lx, ly] = p ? inversePoint(p, pt.x, pt.y) : [pt.x, pt.y];
        b.x = lerp(b.x, lx, translateMix);
        b.y = lerp(b.y, ly, translateMix);
      }
      if (rotateMix > 0) {
        const p = b.parent;
        const base = p ? p.worldAngle : 0;
        b.rotation += shortest(pt.angle - base - b.shearX * RAD - b.rotation * RAD) * DEG * rotateMix;
      }
      this.updateFrom(b);
      if (spacingMode === "percent") offset += (spacing / 100) * path.total;
      else if (spacingMode === "fixed") offset += spacing * (b.length || 0);
      else offset += spacing;
    }
  }

  // --- animation application ----------------------------------------------
  applyAnimation(name, time) {
    const anim = this.data.animations?.[name];
    this.setToSetupPose();
    const events = [];
    if (!anim) {
      this.updateWorldTransform();
      return events;
    }
    const drawKey = evalDiscrete(anim.drawOrder, time);
    if (drawKey) this.drawOrder = drawKey.offsets;
    for (const [boneName, tl] of Object.entries(anim.bones || {})) {
      const bone = this.boneByName.get(boneName);
      if (!bone) continue;
      // rotate/translate/shear are offsets from the setup pose; scale is a factor.
      // (Spine's getRelativeValue / getScaleValue.)
      const v = evalTimeline(tl.rotate, ["angle"], time, { angle: 0 });
      if (v) bone.rotation = bone.setup.rotation + v.angle;
      const t = evalTimeline(tl.translate, ["x", "y"], time, { x: 0, y: 0 });
      if (t) { bone.x = bone.setup.x + t.x; bone.y = bone.setup.y + t.y; }
      const s = evalTimeline(tl.scale, ["x", "y"], time, { x: 1, y: 1 });
      if (s) { bone.scaleX = s.x * bone.setup.scaleX; bone.scaleY = s.y * bone.setup.scaleY; }
      const sh = evalTimeline(tl.shear, ["x", "y"], time, { x: 0, y: 0 });
      if (sh) { bone.shearX = bone.setup.shearX + sh.x; bone.shearY = bone.setup.shearY + sh.y; }
    }
    for (const [slotName, tl] of Object.entries(anim.slots || {})) {
      const slot = this.slotByName.get(slotName);
      if (!slot) continue;
      if (tl.color || tl.rgba) {
        const c = evalColor(tl.color || tl.rgba, time);
        if (c) slot.color = c;
      }
      // Two-colour slots: one array whose keys carry both shades.
      const two = tl.light || tl.rgb2 || tl.twoColor;
      if (two) {
        const light = evalColor(two, time, "light");
        if (light) slot.color = light;
        const dark = evalColor(two, time, "dark");
        if (dark) slot.dark = dark;
      }
    }
    // Attachment timelines: 3.8 kept them on the slot, 4.1+ puts them under `attachments`.
    const attGroups = Object.entries(anim.attachments || {});
    for (const [slotName, tl] of Object.entries(anim.slots || {})) if (tl.attachment) attGroups.push([slotName, tl.attachment]);
    for (const [slotName, keys] of attGroups) {
      const slot = this.slotByName.get(slotName);
      if (!slot) continue;
      const v = evalTimeline(keys, ["name"], time, { name: null });
      if (v) slot.attachmentName = v.name;
    }
    for (const c of this.constraints) {
      if (c.kind === "physics") continue;
      const tl = anim[c.kind]?.[c.data.name]?.timeline;
      if (!tl) continue;
      const props = { ik: ["mix", "softness", "bendPositive", "compress", "stretch"], transform: ["rotateMix", "translateMix", "scaleMix", "shearMix"], path: ["position", "spacing", "rotateMix", "translateMix"] }[c.kind];
      const defs = c.kind === "ik"
        ? { mix: 1, softness: 0, bendPositive: 0, compress: 0, stretch: 0 }
        : { rotateMix: 0, translateMix: 0, scaleMix: 0, shearMix: 0, position: 0, spacing: 0 };
      const v = evalTimeline(tl, props, time, defs);
      if (v) Object.assign(c.live, v);
    }
    for (const [slotName, group] of Object.entries(anim.deform || {})) {
      for (const [attName, keys] of Object.entries(group)) {
        const values = evalArray(keys, "offset", time) ?? evalArray(keys, "vertices", time);
        if (values) (this.deform[slotName] ||= {})[attName] = values;
      }
    }
    if (anim.events) {
      for (const k of anim.events) if (Math.abs(k.time - time) < 1e-6) events.push(k);
      this.events = anim.events.filter((k) => Math.abs(k.time - time) < 1e-6);
    }
    this.updateWorldTransform();
    return events;
  }

  // Slot draw order, after the drawOrder timeline and the setup slot order.
  drawOrderSlots() {
    const slots = [...this.slots];
    if (!this.drawOrder) return slots;
    for (const { slot: name, offset } of this.drawOrder) {
      const i = slots.findIndex((s) => s.data.name === name);
      if (i < 0) continue;
      const [s] = slots.splice(i, 1);
      slots.splice(clamp(i + offset, 0, slots.length), 0, s);
    }
    return slots;
  }

  // --- geometry ------------------------------------------------------------
  // A linked mesh borrows geometry from another attachment (its parent) and keeps
  // its own identity (name, path, colour). `deform: false` opts out of deform
  // timelines. A parent that cannot be found means a broken reference: null.
  resolveLinked(slot, att) {
    let current = att;
    for (let guard = 0; guard < 8 && current?.type === "linkedmesh"; guard++) {
      const skin = current.skin ? this.data.skins.find((s) => s.name === current.skin) : null;
      const groups = [skin, ...this.skinChain()].filter(Boolean);
      let parent = null;
      for (const s of groups) {
        parent = s.attachments?.[slot.data.name]?.[current.parent];
        if (parent) break;
      }
      if (!parent) return null;
      current = {
        ...parent,
        ...current,
        type: parent.type || "mesh",
        uvs: parent.uvs,
        triangles: parent.triangles,
        vertices: parent.vertices,
        bones: parent.bones,
        hull: parent.hull,
      };
    }
    return current;
  }

  deformFor(slot, att) {
    if (att.deform === false) return null;
    return this.deform[slot.data.name]?.[this.attachmentNameOf(slot)] || null;
  }

  attLocalVertices(slot, att) {
    const deform = this.deformFor(slot, att);
    const src = att.vertices || [];
    // Weighted meshes carry bone weights in `vertices`; their deform offset is
    // applied in bone space while skinning (see meshWorldVertices).
    if (deform && deform.length && !att.type?.startsWith("weighted")) return offsetVertices(src, deform);
    return src;
  }

  attachmentNameOf(slot) {
    for (const skin of this.skinChain()) {
      const group = skin.attachments?.[slot.data.name];
      if (!group) continue;
      for (const [name, att] of Object.entries(group)) if (att === this.attachment(slot)?.att) return name;
    }
    return slot.attachmentName;
  }

  // World vertices for mesh-like attachments (mesh, weightedmesh, boundingbox, path, clipping).
  meshWorldVertices(slot, att) {
    const bone = slot.bone;
    const type = att.type || "region";
    const out = [];
    if (type === "weightedmesh" || type === "weightedlinkedmesh") {
      const groups = att.vertices || [];
      const boneRefs = (att.bones || []).map((n) => (typeof n === "number" ? this.bones[n] : this.boneByName.get(n)));
      let i = 0;
      while (i < groups.length) {
        const n = groups[i++];
        let x = 0, y = 0;
        for (let j = 0; j < n; j++) {
          const bi = groups[i++], vx = groups[i++], vy = groups[i++], w = groups[i++];
          const b = boneRefs[bi] || this.bones[bi];
          if (!b) continue;
          x += (b.a * vx + b.b * vy + b.worldX) * w;
          y += (b.c * vx + b.d * vy + b.worldY) * w;
        }
        out.push(x, y);
      }
      const deform = this.deformFor(slot, att);
      if (deform?.length === out.length)
        for (let k = 0; k < out.length; k += 2) {
          out[k] += bone.a * deform[k] + bone.b * deform[k + 1];
          out[k + 1] += bone.c * deform[k] + bone.d * deform[k + 1];
        }
      return out;
    }
    const vs = this.attLocalVertices(slot, att);
    for (let i = 0; i < vs.length; i += 2)
      out.push(bone.a * vs[i] + bone.b * vs[i + 1] + bone.worldX, bone.c * vs[i] + bone.d * vs[i + 1] + bone.worldY);
    return out;
  }

  // Region quad transform: bone world matrix x translate/rotate/scale.
  regionMatrix(slot, att) {
    const b = slot.bone;
    const cos = Math.cos((att.rotation || 0) * RAD);
    const sin = Math.sin((att.rotation || 0) * RAD);
    const sx = att.scaleX ?? 1, sy = att.scaleY ?? 1;
    const la = cos * sx, lb = -sin * sy, lc = sin * sx, ld = cos * sy;
    return {
      a: b.a * la + b.b * lc,
      b: b.a * lb + b.b * ld,
      c: b.c * la + b.d * lc,
      d: b.c * lb + b.d * ld,
      worldX: b.a * (att.x || 0) + b.b * (att.y || 0) + b.worldX,
      worldY: b.c * (att.x || 0) + b.d * (att.y || 0) + b.worldY,
    };
  }

  attachmentGeometry(slot) {
    const found = this.attachment(slot);
    if (!found) return null;
    if (found.att === MISSING) return { slot, name: found.name, att: found.att, type: "missing", color: slot.color };
    const att = this.resolveLinked(slot, found.att);
    if (!att) return { slot, name: found.name, att: found.att, type: "missing", color: slot.color };
    const type = att.type || "region";
    const color = att.color ? parseColor(att.color) : slot.color;
    const path = att.path || found.name;
    if (type === "region") return { slot, name: found.name, att, type, color, matrix: this.regionMatrix(slot, att), width: att.width || 0, height: att.height || 0, path };
    if (type === "mesh" || type === "weightedmesh" || type === "weightedlinkedmesh")
      return { slot, name: found.name, att, type, color, world: this.meshWorldVertices(slot, att), uvs: att.uvs, triangles: att.triangles, path };
    if (type === "boundingbox" || type === "path" || type === "clipping")
      return { slot, name: found.name, att, type, color, world: this.meshWorldVertices(slot, att) };
    if (type === "point") {
      const b = slot.bone;
      return { slot, name: found.name, att, type, color, world: [b.a * (att.x || 0) + b.b * (att.y || 0) + b.worldX, b.c * (att.x || 0) + b.d * (att.y || 0) + b.worldY], rotation: att.rotation || 0 };
    }
    return { slot, name: found.name, att, type, color };
  }

  attachmentGeometries() {
    const out = [];
    for (const slot of this.drawOrderSlots()) {
      const g = this.attachmentGeometry(slot);
      if (g) out.push(g);
    }
    return out;
  }

  // Weight groups of a weighted mesh: [{ vertex, bones: [{ index, weight }] }] — used by the weights tool.
  weightGroups(slot, att) {
    if (!att || (att.type !== "weightedmesh" && att.type !== "weightedlinkedmesh")) return [];
    const groups = att.vertices || [];
    const out = [];
    let i = 0, v = 0;
    while (i < groups.length) {
      const n = groups[i++];
      const bones = [];
      for (let j = 0; j < n; j++) {
        const bi = groups[i++], vx = groups[i++], vy = groups[i++], w = groups[i++];
        bones.push({ index: bi, x: vx, y: vy, weight: w });
      }
      out.push({ vertex: v++, bones });
    }
    return out;
  }
}

const MISSING = { type: "missing" };

function offsetVertices(src, deform) {
  const out = new Array(src.length);
  for (let i = 0; i < src.length; i++) out[i] = src[i] + (deform[i] || 0);
  return out;
}

function topoSort(bones) {
  const out = [];
  const seen = new Set();
  const visit = (b) => {
    if (seen.has(b)) return;
    if (b.parent) visit(b.parent);
    seen.add(b);
    out.push(b);
  };
  for (const b of bones) visit(b);
  return out;
}

// --- project helpers used by the editor ------------------------------------
export function newBoneMatrix(x, y, rotation, scaleX, scaleY) {
  const r = rotation * RAD;
  return { x, y, rotation, scaleX, scaleY, a: Math.cos(r) * scaleX, b: -Math.sin(r) * scaleY, c: Math.sin(r) * scaleX, d: Math.cos(r) * scaleY };
}

export function worldToParent(bone, wx, wy) {
  const p = bone.parent;
  return p ? inversePoint(p, wx, wy) : [wx, wy];
}

export function animationDuration(project, name) {
  const anim = project.animations?.[name];
  let max = anim?.duration || 0;
  if (!anim) return max;
  const walk = (keys) => {
    if (Array.isArray(keys)) for (const k of keys) if (typeof k?.time === "number" && k.time > max) max = k.time;
  };
  for (const group of ["bones", "slots", "ik", "transform", "path", "deform"])
    for (const tl of Object.values(anim[group] || {}))
      if (Array.isArray(tl)) walk(tl);
      else for (const sub of Object.values(tl)) walk(sub?.timeline || sub);
  walk(anim.events);
  walk(anim.drawOrder);
  return max;
}
