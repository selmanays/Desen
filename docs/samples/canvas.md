# Sample: Canvas

Figma'daki gibi sonsuz bir canvas. Trackpad, mouse wheel ve klavyeyle zoom ve pan yapılır. Toolbar'da iki tool var: **Select** ve **Add thing**. Son kullanıcı runtime'da canvas'a thing ekler; onları seçer, taşır, resize eder, siler ve undo yapar. Canvas, çizdiği thing'leri package formatındaki data'dan üretir; Desen Editor'ün canvas'ıyla aynı yapıdadır. Gösterim: [README](README.md).

## Tree

```
screen
│  layout.flow: vertical
│  state.local: $tool = "select"                    # "select" | "add"
│  state.local: $document = { children: [] }        # nodes the end user creates
│  state.local: $selection = []                     # ids of the selected nodes
│  state.local: $zoom, $drawing, $draft, $marqueeActive, $marquee, $moving
│  state.persistence: $document
│  state.history: $document                         # undo and redo
│
├─ toolbar
│  │  layout.flow: horizontal
│  │  layout.distribution: { gap: 4, padding: 8 }
│  │  manipulation.selection: { mode: single, value: $tool, required: true }
│  │  accessibility.role: toolbar
│  │
│  ├─ button { id: select, content: icon, icon: cursor, label: "Select (V)" }
│  └─ button { id: add,    content: icon, icon: square, label: "Add thing (R)" }
│
└─ workspace                                        # the viewport
   │  geometry.size: { width: fill, height: fill }
   │  appearance.fill.color: #F5F5F5
   │  appearance.clipping: true
   │  scroll.zoom: { value: $zoom, min: 0.1, max: 8, origin: pointer }
   │  scroll.pan: { bounds: none }
   │  scroll.momentum: true
   │  scroll.virtualization: true
   │  interaction.cursor: $tool == "add" ? crosshair : default
   │
   ├─ world                                         # the content that pans and zooms
   │  │
   │  ├─ node-view { node: child }
   │  │     structure.each: $document.children as child      # key: child.id
   │  │
   │  └─ draft                                      # shown while drawing with the add tool
   │        existence.visible: $drawing
   │        geometry: $draft
   │        appearance.border: { width: 1, color: #0D99FF }
   │
   └─ overlay                                       # viewport space, not affected by zoom
      │  geometry.position: { absolute, fill }
      │  interaction.pointer.passthrough: true
      │
      ├─ selection-frame
      │  │  structure.each: $selection as nodeId
      │  │  geometry: @{nodeId}.geometry.space.bounds(viewport)
      │  │  appearance.border: { width: 1, color: #0D99FF }
      │  │
      │  └─ handle
      │        structure.each: [nw, n, ne, e, se, s, sw, w] as edge
      │        geometry.size: { width: 8, height: 8 }
      │        appearance.fill.color: #FFFFFF
      │        appearance.border: { width: 1, color: #0D99FF }
      │        interaction.cursor: resize(edge)
      │
      └─ marquee
            existence.visible: $marqueeActive
            geometry: $marquee
            appearance.fill.color: #0D99FF1A
            appearance.border: { width: 1, color: #0D99FF }
```

`node-view` template'i herhangi bir design node'unu ve children'ını çizer:

```
template node-view
│  structure.parameters: { node: object }
│  identity.id: node.id
│  structure.spread: node.properties                # keys are full ontology paths
│  manipulation.selectable: true
│
└─ node-view { node: child }                        # structure.recursion
      structure.each: node.children as child        # key: child.id
```

## Logic

Zoom ve pan için logic yazılmaz; `scroll.zoom` ve `scroll.pan` bunu kendisi yapar.

