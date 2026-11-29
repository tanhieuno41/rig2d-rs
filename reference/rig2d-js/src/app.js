// rig2d — application shell: panels, timeline, transport, undo, file IO, shortcuts.
import * as M from "./model.js";
import { Skeleton, parseColor, formatColor, cssColor, clamp, animationDuration, evalProp } from "./runtime.js";
import * as IO from "./io.js";
import * as OPS from "./ops.js";
import { View } from "./editor.js";
import { Graph } from "./graph.js";

const $ = (id) => document.getElementById(id);
const fmt = (v) => (typeof v === "number" ? Math.round(v * 1000) / 1000 : v ?? "");

class App {
  constructor() {
    this.images = new Map();
    this.undoStack = [];
    this.redoStack = [];
    this.keys = new Set();
    this.editMap = {};
    this.hover = null;
    this.fps = 30;
    this.state = {
      mode: "setup",
      tool: "translate",
      axes: "local",
      animation: null,
      previewAnimation: null,
      time: 0,
      playing: false,
      playback: "forward",
      speed: 1,
      loop: true,
      loopStart: 0,
      loopEnd: 0,
      autoKey: false,
      ppf: 28,
      lockZoom: false,
      zoomToMouse: true,
      panMode: false,
      showBones: true,
      boneNames: false,
      showImages: true,
      imageNames: false,
      meshes: true,
      bgType: "checkers",
      bgColor: [0.09, 0.09, 0.1, 1],
      bgGradientColor: [0.16, 0.17, 0.19, 0.6],
      bgSize: 50,
      pixelGrid: false,
      selection: { kind: null, name: null, items: [] },
      selectedKeys: [],
      curve: "linear",
      bottomTab: "dopesheet",
      mesh: { mode: "off", selected: [], soft: false },
      brush: { x: 0, y: 0, radius: 28, strength: 0.25, mode: "add", bone: null },
      ghosting: { enabled: false, before: 4, after: 4, step: 2, beforeTint: [1, 0.25, 0.25, 0.45], afterTint: [0.3, 1, 0.4, 0.45] },
    };
    this.project = OPS.demoRig();
    this.skeleton = new Skeleton(this.project);
    this.previewSkeleton = new Skeleton(this.project);
    this.ghostSkeleton = new Skeleton(this.project);
    this.state.animation = Object.keys(this.project.animations)[0] || null;
    this.state.loopEnd = animationDuration(this.project, this.state.animation);
    this.view = new View($("editor"), this);
    this.preview = new View($("preview"), this, { preview: true });
    this.graph = new Graph($("graph"), this);
    this.bind();
    this.refresh();
    this.view.fit();
    this.last = performance.now();
    this.stepAcc = 0;
    requestAnimationFrame((t) => this.tick(t));
  }

  // --- selection -----------------------------------------------------------
  isSelected(kind, name) {
    return this.state.selection.items.some((i) => i.kind === kind && i.name === name);
  }
  selectedName(kind) {
    const item = this.state.selection.items.find((i) => i.kind === kind);
    return item?.name || null;
  }
  select(kind, name, additive) {
    if (!name) return;
    const items = additive ? [...this.state.selection.items] : [];
    const i = items.findIndex((x) => x.kind === kind && x.name === name);
    if (i >= 0 && additive) items.splice(i, 1);
    else if (i < 0) items.push({ kind, name });
    this.state.selection = { kind, name, items };
    if (additive && items.length) this.state.selection.name = items[items.length - 1].name;
    this.state.brush.bone = kind === "bones" ? name : this.state.brush.bone;
    this.refresh();
  }
  clearSelection() {
    this.state.selection = { kind: null, name: null, items: [] };
    this.refresh();
  }
  setHover(hit) {
    if (JSON.stringify(hit) === JSON.stringify(this.hover)) return;
    this.hover = hit;
    this.renderHud();
  }

  // --- edit plumbing -------------------------------------------------------
  pushUndo() {
    this.undoStack.push(JSON.stringify(this.project));
    if (this.undoStack.length > 60) this.undoStack.shift();
    this.redoStack.length = 0;
  }
  undo() {
    if (!this.undoStack.length) return;
    this.redoStack.push(JSON.stringify(this.project));
    this.project = IO.normalizeProject(JSON.parse(this.undoStack.pop()), this.project.editor.name);
    this.rebuild();
  }
  redo() {
    if (!this.redoStack.length) return;
    this.undoStack.push(JSON.stringify(this.project));
    this.project = IO.normalizeProject(JSON.parse(this.redoStack.pop()), this.project.editor.name);
    this.rebuild();
  }
  editTarget(bone) {
    const setup = this.state.mode === "setup";
    const src = setup ? Object.assign({}, bone.setup, bone.data) : bone;
    return (this.editMap[bone.data.name] = {
      bone,
      setup,
      x: src.x ?? 0,
      y: src.y ?? 0,
      rotation: src.rotation ?? 0,
      scaleX: src.scaleX ?? 1,
      scaleY: src.scaleY ?? 1,
    });
  }
  afterEdit() {
    for (const t of Object.values(this.editMap)) {
      const b = t.bone;
      Object.assign(b, { x: t.x, y: t.y, rotation: t.rotation, scaleX: t.scaleX, scaleY: t.scaleY });
      if (t.setup) {
        Object.assign(b.data, { x: t.x, y: t.y, rotation: t.rotation, scaleX: t.scaleX, scaleY: t.scaleY });
        Object.assign(b.setup, { x: t.x, y: t.y, rotation: t.rotation, scaleX: t.scaleX, scaleY: t.scaleY });
      }
    }
    this.skeleton.updateWorldTransform();
  }
  afterEditCommit() {
    this.editMap = {};
    if (this.state.mode === "animate" && this.state.autoKey) this.keyEdited();
    this.refresh();
  }
  key(name) {
    return this.keys.has(name.toLowerCase());
  }

  createBoneDrag(parentName, start, cur, len) {
    if (!this.dragBone) {
      this.pushUndo();
      const parent = this.project.bones.find((b) => b.name === parentName);
      const base = parent ? (parent.name === "root" ? "bone" : parent.name + "2") : "bone";
      this.dragBone = M.addBone(this.project, { name: base, parent: parentName, x: start[0], y: start[1] });
    }
    const b = this.dragBone;
    b.x = Math.round(start[0] * 100) / 100;
    b.y = Math.round(start[1] * 100) / 100;
    b.rotation = Math.round((Math.atan2(cur[1] - start[1], cur[0] - start[0]) * 180) / Math.PI * 100) / 100;
    b.length = Math.round(len * 100) / 100;
    this.rebuild();
    return b;
  }
  finishCreateBone(bone) {
    this.dragBone = null;
    this.select("bones", bone.name);
  }
  paintWeights(wx, wy, brush, last) {
    const slotName = this.selectedName("slots") || this.selectedName("attachments")?.split("/")[0];
    const slot = this.skeleton.slotByName.get(slotName);
    if (!slot || !brush.bone) return;
    const found = this.skeleton.attachment(slot);
    if (!found?.att) return;
    const n = OPS.paintWeights(this.skeleton, slot, found.att, wx, wy, brush, last);
    if (n) this.renderHud();
  }

