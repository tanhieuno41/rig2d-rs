# REA findings — Spine 4.2.43 (installed at `G:\spine`)

Recon done before writing any code. Every claim below is tagged:
**[obs]** observed in an artifact on this machine · **[inf]** inference · **[unk]** unknown.

## 1. Target identity

| Item | Value | Evidence |
|---|---|---|
| Product | Spine launcher + editor, Esoteric Software LLC | `G:\spine\User\spine.log` [obs] |
| Launcher version | 4.3.01 | `spine.log` line 1 [obs] |
| Editor version | 4.2.43 (`User\version.txt` = `4.2.43`; `settings\start-1.json`.lastEditorVersionNumber) | [obs] |
| Runtime | Bundled JRE via jpackage (`launcher\1\bin\java.dll`, `launcher\2\bin\java.exe`, `lib\modules` 45 MB, `bin\ffmpeg-windows.exe`, `bin\oxipng-windows.exe`) | [obs] |
| UI toolkit | Swing/AWT desktop app (`awt.dll`, `fontmanager.dll`, `prefs.dll`, `jawt.dll`) | [obs]/[inf] |
| Platform | Windows 10 Pro amd64, NVIDIA RTX 5060 Ti, Java2D/OpenGL 4.6 | `spine.log` [obs] |
| Versions present | update payloads 3.6.53, 4.0.64, 4.1.24, 4.2.43 | `User\updates\` [obs] |

## 2. What could and could not be read

| Artifact | Result |
|---|---|
| `User\updates\4.2.43`, `4.1.24`, `4.0.64` (editor payloads, 11–13 MB) | **Not a ZIP.** No End-Of-Central-Directory; magic `00 c6 2a b5 …`, high-entropy — proprietary encrypted container. [obs] |
| `User\updates\3.6.53.jar` (10.7 MB) | Valid ZIP, 3438 entries, 3340 `.class`, **all names obfuscated** (`ti.class`, `ox.class`, `rH.class`). [obs] |
| `User\backup\coin-pro-1-3.6.53.spine` (project file) | Binary, high-entropy — encrypted, not JSON. [obs] |
| `User\settings\launcher-1.json` | Binary/encrypted. [obs] |
| `User\prefs.json`, `settings\editor-*.json`, `settings\views-*.json`, `settings\start-1.json`, `hotkeys.txt`, `settings\hotkeys-1.txt` | **Plaintext** — richest local evidence. [obs] |
| `User\cache\tips\*.gif` (17), `User\cache\news\*.png` (15) | Named feature demos, names only. [obs] |
| REA/decompiler tooling on machine | **None registered.** No `open_binary`/`analyze_javascript_application` MCP tools in session; no jadx / Ghidra / CFR / Procyon / dnSpy / Hopper / IDA on disk. `java`, `javac`, `python`, `node`, `dotnet` present. [obs] |

**Decision:** static code analysis of the editor was **not** pursued. The 4.2.43 payload is an
encrypted container, so recovering code means defeating a technical protection measure, and the
3.6.53 jar is obfuscated. Both are out of bounds for this project. The feature inventory below is
built from **plaintext local configuration + names** plus **public documentation** — i.e. observed
behaviour and published behaviour, not copied implementation.

## 3. Feature inventory (local evidence)

### 3.1 View panes — `settings\views-1.json`, `views-2.json` [obs]
`Editor, Preview, Tree, Animations, Dopesheet, Graph, Timeline, Weights, Mesh Tools, Skins,
Slot Color, Outline, Metrics, Ghosting, Audio(4.3), Curves(4.3)`.
Pane layout is a serialized split tree (`{class:split|pane, horizontal, percent, contents[]}`).

### 3.2 Tools — `settings\hotkeys-1.txt` [obs]
`Translate (V), Rotate (C), Scale (X), Shear (Z), Pose (B), Create (N), Weights (G)`;
axis space `Local / Parent / World`; `Bone Compensation`, `Attachment Compensation`, `Pixel Snapping`.

### 3.3 Selection & tree [obs]
Select By: bones / child bones / descendant bones / colored bones / slots / draw order /
attachments / visible attachments / IK / path / physics / transform constraints.
10 stored selection slots; cut/copy/paste/duplicate/delete/rename/visibility; draw-order up/down ±5;
tree re-parent (parent/child/prev-sibling/next-sibling, bone variants); filters (bones, slots,
attachments, text search); folder & path view; hide skeleton/skin names.

### 3.4 Creation [obs]
`Bone, Slot, Folder, Skin, Skin Placeholder, Bounding Box, Clipping, Path, Point, Animation, Event,
IK Constraint, Transform Constraint, Path Constraint, Physics Constraint`.

### 3.5 Mesh & weights [obs]
Mesh: `Freeze, Reset, Wireframe, Edit Mesh (Modify/Create/Delete/New/Reset/Generate/Trace/Refine/
Triangles/Dim/Isolate/Deformed)`, soft selection, hull vertices.
Weights: modes `Direct/Add/Remove/Replace`, `Brush±`, `Feather±`, `Strength±`, `Bind, Remove,
Update Bindings, Smooth, Auto, Prune, Pies, Overlay, Selected, Select Bones, Swap, Weld All,
Weld Overlapping`.

### 3.6 Constraints [obs]
`IK (softness, bend positive, compress, stretch, uniform)`, `Transform (rotation/translate/scale/
shear mix, relative, local)`, `Path (position/spacing/rotate mode, rotation, position, spacing,
rotate mix, translate mix)`, `Physics (simulate, deterministic)`.

### 3.7 Animation & keying [obs]
Setup⇄Animate mode (`ctrl+TAB`), `Auto Key`, `Setup Pose`, `Animation Clean Up`,
`Key Edited (K) / Active (L) / Selected (ctrl+L) / Shown (ctrl+shift+L)`,
per-channel keying: rotation, translate(X/Y), scale(X/Y), shear(X/Y), color, attachment;
curve types `Stepped / Linear / Bezier`; `Shift Keys, Offset Keys, Adjust Keys, Frame Keys`.

### 3.8 Dopesheet, Graph, Ghosting, Playback [obs]
Dopesheet: sync/lock/refresh, filters, rows, toolbar, loop start/end marks, jump-to-frame/key.
Graph: bezier handles (`Auto, Separate, Bounce, Flat, Ease In, Ease Out, Ease`), snapping,
X/Y panes, retime (shape/value), graph store/swap, "Favor" curve tool (Favor/Blend/Shift/Linear/
Average/Default/Setup).
Ghosting: frames before/after/current, keys before/after, motion vectors before/after (step +
threshold + tint), anchor, on-top, loop, selection-only.
Playback: forward/backward, stop, repeat, stepped/interpolated, first/last key, next/prev key,
±1/±10 frames, speed, loop range.

### 3.9 Attachments & drawing [obs]
Region, mesh, linked mesh, bounding box, clipping, path, point; `Color (M)`; slot color pane;
`blend modes`, tint/dark two-color, premultiplied alpha (`texturePacker.premultiplyAlpha`).

### 3.10 Texture packer / unpacker — `settings\editor-1.json` [obs]
Full packer parameter set: `format PNG/JPG, RGBA8888…, filterMin/Mag, wrapX/Y, maxWidth/Height,
minWidth/Height, pot, square, multipleOfFour, paddingX/Y, edgePadding, duplicatePadding, bleed +
bleedIterations, stripWhitespaceX/Y, rotation, alias, ignoreBlankImages, flattenPaths,
combineSubdirectories, useIndexes, scale[] + scaleSuffix[], scaleResampling[], jpegQuality,
prettyPrint, outputFormat, atlasExtension .atlas`, memory limit, fast mode.
Unpacker: `recentFiles.unpackInputFile` = `.atlas` → output dir of PNGs (`prefs.json`) [obs].

### 3.11 Project & import/export — `hotkeys-1.txt`, `prefs.json` [obs]
Project: `New/Open/Save/Save As`, auto-backup every 15 min, import project.
Import: `Import Data (.skel/.atlas)`, `Import PSD`.
Export: `Export (ctrl+E)`, `Repeat Last Export (ctrl+shift+E)`, `exportType`, `export {}` settings.
Recent-file workflow in `prefs.json` is unpack `.atlas` → work on `.spine` → export `.skel` [inf from paths].

### 3.12 Editor options — `settings\editor-1.json` [obs]
`bgType: checkers`, bg color/gradient, `pixelGrid`, `msaa`, `smoothing`, `anisotropic`, `bleed`,
`backfaceCulling`, `treeIndent`, `rowHeight`, `mouseMiddlePans`, `panMomentum`, `zoomToMouse`,
`defaultFPS: 30`, `framerate: 60` (`start-1.json`), `filter: LINEAR_EDGES`, `graphDragEdit`,
`dopesheetJumpToFrame/Key`, `deleteConfirm`, `autoBackup: 15`, `filter`/`ghosting` presets.

## 4. Unknowns (honest gaps)

- **[unk]** Exact IK iteration/softness/compress-stretch math and constraint solve order constants.
- **[unk]** `.spine` project container and the `.skel` binary export layout (encrypted / documented only as a JSON counterpart).
- **[unk]** Physics constraint solver semantics added in 4.2.
- **[unk]** PSD import layer semantics; 4.3 "Curves" and "Audio" pane behaviour.
- **[unk]** Whether the packer's exact rotation/bleed heuristics can be byte-identical (they need not be).

## 5. Boundary

Implemented from **publicly documented behaviour** only: the JSON export schema (documented by the
official runtimes), the feature/UX inventory above (the user's own config files), and public prior
art (DragonBones, Godot Skeleton2D, spine-runtimes docs). No proprietary code, no decrypted
container, no bundled assets, no `.spine`/`.skel` wire-format cloning. `docs/research-spine-features.md`
cites the public sources.
