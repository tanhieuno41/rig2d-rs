# Spine editor UI specification — implementation reference for a native Rust port

**Status:** research/specification only. No Rust source, no build, no `.spine` file, no editor binary was
inspected. Everything below is traceable to a fetched public documentation page or to a plaintext file that
already exists on this machine.

**Version scope**

| Layer | Version | Why it matters |
| --- | --- | --- |
| Local editor settings (`G:\spine\User\settings\editor-1.json`) | `spineVersion 4.0.64` | Oldest concrete truth for settings keys/defaults |
| Local editor settings (`G:\spine\User\settings\editor-2.json`) | `spineVersion 4.2.43` | Newest concrete truth for settings keys/defaults |
| Local layout (`views-2.json`) | `spineVersion 4.2.43`, `version:2` | Newest concrete pane-tree format |
| Local hotkeys (`hotkeys.txt`) | 4.0.64-era section set (no Audio/Curves/Skins views) | Primary hotkey table requested |
| Local hotkeys (`settings\hotkeys-1.txt`) | 4.2.43-era superset (398 lines) | Appendix A, authoritative for newer bindings |
| Public docs (esotericsoftware.com user guide) | live pages, fetched 2026-11-28; document the current **4.3** release | Behaviour, labels, menu contents |
| Public docs screenshots | mixture of 4.0, 4.2 and 4.3 captures | Pixel observation of palette/geometry |

**Notation.** `(inferred)` = reasoned from screenshots/geometry/keys but not stated by a page or file.
`(observed)` = measured from a documentation screenshot in this session. `(file)` = literal content of a local
file. Everything else is a direct statement of a fetched page.

**Colour math note.** `editor-1.json` stores colours as normalized RGBA floats; hex values here are the
0–255 conversion, and composited values are computed with straight alpha.

---

## 1. Window layout

### 1.1 Window frame and metrics