  // --- lifecycle -----------------------------------------------------------
  // A selection can outlive its object (undo, delete, import) — prune it first.
  exists(kind, name) {
    const p = this.project;
    switch (kind) {
      case "bones": return !!M.findBone(p, name);
      case "slots": return !!M.findSlot(p, name);
      case "attachments": {
        const [slot, att] = String(name).split("/");
        return !!M.findAttachment(p, slot, att);
      }
      case "animations": return !!p.animations[name];
      case "skins": return p.skins.some((s) => s.name === name);
      case "events": return p.events.some((e) => e.name === name);
      case "ik": case "transform": case "path": case "physics": return (p[kind] || []).some((c) => c.name === name);
      default: return false;
    }
  }
  rebuild() {
    const anim = this.state.animation;
    this.skeleton = new Skeleton(this.project);
    this.previewSkeleton = new Skeleton(this.project);
    this.ghostSkeleton = new Skeleton(this.project);
    this.state.animation = this.project.animations[anim] ? anim : Object.keys(this.project.animations)[0] || null;
    this.state.loopEnd = animationDuration(this.project, this.state.animation);
    this.state.selectedKeys = [];
    const sel = this.state.selection;
    const items = sel.items.filter((i) => this.exists(i.kind, i.name));
    if (items.length !== sel.items.length) {
      const last = items[items.length - 1] || null;
      this.state.selection = { kind: last?.kind || null, name: last?.name || null, items };
    }
    this.refresh();
  }
  loadProject(project, name) {
    this.project = IO.normalizeProject(project, name || project?.editor?.name || "project");
    this.undoStack = [];
    this.redoStack = [];
    this.state.time = 0;
    this.state.playing = false;
    this.rebuild();
    this.view.fit();
  }
  applyPose() {
    const st = this.state;
    if (st.mode === "setup" || !st.animation) {
      this.skeleton.setToSetupPose();
      this.skeleton.updateWorldTransform();
    } else this.skeleton.applyAnimation(st.animation, st.time);
    const pv = st.previewAnimation || st.animation;
    if (st.mode === "setup" || !pv) {
      this.previewSkeleton.setToSetupPose();
      this.previewSkeleton.updateWorldTransform();
    } else this.previewSkeleton.applyAnimation(pv, st.time);
  }
  animationEnd() {
    return animationDuration(this.project, this.state.animation) || 0;
  }
  tick(now) {
    const dt = Math.min((now - this.last) / 1000, 0.1);
    this.last = now;
    const st = this.state;
    if (st.playing && st.animation) {
      const dir = st.playback === "backward" ? -1 : 1;
      const start = st.loopStart || 0;
      const end = st.loopEnd || this.animationEnd();
      if (st.playback === "stepped") {
        const step = 1 / this.fps;
        this.stepAcc += dt * st.speed;
        while (this.stepAcc >= step) {
          this.stepAcc -= step;
          st.time += step * dir;
        }
      } else st.time += dt * st.speed * dir;
      if (st.time >= end) {
        if (st.loop) st.time = start;
        else (st.time = end), (st.playing = false);
      } else if (st.time <= start && dir < 0) {
        if (st.loop) st.time = end;
        else (st.time = start), (st.playing = false);
      }
    }
    this.applyPose();
    this.view.render();
    this.preview.render();
    if (st.bottomTab === "graph") this.graph.render();
    this.updatePlayhead();
    requestAnimationFrame((t) => this.tick(t));
  }
  render() {
    this.view.render();
    this.preview.render();
    if (this.state.bottomTab === "graph") this.graph.render();
    this.updatePlayhead();
  }

  // --- panels --------------------------------------------------------------
  refresh() {
    this.renderTools();
    this.renderTree();
    this.renderProps();
    this.renderAnims();
    this.renderWeights();
    this.renderGhosting();
    this.renderMeshTools();
    this.renderSlotColor();
    this.renderMetrics();
    this.renderBottom();
    this.renderTransport();
    this.renderHud();
    this.view.render();
    this.preview.render();
  }

  // Dopesheet and Graph share the bottom pane, so they are tabs rather than two panes.
  renderBottom() {
    const graph = this.state.bottomTab === "graph";
    $("timeline").style.display = graph ? "none" : "flex";
    $("graph-pane").style.display = graph ? "flex" : "none";
    $("graph-toolbar").style.display = graph ? "flex" : "none";
    for (const b of document.querySelectorAll("[data-tab]")) b.classList.toggle("on", b.dataset.tab === this.state.bottomTab);
    if (graph) {
      this.renderGraphToolbar();
      $("anim-label").textContent = this.state.animation ? `${this.state.animation} · graph` : "no animation";
      this.graph.render();
    } else this.renderTimeline();
  }
  renderGraphToolbar() {
    const sel = this.state.selectedKeys.length;
    $("graph-toolbar").innerHTML = `
      ${["auto", "flat", "stepped", "linear"].map((m) => `<button data-gcurve="${m}">${m}</button>`).join("")}
      <button data-act="graphFrame">frame all</button>
      <button data-act="delKey" class="danger">delete key</button>
      <button data-act="dopesheet">keys tab</button>
      <span class="muted">${sel ? `${sel} key selected` : "select a key to drag its value / handles"} · shift-click adds a key</span>`;
  }

  renderTransport() {
    $("mode").textContent = this.state.mode === "setup" ? "Setup" : "Animate";
    $("mode").classList.toggle("on", this.state.mode === "animate");
    $("play").textContent = this.state.playing ? "❚❚" : "▶";
    $("playBack").classList.toggle("on", this.state.playing && this.state.playback === "backward");
    $("stepped").classList.toggle("on", this.state.playback === "stepped");
    $("speed").value = String(this.state.speed);
    $("autokey").classList.toggle("on", this.state.autoKey);
    $("loop").classList.toggle("on", this.state.loop);
    const sel = $("animation");
    const names = Object.keys(this.project.animations);
    if (sel.dataset.names !== names.join("|")) {
      sel.dataset.names = names.join("|");
      sel.innerHTML = names.map((n) => `<option ${n === this.state.animation ? "selected" : ""}>${n}</option>`).join("");
    } else sel.value = this.state.animation || "";
    const end = this.state.loopEnd || animationDuration(this.project, this.state.animation) || 1;
    $("time").max = end;
    $("time").value = this.state.time;
    $("fps").value = this.fps;
  }

  renderTools() {
    const tools = [["translate", "Translate", "V"], ["rotate", "Rotate", "C"], ["scale", "Scale", "X"], ["pose", "Pose", "B"], ["create", "Create", "N"], ["weights", "Weights", "G"]];
    $("tools").innerHTML = tools
      .map(([id, label, key]) => `<button data-tool="${id}" class="${this.state.tool === id ? "on" : ""}" title="${label} (${key})">${label}</button>`)
      .join("") +
      `<select id="axes" title="Axis space">${["local", "parent", "world", "none"].map((a) => `<option ${this.state.axes === a ? "selected" : ""}>${a}</option>`).join("")}</select>`;
  }

  renderOptions() {
    const st = this.state;
    const box = (label, key, title) => `<label class="chk" title="${title}"><input type="checkbox" data-opt="${key}" ${st[key] ? "checked" : ""}><span>${label}</span></label>`;
    $("options").innerHTML =
      box("Bones", "showBones", "Show bones (ctrl+B)") +
      box("Bone names", "boneNames", "Bone names") +
      box("Images", "showImages", "Show images (ctrl+I)") +
      box("Meshes", "meshes", "Show mesh wireframes") +
      box("Pixel grid", "pixelGrid", "Pixel grid") +
      `<select id="bgtype" title="Background">${["checkers", "solid", "gradient"].map((b) => `<option ${st.bgType === b ? "selected" : ""}>${b}</option>`).join("")}</select>`;
  }

  renderTree() {
    const p = this.project;
    const row = (kind, name, depth, extra = "") =>
      `<div class="row ${this.isSelected(kind, name) ? "sel" : ""} ${this.hoverMatch(kind, name) ? "hov" : ""}" data-kind="${kind}" data-name="${name}" style="padding-left:${6 + depth * 12}px">${extra}${name}</div>`;
    const boneRow = (b, depth) => {
      const kids = p.bones.filter((c) => c.parent === b.name);
      return row("bones", b.name, depth) + kids.map((c) => boneRow(c, depth + 1)).join("");
    };
    const roots = p.bones.filter((b) => !b.parent || !p.bones.some((o) => o.name === b.parent));
    const skin = M.findSkin(p);
    const atts = Object.entries(skin.attachments || {});
    $("tree").innerHTML = `
      <div class="group">Bones <button data-add="bone" title="New bone">+</button></div>
      ${roots.map((b) => boneRow(b, 0)).join("")}
      <div class="group">Slots <button data-add="slot" title="New slot">+</button></div>
      ${p.slots.map((s) => row("slots", s.name, 1, `<span class="dot" style="background:${cssColor(parseColor(s.color))}"></span>`)).join("")}
      <div class="group">Constraints <button data-add="ik" title="New IK">+IK</button> <button data-add="transform" title="New transform">+T</button> <button data-add="path" title="New path">+P</button></div>
      ${["ik", "transform", "path", "physics"].flatMap((k) => (p[k] || []).map((c) => row(k, c.name, 1, `<span class="tag">${k}</span>`))).join("")}
      <div class="group">Attachments (${skin.name})</div>
      ${atts.map(([slot, group]) => Object.keys(group).map((a) => row("attachments", `${slot}/${a}`, 1)).join("")).join("")}
      <div class="group">Skins <button data-add="skin" title="New skin">+</button></div>
      ${p.skins.map((s) => `<div class="row ${s.name === p.editor.activeSkin ? "sel" : ""}" data-kind="skins" data-name="${s.name}" style="padding-left:18px">${s.name}</div>`).join("")}
      <div class="group">Events <button data-add="event" title="New event">+</button></div>
      ${p.events.map((e) => `<div class="row" data-kind="events" data-name="${e.name}" style="padding-left:18px">${e.name}</div>`).join("")}
    `;
  }
  hoverMatch(kind, name) {
    if (!this.hover) return false;
    if (kind === "attachments") return `${this.hover.slot}/${this.hover.att}` === name;
    return this.hover.kind === kind && this.hover.name === name;
  }

