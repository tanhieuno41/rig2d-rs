# rig2d

Open-source 2D skeletal animation editor — bones, slots, attachments, meshes with weights,
skins, IK/transform/path constraints, timeline keying with a dopesheet, ghosting, preview,
texture atlas pack/unpack, and **Spine-JSON-compatible import/export**.

Runs in the browser with **zero dependencies and no build step**.

*Tóm tắt (VI):* công cụ rig & animate xương 2D mã nguồn mở, chạy thẳng trong trình duyệt, không
cần cài gì, đọc/ghi được file JSON mà Spine xuất ra (`skeleton/bones/slots/skins/animations…`),
kèm dopesheet, weights painting, IK, ghosting, pack/unpack atlas. Xem `FEATURES.md` để biết
chính xác cái gì đã xong và cái gì chưa.

## Quick start

```sh
node tools/serve.js          # http://127.0.0.1:8137/
npm test                     # engine + UI self-checks (node, no browser)
```

ES modules need a real origin — opening `index.html` over `file://` will not work.

## What works today

| | |
|---|---|
| Rig | bones (hierarchy, length, rotation, scale, shear), slots, draw order, skins, folders-free tree |
| Attachments | region (image or tinted rect), mesh, weighted mesh, bounding box, path, point, clipping outline |
| Weights | region → mesh, distance-falloff auto bind, brush paint (add / replace / remove) with radius, strength and falloff, live per-vertex weight overlay |
| Mesh edit | mode buttons in the Mesh Tools panel: modify (drag), create (append with interpolated UV), delete, ear-clipping triangulate, hull outline |
| Constraints | IK (1–2 bones: mix, softness, bendPositive, compress/stretch), transform (rotate/translate/scale/shear mix, relative, local), path (position/spacing/rotate modes) |
| Animation | rotate, translate, scale, shear, attachment, color, two-colour, deform, draw order, events, constraint timelines; stepped / linear / bezier keys; auto-key; frame snapping |
| Views | editor viewport, preview pane, tree, properties, animations, dopesheet, **graph** (curve editor), weights, mesh tools, slot colour, ghosting, metrics |
| Playback | forward / backward / stepped, speed 0.25–2×, repeat, loop range, frame and key stepping |
| IO | import Spine JSON + `.atlas` + images; export Spine JSON (4.2 shape), atlas + PNG, project file |
| Texture atlas | parse/write `.atlas`, shelf packer with rotation + POT/square/multiple-of-four, unpacker (atlas → PNGs) |

Not implemented yet (honest list, see `FEATURES.md`): physics simulation, PSD import, `.skel`
binary format, two-colour shading, ghosting motion vectors, graph retime/store/Favor tools,
mesh trace/refine, audio, video export, CLI.

## How it is built

One data model, a DOM-free core, no translation layer: **a project is the documented Spine JSON
skeleton structure** plus an `editor` namespace for editor-only state (bitmaps, atlas, active
skin). Import/export is therefore normalise-and-strip rather than a mapping.

| File | Role |
|---|---|
| `src/model.js` | project shape, lookups, structural edits, key writing, channel inventory |
| `src/runtime.js` | pose evaluation: world transforms, constraint solvers, timeline sampling, attachment geometry |
| `src/io.js` | Spine JSON import/export, project files, `.atlas` parse/write, shelf packer |
| `src/ops.js` | DOM-free editor operations: demo rig, key-from-pose, curve shaping, region→mesh, mesh editing + ear clipping, auto bind, weights brush |
| `src/editor.js` | viewport: camera, canvas rendering (regions, affine-mapped meshes, bones, ghosts, weights overlay), hit testing, tools, mesh editing |
| `src/graph.js` | graph view: channels as curves, draggable keys and bezier handles |
| `src/app.js` | panels, dopesheet, transport, undo, menu, file IO, shortcuts |
| `index.html` | shell + CSS |
| `tools/serve.js` | static server (node stdlib only) |

Everything except `editor.js`/`graph.js`/`app.js`/`index.html` is DOM-free, which is why the
engine is testable in plain node.

## Shortcuts

`V` translate · `C` rotate · `X` scale · `B` pose · `N` create · `G` weights · `ctrl+TAB`
setup↔animate · `K` key edited · `L` key active · `ctrl+shift+A` auto key · `D` play forward ·
`A` play backward · `R`/`F` step ±1 frame (`shift` ±10) · `Q`/`E` first/last key · `W`/`S`
next/prev key · `[`/`]` loop marks · `I` ghosting · `M` key colour · `+`/`-` draw order · `space`
deselect · `del` delete · `F2` rename · `ctrl+Z`/`ctrl+Y` undo/redo · `ctrl+E` export ·
`ctrl+F` zoom 100% · `ctrl+shift+F` fit.

Viewport: middle/right drag or `J`+drag pans, wheel zooms (to mouse), `ctrl+B` bones, `ctrl+I` images.
Mesh modes take over the viewport while active: drag a vertex (modify), click to append (create),
click to remove (delete).
Graph: drag a key to retime and change its value, drag the round handles to shape the curve,
shift-click adds a key, right-click deletes, `auto`/`flat`/`stepped`/`linear` reshape whole channels.

## Interop

* **Import**: Spine JSON exported from the official editor (region/mesh/weighted mesh/skins/
  constraints/timelines). 3.8-era slot attachments and 4.1+ `attachments` timelines both parse.
* **Export**: Spine JSON in the 4.2 shape, readable by the community runtimes and by Spine itself.
* **Not supported by design**: Spine's encrypted `.spine` project files and the undocumented
  `.skel` binary. See `docs/rea-findings.md` §2.

## Legal

Implemented from publicly documented behaviour — the JSON export schema, the feature inventory
recorded from the operator's own configuration files, and public prior art. No proprietary code,
binary, container, project file or art asset was copied or reverse-engineered.
`docs/rea-findings.md` records the evidence and every honest gap; `docs/research-spine-features.md`
is the cited public feature inventory that scopes this project.
