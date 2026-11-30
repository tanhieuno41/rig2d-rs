# rig2d

A native desktop **2D skeletal animation editor** in Rust, built to work on the
files the Spine editor exchanges with its runtimes: `.json` skeletons, binary
`.skel` skeletons and `.atlas` pages. It also carries the same kind of headless
command line the Spine install ships.

An independent implementation, written against the published formats and the
editor's own documentation — no Spine code is used.

![the editor](checks/screenshot.png)

## Features

* **Viewport** — pan (middle/right drag), zoom about the cursor, a checkerboard
  and grid, world-coordinate rulers, bone gizmos, atlas-backed attachments, mesh
  wireframes, a per-bone weights overlay and ghosting with per-frame tints,
  keyframe ghosts and motion vectors.
* **Tools** — the full Spine tool set: Select, Translate (`V`), Rotate (`C`),
  Scale (`X`), Shear (`Z`), Pose (`B`), Create (`N`), Mesh (`M`) and Weights
  (`G`), with Local/Parent/World axes, bone/image compensation and pixel snapping.
* **Rigging** — bones (hierarchy, length, rotation, scale, shear, colour), slots,
  draw order, skins, and every attachment kind: region, mesh, weighted mesh,
  linked mesh, path, bounding box, point and clipping.
* **Mesh & weights** — region → mesh, distance-falloff auto-bind, a weights brush
  (add / replace / remove) with radius, strength and falloff, plus normalize,
  limit-to-4, prune, smooth and clear; mesh editing (drag, add, delete,
  retriangulate, hull outline) and path editing.
* **Constraints** — IK (1–2 bones: mix, softness, bend positive, compress,
  stretch, uniform), transform (rotation/translate/scale/shear mixes, relative,
  local), path (position/spacing/rotate modes, mixes) and physics.
