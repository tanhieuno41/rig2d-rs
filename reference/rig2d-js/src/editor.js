// rig2d — viewport: camera, canvas rendering, hit testing, interactive tools.
// No framework, no dependencies. One View renders the main editor or the preview pane.
import { cssColor, clamp, worldToParent, parseColor } from "./runtime.js";
import * as OPS from "./ops.js";

const HANDLE = 7;

export class View {
  constructor(canvas, app, { preview = false } = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.app = app;
    this.preview = preview;
    this.cam = { x: 0, y: 0, zoom: 1 };
    this.w = 1;
    this.h = 1;
    this.drag = null;
    this.hover = null;
    this.tints = new Map();
    this.bindInput();
    new ResizeObserver(() => this.resize()).observe(canvas.parentElement || canvas);
  }

  get project() { return this.app.project; }
  get skeleton() { return this.preview ? this.app.previewSkeleton : this.app.skeleton; }
  get state() { return this.app.state; }

  resize() {
    const dpr = window.devicePixelRatio || 1;
    const rect = this.canvas.getBoundingClientRect();
    this.w = Math.max(1, Math.round(rect.width));
    this.h = Math.max(1, Math.round(rect.height));
    this.canvas.width = Math.round(this.w * dpr);
    this.canvas.height = Math.round(this.h * dpr);
    this.app.render();
  }

  // --- camera --------------------------------------------------------------
  toScreen(x, y) {
    return [(x - this.cam.x) * this.cam.zoom + this.w / 2, this.h / 2 - (y - this.cam.y) * this.cam.zoom];
  }
  toWorld(sx, sy) {
    return [(sx - this.w / 2) / this.cam.zoom + this.cam.x, (this.h / 2 - sy) / this.cam.zoom + this.cam.y];
  }
  get scale() { return this.cam.zoom; }

  fit() {
    const sk = this.skeleton;
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    const add = (x, y) => {
      minX = Math.min(minX, x); minY = Math.min(minY, y);
      maxX = Math.max(maxX, x); maxY = Math.max(maxY, y);
    };
    for (const g of sk.attachmentGeometries()) {
      if (g.world) for (let i = 0; i < g.world.length; i += 2) add(g.world[i], g.world[i + 1]);
      else if (g.matrix) {
        const hw = (g.width || 64) / 2, hh = (g.height || 64) / 2;
        for (const [u, v] of [[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]])
          add(g.matrix.a * u + g.matrix.b * v + g.matrix.worldX, g.matrix.c * u + g.matrix.d * v + g.matrix.worldY);
      }
    }
    for (const b of sk.bones) add(b.worldX, b.worldY);
    if (!Number.isFinite(minX)) { this.cam = { x: 0, y: 0, zoom: 1 }; return; }
    const w = Math.max(maxX - minX, 32), h = Math.max(maxY - minY, 32);
    this.cam.x = (minX + maxX) / 2;
    this.cam.y = (minY + maxY) / 2;
    this.cam.zoom = clamp(Math.min(this.w / (w * 1.3), this.h / (h * 1.3)), 0.02, 40);
  }
  zoomTo(z) { this.cam.zoom = clamp(z, 0.02, 40); }