  renderProps() {
    const { kind, name } = this.state.selection;
    const p = this.project;
    const num = (label, value, set, step = 1) => `<label class="f"><span>${label}</span><input type="number" step="${step}" value="${fmt(value)}" data-set="${set}"></label>`;
    const chk = (label, on, set) => `<label class="f chk"><input type="checkbox" data-set="${set}" ${on ? "checked" : ""}><span>${label}</span></label>`;
    const txt = (label, value, set) => `<label class="f"><span>${label}</span><input type="text" value="${value ?? ""}" data-set="${set}"></label>`;
    const sel = (label, value, set, options) => `<label class="f"><span>${label}</span><select data-set="${set}">${options.map((o) => `<option ${o === value ? "selected" : ""}>${o}</option>`).join("")}</select></label>`;
    const color = (label, value, set) => `<label class="f"><span>${label}</span><input type="color" value="#${(value || "ffffffff").slice(0, 6)}" data-set="${set}"><input type="text" class="mini" value="${value || ""}" data-set="${set}"></label>`;
    let html = `<div class="muted">${kind ? kind + " · " + name : "nothing selected"}</div>`;
    if (!kind || !name) {
      $("props").innerHTML = html + num("skeleton fps", this.project.skeleton.fps || 30, "skeleton.fps");
      return;
    }
    if (kind === "bones") {
      const b = M.findBone(p, name);
      html += txt("name", b.name, "bone.name");
      html += sel("parent", b.parent || "", "bone.parent", [""].concat(p.bones.filter((o) => o.name !== name).map((o) => o.name)));
      html += num("length", b.length || 0, "bone.length");
      html += num("x", b.x || 0, "bone.x", 0.1) + num("y", b.y || 0, "bone.y", 0.1);
      html += num("rotation", b.rotation || 0, "bone.rotation", 0.5);
      html += num("scaleX", b.scaleX ?? 1, "bone.scaleX", 0.05) + num("scaleY", b.scaleY ?? 1, "bone.scaleY", 0.05);
      html += num("shearX", b.shearX || 0, "bone.shearX", 0.5) + num("shearY", b.shearY || 0, "bone.shearY", 0.5);
      html += chk("inherit rotation", b.inheritRotation !== false, "bone.inheritRotation");
      html += chk("inherit scale", b.inheritScale !== false, "bone.inheritScale");
      html += sel("transform", b.transform || "normal", "bone.transform", ["normal", "onlyTranslation", "noRotationOrReflection", "noScale", "noScaleOrReflection"]);
      html += color("color", b.color || "", "bone.color");
    } else if (kind === "slots") {
      const s = M.findSlot(p, name);
      const atts = Object.keys(M.skinAttachments(p, null, name));
      html += txt("name", s.name, "slot.name");
      html += sel("bone", s.bone, "slot.bone", p.bones.map((b) => b.name));
      html += sel("attachment", s.attachment || "", "slot.attachment", [""].concat(atts));
      html += sel("blend", s.blend || "normal", "slot.blend", ["normal", "add", "multiply", "screen"]);
      html += color("color", s.color || "ffffffff", "slot.color");
      html += color("dark", s.dark || "", "slot.dark");
      html += `<div class="btns"><button data-act="orderUp">Draw order +</button><button data-act="orderDown">Draw order −</button></div>`;
    } else if (kind === "attachments") {
      const [slotName, attName] = name.split("/");
      const att = M.findAttachment(p, slotName, attName);
      if (!att) html += `<div class="muted">missing</div>`;
      else {
        html += `<div class="muted">type: ${att.type || "region"}</div>`;
        if (att.type === "region" || !att.type) {
          html += num("x", att.x || 0, "att.x", 0.5) + num("y", att.y || 0, "att.y", 0.5);
          html += num("rotation", att.rotation || 0, "att.rotation", 0.5);
          html += num("scaleX", att.scaleX ?? 1, "att.scaleX", 0.05) + num("scaleY", att.scaleY ?? 1, "att.scaleY", 0.05);
          html += num("width", att.width || 0, "att.width") + num("height", att.height || 0, "att.height");
          html += chk("to mesh", false, "att.toMesh");
        } else {
          const verts = att.type?.startsWith("weighted") ? OPS.parseWeightGroups(att).length : (att.vertices?.length || 0) / 2;
          html += `<div class="muted">verts ${verts}, tris ${(att.triangles?.length || 0) / 3}${att.bones ? `, bones ${att.bones.length}` : ""}</div>`;
        }
        html += txt("path (image)", att.path || "", "att.path");
        html += color("color", att.color || "", "att.color");
      }
    } else if (kind === "animations") {
      const a = p.animations[name];
      html += txt("name", name, "anim.name");
      html += num("duration (s)", a.duration ?? animationDuration(p, name), "anim.duration", 0.05);
    } else if (kind === "skins") {
      html += txt("name", name, "skin.name");
      html += `<div class="muted">${Object.keys(M.findSkin(p, name).attachments).length} slots with attachments</div>`;
    } else if (kind === "ik") {
      const c = M.findConstraint(p, "ik", name);
      html += txt("name", c.name, "con.name");
      html += sel("target", c.target, "con.target", p.bones.map((b) => b.name));
      html += `<div class="muted">bones: ${(c.bones || []).join(", ")}</div>`;
      html += num("order", c.order || 0, "con.order");
      html += num("mix", c.mix ?? 1, "con.mix", 0.05);
      html += num("softness", c.softness || 0, "con.softness", 0.05);
      html += chk("bend positive", c.bendPositive !== false, "con.bendPositive");
      html += num("compress", c.compress || 0, "con.compress", 0.05) + num("stretch", c.stretch || 0, "con.stretch", 0.05);
    } else if (kind === "transform" || kind === "path") {
      const c = M.findConstraint(p, kind, name);
      html += txt("name", c.name, "con.name");
      const targets = kind === "path" ? p.slots.map((s) => s.name) : p.bones.map((b) => b.name);
      html += sel("target", c.target, "con.target", targets);
      html += `<div class="muted">bones: ${(c.bones || []).join(", ")}</div>`;
      html += num("order", c.order || 0, "con.order");
      if (kind === "path") {
        html += sel("positionMode", c.positionMode || "fixed", "con.positionMode", ["fixed", "percent"]);
        html += sel("spacingMode", c.spacingMode || "length", "con.spacingMode", ["length", "fixed", "percent"]);
        html += sel("rotateMode", c.rotateMode || "tangent", "con.rotateMode", ["tangent", "chain", "chainScale"]);
        html += num("position", c.position || 0, "con.position", 0.5) + num("spacing", c.spacing || 0, "con.spacing", 0.5);
        html += num("rotateMix", c.rotateMix ?? 1, "con.rotateMix", 0.05) + num("translateMix", c.translateMix ?? 1, "con.translateMix", 0.05);
      } else {
        html += num("rotation", c.rotation || 0, "con.rotation", 0.5);
        html += num("rotateMix", c.rotateMix || 0, "con.rotateMix", 0.05) + num("translateMix", c.translateMix || 0, "con.translateMix", 0.05);
        html += num("scaleMix", c.scaleMix || 0, "con.scaleMix", 0.05) + num("shearMix", c.shearMix || 0, "con.shearMix", 0.05);
        html += chk("relative", !!c.relative, "con.relative");
        html += chk("local", !!c.local, "con.local");
      }
    } else if (kind === "physics") {
      html += `<div class="muted">physics constraints are parsed and exported, but not simulated yet — see FEATURES.md</div>`;
    } else if (kind === "events") {
      const e = p.events.find((x) => x.name === name);
      html += txt("name", e.name, "event.name");
      html += num("int", e.int ?? 0, "event.int") + num("float", e.float ?? 0, "event.float", 0.1);
      html += txt("string", e.string || "", "event.string");
    }
    html += `<div class="btns"><button data-act="rename">Rename</button><button data-act="duplicate">Duplicate</button><button data-act="delete" class="danger">Delete</button></div>`;
    $("props").innerHTML = html;
  }

  renderAnims() {
    const p = this.project;
    $("anims").innerHTML =
      `<div class="btns"><button data-act="newAnim">New</button><button data-act="dupAnim">Duplicate</button><button data-act="delAnim" class="danger">Delete</button></div>` +
      Object.entries(p.animations)
        .map(([name, a]) => `<div class="row ${name === this.state.animation ? "sel" : ""}" data-kind="animations" data-name="${name}">${name} <span class="muted">${animationDuration(p, name).toFixed(2)}s</span></div>`)
        .join("") +
      `<label class="f"><span>preview anim</span><select data-set="state.previewAnimation">${[""]. concat(Object.keys(p.animations)).map((n) => `<option ${(this.state.previewAnimation || "") === n ? "selected" : ""}>${n}</option>`).join("")}</select></label>`;
  }

