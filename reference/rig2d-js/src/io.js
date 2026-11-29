// rig2d — import/export. The documented Spine JSON skeleton format is the wire format, so
// import/export is normalise + strip, not a translation layer.
import { newProject, SPINE_VERSION } from "./model.js";

// Accept a parsed Spine JSON skeleton and return a project with the editor namespace present.
export function normalizeProject(raw, name = "skeleton") {
  const p = raw && typeof raw === "object" ? raw : newProject(name);
  p.skeleton = { spine: SPINE_VERSION, x: 0, y: 0, width: 0, height: 0, fps: 30, ...(p.skeleton || {}) };
  if (!Array.isArray(p.bones) || !p.bones.length) p.bones = [{ name: "root" }];
  p.bones = p.bones.filter((b) => b && b.name);
  const boneNames = new Set(p.bones.map((b) => b.name));
  for (const b of p.bones) if (b.parent && !boneNames.has(b.parent)) delete b.parent;
  p.slots = (p.slots || []).filter((s) => s?.name).map((s) => (boneNames.has(s.bone) ? s : { ...s, bone: p.bones[0].name }));
  for (const k of ["ik", "transform", "path", "physics"]) p[k] = (p[k] || []).filter((c) => c?.name && c.target);
  p.skins = Array.isArray(p.skins) && p.skins.length ? p.skins : [{ name: "default", attachments: {} }];
  if (!p.skins.some((s) => s.name === "default")) p.skins.push({ name: "default", attachments: {} });
  for (const s of p.skins) s.attachments ||= {};
  p.events = p.events || [];
  p.animations = p.animations || {};
  for (const k of ["ik", "transform", "path", "physics"]) p[k] ||= [];
  const ed = p.editor || {};
  p.editor = { name, images: {}, atlas: null, activeSkin: "default", selection: [], ...ed, name: ed.name || name };
  if (!p.skins.some((s) => s.name === p.editor.activeSkin)) p.editor.activeSkin = "default";
  return p;
}

export function importSkeletonJSON(text, name = "skeleton") {
  return normalizeProject(JSON.parse(text), name);
}

// Strip editor state, drop empty groups, write a compact or pretty Spine JSON skeleton.
export function exportSkeletonJSON(project, { version = SPINE_VERSION, pretty = true } = {}) {
  const out = structuredClone(project);
  delete out.editor;
  out.skeleton = { ...out.skeleton, spine: version };
  for (const k of ["ik", "transform", "path", "physics"]) if (!out[k]?.length) delete out[k];
  if (!out.events?.length) delete out.events;
  if (!Object.keys(out.animations || {}).length) delete out.animations;
  if (out.skeleton.spine === SPINE_VERSION) delete out.skeleton.spine;
  return JSON.stringify(out, null, pretty ? 1 : 0);
}

// Project files keep editor state (images/atlas are re-linked on open, not embedded).
export function projectToJSON(project) {
  const out = structuredClone(project);
  out.editor.images = {};
  return JSON.stringify(out, null, 1);
}
export function projectFromJSON(text, name = "project") {
  return normalizeProject(JSON.parse(text), name);
}

// --- texture atlas ---------------------------------------------------------
export function parseAtlas(text) {
  const pages = [];
  const regions = [];
  let page = null;
  let region = null;
  const flush = () => {
    if (region) regions.push(region);
    region = null;
  };
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    const [key, ...rest] = line.split(":");
    const value = rest.join(":").trim();
    if (!rest.length) {
      // A bare line: either a page image (has an extension) or a region name.
      flush();
      if (/\.(png|jpe?g|webp|ktx)$/i.test(line)) {
        page = { file: line, size: null, filter: null, repeat: null, pma: false };
        pages.push(page);
      } else {
        region = { name: line, page: pages.length ? pages[pages.length - 1].file : null };
        if (regions.some((r) => r.name === line && r.page === region.page)) region.name = line;
      }
      continue;
    }
    const target = region || page;
    if (!target) continue;
    const nums = value.split(",").map((v) => v.trim());
    const n = (i) => Number(nums[i]);
    switch (key.trim()) {
      case "size": if (region) [region.w, region.h] = [n(0), n(1)]; else page.size = nums; break;
      case "format": (region || page).format = nums[0]; break;
      case "filter": (region || page).filter = nums; break;
      case "repeat": (region || page).repeat = nums[0]; break;
      case "pma": (region || page).pma = nums[0] === "true"; break;
      case "xy": [region.x, region.y] = [n(0), n(1)]; break;
      case "orig": [region.origW, region.origH] = [n(0), n(1)]; break;
      case "offset": [region.offsetX, region.offsetY] = [n(0), n(1)]; break;
      case "rotate": region.rotate = nums[0] === "true" || nums[0] === "90"; break;
      case "index": region.index = n(0); break;
      case "splits": region.splits = nums.map(Number); break;
      case "pads": region.pads = nums.map(Number); break;
    }
  }
  flush();
  for (const r of regions) {
    r.w ??= 0;
    r.h ??= 0;
    r.origW ??= r.w;
    r.origH ??= r.h;
  }
  return { pages, regions };
}