  // --- rendering -----------------------------------------------------------
  render() {
    const ctx = this.ctx;
    const dpr = window.devicePixelRatio || 1;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, this.w, this.h);
    this.drawBackground(ctx);
    if (!this.skeleton) return;
    this.drawGhosts(ctx);
    this.drawAttachments(ctx);
    if (this.state.showBones || this.state.mode === "setup") this.drawBones(ctx);
    this.drawOverlays(ctx);
    this.drawGizmo(ctx);
  }

  // Mesh vertices (edit-mesh modes) and per-vertex weights (weights tool).
  drawOverlays(ctx) {
    if (this.preview) return;
    if (this.state.mesh.mode !== "off") {
      const ctxm = this.app.meshContext();
      if (ctxm && OPS.meshEditable(ctxm.att)) this.drawMeshVertices(ctx, ctxm);
    }
    if (this.state.tool === "weights") this.drawWeights(ctx);
  }

  drawMeshVertices(ctx, ctxm) {
    const world = this.skeleton.meshWorldVertices(ctxm.slot, ctxm.att);
    const selected = new Set(this.state.mesh.selected);
    ctx.save();
    if (ctxm.att.hull?.length) {
      this.polyPath(ctx, ctxm.att.hull.flatMap((i) => [world[i * 2], world[i * 2 + 1]]));
      ctx.strokeStyle = "rgba(255,212,121,.75)";
      ctx.lineWidth = 1;
      ctx.stroke();
    }
    for (let i = 0; i < world.length; i += 2) {
      const [x, y] = this.toScreen(world[i], world[i + 1]);
      const on = selected.has(i / 2);
      ctx.fillStyle = on ? "#ffffff" : "#7fd4ff";
      ctx.strokeStyle = "#101214";
      ctx.beginPath();
      ctx.rect(x - 3, y - 3, 6, 6);
      ctx.fill();
      ctx.stroke();
    }
    ctx.restore();
  }

  drawWeights(ctx) {
    const app = this.app;
    const slotName = app.selectedName("slots") || app.selectedName("attachments")?.split("/")[0];
    const slot = this.skeleton.slotByName.get(slotName);
    if (!slot) return;
    const found = this.skeleton.attachment(slot);
    if (!found?.att?.type?.startsWith("weighted")) return;
    const weights = OPS.vertexWeights(this.skeleton, slot, found.att, this.state.brush.bone);
    const world = this.skeleton.meshWorldVertices(slot, found.att);
    ctx.save();
    for (let i = 0; i < weights.length; i++) {
      const [x, y] = this.toScreen(world[i * 2], world[i * 2 + 1]);
      const w = weights[i];
      ctx.fillStyle = `rgba(${Math.round(60 + w * 195)},${Math.round(110 - w * 60)},${Math.round(200 - w * 150)},0.95)`;
      ctx.beginPath();
      ctx.arc(x, y, 2.5 + w * 4, 0, 7);
      ctx.fill();
      if (w > 0.001) {
        ctx.fillStyle = "rgba(255,255,255,.75)";
        ctx.font = "9px monospace";
        ctx.fillText(w.toFixed(2), x + 6, y - 4);
      }
    }
    ctx.restore();
  }

  drawBackground(ctx) {
    const { bgType, bgColor, bgGradientColor, pixelGrid, bgSize } = this.state;
    ctx.save();
    if (bgType === "solid") {
      ctx.fillStyle = `rgba(${bgColor.slice(0, 3).map((c) => Math.round(c * 255)).join()},1)`;
      ctx.fillRect(0, 0, this.w, this.h);
    } else if (bgType === "gradient") {
      const g = ctx.createLinearGradient(0, 0, 0, this.h);
      g.addColorStop(0, cssColor(bgGradientColor));
      g.addColorStop(1, cssColor(bgColor));
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, this.w, this.h);
    } else {
      const size = Math.max(4, (bgSize || 50) * this.cam.zoom * 0.5);
      for (let y = 0; y < this.h; y += size)
        for (let x = 0; x < this.w; x += size) {
          ctx.fillStyle = ((x / size + y / size) | 0) % 2 ? "#2a2c2f" : "#232527";
          ctx.fillRect(x, y, size, size);
        }
    }
    if (pixelGrid && this.cam.zoom > 2) {
      const step = Math.max(1, Math.round(this.cam.zoom));
      ctx.strokeStyle = "rgba(255,255,255,.06)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (let i = 0; i < this.w; i += step * 8) { ctx.moveTo(i + 0.5, 0); ctx.lineTo(i + 0.5, this.h); }
      for (let i = 0; i < this.h; i += step * 8) { ctx.moveTo(0, i + 0.5); ctx.lineTo(this.w, i + 0.5); }
      ctx.stroke();
    }
    // world axes
    const [ox, oy] = this.toScreen(0, 0);
    ctx.strokeStyle = "rgba(255,255,255,.12)";
    ctx.beginPath();
    ctx.moveTo(0, oy + 0.5); ctx.lineTo(this.w, oy + 0.5);
    ctx.moveTo(ox + 0.5, 0); ctx.lineTo(ox + 0.5, this.h);
    ctx.stroke();
    ctx.restore();
  }

  imageFor(name) {
    if (!name) return null;
    const images = this.app.images;
    return images.get(name) || images.get(name.replace(/\.[a-z0-9]+$/i, "")) || null;
  }

  // multiply-tint + destination-in alpha restore, cached per image/colour pair
  tinted(img, color) {
    if (!img) return null;
    if (color[0] > 0.999 && color[1] > 0.999 && color[2] > 0.999) return img;
    const key = `${img.src}|${color[0].toFixed(3)},${color[1].toFixed(3)},${color[2].toFixed(3)}`;
    if (this.tints.has(key)) return this.tints.get(key);
    const c = document.createElement("canvas");
    c.width = img.naturalWidth || img.width;
    c.height = img.naturalHeight || img.height;
    const g = c.getContext("2d");
    g.drawImage(img, 0, 0);
    g.globalCompositeOperation = "multiply";
    g.fillStyle = cssColor([color[0], color[1], color[2], 1]);
    g.fillRect(0, 0, c.width, c.height);
    g.globalCompositeOperation = "destination-in";
    g.drawImage(img, 0, 0);
    this.tints.set(key, c);
    return c;
  }

  blendOp(blend) {
    return { add: "lighter", multiply: "multiply", screen: "screen" }[blend] || "source-over";
  }

  drawAttachments(ctx) {
    const sk = this.skeleton;
    const st = this.state;
    const selected = this.app.isSelected.bind(this.app);
    for (const slot of sk.drawOrderSlots()) {
      const geo = sk.attachmentGeometry(slot);
      if (!geo || geo.type === "missing") continue;
      const slotOn = slot.data.color !== undefined || true;
      const alpha = geo.color[3] * (slot.color ? slot.color[3] : 1);
      if (alpha <= 0.001) continue;
      const highlighted = selected("slots", slot.data.name) || selected("attachments", `${slot.data.name}/${geo.name}`);
      if (geo.type === "region") {
        if (st.showImages) {
          const img = this.imageFor(geo.att.path || geo.name);
          const w = geo.width || img?.naturalWidth || 32, h = geo.height || img?.naturalHeight || 32;
          const m = geo.matrix;
          ctx.save();
          ctx.globalAlpha = alpha;
          ctx.globalCompositeOperation = this.blendOp(slot.data.blend);
          ctx.setTransform(
            m.a * this.cam.zoom, -m.c * this.cam.zoom, m.b * this.cam.zoom, -m.d * this.cam.zoom,
            this.w / 2 + (m.worldX - this.cam.x) * this.cam.zoom,
            this.h / 2 - (m.worldY - this.cam.y) * this.cam.zoom,
          );
          const src = this.tinted(img, geo.color) || null;
          if (src) ctx.drawImage(src, -w / 2, -h / 2, w, h);
          else { ctx.fillStyle = cssColor(geo.color, 1); ctx.fillRect(-w / 2, -h / 2, w, h); }
          ctx.restore();
          if (highlighted) this.strokeQuad(ctx, m, w, h);
        } else if (highlighted || st.meshes) this.strokeQuad(ctx, geo.matrix, geo.width || 32, geo.height || 32);
      } else if (geo.type === "mesh" || geo.type === "linkedmesh" || geo.type === "weightedmesh" || geo.type === "weightedlinkedmesh") {
        const img = this.imageFor(geo.path);
        ctx.save();
        ctx.globalAlpha = alpha * (st.showImages ? 1 : 0.35);
        ctx.globalCompositeOperation = this.blendOp(slot.data.blend);
        if (st.showImages) this.drawMesh(ctx, geo, this.tinted(img, geo.color));
        if (!st.showImages || !img) this.fillMesh(ctx, geo);
        ctx.restore();
        if (st.meshes || highlighted) this.strokeMesh(ctx, geo, highlighted);
      } else if (geo.type === "boundingbox") {
        this.polyPath(ctx, geo.world);
        ctx.strokeStyle = highlighted ? "#7fd4ff" : "#f0c674";
        ctx.setLineDash([4, 3]);
        ctx.stroke();
        ctx.setLineDash([]);
      } else if (geo.type === "path") {
        this.polyPath(ctx, geo.world);
        ctx.strokeStyle = highlighted ? "#7fd4ff" : "#c678dd";
        ctx.stroke();
      } else if (geo.type === "point") {
        const [x, y] = this.toScreen(geo.world[0], geo.world[1]);
        ctx.fillStyle = "#f0c674";
        ctx.beginPath();
        ctx.arc(x, y, 3, 0, 7);
        ctx.fill();
      }
    }
  }

  polyPath(ctx, world) {
    ctx.beginPath();
    for (let i = 0; i < world.length; i += 2) {
      const [x, y] = this.toScreen(world[i], world[i + 1]);
      i ? ctx.lineTo(x, y) : ctx.moveTo(x, y);
    }
    ctx.closePath();
  }
  strokeQuad(ctx, m, w, h) {
    ctx.beginPath();
    for (const [u, v] of [[-w / 2, -h / 2], [w / 2, -h / 2], [w / 2, h / 2], [-w / 2, h / 2]]) {
      const [x, y] = this.toScreen(m.a * u + m.b * v + m.worldX, m.c * u + m.d * v + m.worldY);
      ctx.lineTo(x, y);
    }
    ctx.closePath();
    ctx.strokeStyle = "#7fd4ff";
    ctx.stroke();
  }
  // World vertices -> screen points, indexed by VERTEX (not by coordinate).
  screenPoints(geo) {
    const p = [];
    for (let i = 0; i < geo.world.length; i += 2) p.push(this.toScreen(geo.world[i], geo.world[i + 1]));
    return p;
  }
  fillMesh(ctx, geo) {
    if (!geo.triangles) return;
    ctx.fillStyle = cssColor(geo.color, 1);
    ctx.globalAlpha *= 0.55;
    const p = this.screenPoints(geo);
    for (let t = 0; t < geo.triangles.length; t += 3) {
      const [a, b, c] = [geo.triangles[t], geo.triangles[t + 1], geo.triangles[t + 2]];
      if (!p[a] || !p[b] || !p[c]) continue;
      ctx.beginPath();
      ctx.moveTo(...p[a]);
      ctx.lineTo(...p[b]);
      ctx.lineTo(...p[c]);
      ctx.closePath();
      ctx.fill();
    }
  }
  strokeMesh(ctx, geo, highlighted) {
    const p = this.screenPoints(geo);
    ctx.strokeStyle = highlighted ? "#7fd4ff" : "rgba(255,255,255,.35)";
    ctx.lineWidth = 1;
    if (geo.triangles)
      for (let t = 0; t < geo.triangles.length; t += 3) {
        const [a, b, c] = [geo.triangles[t], geo.triangles[t + 1], geo.triangles[t + 2]];
        if (!p[a] || !p[b] || !p[c]) continue;
        ctx.beginPath();
        ctx.moveTo(...p[a]); ctx.lineTo(...p[b]); ctx.lineTo(...p[c]); ctx.closePath();
        ctx.stroke();
      }
  }
  // Affine (not perspective) texture mapping, one clipped triangle at a time.
  drawMesh(ctx, geo, img) {
    if (!img || !geo.uvs || !geo.triangles) return;
    const W = img.naturalWidth || img.width, H = img.naturalHeight || img.height;
    const p = this.screenPoints(geo);
    const uv = geo.uvs;
    const src = (i) => [uv[i * 2] * W, uv[i * 2 + 1] * H];
    const expand = (a, b, c) => {
      const cx = (a[0] + b[0] + c[0]) / 3, cy = (a[1] + b[1] + c[1]) / 3;
      const grow = (q) => [q[0] + (q[0] - cx) * 0.02, q[1] + (q[1] - cy) * 0.02];
      return [grow(a), grow(b), grow(c)];
    };
    for (let t = 0; t < geo.triangles.length; t += 3) {
      const i0 = geo.triangles[t], i1 = geo.triangles[t + 1], i2 = geo.triangles[t + 2];
      if (!p[i0] || !p[i1] || !p[i2]) continue;
      const [s0, s1, s2] = [src(i0), src(i1), src(i2)];
      const [d0, d1, d2] = expand(p[i0], p[i1], p[i2]);
      const den = (s1[0] - s0[0]) * (s2[1] - s0[1]) - (s2[0] - s0[0]) * (s1[1] - s0[1]);
      if (!den) continue;
      const a = ((d1[0] - d0[0]) * (s2[1] - s0[1]) - (d2[0] - d0[0]) * (s1[1] - s0[1])) / den;
      const b = ((d1[1] - d0[1]) * (s2[1] - s0[1]) - (d2[1] - d0[1]) * (s1[1] - s0[1])) / den;
      const c = ((d2[0] - d0[0]) * (s1[0] - s0[0]) - (d1[0] - d0[0]) * (s2[0] - s0[0])) / den;
      const d = ((d2[1] - d0[1]) * (s1[0] - s0[0]) - (d1[1] - d0[1]) * (s2[0] - s0[0])) / den;
      const e = d0[0] - a * s0[0] - c * s0[1];
      const f = d0[1] - b * s0[0] - d * s0[1];
      ctx.save();
      ctx.beginPath();
      ctx.moveTo(...p[i0]); ctx.lineTo(...p[i1]); ctx.lineTo(...p[i2]); ctx.closePath();
      ctx.clip();
      const dpr = window.devicePixelRatio || 1;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.transform(a, b, c, d, e, f);
      ctx.drawImage(img, 0, 0);
      ctx.restore();
    }
  }

  drawBones(ctx) {
    const st = this.state;
    ctx.save();
    ctx.lineWidth = 2;
    for (const bone of this.skeleton.order) {
      const [x, y] = this.toScreen(bone.worldX, bone.worldY);
      const tipX = bone.worldX + bone.a * (bone.length || 0);
      const tipY = bone.worldY + bone.c * (bone.length || 0);
      const [tx, ty] = this.toScreen(tipX, tipY);
      const sel = this.app.isSelected("bones", bone.data.name);
      const color = sel ? "#7fd4ff" : bone.data.color ? cssColor(parseColor(bone.data.color)) : "#e6e6e6";
      ctx.strokeStyle = color;
      ctx.beginPath();
      ctx.moveTo(x, y);
      if (bone.length) ctx.lineTo(tx, ty);
      ctx.stroke();
      // joint
      ctx.fillStyle = sel ? "#7fd4ff" : "#f2f2f2";
      ctx.beginPath();
      ctx.arc(x, y, bone.parent ? 3 : 5, 0, 7);
      ctx.fill();
      if (bone.length) {
        ctx.beginPath();
        ctx.arc(tx, ty, 2.5, 0, 7);
        ctx.fill();
      }
      if (st.boneNames) {
        ctx.fillStyle = "rgba(230,230,230,.8)";
        ctx.font = "11px monospace";
        ctx.fillText(bone.data.name, x + 6, y - 6);
      }
      if (sel && st.axes !== "none") this.drawAxes(ctx, bone);
    }
    ctx.restore();
  }

  drawAxes(ctx, bone) {
    const len = Math.max(bone.length || 24, 24);
    const [x, y] = this.toScreen(bone.worldX, bone.worldY);
    const axis = (ix, iy, color) => {
      const m = this.state.axes === "local" ? bone : this.state.axes === "world" ? { a: 1, b: 0, c: 0, d: 1 } : bone.parent || { a: 1, b: 0, c: 0, d: 1 };
      const vx = m.a * ix + m.b * iy, vy = m.c * ix + m.d * iy;
      const [ex, ey] = this.toScreen(bone.worldX + vx * len * 0.6, bone.worldY + vy * len * 0.6);
      ctx.strokeStyle = color;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.moveTo(x, y);
      ctx.lineTo(ex, ey);
      ctx.stroke();
    };
    axis(1, 0, "#ff6b6b");
    axis(0, 1, "#6bff8f");
  }

  drawGhosts(ctx) {
    const st = this.state;
    if (!st.ghosting?.enabled || !st.animation) return;
    const sk = this.app.skeleton;
    const step = st.ghosting.step || 1;
    const before = st.ghosting.before || 6;
    const after = st.ghosting.after || 6;
    const tmp = this.app.ghostSkeleton;
    ctx.save();
    for (let i = -before; i <= after; i++) {
      if (i === 0) continue;
      const t = this.app.state.time + i * step / this.app.fps;
      if (t < 0) continue;
      const tint = i < 0 ? st.ghosting.beforeTint : st.ghosting.afterTint;
      tmp.applyAnimation(st.animation, t);
      ctx.globalAlpha = 0.5;
      ctx.strokeStyle = cssColor(tint || [1, 0, 1, 0.5]);
      ctx.lineWidth = 1;
      for (const bone of tmp.order) {
        const [x, y] = this.toScreen(bone.worldX, bone.worldY);
        const [tx, ty] = this.toScreen(bone.worldX + bone.a * (bone.length || 0), bone.worldY + bone.c * (bone.length || 0));
        ctx.beginPath();
        ctx.moveTo(x, y);
        if (bone.length) ctx.lineTo(tx, ty);
        ctx.stroke();
      }
    }
    ctx.restore();
  }

  drawGizmo(ctx) {
    const st = this.state;
    if (st.mode !== "setup" && st.mode !== "animate") return;
    if (st.tool === "weights") {
      const [x, y] = this.toScreen(st.brush.x, st.brush.y);
      ctx.beginPath();
      ctx.arc(x, y, st.brush.radius * this.cam.zoom, 0, 7);
      ctx.strokeStyle = "#ffd479";
      ctx.setLineDash([3, 3]);
      ctx.stroke();
      ctx.setLineDash([]);
    }
    if (this.drag?.kind === "createBone") {
      const [x, y] = this.toScreen(this.drag.start[0], this.drag.start[1]);
      const [x2, y2] = this.toScreen(this.drag.cur[0], this.drag.cur[1]);
      ctx.strokeStyle = "#7fd4ff";
      ctx.setLineDash([5, 4]);
      ctx.beginPath();
      ctx.moveTo(x, y);
      ctx.lineTo(x2, y2);
      ctx.stroke();
      ctx.setLineDash([]);
    }
  }

  // --- hit testing ---------------------------------------------------------
  hitTest(wx, wy) {
    const sk = this.skeleton;
    const tol = HANDLE / this.cam.zoom;
    for (const slot of [...sk.drawOrderSlots()].reverse()) {
      const geo = sk.attachmentGeometry(slot);
      if (!geo || geo.type === "missing") continue;
      if (geo.matrix) {
        const m = geo.matrix, w = (geo.width || 32) / 2, h = (geo.height || 32) / 2;
        const poly = [[-w, -h], [w, -h], [w, h], [-w, h]].map(([u, v]) => [m.a * u + m.b * v + m.worldX, m.c * u + m.d * v + m.worldY]);
        if (inPoly(wx, wy, poly)) return { kind: "attachments", name: `${slot.data.name}/${geo.name}`, slot: slot.data.name, att: geo.name };
      } else if (geo.world?.length >= 6) {
        const poly = [];
        for (let i = 0; i < geo.world.length; i += 2) poly.push([geo.world[i], geo.world[i + 1]]);
        if (inPoly(wx, wy, poly)) return { kind: "attachments", name: `${slot.data.name}/${geo.name}`, slot: slot.data.name, att: geo.name };
      }
    }
    for (const bone of [...sk.order].reverse()) {
      const dx = bone.a * (bone.length || 0), dy = bone.c * (bone.length || 0);
      if (distToSegment(wx, wy, bone.worldX, bone.worldY, bone.worldX + dx, bone.worldY + dy) < tol)
        return { kind: "bones", name: bone.data.name };
    }
    return { kind: "slots", name: null };
  }

  // --- input ---------------------------------------------------------------
  bindInput() {
    const c = this.canvas;
    c.addEventListener("pointerdown", (e) => this.onDown(e));
    c.addEventListener("pointermove", (e) => this.onMove(e));
    window.addEventListener("pointerup", (e) => this.onUp(e));
    c.addEventListener("wheel", (e) => {
      e.preventDefault();
      const st = this.state;
      if (st.lockZoom) return this.app.render();
      const [mx, my] = this.mouse(e);
      const [wx, wy] = this.toWorld(mx, my);
      const factor = Math.exp(-e.deltaY * 0.0015);
      this.cam.zoom = clamp(this.cam.zoom * factor, 0.02, 40);
      if (st.zoomToMouse) {
        const [nx, ny] = this.toWorld(mx, my);
        this.cam.x += wx - nx;
        this.cam.y += wy - ny;
      }
      this.app.render();
    }, { passive: false });
    c.addEventListener("contextmenu", (e) => e.preventDefault());
  }

  mouse(e) {
    const r = this.canvas.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  }

  onDown(e) {
    if (this.preview) return;
    const app = this.app;
    const st = app.state;
    const [sx, sy] = this.mouse(e);
    const [wx, wy] = this.toWorld(sx, sy);
    this.canvas.setPointerCapture?.(e.pointerId);
    const panning = e.button === 1 || e.button === 2 || app.key("j") || st.panMode;
    if (panning) {
      this.drag = { kind: "pan", sx, sy, cam: { ...this.cam } };
      return;
    }
    // Edit-mesh modes take over the viewport while active.
    if (st.mesh.mode !== "off") {
      const index = app.meshVertexHit(wx, wy);
      if (st.mesh.mode === "create") {
        app.pushUndo();
        app.meshAdd(wx, wy);
        app.render();
        return;
      }
      if (st.mesh.mode === "delete") {
        if (index >= 0) {
          app.pushUndo();
          app.meshDelete(index);
          app.render();
        }
        return;
      }
      if (index >= 0) {
        app.pushUndo();
        if (e.shiftKey) {
          const sel = app.state.mesh.selected;
          if (!sel.includes(index)) sel.push(index);
        } else app.state.mesh.selected = [index];
        app.renderMeshTools();
        this.drag = { kind: "meshVertex", index };
        app.render();
      }
      return;
    }
    const hit = this.hitTest(wx, wy);
    if (hit.name) app.select(hit.kind, hit.name, e.shiftKey);
    else if (!e.shiftKey) app.clearSelection();

    if (st.tool === "create") {
      const parent = app.selectedName("bones") || this.project.bones[0]?.name;
      const pbone = app.skeleton.boneByName.get(parent);
      const [lpx, lpy] = pbone ? worldToParent(pbone, wx, wy) : [wx, wy];
      this.drag = { kind: "createBone", parent, start: [lpx, lpy], cur: [lpx, lpy], bone: null };
      return;
    }
    const bone = app.selectedName("bones") ? app.skeleton.boneByName.get(app.selectedName("bones")) : null;
    if (!bone) return;
    if (st.tool === "rotate" || st.tool === "pose") {
      app.pushUndo();
      this.drag = { kind: "rotate", bone, start: Math.atan2(wy - bone.worldY, wx - bone.worldX), base: app.editTarget(bone).rotation };
    } else if (st.tool === "translate") {
      app.pushUndo();
      const [lx, ly] = worldToParent(bone, wx, wy);
      const t = app.editTarget(bone);
      this.drag = { kind: "translate", bone, off: [t.x - lx, t.y - ly] };
    } else if (st.tool === "scale") {
      app.pushUndo();
      const base = Math.hypot(wx - bone.worldX, wy - bone.worldY) || 1e-3;
      const t = app.editTarget(bone);
      this.drag = { kind: "scale", bone, base, sx0: t.scaleX, sy0: t.scaleY };
    } else if (st.tool === "weights") {
      app.pushUndo();
      this.drag = { kind: "weights", painting: true, last: [wx, wy] };
      app.paintWeights(wx, wy, st.brush);
    }
  }

  onMove(e) {
    if (this.preview) return;
    const app = this.app;
    const [sx, sy] = this.mouse(e);
    const [wx, wy] = this.toWorld(sx, sy);
    app.state.brush.x = wx;
    app.state.brush.y = wy;
    if (!this.drag) {
      const hit = this.hitTest(wx, wy);
      this.hover = hit.name ? hit : null;
      app.setHover(this.hover);
      return;
    }
    const d = this.drag;
    if (d.kind === "pan") {
      this.cam.x = d.cam.x - (sx - d.sx) / this.cam.zoom;
      this.cam.y = d.cam.y + (sy - d.sy) / this.cam.zoom;
    } else if (d.kind === "createBone") {
      const pb = app.skeleton.boneByName.get(d.parent);
      d.cur = pb ? worldToParent(pb, wx, wy) : [wx, wy];
      this.growChain(app, d);
    } else if (d.kind === "rotate") {
      const angle = Math.atan2(wy - d.bone.worldY, wx - d.bone.worldX);
      const delta = ((angle - d.start) * 180) / Math.PI;
      app.editTarget(d.bone).rotation = d.base + delta;
      app.afterEdit();
    } else if (d.kind === "translate") {
      const [lx, ly] = worldToParent(d.bone, wx, wy);
      const t = app.editTarget(d.bone);
      t.x = lx + d.off[0];
      t.y = ly + d.off[1];
      app.afterEdit();
    } else if (d.kind === "scale") {
      const f = clamp(Math.hypot(wx - d.bone.worldX, wy - d.bone.worldY) / d.base, -20, 20);
      const t = app.editTarget(d.bone);
      t.scaleX = d.sx0 * f;
      t.scaleY = d.sy0 * f;
      app.afterEdit();
    } else if (d.kind === "meshVertex") {
      app.meshMove(d.index, wx, wy);
      app.renderMeshTools();
    } else if (d.kind === "weights" && d.painting) {
      app.paintWeights(wx, wy, app.state.brush, d.last);
      d.last = [wx, wy];
      app.render();
    }
    app.render();
  }

  growChain(app, d) {
    const len = Math.hypot(d.cur[0] - d.start[0], d.cur[1] - d.start[1]);
    d.bone = app.createBoneDrag(d.parent, d.start, d.cur, len);
    app.afterEdit();
  }

  onUp() {
    if (this.preview) return;
    const d = this.drag;
    this.drag = null;
    if (!d) return;
    if (d.kind === "meshVertex") return this.app.afterMeshEdit();
    if (d.kind === "createBone" && d.bone) this.app.finishCreateBone(d.bone);
    else if (d.kind && d.kind !== "pan") this.app.afterEditCommit();
    this.app.render();
  }
}

function inPoly(x, y, poly) {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i], [xj, yj] = poly[j];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

function distToSegment(px, py, x1, y1, x2, y2) {
  const dx = x2 - x1, dy = y2 - y1;
  const len = dx * dx + dy * dy;
  const t = len ? clamp(((px - x1) * dx + (py - y1) * dy) / len, 0, 1) : 0;
  return Math.hypot(px - (x1 + t * dx), py - (y1 + t * dy));
}