  renderWeights() {
    const brush = this.state.brush;
    const slots = this.project.slots.map((s) => s.name);
    $("weights").innerHTML = `
      <div class="btns">${["add", "replace", "remove"].map((m) => `<button data-brush="${m}" class="${brush.mode === m ? "on" : ""}">${m}</button>`).join("")}</div>
      <label class="f"><span>bone</span><select data-set="brush.bone"><option value="">—</option>${this.project.bones.map((b) => `<option ${brush.bone === b.name ? "selected" : ""}>${b.name}</option>`).join("")}</select></label>
      <label class="f"><span>slot</span><select data-set="state.slotPick"><option value="">—</option>${slots.map((s) => `<option ${this.selectedName("slots") === s ? "selected" : ""}>${s}</option>`).join("")}</select></label>
      <label class="f"><span>radius</span><input type="range" min="2" max="200" value="${brush.radius}" data-set="brush.radius"></label>
      <label class="f"><span>strength</span><input type="range" min="0.02" max="1" step="0.02" value="${brush.strength}" data-set="brush.strength"></label>
      <div class="btns"><button data-act="autoBind">Auto bind weights</button></div>
      <div class="muted">Select a slot whose attachment is a weighted mesh, pick a bone, then drag in the viewport with the Weights tool (G).</div>`;
  }

  renderGhosting() {
    const g = this.state.ghosting;
    $("ghost").innerHTML = `
      <label class="f chk"><input type="checkbox" data-set="ghost.enabled" ${g.enabled ? "checked" : ""}><span>enabled (I)</span></label>
      <label class="f"><span>before</span><input type="number" min="0" max="30" value="${g.before}" data-set="ghost.before"></label>
      <label class="f"><span>after</span><input type="number" min="0" max="30" value="${g.after}" data-set="ghost.after"></label>
      <label class="f"><span>step</span><input type="number" min="1" max="10" value="${g.step}" data-set="ghost.step"></label>`;
  }

  renderMeshTools() {
    const name = this.selectedName("attachments");
    const ctx = this.meshContext();
    const m = this.state.mesh;
    const editable = !!ctx && OPS.meshEditable(ctx.att);
    const verts = ctx?.att?.vertices ? (ctx.att.type?.startsWith("weighted") ? OPS.parseWeightGroups(ctx.att).length : ctx.att.vertices.length / 2) : 0;
    $("meshtools").innerHTML = `
      <div class="btns"><button data-act="toMesh" ${name ? "" : "disabled"}>Region → mesh</button><button data-act="autoBind" ${name ? "" : "disabled"}>Auto bind</button></div>
      <div class="btns">${["off", "modify", "create", "delete"].map((mode) => `<button data-mesh="${mode}" class="${m.mode === mode ? "on" : ""}">${mode}</button>`).join("")}</div>
      <div class="btns">
        <button data-act="meshTriangulate" ${editable ? "" : "disabled"}>Triangulate</button>
        <button data-act="meshSelectAll" ${editable ? "" : "disabled"}>Select all</button>
        <button data-act="meshDeleteSelected" ${editable && m.selected.length ? "" : "disabled"}>Delete selected</button>
      </div>
      <div class="muted">${!ctx ? "select a slot whose attachment is a mesh" : !OPS.meshEditable(ctx.att) ? `${ctx.att.type}: weighted meshes have no single vertex position — unbind to edit vertices` : `${verts} vertices, ${(ctx.att.triangles?.length || 0) / 3} triangles, ${m.selected.length} selected`}</div>
      <div class="muted">modify: drag a vertex · create: click to append · delete: click a vertex (del removes the selection)</div>`;
  }

  // Selected slot/attachment resolved to an editable mesh, if any.
  meshContext() {
    const attName = this.selectedName("attachments");
    let slotName = this.selectedName("slots");
    let att = null;
    if (attName) {
      [slotName, att] = attName.split("/");
      att = M.findAttachment(this.project, slotName, att);
    } else if (slotName) {
      const found = this.skeleton.attachment(this.skeleton.slotByName.get(slotName));
      att = found?.att || null;
    }
    if (!slotName || !att?.vertices) return null;
    return { slot: this.skeleton.slotByName.get(slotName), slotName, att };
  }
  meshVertexHit(wx, wy, radiusPx = 8) {
    const ctx = this.meshContext();
    if (!ctx || !OPS.meshEditable(ctx.att)) return -1;
    return OPS.meshVertexAt(this.skeleton, ctx.slot, ctx.att, wx, wy, radiusPx / this.view.cam.zoom);
  }
  meshMove(index, wx, wy) {
    const ctx = this.meshContext();
    if (ctx) OPS.moveMeshVertex(this.skeleton, ctx.slot, ctx.att, index, wx, wy);
  }
  meshAdd(wx, wy) {
    const ctx = this.meshContext();
    if (!ctx) return;
    const i = OPS.addMeshVertex(this.skeleton, ctx.slot, ctx.att, wx, wy);
    if (i >= 0) this.state.mesh.selected = [i];
  }
  meshDelete(index) {
    const ctx = this.meshContext();
    if (ctx && OPS.deleteMeshVertex(ctx.att, index)) this.state.mesh.selected = [];
  }
  afterMeshEdit() {
    this.rebuild();
  }

  renderSlotColor() {
    const name = this.selectedName("slots");
    const slot = name ? M.findSlot(this.project, name) : null;
    $("slotcolor").innerHTML = slot
      ? `<label class="f"><span>${slot.name}</span><input type="color" value="#${(slot.color || "ffffffff").slice(0, 6)}" data-set="slot.color"><input type="text" class="mini" value="${slot.color || "ffffffff"}" data-set="slot.color"></label>
         <div class="btns"><button data-act="keyColor">Key color</button></div>`
      : `<div class="muted">no slot selected</div>`;
  }

  renderMetrics() {
    const m = OPS.meshStats(this.project);
    const sk = this.skeleton;
    $("metrics").innerHTML = `<div class="kv">${Object.entries(m).map(([k, v]) => `<span>${k}</span><b>${v}</b>`).join("")}<span>fps</span><b>${this.fps}</b><span>time</span><b>${this.state.time.toFixed(2)}s</b><span>zoom</span><b>${this.view.cam.zoom.toFixed(2)}×</b></div>`;
  }

  renderHud() {
    const h = this.hover;
    $("hud").innerHTML = `${this.state.mode} · ${this.state.tool} ${h ? `· <b>${h.kind}: ${h.name}</b>` : ""}`;
  }

  // --- timeline / dopesheet ------------------------------------------------
  renderTimeline() {
    const anim = this.state.animation;
    $("anim-label").textContent = anim ? `${anim} · ${this.project.animations[anim] ? animationDuration(this.project, anim).toFixed(2) : 0}s` : "no animation";
    const body = $("timeline");
    if (!anim) {
      body.innerHTML = `<div class="muted" style="padding:8px">Create an animation in the Animations panel.</div>`;
      return;
    }
    const channels = M.animationChannels(this.project.animations[anim], this.fps);
    const end = Math.max(this.state.loopEnd || 0, animationDuration(this.project, anim), 1);
    const ppf = this.state.ppf;
    const width = Math.ceil((end + 2) * this.fps * ppf);
    const ticks = [];
    for (let f = 0; f <= Math.ceil(end * this.fps) + 1; f++) {
      const major = f % 5 === 0;
      ticks.push(`<div class="tick ${major ? "major" : ""}" style="left:${f * ppf}px">${major ? f : ""}</div>`);
    }
    body.innerHTML = `
      <div class="tl">
        <div class="tl-labels">
          <div class="tl-ruler-label">${this.fps} fps</div>
          ${channels.map((c, i) => `<div class="tl-label ${this.channelSelected(c) ? "sel" : ""}" data-ch="${i}" title="${c.label}">${c.label}</div>`).join("")}
        </div>
        <div class="tl-scroll">
          <div class="tl-inner" style="width:${width}px">
            <div class="tl-ruler">${ticks.join("")}</div>
            ${channels.map((c, i) => `<div class="tl-track" data-ch="${i}">${c.keys.map((k) => this.keyHtml(c, k, ppf)).join("")}</div>`).join("")}
            <div class="tl-playhead" id="playhead"></div>
            <div class="tl-loop" id="looppart"></div>
          </div>
        </div>
      </div>
      <div class="tl-toolbar">
        <span class="muted">curve</span>
        ${["stepped", "linear", "bezier"].map((c) => `<button data-curve="${c}" class="${this.state.curve === c ? "on" : ""}">${c}</button>`).join("")}
        <button data-act="keyEdited">Key (K)</button>
        <button data-act="keyActive">Key active (L)</button>
        <button data-act="delKey" class="danger">Delete key</button>
        <span class="muted">zoom</span>
        <input type="range" min="6" max="60" value="${ppf}" data-set="state.ppf">
      </div>`;
    this.updatePlayhead();
  }
  channelSelected(c) {
    const owner = c.label.split(" · ")[0].split("/")[0];
    return this.isSelected("bones", owner) || this.isSelected("slots", owner);
  }
  keyHtml(c, k, ppf) {
    const sel = this.state.selectedKeys.some((s) => s.channel === c.label && s.time === k.time);
    const stepped = k.curve === "stepped";
    return `<div class="key ${stepped ? "stepped" : ""} ${sel ? "sel" : ""}" style="left:${k.time * this.fps * ppf}px" data-time="${k.time}" data-channel="${c.label}" title="${c.label} @ ${k.time}s${stepped ? " (stepped)" : ""}"></div>`;
  }
  updatePlayhead() {
    const ph = $("playhead");
    if (!ph) return;
    ph.style.left = `${this.state.time * this.fps * this.state.ppf}px`;
    const loop = $("looppart");
    if (loop) {
      loop.style.left = `${this.state.loopStart * this.fps * this.state.ppf}px`;
      loop.style.width = `${Math.max(0, (this.state.loopEnd - this.state.loopStart) * this.fps) * this.state.ppf}px`;
    }
    const t = $("time");
    if (t && document.activeElement !== t) t.value = this.state.time;
  }
  channels() {
    if (!this.state.animation || !this.project.animations[this.state.animation]) return [];
    return M.animationChannels(this.project.animations[this.state.animation], this.fps);
  }

