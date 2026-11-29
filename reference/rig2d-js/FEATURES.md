# rig2d — feature status vs Spine 4.2.43

Legend: **✅ done and verified** · **~ partial / stored but not fully honoured** · **✗ not yet**

Status is measured against `docs/research-spine-features.md` (public documentation inventory) and
`docs/rea-findings.md` (the feature surface observed in the installed editor's own config files).
Every ✅ row is exercised by `test/core.test.js` or `test/ui.test.js`.

## Project & skeleton model

| Feature | Status | Notes |
|---|---|---|
| Skeleton: bones/slots/skins/events/animations/constraints in one JSON structure | ✅ | the documented Spine JSON shape *is* the project model, so IO is normalise + strip |
| `skeleton` header (x, y, width, height, fps, images path) | ~ | fps is driven from the editor; width/height are carried through export, not used for framing |
| Project file (save/open, keeps editor state, no embedded bitmaps) | ✅ | `.rig2d.json` |
| Auto backup every N minutes | ✗ | Snapshot undo only |
| Import project | ✅ | any Spine JSON or rig2d project file |
| Folders for draw order / constraints | ✗ | Spine 4.2 feature, not modelled |
| Version conversion (3.8/4.0 → 4.2) | ~ | 3.8 slot `attachment` timelines and 4.1+ `attachments` are both read; no general version migration |

## Bones

| Feature | Status | Notes |
|---|---|---|
| Hierarchy, parent/child re-parenting | ✅ | tree + properties panel; deletion re-parents children |
| length, x, y, rotation, scaleX/Y, shearX/Y | ✅ | editable and animated |
| inherit rotation / inherit scale | ~ | stored and exported; the runtime always applies the default inherit behaviour |
| transform modes (`onlyTranslation`, `noScale`, …) | ~ | stored/exported, runtime implements the default mode |
| Bone colour, local/parent/world axis draw, bone names | ✅ | |
| Nudge, bone compensation / attachment compensation | ✗ | |
| Create-bone tool with chaining | ~ | drag creates one bone; the next drag chains from the selection |

## Slots & attachments

| Feature | Status | Notes |
|---|---|---|
| Slot order, bone binding, attachment name | ✅ | |
| Slot colour + two-colour (`dark`) | ~ | both stored, exported and animated; only the `color` tint is rendered |
| Blend modes (normal/add/multiply/screen) | ✅ | |
| Draw order timeline (`drawOrder` + offsets) | ✅ | plus `+`/`-` setup-order editing |
| Attachments: region, mesh, weighted mesh, bounding box, path, point | ✅ | region, mesh, weightedmesh, boundingbox, path, point all render/edit |
| Linked mesh | ✅ | parent geometry resolved through the skin chain; keeps its own path/colour; `deform: false` opts out of deform timelines |
| Clipping attachment | ~ | drawn as an outline; no clipping mask is applied to slots |
| Attachment timeline (visibility switching) | ✅ | |
| Duplicate / rename / delete attachments | ✅ | |

## Meshes, weights & deform

| Feature | Status | Notes |
|---|---|---|
| Region → mesh conversion | ✅ | bakes the region transform into vertices, keeps UVs |
| Weighted mesh (per-vertex bone bindings, 4 bones max) | ✅ | |
| Weight painting: add / replace / remove, brush radius, feather/strength, falloff | ✅ | |
| Auto bind by distance falloff | ✅ | normalised, position-preserving |
| Deform timeline (offsets) | ✅ | for unweighted and weighted meshes |
| Edit-mesh UI: modify (drag), create (append with interpolated UV), delete, triangulate (ear clipping), hull outline | ✅ | `src/ops.js`, driven from the Mesh Tools panel; weighted meshes are read-only until unbound |
| Edit-mesh: trace, refine, generate, soft selection, deformed view | ✗ | |
| Weights view: brush + auto bind + live per-vertex weight overlay | ✅ | |
| Weights view: pies, overlay modes, selected-only, weld, prune, swap, bind/update bindings | ✗ | |

## Skins

| Feature | Status | Notes |
|---|---|---|
| Multiple skins, active skin switching, attachment lookup (active → default) | ✅ | |
| Create / rename / duplicate skins, per-skin attachments | ✅ | |
| Skin placeholders, per-skin bone/constraint visibility, skins view pane | ✗ | |

## Constraints

| Feature | Status | Notes |
|---|---|---|
| IK: 1–2 bones, mix, softness, bendPositive, compress, stretch, order | ~ | standard law-of-cosines solve; exact Spine math unknown (see `docs/rea-findings.md` §4), stretch does not scale bone length |
| Transform: rotation/translate/scale/shear mix, relative, local, order | ✅ | |
| Path: position/spacing/rotate modes (fixed/length/percent, tangent), mixes | ✅ | percentage and chain modes approximate |
| Physics constraint | ✗ | parsed, shown in the tree, exported, keyed — **not simulated** |
| Constraint creation UI, weighting targets, constraint folders | ~ | created from the tree (`+IK`, `+T`, `+P`) or the New menu |

## Animation timelines & keying

| Feature | Status | Notes |
|---|---|---|
| rotate / translate / scale / shear timelines | ✅ | |
| attachment, colour, two-colour timelines | ✅ | |
| deform, draw order, event timelines | ✅ | events fire into `skeleton.events` on evaluation |
| IK / transform / path constraint timelines | ✅ | |
| Physics timelines | ✗ | not evaluated |
| Key curves: stepped, linear, bezier (per-key, 4 control points) | ✅ | editable per selected key |
| Frame snapping to fps, quantised key insertion | ✅ | |
| Auto key, key edited (`K`), key active (`L`), key colour (`M`) | ✅ | |
| Key selected / shown, key per-channel toggles | ~ | keying writes all channels of the selection |
| Shift / offset / adjust keys, animation clean-up, setup pose | ~ | Setup pose = the Setup mode; no bulk key retiming |
| Animation duration, rename, duplicate, delete | ✅ | |
| Stepped playback, reverse playback, speed control | ✅ | toolbar: `Step`, `⏴`, speed select |

## Dopesheet & graph editor

| Feature | Status | Notes |
|---|---|---|
| Dopesheet rows per timeline with key diamonds | ✅ | |
| Drag keys to retime, delete key (right-click / button), select key | ✅ | |
| Curve type buttons for selected keys | ✅ | |
| Ruler, playhead, loop range marks, fps zoom | ✅ | |
| Filter / lock / sync, jump-to-frame/key options | ~ | jumps exist (Q/E/W/S); no filter or lock |
| Graph editor: channels drawn as curves over time, values auto-framed per row | ✅ | `src/graph.js`, shared with the dopesheet as a tab |
| Graph: drag a key to retime + change value, shift-click adds a key, right-click deletes | ✅ | |
| Graph: draggable bezier handles, auto / flat / stepped / linear curve shaping | ✅ | handles follow the key's `curve` control points |
| Graph: retime (shape/value), store/swap, Favor tool, row filters, X/Y axis panes | ✗ | |
| Curves view, Audio view | ✗ | |

## Ghosting, preview, playback

| Feature | Status | Notes |
|---|---|---|
| Ghosting: frames before/after, step, per-direction tint | ✅ | bone-level ghosts |
| Ghosting: key ghosts, motion vectors, anchor, on-top, loop, selection-only | ✗ | |
| Preview pane with its own camera and optional separate animation | ✅ | |
| Play forward/backward, repeat, stepped, speed, loop range | ✅ | transport buttons + `D`/`A`, loop marks with `[`/`]` |
| First/last key, next/prev key, ±1/±10 frames | ✅ | |

## Drawing, colouring, blending

| Feature | Status | Notes |
|---|---|---|
| Slot/attachment tint with alpha, cached multiply tint | ✅ | |
| Blend modes | ✅ | normal / add / multiply / screen |
| Premultiplied-alpha handling on atlas write | ~ | flag written to the atlas; packing uses `source-over` compositing |
| Two-colour (light/dark) shading | ✗ | |
| Colour management / linear workflow, MSAA, anisotropic filtering | ✗ | |

## Texture atlas

| Feature | Status | Notes |
|---|---|---|
| Parse `.atlas` (pages, regions, rotate, splits, pads, orig/offset, index, pma) | ✅ | |
| Write `.atlas` | ✅ | |
| Unpacker: atlas + page PNG → per-region PNGs | ✅ | |
| Packer: shelf placement, rotation, POT, square, multiple-of-four, padding, edge padding, min sizes | ✅ | fixed defaults in the UI |
| Packer options UI (format, filters, wrap, whitespace stripping, bleed iterations, scale suffixes, multi-page limits, JPEG) | ✗ | |
| `packRects` density | ~ | shelf packer, not MaxRects — a few percent looser on awkward inputs |

## Import / export

| Feature | Status | Notes |
|---|---|---|
| Import Spine JSON (skeleton data) | ✅ | |
| Import `.atlas` + images | ✅ | |
| Import `.skel` binary | ✗ | by design: undocumented format |
| Import `.spine` project | ✗ | by design: proprietary encrypted container |
| Import PSD | ✗ | |
| Export Spine JSON (4.2 shape, pretty + minified) | ✅ | round-trips through the importer, see the test suite |
| Export project file | ✅ | |
| Export atlas + page PNG | ✅ | |
| Export video / image sequence / gif / html | ✗ | |
| CLI / automation | ✗ | |

## Editor UX

| Feature | Status | Notes |
|---|---|---|
| Tools: translate, rotate, scale, pose, create, weights | ✅ | shear tool ✗ |
| Axis space: local / parent / world / none | ✅ | |
| Viewport pan, zoom-to-mouse, zoom-to-fit, 100%, lock zoom | ✅ | |
| Backgrounds: checkers / solid / gradient, pixel grid | ✅ | |
| Selection: click, shift-add, tree selection, hover highlight | ~ | no box select, no stored selections 0–9, no cut/copy/paste |
| Tree: bones, slots, constraints, attachments, skins, events; rename (F2), duplicate, delete | ✅ | |
| Properties panel for bones/slots/attachments/constraints/animations/events | ✅ | |
| Metrics panel | ✅ | |
| Undo / redo (snapshot based, 60 steps) | ✅ | |
| Panes: editor, tree, dopesheet, **graph**, weights, mesh tools, slot colour, animations, preview, ghosting, metrics | ✅ | dopesheet and graph share the bottom pane as tabs; outline, audio, curves, problems panes ✗ |
| Hotkey remapping, hotkey popups, settings persistence, tooltips, welcome screen | ✗ | |
| Mesh wireframe / triangles / dimming, image names, region names | ~ | wireframe + names for bones yes, image/region name overlays ✗ |

## Deliberate simplifications (`ponytail:` markers in code)

* Constraint solvers are behavioural approximations of the documented features, isolated in
  `applyIk` / `applyTransform` / `applyPath` (`src/runtime.js`) so they can be replaced without
  touching the model. Upgrade path: swap in a reference solver once its math is pinned by
  observation rather than guesswork.
* Meshes render with per-triangle affine texture mapping instead of a WebGL shader — correct for
  small triangles, no perspective correction. Upgrade path: replace `View.drawMesh` with a WebGL
  renderer if a mesh ever spans a large perspective distortion.
* Undo is snapshot-based (`JSON.stringify` of the project). Fine at editor scale; upgrade path:
  command log if projects grow past a few thousand objects.
* The packer is shelf-based; upgrade path: MaxRects pass inside `packRects`.

## Next, in the order that buys the most parity

1. **Physics constraints** — 4.2's headline feature; needs a solver design, not a port (parsed, exported and keyed today).
2. **Two-colour (light/dark) rendering** — stored, animated and exported today, not shaded.
3. **Ghosting: key ghosts and motion vectors**; ghosting anchor/on-top/selection-only.
4. **Graph extras**: retime (shape/value), store/swap, Favor tool, row filters.
5. **Mesh edit extras**: trace, refine, generate, soft selection, deformed view.
6. **Weights extras**: pies, weld, prune, swap, update bindings.
7. **Packer options UI** and multi-page export; JPEG output.
8. **Hotkey remapping + settings persistence + tooltips**, then box select, stored selections and copy/paste.
9. **Import: PSD layers.** (`.skel` binary and `.spine` projects stay unsupported by design.)