* **Physics** — physics constraints in the Spine 4.2 format (one bone each:
  `x` / `y` / `rotate` / `scaleX` / `shearX` weights, `limit`, `fps`, `inertia`,
  `strength`, `damping`, `mass`, `wind`, `gravity`, `mix` and the `*Global`
  flags) simulated with a faithful port of the reference solver, so a rig moves
  the same way here. See [Third-party licences](#third-party-licences).
* **Animation** — rotate, translate, scale, shear, attachment, colour,
  two-colour, deform, draw-order, event and constraint timelines; stepped,
  linear and bezier keys; auto-key; frame snapping; loop marks; a dopesheet and a
  graph editor with draggable bezier handles.
* **Views** — the dockable column mirrors Spine: Tree, Weights, Mesh Tools,
  Skins, Slot Color, Outline, Metrics, Ghosting, Animations, Preview, Playback and
  Audio, each with its own body and a properties strip underneath, plus the full
  settings and texture-packer dialogs.
* **Texture atlas** — parse and write `.atlas`, a shelf packer (rotation, POT,
  square, multiple-of-four, padding) that composites the page images, and an
  unpacker that turns an atlas plus its page image back into per-region PNGs.
* **Desktop app** — preferences in `%APPDATA%\rig2d\settings.json` (BOM-tolerant),
  recent files, drag-and-drop, 60-deep undo/redo, and Spine's hotkey set
  (Help ▸ Hotkeys, `F1`).

## Command line

No arguments opens the editor; a subcommand runs headless, like `Spine.com`:

```
rig2d export  -i hero.json  -o out.skel -e binary      # json | binary | project
rig2d export  -i hero.json  -o out.json  -e json -m    # -m cleans the animations
rig2d import  -i hero.skel  -o hero.project.json -n hero
rig2d clean   -i hero.project.json
rig2d pack    -i images/    -o sheet -p 2048x2048
rig2d unpack  -i sheet.atlas -o regions/
rig2d info    -i hero.skel
```

## Format compatibility

| Format | Read | Write |
|---|---|---|
| Spine JSON skeleton (3.8 – 4.2) | yes, older shapes are upgraded on import | 4.2 shape |
| Binary `.skel` (4.2.x) | yes | yes, always 4.2 bytes |
| `.atlas` + page images | yes | yes |
| Project JSON (skeleton + editor state) | yes | yes |
| `.spine` project container | encrypted container — open the exported `.json` beside it | no |

Older skeletons import even when they use the pre-4.0 spellings: the flattened
bezier keys (`curve`/`c2`/`c3`/`c4`), a `hull` written as a vertex count, and
vertex arrays that disagree with their uv lists are all normalised on the way in.
A project imported from 3.8 is written back as a 4.2 file, the same way a newer
editor re-saves it.

### What "written the way Spine reads it" means here

Four details decide whether a correct-looking file assembles correctly in Spine,
and each one has a test:

* **Bone values are relative.** `rotate`, `translate` and `shear` keys are offsets
  from the bind pose, and `scale` keys are factors of it — not absolute values.
  Keying a pose therefore stores the *difference*; writing the pose itself applies
  the bind pose twice and pulls the rig apart.
* **A curve carries four control points per channel.** `TranslateTimeline`,
  `ScaleTimeline` and `ShearTimeline` have two channels, so their `curve` holds
  eight numbers; a two-colour key holds thirty-two. Writing four makes every
  channel after the first read past the end.
* **A weighted mesh has no marker.** It is weighted when `vertices` is not one
  value per uv coordinate, and each vertex is then
  `count, (bone, x, y, weight) * count`. Read as plain pairs, the mesh becomes a
  fan of triangles radiating from one point.
* **`"name": null` hides an attachment**, so the field is written rather than
  omitted; and `skeleton.spine` is always present, because a reader that cannot
  version the file has to guess the layout.

`animations.attachments` is written nested (`skin → slot → attachment → deform`),
constraint channels as bare key arrays, and `events` as a name-keyed map, which is
what 4.1+ expects; the older flat spellings still load.


## Building and running

The MSVC toolchain is used (a few native crates' import libraries cannot be built
by the GNU toolchain). `tools/cargo.ps1` wraps cargo with the right toolchain and
`PATH`:

```
.\tools\cargo.ps1 run --release -p rig2d-gui     # start the editor
.\tools\cargo.ps1 test                           # all crates
.\tools\cargo.ps1 run --release -p rig2d-gui -- info -i skeleton.skel
```

Without the helper: `cargo +stable-x86_64-pc-windows-msvc run -p rig2d-gui`.
The release binary lands at `target\release\rig2d.exe` (~7 MB, no runtime
dependencies). Deleting `%APPDATA%\rig2d\settings.json` resets the preferences.

## Layout

```
crates/rig2d-core   the engine: model, curves, runtime, keys, io, ops, skel  (serde only)
crates/rig2d-gui    the app: eframe/egui shell, theme, icons, panels, panes, view, cli
docs/               the Spine UI specification this port was built against
checks/             screenshot and click harnesses used to verify the window by eye
tools/golden.mjs    regenerates the differential fixture
testdata/golden.json  expected values the Rust engine must reproduce
reference/          the JavaScript editor this port was measured against (fixture only)
```

## Verification

```
crates/rig2d-core   48 unit tests
                    +  1 differential test against a reference engine
                    + 22 binary `.skel` conformance tests
                    +  4 keying round-trip tests
                    +  8 Spine-compatibility tests, run against Spine's own 4.2 export
crates/rig2d-gui    34 tests: session logic, preferences (including a BOM-preference
                    file), dropped files, every panel and ViewPane rendered headlessly,
                    tool behaviour, ghosting, preview mixing, playback transport,
                    atlas UVs, curve modes, mesh/path editing, CLI parsing,
                    export/import/clean/pack/unpack, and a check that no shape the UI
                    paints escapes the window
```

The differential test is the important one for the engine: `tools/golden.mjs`
builds a rich rig (two-bone IK, transform and path constraints, mesh, weighted
mesh, linked meshes, bounding box, point, deform, draw order and events) in a
reference engine, evaluates it over time and records every bone matrix, slot
geometry, draw order and event. `crates/rig2d-core/tests/golden.rs` loads the same
projects through the Rust importer and must reproduce every number within `1e-6`.

`crates/rig2d-core/tests/spine_compat.rs` is the file that keeps the port honest: it
ships Spine's own 4.2 export and the real 3.8 project, then pins the layout rules
above against them - the control-point count per channel, relative key values,
weighted meshes with no marker, `null` attachment keys, and the version field.
`crates/rig2d-core/tests/keying.rs` does the same for the other direction: key a
pose, replay it, and get the same pose back.

The `.skel` suite decodes seven real 4.2 exports (coin, tank, spineboy, raptor,
owl, goblins, spinosaurus), asserts every count and the animation names, round
trips them losslessly, and pins the documented limits of the codec plus its
behaviour on truncated and corrupted input.

Regenerating the golden fixture needs the JavaScript reference engine beside this
repo (`../rig2d`): `node tools/golden.mjs`.

## Third-party licences

The physics solver is ported from the Spine Runtimes; see
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md) for the licence and
attribution that redistribution requires. The rest of the project is an
independent implementation.

## Licence

MIT — see `crates/*/Cargo.toml` for the package metadata.