  // --- keying --------------------------------------------------------------
  keyEdited(active = false) {
    const st = this.state;
    if (!st.animation) {
      const name = M.addAnimation(this.project, "animation", 1);
      st.animation = name;
    }
    if (st.mode === "setup") this.setMode("animate");
    const bones = st.selection.items.filter((i) => i.kind === "bones").map((i) => i.name);
    const slots = active ? st.selection.items.filter((i) => i.kind === "slots").map((i) => i.name) : [];
    const constraints = st.selection.items.filter((i) => ["ik", "transform", "path"].includes(i.kind)).map((i) => [i.kind, i.name]);
    if (!bones.length && !slots.length && !constraints.length) {
      if (!st.animation) return;
      for (const b of this.project.bones) bones.push(b.name);
    }
    const n = OPS.keyPose(this.project, st.animation, this.skeleton, st.time, { bones, slots, constraints }, st.curve === "bezier" ? [0.25, 0, 0.75, 1] : st.curve === "linear" ? "linear" : "stepped");
    this.state.loopEnd = animationDuration(this.project, st.animation);
    this.refresh();
    return n;
  }
  keyColor() {
    const name = this.selectedName("slots");
    const slot = name ? this.skeleton.slotByName.get(name) : null;
    if (!slot || !this.state.animation) return;
    M.keySlotColor(this.project, this.state.animation, name, this.state.time, formatColor(slot.color), slot.dark ? formatColor(slot.dark) : undefined, this.state.curve);
    this.refresh();
  }

  // --- graph view ----------------------------------------------------------
  graphFind(label) {
    return this.channels().find((c) => c.label === label);
  }
  // Selecting the object that owns a channel keeps the tree, properties and graph in sync.
  selectChannel(channel) {
    const owner = channel.label.split(" · ")[0].split("/")[0];
    const kind = this.project.bones.some((b) => b.name === owner) ? "bones" : this.slotNameExists(owner) ? "slots" : null;
    if (!kind) return;
    if (this.isSelected(kind, owner) && this.state.selection.items.length === 1) return;
    this.select(kind, owner);
  }
  slotNameExists(name) {
    return this.project.slots.some((s) => s.name === name);
  }
  graphMoveKey(label, fromTime, toTime, prop, value) {
    const ch = this.graphFind(label);
    if (!ch) return;
    const key = ch.keys.find((k) => Math.abs(k.time - fromTime) < 1e-6);
    if (!key) return;
    key[prop] = Math.round(value * 1000) / 1000;
    const snapped = Math.round(Math.max(0, toTime) * this.fps) / this.fps;
    if (Math.abs(snapped - key.time) > 1e-9) M.moveKey(ch.keys, key.time, snapped, this.fps);
  }
  graphAddKey(label, time, prop, value) {
    const ch = this.graphFind(label);
    if (!ch) return;
    this.pushUndo();
    const snapped = Math.round(Math.max(0, time) * this.fps) / this.fps;
    const key = { time: snapped };
    for (const p of ch.props) {
      const v = p === prop ? value : evalProp(ch.keys, p, snapped);
      if (v !== undefined) key[p] = typeof v === "number" ? Math.round(v * 1000) / 1000 : v;
    }
    ch.keys.push(key);
    ch.keys.sort((a, b) => a.time - b.time);
    this.state.selectedKeys = [{ channel: label, time: snapped, prop }];
    this.state.loopEnd = Math.max(this.state.loopEnd, animationDuration(this.project, this.state.animation));
    this.refresh();
  }
  graphDeleteKey(label, time) {
    const ch = this.graphFind(label);
    if (!ch) return;
    this.pushUndo();
    M.deleteKey(ch.keys, time);
    this.state.selectedKeys = [];
    this.refresh();
  }
  graphCurve(mode) {
    const labels = this.state.selectedKeys.length
      ? [...new Set(this.state.selectedKeys.map((s) => s.channel))]
      : this.graph.visibleChannels().map((c) => c.label);
    this.pushUndo();
    for (const label of labels) {
      const ch = this.graphFind(label);
      if (!ch) continue;
      for (const prop of ch.props) OPS.curveMode(ch.keys, prop, mode);
    }
    this.state.curve = mode;
    this.refresh();
  }
  afterGraphEdit() {
    this.state.loopEnd = Math.max(this.state.loopEnd, animationDuration(this.project, this.state.animation));
    this.renderTimeline();
    this.renderMetrics();
    this.graph.render();
  }

  // --- file IO -------------------------------------------------------------
  pickFiles(accept, multiple, cb) {
    const input = $("fileinput");
    input.accept = accept;
    input.multiple = multiple;
    input.value = "";
    input.onchange = async () => {
      if (input.files.length) await cb([...input.files]);
    };
    input.click();
  }
  async filesToImages(files) {
    for (const f of files) {
      if (!f.type.startsWith("image/")) continue;
      const img = new Image();
      img.src = URL.createObjectURL(f);
      await img.decode().catch(() => {});
      this.images.set(f.name.replace(/\.[a-z0-9]+$/i, ""), img);
      this.images.set(f.name, img);
    }
    this.view.tints.clear();
  }
  download(name, data, mime = "application/octet-stream") {
    const blob = data instanceof Blob ? data : new Blob([data], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 4000);
  }
  async importData(files) {
    for (const f of files) {
      if (/\.json$/i.test(f.name)) {
        const text = await f.text();
        const raw = JSON.parse(text);
        if (raw.skeleton && (raw.bones || raw.slots)) {
          this.loadProject(IO.importSkeletonJSON(text, f.name.replace(/\.json$/i, "")), f.name);
        } else {
          this.loadProject(IO.projectFromJSON(text, f.name), f.name);
        }
      } else if (/\.atlas$/i.test(f.name)) {
        this.project.editor.atlas = { name: f.name, ...IO.parseAtlas(await f.text()) };
        this.refresh();
      } else if (/\.(skel)$/i.test(f.name)) {
        alert("The .skel binary format is not implemented — export JSON from Spine instead. See FEATURES.md.");
      }
    }
  }
  packAtlas() {
    const items = [];
    for (const [name, img] of this.images) {
      if (name.includes(".")) continue; // skip the filename-alias entries
      items.push({ name, w: img.naturalWidth, h: img.naturalHeight, img });
    }
    if (!items.length) return alert("Add images first (File ▸ Add images).");
    const settings = { maxWidth: 2048, maxHeight: 2048, padding: 2, rotation: true, pot: true, square: false, multipleOfFour: false, edgePadding: true, minWidth: 16, minHeight: 16 };
    let pages;
    try {
      pages = IO.packRects(items.map(({ name, w, h }) => ({ name, w, h })), settings);
    } catch (e) {
      settings.maxWidth = settings.maxHeight = 4096;
      pages = IO.packRects(items.map(({ name, w, h }) => ({ name, w, h })), settings);
    }
    const byName = new Map(items.map((i) => [i.name, i.img]));
    const out = [];
    pages.forEach((page, i) => {
      const c = document.createElement("canvas");
      c.width = page.width;
      c.height = page.height;
      const g = c.getContext("2d");
      for (const r of page.regions) {
        const img = byName.get(r.name);
        if (!img) continue;
        if (r.rotate) {
          g.save();
          g.translate(r.x + r.w, r.y);
          g.rotate(Math.PI / 2);
          g.drawImage(img, 0, 0, img.naturalHeight, img.naturalWidth, 0, 0, r.w, r.h);
          g.restore();
        } else g.drawImage(img, r.x, r.y, r.w, r.h);
      }
      const file = `atlas-${i}.png`;
      c.toBlob((blob) => this.download(file, blob, "image/png"));
      out.push({ file, width: page.width, height: page.height, regions: page.regions });
    });
    this.download("atlas.atlas", IO.writeAtlas(out, { premultiplyAlpha: true, wrapX: "none", wrapY: "none" }), "text/plain");
  }
  async unpackAtlas() {
    const atlas = this.project.editor.atlas;
    if (!atlas) return alert("Import an .atlas file first (File ▸ Import data).");
    const page = this.images.get(atlas.pages[0]?.file) || this.images.get(atlas.pages[0]?.file.replace(/\.[a-z0-9]+$/i, ""));
    if (!page) return alert(`Add the atlas page image (${atlas.pages[0]?.file}) via File ▸ Add images.`);
    for (const r of atlas.regions) {
      const c = document.createElement("canvas");
      c.width = r.rotate ? r.h : r.w;
      c.height = r.rotate ? r.w : r.h;
      const g = c.getContext("2d");
      if (r.rotate) {
        g.save();
        g.translate(0, c.height);
        g.rotate(-Math.PI / 2);
        g.drawImage(page, r.x, r.y, r.h, r.w, 0, 0, r.h, r.w);
        g.restore();
      } else g.drawImage(page, r.x, r.y, r.w, r.h, 0, 0, r.w, r.h);
      await new Promise((res) => c.toBlob((blob) => res(this.download(`${r.name}.png`, blob, "image/png")), "image/png"));
    }
  }

