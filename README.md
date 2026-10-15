# rig2d

A native desktop **2D skeletal animation editor** in Rust: rig skeletons, paint
mesh weights, keyframe a timeline, shape curves in a graph editor, simulate
physics and export to the Spine JSON format.

An independent implementation built around the published Spine JSON skeleton
format — it reads and writes the same files the Spine editor exchanges with its
runtimes.

![the editor](checks/screenshot.png)

## Features

* **Viewport** — pan (middle/right drag), zoom about the cursor, grid, bone
  gizmos, atlas-backed attachments, mesh wireframes, a per-bone weights overlay
  and onion-skin ghosting.
* **Rigging** — bones (hierarchy, length, rotation, scale, shear, colour), slots,
  draw order, skins, and every attachment kind: region, mesh, weighted mesh,
  path, bounding box, point and clipping.
* **Mesh & weights** — region → mesh, distance-falloff auto-bind, a weights brush
  (add / replace / remove) with radius, strength and falloff, plus normalize,
  limit-to-4, smooth and clear; mesh editing (drag, add, delete, retriangulate,
  hull outline) and path editing.
* **Constraints** — IK (1–2 bones: mix, softness, bend positive, compress,
  stretch, uniform), transform (rotation/translate/scale/shear mixes, relative,
  local) and path (position/spacing/rotate modes, mixes).
* **Physics** — physics constraints in the Spine 4.2 format (one bone each:
  `x` / `y` / `rotate` / `scaleX` / `shearX` weights, `limit`, `fps`, `inertia`,
  `strength`, `damping`, `mass`, `wind`, `gravity`, `mix` and the `*Global`
  flags) simulated with a faithful port of the reference solver, so a rig moves
  the same way here. See [Third-party licences](#third-party-licences).
* **Animation** — rotate, translate, scale, shear, attachment, colour,
  two-colour, deform, draw-order, event and constraint timelines; stepped,
  linear and bezier keys; auto-key; frame snapping; a dopesheet and a graph
  editor with draggable bezier handles.
* **Texture atlas** — parse and write `.atlas`, a shelf packer
  (rotation, POT, square, multiple-of-four, padding), and an unpacker that turns
  an atlas plus its page image back into per-region PNGs.
* **Desktop app** — preferences in `%APPDATA%\rig2d\settings.json`, recent files,
  drag-and-drop, 60-deep undo/redo, and a full keyboard shortcut set
  (Help ▸ Keyboard shortcuts).

## Building and running

The MSVC toolchain is used (a few native crates' import libraries cannot be built
by the GNU toolchain). `tools/cargo.ps1` wraps cargo with the right toolchain and
`PATH`:

```
.\tools\cargo.ps1 run --release -p rig2d-gui     # start the editor
.\tools\cargo.ps1 test                           # all crates
```

Without the helper: `cargo +stable-x86_64-pc-windows-msvc run -p rig2d-gui`.
The release binary lands at `target\release\rig2d.exe` (~6.4 MB, no runtime
dependencies). Deleting `%APPDATA%\rig2d\settings.json` resets the preferences.

## Layout

```
crates/rig2d-core   the engine: model, curves, runtime, keys, io, ops  (serde only)
crates/rig2d-gui    the app: eframe/egui shell, panels, viewport, tools
checks/             screenshot and click harness used to verify the window by eye
tools/golden.mjs    regenerates the differential fixture
testdata/golden.json  expected values the Rust engine must reproduce
```

## Verification

```
crates/rig2d-core   45 unit tests
                    + 1 differential test against a reference engine
crates/rig2d-gui    16 tests: session logic, preferences, dropped files, dirty
                    state, authoring and weights tools, camera framing, physics
                    playback, atlas UVs, curve modes, path editing, mesh hotkeys,
                    panels and tools rendered headlessly, and simulated pointer
                    input with undo
```

The differential test is the important one: `tools/golden.mjs` builds a rich rig
(two-bone IK, transform and path constraints, mesh, weighted mesh, linked meshes,
bounding box, point, deform, draw order and events) in a reference engine,
evaluates it over time and records every bone matrix, slot geometry, draw order
and event. `crates/rig2d-core/tests/golden.rs` loads the same projects through the
Rust importer and must reproduce every number within `1e-6`.

Regenerating the fixture needs the JavaScript reference engine beside this repo
(`../rig2d`):

```
node tools/golden.mjs
```

## Format compatibility

* **Import** — Spine JSON skeletons (regions, meshes, weighted meshes, skins,
  constraints and timelines), plus `.atlas` and its images.
* **Export** — Spine JSON in the 4.2 shape, readable by the community runtimes and
  by the editor.
* Constraint fields follow the 4.2 spellings (`mixRotate`, `mixX`, `mixY`,
  `mixScaleX`, `mixScaleY`, `mixShearY`; `compress`/`stretch`/`uniform` as
  booleans), with the older names still accepted on import.
* Not supported: the proprietary `.spine` project container and the undocumented
  `.skel` binary.

## Third-party licences

The physics solver is ported from the Spine Runtimes; see
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md) for the licence and
attribution that redistribution requires. The rest of the project is an
independent implementation.

## Licence

MIT — see `crates/*/Cargo.toml` for the package metadata.