```
# keyboard
when interaction.keyboard.shortcut "V"          → $tool = "select"
when interaction.keyboard.shortcut "R"          → $tool = "add"
when interaction.keyboard.shortcut Escape       → $selection = []
when interaction.keyboard.shortcut Delete       → remove the selected nodes from $document (data.tree)
                                                  $selection = []
when interaction.keyboard.shortcut cmd+Z        → state.history.undo($document)
when interaction.keyboard.shortcut cmd+shift+Z  → state.history.redo($document)
when interaction.keyboard.shortcut cmd+=        → $zoom = $zoom * 1.25
when interaction.keyboard.shortcut cmd+-        → $zoom = $zoom / 1.25
when interaction.keyboard.shortcut cmd+0        → $zoom = 1

# add tool, on the workspace
when interaction.pointer.press if $tool == "add"
  → $drawing = true
    $start = interaction.pointer.position(world)
when interaction.pointer.move if $drawing
  → $draft = rect($start, interaction.pointer.position(world))
when interaction.pointer.release if $drawing
  → add to $document.children:
      id: uid()
      properties: position and size from $draft (100 × 100 if the pointer did not move)
                  "appearance.fill.color": #D9D9D9
      children: []
    $selection = [new id]
    $drawing = false
    $tool = "select"

# select tool, pressing a node
when node-view: interaction.pointer.press if $tool == "select"
  → interaction.keyboard.modifiers.shift ? toggle node.id in $selection
                                         : $selection = [node.id]
    $moving = true
    events.prevent                                  # the press does not reach the workspace
when interaction.pointer.move if $moving
  → every selected node: position += interaction.pointer.delta(world)
    (data.tree finds the node, data.path writes the property)
when interaction.pointer.release
  → $moving = false

# select tool, pressing empty space (the press bubbles up to the workspace)
when workspace: interaction.pointer.press if $tool == "select"
  → if not interaction.keyboard.modifiers.shift: $selection = []
    $marqueeActive = true
    $m0 = interaction.pointer.position(viewport)
when interaction.pointer.move if $marqueeActive
  → $marquee = rect($m0, interaction.pointer.position(viewport))
when interaction.pointer.release if $marqueeActive
  → $selection += ids in data.tree.flatten($document)
                  where intersects(@{id}.geometry.space.bounds(viewport), $marquee)
    $marqueeActive = false

# resize handles
when handle: interaction.pointer.move if self.interaction.pointer.pressed
  → move the node's edge by interaction.pointer.delta(world), at least 1 × 1
```

## Core ilkeleri

1. **Coordinate spaces:** Her thing'in local space'inden screen'e kadar olan transform zincirini core tutar. `interaction.pointer.position(world)`, `convert` ve `geometry.space.bounds` bu zincirle hesaplanır. `world`, en yakın zoom ve pan yapan ancestor'ın content space'idir. İç içe node'larda delta, node'un parent space'ine çevrilir.
2. **Data-driven rendering:** `structure.spread` ile her node'un property'leri data'dan gelir; key'ler ontology path'leri olduğu için package formatıyla aynıdır. İç içe node'lar `structure.recursion` ile çizilir. Bu canvas herhangi bir Desen tasarımını çizebilir; Desen Editor'ün canvas'ı tam olarak budur.
3. **Built-in zoom ve pan:** Pinch (`interaction.gesture.pinch`) ve ctrl+wheel zoom yapar, merkez pointer'dır. Wheel, iki parmak, space+drag ve orta tuş pan yapar. Klavyeyle zoom viewport'un ortasını sabit tutar. Değerler state olarak okunur ve yazılır.
4. **Pointer capture:** Press alan thing, pointer dışarı çıksa bile release'e kadar move ve release event'lerini alır.
5. **Drag threshold:** Pointer ekranda 3 pikselden az hareket ettiyse bu bir click'tir, drag başlamaz.
6. **Hit-test:** Event, pointer'ın altındaki en üstteki thing'e gider; transform, clipping ve `passthrough` hesaba katılır. Event durdurulmadıkça ancestor'lara yükselir.
7. **Keyed identity:** `structure.each` ile üretilen thing'ler item id'sine bağlıdır. Collection değişince var olan thing'ler yeniden yaratılmaz, state'leri kaybolmaz.
8. **Undo:** `state.history` bir kullanıcı eylemini tek adım olarak kaydeder; bir drag'in tamamı tek adımdır.
9. **Culling:** Viewport'un dışındaki thing'ler layout'a ve çizime girmez.
10. **Headless test:** Press, drag, release → `$document`'te yeni node var mı; marquee → `$selection` doğru mu; undo → önceki hal geldi mi.

## Renderer ilkeleri

1. **Zoom'da keskinlik:** Vector ve text her zoom seviyesinde yeniden çizilir. Hareket sırasında önceki frame büyütülerek gösterilebilir; hareket bitince keskin çizilir.
2. **Pan'de yeniden kullanım:** Pan'de mevcut pikseller kaydırılır, sadece yeni açılan şerit çizilir.
3. **Overlay screen space'te:** Selection frame, handle'lar ve marquee 1 device pixel kalınlığında, pixel grid'e oturtularak çizilir.
4. **Clipping:** Workspace'in dışına taşan part'lar hiç çizilmez.
5. **Frame pacing:** Bir frame'de gelen tüm pointer move'ları birleştirilir; cursor değişikliği shell'e bir request'tir.

## Ontology'ye katkısı

`structure` (template, parameters, each, spread, recursion), `manipulation.selection`, `interaction.pointer.passthrough`, `interaction.keyboard.modifiers`, `interaction.gesture`, `geometry.space.bounds`, `state.history`, `data.tree`, `data.path`, `logic.functions`.