  // --- structural actions --------------------------------------------------
  setMode(mode) {
    this.state.mode = mode;
    if (mode === "setup") {
      this.state.playing = false;
    }
    this.rebuild();
  }
  addObject(kind) {
    this.pushUndo();
    const parent = this.selectedName("bones") || this.project.bones[0]?.name;
    if (kind === "bone") {
      const b = M.addBone(this.project, { name: parent + "2", parent, length: 60 });
      this.rebuild();
      this.select("bones", b.name);
    } else if (kind === "slot") {
      const s = M.addSlot(this.project, { name: "slot", bone: parent });
      this.rebuild();
      this.select("slots", s.name);
    } else if (kind === "skin") {
      M.addSkin(this.project, "skin");
      this.rebuild();
    } else if (kind === "event") {
      M.addEvent(this.project, "event");
      this.rebuild();
    } else {
      const bones = this.state.selection.items.filter((i) => i.kind === "bones").map((i) => i.name);
      const target = kind === "path" ? this.project.slots[0]?.name : this.selectedName("bones");
      M.addConstraint(this.project, kind, { name: kind, bones: bones.length ? bones : [parent], target, mix: kind === "ik" ? 1 : 0, rotateMix: 1, translateMix: 1 });
      this.rebuild();
    }
  }
  deleteSelection() {
    const items = this.state.selection.items;
    if (!items.length) return;
    if (!confirm(`Delete ${items.map((i) => i.name).join(", ")}?`)) return;
    this.pushUndo();
    for (const item of items) {
      if (item.kind === "attachments") {
        const [slot, att] = item.name.split("/");
        M.removeAttachment(this.project, slot, att);
      } else if (item.kind === "animations") delete this.project.animations[item.name];
      else if (item.kind === "skins") this.project.skins = this.project.skins.filter((s) => s.name !== item.name || s.name === "default");
      else M.removeObject(this.project, item.kind, item.name);
    }
    this.clearSelection();
    this.rebuild();
  }
  renameSelection() {
    const { kind, name } = this.state.selection;
    if (!kind || !name) return;
    const next = prompt("Rename", name);
    if (!next) return;
    this.pushUndo();
    if (kind === "attachments") {
      const [slot, att] = name.split("/");
      const old = M.findAttachment(this.project, slot, att);
      M.removeAttachment(this.project, slot, att);
      M.setAttachment(this.project, slot, next, old);
    } else if (kind === "animations") {
      this.project.animations[next] = this.project.animations[name];
      delete this.project.animations[name];
      this.state.animation = next;
    } else M.renameObject(this.project, kind, name, next);
    this.rebuild();
    this.select(kind, next);
  }
  duplicateSelection() {
    const { kind, name } = this.state.selection;
    if (!kind || !name) return;
    this.pushUndo();
    const copy = OPS.duplicateObject(this.project, kind, name);
    this.rebuild();
    if (copy) this.select(kind, copy);
  }
  setField(path, value) {
    const p = this.project;
    const { kind, name } = this.state.selection;
    const [ns, field] = path.split(".");
    if (ns === "state") {
      if (field === "previewAnimation") this.state.previewAnimation = value;
      if (field === "ppf") this.state.ppf = Number(value);
      if (field === "slotPick") {
        if (value) this.select("slots", value);
      }
      this.refresh();
      return;
    }
    if (ns === "brush") {
      this.state.brush[field] = field === "bone" ? value : Number(value);
      this.refresh();
      return;
    }
    if (ns === "ghost") {
      this.state.ghosting[field] = typeof value === "boolean" ? value : Number(value);
      this.refresh();
      return;
    }
    if (ns === "skeleton") {
      this.pushUndo();
      p.skeleton[field] = Number(value);
      this.rebuild();
      return;
    }
    if (ns === "anim" && kind === "animations") {
      this.pushUndo();
      if (field === "duration") p.animations[name].duration = Number(value);
      else if (field === "name") {
        p.animations[value] = p.animations[name];
        delete p.animations[name];
        this.state.animation = value;
      }
      this.rebuild();
      return;
    }
    if (!name) return;
    this.pushUndo();
    if (ns === "bone" && kind === "bones") {
      const b = M.findBone(p, name);
      if (field === "parent") {
        if (value) b.parent = value;
        else delete b.parent;
      } else if (field === "transform") b.transform = value;
      else if (field === "color") b.color = value || undefined;
      else if (["inheritRotation", "inheritScale"].includes(field)) b[field] = value;
      else if (field === "name") {
        M.renameObject(p, "bones", name, value);
      } else b[field] = Number(value);
      this.rebuild();
      if (field === "name") this.select("bones", value);
      return;
    }
    if (ns === "slot" && (kind === "slots" || field === "color")) {
      const slotName = kind === "slots" ? name : this.selectedName("slots");
      const s = M.findSlot(p, slotName);
      if (!s) return;
      if (field === "attachment") {
        if (value) s.attachment = value;
        else delete s.attachment;
      } else if (field === "name") M.renameObject(p, "slots", slotName, value);
      else if (field === "color" || field === "dark") s[field] = value || undefined;
      else s[field] = value;
      this.rebuild();
      return;
    }
    if (ns === "att" && kind === "attachments") {
      const [slotName, attName] = name.split("/");
      const att = M.findAttachment(p, slotName, attName);
      if (!att) return;
      if (field === "toMesh") {
        if (value) OPS.regionToMesh(att);
      } else if (field === "path") att.path = value || undefined;
      else if (field === "color") att.color = value || undefined;
      else att[field] = Number(value);
      this.rebuild();
      return;
    }
    if (ns === "con") {
      const c = M.findConstraint(p, kind, name);
      if (!c) return;
      if (field === "name") M.renameObject(p, kind, name, value);
      else if (["target", "positionMode", "spacingMode", "rotateMode"].includes(field)) c[field] = value;
      else if (["bendPositive", "relative", "local"].includes(field)) c[field] = value;
      else c[field] = Number(value);
      this.rebuild();
      return;
    }
    if (ns === "event") {
      const e = p.events.find((x) => x.name === name);
      if (!e) return;
      if (field === "name") M.renameObject(p, "events", name, value);
      else e[field] = field === "string" ? value : Number(value);
      this.rebuild();
      return;
    }
    if (ns === "skin") {
      M.renameObject(p, "skins", name, value);
      this.rebuild();
    }
  }

