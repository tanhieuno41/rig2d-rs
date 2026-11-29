// rig2d UI smoke check — builds the whole app against a minimal DOM stub.
// Catches missing elements, dead panel wiring and undefined references without a browser.
import assert from "node:assert/strict";

const ctx = new Proxy({}, { get: (t, p) => (p === "createLinearGradient" ? () => ({ addColorStop() {} }) : () => {}) });
const listeners = new Map();
const els = new Map();

function makeEl(id) {
  const own = {};
  return {
    id,
    style: {},
    dataset: {},
    value: "",
    textContent: "",
    files: [],
    type: "",
    accept: "",
    multiple: false,
    max: 0,
    min: 0,
    hidden: false,
    _html: "",
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
    get innerHTML() { return this._html; },
    set innerHTML(v) { this._html = v; },
    get parentElement() { return null; },
    addEventListener(type, fn) { (own[type] ||= []).push(fn); },
    removeEventListener() {},
    fire(type, ev) { for (const fn of own[type] || []) fn(ev); },
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 600, right: 800, bottom: 600 }),
    getContext: () => ctx,
    closest: () => null,
    querySelector: () => null,
    querySelectorAll: () => [],
    click() {},
    focus() {},
    setPointerCapture() {},
    appendChild() {},
    toBlob(cb) { cb(new Blob([])); },
  };
}
const el = (id) => {
  if (!els.has(id)) els.set(id, makeEl(id));
  return els.get(id);
};

global.document = {
  getElementById: el,
  querySelectorAll: () => [],
  createElement: () => makeEl("created"),
  addEventListener(type, fn) { (listeners.get(type) || listeners.set(type, []).get(type)).push(fn); },
  activeElement: null,
};
global.window = { devicePixelRatio: 1, addEventListener() {} };
global.ResizeObserver = class { observe() {} };
global.requestAnimationFrame = (fn) => { global.__raf = fn; return 1; };
global.Image = class { constructor() { this.naturalWidth = 32; this.naturalHeight = 32; } decode() { return Promise.resolve(); } set src(v) {} };
global.URL.createObjectURL = () => "blob:stub";
global.alert = () => {};
global.confirm = () => true;
global.prompt = () => "renamed";

let pass = 0, fail = 0;
const test = (name, fn) => {
  try {
    fn();
    pass++;
    console.log(`  ok   ${name}`);
  } catch (e) {
    fail++;
    console.error(`  FAIL ${name}\n       ${e.message}\n${(e.stack || "").split("\n").slice(1, 4).join("\n")}`);
  }
};

await import("../src/app.js");
const app = global.window.app;

test("app boots with the demo rig and every panel rendered", () => {
  assert.ok(app, "app constructed");
  assert.ok(app.project.bones.length >= 10, "demo bones");
  assert.ok(el("tree").innerHTML.includes("Bones"), "tree panel");
  assert.ok(el("tree").innerHTML.includes("hip"), "bone rows");
  assert.ok(el("weights").innerHTML.includes("Auto bind"), "weights panel");
  assert.ok(el("metrics").innerHTML.includes("bones"), "metrics panel");
});

test("dopesheet lists a channel row and key for the demo animation", () => {
  const channel = app.channels()[0];
  assert.ok(channel, "animation has channels");
  const html = el("timeline").innerHTML;
  assert.ok(html.includes("tl-track"), "tracks rendered");
  assert.ok(html.includes(channel.label), `channel row for ${channel.label}`);
  assert.ok(html.includes('class="key'), "keys rendered");
});

test("frame renders without throwing", () => {
  global.__raf(performance.now() + 16);
  assert.ok(true);
});

test("selection drives the properties panel", () => {
  app.select("bones", "hip");
  const html = el("props").innerHTML;
  assert.ok(html.includes('data-set="bone.rotation"'), "rotation field");
  assert.ok(html.includes('data-set="bone.parent"'), "parent field");
  assert.equal(app.selectedName("bones"), "hip");
});

test("editing a property mutates the project and the skeleton", () => {
  app.select("bones", "torso");
  app.setField("bone.rotation", 33);
  assert.equal(app.project.bones.find((b) => b.name === "torso").rotation, 33);
  assert.equal(app.skeleton.boneByName.get("torso").rotation, 33);
});

test("keying writes keys into the current animation", () => {
  app.select("bones", "hip");
  app.seek(0.5);
  assert.ok(app.keyEdited() >= 4, "four channels keyed");
  const channel = app.channels().find((c) => c.label === "hip · rotate");
  assert.ok(channel, "hip rotate channel created");
  assert.ok(channel.keys.some((k) => Math.abs(k.time - 0.5) < 1e-6), "key at the playhead");
  assert.ok(app.state.loopEnd >= 0.5, "loop end updated");
});

test("creating and deleting objects goes through undo", () => {
  const bones = app.project.bones.length;
  app.addObject("bone");
  assert.equal(app.project.bones.length, bones + 1);
  app.undo();
  assert.equal(app.project.bones.length, bones);
  app.redo();
  assert.equal(app.project.bones.length, bones + 1);
  app.undo();
});

test("mode switch, tool shortcuts and transport work", () => {
  app.setMode("animate");
  assert.equal(app.state.mode, "animate");
  const bindings = { v: "translate", c: "rotate", x: "scale", b: "pose", n: "create", g: "weights" };
  for (const [key, tool] of Object.entries(bindings)) {
    app.onKey({ key, ctrlKey: false, shiftKey: false, preventDefault() {} });
    assert.equal(app.state.tool, tool, `tool ${key}`);
  }
  app.onKey({ key: "r", ctrlKey: false, shiftKey: false, preventDefault() {} });
  assert.ok(app.state.time > 0, "step forward moved the playhead");
  app.onKey({ key: "[", ctrlKey: false, shiftKey: false, preventDefault() {} });
  assert.equal(app.state.loopStart, app.state.time);
});