export function writeAtlas(pages, opts = {}) {
  const lines = [];
  for (const page of pages) {
    lines.push("", page.file, `size: ${page.width},${page.height}`);
    if (page.format) lines.push(`format: ${page.format}`);
    lines.push(`filter: ${opts.filterMin || "Linear"},${opts.filterMag || "Linear"}`);
    lines.push(`repeat: ${opts.wrapX || "none"},${opts.wrapY || "none"}`);
    if (opts.premultiplyAlpha) lines.push("pma: true");
    for (const r of page.regions) {
      lines.push(r.name);
      if (r.rotate) lines.push("  rotate: true");
      lines.push(`  xy: ${r.x}, ${r.y}`);
      lines.push(`  size: ${r.w}, ${r.h}`);
      if (r.origW !== r.w || r.origH !== r.h) lines.push(`  orig: ${r.origW}, ${r.origH}`);
      if (r.offsetX || r.offsetY) lines.push(`  offset: ${r.offsetX || 0}, ${r.offsetY || 0}`);
      if (r.index !== undefined && r.index !== -1) lines.push(`  index: ${r.index}`);
    }
  }
  return lines.join("\n").trimStart() + "\n";
}

// Shelf packer with optional 90° rotation: enough for real atlases, no dependency.
// ponytail: shelf (not MaxRects) packing — good for sprite sets, ~5% less dense on awkward
// inputs. Swap in a MaxRects pass here if a project ever needs the last few percent.
export function packRects(rects, opts = {}) {
  const {
    maxWidth = 2048, maxHeight = 2048, padding = 2, edgePadding = true, rotation = true,
    pot = false, square = false, multipleOfFour = false, minWidth = 16, minHeight = 16,
  } = opts;
  const pad = (v) => (edgePadding ? v : 0);
  const items = rects.map((r, i) => ({ ...r, i })).sort((a, b) => b.h - a.h || b.w - a.w);
  const pages = [];
  let page = null;
  const openPage = () => {
    page = { width: maxWidth, height: maxHeight, _x: 0, _y: 0, _w: 0, _shelf: 0, regions: [] };
    pages.push(page);
  };
  for (const item of items) {
    const variants = rotation && item.w !== item.h ? [[item.w, item.h, false], [item.h, item.w, true]] : [[item.w, item.h, false]];
    let placed = false;
    for (const [w, h, rot] of variants) {
      const pw = w + pad(padding) * 2;
      const ph = h + pad(padding) * 2;
      if (pw > maxWidth || ph > maxHeight) continue;
      if (!page) openPage();
      if (page._x + pw > maxWidth) { page._y += page._shelf; page._x = 0; page._shelf = 0; }
      if (page._y + ph > maxHeight) openPage();
      if (page._x + pw > maxWidth || page._y + ph > maxHeight) continue;
      page.regions.push({ name: item.name, x: page._x + pad(padding), y: page._y + pad(padding), w, h, origW: item.w, origH: item.h, rotate: rot });
      page._x += pw;
      page._w = Math.max(page._w, page._x);
      page._shelf = Math.max(page._shelf, ph);
      placed = true;
      break;
    }
    if (!placed) throw new Error(`atlas too small for region ${item.name}`);
  }
  return pages.map((p) => {
    let w = Math.max(minWidth, p._w);
    let h = Math.max(minHeight, p._y + p._shelf);
    if (multipleOfFour) { w = Math.ceil(w / 4) * 4; h = Math.ceil(h / 4) * 4; }
    if (pot) { w = 2 ** Math.ceil(Math.log2(w)); h = 2 ** Math.ceil(Math.log2(h)); }
    if (square) w = h = Math.max(w, h);
    const { _x, _y, _w, _shelf, ...rest } = p;
    return { ...rest, width: w, height: h };
  });
}