  activate(name) {
    const act = {
      orderUp: () => {
        const s = this.selectedName("slots");
        if (s) this.pushUndo(), OPS.moveDrawOrder(this.project, s, 1), this.rebuild();
      },
      orderDown: () => {
        const s = this.selectedName("slots");
        if (s) this.pushUndo(), OPS.moveDrawOrder(this.project, s, -1), this.rebuild();
      },
      toMesh: () => {
        const n = this.selectedName("attachments");
        if (!n) return;
        const [slot, att] = n.split("/");
        const a = M.findAttachment(this.project, slot, att);
        if (!a) return;
        this.pushUndo();
        OPS.regionToMesh(a);
        this.rebuild();
      },
      autoBind: () => {
        const n = this.selectedName("attachments");
        const slotName = n ? n.split("/")[0] : this.selectedName("slots");
        const slot = this.skeleton.slotByName.get(slotName);
        if (!slot) return alert("Select a slot or attachment first.");
        const found = this.skeleton.attachment(slot);
        if (!found?.att?.vertices) return alert("That attachment has no mesh vertices — use Region → mesh first.");
        this.pushUndo();
        OPS.autoBind(this.skeleton, slot, found.att);
        this.rebuild();
      },
      keyColor: () => this.keyColor(),
      keyEdited: () => this.keyEdited(),
      keyActive: () => this.keyEdited(true),
      delKey: () => this.deleteSelectedKeys(),
      graphFrame: () => {
        this.graph.scrollY = 0;
        this.graph.render();
      },
      dopesheet: () => {
        this.state.bottomTab = "dopesheet";
        this.renderBottom();
      },
      meshTriangulate: () => {
        const ctx = this.meshContext();
        if (!ctx) return;
        this.pushUndo();
        OPS.triangulateMesh(ctx.att);
        this.rebuild();
      },
      meshSelectAll: () => {
        const ctx = this.meshContext();
        if (!ctx) return;
        this.state.mesh.selected = [...Array(ctx.att.vertices.length / 2).keys()];
        this.renderMeshTools();
        this.view.render();
      },
      meshDeleteSelected: () => {
        const ctx = this.meshContext();
        if (!ctx) return;
        this.pushUndo();
        for (const i of [...this.state.mesh.selected].sort((a, b) => b - a)) OPS.deleteMeshVertex(ctx.att, i);
        this.state.mesh.selected = [];
        this.rebuild();
      },
      rename: () => this.renameSelection(),
      duplicate: () => this.duplicateSelection(),
      delete: () => this.deleteSelection(),
      newAnim: () => {
        this.pushUndo();
        this.state.animation = M.addAnimation(this.project, "animation", 1);
        this.rebuild();
      },
      dupAnim: () => this.duplicateSelection(),
      delAnim: () => {
        const a = this.state.animation;
        if (!a || !confirm(`Delete animation ${a}?`)) return;
        this.pushUndo();
        delete this.project.animations[a];
        this.state.animation = Object.keys(this.project.animations)[0] || null;
        this.rebuild();
      },
    }[name];
    if (act) act();
  }
  deleteSelectedKeys() {
    const keys = this.state.selectedKeys;
    if (!keys.length) return;
    this.pushUndo();
    for (const ch of this.channels()) {
      for (const sel of keys.filter((k) => k.channel === ch.label)) M.deleteKey(ch.keys, sel.time);
    }
    this.state.selectedKeys = [];
    this.refresh();
  }
  moveSelectedKeys(channelLabel, time, newTime) {
    const ch = this.channels().find((c) => c.label === channelLabel);
    if (!ch) return;
    M.moveKey(ch.keys, time, Math.max(0, newTime), this.fps);
  }

  // --- events --------------------------------------------------------------
  bind() {
    this.renderOptions();
    document.addEventListener("keydown", (e) => {
      const tag = e.target.tagName;
      if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
      this.keys.add(e.key.toLowerCase());
      this.onKey(e);
    });
    document.addEventListener("keyup", (e) => this.keys.delete(e.key.toLowerCase()));
    window.addEventListener("blur", () => this.keys.clear());

    $("tools").addEventListener("click", (e) => {
      const b = e.target.closest("[data-tool]");
      if (!b) return;
      this.state.tool = b.dataset.tool;
      this.refresh();
    });
    $("tools").addEventListener("change", (e) => {
      if (e.target.id === "axes") {
        this.state.axes = e.target.value;
        this.render();
      }
    });
    $("options").addEventListener("change", (e) => {
      const opt = e.target.dataset.opt;
      if (opt) {
        this.state[opt] = e.target.checked;
        this.render();
      } else if (e.target.id === "bgtype") {
        this.state.bgType = e.target.value;
        this.render();
      }
    });
    $("mode").onclick = () => this.setMode(this.state.mode === "setup" ? "animate" : "setup");
    $("play").onclick = () => {
      if (this.state.mode === "setup") this.setMode("animate");
      this.state.playing = !this.state.playing;
      if (this.state.playback === "backward") this.state.playback = "forward";
      this.renderTransport();
    };
    $("playBack").onclick = () => {
      if (this.state.mode === "setup") this.setMode("animate");
      const wasBack = this.state.playback === "backward";
      this.state.playback = wasBack ? "forward" : "backward";
      this.state.playing = true;
      this.renderTransport();
    };
    $("stepped").onclick = () => {
      this.state.playback = this.state.playback === "stepped" ? "forward" : "stepped";
      this.renderTransport();
    };
    $("speed").onchange = (e) => {
      this.state.speed = Number(e.target.value) || 1;
      this.renderTransport();
    };
    $("loop").onclick = () => {
      this.state.loop = !this.state.loop;
      this.renderTransport();
    };
    $("autokey").onclick = () => {
      this.state.autoKey = !this.state.autoKey;
      this.renderTransport();
    };
    $("first").onclick = () => this.seek(0);
    $("last").onclick = () => this.seek(this.state.loopEnd || animationDuration(this.project, this.state.animation));
    $("prevFrame").onclick = () => this.seek(this.state.time - 1 / this.fps);
    $("nextFrame").onclick = () => this.seek(this.state.time + 1 / this.fps);
    $("prevKey").onclick = () => this.jumpKey(-1);
    $("nextKey").onclick = () => this.jumpKey(1);
    $("time").oninput = (e) => this.seek(Number(e.target.value));
    $("fps").onchange = (e) => {
      this.fps = clamp(Number(e.target.value) || 30, 1, 240);
      this.project.skeleton.fps = this.fps;
      this.renderTimeline();
      this.renderMetrics();
    };
    $("animation").onchange = (e) => {
      this.state.animation = e.target.value;
      this.state.loopEnd = animationDuration(this.project, this.state.animation);
      this.rebuild();
    };

    $("tree").addEventListener("click", (e) => {
      const add = e.target.closest("[data-add]");
      if (add) return this.addObject(add.dataset.add);
      const r = e.target.closest(".row");
      if (r) this.select(r.dataset.kind, r.dataset.name, e.shiftKey || e.ctrlKey);
    });
    $("tree").addEventListener("dblclick", (e) => {
      const r = e.target.closest(".row");
      if (r) this.select(r.dataset.kind, r.dataset.name), this.renameSelection();
    });
    for (const panel of ["props", "anims", "weights", "ghost", "meshtools", "slotcolor"]) {
      $(panel).addEventListener("change", (e) => {
        const path = e.target.dataset.set;
        if (!path) return;
        const value = e.target.type === "checkbox" ? e.target.checked : e.target.value;
        this.setField(path, value);
      });
      $(panel).addEventListener("click", (e) => {
        const b = e.target.closest("[data-act]");
        if (b) this.activate(b.dataset.act);
        const brush = e.target.closest("[data-brush]");
        if (brush) {
          this.state.brush.mode = brush.dataset.brush;
          this.renderWeights();
        }
        const mesh = e.target.closest("[data-mesh]");
        if (mesh) {
          this.state.mesh.mode = mesh.dataset.mesh;
          this.state.mesh.selected = [];
          this.renderMeshTools();
          this.view.render();
        }
      });
    }
    for (const tab of document.querySelectorAll("[data-tab]")) {
      tab.onclick = () => {
        this.state.bottomTab = tab.dataset.tab;
        this.renderBottom();
      };
    }
    $("graph-toolbar").addEventListener("click", (e) => {
      const curve = e.target.closest("[data-gcurve]");
      if (curve) return this.graphCurve(curve.dataset.gcurve);
      const act = e.target.closest("[data-act]");
      if (act) this.activate(act.dataset.act);
    });
    $("anims").addEventListener("click", (e) => {
      const r = e.target.closest(".row");
      if (r) {
        this.state.animation = r.dataset.name;
        this.state.loopEnd = animationDuration(this.project, this.state.animation);
        this.rebuild();
      }
    });

    // timeline
    const tl = $("timeline");
    tl.addEventListener("click", (e) => {
      const curve = e.target.closest("[data-curve]");
      if (curve) {
        this.state.curve = curve.dataset.curve;
        for (const sel of this.state.selectedKeys) {
          const ch = this.channels().find((c) => c.label === sel.channel);
          const k = ch?.keys.find((k) => Math.abs(k.time - sel.time) < 1e-6);
          if (k) M.setCurve(k, curve.dataset.curve === "linear" ? "linear" : curve.dataset.curve === "stepped" ? "stepped" : [0.25, 0, 0.75, 1]);
        }
        this.renderTimeline();
        return;
      }
      const act = e.target.closest("[data-act]");
      if (act) return this.activate(act.dataset.act);
      const row = e.target.closest(".tl-label");
      if (row) {
        const ch = this.channels()[Number(row.dataset.ch)];
        const owner = ch.label.split(" · ")[0].split("/")[0];
        const kind = this.project.bones.some((b) => b.name === owner) ? "bones" : "slots";
        this.select(kind, owner);
      }
    });
    tl.addEventListener("pointerdown", (e) => {
      const key = e.target.closest(".key");
      const track = e.target.closest(".tl-track");
      const ruler = e.target.closest(".tl-ruler");
      if (key) {
        const channel = key.dataset.channel;
        const time = Number(key.dataset.time);
        this.pushUndo();
        this.state.selectedKeys = e.shiftKey ? [...this.state.selectedKeys, { channel, time }] : [{ channel, time }];
        this.tlDrag = { channel, time, startX: e.clientX };
        this.renderTimeline();
        return;
      }
      if (track || ruler) {
        this.state.selectedKeys = [];
        const scroll = tl.querySelector(".tl-scroll");
        const rect = scroll.getBoundingClientRect();
        this.seek((e.clientX - rect.left + scroll.scrollLeft) / this.fps / this.state.ppf);
      }
    });
    window.addEventListener("pointermove", (e) => {
      if (!this.tlDrag) return;
      const d = this.tlDrag;
      const next = Math.max(0, d.time + (e.clientX - d.startX) / this.fps / this.state.ppf);
      const snapped = Math.round(next * this.fps) / this.fps;
      if (Math.abs(snapped - d.time) < 1e-9) return;
      const ch = this.channels().find((c) => c.label === d.channel);
      if (!ch) return;
      M.moveKey(ch.keys, d.time, snapped, this.fps);
      this.state.selectedKeys = [{ channel: d.channel, time: snapped }];
      d.time = snapped;
      this.renderTimeline();
    });
    window.addEventListener("pointerup", () => {
      this.tlDrag = null;
    });
    tl.addEventListener("contextmenu", (e) => {
      const key = e.target.closest(".key");
      if (!key) return;
      e.preventDefault();
      const ch = this.channels().find((c) => c.label === key.dataset.channel);
      if (!ch) return;
      this.pushUndo();
      M.deleteKey(ch.keys, Number(key.dataset.time));
      this.renderTimeline();
    });

    // menus
    for (const btn of document.querySelectorAll("[data-menu]")) {
      btn.onclick = (e) => {
        e.stopPropagation();
        this.openMenu(btn);
      };
    }
    document.addEventListener("click", () => $("menu").classList.remove("open"));
  }

