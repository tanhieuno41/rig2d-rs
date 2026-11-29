# Spine 4.2 feature inventory (public documentation)

Sources: only public Esoteric Software documentation, the public Spine JSON/binary/atlas format pages, the public Spine 4.2 release post and changelog, and the public spine-runtimes source that loads the documented format. No proprietary code, binary, `.spine` project file or asset was inspected.

## Version scope of this inventory

- Spine 4.2 stable `4.2.00` was released 16 Apr 2024; the 4.2 line ran to `4.2.43` (24 May 2025) — [changelog](https://esotericsoftware.com/spine-changelog).
- Headline 4.2 additions: physics constraints, PSD import, Pixels mode, constraint management, weights weld, looping curves, draw order/constraint folders, six new official runtimes — [Spine 4.2: The physics revolution](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- The live user guide documents the current release (4.3-era) and carries no per-feature "new in 4.2" markers, so version-specific claims below are attributed to the 4.2 release post or changelog only.
- Features that arrived only in 4.3 are marked **(4.3-only, out of scope)** so parity work does not target them — [Spine 4.3 released](https://esotericsoftware.com/blog/Spine-4.3-released).
- Spine Essential omits physics, meshes, deformation, weights, clipping, IK, transform, path, audio and events; the rest of this inventory assumes Professional/Enterprise — [purchase/feature comparison](https://esotericsoftware.com/spine-purchase).

## Project & skeleton model

- Project file — `.spine` project file opened by the launcher/CLI or the editor, own container format, save/export gated by license — [CLI](https://esotericsoftware.com/spine-command-line-interface), [purchase](https://esotericsoftware.com/spine-purchase).
- Multiple skeletons per project — one project holds any number of skeletons, each with its own bones, slots, attachments, skins and animations — [Skeletons](https://esotericsoftware.com/spine-skeletons).
- New Skeleton — `ctrl+N` (`cmd+N`) adds another skeleton to the current project — [Skeletons](https://esotericsoftware.com/spine-skeletons).
- Skeleton Export property — when unchecked the skeleton is omitted from JSON/binary export and from image/video export but stays in the project — [Skeletons](https://esotericsoftware.com/spine-skeletons).
- Reference scale — baseline scale factor for distance-based effects such as physics gravity, kept consistent when a whole skeleton is scaled — [Skeletons](https://esotericsoftware.com/spine-skeletons), [Physics](https://esotericsoftware.com/spine-physics-constraints).
- Skeleton draw order — skeletons are drawn in tree order and can be dragged; each skeleton is fully drawn before the next — [Skeletons](https://esotericsoftware.com/spine-skeletons).
- Hiding a skeleton — the visibility dot unloads its resources and removes it from viewport/graph/dopesheet, but it is still exported — [Skeletons](https://esotericsoftware.com/spine-skeletons).
- Setup pose vs animate mode — setup mode edits the bind pose, animate mode poses from timeline position plus keys — [User interface](https://esotericsoftware.com/spine-ui), [Keys](https://esotericsoftware.com/spine-keys).
- SkeletonData vs Skeleton — exported data is stateless and shared; a skeleton instance holds pose, bones, slots and draw order — [Runtime terminology](https://esotericsoftware.com/spine-runtime-terminology).
- Launcher and version selection — choose language and any released editor version (stable or beta) before starting — [Getting started](https://esotericsoftware.com/spine-getting-started), [Settings](https://esotericsoftware.com/spine-settings).
- Welcome screen — opens example projects and shows news, workflow tips and learning links — [Welcome screen](https://esotericsoftware.com/spine-welcome-screen).
- Versioning rules — editor major/minor must match runtimes major/minor; patch updates are safe; projects are backward but not forward compatible — [Versioning](https://esotericsoftware.com/spine-versioning).
- Import Scale — scales bone positions/lengths, attachment offsets, bounding boxes, meshes and animation positions when importing data — [Import](https://esotericsoftware.com/spine-import).
- Automatic project backups — copies before each save plus periodic auto-backup copies — [Settings](https://esotericsoftware.com/spine-settings).
- Metrics view — per-project sums of bones, constraints, slots, attachments, vertices, triangles, pixels and timelines to predict runtime cost — [Metrics](https://esotericsoftware.com/spine-metrics).

## Bones

- Bone — a node with a local SRTH transform (scale, rotation, translation, shear) whose children inherit it; also carries a world transform — [Bones](https://esotericsoftware.com/spine-bones), [Runtime terminology](https://esotericsoftware.com/spine-runtime-terminology).
- Transform inheritance — parents pass transforms hierarchically down the bone chain — [Bones](https://esotericsoftware.com/spine-bones).
- Inherit Rotation — unchecked, the bone does not rotate when its parents rotate — [Bones](https://esotericsoftware.com/spine-bones).
- Inherit Scale — unchecked, the bone does not scale when its parents scale — [Bones](https://esotericsoftware.com/spine-bones).
- Inherit Reflection — unchecked, a negative parent scale no longer flips the bone to point the opposite direction — [Bones](https://esotericsoftware.com/spine-bones).
- Inherit modes in exported data — `normal`, `onlyTranslation`, `noRotationOrReflection`, `noScale`, `noScaleOrReflection` — [JSON format](https://esotericsoftware.com/spine-json-format).
- Keyed transform inheritance — the inherit mode itself can be keyed, producing inherit timelines — [Bones](https://esotericsoftware.com/spine-bones), [4.2 changelog](https://esotericsoftware.com/spine-changelog).
- IK-constrained bones — cannot have transform inheritance disabled — [Bones](https://esotericsoftware.com/spine-bones).
- Bone length — cosmetic except for IK constraints, path constraints and auto weights; zero-length bones draw as a crosshair — [Bones](https://esotericsoftware.com/spine-bones).
- Bone icon and color — per-bone icon and color for tree/viewport differentiation; colors can be applied to multiple bones at once — [Bones](https://esotericsoftware.com/spine-bones).
- Bone name always rendered — checkbox renders the name in the viewport even when names are globally disabled — [Bones](https://esotericsoftware.com/spine-bones).
- Bone Select / hiding — a bone can be made unselectable in the viewport, and hidden bones leave data exports intact but are not keyable — [Bones](https://esotericsoftware.com/spine-bones).
- Set Parent — `P` or drag in the tree reparents a bone, even across skeletons — [Bones](https://esotericsoftware.com/spine-bones).
- Add to Skin — adds a bone to the active skin so it only exists while that skin is active; the root bone cannot be added — [Bones](https://esotericsoftware.com/spine-bones).
- Split — splits a bone into smaller bones with Nested and Fibonacci-length options — [Bones](https://esotericsoftware.com/spine-bones).
- Separate X and Y — per-bone checkbox that keys translation, scale or shear X and Y as independent timelines — [Bones](https://esotericsoftware.com/spine-bones).
- Bone draw order is fixed — determined by creation order and not changeable; slots govern attachment draw order instead — [Bones](https://esotericsoftware.com/spine-bones).
- New bone placement — creating a bone on a selected parent places it at the parent's tip — [Bones](https://esotericsoftware.com/spine-bones).

## Slots & attachments

- Slot — a bone-parented container holding at most one visible attachment; conceptual (not drawn) and the unit of draw order — [Slots](https://esotericsoftware.com/spine-slots).
- Draw order — ordered list of slots, back to front; higher index draws on top — [Slots](https://esotericsoftware.com/spine-slots), [JSON format](https://esotericsoftware.com/spine-json-format).
- Draw order keying — the draw order can be keyed per animation — [Slots](https://esotericsoftware.com/spine-slots).
- Draw order hotkeys — `+`/`-` move the selected slot in draw order, `shift` jumps by five — [Slots](https://esotericsoftware.com/spine-slots).
- Draw order folders — folders organize slots for large skeletons and can be dragged as a unit — [Slots](https://esotericsoftware.com/spine-slots), [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Slot folder name prefixes — folder names are prepended to slot names at runtime (`hair/long/hair-strand-1`) — [Slots](https://esotericsoftware.com/spine-slots).
- Decoupling from bones — slots let attachments on one bone draw both above and below attachments on another bone — [Slots](https://esotericsoftware.com/spine-slots).
- Tree filter for draw order — hides bones and attachments so only draggable slots remain — [Slots](https://esotericsoftware.com/spine-slots).
- Slot visibility — hiding a slot removes it from viewport and image/video exports but not from data exports, and cannot be keyed — [Slots](https://esotericsoftware.com/spine-slots).
- Attachment types — region, mesh, linked mesh, bounding box, clipping, path and point attachments — [Attachments](https://esotericsoftware.com/spine-attachments), [JSON format](https://esotericsoftware.com/spine-json-format).
- Attachment placement — attachments live under a slot; the slot decides which is visible and supplies the tint — [Attachments](https://esotericsoftware.com/spine-attachments).
- Attachment Select / Export — an attachment can be made unselectable, or excluded from data and image/video exports along with its keys — [Attachments](https://esotericsoftware.com/spine-attachments).
- Linked mesh export rule — if a mesh is not exported, none of its linked meshes are exported either — [Attachments](https://esotericsoftware.com/spine-attachments).
- Attachment Name rendering — checkbox that always draws the attachment name in the viewport; the name is clickable — [Attachments](https://esotericsoftware.com/spine-attachments).
- Attachment Set Parent — `P` or drag in the tree reparents an attachment, even across skeletons — [Attachments](https://esotericsoftware.com/spine-attachments).
- Region attachment — a textured rectangle with offset/rotation/scale and its own setup-mode color — [Regions](https://esotericsoftware.com/spine-regions), [JSON format](https://esotericsoftware.com/spine-json-format).
- Region transform not keyable — the region's own transform cannot be keyed; the bone transform is keyed instead — [Regions](https://esotericsoftware.com/spine-regions).
- Region Mesh checkbox — converts a region attachment into a 4-vertex mesh attachment — [Regions](https://esotericsoftware.com/spine-regions).
- Region Path override — a `Path` property lets the attachment look up a different image file than its own name — [Regions](https://esotericsoftware.com/spine-regions).
- Sequence — frame-by-frame animation from a numbered image sequence of equal size sharing one path, with keyable frame — [Regions](https://esotericsoftware.com/spine-regions), [Keys](https://esotericsoftware.com/spine-keys).
- Sequence modes — `Hold`, `Once`, `Loop`, `Pingpong` and their reverse variants, plus FPS and Frame options — [Keys](https://esotericsoftware.com/spine-keys).
- Bounding box attachment — arbitrary polygon used for hit detection, physics bodies and particle spawning; can be weighted and deformed — [Bounding boxes](https://esotericsoftware.com/spine-bounding-boxes).
- Bounding box editing — Create and Delete tools, a New vertices mode and Freeze (rotation 0, scale 1) — [Bounding boxes](https://esotericsoftware.com/spine-bounding-boxes).
- Clipping attachment — polygon that clips region and mesh drawing from its slot through an End slot inclusive — [Clipping](https://esotericsoftware.com/spine-clipping).
- Clipping default end slot — defaults to its own slot so it clips to the end of the draw order; affected slots highlight red in the editor — [Clipping](https://esotericsoftware.com/spine-clipping).
- Clipping caveats — self-intersecting polygon edges break clipping; multiple clipping attachments cannot clip overlapping slots; CPU cost, prefer 3 convex vertices — [Clipping](https://esotericsoftware.com/spine-clipping).
- Path attachment — composite Bézier spline of knots and handles used as the target of path constraints — [Paths](https://esotericsoftware.com/spine-paths).
- Path options — Closed, Constant speed, Reverse, and knots/handles that can be weighted and deformed — [Paths](https://esotericsoftware.com/spine-paths).
- Path direction indicator — open paths show dashed direction at both ends — [Paths](https://esotericsoftware.com/spine-paths).
- Point attachment — a single point plus rotation for spawning projectiles/particles; cheaper than a bone and not keyable — [Points](https://esotericsoftware.com/spine-points).
- Point attachments in skins — each skin can hold its own points, e.g. different muzzle positions — [Points](https://esotericsoftware.com/spine-points).
- Audio events — events can carry an audio path plus keyable volume and balance — [Events](https://esotericsoftware.com/spine-events).
- Event payload values — keyable Integer, Float and String values give runtime context to an event — [Events](https://esotericsoftware.com/spine-events).
- Event folders — folder names are prefixed to event names at runtime (`attacks/reload`) — [Events](https://esotericsoftware.com/spine-events).

## Meshes, weights & deform

- Mesh attachment — a polygon inside an image that bends and deforms; cuts fill rate by not drawing pixels outside the hull — [Meshes](https://esotericsoftware.com/spine-meshes).
- Mesh availability — meshes are not available in Spine Essential — [Meshes](https://esotericsoftware.com/spine-meshes).
- Mesh deform keys — mesh vertex positions can be keyed (free-form deformation) — [Meshes](https://esotericsoftware.com/spine-meshes).
- Wireframe — draws mesh vertices and edges even when unselected — [Meshes](https://esotericsoftware.com/spine-meshes).
- Freeze / Reset — Freeze sets rotation 0 and scale 1 for current vertex positions; Reset matches vertices to UVs, clears weights and deletes deform keys — [Meshes](https://esotericsoftware.com/spine-meshes).
- Mesh edit tools — Modify, Create and Delete tools switchable by right click — [Meshes](https://esotericsoftware.com/spine-meshes).
- New vertices mode — deletes all vertices and rebuilds the hull by clicking to close it — [Meshes](https://esotericsoftware.com/spine-meshes).
- Generate — adds vertices where deformation benefits most; repeatable to densify — [Meshes](https://esotericsoftware.com/spine-meshes).
- Trace — automatic hull generation with Detail, Concavity, Refinement, Alpha threshold and Padding settings — [Meshes](https://esotericsoftware.com/spine-meshes).
- Triangulation display — dashed lines show the triangulation that determines how the mesh deforms — [Meshes](https://esotericsoftware.com/spine-meshes).
- Dim / Isolate — dims the image or hides other attachments while editing a mesh — [Meshes](https://esotericsoftware.com/spine-meshes).
- Deformed toggle — switches between showing deformation and editing texture coordinates — [Meshes](https://esotericsoftware.com/spine-meshes).
- Edges and edge loops — manual edges constrain automatic edge connection; `shift`-selecting an edge selects the neighboring loop — [Meshes](https://esotericsoftware.com/spine-meshes).
- Hull trade-offs — pixels outside the hull are neither drawn nor charged to fill rate; MSAA smooths hull edges — [Meshes](https://esotericsoftware.com/spine-meshes).
- No holes — meshes may be concave but cannot contain holes; use transparent pixels or two meshes — [Meshes](https://esotericsoftware.com/spine-meshes).
- Linked meshes — share vertices, edges, UVs and weights with a source mesh while using a different image, with an Inherit timelines option — [Meshes](https://esotericsoftware.com/spine-meshes).
- Mesh Tools soft selection — transforming selected vertices also transforms nearby vertices, with Size and Feather sliders and a hull-vertices option — [Mesh Tools](https://esotericsoftware.com/spine-mesh-tools).
- Weights — bind attachment vertices to bones (linear blend skinning) so bone transforms deform the attachment automatically — [Weights](https://esotericsoftware.com/spine-weights).
- Weights on any vertex attachment — weights work on mesh, path, bounding box and clipping attachments, not only meshes — [Weights](https://esotericsoftware.com/spine-weights).
- Bind — bind bones to a mesh by selecting the mesh then bones, or bones then the mesh; the first bind computes auto weights — [Weights](https://esotericsoftware.com/spine-weights).
- Bones list — shows bound bones with colors and each selected vertex's weight; removing a bone unbinds it — [Weights](https://esotericsoftware.com/spine-weights).
- Triangle order from bone order — bone list order decides which mesh triangles draw on top when a mesh overlaps itself — [Weights](https://esotericsoftware.com/spine-weights).
- Weight visualization — per-vertex pie charts and a bone-color overlay, restricted to selection with the Selected option — [Weights](https://esotericsoftware.com/spine-weights).
- Weights tool Direct mode — drag or type exact weight values — [Weights](https://esotericsoftware.com/spine-weights).
- Weights brushes — Add, Remove and Replace modes with Strength, Size and Feather — [Weights](https://esotericsoftware.com/spine-weights).
- Weight normalization — changing one bone's weight redistributes the others so they sum to 100% — [Weights](https://esotericsoftware.com/spine-weights).
- Copy/paste weights — copy and paste weights between matching numbers of selected vertices, even across meshes — [Weights](https://esotericsoftware.com/spine-weights), [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Auto weights — topography-aware automatic weight computation limited to selected vertices or bones — [Weights](https://esotericsoftware.com/spine-weights).
- Smooth weights — averages selected vertices' weights with edge-connected neighbors — [Weights](https://esotericsoftware.com/spine-weights).
- Prune weights — removes weights below a threshold or beyond a bone-count limit to reduce vertex transforms — [Weights](https://esotericsoftware.com/spine-weights).
- Weld — matches weights across meshes so they deform identically, with All and Overlapping options (new in 4.2) — [Weights](https://esotericsoftware.com/spine-weights), [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Swap weights — exchanges the weights of two bones selected in the weights list — [Weights](https://esotericsoftware.com/spine-weights).
- Lock weights — locks one bone's weights so they are unchanged while editing others — [Weights](https://esotericsoftware.com/spine-weights).
- Update bindings — rebinds vertices to current bone positions, discarding old binding positions — [Weights](https://esotericsoftware.com/spine-weights).
- Weights on duplicated bones — duplicating a bone remaps duplicated attachments' weights to the duplicated bone — [Weights](https://esotericsoftware.com/spine-weights).
- Deform keying — keying deformation keys all vertices of the attachment together and stores offsets from setup positions — [Keys](https://esotericsoftware.com/spine-keys), [JSON format](https://esotericsoftware.com/spine-json-format).
- Deform highlight — translated vertices show pink in animate mode; `ctrl+double-click` selects all deformed/undeformed vertices — [Keys](https://esotericsoftware.com/spine-keys).
- Vertex transform cost — each bone influencing a vertex adds a vertex transform; prune to limit — [Metrics](https://esotericsoftware.com/spine-metrics).
- Image resize handling — Spine offers to scale a mesh's texture coordinates when its image grows — [Meshes](https://esotericsoftware.com/spine-meshes).

## Skins

- Skins — switchable sets of attachments letting one skeleton and its animations serve visually different characters — [Skins](https://esotericsoftware.com/spine-skins).
- Skin contents — a skin can define attachments, bones and constraints that are active only while it is active — [Skins](https://esotericsoftware.com/spine-skins), [JSON format](https://esotericsoftware.com/spine-json-format).
- Skin placeholder — a stand-in attachment under a slot whose real attachment comes from the active skin — [Skins](https://esotericsoftware.com/spine-skins).
- Placeholder keying — animations key slot attachments to show/hide placeholders, so they work with any skin — [Skins](https://esotericsoftware.com/spine-skins).
- Default skin — attachments not placed in a skin live in the always-present `default` skin — [JSON format](https://esotericsoftware.com/spine-json-format).
- New Skin / New Skin Placeholder — created from the Skins node or from a selected bone, slot or attachment — [Skins](https://esotericsoftware.com/spine-skins).
- Duplicate attachments for each skin — duplicates an attachment across every skin and can rename with the skin prefix (`red/head`) and duplicate keys — [Skins](https://esotericsoftware.com/spine-skins).
- Skin Export property — unchecked, the skin and its attachments are excluded from data and image/video exports — [Skins](https://esotericsoftware.com/spine-skins).
- Skin color — editor-only visualization for identifying skins, no runtime effect — [Skins](https://esotericsoftware.com/spine-skins).
- Skin folders — folder names are prefixed to skin names at runtime (`hair/long/brown`) — [Skins](https://esotericsoftware.com/spine-skins).
- Active skin — exactly one skin is active at a time and always visible; the tree dot controls it — [Skins](https://esotericsoftware.com/spine-skins).
- Skin bones — bones that exist only while a containing skin is active; not available in Spine Essential — [Skins](https://esotericsoftware.com/spine-skins).
- Automatic skin bone addition — a bone required by weights or constraints is added to the other skins automatically — [Skins](https://esotericsoftware.com/spine-skins).
- Skin constraints — constraints active only while a skin containing them is active; a constraint skips inactive constrained bones — [Skins](https://esotericsoftware.com/spine-skins).
- Skin warnings — bone, attachment and constraint warnings flag misconfigured skins before export — [Skins](https://esotericsoftware.com/spine-skins).
- Invalid weighted vertices — vertices weighted to an inactive bone are invalid and set to world 0,0 — [Skins](https://esotericsoftware.com/spine-skins).
- Duplicate skin — duplicates a skin and its attachments with Linked meshes, Duplicate keys and Rename attachments options — [Skins](https://esotericsoftware.com/spine-skins).
- Remove skin placeholders — the delete dialog's `Keep current attachment` moves active-skin attachments to the slot first — [Skins](https://esotericsoftware.com/spine-skins).
- Mix and match skins — many small skins made visible at once to outfit a skeleton, combined by the runtime — [Skins](https://esotericsoftware.com/spine-skins).
- Skins view — lists all skins, sets the active skin, and pins extra skins so several are visible at once — [Skins view](https://esotericsoftware.com/spine-skins-view).
- Pinned skin order — pinned skins apply bottom-up with the active skin last, so a higher pinned skin overrides a lower one — [Skins view](https://esotericsoftware.com/spine-skins-view).

## Constraints (IK, transform, path, physics)

- Constraints — adjust bones outside the bone hierarchy, for example following a path or pointing at another bone — [Constraints](https://esotericsoftware.com/spine-constraints).
- Constraint order — tree order is application order (top first) and is draggable in setup mode, with a Reset order button — [Constraints](https://esotericsoftware.com/spine-constraints).
- Constraint mix — 0 leaves the pose unconstrained, 100 applies it fully, and between blends the two poses; some constraints accept negative or over-100 mix — [Constraints](https://esotericsoftware.com/spine-constraints).
- Constraint recompute — after a constraint applies, world transforms are recomputed for constrained bones and descendants — [Constraints](https://esotericsoftware.com/spine-constraints).
- Skin-scoped constraints — constraints can be added to skins so they are active only with that skin — [Constraints](https://esotericsoftware.com/spine-constraints).
- Constraint folders — organize constraints in the tree; folder names prefix constraint names at runtime — [Constraints](https://esotericsoftware.com/spine-constraints), [4.2 changelog](https://esotericsoftware.com/spine-changelog).
- Constraint management (4.2) — duplicate a constraint with or without its bones, edit multiple selected constraints at once, copy/paste settings across skeletons, add or remove individual bones, disable via the tree visibility dot without changing mixes — [4.2 changelog](https://esotericsoftware.com/spine-changelog), [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Constrained bone display — affected bones render hollow and transform tools have reduced effect proportional to mix; tree annotations mark them — [Constraints](https://esotericsoftware.com/spine-constraints).
- IK constraint — sets bone rotations so a bone tip touches or points at a target bone — [IK constraints](https://esotericsoftware.com/spine-ik-constraints).
- One-bone vs two-bone IK — one bone points at the target; two bones rotate so the child tip reaches the target — [IK constraints](https://esotericsoftware.com/spine-ik-constraints).
- IK target rules — the target cannot be a descendant of the constrained bones; two-bone IK needs an immediate child — [IK constraints](https://esotericsoftware.com/spine-ik-constraints).
- IK Positive (bend direction) — two-bone only; keyable bend direction — [IK constraints](https://esotericsoftware.com/spine-ik-constraints).
- IK Compress — one-bone only; scales the bone shorter when the target is closer than the bone length; keyable — [IK constraints](https://esotericsoftware.com/spine-ik-constraints).
- IK Stretch — scales constrained bones longer when the target is out of reach; keyable; disabled with softness > 0 or nonuniform parent scale — [IK constraints](https://esotericsoftware.com/spine-ik-constraints).
- IK Uniform — with compress/stretch, scales on both axes equally — [IK constraints](https://esotericsoftware.com/spine-ik-constraints).
- IK Softness — two-bone only; distance past maximum reach where rotation slows; keyable — [IK constraints](https://esotericsoftware.com/spine-ik-constraints).
- IK Mix — partial application; keyable; between 0 and 100 mix can flip rotation direction via shortest-rotation interpolation — [IK constraints](https://esotericsoftware.com/spine-ik-constraints).
- IK limitations — constrained bones cannot disable inherit rotation/scale/shear, parent local shear is forced to 0, and three-or-more-bone IK is unsupported as nondeterministic — [IK constraints](https://esotericsoftware.com/spine-ik-constraints).
- Transform constraint — copies a bone's world rotation, translation, scale and/or shear onto other bones — [Transform constraints](https://esotericsoftware.com/spine-transform-constraints).
- Transform constraint uses — simulated parent for hats/weapons, subset constraining (e.g. scale only) and percentage positioning between two bones — [Transform constraints](https://esotericsoftware.com/spine-transform-constraints).
- Transform Local — checked modifies constrained bones' local transform, unchecked the world transform — [Transform constraints](https://esotericsoftware.com/spine-transform-constraints).
- Transform Relative — checked adds the target transform to the bone's, unchecked matches it outright — [Transform constraints](https://esotericsoftware.com/spine-transform-constraints).
- Transform offsets — added to the target's values; a Match button sets them from the first constrained bone — [Transform constraints](https://esotericsoftware.com/spine-transform-constraints).
- Transform mixes — rotate, X, Y, scale X, scale Y and shear Y mixes, keyed together, with link sliders — [Transform constraints](https://esotericsoftware.com/spine-transform-constraints).
- Path constraint — moves and rotates bones along a path, replacing per-bone translation keys — [Path constraints](https://esotericsoftware.com/spine-path-constraints).
- Path constraint target — targets a slot, so one constraint works with whatever path that slot currently shows — [Path constraints](https://esotericsoftware.com/spine-path-constraints).
- Path constraint bone order — multiple constrained bones can be reordered by dragging in the select box — [Path constraints](https://esotericsoftware.com/spine-path-constraints).
- Path spacing modes — `Length`, `Fixed`, `Percent` and `Proportional`; the spacing value is keyable — [Path constraints](https://esotericsoftware.com/spine-path-constraints).
- Path position modes — `Fixed` distance or `Percent` of path length; the position value is keyable and has a viewport handle — [Path constraints](https://esotericsoftware.com/spine-path-constraints).
- Path rotate modes — `Tangent` (point along the path), `Chain` (rigid, e.g. tank treads) and `Chain Scale` (flexible, e.g. ropes) — [Path constraints](https://esotericsoftware.com/spine-path-constraints).
- Path rotate offset — offsets computed rotation so bones point another direction without an extra bone — [Path constraints](https://esotericsoftware.com/spine-path-constraints).
- Path translate mix — keyable influence on bone translation, with a link button to the rotate mix — [Path constraints](https://esotericsoftware.com/spine-path-constraints).
- Open-path extrapolation — beyond an unclosed path's ends, position follows a straight dashed line in the end direction — [Path constraints](https://esotericsoftware.com/spine-path-constraints).
- Physics constraint — simulates physics and secondary motion on one bone (hair, cloth, tails); not available in Spine Essential and new in 4.2 — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints), [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Physics property sliders — independent influences for translate X, translate Y, rotation, shear X and scale X; 0 = ignores physics, 100 = maximum offset — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints).
- Physics FPS and Limit — FPS is the fixed rate forces are applied and Limit caps translation speed — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints).
- Physics Inertia — how much bone movement is transferred to the physics offset (maximal lag at 100%) — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints).
- Physics Strength, Damping, Mass — return force toward the unconstrained pose, velocity reduction, and resistance to acceleration — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints).
- Physics Wind and Gravity — constant world X and world Y forces, scaled by the skeleton's reference scale — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints).
- Physics Mix — overall blend between the physics pose and the animated pose; keyable — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints).
- Physics Global flags — per-property `Global` checkboxes let one timeline row drive several constraints — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints).
- Physics Simulate / Deterministic — Simulate applies all simulations; with it off the timeline fast-forwards from frame 0, and Deterministic recomputes from frame 0 each editor frame (editor only) — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints).
- Physics Reset / Reset All — reset one or all physics constraints, and the reset can be keyed — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints).
- Physics warnings — flags zero-length bones for rotate/scale/shear physics, all-zero property sets, and skin-constrained bones with the constraint outside the skin — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints).
- Physics warm up — the export Warm up slider runs an animation before image/video export so physics is already in motion — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints), [Export](https://esotericsoftware.com/spine-export).
- Sliders constraint — drives a skeleton's frame from a slider or a source bone, applying a whole animation — **(4.3-only, out of scope)** — [Sliders](https://esotericsoftware.com/spine-sliders).

## Animation timelines & keying

- Animation — a named list of timelines; every timeline holds keys with a time and one or more values, and applies to a skeleton without storing state — [Runtime terminology](https://esotericsoftware.com/spine-runtime-terminology).
- Animations node and folders — create animations and animation folders; folder names prefix runtime animation names (`emotes/wave`) — [Keys](https://esotericsoftware.com/spine-keys).
- Timeline — animate-mode pose comes from timeline position plus keys, shown in the graph, dopesheet, timeline and audio views — [Keys](https://esotericsoftware.com/spine-keys), [Timeline](https://esotericsoftware.com/spine-timeline).
- Frames and timeline FPS — discrete time units, project-wide default 30 fps, changeable in the playback view — [Keys](https://esotericsoftware.com/spine-keys), [Playback](https://esotericsoftware.com/spine-playback).
- Frame snapping — snapping to whole frames by default; `shift` disables it, and fractional frames are allowed — [Keys](https://esotericsoftware.com/spine-keys).
- Key markers — orange diamonds mark keyed frames; an orange vertical line marks the highest keyed frame (animation duration) — [Keys](https://esotericsoftware.com/spine-keys).
- Timeline navigation — right-drag pans, wheel zooms, plus zoom slider and a `Zoom Keys` fit button — [Keys](https://esotericsoftware.com/spine-keys).
- Key button colors — green = no key, orange = changed but unkeyed, red = keyed at the current frame — [Keys](https://esotericsoftware.com/spine-keys).
- Auto Key — toolbar toggle that keys a property automatically whenever it changes — [Keys](https://esotericsoftware.com/spine-keys).
- Key Edited (`K`) — hotkey that keys all changed properties at once — [Keys](https://esotericsoftware.com/spine-keys).
- Key Shown — `ctrl+shift+L` keys every curve/row currently shown in the graph or dopesheet — [Keys](https://esotericsoftware.com/spine-keys).
- Keyable bone transforms — rotation, translation, scale and shear via toolbar key buttons or the per-bone tree key button — [Keys](https://esotericsoftware.com/spine-keys).
- Setup-pose relative keys — bone transform key values are stored relative to the setup pose, so editing setup changes animation poses — [Keys](https://esotericsoftware.com/spine-keys).
- Separate X and Y timelines — per-property checkbox that adds independent translate/scale/shear X and Y timelines — [Keys](https://esotericsoftware.com/spine-keys).
- Keyable slot attachment — keying which attachment a slot shows, including frame-by-frame switching — [Keys](https://esotericsoftware.com/spine-keys).
- Keyable slot color — keying slot color, with a Separate option that keys RGB and alpha independently — [Keys](https://esotericsoftware.com/spine-keys).
- Keyable draw order — keying the draw order of slots on the `Draw Order` node — [Keys](https://esotericsoftware.com/spine-keys).
- Keyable events — event keys; integer, float, string, volume and balance are keyed together — [Keys](https://esotericsoftware.com/spine-keys).
- Keyable deform — keying mesh, path, bounding box or clipping vertex positions — [Keys](https://esotericsoftware.com/spine-keys).
- Keyable constraints — IK (mix, softness, bend direction, compress, stretch), transform (rotate/X/Y/scale/shear mixes) and path (position, spacing, mixes) can be keyed — [Keys](https://esotericsoftware.com/spine-keys).
- Keyable physics — physics mix, inertia, strength, damping, mass, wind, gravity and reset can be keyed as timelines — [Physics constraints](https://esotericsoftware.com/spine-physics-constraints), [JSON format](https://esotericsoftware.com/spine-json-format).
- Timeline types — rotate, translate, scale, shear, inherit (bones); attachment, color/rgba, rgb, alpha, twoColor/rgba2/rgb2 (slots); drawOrder; deform; events; ik; transform; path; physics — [JSON format](https://esotericsoftware.com/spine-json-format).
- Key clipboard — copy, cut, delete and paste keys from the dopesheet/graph toolbars; transform, color, attachment and deform keys can be pasted onto other bones, slots or attachments — [Keys](https://esotericsoftware.com/spine-keys).
- Shift keys — moving a key also moves all later keys (alt-drag equivalent) — [Keys](https://esotericsoftware.com/spine-keys).
- Offset keys — wraps keys past the animation ends for looping (`ctrl+alt-drag`), adding keys at loop start/end and requiring matching first/last keys — [Keys](https://esotericsoftware.com/spine-keys).
- Clean Up — deletes unnecessary keys (repeated or setup-pose values) across selected animations, skipping keys needed by higher AnimationState tracks when `Layered` is checked — [Keys](https://esotericsoftware.com/spine-keys).
- Repeat flag — loops playback at the highest keyed frame; stored per animation and not exported in JSON/binary — [Keys](https://esotericsoftware.com/spine-keys).
- Loop start/end — dopesheet buttons/fields that limit where playback repeats; playback-only, not stored per animation — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Unkeyed change recovery — undo restores unkeyed changes lost when the timeline position changed — [Keys](https://esotericsoftware.com/spine-keys).
- Animation workflow styles — straight ahead, pose to pose (blocking), stepped and layered animation — [Animating](https://esotericsoftware.com/spine-animating).
- Curves concept — curves adjust the speed of a transition between keys; constant speed looks robotic — [Animating](https://esotericsoftware.com/spine-animating).
- Interpolation types — stepped, linear and Bézier, chosen per key — [Graph](https://esotericsoftware.com/spine-graph), [JSON format](https://esotericsoftware.com/spine-json-format).

## Dopesheet & graph editor

- Dopesheet view — shows and edits key timing (not values) for many properties at once — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Dopesheet rows — one row per keyed property grouped by bone; colored rectangles per key, white when several types share a frame — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Overview row — animation name plus the keys of all rows below it, with one overview row per skeleton — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Bone rows — collapse/expand, reorderable by dragging, and clickable to select bones in the viewport — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Property rows — all keys of a property with interpolation lines (straight = linear, curved = Bézier, dotted = stepped) — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Draw order and event rows — shown at the bottom because they are not attached to a bone — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Unlocked / locked contents — rows follow the selection unless the dopesheet is locked, with refresh and select buttons — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Filters — restrict rows to chosen property types, including a `Current tool` option — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Timeline position field — type a frame or fractional frame; `Current` auto-scrolls during playback — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Key selection — clicking a key sets the timeline position; `ctrl+A` widens from the row to the whole sheet — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Box selection — drag in empty space; pausing before release keeps the box, and dragging its edges scales key timing — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Key manipulation — drag to retime, `ctrl+shift` duplicates, `shift` disables snapping, double click deletes — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Adjust — adjusts all selected keys relatively while a transform tool manipulates the viewport — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Dopesheet sync — mirrors the graph's visible curves and synchronizes timeline zoom for aligned keys — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Dopesheet view settings — hide toolbar and hide rows to save space — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Graph view — plots key values on Y over time on X so a curve shows how a value changes — [Graph](https://esotericsoftware.com/spine-graph).
- Graph rows and visibility dots — per-row dots choose which curves are drawn; dots can be set in groups — [Graph](https://esotericsoftware.com/spine-graph).
- Graph locked/unlocked — rows follow the selection unless locked, with refresh and select buttons — [Graph](https://esotericsoftware.com/spine-graph).
- Graph filters — restrict curves to chosen property types, including `Current tool` — [Graph](https://esotericsoftware.com/spine-graph).
- Curve types — stepped, linear and Bézier, with Bézier handles draggable per key — [Graph](https://esotericsoftware.com/spine-graph).
- Bézier presets — Automatic, Separate, Flat, Bounce, Ease out and Ease in — [Graph](https://esotericsoftware.com/spine-graph).
- Separate properties — one property can hold several curves (e.g. RGBA); bone X/Y and slot color/alpha can be separated — [Graph](https://esotericsoftware.com/spine-graph).
- Repeat display — curves are dimmed outside the animation and looping animations sync first/last handle — [Graph](https://esotericsoftware.com/spine-graph), [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Graph navigation — pan/zoom like the viewport, `alt`+right-drag zooms each axis separately — [Graph](https://esotericsoftware.com/spine-graph).
- Frame and Auto zoom — Frame fits all curves (or the selection); Auto keeps curves visible automatically — [Graph](https://esotericsoftware.com/spine-graph).
- Graph selection — select keys/handles, `ctrl+A` widens, right click focuses that bone's curves — [Graph](https://esotericsoftware.com/spine-graph).
- Graph box selection and scaling — box-select keys and drag box edges to scale or reverse their timing — [Graph](https://esotericsoftware.com/spine-graph).
- New key curve inheritance — a key inserted between Bézier or stepped keys adopts that type while preserving the curve shape — [Graph](https://esotericsoftware.com/spine-graph).
- Axis constraint buttons — restrict key movement to vertical or horizontal only — [Graph](https://esotericsoftware.com/spine-graph).
- Graph snapping — keys snap back to their original frame/value, and key-to-key value snapping with a white guide line — [Graph](https://esotericsoftware.com/spine-graph).
- Handle modes — `Value` and `Shape` automatically adjust neighboring handles after retiming — [Graph](https://esotericsoftware.com/spine-graph).
- Favor slider — helps build breakdown poses with modes Favor, Blend, Shift, Linear, three Average modes, Default, Setup and Store — [Graph](https://esotericsoftware.com/spine-graph).
- Store / Swap — stores all keys and handles as a background reference and swaps them back — [Graph](https://esotericsoftware.com/spine-graph).
- Graph view settings — hide toolbar and hide rows — [Graph](https://esotericsoftware.com/spine-graph).

## Ghosting

- Ghosting view — onion-skin settings that draw skeleton poses from other timeline positions — [Ghosting](https://esotericsoftware.com/spine-ghosting).
- Frames ghosting — `Before`/`After frames` sliders plus a `Frame step` and an optional ghost for the current frame — [Ghosting](https://esotericsoftware.com/spine-ghosting).
- Key Frames ghosting — identical to Frames but draws ghosts only on frames that have a key — [Ghosting](https://esotericsoftware.com/spine-ghosting).
- Motion Vectors — motion lines for mesh and region vertices showing speed and direction, with a Threshold — [Ghosting](https://esotericsoftware.com/spine-ghosting).
- Ghost display modes — attachments as `None`/`Images`/`Solid` and outlines as `None`/`Silhouette`/`Xray`, with separate before/after colors — [Ghosting](https://esotericsoftware.com/spine-ghosting).
- Ghost Anchor — fixes `Frames` ghosts at intervals relative to frame 0 so poses stop changing while scrubbing — [Ghosting](https://esotericsoftware.com/spine-ghosting).
- Ghost On top / Loop — draws ghosts above the skeleton and past the animation ends when repeat is enabled — [Ghosting](https://esotericsoftware.com/spine-ghosting).
- Ghost X/Y offset — shifts ghosts (pixels per frame) to simulate runtime speed and reveal foot sliding — [Ghosting](https://esotericsoftware.com/spine-ghosting).
- Ghost selection — ghosts only for slots of selected bones, with lock and refresh buttons — [Ghosting](https://esotericsoftware.com/spine-ghosting).

## Preview

- Preview view — plays animations with runtime-like controls, including crossfading and multiple concurrent animations — [Preview](https://esotericsoftware.com/spine-preview).
- Preview animation list — click sets the active track's animation (runtime `setAnimation`), clicking again clears it (`setEmptyAnimation`) — [Preview](https://esotericsoftware.com/spine-preview).
- Preview tracks — up to 15 tracks, each with its own animation and settings; right click toggles a track's animation — [Preview](https://esotericsoftware.com/spine-preview).
- Preview Speed — per-track speed equivalent to runtime `TrackEntry.timeScale`, with a reset to 100% — [Preview](https://esotericsoftware.com/spine-preview).
- Preview Mix — per-track crossfade duration equivalent to `TrackEntry.mixDuration` (0 = instant) — [Preview](https://esotericsoftware.com/spine-preview).
- Preview Repeat — loop setting for the next animation played, equivalent to `TrackEntry.loop` — [Preview](https://esotericsoftware.com/spine-preview).
- Preview Alpha — blends the track's pose with lower tracks, equivalent to `TrackEntry.alpha` — [Preview](https://esotericsoftware.com/spine-preview).
- Preview Hold previous — applies the previous animation fully while the next mixes in, preventing dipping — [Preview](https://esotericsoftware.com/spine-preview).
- Preview Additive — adds the animation's pose to lower tracks instead of the setup pose (MixBlend add) — [Preview](https://esotericsoftware.com/spine-preview).
- Preview view settings — hide controls, play the current animation automatically, and show bones — [Preview](https://esotericsoftware.com/spine-preview).
- Outline view — secondary bone-free display of the current pose, clicking centers the viewport, with its own ghosting toggle — [Outline](https://esotericsoftware.com/spine-outline).

## Playback & loop

- Playback view — central place for animation playback settings — [Playback](https://esotericsoftware.com/spine-playback).
- Timeline FPS — project-wide frames per second used by the timeline; changing it changes animation speed unless keys are re-imported — [Playback](https://esotericsoftware.com/spine-playback).
- FPS migration procedure — export JSON, create a project with the new FPS, import the data with `New project` unchecked — [Playback](https://esotericsoftware.com/spine-playback).
- Playback Speed — editor playback speed slider with percentage shortcuts; editor-only, not stored, exported or available at runtime — [Playback](https://esotericsoftware.com/spine-playback).
- Stepped playback — forces a stepped transition between all keys so only keyed poses are shown — [Playback](https://esotericsoftware.com/spine-playback).
- Interpolated playback — when off, playback rounds to the nearest frame for a frame-by-frame look — [Playback](https://esotericsoftware.com/spine-playback).
- Per-animation repeat — stored per animation in the project but intentionally not exported to JSON/binary — [Keys](https://esotericsoftware.com/spine-keys).
- Loop range — loop start/end frames control only how playback repeats — [Dopesheet](https://esotericsoftware.com/spine-dopesheet).
- Export repeat and pause — animation repeat count and pause-after length are export-time settings — [Export](https://esotericsoftware.com/spine-export).
- Warm up — runs an animation before export so physics is already in motion (4.2 export option) — [Export](https://esotericsoftware.com/spine-export), [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Empty animations — clearing a track's animation is equivalent to `setEmptyAnimation`, which can mix back to the setup pose — [Preview](https://esotericsoftware.com/spine-preview).

## Drawing/coloring & blending

- Slot color — tints the slot's attachment and controls alpha; keyable per animation — [Slots](https://esotericsoftware.com/spine-slots).
- Attachment color — a separate setup-mode color for mesh/region attachments that cannot be keyed — [Slots](https://esotericsoftware.com/spine-slots), [Attachments](https://esotericsoftware.com/spine-attachments).
- Tint black (two-color tinting) — tints an image's dark colors separately from its light colors using light/dark color buttons — [Slots](https://esotericsoftware.com/spine-slots).
- Tint black effects — colorize grayscale art, solid silhouettes, inverted colors and invincibility-star flashing — [Slots](https://esotericsoftware.com/spine-slots).
- Two-color keying — `dark` and `light` colors are exported and keyed together via `rgba2`/`rgb2` timelines — [JSON format](https://esotericsoftware.com/spine-json-format).
- Separate color and alpha — an Alpha checkbox lets RGB and A be keyed as independent timelines — [Slots](https://esotericsoftware.com/spine-slots).
- Slot blending modes — Normal (default), Additive, Multiply and Screen — [Slots](https://esotericsoftware.com/spine-slots), [JSON format](https://esotericsoftware.com/spine-json-format).
- Blending cost — non-Normal modes may raise draw calls; additive with premultiplied alpha can avoid that, and batching flushes on texture switches and blend changes — [Slots](https://esotericsoftware.com/spine-slots), [Metrics](https://esotericsoftware.com/spine-metrics).
- Premultiplied alpha — atlas `pma` flag and an export setting that must match the runtime's blend setup — [Atlas format](https://esotericsoftware.com/spine-atlas-format), [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Additive export caveat — additive blending only composites correctly over a background color, not over a transparent background — [Export](https://esotericsoftware.com/spine-export).
- Slot Color view — persistent color chooser for selected slots with hue/saturation/brightness, RGB and alpha controls — [Slot Color](https://esotericsoftware.com/spine-slot-color).
- Color bleed — viewport setting that bleeds color into transparent atlas pixels to prevent filtering artifacts — [Settings](https://esotericsoftware.com/spine-settings).
- Color management — monitor profile plus gamma or linear blending (not available on Linux) — [Settings](https://esotericsoftware.com/spine-settings).

## Texture atlas pack/unpack

- Texture packer — packs images into a texture atlas or a grid spritesheet; runs standalone or during data export — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Atlas file layout — a `.atlas` text file plus page images; regions are referenced by name — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Atlas format specification — line-based libgdx-derived format with documented page and region sections — [Atlas format](https://esotericsoftware.com/spine-atlas-format).
- Atlas page properties — `size`, `format`, `filter`, `repeat` and `pma` — [Atlas format](https://esotericsoftware.com/spine-atlas-format).
- Atlas region properties — `bounds`, `offsets`, `rotate`, `index`, `split` and `pad` (ninepatch), plus arbitrary name/value pairs — [Atlas format](https://esotericsoftware.com/spine-atlas-format).
- Whitespace stripping maths — offsetRight/offsetTop must be recomputed from offsets and original size when drawing — [Atlas format](https://esotericsoftware.com/spine-atlas-format).
- Packing algorithms — many heuristics at several sizes with the most efficient result chosen — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Multi-page and multi-atlas output — page images overflow into more pages; multiple atlases only when images are never loaded together — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Atlas per skeleton vs single atlas — either one atlas per skeleton or a single atlas named after the project file — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Pack during data export — the `Pack` option on JSON/binary export, taking images from attachments or image folders — [Export](https://esotericsoftware.com/spine-export).
- Strip whitespace X/Y and Alpha threshold — removes surrounding transparency, treating alpha below the threshold as zero — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Rotation packing — rotates some images 90° for tighter packing; runtimes must compensate — [Texture packer](https://esotericsoftware.com/spine-texture-packer), [Atlas format](https://esotericsoftware.com/spine-atlas-format).
- Alias and ignore blank images — pixel-identical images packed once, fully transparent images skipped — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Padding and edge/duplicate padding — X/Y padding (2 recommended), edge padding, and duplicate padding to hide seams — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Page size constraints — min/max width and height, power of two, divisible by 4, and square options — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Runtime hints in the atlas — filter min/mag, wrap X/Y and in-memory format — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Output format — PNG or JPG pages with JPG quality — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Packing methods — Grid (spritesheet), Rectangles, and Polygons (tightest, using project mesh hulls) — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Premultiply alpha and Bleed — multiply RGB by alpha at pack time, and set transparent pixel RGB from the nearest opaque pixel — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Scale variants — scale/suffix/resample options produce one atlas per scale — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Path handling — atlas extension, combine subdirectories, flatten paths and indexes — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Legacy atlas output — atlas readable by Spine Runtimes older than 4.0 — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Packer extras — debug bounds drawing, Auto scale, Fast mode, memory limit and pretty print — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- pack.json settings — per-folder settings inherited by subfolders, including `ignore`, `bleedIterations` and `separator` — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Folder structure effects — images in the same folder share pages; subfolders minimize texture binds — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Ninepatches — `.9` suffix images get a 1px border removed and splits/padding stored in the atlas — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Image indexes — a trailing `_number` becomes the region index for ordered frame sequences — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Current-project packing — uses the project's mesh UVs to strip whitespace — [Texture packer](https://esotericsoftware.com/spine-texture-packer).
- Texture Unpacker — writes individual images back out of an atlas, undoing rotation and restoring stripped whitespace, with Unpremultiply alpha — [Texture packer](https://esotericsoftware.com/spine-texture-packer).

## Import formats

- Import Project — imports a skeleton or a single animation from another Spine project — [Import](https://esotericsoftware.com/spine-import).
- Import skeleton — chooses the source skeleton and a new name; items can be dragged between skeletons afterwards — [Import](https://esotericsoftware.com/spine-import).
- Import animation — imports an animation into a skeleton that shares the keyed names; deform keys require identical mesh vertex counts and missing items are skipped with warnings — [Import](https://esotericsoftware.com/spine-import).
- Import Data — imports exactly the Spine JSON or binary format Spine exports, which is the integration path for other tools — [Import](https://esotericsoftware.com/spine-import), [JSON format](https://esotericsoftware.com/spine-json-format).
- Import Data options — file or folder plus a name, an Import Scale, a `New project` flag, and `Ignore`/`Replace` for existing attachments — [Import](https://esotericsoftware.com/spine-import).
- Nonessential data on import — restores editor-only information such as bounding box colors and manual mesh edges — [Import](https://esotericsoftware.com/spine-import).
- Supported image files — PNG and JPEG, found by attachment name or path, with subfolders allowed and the images folder watched for changes — [Images](https://esotericsoftware.com/spine-images).
- Image drag-and-drop — dragging images into the viewport creates slots and region attachments under the root bone, with multi-select and drop-onto-bone/attachment behaviours — [Images](https://esotericsoftware.com/spine-images).
- Used/unused image indicators — orange icon when no attachment uses an image, green when at least one does — [Images](https://esotericsoftware.com/spine-images).
- Image editor scripts — export image plus JSON data importable into Spine for Photoshop, Illustrator, Inkscape, GIMP and After Effects — [Images](https://esotericsoftware.com/spine-images).
- Affinity Designer export — built-in Spine export support, no script required — [Images](https://esotericsoftware.com/spine-images).
- Import PSD — reads PSD layers directly, creating attachments in a new or existing project without Photoshop (new in 4.2) — [Import PSD](https://esotericsoftware.com/spine-import-psd), [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- PSD sources — documented as working with Affinity, Clip Studio Paint, GIMP, Krita, Paint Tool SAI, Photopea and Procreate — [Import PSD](https://esotericsoftware.com/spine-import-psd).
- PSD options — PSD file, Scale, Padding, Trim whitespace, Ignore hidden layers, and PNG output folder/path — [Import PSD](https://esotericsoftware.com/spine-import-psd).
- PSD layer tags — `[bone]`, `[slot]`, `[skin]`, `[scale:n]`, `[rotate:deg]`, `[pad:n]`, `[folder]`, `[overlay]`, `[trim]`, `[ignore]` plus negation forms — [Import PSD](https://esotericsoftware.com/spine-import-psd).
- PSD layer/group tags — `[mesh]`, `[path:name]`, `[origin]`, `[merge]`, `[bones]`, `[slots]` and `*` pattern forms — [Import PSD](https://esotericsoftware.com/spine-import-psd).
- PSD blending mapping — Normal, Multiply and Screen map directly; Linear Dodge becomes Additive — [Import PSD](https://esotericsoftware.com/spine-import-psd).
- PSD limitations — only per-layer pixel data; layer styles, gradient masks, adjustment/fill layers and percentage fill are unsupported — [Import PSD](https://esotericsoftware.com/spine-import-psd).
- Audio files — WAV (PCM, 1–2 channels, 16-bit), MP3 and OGG found via the audio node path; the audio folder is watched for changes — [Events](https://esotericsoftware.com/spine-events).
- Binary format — documented compact skeleton/animation format with typed sections and constants, importable back into Spine — [Binary format](https://esotericsoftware.com/spine-binary-format).

## Export formats & runtime compatibility

- JSON export — human-readable skeleton and animation data, one file per skeleton — [Export](https://esotericsoftware.com/spine-export).
- Binary export — compact, faster-parsing skeleton data; smaller but not human readable — [Export](https://esotericsoftware.com/spine-export).
- Data format variants — `JavaScript` (valid JS) and `Minimal` (unquoted names, needs a lenient parser) — [Export](https://esotericsoftware.com/spine-export).
- Pretty print — adds whitespace for readability at the cost of file size — [Export](https://esotericsoftware.com/spine-export).
- Version export setting — writes data compatible with an older runtimes version, possibly losing data, and reports warnings — [Export](https://esotericsoftware.com/spine-export), [Versioning](https://esotericsoftware.com/spine-versioning).
- Nonessential data export — includes editor-only extras useful when re-importing — [Export](https://esotericsoftware.com/spine-export), [JSON format](https://esotericsoftware.com/spine-json-format).
- Animation clean up on export — cleans exported data without modifying the project — [Export](https://esotericsoftware.com/spine-export).
- Export all and warnings — includes items whose `Export` property is unchecked, and prints warnings after export — [Export](https://esotericsoftware.com/spine-export).
- Pack on data export — packs a texture atlas as part of the JSON/binary export — [Export](https://esotericsoftware.com/spine-export).
- Export dialog shortcuts — `ctrl+E`/`cmd+E` exports, `ctrl+shift+E` repeats the last export — [Export](https://esotericsoftware.com/spine-export).
- Saved export settings — export settings can be saved to and loaded from JSON — [Export](https://esotericsoftware.com/spine-export), [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Export granularity — one data file per skeleton; single skeletons, parts of skeletons or individual animations cannot be exported separately — [Export](https://esotericsoftware.com/spine-export).
- GIF export — 256 colors, no translucency, with colors, dither, alpha threshold, background, quality, FPS and Forever options — [Export](https://esotericsoftware.com/spine-export).
- PNG sequence export — lossless with transparency, plus compression, background and an option to pack the frames into an atlas — [Export](https://esotericsoftware.com/spine-export).
- APNG export — lossless animated PNG with transparency, higher quality than GIF — [Export](https://esotericsoftware.com/spine-export).
- PSD export — current pose or animation frames as Photoshop layers with RAW/RLE/ZLIB encoding — [Export](https://esotericsoftware.com/spine-export).
- JPEG export — lossy, no transparency, with a quality setting — [Export](https://esotericsoftware.com/spine-export).
- AVI export — RAW and PNG encodings support transparency, with compression, quality, FPS and Forever options — [Export](https://esotericsoftware.com/spine-export).
- MOV (QuickTime) export — same encoding and transparency options as AVI — [Export](https://esotericsoftware.com/spine-export).
- Include last frame — omit the final frame, useful for looping animations — [Export](https://esotericsoftware.com/spine-export).
- Export scope selectors — export type (animations or current pose), skeletons (together/separate/chosen), animations and skins — [Export](https://esotericsoftware.com/spine-export).
- Output types — single file, file per frame, file per animation, single file with multiple layers, or a single frame — [Export](https://esotericsoftware.com/spine-export).
- Output naming and bounds — output file/folder/prefix and a Maximum bounds option giving every file the same dimensions — [Export](https://esotericsoftware.com/spine-export).
- Render toggles and smoothing — bones/images/others toggles and a 0–11 smoothing scale from nearest neighbour to bicubic — [Export](https://esotericsoftware.com/spine-export).
- Multisample AA — MSAA sample count for antialiased mesh hull and clipping edges — [Export](https://esotericsoftware.com/spine-export).
- Crop, size, scale, fit, enlarge and pad — crop to specified bounds or fit/scale/pad to fixed dimensions — [Export](https://esotericsoftware.com/spine-export).
- Export preview panel — frame slider, bounds box, resulting pixel dimensions and estimated file size — [Export](https://esotericsoftware.com/spine-export).
- Official runtimes — 19 supported toolkits and 7 languages, including Unity, Unreal, Godot, iOS, Android, Flutter, Phaser, PixiJS, libgdx (reference), SDL, SFML, WebGL/Canvas, Three.js and more — [Runtimes](https://esotericsoftware.com/spine-runtimes).
- Generic runtimes — C, C++, C#, Haxe and TypeScript provide everything except rendering — [Runtimes](https://esotericsoftware.com/spine-runtimes).
- Third-party runtimes — over 40 community runtimes for Cocos, Defold, GameMaker, Rust, SpriteKit and others — [Runtimes](https://esotericsoftware.com/spine-runtimes).
- New runtimes in the 4.2 cycle — spine-godot, spine-sdl, spine-flutter, spine-phaser, spine-haxe and spine-pixi — [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Runtime compatibility rule — the runtimes' major/minor must equal the exporting editor's major/minor, and 4.2 runtimes require re-export from editor 4.2 — [Versioning](https://esotericsoftware.com/spine-versioning), [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Runtime API changes in 4.2 — `Skeleton.updateWorldTransform(physics)`, `Skeleton.update(deltaTime)`, `TransformMode` renamed `Inherit`, and mix threshold renames — [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Runtime playback model — AnimationState tracks apply animations in sequence with queuing and crossfading — [Runtime terminology](https://esotericsoftware.com/spine-runtime-terminology).
- Skeleton Viewer — published tool that loads JSON or binary plus a same-named `.atlas` using the libgdx reference runtime — [Skeleton viewer](https://esotericsoftware.com/spine-skeleton-viewer).
- Binary format specification — documented data types, shared strings, constants and section layout — [Binary format](https://esotericsoftware.com/spine-binary-format).
- Export scripts — official shell/script samples automate exporting many projects — [Export](https://esotericsoftware.com/spine-export).

## Editor UX (tools, selection, view panes, settings, shortcuts)

- Custom hardware-accelerated UI — the whole interface is custom built and runs at a high framerate — [User interface](https://esotericsoftware.com/spine-ui).
- Main menu and titlebar — `alt+F` opens the menu (open/save, import/export, settings); titlebar has open, save, undo, redo and welcome buttons — [User interface](https://esotericsoftware.com/spine-ui).
- File dialogs — recent files/folders, starring, type-to-filter and paste-as-path — [User interface](https://esotericsoftware.com/spine-ui).
- Viewport navigation — right-drag or `J` pan, wheel or `U`/`ctrl`+right-drag zoom, zoom slider, `ctrl+F` 100%, `ctrl+shift+F` fit — [User interface](https://esotericsoftware.com/spine-ui).
- Setup/animate mode toggle — viewport icon switching between editing the setup pose and animating — [User interface](https://esotericsoftware.com/spine-ui).
- Undo/redo — `ctrl+Z`, `ctrl+shift+Z`/`ctrl+Y` and titlebar buttons, with configurable history depth via hotkeys file — [User interface](https://esotericsoftware.com/spine-ui).
- Smart selection — no selection tool: dragging an unselected item selects and manipulates it — [Tools](https://esotericsoftware.com/spine-tools).
- Box selection and deselect — `ctrl`+drag, drag empty space or always with middle mouse; `spacebar`/`escape`/double click deselects — [Tools](https://esotericsoftware.com/spine-tools).
- Selection history and groups — `page up`/`page down` walk the selection history; `ctrl`+digit stores a group and digit recalls it — [Tools](https://esotericsoftware.com/spine-tools).
- Transform tools — Rotate, Translate, Scale and Shear plus Parent/World/Local axis modes — [Tools](https://esotericsoftware.com/spine-tools).
- Numeric entry — `+` relative, `+-` negative-relative, `*` and `/` operations for numeric fields — [Tools](https://esotericsoftware.com/spine-tools).
- Pose tool — poses the skeleton with handles using multi-bone IK — [Tools](https://esotericsoftware.com/spine-tools).
- Bone length tool — drags a selected bone's tip in setup mode; `alt` moves child bones too — [Tools](https://esotericsoftware.com/spine-tools).
- Weights tool — sets bone influence on mesh vertices from the viewport — [Tools](https://esotericsoftware.com/spine-tools).
- Create tool — creates bones in setup mode (click for zero length, drag to set length) and creates slots/attachments from selected images — [Tools](https://esotericsoftware.com/spine-tools).
- Compensation — `Images`/`Bones` buttons transform attachments or child bones oppositely to keep them in place — [Tools](https://esotericsoftware.com/spine-tools).
- Pixels mode — region attachments snap to screen pixels, limiting translations to whole or half pixels (new in 4.2) — [Tools](https://esotericsoftware.com/spine-tools), [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Highlight Pixels — hotkey that highlights attachments that do not match screen pixels (new in 4.2) — [4.2 release](https://esotericsoftware.com/blog/Spine-4.2-The-physics-revolution).
- Viewport options and rulers — columns for selection/visibility/name tags, and rulers showing world-coordinate mouse lines — [Tools](https://esotericsoftware.com/spine-tools).
- Copy/paste granularity — bone transforms, attachment transforms and vertex positions, pasted in World or Local space — [Tools](https://esotericsoftware.com/spine-tools).
- Tool hotkeys — `Z` shear, `X` scale, `C` rotate, `V` translate, `B` pose, `N` create, right mouse toggles the last tool, arrow keys nudge — [Cheat sheet](https://esotericsoftware.com/spine-cheat-sheet).
- Keying hotkeys — `K` keys all changed properties, `L` keys the active transform tool, `ctrl+L` keys all transforms of the selection, `ctrl+shift+L` keys everything shown — [Cheat sheet](https://esotericsoftware.com/spine-cheat-sheet).
- Playback hotkeys — `D`/`A` play forward/backward, `Q` jump to start, `E` jump to last key, `W`/`S` next/previous key, `R`/`F` next/previous frame (`shift` jumps ten), `ctrl+R` toggles looping — [Cheat sheet](https://esotericsoftware.com/spine-cheat-sheet).
- Menu hotkeys — `ctrl+N` new skeleton, `ctrl+O` open, `ctrl+S` save, `ctrl+E` export, `F1` instant tooltips, `F2` rename, `H` toggle visibility — [Cheat sheet](https://esotericsoftware.com/spine-cheat-sheet).
- Tabbed views — every tool is a dockable tab; the `Views` select box reopens closed views, with different lists in setup and animate mode — [Views](https://esotericsoftware.com/spine-views).
- View management — drag tabs, resize edges, minimize (`F9` for all), close, and per-view focus-sensitive hotkeys; no detached windows yet — [Views](https://esotericsoftware.com/spine-views).
- Tree view — hierarchical view of skeletons and their contents — [Tree](https://esotericsoftware.com/spine-tree).
- Tree interaction — click icons to select, `ctrl`/`shift` multi-select, auto-scroll to viewport selection, drag-and-drop reparenting — [Tree](https://esotericsoftware.com/spine-tree).
- Tree visibility dots and key buttons — per-node visibility toggles and animate-mode key buttons for each node type — [Tree](https://esotericsoftware.com/spine-tree).
- Tree annotations and properties — right-edge icons mark skin membership/constraints (clickable), with a properties panel and duplicate/rename/delete buttons — [Tree](https://esotericsoftware.com/spine-tree).
- Tree image preview — hovering a slot/region/mesh node pops up its image and shows it on the skeleton (`F1`) — [Tree](https://esotericsoftware.com/spine-tree).
- Tree find and replace — replace names/paths project-wide, in the tree selection, the current skin or selected skeletons, with regex and utility filters — [Tree](https://esotericsoftware.com/spine-tree).
- Tree search and filters — `*`/`?`/`/regex/` search with `F3`, and filters for node types with red-when-active state — [Tree](https://esotericsoftware.com/spine-tree).
- Animations view — quick access to the selected skeleton's animations without the tree — [Animations view](https://esotericsoftware.com/spine-animations-view).
- Audio view — timeline and waveforms for keyed audio events, with a device selector and master volume — [Audio view](https://esotericsoftware.com/spine-audio-view).
- Settings dialog (`F12`) — launcher version, backups, hotkeys file, log file, color management, editor frame rate, instance reuse, FPS display, welcome screen, language/font, default timeline FPS, interface scale, row height, toolbar placement and tree indentation — [Settings](https://esotericsoftware.com/spine-settings).
- Viewport rendering settings — background, backface culling, bone scale, color bleed, dim unselected skeletons, attachment highlight/smoothing, missing images and MSAA — [Settings](https://esotericsoftware.com/spine-settings).
- Pixel-art rendering settings — rasterized pixel grid capped at 2048x2048 with nearest/linear/bicubic, anisotropic filtering and keep-edges — [Settings](https://esotericsoftware.com/spine-settings).
- Behaviour toggles — automatic backup, delete confirmation, double-click shortcuts, interface animations, middle-mouse pan, pan momentum, smooth scrolling, tooltips, zoom to mouse, box select pause, drag to edit, jump to frame and jump to key — [Settings](https://esotericsoftware.com/spine-settings).
- Cheat sheet — condensed reference of the editor hotkeys — [Cheat sheet](https://esotericsoftware.com/spine-cheat-sheet).
- Hotkeys file — every hotkey lives in an editable text file — [Settings](https://esotericsoftware.com/spine-settings).
- Interface language and font — UI language plus bitmap/Unicode font and font size choices — [Settings](https://esotericsoftware.com/spine-settings).

## CLI/automation

- CLI entry points — `Spine.exe` (GUI, no console) versus `Spine.com` (console, waits for exit) on Windows; `Spine.app/Contents/MacOS/Spine` on macOS and `Spine.sh` on Linux — [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Subcommands — Export, Import, Clean up, Pack, Unpack, Info, Editor and Advanced, with several commands allowed per invocation — [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Export command — `-i/--input`, `-o/--output`, `-e/--export` (settings JSON or `json`/`binary`/`json+pack`/`binary+pack`), `-m/--clean`, `--last-export-settings` — [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Import command — `-i`, `-o` output project (created if absent), `-s/--scale` and `-r/--import` with an optional skeleton name — [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Clean up command — `-i` plus `-m/--clean` cleans all animations and saves the project — [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Pack command — `-i`, `-o`, `-j/--project`, `-n/--name` and `-p/--pack` with an atlas name or pack-settings JSON — [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Unpack command — `-i`, `-o`, `-j/--project` and `-c/--unpack` for an atlas file — [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Info command — `-i` prints project information such as the saved Spine version and animation count — [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Launcher and environment flags — `-v`, `-l/--logout`, `-u/--update <version>` (accepts `lateststable`/`beta` and `xx` patches), `-f/--force`, `-x/--proxy`, `-t/--notimeout` — [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Advanced flags — `-Xmx2048m`, `--trace`, `--auto-start`/`--no-auto-start`, `--server`, `--disable-audio`, `--pretty-settings`, `--keys`, `--hide-license`, `--ui-scale`, `--icc-profile`, `--clean-all`, `--mesh-debug`, `--export-selection`, `--ignore-unknown` — [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Headless behaviour — most parameters work headless, but image and video export still need an OS windowing system and OpenGL; missing output folders are created and failures set a non-zero exit code — [CLI](https://esotericsoftware.com/spine-command-line-interface).
- Skeleton Viewer from the CLI — `--skeleton-viewer`/`--sv` runs the Skeleton Viewer (launcher 4.1.10+, editor 4.1.12+) — [CLI](https://esotericsoftware.com/spine-command-line-interface), [Skeleton viewer](https://esotericsoftware.com/spine-skeleton-viewer).
- Automated export scripts — official sample scripts for exporting many projects at once, and `--export-all` was added in the 4.2 line — [Export](https://esotericsoftware.com/spine-export), [4.2 changelog](https://esotericsoftware.com/spine-changelog).

## Data model (publicly documented Spine JSON export schema)

Primary documentation: [JSON export format](https://esotericsoftware.com/spine-json-format) (Esoteric Software's own page) with the binary equivalent on [Binary export format](https://esotericsoftware.com/spine-binary-format) and terminology on [Runtime terminology](https://esotericsoftware.com/spine-runtime-terminology).

- No machine-readable JSON schema is published. The 4.2 `spine-runtimes` tree contains no `*.schema.json` (checked the repository root listing and the recursive tree via the GitHub API); the loader header cites only the human-readable page — [spine-runtimes 4.2 tree](https://github.com/EsotericSoftware/spine-runtimes/tree/4.2), [SkeletonJson.ts](https://github.com/EsotericSoftware/spine-runtimes/blob/4.2/spine-ts/spine-core/src/SkeletonJson.ts).
- The 4.2 JSON doc page is not yet updated for physics; the physics keys below are read from the public 4.2 runtime loader — [spine-json-format](https://esotericsoftware.com/spine-json-format), [SkeletonJson.ts](https://github.com/EsotericSoftware/spine-runtimes/blob/4.2/spine-ts/spine-core/src/SkeletonJson.ts).
- `skeleton` — metadata object: `hash`, `spine` (exporter version), `x`, `y`, `width`, `height`, `referenceScale`, `fps`, `images`, `audio` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `bones` — array of setup-pose bones, ordered parents first; each has `name`, `parent`, `length`, `x`, `y`, `rotation`, `scaleX`, `scaleY`, `shearX`, `shearY`, `inherit`, `skin`, `color` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `slots` — array in setup draw order; each has `name`, `bone`, `color`, `dark`, `attachment`, `blend`, `visible` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `ik` — IK constraints: `name`, `order`, `skin`, `bones`, `target`, `mix`, `softness`, `bendPositive`, `compress`, `stretch`, `uniform` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `transform` — transform constraints: `name`, `order`, `skin`, `bones`, `target`, `local`, `relative`, `rotation`, `x`, `y`, `scaleX`, `scaleY`, `shearY`, `mixRotate`, `mixX`, `mixY`, `mixScaleX`, `mixScaleY`, `mixShearY` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `path` — path constraints: `name`, `order`, `skin`, `bones`, `target` (a slot), `positionMode`, `spacingMode`, `rotateMode`, `rotation`, `position`, `spacing`, `mixRotate`, `mixX`, `mixY` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `physics` — top-level array of physics constraints (new in 4.2): `name`, `order`, `skin`, `bone`, `x`, `y`, `rotate`, `scaleX`, `shearX`, `limit`, `fps`, `inertia`, `strength`, `damping`, `mass`, `wind`, `gravity`, `mix`, plus `*Global` booleans (`inertiaGlobal`, `strengthGlobal`, `dampingGlobal`, `massGlobal`, `windGlobal`, `gravityGlobal`, `mixGlobal`) — [SkeletonJson.ts](https://github.com/EsotericSoftware/spine-runtimes/blob/4.2/spine-ts/spine-core/src/SkeletonJson.ts).
- `skins` — array of skins, each with `name`, optional `bones`/`ik`/`transform`/`path`/`physics` lists, and `attachments` keyed slot → placeholder name → attachment — [JSON format](https://esotericsoftware.com/spine-json-format).
- Skin lookup semantics — the active skin is checked first, then the `default` skin; a skin key can map a placeholder to a differently named actual attachment — [JSON format](https://esotericsoftware.com/spine-json-format).
- Attachment common fields — `type` (default `region`) and `name`; attachment types are `region`, `mesh`, `linkedmesh`, `boundingbox`, `path`, `point` and `clipping` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `region` fields — `path`, `x`, `y`, `scaleX`, `scaleY`, `rotation`, `width`, `height`, `color` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `mesh` fields — `path`, `uvs`, `triangles`, `vertices` (weighted packing: bone count, then bone index/bind x/bind y/weight per bone), `hull`, `edges`, `color`, `width`, `height` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `linkedmesh` fields — `path`, `skin`, `parent`, `deform`, `color`, `width`, `height` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `boundingbox` fields — `vertexCount`, `vertices`, `color` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `path` attachment fields — `closed`, `constantSpeed`, `lengths`, `vertexCount`, `vertices`, `color` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `point` fields — `x`, `y`, `rotation`, `color` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `clipping` fields — `end` (end slot name), `vertexCount`, `vertices`, `color` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `events` — map of event name to `int`, `float`, `string`, `audio`, `volume`, `balance` defaults — [JSON format](https://esotericsoftware.com/spine-json-format).
- `animations` — map of animation name to timeline sections — [JSON format](https://esotericsoftware.com/spine-json-format).
- Bone timelines — `rotate` (`angle`), `translate` (`x`, `y`), `scale` (`x`, `y`), `shear` (`x`, `y`), plus `inherit` and the separated `translatex`/`translatey`/`scalex`/`scaley`/`shearx`/`sheary` variants — [JSON format](https://esotericsoftware.com/spine-json-format).
- Slot timelines — `attachment` (`name`), `color`/`rgba` (`color`), `rgb`, `alpha`, and two-color `rgba2`/`rgb2` (`light`, `dark`) — [JSON format](https://esotericsoftware.com/spine-json-format).
- `drawOrder` timeline — frames with `offsets` of `{slot, offset}`, where a missing `offsets` resets to the setup draw order — [JSON format](https://esotericsoftware.com/spine-json-format).
- `deform` timeline — nested skin → slot → mesh → keys with `offset` and `vertices` offsets from setup positions — [JSON format](https://esotericsoftware.com/spine-json-format).
- `events` timeline — an array of frames with `name`, `time`, `int`, `float`, `string`, `volume`, `balance` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `ik` timeline — keys with `mix`, `softness`, `bendPositive`, `compress`, `stretch` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `transform` timeline — keys with `mixRotate`, `mixX`, `mixY`, `mixScaleX`, `mixScaleY`, `mixShearY` — [JSON format](https://esotericsoftware.com/spine-json-format).
- `path` timeline — sub-timelines `position`, `spacing` and `mix` (`mixRotate`, `mixX`, `mixY`) — [JSON format](https://esotericsoftware.com/spine-json-format).
- `physics` timeline — per constraint (empty name = all constraints) with `reset` (time only), `inertia`, `strength`, `damping`, `mass`, `wind`, `gravity` and `mix` — [SkeletonJson.ts](https://github.com/EsotericSoftware/spine-runtimes/blob/4.2/spine-ts/spine-core/src/SkeletonJson.ts).
- `attachments` animation section — per skin/slot/attachment deform keys, or `sequence` keys (`mode`, `index`, `delay`) for frame-by-frame regions — [JSON format](https://esotericsoftware.com/spine-json-format).
- Keyframe interpolation — `time` in seconds, optional `curve` that is absent for linear, the string `"stepped"`, or a 4-element Bézier array (`cx1`, `cy1`, `cx2`, `cy2`); color/deform keys may instead split it into `curve`/`c2`/`c3`/`c4` — [JSON format](https://esotericsoftware.com/spine-json-format).
- Nonessential fields — items marked nonessential (fps, images, audio, bone color, mesh width/height/edges, attachment editor colors) appear only when `Nonessential data` is enabled — [JSON format](https://esotericsoftware.com/spine-json-format).
- Binary counterpart — the same model is serialized by the documented binary format with typed values, shared strings and constants — [Binary format](https://esotericsoftware.com/spine-binary-format).

## Open-source prior art

- spine-runtimes — runtime only (loaders/renderers); the editor is proprietary — License: Spine Runtimes License Agreement, NOT OSI (GitHub reports NOASSERTION/Other); redistribution allowed but each user of the product must hold their own Spine Editor license — <https://github.com/EsotericSoftware/spine-runtimes>
  - license text: <https://github.com/EsotericSoftware/spine-runtimes/blob/4.2/LICENSE>
  - format: the loaders implement the publicly documented JSON/binary/atlas formats — <https://esotericsoftware.com/spine-json-format>
  - the `spine-editor` repository is issue tracking only ("Issue tracking for the Spine editor"), no editor source — <https://github.com/EsotericSoftware/spine-editor>
  - note: no published JSON schema URL exists (`spine-json-schema` returns 404); the format doc page is the only specification.
- DragonBones — editor (DragonBones Pro, closed-source freeware) plus open-source runtimes in JS/TS, C++, C#, Java and AS3 — License: MIT — <https://github.com/DragonBones>
  - license text: <https://raw.githubusercontent.com/DragonBones/DragonBonesJS/master/LICENSE>
  - format: the JSON data format is implemented in the open-source parser, with no separate spec page found — <https://github.com/DragonBones/DragonBonesJS/blob/master/DragonBones/src/dragonBones/parser/ObjectDataParser.ts>
  - note: the DragonBones org publishes no editor source; the Flash DesignPanel is open source under MIT, and the C++ runtime is MIT — <https://github.com/DragonBones/DragonBonesCPP>
- Spriter (BrashMonkey) — long-standing 2D cutout animation editor (proprietary, paid) with third-party open-source runtimes — License: editor proprietary/unverified (vendor pages returned HTTP 403 to our fetcher) — <https://brashmonkey.com/>
  - format: the SCML format specification is "published under the Modified BSD License" plus CC0 sample pseudo-code — the cleanest format spec to reuse — <http://www.brashmonkey.com/ScmlDocs/ScmlReference.html>
- SpriterHaxeEngine — Haxe Spriter runtime — License: MIT — <https://github.com/loudoweb/SpriterHaxeEngine>
- SpriterDotNet — C# Spriter runtime — License: Zlib — <https://github.com/loodakrawa/SpriterDotNet>
- SpriterPlusPlus — official C++ Spriter implementation — License: Zlib — <https://github.com/lucidspriter/SpriterPlusPlus>
- spriter.js — JavaScript SCML/SCON runtime — License: unverified (no LICENSE file) — <https://github.com/flyover/spriter.js>
- Godot Engine (Skeleton2D / Bone2D / Polygon2D UV editor) — engine built-in 2D skeletal nodes with skinning, but no timeline rigging UI: bones are authored/posed in the scene editor — License: MIT — <https://github.com/godotengine/godot>
  - docs: <https://docs.godotengine.org/en/stable/classes/class_skeleton2d.html> and <https://docs.godotengine.org/en/stable/classes/class_bone2d.html>
- Creature (Kestrel Moon Studios) — commercial automated 2D skeletal animation editor with open-source runtimes but no public data-format spec — License: runtimes Apache-2.0 for Creature_WebGL/Unity/UE4/Cocos2DX/Godot; other runtime repos and the editor unverified/proprietary — <https://creature.kestrelmoon.com/>
- Live2D Cubism — commercial 2D deformation editor; SDK source is public but explicitly not open source — License: "Live2D Open Software License" (framework) + "Live2D Proprietary Software License" (Cubism Core) + a release license required above 10M JPY revenue — <https://github.com/Live2D/CubismNativeFramework/blob/develop/LICENSE.md>
- PixiJS Spine plugin — community PixiJS renderer for Spine data — License: Spine Runtimes License Agreement (not MIT despite the PixiJS ecosystem) — <https://github.com/pixijs-userland/spine>
- Cocos2d-x — engine shipping a bundled Spine runtime at `cocos/editor-support/spine` — License: MIT-style permissive engine plus a bundled "Spine Runtimes Software License v2.5" for the Spine module — <https://github.com/cocos2d/cocos2d-x>
- Rive — low-level C++/renderer runtime with a proprietary hosted editor; useful for runtime architecture ideas — License: MIT (runtime) — <https://github.com/rive-app/rive-runtime>
- Godot-DragonBones — DragonBones runtime as a Godot 4.x GDExtension — License: MIT — <https://github.com/DragonBones/Godot-DragonBones>
- SkelForm (Retropaint) — independent open-source 2D skeletal animation editor plus runtime; closest full-editor prior art — License: GPL-3.0 (copyleft, cannot be reused in a permissively licensed product) — <https://github.com/Retropaint/SkelForm>
- COA Tools (ndee85) — Blender cutout/2D animation suite explicitly modelled on Spine and Spriter — License: GPL-3.0 (copyleft) — <https://github.com/ndee85/coa_tools>
- UnitySpritesAndBones (Banbury) — dated Unity skeletal-sprite runtime/addon — License: MIT — <https://github.com/Banbury/UnitySpritesAndBones>
- Critter — often cited as an Esoteric Software open-source cutout editor, but no such product or repository could be verified (`EsotericSoftware/critter` 404, absent from the org's 32 public repos, no vendor page) — do not cite it as prior art.
- Anima2D (Unity) — formerly a free Unity 2D skeletal package; the repository is gone (404) and it is superseded by Unity's closed-source 2D Animation package — License: unverified — <https://docs.unity3d.com/Packages/com.unity.2d.animation@10.1/manual/index.html>
- Reuse guidance: only DragonBones (MIT) and Godot (MIT) give OSI-grade freedom to study and reuse code; Spriter's SCML specification (Modified BSD + CC0 pseudo-code) is the cleanest third-party *format* to learn from; spine-runtimes loaders are the legitimate reference for the documented Spine formats but carry the non-OSI Spine Runtimes License; Spine, PixiJS-spine, Cocos2d-x's bundled Spine module and Live2D all carry editor-license or revenue conditions; Creature runtimes are Apache-2.0 while its editor and data format are proprietary; GPL-3.0 projects (SkelForm, COA Tools) cannot donate code to a permissively licensed project.

## Legal boundaries

The Spine JSON export format, the binary format and the atlas format are publicly documented by Esoteric Software, so implementing readers/writers for them from the public documentation (and from the separately licensed public runtimes that load them) is legitimate. The official Spine Runtimes are not OSI-licensed: they are distributed under the Spine Runtimes License Agreement, which permits integration and derivative works but requires each user of the resulting product to hold their own Spine Editor license and requires the license notice to be redistributed — so runtime code must not be copied into a differently licensed product. The `.spine` project file format and the Spine editor binaries are proprietary and closed source (the `spine-editor` repository is issue tracking only); they must not be reverse-engineered, decompiled, decrypted or mined for code, data or assets, and no Spine-owned art or example assets may be copied. This project targets feature parity based on publicly documented behaviour only: names, JSON keys and semantics described in the public docs are safe to implement, while anything observable only by inspecting the editor binary or a `.spine` file is out of bounds.