| Property | Value | Source |
| --- | --- | --- |
| Default window size | `933 × 700` | `editor-1.json`, `editor-2.json` (`windowWidth`, `windowHeight`) |
| Launch state | maximized (`windowMaximized: true`), not fullscreen (`windowFullscreen: false`) | `editor-1.json` |
| Last dialog position | `dialogX: -1`, `dialogY: -1` (sentinel = “not placed yet”; any dialog can be dragged and all later dialogs reuse that point, reset on window resize) | `editor-1.json`; [Views § Multiple monitors](https://esotericsoftware.com/spine-views) |
| Title bar height | 34 px (observed: rows `1..33` are the bar, `0` and `34` are a 1 px `#333333` border) | (observed) `views.png` |
| View tab strip height | ~22 px (observed 20–22) | (observed) `views.png` |
| Pane toolbar row height | 24 px (inferred from tab strip + toolbar stacking) | (inferred) |
| Row height (tree, dopesheet, graph rows) | **23** default | `editor-1.json` → `settings.rowHeight = 23` |
| Tree indent per level | **16** px default | `editor-1.json` → `settings.treeIndent = 16` |
| UI font size | **13** | `start-1.json` → `fontSize: 13` |
| Font family | `Bitmap` (Latin/Greek/Cyrillic only, medium+large sizes only) `Unicode` alternative | `start-1.json` → `font: Bitmap`; [Settings § Font](https://esotericsoftware.com/spine-settings) |
| Interface scale | `uiScale: 1` (100 %), `dpiScale: 1.25` | `start-1.json` |
| Editor frame rate | 60 fps | `start-1.json` → `framerate: 60`; [Settings § Editor frame rate](https://esotericsoftware.com/spine-settings) |
| Render policy | “Spine only renders when necessary … except when playing animations” | [Settings § Editor frame rate](https://esotericsoftware.com/spine-settings) |

“Spine looks a bit different from most applications because the entire user interface is custom built … Spine
uses hardware acceleration and renders at a high framerate, similar to how games are built” —
[User interface](https://esotericsoftware.com/spine-ui). A port therefore needs its own immediate-mode
widget layer, not an OS widget toolkit.

### 1.2 Title bar

Left → right, all in one 34 px strip (`#4B4B4B`-ish gradient over `#474747`, (observed)):

| # | Element | Behaviour | Source |
| --- | --- | --- | --- |
| 1 | **Spine logo button** (`spine` wordmark, orange “i” dot) | Opens the main menu (see §2.2). Drag does nothing special. | [UI § Main menu](https://esotericsoftware.com/spine-ui); (observed) `menu.png` |
| 2 | **License tier badge** — `PRO`, `ESSENTIAL`, `ENTERPRISE` | Static text | (observed) `menu.png` header shows `4.0.0 Professional` |
| 3 | **Open** (folder icon) | Opens project; **dragging it shows the recent-project list**; `shift`+click opens an OS file chooser at the project location | [UI § Titlebar buttons](https://esotericsoftware.com/spine-ui) |
| 4 | **Save** (floppy icon) | Saves; `shift`+click = “Save As” | same |
| 5 | **Undo** (curved arrow left) | `ctrl+Z` | same |
| 6 | **Redo** (curved arrow right) | `ctrl+shift+Z` / `ctrl+Y` | same |
| 7 | Vertical separator, then **project name** (`raptor-pro` in the 4.2 capture, greyed) | Current project file base name | (observed) `q_qs_editor.png` |
| 8 | … flexible space … | | |
| 9 | **Welcome / mail** button (envelope) | Opens the welcome screen; icon changes when there is unread news or changelog entries | [UI § Titlebar buttons](https://esotericsoftware.com/spine-ui) |
| 10 | **`Views` select box** (grid icon + word + caret) | Opens the view list (§2.4) | [Views § Open](https://esotericsoftware.com/spine-views) |
| 11 | **Minimize** (bar) | OS minimise | (observed) `q_qs_editor.png` |
| 12 | **Maximize / restore** (box) | OS maximise | (observed) |
| 13 | **Always-on-top toggle** (overlapping boxes) | `ctrl+shift+alt+T` | `hotkeys.txt` line 10; (observed) |
| 14 | **Close** (X) | Quit | (observed) |

When `Show FPS` is checked, “the editor framerate is shown in the title bar as frames per second during
animation playback. When not playing an animation, the FPS is not shown” —
[Settings § Show FPS](https://esotericsoftware.com/spine-settings). That is the FPS readout slot; there is no
separate status-bar FPS.

### 1.3 Where the transport, time and animation picker live

There is **no global transport bar**. Transport, timeline position and animation name are duplicated into
whichever timeline-bearing view is open, and the main toolbar carries the keying buttons:

| Control | Lives in | Source |
| --- | --- | --- |
| Transport (first key, previous key, play back, play forward, next key, last key, repeat/loop) | top row of Graph, Dopesheet, Timeline and Audio views | (observed) `dope_transport.png`, `timeline.png`, `audioview.png`; [Keys § Timeline](https://esotericsoftware.com/spine-keys) |
| Animation picker | the **overview row** (first row) of Graph and Dopesheet — the animation name is clickable and selects the animation in the tree; plus the dedicated Animations view | [Dopesheet § Overview row](https://esotericsoftware.com/spine-dopesheet), [Graph § Overview row](https://esotericsoftware.com/spine-graph), [Animations view](https://esotericsoftware.com/spine-animations-view) |
| Timeline position | `Current` field + frame number next to it in the Dopesheet; the cyan playhead in every timeline view | [Dopesheet § Timeline position](https://esotericsoftware.com/spine-dopesheet) |
| Keying / auto-key / axes / compensation | main toolbar at the bottom of the viewport | [Tools](https://esotericsoftware.com/spine-tools) |

### 1.4 Dockable pane system

Facts (all from [Views](https://esotericsoftware.com/spine-views) unless noted):

* Every tool is a **tab** in a dock; there are no floating/detached view windows yet (“Currently views cannot be
  moved outside the Spine window”).
* A tab drags to a new dock position; “an orange rectangle will appear where the tab can be dropped”; a tab can
  be dropped next to other tabs to form a stack of tabs.
* The **view name is underlined while that view has focus**. The graph, dopesheet, tree and viewport gain focus
  when clicked. Some hotkeys behave differently per focused view.
* Resize by dragging the edge between views (edge highlights red on hover).
* The **menu icon to the right of the tab** (hamburger) has `Minimize` and `Close`; right-click the icon
  minimizes, double-click the icon closes.
* A minimized view collapses to an **icon next to the `Views` select box**; clicking the icon restores the view
  to its previous position. `F9` (or the minimize-all button next to `Views`) toggles all views minimized.
* A closed view stays closed until reopened via the `Views` select box.
* The **editor-area toolbar can be unlocked**: “clicking the small lock icon to the left of the toolbar, then
  dragging it left or right.” Its position is stored twice: `toolbarPosition: "center"` (the setting) and
  `toolbarPosition: 0.5` (the drag fraction) — `editor-1.json`.
* Dialogs re-open at the last dragged position; that position resets when the window is resized.

**Pane-tree persistence format** (from `views-2.json`, `version: 2`, and the older inline form in
`prefs.json`): the layout is a JSON tree of nodes.

```
node      = split | pane
split     : { class:"split", horizontal:<bool>, percent:<float>, contents:[node, …] }
pane      : { class:"pane", contents:[<ViewName>, …], selected:<int>,
              minimized:<bool>, closed:<bool>, percent:<float>,
              sizeX:<int>, sizeY:<int>, percentY:<float> }
document  : { version:2, spineVersion:"4.2.43",
              panesSetup:<node>, panesAnimate:<node>,
              minimizedSetup:[<ViewName>…], minimizedAnimate:[<ViewName>…] }
```

* `horizontal: true` splits **along X** (children side by side); `horizontal: false` splits **along Y**
  (children stacked).
* `contents` of a `pane` is the **tab list**; `selected` is the active tab index.
* Minimized panes keep stale `sizeX/sizeY/percent` from before minimization (`115`, `311`, `475`, `1353` all
  appear), so those numbers must not be used to reconstruct a visible layout.
* `views-1.json` is the **older schema**: no `version` field, `sizeX: 0`, `sizeY: 0`, `selected` present only on
  one pane. `prefs.json` (3.6.53) stores the same trees inline without `class`/`pane` wrappers.

### 1.5 Default layouts

#### 1.5.1 Factory default (documented)

> “By default, Spine has the viewport on the left and the tree view on the right.” — [UI § Views](https://esotericsoftware.com/spine-ui)
> “In animate mode, by default Spine has the graph view at the bottom and the dopesheet view as a tab next to it.” — [UI § Setup/animate mode](https://esotericsoftware.com/spine-ui)

Expressed as split trees:

```
SETUP mode (factory)
  split horizontal=true                      (viewport | tree)
  ├── pane [Editor]                          ≈ 68 % width        (inferred: “viewport on the left”)
  └── pane [Tree]                            ≈ 32 % width        (inferred)

ANIMATE mode (factory)
  split horizontal=false                     (top band | bottom band)
  ├── split horizontal=true                  ≈ 76 % height
  │   ├── pane [Editor]                      ≈ 68 % of band width
  │   └── pane [Tree]                        ≈ 32 % of band width
  └── pane [Graph, Dopesheet]                ≈ 24 % height       (Dopesheet is the second tab)
```

The percentages are (inferred): the docs fix the *topology* and the *tab order* only. A port should hard-code
this topology as the first-run layout and let `views-*.json` override it.

#### 1.5.2 Real layouts found on this machine (decoded)

`views-2.json` → `panesAnimate` (the cleanest, self-consistent tree):

```
split horizontal=false  percent 0.3052476
├── pane [Graph, Dopesheet]   selected = 1  → Dopesheet tab active     ≈ 30.5 % height
└── split horizontal=true     percent 0.69                            ≈ 69.0 % height
    ├── split horizontal=true percent 0.63522726                      ≈ 63.5 % of this band
    │   ├── pane [Editor]
    │   └── pane [Preview]
    └── pane [Tree]                                                   ≈ 36.5 % of this band
```

`views-2.json` → `panesSetup` (contains four minimized panes, so geometry is stale):

```
split horizontal=true  percent 0.752549
├── split horizontal=true percent 1
│   ├── split horizontal=true percent 1
│   │   ├── pane [Editor]
│   │   └── pane [Slot Color]   minimized  (sizeX 115, sizeY 1353)
│   └── pane [Outline]          minimized  (sizeX 115, sizeY 1353)
└── split horizontal=true percent 0.6
    ├── split horizontal=false percent 0.4
    │   ├── pane [Preview]
    │   └── pane [Tree]         percent 0.6  (sizeX 475)
    └── pane [Skins]            minimized  (sizeX 311)
```

`minimizedSetup: ["Slot Color", "Outline", "Preview", "Skins"]`, `minimizedAnimate: []`.

`views-1.json` (4.0.64) shows a different, pre-`version:2` arrangement — Setup: `Preview/Editor` stacked, then
`Skins` to the right, and a lower band of `Mesh Tools | Tree`; Animate: `Graph/Dopesheet` on top, then
`Editor | Animations` beside `Tree`. Pane names observed in the two files: `Editor`, `Preview`, `Tree`, `Skins`,
`Mesh Tools`, `Graph`, `Dopesheet`, `Animations`, `Slot Color`, `Outline` — note **`Slot Color`**, the pre-4.3
name (the 4.3 changelog renames it: “Renamed `Slot Color` view to `Color`”).

### 1.6 Viewport position and chrome

The viewport is the `Editor` pane. It is not a normal view: it has no tab and no tab-strip; its chrome is drawn
directly over the canvas (all from [UI § Viewport](https://esotericsoftware.com/spine-ui), [Tools](https://esotericsoftware.com/spine-tools) and (observed) `q_qs_editor.png`):

```
┌──────────────────────────────────────────────────────────────┐
│ [mode icon] SETUP                                   (ruler, if on)│  ← top-left badge, 1 row
│ ┌──────────────────────────────────────────────────────────┐ │
│ (│)                                                          │ │  ← left ruler column, if enabled
│ r│                                                            │ │
│ u│              skeleton canvas (checkerboard)                │ │
│ l│                                                            │ │
│ e│                                                            │ │
│ r│                                                            │ │
│ ┌┐│                                                            │ │
│ │││  zoom slider (vertical, thumb)                              │ │
│ │││                                                            │ │
│ └┘│                                                            │ │
│ 🔍│  (zoom to 100 %)                                           │ │
│ ⛶ │  (zoom to fit)                                             │ │
│ 🔒│  (lock zoom)                                               │ │
│   └──────────────────────────────────────────────────────────┘ │
│        [ Pose ][ Weights ][ Create ]  … main toolbar …  [opts]  │  ← bottom-centre toolbar
└──────────────────────────────────────────────────────────────┘
```

* **Mode badge** top-left: an icon plus the word `SETUP` or `ANIMATE`; clicking toggles mode (also
  `ctrl+TAB`). The icon is a T-posed figure in Setup and a bent/posed figure in Animate (observed `mode.png`
  shows the cyan T-pose figure + `SETUP`).
* **Zoom slider**: vertical, `+` at the top, `−` at the bottom, round thumb; shows and sets the zoom level.
* **Ruler button** sits *above* the slider (documented: “Rulers can be shown by clicking the ruler button above
  the zoom slider in the viewport”); `ctrl+shift+R` in 4.2.43 (`hotkeys-1.txt`), unbound in 4.0.64.
* **Below the slider**: magnifier button = zoom to 100 % (`ctrl+F`), expanding-box button = zoom to fit
  (`ctrl+shift+F`), then a padlock = `Lock Zoom` (unbound by default).
* **Rulers** (opt-in, `rulers: false` in `editor-1.json`): a red line plus a numeric value per axis tracks the
  mouse; units are world coordinates, i.e. pixels for unscaled images. Guides are “planned, not yet present”.
* The **main toolbar** floats at the bottom of the viewport, horizontally positioned by `toolbarPosition`
  (`left | center | right`, plus a `0..1` drag fraction); it can be dragged by its lock icon.

---

## 2. Menu tree

### 2.1 Actual topology (important for the port)

Spine has **no classic menu bar**. There is exactly one application menu (the Spine-logo dropdown) plus four
other menu surfaces:

1. **Main menu** — the Spine logo, top-left. Opened by click or `alt+F`. §2.2.
2. **`Views` select box** — top-right; it is the *view opener*, not a “View” menu. §2.4.
3. **Per-view menu icon** (hamburger in each view's tab strip) — `Minimize`, `Close`, and the view's own
   settings. §2.6.
4. **Context menus** — right-click in the tree, viewport, dopesheet, graph, skins, animations, audio. §2.7.

Consequently the “File / Edit / Animation / View / Views / Help” menu names in the brief do **not** exist as
top-level menus in Spine 4.0–4.3. §2.8 maps each requested group onto where those commands actually live so the
port can still implement the requested surface without inventing a menu bar the real editor does not have.

The main menu is also reachable by mnemonic: `alt+F` then `O` = open project, `shift+O` = OS chooser
([UI § Opening projects](https://esotericsoftware.com/spine-ui)); `alt+F, D` = Import Data
([Playback § Changing the timeline FPS](https://esotericsoftware.com/spine-playback)). So items carry
underlined access letters even without a visible bar.

### 2.2 Main (Spine-logo) menu — items in order

Header: the Spine wordmark plus the licence badge (`4.0.0 Professional` in the 4.0 capture) —
(observed) `menu.png`.

| # | Item | Hotkey (4.2.43) | Action | Source |
| --- | --- | --- | --- | --- |
| 1 | `New Project` | `ctrl + shift + N` | New empty project (with the default timeline FPS) | `hotkeys-1.txt`; [Playback](https://esotericsoftware.com/spine-playback) |
| 2 | `Open Project…` | `ctrl + O` | Spine's own file dialog; `ctrl+shift+O` = OS chooser | `hotkeys-1.txt`; [UI](https://esotericsoftware.com/spine-ui) |
| 3 | `Recent Projects` ▸ | — | Submenu of recent project files (§2.3) | (observed) `menu.png` |
| — | *separator* | | | (inferred, `menu.png`) |
| 4 | `Save Project` | `ctrl + S` | Save | `hotkeys.txt` |
| 5 | `Save Project As…` | `ctrl + shift + S` | Save under a new name | `hotkeys.txt` |
| — | *separator* | | | (inferred) |
| 6 | `New Skeleton` | `ctrl + N` | Adds another skeleton to the project | [Skeletons](https://esotericsoftware.com/spine-skeletons) |
| — | *separator* | | | (inferred) |
| 7 | `Import Project…` | *(unset)* | Import a skeleton or animation from another `.spine` | [Import § Project](https://esotericsoftware.com/spine-import) |
| 8 | `Import Data…` | *(unset)*; mnemonic `alt+F, D` | Import Spine JSON/binary | [Import § Data](https://esotericsoftware.com/spine-import) |
| 9 | `Import PSD…` | *(unset)* | 4.2+ PSD layer import | [Import PSD](https://esotericsoftware.com/spine-import-psd) |
| — | *separator* | | | (inferred) |
| 10 | `Export…` | `ctrl + E` | Export dialog | [Export](https://esotericsoftware.com/spine-export) |
| 11 | `Repeat Last Export` | `ctrl + shift + E` | Re-run last export without dialog | [Export](https://esotericsoftware.com/spine-export) |
| 12 | `Texture Packer…` | `ctrl + P` | Standalone packer dialog | [Texture packing](https://esotericsoftware.com/spine-texture-packer) |
| 13 | `Repeat Last Texture Packer` | `ctrl + shift + P` | (4.2+) re-run packer | `hotkeys-1.txt` |
| 14 | `Texture Unpacker…` | *(unset)* | Atlas → images | [Texture packing § Texture Unpacker](https://esotericsoftware.com/spine-texture-packer) |
| — | *separator* | | | (inferred) |
| 15 | `Settings…` | `F12` | Settings dialog (§6) | [Settings](https://esotericsoftware.com/spine-settings) |
| 16 | `Package Project…` | — | **4.3 only**: ZIP of project + images | [Spine 4.3 released](https://esotericsoftware.com/blog/Spine-4.3-released) |

Notes for implementation: the 4.0 capture shows exactly items 1,2,3,4,5,6,7,8,10,12,14,15 in that order, which
is why the 4.2 rows 9/11/13 are inserted at the positions shown (inferred from the hotkey file's ordering —
`hotkeys-1.txt` lists the Menu section in precisely this sequence: Main Menu, New Project, Open Project, Open
Project (Browse), Save Project, Save Project As, New Skeleton, Import Project, Import Data, Import PSD, Export,
Repeat Last Export, Texture Packer, Repeat Last Texture Packer, Texture Unpacker, Settings). `Repeat Last Export`
and `Repeat Last Texture Packer` may instead be in a submenu; the hotkey file lists them as flat actions
(inferred). 4.3 also adds `Package Project` near the Import/Export group (inferred position).

### 2.3 `Recent Projects` ▸ submenu

Lists the last opened project files (most recent first), plus recently used **folders**; the same list is
reachable by dragging the title-bar **Open** button ([UI § Titlebar buttons](https://esotericsoftware.com/spine-ui)).
Backing store on disk: `options.recentFiles.projectFile.paths[]` with `{path, time}` and
`options.recentDirs.dirs.paths[]` with `{path, time, favorite}` — `prefs.json`. Favourites (`★`) always sort to
the top of the list ([UI § File dialogs](https://esotericsoftware.com/spine-ui)).

### 2.4 `Views` select box (top right)

* Contents differ between **setup mode and animate mode**; animate mode has more views — [Views § Open](https://esotericsoftware.com/spine-views).
* Views already open are shown in **light grey** but still clickable (clicking focuses them).
* Each entry has an **icon + name**; the header row shows a small grid icon and the word `Views`.
* Minimized views appear as icons to the left of the select box; `F9` toggles minimize-all.

Union of view names in 4.2.43 (`hotkeys-1.txt` § Views, in file order, which is the list order (inferred)):

| Order | View | Hotkey | Mode availability |
| --- | --- | --- | --- |
| 1 | `Animations` | `alt + A` | both (4.3 allows it in setup too, “eg to pick slider animation”) |
| 2 | `Audio` | `alt + U` | both |
| 3 | `Dopesheet` | `alt + D` | animate (timeline-bearing) (inferred) |
| 4 | `Ghosting` | `alt + H` | animate (inferred) |
| 5 | `Graph` | `alt + G` | animate (inferred) |
| 6 | `Curves` | `alt + V` | animate (inferred) |
| 7 | `Metrics` | `alt + M` | both (animation metrics only in animate) |
| 8 | `Mesh Tools` | `alt + E` | both |
| 9 | `Outline` | `alt + O` | both |
| 10 | `Playback` | `alt + P` | animate (inferred) |
| 11 | `Preview` | `alt + R` | both |
| 12 | `Skins` | `alt + S` | both |
| 13 | `Slot Color` (4.3: `Color`) | `alt + C` | both |
| 14 | `Timeline` | `alt + L` | both |
| 15 | `Tree` | `alt + T` | both |
| 16 | `Weights` | `alt + W` | both |
| — | `Problems` | `alt + B` | **4.3 only** | 

`hotkeys.txt` (4.0.64) lists only 14 of these (no `Audio`, `Curves`, `Skins`) — matching the two era's feature
sets. `editor-2.json` (4.2.43) already persists `curvesCurves`, `curvesToolbar`, `curvesPresets`, confirming the
Curves view exists in 4.2.

### 2.5 The `New…` submenu, per object type

Every node's properties panel ends with a `+ New…` button whose menu is scoped to that node type
([Tree § Properties](https://esotericsoftware.com/spine-tree); observed `r_att_props.png`, `r_slot_props.png`).

`hotkeys.txt` order (4.0.64, lines 141–152) — reproduced verbatim:

```
New Bone
New Slot
New Skin Placeholder
New Bounding Box
New Path
New Clipping
New Animation
New Event
New Skin
New IK Constraint
New Transform Constraint
New Path Constraint
```

`hotkeys-1.txt` order (4.2.43, lines 239–253) — note `Clipping` moved before `Path`, `Point`, `Physics
Constraint` and `Folder` added:

```
New Bone
New Slot
New Skin Placeholder
New Bounding Box
New Clipping
New Path
New Point
New Animation
New Event
New Skin
New IK Constraint
New Path Constraint
New Physics Constraint
New Transform Constraint
New Folder
```

Type-scoped subsets actually offered, by parent node (documented across the guide):

| Parent selection | `New…` entries |
| --- | --- |
| Skeleton | `Bone`, `Slot` (via a slot's parent), `Animation`, `Event`, `Skin`, `IK Constraint`, `Transform Constraint`, `Path Constraint`, `Physics Constraint`, `Folder` |
| Bone | `Bone` (child, placed at the parent's tip), `Slot`, `IK/Transform/Path/Physics Constraint`, `Folder` |
| Slot | `Region…`, `Mesh…`, `Linked Mesh…`, `Bounding Box`, `Clipping`, `Path`, `Point`, `Skin Placeholder`, `Folder` |
| Attachment | `Linked Mesh…`, `Bounding Box`, `Clipping`, `Path`, `Point` |
| `Animations` node | `Animation`, `Folder` |
| `Skins` node | `Skin`, `Folder` |
| `Events` node | `Event`, `Folder` |
| `Constraints` node | `IK Constraint`, `Transform Constraint`, `Path Constraint`, `Physics Constraint`, `Folder` |

(`Bone` at the parent's tip — [Bones § Creating bones](https://esotericsoftware.com/spine-bones); `Linked Mesh`
— [Meshes § Linked meshes](https://esotericsoftware.com/spine-meshes); folders for animations/slots/events/skins
— respective pages. The exact per-parent filtering is (inferred) from what each page says can be created.)

### 2.6 Per-view menu (the hamburger)

Left click → dropdown with `Minimize` and `Close`; right click = minimize; double click = close. Each view's
dropdown additionally carries the **view settings** described per pane in §3 (e.g. Tree: “Show all skin
attachments / Hide skeleton names / Hide skin names / Hide skin bones and constraints / Hide viewport skin
bones”, observed `treesettings.png`; Dopesheet: `Hide toolbar`, observed `dopesettings.png`). 4.3 “Added menu
item to close a single tab” ([changelog](https://esotericsoftware.com/spine-changelog)).

### 2.7 Context menus

| Surface | Entries | Source |
| --- | --- | --- |
| Tree node | Expand/collapse this node and all children (right click on the node); right click a **visibility dot** = toggle the whole branch; double click a renameable node = rename dialog; double click `Animations`/`Events`/`Skins` = create new | [Tree § Expand and collapse, § Shortcuts](https://esotericsoftware.com/spine-tree) |
| Tree visibility dot | Toggle hide/show for node + all children | same |
| Viewport (anywhere) | Toggle between current tool and last tool | [Tools](https://esotericsoftware.com/spine-tools) |
| Edit-mesh mode | Switch `Modify` → `Create` → `Delete` tool | [Meshes § Edit mode](https://esotericsoftware.com/spine-meshes) |
| Dopesheet / Graph key | Select the key's item in the viewport/tree; in an unlocked graph with many curves, right click also narrows the graph to that bone's curves | [Graph § Selection](https://esotericsoftware.com/spine-graph), [Dopesheet § Selection](https://esotericsoftware.com/spine-dopesheet) |
| Dopesheet / Graph bone name | Collapse/expand that bone row | [Dopesheet § Bone rows](https://esotericsoftware.com/spine-dopesheet) |
| Filter button | Toggle the filter on/off | [Dopesheet § Filters](https://esotericsoftware.com/spine-dopesheet), [Graph § Filters](https://esotericsoftware.com/spine-graph) |
| Preview track button | Toggle the animation for that track | [Preview § Tracks](https://esotericsoftware.com/spine-preview) |
| Skins / Animations entry | Select it in the tree *without* making it active | [Skins view](https://esotericsoftware.com/spine-skins-view), [Animations view](https://esotericsoftware.com/spine-animations-view) |
| File-dialog entry | Remove it from the dialog's list | [UI § File dialogs](https://esotericsoftware.com/spine-ui) |

### 2.8 Mapping of the requested “File / Edit / Animation / View / Views / Help” groups

| Requested group | Where it really lives | Items |
| --- | --- | --- |
| **File** | main menu (rows 1–5, 15, 16) | New Project, Open Project, Recent Projects, Save, Save As, Package Project, Settings |
| **Edit** | main menu (6–9) + hotkeys + tree properties | New Skeleton, Import Project, Import Data, Import PSD — plus the un-menued edit verbs: Undo, Redo, Cut, Copy, Paste, Delete, Duplicate (`ctrl+D`), Rename (`F2`), Replace (`F4`), Select All (`ctrl+A`), selection groups, Show All Bones/Slots/Constraints (`ctrl+H`) |
| **Animation** | main menu + Dopesheet/Graph/Timeline toolbars + `Animate Mode` hotkeys | Export/Repeat Export (animation output), New Animation/New Event, Animation Clean Up, Auto Key, Next/Previous Animation, Setup Pose, Frame Keys, Track Current Frame, Stepped, Interpolated, Repeat, Loop Start/End |
| **View** | `Views` select box + per-view hamburger + options hotkeys | open/focus/minimize/close any view; view settings; `Select/Show/Names` toggles for Bones/Images/Others; Auto Scroll; Scroll To Selected; Rulers |
| **Views** | the `Views` select box itself | §2.4 |
| **Help** | split: `Instant Tooltips` (`F1`) and `Hotkey Popups` (`ctrl+shift+K`) are hotkeys, not menu items; documentation/forum/tips links live on the **welcome screen**; `Settings ▸ Files ▸ Log` and `Settings ▸ Application ▸ Launcher` expose diagnostics; `Log Out` / `Credits` sit in the Settings footer; the mail/envelope title-bar button opens the welcome screen | `hotkeys.txt`; [Welcome screen](https://esotericsoftware.com/spine-welcome-screen); [Settings](https://esotericsoftware.com/spine-settings); (observed) `r_set_menu.png` |

For the Rust port: implement one hamburger menu component driven by a `MenuModel`, and render it at the
Spine-logo position. Do **not** add a QMainWindow-style menu bar; the editor deliberately has none.

### 2.9 Dialogs launched from the menu

| Dialog | Opened by | Shape |
| --- | --- | --- |
| Open/New/Save project | `ctrl+O`, `ctrl+shift+N`, `ctrl+S` | Spine's own file dialog: `Files:` list (left, icon + name + star) and `Folders:` list (right, folder + name + star), a `Filter:` text box, `Browse` and `Cancel` buttons; type-to-filter, `enter` picks the first entry, `space` == Browse, `ctrl+V` pastes a path, `+` adds a folder. (observed) `filedlg.png`; [UI § File dialogs](https://esotericsoftware.com/spine-ui) |
| Export | `ctrl+E` | Left: type list (JSON, Binary, GIF, PNG, APNG, PSD, JPEG, AVI, MOV) and a settings table; bottom-left `Save` / `Load` of export-settings JSON, `Defaults`, `Preview`; right: preview panel with frame slider, bounds box, pixel size and estimated file size. [Export](https://esotericsoftware.com/spine-export) |
| Texture Packer | `ctrl+P` | Input folder, output folder, atlas name, `Settings` button (opens the packer settings dialog), `Save` for `pack.json`. [Texture packing](https://esotericsoftware.com/spine-texture-packer) |
| Texture Unpacker | menu item 14 | `Atlas` path, `Output folder`, `Unpremultiply alpha` checkbox. same page |
| Import Project | menu item 7 | project path + `Skeleton` / `Animation` choice, then a name/selection step. [Import](https://esotericsoftware.com/spine-import) |
| Import Data | menu item 8 | data file/folder, name, `Scale`, `New project`, and when unchecked `Create a new skeleton` / `Import into an existing skeleton` + `Ignore`/`Replace`. same page |
| Settings | `F12` | §6 |
| Find and replace | tree toolbar button | `Find`, `Replace`, `Match case`, `First occurence`, `Regular expression`, `Scope` (Entire project / Tree selection / Current skin / Selected skeletons), `Field` (Name / Path), `Types` multi-select, `Unused`, `Missing images`, `Show folders`, `All`, `None`, `Select`, `Replace`, plus a results panel with per-match checkboxes and green/red validity arrows. [Tree § Find and replace](https://esotericsoftware.com/spine-tree) |

---

## 3. Panes

Common anatomy of every pane (from [Views](https://esotericsoftware.com/spine-views) and the screenshots):

```
┌─ tab strip ──────────────────────────────────────────────┐
│ [icon] Name  │ [icon] Other tab            (⣿ menu icon) │  22 px; active tab is brighter, name underlined on focus
├─ view toolbar (optional, toggleable) ────────────────────┤
│ buttons …                                                │  24 px
├─ body ───────────────────────────────────────────────────┤
│                                                          │
└──────────────────────────────────────────────────────────┘
```

Icons observed per tab: `Weights` = coloured vertex square (`#ff8915`/`#6836ff` swatches), `Tree` = green/yellow
tree glyph, `Graph` = green curve, `Dopesheet` = dot grid, `Ghosting` = camera, `Slot Color` = colour wheel,
`Mesh Tools` = cyan mesh square, `Timeline` = cyan clock/track, `Audio` = waveform, `Preview` = play eye,
`Skins` = layered squares. `Weights`/`Mesh Tools`/`Slot Color`/`Preview`/`Ghosting` icons appear in the tab strip
in (observed) `tab.png`, `meshtools.png`, `ghosting.png`, `weightsview.png`.

### 3.1 Tree (`alt + T`)

* **Purpose:** hierarchical view of every skeleton and everything it contains. “The tree is central to using
  Spine.” — [Tree](https://esotericsoftware.com/spine-tree)
* **Header:** search box (magnifier + text) with `◀` `▶` previous/next-result buttons; filter buttons row:
  `Bones` (ring icon), `Slots` (paperclip), `Filter` (funnel, **red when active**), `Text search filters`
  (dashed box, **blue when active**), `Find and replace` (magnifier + pencil), then `Expand all` / `Collapse all`
  (the two document icons) — (observed) `tree_head.png`.
* **Body:** rows of `16 px × level` indent. Per row, left → right: visibility dot (skeletons/bones/slots/
  attachments/animations/skins/events), key button (animate mode only, orange when there are unkeyed changes),
  expand/collapse triangle, type icon, name, and **annotations** on the right edge (skin membership, constraint
  application) which are clickable and, with right click, select the related item without scrolling.
* **Row semantics:** clicking left of the icon toggles expand; right of the icon selects; `ctrl` toggles,
  `shift` range-selects. Right-click the node = recursive expand/collapse. Double-click the collapse button =
  collapse everything.
* **Properties panel** docked at the bottom of the tree: a header line `Type: name` in teal (observed
  `Skeleton: spineboy-pro`, `Slot: head`, `Event: footstep`, `2 Attachments`), the `⧉` duplicate / `R⇥` rename /
  `⊗` delete buttons at the top right, the property rows, then `+ New…` and `Set Parent` buttons. Some properties
  add a fourth button that jumps the selection to a related node.
* **Interactions:** drag-and-drop reparenting (with a short anti-misfire delay); auto-scroll while dragging
  past the top/bottom edge; wheel scroll while dragging; right click while dragging expands/collapses;
  hover a slot/region/mesh node for the image preview popup (disabled when `Tooltips` is off; `F1` forces it);
  `F2` or double-click renames; `Enter` focuses search; `F3`/`shift+F3` next/previous match.
* **Filters:** type filters hide node types and turn the funnel red; hiding attachments makes viewport
  attachment selections resolve to the slot; hiding bones hides the `Draw Order` node and shows slots in draw
  order; `Text search filters` hides non-matching nodes.
* **Search syntax:** `*` any chars, `?` one char, `\` escape, `/regex/` regular expression.
* **View settings** (hamburger): `Show all skin attachments`, `Hide skeleton names`, `Hide skin names`,
  `Hide skin bones and constraints`, `Hide viewport skin bones` (observed order); the docs also describe
  `Show slot folders under bones`, `Show slot paths` (keys `treeShowSlotFolders`, `treeShowSlotPaths` exist in
  `editor-2.json`). Defaults: `treeHideSkeletonNames:false`, `treeHideSkinNames:false`,
  `treeHideSkinBones:false`, `treeShowAllSkins:false`, `treeShowSlotPaths:true` (4.2),
  `hideSkinBones:true` (= “Show inactive skin bones” off, the setting formerly called *Hide viewport skin
  bones*). 4.3 adds an `Only pinned skins` option to “Show all skin attachments”.
* **Persisted state:** `treeFilter`, `treeFilters[]`, `treeScroll`, `textSearchFilters`, `treeColors` (4.2).

### 3.2 Editor (viewport)

Covered in §1.6 and §4. No tab, no view menu. Pan = right-drag / `J`+left-drag; zoom = wheel /
`ctrl`+right-drag / `U`+left-drag; `ctrl+F` 100 %, `ctrl+shift+F` fit; `Lock Zoom` freezes the zoom level.

### 3.3 Preview (`alt + R`)

* **Purpose:** play animations with runtime-like controls (crossfade, multiple simultaneous tracks, additive).
  “The outline view is similar but shows the current pose.” — [Preview](https://esotericsoftware.com/spine-preview)
* **Body:** a viewport-like canvas (same pan/zoom rules) drawn **without** the editor's selection overlays.
* **Right column, top:** a `Skeleton:` select box when the project has more than one skeleton, then a vertical
  list of every animation of that skeleton, exactly as named in the tree; folders use the same prefixes.
  Right click a track button toggles the animation for that track; right click an animation selects it in the
  tree; left click sets it on the active track (= `setAnimation`), clicking again clears it (= `setEmptyAnimation`).
* **Right column, bottom:** `Speed:` slider with `100` and a reset-to-100 % button; `Mix:` slider with its reset
  button; then `Track:` and the track buttons `0 1 2 3 4 …` (right click toggles that track's animation); up to
  15 tracks, a new row appears when the last track is used. `Alpha`, `Hold previous`, `Additive` and `Repeat`
  buttons apply to the *next* animation played; `alpha`/`hold previous`/`additive` are hidden for track 0.
  (observed) `previewanims.png`: `Speed: 100`, `Mix: 0.25` (the persisted default `previewMix: 0.25`).
* **View settings:** `Hide controls`, `Play current animation`, `Show bones`.
* Note for the port: 4.3 “Improved preview animation mixing. Removed hold previous button” (changelog) — keep
  `Hold previous` behind a version switch.

### 3.4 Animations (`alt + A`)

* **Purpose:** “quick access to the animations for the selected skeleton … eliminates the need to find the
  `Animations` node in the tree.” — [Animations view](https://esotericsoftware.com/spine-animations-view)
* **Header:** the tab strip carries a **new-animation icon** to the right of the tab; 4.3 adds duplicate and
  delete buttons.
* **Body:** `Skeleton:` select box (multi-skeleton projects) + a flat list mirroring the tree, folders included;
  click = make active (same as clicking the animation's visibility dot), double click = rename dialog, right
  click = select in tree without activating.
* 4.2.43 persists nothing of its own; 4.3 allows it in setup mode and supports dragging animations/folders
  in and out of the view.

### 3.5 Dopesheet (`alt + D`)

* **Purpose:** show/edit key *timing* only, for many properties at once ([Dopesheet](https://esotericsoftware.com/spine-dopesheet)).
* **Row 1 (view settings / position):** `Current` button + numeric frame field, `Loop Start` button + field,
  `End` button + field. (observed) `audioview.png`: `[Current] [5] [Loop Start] [ ] [End] [ ]`.
* **Row 2 (toolbar):** `Sync` toggle (blue when on), `Key Shown` (key icon), clipboard group
  (`Copy` `Cut` `Delete` `Paste`), `Shift`, `Offset`, `Adjust`, `Auto Key`. (observed) `dope_tb1.png`.
  The filter button and the lock/refresh/select trio are at the right of the toolbar; with `Sync` on, the filter
  and lock buttons are hidden.
* **Row 3 (transport + timeline):** first key, previous key, play back, play forward, next key, last key,
  repeat/loop (blue when on); then the ruler with orange diamonds on keyed frames and an orange vertical line
  on the highest keyed frame; the cyan playhead triangle + line marks the current frame. (observed)
  `dope_transport.png`.
* **Body:** `overview row` (animation name + every key below it), `bone rows` (collapsible with `−`/`+`,
  draggable to reorder, name click selects the bone in the viewport), `property rows` (coloured key rectangles;
  white when several key types share a frame; interpolation shown as straight = linear, slightly curved = Bézier,
  dotted = stepped, absent = no transition), and at the bottom `Draw Order` and `Event` rows.
* **Bottom-left:** horizontal zoom slider with `−`/`+` and the `Zoom Keys` fit button. (observed) `dope_zoom.png`.
* **Filter menu:** per-property-type checkboxes plus `Current tool`; `ctrl`/`shift` multi-select; `Reset`
  selects all; right click toggles the whole filter; funnel turns red when active.
* **Contents modes:** unlocked (rows follow selection; nothing selected = all rows) vs locked (rows frozen;
  `Refresh` re-reads the selection, `Select` selects all shown bones in the viewport).
* **View settings:** `Hide toolbar`, `Hide rows` (persisted as `dopesheetToolbar`, `dopesheetRows` in 4.2).
* **Sync:** mirrors the graph's visible curves and, when the dopesheet is directly above/below the graph,
  synchronises timeline zoom so keys align.

### 3.6 Graph (`alt + G`)

* **Purpose:** plot key *values* (Y) over time (X); the curve shows how the value changes. — [Graph](https://esotericsoftware.com/spine-graph)
* **Row 1 (edit modes):** axis-constraint buttons `X` and `Y` (blue when constrained), `Shift`, `Offset`,
  `Value`, `Shape`, `Frame`, `Auto`, heart (favor reset), favor-tool toggle, `Store`, `Swap`.
  (observed) `g_r1.png`.
* **Row 2 (row controls):** filter funnel (red when active), lock, refresh, select-bones, `Key Shown` (key icon),
  clipboard group (`Copy` `Cut` `Delete` `Paste`), curve-type buttons `Stepped` `Linear` `Bezier`, then the
  preset buttons `Automatic` `Separate` `Flat` `Bounce` `Ease out` `Ease in`. (observed) `g_row3.png`.
* **Row 3 (transport + timeline):** identical to the dopesheet's.
* **Body:** left column = rows (overview row with the animation name and a visibility dot; bone rows with a dot
  that sets all children; property rows with a dot per property). Right = the curve area; the Y axis labels are
  on the **right edge**; the `▶|` arrow under frame 0 adds space before frame 0.
* **Navigation:** right-drag pan, wheel zoom both axes, `alt`+right-drag zooms each axis separately; `Frame`
  fits all curves (or the selection); `Auto` keeps curves visible with intelligent zooming.
* **Snapping:** vertical snap back to the key's original frame when moving value; horizontal snap back to the
  original value when moving time; value snapping to other keys with a white guide line; `shift+alt` toggles
  snapping temporarily.
* **Handle modes:** `Value` (handles scale horizontally, min/max preserved) and `Shape` (handles move to keep
  the curve's shape).
* **Favor slider:** modes `Favor`, `Blend`, `Shift`, `Linear`, `Average (curve)`, `Average (frame)`,
  `Average (all)`, `Default`, `Setup`, `Store`; the heart resets it to centre.
* **View settings:** `Hide toolbar`, `Hide rows` (keys `graphToolbar`, `graphRows` in 4.2).
* **Persisted:** `graphFilters[]`, `graphSnap`, `graphSync`, `graphFavor`, `graphFavorMode`,
  `graphHideRows`, `graphHideToolbar`, `graphRetargeting`→`graphRetiming: "shape"` (4.2).

### 3.7 Timeline (`alt + L`)

A stripped-down copy of the timeline strip so it can be docked near the work area: “if the dopesheet or graph is
placed to the side of the viewport, the timeline they provide may be near the top of the Spine window. The
timeline view can be placed under the viewport to reduce how far the mouse needs to be moved.” —
[Timeline view](https://esotericsoftware.com/spine-timeline). Contents (observed `timeline.png`): transport row
(first/prev/back/forward/next/last/repeat), frame ruler with orange key diamonds + cyan playhead, and a zoom
slider with `−`/`+` and `Zoom Keys`.

### 3.8 Weights (`alt + W`)

* **Header controls:** `Mode:` select (`Direct`, `Add`, `Remove`, `Replace`), `Weight:` slider (Direct mode) or
  `Strength:` / `Size:` / `Feather:` sliders (brush modes), buttons `Smooth`, `Auto`, `Prune`, checkboxes
  `Pies`, `Overlay`, `Selected`, then the **Bones list** with a select-bones button, then `Bind` / `Remove` and
  `Update Bindings`. (observed) `weightsview.png`: `Mode: Direct`, `Weight:`, `Smooth` `Auto` `Prune`,
  `☑ Pies ☐ Overlay ☐ Selected`, `Bones:` + four coloured bone rows with `6% 15% 61%`, `Bind` / `Remove`,
  `Update Bindings`.
* **Bones list:** one row per bound bone with its colour swatch, a lock icon on hover (lock that bone's
  weights), the bone name (highlighted when it has weights), and the weight for the selected vertex (`*` when
  several selected vertices differ; a single `0` if mixed per 4.3 fixes). Drag to reorder — **order decides
  which triangles of a self-overlapping mesh draw on top**. Right click selects the bone in tree + viewport.
* **Bind workflow:** mesh first → `Bind` → click bones → `Bind`/`space`/`escape` to exit; or bones first →
  `Bind` → click a mesh. First bind runs auto weights.
* **Prune:** `Bones` (max influences per vertex) and `Threshold` sliders with a live preview and a count of
  removable weights; `Prune` also works on many meshes at once via a tree filter.
* **Weld:** `All` / `Overlapping` options; needs ≥ 2 shared bones.
* Persisted: `weightsMode: "direct"`.

### 3.9 Mesh Tools (`alt + E`)

Soft selection for vertex transforms. Contents (observed `meshtools.png`): `☑ Soft selection`, `Size:` slider
(80), `Feather:` slider (100), `☑ Hull vertices`. When adjusting `Size`/`Feather` a circle (and an inner feather
circle) is drawn in the viewport. Applies to mesh, path, bounding-box and clipping vertices; affected vertices
are drawn between cyan and dark blue; works together with the weights tool.

### 3.10 Skins (`alt + S`)

* **Header:** the tab strip has a **new-skin icon**; 4.3 adds duplicate/delete buttons and folder colours.
* **Body:** `Skeleton:` select box (multi-skeleton) + the skin list mirroring the tree; click = set active skin
  (same as the tree visibility dot), double click = rename, right click = select in tree without activating.
  Each row shows a **pin** on hover at the right edge; clicking pins (pin turns **orange**) and appends the skin
  to the pinned list at the bottom; clicking the orange pin unpins.
* **Pinned list:** all pinned skins are visible simultaneously; applied **bottom-up**, and if the active skin is
  not pinned it applies **last** (so it wins). Drag to reorder. — [Skins view](https://esotericsoftware.com/spine-skins-view)

### 3.11 Slot Color (`alt + C`) — 4.3 name: `Color`

* “provides a color chooser for the currently selected slots … when an attachment is selected the slot color view
  sets the color for the attachment's slot.” — [Slot Color view](https://esotericsoftware.com/spine-slot-color)
* **Body:** a large HSV disc with a hue strip on the left and a value strip on the right, a swatch row
  (checkerboard behind the alpha), then numeric fields `H:`, `S:`, `B:`, `R:`, `G:`, `B:`, `A:` and a hex field
  `FF0006CD`. (observed) `slotcolor.png` shows exactly `H 359 / S 100 / B 100 / R 255 / G 0 / B 6 / A 205` and
  `FF0006CD`.
* **Responsive:** “The contents of the slot color view adapts to the view's size. When sized larger, the hue,
  saturation, brightness, red, green, blue, and alpha controls are visible. When sized smaller, the controls are
  hidden.”
* 4.3: renamed `Color` and can set the colour of **any** item in setup mode (changelog).

### 3.12 Outline (`alt + O`)

* “a secondary display of the skeleton pose shown in viewport that is not cluttered with bones, the current
  selection, or the other UI elements” — [Outline view](https://esotericsoftware.com/spine-outline)
* Same pan/zoom rules as the viewport. **Clicking in the outline centres the viewport at that location**, and an
  orange rectangle briefly marks what the viewport currently shows.
* **View settings:** `Ghosting` (show/hide ghosts in this view).

### 3.13 Metrics (`alt + M`)

Read-only numbers, summed over all **visible** skeletons; animation metrics appear only in animate mode
([Metrics view](https://esotericsoftware.com/spine-metrics)):

`Skeletons` group — `Bones`, `Constraints`, `Slots`; `Attachments` group — `Total`, `Visible`, `Vertices`,
`Vertex transforms`, `Triangles`, `Area`, `Clipping polygons`, `Clipped triangles`; `Animation` group —
`Timelines`. With attachments selected, some rows show `selected / all` (e.g. `12 / 340`). 4.3 adds the number of
animations being applied. `prune`/`Smooth` guidance is repeated inline.

### 3.14 Ghosting (`alt + H`)

Panel of grouped controls, each group a collapsible box with a caret (observed `ghosting.png`, exactly):

```
▼ Frames            ☐ Before  ☐ After  ☐ Current
   [colour-before] [colour-after]  [Images ▾] [None ▾]
   Before frames: 6      [slider+field]
   After frames:  6      [slider+field]
   Frame step:    3      [slider+field]
▼ Keys              ☐ Before  ☐ After
   [colour-before] [colour-after]  [Images ▾] [None ▾]
   Before frames: 6
   After frames:  6
   Key frame step: 1
▼ Motion Vectors    ☐ Before  ☐ After
   [colour-before] [colour-after]
   Before frames: 3
   After frames:  3
   Threshold:     0
[☑ Anchor] [☐ On top] [☑ Loop] [bone-select] [lock] [refresh]
X offset: 0
Y offset: 0
```

Left select box = attachment display `None` / `Images` / `Solid`; right select box = outline
`None` / `Silhouette` / `Xray`. Left colour = before frames, right colour = after frames. `Anchor` fixes
`Frames` ghosts relative to frame 0 (Key Frames ghosts are always anchored); `On top` draws ghosts over the
skeleton; `Loop` lets ghosts run past the animation ends when `Repeat` is on; `X/Y offset` are pixels per frame
(foot-slide detection). Selection button = ghosts only for slots of selected bones, with lock + refresh.
4.3 adds a `Bones` setting and a master on/off eye button.
Persisted under `ghosting{}` in `editor-1.json`: `framesBefore 6`, `framesAfter 6`, `framesStep 3`,
`keyframesBefore 6`, `keyframesAfter 6`, `keyframesStep 1`, `motionVectorsBeforeStep 3`,
`motionVectorsAfterStep 3`, `motionVectorsThreshold 0`, `framesFill "Images"`, `framesOutline "None"`,
`keyframesFill "Images"`, `keyframesOutline "None"`, `anchor true`, `onTop false`, `loop true`, `offsetX 0`,
`offsetY 0`, plus the six tint colours:
`framesBeforeTint rgba(1, .15, .075, .65)`, `framesAfterTint rgba(.075, .15, 1, .65)`,
`keyframesBeforeTint rgba(1,1,1,.85)`, `keyframesAfterTint rgba(1,1,1,.85)`,
`motionVectorsBeforeTint rgba(1,.15,.075,.8)`, `motionVectorsAfterTint rgba(.075,.15,1,1)`.

### 3.15 Audio (`alt + U`)

“displays a timeline and the waveform for audio events keyed in the animation.” — [Audio view](https://esotericsoftware.com/spine-audio-view)
Contents (observed `audioview.png`): transport row; left column = audio-event key list (each event a row with a
unique colour swatch: `footstep1` green, `footstep2` magenta), a `100` volume slider with a mute button, an
audio-device select box (`Default audio device`), then a zoom slider with `−`/`+` and `Zoom Keys`; right =
per-event waveforms aligned to the shared timeline. Selecting a key sets the timeline position and dims the
other waveforms. An event with its tree visibility dot cleared is neither listed nor played.

### 3.16 Curves (`alt + V`)

No dedicated documentation page exists (the guide's Views index lists it as of 4.2/4.3 but the page is not
published). Established facts:

* Present as a view with a hotkey in 4.2.43 (`hotkeys-1.txt` line 39 `Curves View: alt + V`), absent in 4.0.64.
* Persisted settings in `editor-2.json`: `curvesCurves: true`, `curvesToolbar: true`, `curvesPresets: true`.
* Changelog entries: “Moved curves view presets out of the view menu”, “Animate curves view sidebar” (4.3.79),
  “When the last key is selected, the curves view shows the previous curve” (4.3.65), “Fixed curves view crash
  when deleting a key” (4.3.18), “Fixed bugs with curves default handles” (4.3.11).
* (inferred) It is a focused Bézier editor for the *single* selected key: a large zoomed curve widget showing
  the incoming/outgoing handles with the neighbouring keys, a preset row (Automatic / Separate / Flat / Bounce /
  Ease out / Ease in) mirroring the graph's presets, and an animated sidebar. It complements the graph, which
  becomes unreadable when many curves are shown. Treat this as an optional pane in v1 of the port.

### 3.17 Problems (4.3 only, `alt + B`)

“The new Problems view gathers warnings and project issues in one place, so you no longer need to hunt through
the tree for warning icons. Selecting a problem takes you directly to the item that needs attention. Many
problems can be resolved automatically with a single click!” — [Spine 4.3 released](https://esotericsoftware.com/blog/Spine-4.3-released).
Changelog adds: filter/view icons, `Fix` and `Fix all` buttons, a prune fix, and “Show in problems view when
image/audio path scanning was limited”. Plain list of severity icon + message + item path.

### 3.18 Cross-view behaviours worth copying

* “When keys are selected in the dopesheet, the same keys are selected in the graph. Likewise …” — selection is
  global, not per-view.
* `Auto Scroll` (`ctrl+/`) makes the tree follow viewport selection; `Scroll To Selected` (`/`) jumps the tree to
  the current selection; right click the auto-scroll button = scroll once.
* `Minimize Views` = `F9`; `ctrl+H` = “Show All Bones/Slots/Constraints”.

---

## 4. Toolbar and viewport chrome

### 4.1 Main toolbar geometry

Four rows tall, floating at the bottom edge of the viewport, horizontally placed per `toolbarPosition`.
Group order left → right (observed `toolbar.png` at 825×119 and `tb_full.png`):

```
┌────────────┬──────────────────────────────┬──────────────┬────────────┬──────────────────┐
│ Pose       │ Rotate   [ 98.433     ] (key)│ Local        │ Bones      │        ↑  👁  🏷  │
│ Weights    │ Translate[ -19.194|402.3](key)│ Parent(sel) │ Images     │ Bones  •  •  •   │
│ Create     │ Scale    [ 1.0   | 1.0 ] (key)│ World        │ Auto Key   │ Images •  •  •   │
│            │ Shear    [ 0.0   | 0.0 ] (key)│              │            │ Others •  •  •   │
└────────────┴──────────────────────────────┴──────────────┴────────────┴──────────────────┘
```

* **Tool column** (rows 1–3): `Pose` (`B`), `Weights` (`G`), `Create` (`N`). The active tool is drawn as a
  pressed/blue button; the docs' screenshot shows `Weights` active with a dark inset.
* **Transform block** (rows 1–4): `Rotate` (`C`), `Translate` (`V`), `Scale` (`X`), `Shear` (`Z`), each row =
  [coloured icon] name, then its numeric field(s), then a **key button** on the right. Rotate has **1** field;
  Translate, Scale and Shear have **2** (X, then Y). The active row is highlighted blue (observed: Translate).
* **Key button colours** (documented + observed): **green = no key at the current frame**, **orange = changed
  but not keyed**, **red = keyed at the current frame**. `r_keys_toolbar.png` shows Rotate green, Translate green,
  Scale **red**, Shear green.
* **Axes block** (rows 1–3): `Local`, `Parent`, `World`; single-select; the active one is blue. Stored
  `axisType`, default `parent` in 4.0.64 and `local` in 4.2.43. Special case: while typing a rotation with
  `World` selected the `World` button is highlighted **orange** (rotation is then clamped to 0–360); while
  typing a scale value the `Local` button is highlighted orange.
* **Compensation block**: `Bones` and `Images` toggles; both **flash orange** when compensation is active.
* **`Auto Key`** toggle (red/orange key icon) sits under `Images`.
* **Viewport-options grid** (3×3): rows `Bones`, `Images`, `Others`; columns selection (`↑`/cursor), visibility
  (`👁`), name tags (`🏷`). Persisted as `selectBones`, `showBones`, `boneNames`, `selectRegions`, `showRegions`,
  `regionNames`, `selectOthers`, `showOthers`, `othersNames`.
* A **lock icon** at the far left of the toolbar unlocks it for dragging (documented in [Views § Multiple monitors](https://esotericsoftware.com/spine-views); observed as a padlock left of the Pose/Weights/Create column).

### 4.2 Numeric field behaviour ([Tools § Numeric entry](https://esotericsoftware.com/spine-tools))

| Gesture | Effect |
| --- | --- |
| type + `enter`/`tab` | set the value |
| `+123` | relative add |
| `+-123` | relative subtract |
| `*2` / `/2` | multiply / divide |
| wheel over the field | change value |
| drag up/down on the field | change value |
| `shift` + wheel/drag | fine increment |
| arrows | change value for the active transform tool |
| `shift` + arrows | finer increment for the active tool |

4.3 adds full expressions: `value`/`v` for the current value (`10 + v * 8`), prefixes `+= -= *= /=`, constants
`boneLength`, `boneRotation`, functions `random`, `clamp` ([Spine 4.3 released](https://esotericsoftware.com/blog/Spine-4.3-released)).

### 4.3 Ruler columns of the viewport-options grid

Column 1 = **selectable** (items can still be selected from the tree), column 2 = **visible** (hidden bones are
still selectable and reappear under the cursor), column 3 = **name tags** (a tag can be clicked to select).
— [Tools § Viewport options](https://esotericsoftware.com/spine-tools)

### 4.4 Setup/Animate toggle

Icon + word at the top-left of the viewport; click to switch, or `ctrl+TAB`. Setup edits the bind pose; animate
edits the pose produced by the timeline position plus keys — [UI § Setup/animate mode](https://esotericsoftware.com/spine-ui),
[Keys](https://esotericsoftware.com/spine-keys). `modeTooltip` (true in `editor-1.json`) controls the tooltip
over this control.

### 4.5 Status readouts

The editor shows state in four places rather than a status bar:

1. **Title bar FPS** — only while playing, and only when `showFPS` is on.
2. **Mode badge** — `SETUP` / `ANIMATE` at the top-left of the viewport.
3. **Zoom slider position** — the vertical thumb; a transient readout appears while dragging (inferred).
4. **Tree properties header** — `Skeleton: name`, `Slot: name`, `Event: name`, `N Attachments`, in teal
   (`#2a86bf`-family, observed), which doubles as a breadcrumb; 4.3 adds explicit breadcrumbs for the editor
   selection.

Event names also flash above the skeleton in the viewport when an event key is passed
([Events § Viewport events](https://esotericsoftware.com/spine-events)).

---

## 5. Tool options

Global options that apply to several tools: the **axes** buttons, the **compensation** buttons, `Pixels`
(pixel snapping), and the viewport-options grid (§4.1). Per-tool options follow.

### 5.1 Select (implicit — there is no select tool)

“Instead of a dedicated selection tool, Spine uses a smart selection system.” Click selects; dragging from an
unselected item selects *and* manipulates it; `ctrl`+click adds; `ctrl`+drag box-selects; middle-drag always
box-selects; `space`/`escape`/double-click deselects; `page up`/`page down` walk the selection history;
`ctrl+digit` stores a selection group, `digit` recalls it (4.2 adds `shift+digit` to add). — [Tools § Selection](https://esotericsoftware.com/spine-tools)

### 5.2 Translate (`V`)

* Fields: `X`, `Y`. Axis constraining by dragging the red/green handles on the tool icon.
* `Local` = distance to parent in the item's own axes; `Parent` = distance to parent in the parent's axes;
  `World` = distance to the world origin. `Local`/`Parent` let several bones move the same distance in their own
  directions (e.g. lengthening both arms).

### 5.3 Rotate (`C`)

* Field: single angle. Pivot is always the bone origin. `shift` constrains to **15°** steps.
* `Local` = CCW rotation relative to the parent (0 = parent's +X). `Parent` = same as Local. `World` = CCW world
  angle (0 right, 90 up, 180 left, 270 down).
* Setup mode clamps to 0–360; animate mode allows arbitrary local angles (>360 records whole turns). With
  `World` selected the value is clamped even in animate mode and the `World` button turns orange.

### 5.4 Scale (`X`)

* Fields: `X`, `Y`. `Local` = local scale; `Parent` = same as Local; `World` = combined scale including parents
  (read-only — focusing the field switches the entry to local and highlights `Local` orange).
* Scale is always applied on the item's own axes. Flip with `-1`. Non-uniform scale shears children.

### 5.5 Shear (`Z`)

* Fields: `X`, `Y` (angles). Changes the angle between the X and Y axes; drag the handles on the icon to affect
  one axis. Works in Spine Essential (unlike meshes/weights).

### 5.6 Pose (`B`)

* No numeric fields. Drag the **origin** handle to translate (only the dragged bone moves even with a multi
  selection); drag anywhere else on the bone to rotate it toward a target icon at the tip. With several bones
  selected the rotation uses **multi-bone IK** so the last bone's tip reaches the target.
* Unlike other tools, clicking empty space deselects and dragging empty space box-selects.

### 5.7 Create (`N`)

* Setup mode only. Select the parent bone first, then click for a zero-length bone or drag to set the length.
  `shift` keeps the new bone unselected so siblings are easy to chain; `alt`+drag/click re-creates the selected
  bone in place (children and attachments unaffected).
* `ctrl`+drag first selects one or more attachments, then releasing `ctrl` and creating a bone moves those
  slots onto the new bone and names the bone after the first attachment's slot.

### 5.8 Weights (`G`)

Panel = `Mode` (Direct | Add | Remove | Replace), `Weight` (Direct) or `Strength`/`Size`/`Feather` (brushes),
`Smooth`, `Auto`, `Prune` (+ `Bones` and `Threshold` sliders inside Prune), `Pies`, `Overlay`, `Selected`,
Bones list with per-bone lock, `Bind`, `Remove`, `Update Bindings`, `Swap`, `Weld` (`All` / `Overlapping`).
Copy/paste of weights uses `ctrl+C`/`ctrl+V` on matching vertex counts. §3.8 has the behaviour.

### 5.9 Mesh edit (`Edit Mesh` button, not a toolbar tool)

* Tool switch by right click: `Modify` → `Create` → `Delete`.
* Buttons: `New` (rebuild hull by clicking, close on first vertex), `Reset` (4 corner vertices), `Generate`
  (densify at best deformation points, repeatable), `Trace` (+`Refresh`) with `Detail`, `Concavity`,
  `Refinement`, `Alpha threshold`, `Padding`, and 4.3's `Uniform` slider.
* Checkboxes: `Triangles` (dashed triangulation), `Dim` (dim the image), `Isolate` (hide other attachments),
  `Deformed` (`TAB`; toggles UV editing vs deformed view).
* `Freeze` (rotation 0, scale 1) and `Reset` (match vertices to UVs, drop weights + deform keys) live in the
  attachment properties, not in edit mode.
* 4.3 adds multi-mesh tracing and a `Trace` button on single-mesh properties.

### 5.10 Bone length (implicit handle)

In setup mode with `Rotate`, `Translate` or `Scale` active, hovering the tip of a selected bone shows the
length handle; drag to change length (multiple bones at once). `alt`+drag moves the child bones the same amount.
Alternative: the bone's `Length` property.

### 5.11 Compensation (`Bones` / `Images`) and `Pixels`

* `Images` makes attachments transform oppositely so the bone appears not to move them; in animate mode this is
  unsupported for region attachments and mesh changes need deform keys.
* `Bones` does the same for child bones (needs keys in animate mode).
* Both buttons flash orange while active; disable when no longer needed.
* `Pixels` snaps region attachments to whole screen pixels, restricting translation fractions to `.0`/`.5`.

---

## 6. Settings dialog (`F12`)

Window title `Spine Settings`; left navigation, right content, footer. Header shows the group path
(`Application - Files`). Nav tree (observed `set-ui.png` / `set-files.png`):
`Application` → `Launcher`, `Files`, `General`; then `User Interface`, `Viewport`, `Behavior` → `Dopesheet`,
`Graph`. Footer buttons: `Log Out`, `Credits`, `Defaults` (left); `Save`, `Cancel` (right).

Defaults below come from `editor-1.json` (`spineVersion 4.0.64`) unless marked 4.2 (`editor-2.json`) or
`start-1.json`. Where a key exists but the docs give only a label, the mapping is (inferred) from label semantics.

### 6.1 Application ▸ Launcher

| Control | Type | Default | Docs |
| --- | --- | --- | --- |
| Spine version | select box (`Latest stable`, `Latest beta`, downloaded versions, `Other…` free-text) | launcher-managed; local `version.txt` = `4.2.43` | Chooses the editor version for the next start; `Other…` accepts any released version |
| Start automatically | checkbox | `autoStart: false` (`start-1.json`) | Start the last-used editor without stopping at the launcher |

### 6.2 Application ▸ Files

Three read-only rows, each with a button that opens the folder:

| Row | Button(s) | Path |
| --- | --- | --- |
| `Backups` | `Browse` | Windows `<home>\Spine\backups`, macOS `~/Library/Application Support/Spine/backups`, Linux `~/.spine/backups` |
| `Hotkeys` | `Open`, `Defaults` | `<home>\Spine\hotkeys.txt` (the file quoted in §7) |
| `Log` | `Open` | `<home>\Spine\spine.log` (rewritten each start) |

### 6.3 Application ▸ General

| Control | Type | Default | Notes |
| --- | --- | --- | --- |
| `Color management` | checkbox | `colorManagement: false` (`start-1.json`) | Uses the monitor ICC profile; not available on Linux |
| *(sub-option)* linear blending | checkbox/select | `colorManagementLinear: false` | Only when colour management is on; gamma vs linear blending |
| `Editor frame rate` | numeric/slider | `framerate: 60` (`start-1.json`) | Max render FPS; does not affect the timeline FPS |
| `Reuse instance` | checkbox | `reuseInstance: true` | Open files in an existing instance (N/A on macOS) |
| `Show FPS` | checkbox | `showFPS: false` | FPS in the title bar while playing |
| `Welcome screen` | checkbox | `showWelcome: true` | Show on startup; else open the last project |

### 6.4 User Interface

| Control | Type | Default | Notes |
| --- | --- | --- | --- |
| `Language` | select | `English` (`start-1.json`) | Defaults to the OS language |
| `Font` | select `Bitmap` / `Unicode` | `Bitmap` | Bitmap is Latin/Greek/Cyrillic and only medium/large sizes; CJK needs its own font |
| `Font size` | select (small/medium/large) | `fontSize: 13` | Bitmap limited to medium/large |
| `Default timeline FPS` | numeric | `defaultFPS: 30` | Applies to new projects |
| `Interface scale` | numeric % | `uiScale: 1` (100 %) | >100 % uses 2× graphics; 100 %/200 % sharpest |
| `Row height` | numeric | `rowHeight: 23` | Dopesheet + graph rows |
| `Toolbar position` | select `left` / `center` / `right` | `toolbarPosition: "center"` (+ drag fraction `0.5`) | Places the main toolbar |
| `Toolbar text labels` | select `Automatic` / on / off | `toolbarText: "auto"` | `Automatic` hides labels when the toolbar no longer fits |
| `Tree indentation` | numeric px | `treeIndent: 16` | Indent per tree level |

### 6.5 Viewport

| Control | Type | Default | Notes |
| --- | --- | --- | --- |
| `Background` | colour swatches + pattern select + `bgSize` | `bgType: "checkers"`, `bgColor rgba(0.36862746, 0.3647059, 0.3764706, 1)`, `bgGradientColor rgba(0.2784314, 0.2784314, 0.29803923, 0.6039216)`, `bgTypeColor rgba(0.24705882, 0.24705882, 0.23921569, 0.2784314)`, `bgSize: 50` | Alpha can be zeroed per colour to drop that layer |
| `Backface culling` | checkbox | `backfaceCulling: false` | Skips triangles facing away |
| `Bone scale` | numeric | `boneScale: 1` | Scales bone sizes and zoom levels |
| `Color bleed` | numeric px | `bleed: 2` | Copies neighbouring colours into transparent pixels to stop downscale artifacts |
| `Dim unselected skeletons` | checkbox | `dimSkeletons: false` | |
| `Highlight attachments` | checkbox | `highlightAttachments: true` | |
| `Highlight smoothing` | checkbox | `highlightSmoothing: true` | Unchecked = pixelated highlight (pixel art) |
| `Missing images` | checkbox | `missingImages: true` | Checked = red “missing” image; unchecked = black |
| `Multisample anti-aliasing` | checkbox / sample count | `msaa: 0` | Only affects mesh-hull and clipping edges |
| `Pixel grid` | checkbox | `pixelGrid: false` | Rasterises to a 2048×2048 budget per skeleton |
| `Smoothing` | slider 0–11 | `smoothing: 8` | 0 = nearest, 1–10 = linear 10–100 %, 11 = bicubic |
| `Anisotropic filtering` | checkbox | `anisotropic: true` | +33 % GPU memory per image; affects exports |
| `Keep edges` | checkbox | `filter: "LINEAR_EDGES"` | No smoothing on translucent pixels (string enum ⇒ checkbox) |

### 6.6 Behavior

| Control | Type | Default | Notes |
| --- | --- | --- | --- |
| `Automatic backup` | checkbox (+ interval) | `autoBackup: 15` | Saves into the backup folder when the project changed; 15 is the minute interval (inferred) |
| `Delete confirmation` | checkbox | `deleteConfirm: true` | |
| `Double click shortcuts` | checkbox | `doubleClick: true` | Rename-on-double-click, deselect-on-double-click etc. |
| `Interface animations` | checkbox | `animations: true` (`start-1.json`) | Menu/dialog animations |
| `Middle mouse pans` | checkbox | `mouseMiddlePans: false` | Unchecked = middle-drag box-selects (default) |
| `Pan momentum` | checkbox | `panMomentum: true` | |
| `Smooth scrolling` | checkbox | `smoothScrolling: true` | |
| `Tooltips` | checkbox | `tooltips: true` | Off still allows `F1` on demand |
| `Zoom to mouse` | checkbox | `zoomToMouse: true` | Unchecked = zoom about the viewport centre |
| Keyboard layout | select `qwerty`/`qwertz`/`azerty` | `keyboardType: "qwerty"` | Fixes `Y`/`Z` swapping on macOS non-QWERTY (documented as “choose your keyboard layout”) |

### 6.7 Behavior ▸ Dopesheet

| Control | Default | Notes |
| --- | --- | --- |
| `Box select pause` | `dopesheetBoxSelectPause: false` (4.2 only) | Requires a brief pause so the box survives |
| `Jump to frame` | `dopesheetJumpToFrame: true` | Clicking empty space moves the timeline |
| `Jump to key` | `dopesheetJumpToKey: true` | Clicking a key moves the timeline to it |

### 6.8 Behavior ▸ Graph

| Control | Default | Notes |
| --- | --- | --- |
| `Box select pause` | `graphBoxSelectPause: false` (4.2 only) | |
| `Drag to edit` | `graphDragEdit: true` | Dragging empty space manipulates the selection |
| `Jump to frame` | `graphJumpToFrame: false` | |
| `Jump to key` | `graphJumpToKey: true` | |

### 6.9 Settings keys not shown in the documented groups

Present in `editor-1.json`'s `settings` object but not described on the Settings page, therefore either
4.2-only additions or hidden from the dialog (list them so nothing is lost):

`dopesheetJumpToFrame`, `dopesheetJumpToKey`, `graphDragEdit`, `graphJumpToFrame`, `graphJumpToKey`,
`toolbarPosition`, `bgSize`, `msaa`, `boneScale`, `filter` — all mapped above; plus, from `editor-2.json` (4.2):
`defaultCurve: "linear"` (“the new 'last chosen' default curve option” in 4.3 is its successor),
`treeColors: true`, `dopesheetBoxSelectPause`, `graphBoxSelectPause`.

### 6.10 Non-settings persisted state (needed for a faithful port)

Top-level keys in `editor-1.json` that describe editor state rather than dialog settings:
`showBones false`, `showOthers true`, `showRegions true`, `boneNames false`, `regionNames false`,
`othersNames false`, `selectBones true`, `selectRegions true`, `selectOthers true`, `autoKey false`,
`modeTooltip true`, `menuTooltip false`, `rulers false`, `previewMix 0.25`, `volume 1`, `mute false`,
`audioDevice null`, `axisType "parent"`, `weightsMode "direct"`, `meshDeform true`, `meshTriangles true`,
`meshDim false`, `meshIsolate false`, `ghosting{…}`, `texturePacker{…}`, `export{}`, `exportType null`,
`graphSync false`, `graphSnap false`, `graphFavor false`, `graphFavorMode "favor"`, `graphHideRows false`,
`graphHideToolbar false`, `dopesheetHideToolbar false`, `dopesheetFilter false`, `dopesheetFilters []`,
`graphFilter false`, `graphFilters []`, `treeFilter false`, `treeFilters []`, `treeScroll true`,
`textSearchFilters false`, `treeShowAllSkins false`, `treeHideSkinNames false`,
`treeHideSkeletonNames false`, `treeHideSkinBones false`, `hideSkinBones true`, `boxSelectToast false`,
`dialogX/Y -1`, `windowWidth 933`, `windowHeight 700`, `windowMaximized true`, `windowFullscreen false`,
`glowLogo false`, `spineVersion "4.0.64"`.

---

## 7. Hotkeys — complete table, verbatim from `G:\spine\User\hotkeys.txt`

Format is exactly what the editor prints: `Action: binding`. A **trailing blank** means the action is currently
unbound. Duplicated section names, duplicated action names (alternative bindings) and the odd quoting of
`'W'`, `'S'`, `'R'`, `'F'` are reproduced as-is. Modifier spelling is lower-case `ctrl` / `shift` / `alt`; key
names are upper-case or the documented `KEY_NAME` tokens ([Key names](https://esotericsoftware.com/spine-key-names)).

### 7.1 General (first block)

```
Undo: ctrl + Z
Redo: ctrl + shift + Z
Redo: ctrl + Y
Setup/Animate Mode: ctrl + TAB
Zoom To Fit: ctrl + shift + F
Zoom To 100%: ctrl + F
Lock Zoom: 
Fullscreen: ctrl + shift + alt + F
Always On Top: ctrl + shift + alt + T
Instant Tooltips: F1
Hotkey Popups: ctrl + shift + K
Pan Drag: J
Zoom Drag: U
Pan Move: 
Zoom Move: 
```

### 7.2 Views

```
Minimize Views: F9
Animations View: alt + A
Dopesheet View: alt + D
Ghosting View: alt + H
Graph View: alt + G
Metrics View: alt + M
Mesh Tools View: alt + E
Outline View: alt + O
Playback View: alt + P
Preview View: alt + R
Slot Color View: alt + C
Timeline View: alt + L
Tree View: alt + T
Weights View: alt + W
```

### 7.3 Tools

```
Shear Tool: Z
Scale Tool: X
Rotate Tool: C
Translate Tool: V
Pose Tool: B
Create Tool: N
Weights Tool: G
Last Tool: 
Local Axes: 
Parent Axes: 
World Axes: 
Bone Compensation: 
Image Compensation: 
Nudge Up: shift + UP
Nudge Up (10): UP
Nudge Down: shift + DOWN
Nudge Down (10): DOWN
Nudge Left: shift + LEFT
Nudge Left (10): LEFT
Nudge Right: shift + RIGHT
Nudge Right (10): RIGHT
Hide Selection: 
```

### 7.4 Options

```
Select Bones: ctrl + shift + B
Show Bones: ctrl + B
Bone Names: ctrl + shift + alt + B
Select Images: ctrl + shift + I
Show Images: ctrl + I
Image Names: ctrl + shift + alt + I
Select Others: 
Show Others: 
Other Names: 
Auto Scroll: ctrl + SLASH
Scroll To Selected: SLASH
```

### 7.5 Selection

```
Deselect: SPACE
Deselect: ESCAPE
Store Selection 0: ctrl + 0
Store Selection 1: ctrl + 1
Store Selection 2: ctrl + 2
Store Selection 3: ctrl + 3
Store Selection 4: ctrl + 4
Store Selection 5: ctrl + 5
Store Selection 6: ctrl + 6
Store Selection 7: ctrl + 7
Store Selection 8: ctrl + 8
Store Selection 9: ctrl + 9
Set Selection 0: 0
Set Selection 1: 1
Set Selection 2: 2
Set Selection 3: 3
Set Selection 4: 4
Set Selection 5: 5
Set Selection 6: 6
Set Selection 7: 7
Set Selection 8: 8
Set Selection 9: 9
Cut: ctrl + X
Cut: shift + DELETE
Copy: ctrl + C
Copy: ctrl + INSERT
Paste: ctrl + V
Paste: shift + INSERT
Delete: DELETE
Delete: BACKSPACE
Rename: F2
Visibility: H
Show All Bones/Slots: ctrl + H
Draw Order Down: MINUS
Draw Order Down (5): shift + MINUS
Draw Order Up: PLUS
Draw Order Up: EQUALS
Draw Order Up (5): shift + PLUS
Draw Order Up (5): shift + EQUALS
Replace: F4
Parent: ctrl + shift + UP
Child: ctrl + shift + DOWN
Previous Sibling: ctrl + shift + LEFT
Next Sibling: ctrl + shift + RIGHT
Expand/Collapse: ctrl + shift + ENTER
Parent Bone: ctrl + UP
Child Bone: ctrl + DOWN
Previous Sibling Bone: ctrl + LEFT
Next Sibling Bone: ctrl + RIGHT
Tree Up: alt + UP
Tree Down: alt + DOWN
Collapse: alt + LEFT
Expand: alt + RIGHT
```

### 7.6 Menu

```
Main Menu: alt + F
New Project: ctrl + shift + N
Open Project: ctrl + O
Save Project: ctrl + S
Save Project As: ctrl + shift + S
New Skeleton: ctrl + N
Import Project: 
Import Data: 
Export: ctrl + E
Repeat Last Export: ctrl + shift + E
Texture Packer: ctrl + P
Texture Unpacker: 
Settings: F12
```

### 7.7 General (second block)

```
Next Skin: PERIOD
Previous Skin: COMMA
```

### 7.8 Setup Mode

```
Set Parent: P
```

### 7.9 New

```
New Bone: 
New Slot: 
New Skin Placeholder: 
New Bounding Box: 
New Path: 
New Clipping: 
New Animation: 
New Event: 
New Skin: 
New IK Constraint: 
New Transform Constraint: 
New Path Constraint: 
```

### 7.10 Attachments

```
Color: M
Mesh - Freeze: 
Mesh - Reset: 
Mesh - Edit Mesh: 
Edit Mesh - Modify: 
Edit Mesh - Create: 
Edit Mesh - Delete: 
Edit Mesh - Deformed: TAB
```

### 7.11 Animate Mode

```
Next Animation: Y
Previous Animation: T
Auto Key: ctrl + shift + A
Lock Dopesheet: 
Refresh Dopesheet: 
Select Dopesheet Bones: 
Key Shift: 
Adjust Keys: 
Offset Keys: 
Current: 
Set Loop Start: LEFT_BRACKET
Set Loop End: RIGHT_BRACKET
Ghosting: I
```

### 7.12 Keying

```
Key Edited: K
Key Active: L
Key Selected: ctrl + L
Key Dopesheet: ctrl + shift + L
Key Translation: 
Key Rotation: 
Key Scale: 
Key Shear: 
Key Color: 
Key Attachment: 
```

### 7.13 Playback

```
Play Forward: D
Play Backward: A
Stop: 
Repeat: ctrl + R
Stepped: 
First Key: Q
Last Key: E
Next Key: 'W'
Previous Key: 'S'
Next Frame: 'R'
Next Frame (10): shift + 'R'
Previous Frame: 'F'
Previous Frame (10): shift + 'F'
Loop Start: ctrl + LEFT_BRACKET
Loop End: ctrl + RIGHT_BRACKET
```

### 7.14 Notes that affect implementation

* **Section order in the file** is the editor's own grouping: General, Views, Tools, Options, Selection,
  Menu, General, Setup Mode, New, Attachments, Animate Mode, Keying, Playback. The second `--- General ---` is
  a real quirk (skin cycling lives there), not a transcription error.
* **Key-name tokens** are the documented set: `A`–`Z`, `NUM_0`–`NUM_9`, `NUMPAD_*`, `APOSTROPHE`, `AT`,
  `BACK`, `BACKSLASH`, `BACKSPACE`, `CALL`, `CAMERA`, `CLEAR`, `COLON`, `COMMA`, `DEL`, `DELETE`, `DPAD_*`,
  `CENTER`, `DOWN`, `LEFT`, `RIGHT`, `UP`, `END`, `ENDCALL`, `ENTER`, `ENVELOPE`, `EQUALS`, `ESCAPE`,
  `EXPLORER`, `FOCUS`, `GRAVE`, `HEADSETHOOK`, `HOME`, `INSERT`, `LEFT_BRACKET`, `MEDIA_*`, `MENU`, `MINUS`,
  `MUTE`, `NOTIFICATION`, `NUM`, `NUM_LOCK`, `PAUSE`, `PAGE_UP`, `PAGE_DOWN`, `PERIOD`, `PICTSYMBOLS`, `PLUS`,
  `POUND`, `POWER`, `PRINT_SCREEN`, `RIGHT_BRACKET`, `SCROLL_LOCK`, `SEARCH`, `SEMICOLON`, `SLASH`, `SOFT_LEFT`,
  `SOFT_RIGHT`, `SPACE`, `STAR`, `SWITCH_CHARSET`, `SYM`, `TAB`, `VOLUME_DOWN`, `VOLUME_UP`, `BUTTON_*`,
  `F1`–`F24`. Single quotes around a name (`'w'`, `'W'`) make it a **typed-character** binding: it fires when
  that character is typed and repeats while held; `alt` is allowed with quotes, `ctrl`/`shift` are not.
  `#` and `//` start comments (4.3.07).
* Everything unbound by default (`Lock Zoom`, `Pan Move`, `Zoom Move`, `Last Tool`, all three axes, both
  compensations, `Hide Selection`, `Select Others`/`Show Others`/`Other Names`, all `New …`, all per-property
  `Key …`, `Mesh - …`, most `Edit Mesh - …`, `Stop`, `Stepped`, `Lock/Refresh Dopesheet`, …) means the port
  must ship real actions with empty default bindings rather than omit them.

---

## 8. Colour and typography

### 8.1 Editor-configured colours (authoritative, from `editor-1.json`)

| Key | RGBA floats | Hex | Role |
| --- | --- | --- | --- |
| `bgColor` | `0.36862746, 0.3647059, 0.3764706, 1` | `#5E5D60` | Base viewport background |
| `bgGradientColor` | `0.2784314, 0.2784314, 0.29803923, 0.6039216` | `#47474C` @ 60 % | Gradient layer over the base |
| `bgTypeColor` | `0.24705882, 0.24705882, 0.23921569, 0.2784314` | `#3F3F3D` @ 28 % | Checker-pattern layer |
| `bgType` | `checkers` | — | Pattern type (`checkers` default) |
| `bgSize` | `50` | — | Pattern size in world units (inferred unit) |

Composite check (so a port can reproduce the look exactly):

* light checker square = `bgTypeColor` over `bgColor`
  → `0.278·63 + 0.722·94 = 85`, `0.278·63 + 0.722·93 = 85`, `0.278·61 + 0.722·96 = 86` ≈ **`#555556`**;
  measured in `views.png` as **`#545357`** (observed — within 1 LSB).
* dark checker square = `bgGradientColor` over `bgColor`
  → `0.604·71 + 0.396·94 = 80`, `0.604·71 + 0.396·93 = 80`, `0.604·76 + 0.396·96 = 84` ≈ **`#505054`**;
  measured **`#4F4E51`** (observed).
* Checker pitch measured 35–36 px at a 1121 px-wide window and 15–16 px at 960 px (observed) — the pattern is
  world-locked and scales with viewport zoom (inferred).

### 8.2 Palette observed in documentation screenshots

All values are (observed) from 1× captures; treat them as the render target, not as source constants.

| Hex | Where |
| --- | --- |
| `#333333` | outermost window border / menu popup body |
| `#2D2D2D` | inset wells: tree body behind rows, graph curve area, dopesheet row gutters, breadcrumb strip |
| `#2E2E2E` | title-bar right cluster background, unselected tab strip |
| `#3E3E3E` | toolbar trough / group background |
| `#474747` → `#4F4F4F` | title-bar vertical gradient |
| `#4F4F4F` | pane borders, 1 px separators, splitter lines |
| `#585858` | default pane body background (tree body, settings content, view bodies) |
| `#5D5C5F` / `#5C5B5E` | alternating tab-strip cells |
| `#666666` | inactive button face / disabled text background |
| `#6E6E6E` | 1 px inner highlight on pane edges |
| `#757575` | secondary text, scrollbar thumb |
| `#FFFFFF` | primary text, key glyphs, white (multi-type) keys |
| `#C8C8C8`–`#EBEBEB` | anti-aliased text edges |
| `#2A86BF` | **selection / active accent** (active tool, active axis, active tab, pressed toggle) |
| `#296795` | darker accent (menu item hover, `#296795` in `menu.png`) |
| `#77A5A6` | dopesheet/graph lane tint (row band + timeline area) |
| `#738181` | selected tree row background |
| `#F84E1D` / `#FF4001` | **orange** — keyed-frame diamonds, “changed but unkeyed” key buttons |
| `#02DC01` / `#00B000` | **green** — “no key” key buttons, valid replacement arrows, used-image icon |
| `#00FFFF` | **cyan** — playhead line + frame triangle, `SETUP` badge glyph, tint-black swatch hints |
| `#F28B0D` | orange pin (pinned skin), warning icons |
| `#FF8915` / `#6836FF` | weights bone swatches (first two bones) |
| `#1326FF` / `#FF2613` | ghost “after” / “before” default tints (blue / red) |
| `#FF0006` + alpha `205` | slot-colour example in `slotcolor.png` |
| `#000000` | graph curve area behind dimmed curves, missing-image fallback |

### 8.3 Typography and metrics

| Property | Value | Source |
| --- | --- | --- |
| Base font size | **13 px** | `start-1.json` |
| Font | Bitmap atlas font (default) / Unicode TTF | `start-1.json`; [Settings](https://esotericsoftware.com/spine-settings) |
| Text colour | near-white `#FFFFFF` on `#585858`/`#2D2D2D`; teal `#4FB3D9`-family for property headers (observed) | (observed) |
| Row height | **23 px** | `editor-1.json` |
| Tree indent | **16 px** per level | `editor-1.json` |
| Checker size | 50 (world units) | `editor-1.json` |
| Title bar | 34 px | (observed) |
| View tab strip | 22 px | (observed) |
| Toolbar rows | 4 rows for the transform block; 3 rows for the tool column, axes, compensation, options grid | (observed) `toolbar.png` |
| Button face | flat rectangle, 1 px lighter top edge, 2 px corner rounding (inferred) | (inferred) |
| Icon size | 16 × 16 inside 24 px buttons (inferred from pixel counts) | (inferred) |
| Disabled state | text at ~45 % opacity, no highlight (4.3 “improved … disabled states”) | (inferred) |

### 8.4 Iconography notes for the port

Every icon is a glyph drawn from a sprite atlas, not a font ligature. Distinct glyphs needed at minimum: the
Spine wordmark, open folder, floppy, undo/redo arrows, envelope, grid (`Views`), window controls, hamburger,
minimize/collapse chevrons, expand/collapse, visibility eye/dot, key, paperclip, pen, filter funnel, magnifier,
pencil-magnifier, document-add/-remove, lock (open/closed), padlock (toolbar drag), play/stop/step-skip icons,
repeat, clock, colour wheel, layer stack, curve, dot grid, camera, mesh square, waveform, ruler, crosshair
pieces — plus the per-type tree icons: skeleton (articulated figure), bone, slot (paperclip/diamond), region,
mesh, linked mesh, bounding box, clipping, path, point, animation (film), event (purple flag), skin (layered
squares), audio (waveform), folder (yellow), constraint variants (IK chain, transform arrows, path spline,
physics pendulum), and `root` (dotted circle).

---

## Appendix A — 4.2.43 hotkey superset (`G:\spine\User\settings\hotkeys-1.txt`)

`hotkeys.txt` at the repository root is the 4.0.64-era table. The editor also keeps a per-install copy at
`User\settings\hotkeys-1.txt` which is the **4.2.43** table (398 lines) and contains every 4.0 binding plus the
newer actions. Differences worth coding:

**New sections:** `--- Tree ---`, `--- Dopesheet ---`, `--- Graph ---`, `--- Ghosting ---` (each group of
actions previously sat inside `Animate Mode` / `Selection`).

**New/changed actions (verbatim bindings):**

```
Rulers: ctrl + shift + R
Top: HOME
Bottom: END
Focus - Dopesheet: 
Focus - Graph: 
Focus - Tree: 
Focus - Viewport: 
Focus - Weights: 
Mute: 
Highlight Pixels: 
Disable Constraints: 
Physics - Simulate: 
Physics - Deterministic: 
Audio View: alt + U
Curves View: alt + V
Skins View: alt + S
Attachment Compensation: 
Pixel Snapping: 
Mesh Tools - Soft Selection: 
Mesh Tools - Hull Vertices: 
Brush+: '''
Brush-: ';'
Feather+: '"'
Feather-: ':'
Weights - Direct Mode: 
Weights - Add Mode: 
Weights - Remove Mode: 
Weights - Replace Mode: 
Weights - Strength+: alt + '''
Weights - Strength-: alt + ';'
Weights - Bind: 
Weights - Remove: 
Weights - Update Bindings: 
Weights - Smooth: 
Weights - Auto: 
Weights - Prune: 
Weights - Pies: 
Weights - Overlay: 
Weights - Selected: 
Weights - Select Bones: 
Weights - Swap: 
Weights - Weld All: 
Weights - Weld Overlapping: 
Select All: ctrl + A
Select - Bones: 
Select - Child Bones: 
Select - Descendant Bones: 
Select - Colored Bones: 
Select - Slots: 
Select - Draw Order: 
Select - Attachments: 
Select - Visible Attachments: 
Select - IK Constraints: 
Select - Path Constraints: 
Select - Physics Constraints: 
Select - Transform Constraints: 
Previous Selection: PAGE_DOWN
Next Selection: PAGE_UP
Add Selection 0: shift + 0        (… through 9)
Duplicate: ctrl + D
Show All Bones/Slots/Constraints: ctrl + H
Draw Order Down: NUMPAD_MINUS
Draw Order Down (5): shift + NUMPAD_MINUS
Draw Order Up: NUMPAD_PLUS
Draw Order Up: NUMPAD_EQUALS
Draw Order Up (5): shift + NUMPAD_PLUS
Draw Order Up (5): shift + NUMPAD_EQUALS
Expand/Collapse: ctrl + shift + NUMPAD_ENTER
Scroll To Selection: 
Search: ENTER
Search: NUMPAD_ENTER
Search - Next: F3
Search - Previous: shift + F3
Search - Select All: ctrl + ENTER
Search - Select All: ctrl + NUMPAD_ENTER
Search - Clear: 
Tree Filter: 
Tree Filter - Bones: 
Tree Filter - Slots: 
Tree Filter - Attachments: 
Tree Filter - Text Search Filters: 
Show Slot Folders: 
Show Slot Paths: 
Show All Skin Attachments: 
Hide Skeleton Names: 
Hide Skin Names: 
Hide Skin Bones/Constraints: 
Hide Viewport Skin Bones: 
Open Project (Browse): ctrl + shift + O
Import PSD: 
Repeat Last Texture Packer: ctrl + shift + P
New Point: 
New Physics Constraint: 
New Folder: 
Mesh - Wireframe: 
Edit Mesh - New: 
Edit Mesh - Reset: 
Edit Mesh - Generate: 
Edit Mesh - Trace: 
Edit Mesh - Refine: 
Edit Mesh - Triangles: 
Edit Mesh - Dim: 
Edit Mesh - Isolate: 
Animation Clean Up: 
Track Current Frame: 
Frame Keys: 
Setup Draw Order: 
Setup Pose: ctrl + shift + J
Sync Dopesheet: 
Dopesheet Filter: 
Dopesheet Rows: 
Dopesheet Toolbar: 
Lock Graph: 
Refresh Graph: 
Select Graph Bones: 
Graph Filter: 
Graph Toolbar: 
Graph Rows: 
Hide Bezier Handles: 
Graph Frame: 
Graph Auto Frame: 
Bezier Handle - Auto: 
Bezier Handle - Separate: 
Bezier Handle - Bounce: 
Bezier Handle - Flat: 
Bezier Handle - Ease Out: 
Bezier Handle - Ease In: 
Bezier Handle - Ease: 
Graph Snapping: 
Graph X: 
Graph X - Momentary: 
Graph Y: 
Graph Y - Momentary: 
Graph - Shape Retime: 
Graph - Value Retime: 
Graph Store: 
Graph Store Swap: 
Favor Tool: 
Favor+ (5): 
Favor+ (10): 
Favor+ (15): 
Favor- (5): 
Favor- (10): 
Favor- (15): 
Favor - Favor: 
Favor - Blend: 
Favor - Shift: 
Favor - Linear: 
Favor - Average (curve): 
Favor - Average (frame): 
Favor - Average (all): 
Favor - Default: 
Favor - Setup: 
Favor - Store: 
Key Translate: 
Key Translate X: 
Key Translate Y: 
Key Scale X: 
Key Scale Y: 
Key Shear X: 
Key Shear Y: 
Select Keys: 
Stepped Curve: 
Linear Curve: 
Bezier Curve: 
Shift Keys: 
Offset Keys: 
Adjust Keys: 
Play Forward / Reset: 
Play Backward / Reset: 
Interpolated: 
Speed - Slower: 
Speed - Faster: 
Speed - 100%: 
Timeline Pan Drag: 
Timeline Pan Move: 
Timeline Frame Drag: 
Timeline Frame Move: 
Ghosting - Frames Before: 
Ghosting - Frames After: 
Ghosting - Frames Current: 
Ghosting - Keys Before: 
Ghosting - Keys After: 
Ghosting - Motion Vectors Before: 
Ghosting - Motion Vectors After: 
Ghosting - Anchor: 
Ghosting - On Top: 
Ghosting - Loop: 
Ghosting - Lock: 
Ghosting - Refresh: 
Ghosting - Selection Only: 
```

Note the two three-quote bindings `'''` and `'"'`/`':'`/`';'`: these are the quoted-character form (a literal
`'` key, a literal `"` key, and so on) — a port must parse `'X'` as “the character X” and `'''` as “the
apostrophe key”. 4.3 also documents `Attachment Hover`, `Paste Keys - Hold`, `Key Shown Hold`,
`Key Constrained`, `Bone Order Up/Down`, `Draw Order Top/Bottom`, `Flip Viewport`, `Zoom Drag Horizontal`,
`Zoom Move Horizontal`, `Image Path`, `Sequence`, `Region - Mesh`, `alt+B` for the Problems view
([changelog](https://esotericsoftware.com/spine-changelog), [4.3 release](https://esotericsoftware.com/blog/Spine-4.3-released)).

## Appendix B — sources

Fetched 2026-11-28 (all HTTP 200 unless noted):

- https://esotericsoftware.com/spine-ui
- https://esotericsoftware.com/spine-tools
- https://esotericsoftware.com/spine-tree
- https://esotericsoftware.com/spine-views
- https://esotericsoftware.com/spine-settings
- https://esotericsoftware.com/spine-cheat-sheet
- https://esotericsoftware.com/spine-dopesheet
- https://esotericsoftware.com/spine-graph
- https://esotericsoftware.com/spine-weights
- https://esotericsoftware.com/spine-ghosting
- https://esotericsoftware.com/spine-preview
- https://esotericsoftware.com/spine-meshes  (the brief's `spine-mesh` is a 404; `spine-meshes` is the page)
- https://esotericsoftware.com/spine-mesh-tools
- https://esotericsoftware.com/spine-animations-view
- https://esotericsoftware.com/spine-slot-color
- https://esotericsoftware.com/spine-outline
- https://esotericsoftware.com/spine-metrics
- https://esotericsoftware.com/spine-command-line-interface
- https://esotericsoftware.com/spine-timeline
- https://esotericsoftware.com/spine-audio-view
- https://esotericsoftware.com/spine-playback
- https://esotericsoftware.com/spine-keys
- https://esotericsoftware.com/spine-skins-view
- https://esotericsoftware.com/spine-bones
- https://esotericsoftware.com/spine-slots
- https://esotericsoftware.com/spine-attachments
- https://esotericsoftware.com/spine-regions
- https://esotericsoftware.com/spine-events
- https://esotericsoftware.com/spine-skeletons
- https://esotericsoftware.com/spine-import
- https://esotericsoftware.com/spine-export
- https://esotericsoftware.com/spine-texture-packer
- https://esotericsoftware.com/spine-key-names
- https://esotericsoftware.com/spine-welcome-screen
- https://esotericsoftware.com/spine-getting-started
- https://esotericsoftware.com/spine-animating
- https://esotericsoftware.com/spine-user-guide (index; no `spine-curves` page exists — 404)
- https://esotericsoftware.com/spine-changelog
- https://esotericsoftware.com/blog/Spine-4.3-released

Local plaintext evidence:

- `G:\spine\User\hotkeys.txt` — 202 lines, verbatim §7
- `G:\spine\User\settings\hotkeys-1.txt` — 398 lines, 4.2.43 superset, Appendix A
- `G:\spine\User\settings\editor-1.json` — 4.0.64 settings + state
- `G:\spine\User\settings\editor-2.json` — 4.2.43 settings + state
- `G:\spine\User\settings\views-1.json` — 4.0.64 pane tree
- `G:\spine\User\settings\views-2.json` — 4.2.43 pane tree (`version: 2`)
- `G:\spine\User\settings\start-1.json` — language, font, font size, UI scale, framerate
- `G:\spine\User\prefs.json` — launcher-era pane trees and recent-file structure
- `G:\spine\rig2d\docs\research-spine-features.md` — existing feature inventory, cross-checked; its
  “Editor UX” section is consistent with §1–§8 above, except that it calls `ctrl+shift+R` nothing and does not
  mention the Curves/Problems views.

## Appendix C — items the port must decide, not copied from Spine

1. **Percentage defaults** for the factory split trees (§1.5.1) are inferred; the docs fix only the topology.
2. **`percent` semantics for a node whose siblings sum below 1** — the editor tolerates it (see `panesSetup`);
   a port should normalise on load and always write sums of 1.
3. **Curves view internals** (§3.16) are inferred from persistence keys and changelog lines; no page documents
   the widget.
4. **`autoBackup: 15`** is read as a 15-minute interval (the page documents the feature as a checkbox only).
5. **`filter: LINEAR_EDGES`** is read as the “Keep edges” checkbox; the enum name suggests the implementation,
   the label comes from the page.
6. **Which menu rows exist in 4.2 vs 4.3** (`Import PSD`, `Repeat Last Export`, `Repeat Last Texture Packer`,
   `Package Project`) is inferred from the hotkey file ordering plus the 4.0 screenshot; the site never shows a
   full 4.2/4.3 menu capture.