  openMenu(btn) {
    const menus = {
      file: [
        ["New project", () => this.loadProject(IO.normalizeProject({}, "skeleton"), "skeleton")],
        ["Open project…", () => this.pickFiles(".json", false, (f) => this.importData(f))],
        ["Save project", () => this.download((this.project.editor.name || "project") + ".rig2d.json", IO.projectToJSON(this.project), "application/json")],
        ["Import data… (.json/.atlas)", () => this.pickFiles(".json,.atlas,.skel", true, (f) => this.importData(f))],
        ["Add images…", () => this.pickFiles("image/*", true, (f) => this.filesToImages(f))],
      ],
      edit: [
        ["Undo (ctrl+Z)", () => this.undo()],
        ["Redo (ctrl+Y)", () => this.redo()],
        ["Duplicate (ctrl+D)", () => this.duplicateSelection()],
        ["Rename (F2)", () => this.renameSelection()],
        ["Delete", () => this.deleteSelection()],
      ],
      new: [
        ["Bone", () => this.addObject("bone")],
        ["Slot", () => this.addObject("slot")],
        ["Skin", () => this.addObject("skin")],
        ["Animation", () => this.activate("newAnim")],
        ["Event", () => this.addObject("event")],
        ["IK constraint", () => this.addObject("ik")],
        ["Transform constraint", () => this.addObject("transform")],
        ["Path constraint", () => this.addObject("path")],
      ],
      export: [
        ["Export Spine JSON", () => this.download((this.project.editor.name || "skeleton") + ".json", IO.exportSkeletonJSON(this.project), "application/json")],
        ["Export Spine JSON (minified)", () => this.download((this.project.editor.name || "skeleton") + ".min.json", IO.exportSkeletonJSON(this.project, { pretty: false }), "application/json")],
        ["Texture packer (atlas + png)", () => this.packAtlas()],
        ["Texture unpacker (atlas → png)", () => this.unpackAtlas()],
      ],
      view: [
        ["Zoom to fit (ctrl+shift+F)", () => (this.view.fit(), this.render())],
        ["Zoom 100% (ctrl+F)", () => (this.view.zoomTo(1), this.render())],
        ["Ghosting toggle (I)", () => this.toggleGhosting()],
        ["Dopesheet tab", () => (this.state.bottomTab = "dopesheet", this.renderBottom())],
        ["Graph tab", () => (this.state.bottomTab = "graph", this.renderBottom())],
      ],
      help: [["Shortcuts: V translate · C rotate · X scale · B pose · N create · G weights · K/L key · space deselect · D/A play · R/F frame · Q/E key", () => {}]],
    };
    const menu = $("menu");
    const items = menus[btn.dataset.menu] || [];
    const r = btn.getBoundingClientRect();
    menu.style.left = `${r.left}px`;
    menu.style.top = `${r.bottom + 4}px`;
    menu.innerHTML = items.map(([label], i) => `<button data-mi="${i}">${label}</button>`).join("");
    menu.classList.add("open");
    menu.onclick = (e) => {
      const b = e.target.closest("[data-mi]");
      if (!b) return;
      menu.classList.remove("open");
      items[Number(b.dataset.mi)][1]();
    };
  }

  seek(time) {
    const end = this.state.loopEnd || animationDuration(this.project, this.state.animation) || 1;
    this.state.time = clamp(time, 0, Math.max(end, 0.0001));
    this.applyPose();
    this.render();
    this.renderMetrics();
  }
  jumpKey(dir) {
    const times = this.channels().flatMap((c) => c.keys.map((k) => k.time)).sort((a, b) => a - b);
    const t = this.state.time;
    const next = dir > 0 ? times.find((x) => x > t + 1e-6) : [...times].reverse().find((x) => x < t - 1e-6);
    if (next !== undefined) this.seek(next);
  }
  toggleGhosting() {
    this.state.ghosting.enabled = !this.state.ghosting.enabled;
    this.renderGhosting();
    this.render();
  }

  onKey(e) {
    const k = e.key.toLowerCase();
    const ctrl = e.ctrlKey || e.metaKey;
    const st = this.state;
    if (ctrl && k === "z") return e.shiftKey ? this.redo() : this.undo(), e.preventDefault();
    if (ctrl && k === "y") return this.redo(), e.preventDefault();
    if (ctrl && k === "d") return e.preventDefault(), this.duplicateSelection();
    if (ctrl && k === "e") return e.preventDefault(), this.download((this.project.editor.name || "skeleton") + ".json", IO.exportSkeletonJSON(this.project), "application/json");
    if (ctrl && k === "tab") return e.preventDefault(), this.setMode(st.mode === "setup" ? "animate" : "setup");
    if (ctrl && e.shiftKey && k === "f") return e.preventDefault(), this.view.fit(), this.render();
    if (ctrl && k === "f") return e.preventDefault(), this.view.zoomTo(1), this.render();
    if (ctrl && k === "b") return e.preventDefault(), (st.showBones = !st.showBones), this.renderOptions(), this.render();
    if (ctrl && k === "i") return e.preventDefault(), (st.showImages = !st.showImages), this.renderOptions(), this.render();
    if (ctrl && k === "a") return e.preventDefault(), this.select("bones", this.project.bones[0].name), this.state.selection.items = this.project.bones.map((b) => ({ kind: "bones", name: b.name })), this.refresh();
    if (ctrl && k === "l") return e.preventDefault(), this.keyEdited(true);
    if (ctrl) return;
    const map = { v: "translate", c: "rotate", x: "scale", b: "pose", n: "create", g: "weights" };
    if (map[k]) return (st.tool = map[k]), this.refresh();
    if (k === "k") return this.keyEdited();
    if (k === "l") return this.keyEdited(true);
    if (k === "i") return this.toggleGhosting();
    if (k === " ") return e.preventDefault(), this.clearSelection();
    if (k === "escape") return this.clearSelection();
    if (k === "delete" || k === "backspace") return this.deleteSelection();
    if (k === "f2") return this.renameSelection();
    if (k === "d") return (st.playing = true), (st.playback = "forward"), (st.mode = "animate"), this.renderTransport();
    if (k === "a") return (st.playing = true), (st.playback = "backward"), (st.mode = "animate"), this.renderTransport();
    if (k === "r") return this.seek(st.time + (e.shiftKey ? 10 : 1) / this.fps);
    if (k === "f") return this.seek(st.time - (e.shiftKey ? 10 : 1) / this.fps);
    if (k === "q") return this.seek(0);
    if (k === "e") return this.seek(st.loopEnd || animationDuration(this.project, st.animation));
    if (k === "w") return this.jumpKey(1);
    if (k === "s") return this.jumpKey(-1);
    if (k === "[") return (st.loopStart = st.time), this.renderTimeline();
    if (k === "]") return (st.loopEnd = st.time || animationDuration(this.project, st.animation)), this.renderTimeline();
    if (k === "m") return this.keyColor();
    if (k === "+" || k === "=") return this.activate("orderUp");
    if (k === "-") return this.activate("orderDown");
    if (k === "j") return; // handled by the viewport pan check
  }
}

window.app = new App();