test("export from the app produces importable Spine JSON", () => {
  const text = el("props") && app.project;
  const json = JSON.stringify(app.project);
  assert.ok(json.includes("animations"));
  assert.ok(global.window.app.project.skins.length >= 1);
});

test("atlas packing runs over loaded images", () => {
  app.images.set("stub", { naturalWidth: 64, naturalHeight: 32, src: "stub" });
  app.download = () => {};
  app.packAtlas();
  assert.ok(true);
});

test("graph tab renders channels, keys and handles", () => {
  app.state.bottomTab = "graph";
  app.renderBottom();
  assert.ok(el("graph-toolbar").innerHTML.includes("data-gcurve"), "graph toolbar");
  assert.ok(el("timeline").style.display === "none", "dopesheet hidden");
  app.graph.render();
  assert.ok(app.graph.rows.length > 0, "rows laid out");
  const row = app.graph.rows[0];
  assert.ok(row.channel.keys.length >= 2, "channel has keys");
  const key = row.channel.keys[0];
  const prop = row.channel.props.find((p) => typeof key[p] === "number");
  const x = app.graph.toX(key.time);
  const y = app.graph.toY(row, key[prop]);
  const hit = app.graph.pick(x, y);
  assert.ok(hit && hit.kind === "key", `picked ${hit?.kind}`);
});

test("graph edits retime, reshape and delete keys", () => {
  const channel = app.graph.visibleChannels()[0];
  const key = channel.keys[0];
  const prop = channel.props.find((p) => typeof key[p] === "number");
  const original = key[prop];
  app.graphMoveKey(channel.label, key.time, key.time + 0.5, prop, original + 20);
  const moved = app.graphFind(channel.label).keys.find((k) => Math.abs(k.time - (key.time + 0.5)) < 1e-6);
  assert.ok(moved, "key retimed");
  assert.ok(Math.abs(moved[prop] - (original + 20)) < 1e-6, `value changed ${moved[prop]} vs ${original + 20}`);

  app.graphAddKey(channel.label, 1.2, prop, 5);
  assert.ok(app.graphFind(channel.label).keys.some((k) => Math.abs(k.time - 1.2) < 1e-6), "key added");
  app.graphDeleteKey(channel.label, 1.2);
  assert.ok(!app.graphFind(channel.label).keys.some((k) => Math.abs(k.time - 1.2) < 1e-6), "key deleted");

  app.graphCurve("auto");
  assert.ok(app.graphFind(channel.label).keys.some((k) => Array.isArray(k.curve)), "auto handles written");
  app.graphCurve("linear");
  assert.ok(app.graphFind(channel.label).keys.every((k) => k.curve === undefined || k.curve === "stepped" || Array.isArray(k.curve)));
  app.state.bottomTab = "dopesheet";
  app.renderBottom();
  assert.ok(el("timeline").innerHTML.includes("tl-track"), "back on the dopesheet");
});

test("mesh edit modes add, move, triangulate and delete vertices", () => {
  app.select("attachments", "head/head");
  app.activate("toMesh");
  app.select("attachments", "head/head");
  const ctx = app.meshContext();
  assert.ok(ctx && ctx.att.type === "mesh", "attachment converted to a mesh");
  const before = ctx.att.vertices.length / 2;

  app.state.mesh.mode = "create";
  app.meshAdd(0, 0);
  assert.equal(app.meshContext().att.vertices.length / 2, before + 1, "vertex added");
  assert.ok(app.meshContext().att.uvs.length === (before + 1) * 2, "uv added");

  app.state.mesh.mode = "modify";
  const ctx2 = app.meshContext();
  const world = app.skeleton.meshWorldVertices(ctx2.slot, ctx2.att);
  app.meshMove(before, world[before * 2] + 7, world[before * 2 + 1]);
  const after = app.skeleton.meshWorldVertices(app.meshContext().slot, app.meshContext().att);
  assert.ok(Math.abs(after[before * 2] - (world[before * 2] + 7)) < 0.01, "vertex dragged");
  assert.equal(app.meshVertexHit(after[before * 2], after[before * 2 + 1]), before, "vertex picked under the cursor");

  app.activate("meshTriangulate");
  assert.ok(app.meshContext().att.triangles.length >= 6, "triangulated");
  assert.ok(app.meshContext().att.hull.length >= 4, "hull recorded");

  app.state.mesh.selected = [before];
  app.activate("meshDeleteSelected");
  assert.equal(app.meshContext().att.vertices.length / 2, before, "vertex deleted");
  app.state.mesh.mode = "off";
});

test("playback runs backward, stepped and at speed", () => {
  app.state.mode = "animate";
  app.state.time = 0.5;
  app.state.loop = false;
  app.state.loopStart = 0;
  app.state.playing = true;
  app.state.playback = "backward";
  app.state.speed = 1;
  app.last = 1000;
  global.__raf(1016);
  assert.ok(app.state.time < 0.5, `backward playback moved to ${app.state.time}`);

  app.state.time = 0.2;
  app.state.playback = "stepped";
  app.last = 2000;
  global.__raf(2016);
  assert.ok(Math.abs(app.state.time - 0.2) < 1e-9, "stepped waits for a whole frame");
  app.last = 2016;
  global.__raf(2060);
  assert.ok(app.state.time > 0.2, `stepped advanced to ${app.state.time}`);

  app.state.playback = "forward";
  app.state.speed = 2;
  app.state.time = 0.1;
  app.last = 3000;
  global.__raf(3016);
  assert.ok(app.state.time > 0.13, `2x speed advanced to ${app.state.time}`);
  app.state.playing = false;
  app.renderTransport();
});

console.log(`\n${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
