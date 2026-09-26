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

## Agent ile kurulum

Agent bu sample'ı [agent.md](../agent.md)'deki döngüyle kurar: her adımda Jev'e typed sorular sorar, cevapları editor komutlarına çevirir ve hiç Desen kodu yazmaz. Komutlar sözdiziminden bağımsızdır; yukarıdaki tree gösterimine bağlı değildir.

### İstek

> Figma'daki gibi sonsuz bir canvas yap. Üstte Select ve Add thing tool'ları olsun. Add ile sürükleyerek kutu çizeyim; kutuları seçip taşıyayım, köşelerinden boyutlandırayım, silip geri alabileyim. Zoom ve pan da olsun.

### Bağlam

- **İstek:** Kullanıcının cümlesi her adımda Jev'in state'inde aynen durur.
- **Belge:** O anki belge, `data.schema` ile birlikte agent'ın anlayacağı yapıda verilir (agent.md, madde 6). Başlangıçta boş bir page vardır. Her komuttan sonra checker'dan geçmiş hali gelir.
- **Adım bağlamı:** Seçili thing, son komut, bu adımda şimdiye kadar yapılan seçimler (örneğin `interaction` → `keyboard`) ve sorulan sorunun konusu.
- **Seçenekler:** Engine'den gelir: `data.schema` + o anki belge. Yerleştirme için mevcut thing'ler, property için ontology ağacının bir kademesi, değer için type'a uyanlar. Jev sadece bunlardan birini seçer; Choice'un döndürdüğü seçim komutun parametresi olur.
- **Paralel sorular:** Birbirine bağlı olmayan sorular (örneğin bir rect'in 4 leaf'i) tek istekte paralel sorulur. Birbirine bağlı olanlar (alan → grup → leaf) sırayla sorulur.
- **Package varsayımı:** Sample ham değer yazıyor. Package'ın şunları tanımladığı varsayılır:
  - spacing ölçeği: `4`, `8`;
  - length ölçeği: `1`, `8`, `100`;
  - number ölçeği: `0.1`, `1`, `1.25`, `8`;
  - renkler: `color.canvas` (#F5F5F5), `color.selection` (#0D99FF), `color.selection-fill` (#0D99FF1A), `color.handle` (#FFFFFF), `color.node-default` (#D9D9D9);
  - [button](button.md) template'i, `cursor` ve `square` vector'leri.

### Adımlar

**Tablonun okunuşu** (altı sample'da ortak):

- Bir satır bir ya da birkaç atomik sorudur: `→` sırayla, `∥` aynı istekte paralel sorulur; `×n` soru sayısıdır. Choice seçimi, olasılıkları ve confidence'ı döner; tabloda sadece seçim yazılır.
- Tek seçenekli soru Jev'e gitmez; engine seçeneği doğrudan uygular.
- **İşlem:** agent.md'deki beş seçenek: `add`, `select`, `set`, `remove`, `done`. Belge en az bir page ile açılır; page açan bir komut kullanılmaz.
- **Yerleştirme:** `page` (page'in boş alanı), `inside(x)`, `before(x)`, `after(x)`. `add` yeni thing'i seçili yapar; `set` seçili thing'e uygulanır. Aynı adı taşıyan thing'ler seçeneklerde parent'larıyla ayrılır: `world/node-view`.
- **Property:** alan → grup → leaf; grubu olmayan alanda alan → leaf. Komutun path'i her zaman bir leaf'tir. language.md'deki `geometry.size.min.height` gibi, `min` ve `max`'ın alanları da path olarak seçilir. Type'ı record olan bir leaf'in değeri tek bir record olarak kurulur. Instance'ta alan listesinde `arguments` da vardır; seçilince template'in parameter'ları sunulur.
- **Değer:** önce türü, sonra parçaları seçilir. agent.md madde 3'teki türler: `constant`, `design variable`, `state or parameter`, `runtime value`, `condition`, `match`, `action`. `*` işaretli türler o listede yoktur (bkz. Zorlanılan yerler): `operator`\*, `function`\*, `computed thing`\* (`@{…}`), `text template`\* (`"…{$x}…"`), `new list`\*, `new record`\*.
- **Değişken uzunluk:** declaration entry'leri, list item'ları, record alanları ve operand'lar tek tek eklenir; her öğeden önce `add …` / `finish` Choice'u sorulur. `match`'in konusu bir union ise engine her üye için bir kol açar. Declaration record'u (`state.local`, `state.derived`, `structure.parameters`) `finish`'te tek bir `set` ile yazılır; önceki entry'ler sonrakilerin ifadelerinde seçenek olur.
- **Metin:** text bir değerin seçenekleri `generate with text model` ve belgedeki mevcut metinlerdir. Metin belgede varsa (bir ad ya da label) Choice ile seçilir, text model çağrılmaz.
- **Komut sütunu:** değerler okunsun diye [language.md](../language.md) yazımıyla gösterilir. Agent bunları yazmaz; engine seçimlerden kurar. Renkler `var(…)` ile design variable, sayılar package'ın ölçek adımlarıdır. Her komuttan sonra checker çalışır.

İlk thing (`screen`) tam ayrıntıyla (#1–36), gerisi gruplanarak. "#N gibi" aynı soru zincirini gösterir.

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| 1 | Package hazır mı? (Noul) | `The package defines every type, contract action, design variable, scale, asset and template this request needs.` | ≈ 1 | — |
| 2 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `add` | — |
| 3 | Nereye? (tek seçenek, Jev'e gitmez) | `page` | `page` | `add(page)` |
| 4 | Hangi işlem? → Hangi alan? → Hangi property? (Choice ×3) | same as #2; 23 domains; `id`, `name`, `role`, `tags`, `metadata` | `set` → `identity` → `name` | — |
| 5 | Hangi değer? (tek seçenek, Jev'e gitmez) → ad (text model) | `generate with text model` (the document has no texts yet) | `"screen"` | `set(identity.name, "screen")` |
| 6 | Hangi işlem? (Choice) | same as #2 | `set` | — |
| 7 | Hangi alan? (Choice) | 23 domains: `identity`, `existence`, `geometry`, `layout`, …, `structure` | `layout` | — |
| 8 | Hangi property? (Choice) | `flow`, `distribution`, `child` | `flow` | — |
| 9 | Hangi değer? (Choice) | `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free` | `vertical` | `set(layout.flow, vertical)` |
| 10 | Hangi işlem? (Choice) | same as #2 | `set` | — |
| 11 | Hangi alan? (Choice) | 23 domains | `state` | — |
| 12 | Hangi property? (Choice) | `local`, `derived`, `external`, `binding`, `default`, `persistence`, `synchronization`, `history`, `variables`, `mode` | `local` | — |
| 13 | Sonraki entry? (Choice) → state adı (text model) | `add entry`, `finish` | `add entry` → `tool` | — |
| 14 | Type? (Choice) | `boolean`, `number`, `text`, `list`, `record`, `new symbol union`, types in `types.dsn` | `new symbol union` | — |
| 15 | Üyeler (text model) | — | `select`, `add` | — |
| 16 | Default? (Choice) | `select`, `add` | `select` | — |
| 17 | #13–16 zinciri, üyeler sorusu yok: `$document` | type: `Document`; default: `new record`\* → `children: []` | `Document = { children: [] }` | — |
| 18 | aynı: `$selection` | type: `list` → `text`; default: `[]` | `list<text> = []` | — |
| 19 | aynı: `$zoom` | type: `number`; default: number scale | `number = 1` | — |
| 20 | aynı ×3: `$drawing`, `$marqueeActive`, `$moving` | type: `boolean`; default: `true`, `false` | `boolean = false` | — |
| 21 | aynı ×2: `$draft`, `$marquee` | type: `rect`; default: `none` | `rect` | — |
| 22 | aynı ×2: `$start`, `$m0`; sonra Sonraki entry? (Choice) | type: `point`; `add entry`, `finish` | `point`; `finish` | `set(state.local, { $tool: select \| add = select, $document: Document = { children: [] }, $selection: list<text> = [], $zoom: number = 1, $drawing: boolean = false, $marqueeActive: boolean = false, $moving: boolean = false, $draft: rect, $marquee: rect, $start: point, $m0: point })` |
| 23 | Hangi işlem → alan → property (Choice ×3) | same as #10–12 | `set`, `state`, `persistence` | — |
| 24 | Hangi state? (Choice) | 11 states | `$document` | `set(state.persistence, $document)` |
| 25 | #23–24 gibi: `history` | 11 states | `$document` | `set(state.history, $document)` |
| 26 | Hangi işlem? (Choice) | same as #2 | `set` | — |
| 27 | Hangi alan? (Choice) | 23 domains | `interaction` | — |
| 28 | Hangi grup? (Choice) | `pointer`, `gesture`, `keyboard`, `focus`, `cursor` | `keyboard` | — |
| 29 | Hangi property? (Choice) | event leaves: `key`, `shortcut`, `composition` | `shortcut` | — |
| 30 | Modifier? (Choice) | `none`, `cmd`, `shift`, `alt`, `ctrl`, `cmd+shift`, … | `none` | — |
| 31 | Tuş? (Choice) | `A`–`Z`, `0`–`9`, `=`, `-`, `Escape`, `Delete`, … | `V` | — |
| 32 | Değerin türü? (Choice, event'e uyanlar) | `action`, `action list` | `action` | — |
| 33 | Hangi action? (Choice) | the 29 actions of language.md: `set`, `let`, `toggle`, …, `emit`, `stop`, `if`, `match`, `each`, … | `set` | — |
| 34 | Hedef? (Choice) | 11 states | `$tool` | — |
| 35 | Değerin türü? (Choice) | `constant`, `state or parameter`, `condition`, `match`, `operator`\*, `function`\* | `constant` | — |
| 36 | Hangi değer? (Choice) | `select`, `add` | `select` | `set(interaction.keyboard.shortcut("V"), set $tool = select)` |
| 37 | Yeni thing (#2–5 gibi) | `page`, `inside(screen)`, `before(screen)`, `after(screen)` | `inside(screen)`, `"toolbar"` | `add(inside(screen))`, `set(identity.name, "toolbar")` |
| 38 | `layout.flow` (#6–9 gibi) | `horizontal`, `vertical`, … | `horizontal` | `set(layout.flow, horizontal)` |
| 39 | ×2 Hangi işlem → alan → grup → property → değerin türü → değer (Choice ×6) | properties: `gap`, `padding`, `alignment`, `justification`, `distribution`; kinds: `constant`, `state or parameter`, …; spacing scale: `4`, `8` | `4`, `8` | `set(layout.distribution.gap, 4)`, `set(layout.distribution.padding, 8)` |
| 40 | Alan → property → record alanları → değerler (Choice) | fields: `mode`, `value`, `required`; mode: `single`, `multiple`; value: states; `true`, `false` | `{ mode: single, value: $tool, required: true }` | `set(manipulation.selection, { mode: single, value: $tool, required: true })` |
| 41 | `accessibility.role` (Choice ×3) | role union: `button`, `toolbar`, `tab`, `menu`, … | `toolbar` | `set(accessibility.role, toolbar)` |
| 42 | ×2 Hangi işlem → Nereye (Choice ×2); ad yok, id verilir | `inside(toolbar)`; second: `after(select)` | `inside(toolbar)`, `after(select)` | `add(inside(toolbar))`, `add(after(select))` |
| 43 | ×2 Alan → property → template (Choice ×3) | templates in package: `button`, … | `button` | `set(structure.instance, button)` |
| 44 | ×2 `identity.id`: Hangi değer? (Choice) | `generate with text model`, symbols in the document: `select`, `add`, … | `select`, `add` | `set(identity.id, select)`, `set(identity.id, add)` |
| 45 | ×2 Alan (`arguments`) → argument → değer (Choice ×3) | `label`, `icon`, `size`, `variant`, `content`, `loading`, `enabled`, `action`; content: `text`, `icon-text`, `text-icon`, `icon`; icon: vectors in package | `content: icon`; `icon: cursor`, `icon: square` | `set(content, icon)`, `set(icon, cursor)`, `set(icon, square)` |
| 46 | ×2 `label`: Hangi değer? (Choice), sonra text model | `generate with text model`, texts in the document | `"Select (V)"`, `"Add thing (R)"` | `set(label, "Select (V)")`, `set(label, "Add thing (R)")` |
| 47 | Yeni thing (#2–5 gibi) | `inside(screen)`, `before(toolbar)`, `after(toolbar)` | `after(toolbar)`, `"workspace"` | `add(after(toolbar))`, `set(identity.name, "workspace")` |
| 48 | ×2 Alan → grup → property → değer | length scale, `fill`, `fit` | `fill` | `set(geometry.size.width, fill)`, `set(geometry.size.height, fill)` |
| 49 | Alan → grup → property → değerin türü → değer | `design variable`; color variables | `var(color.canvas)` | `set(appearance.fill.color, var(color.canvas))` |
| 50 | `appearance.clipping` | `true`, `false` | `true` | `set(appearance.clipping, true)` |
| 51 | `scroll.zoom`: record alanları → değerler (Choice) | fields: `value`, `min`, `max`, `origin`; value: number states; min, max: number scale; origin: origin union | `$zoom`, `0.1`, `8`, `pointer` | `set(scroll.zoom, { value: $zoom, min: 0.1, max: 8, origin: pointer })` |
| 52 | `scroll.pan` (record), `scroll.momentum`, `scroll.virtualization` | bounds union; `true`, `false` | `{ bounds: none }`, `true`, `true` | `set(scroll.pan, { bounds: none })`, `set(scroll.momentum, true)`, `set(scroll.virtualization, true)` |
| 53 | `interaction.cursor`: Değerin türü? (Choice) | `constant`, `state or parameter`, `condition`, `match`, `operator`\* | `condition` | — |
| 54 | Koşul: tür → operatör → sol → sağ (Choice ×4) | kinds: `state or parameter`, `runtime value`, `operator`\*; `==`, `!=`, `in`, …; left: states; right: `select`, `add` | `operator`\* → `==` → `$tool` → `add` | — |
| 55 | ×2 Dal değeri? (Choice) | cursor union: `default`, `pointer`, `crosshair`, `text`, `grab`, `resize(edge)`, … | `crosshair`, `default` | `set(interaction.cursor, $tool == add ? crosshair : default)` |
| 56 | Yeni thing (#2–5 gibi) | `inside(workspace)` | `inside(workspace)`, `"world"` | `add(inside(workspace))`, `set(identity.name, "world")` |
| 57 | Yeni thing (#2–5 gibi) + `structure.template` | `page`, `inside(…)`; `true`, `false` | `page`, `"node-view"`, `true` | `add(page)`, `set(identity.name, "node-view")`, `set(structure.template, true)` |
| 58 | `structure.parameters`: Sonraki entry? → ad (text model) → type → Sonraki entry? (Choice) | `add entry`, `finish`; types: …, `Node` | `node`, `Node`, `finish` | `set(structure.parameters, { $node: Node })` |
| 59 | ×3 Değerin türü `state or parameter` → field | `$node.id`, `$node.properties`, `$node.children`; `true`, `false` | `$node.id`, `$node.properties`, `true` | `set(identity.id, $node.id)`, `set(structure.spread, $node.properties)`, `set(manipulation.selectable, true)` |
| 60 | Child: Nereye → template → collection → item adı (text model) → argument | `inside(node-view)`; `button`, `node-view` (itself: recursion); `$node.children`; `node` | `node-view`, `$node.children as $child`, `node: $child` | `add(inside(node-view))`, `set(structure.instance, node-view)`, `set(structure.each, $node.children as $child)`, `set(node, $child)` |
| 61 | #60 gibi, world'de; item adı mevcut metinlerden (Choice) | `inside(world)`; `$document.children`; existing texts: `child`, … | `$document.children as $child` | `add(inside(world))`, `set(structure.instance, node-view)`, `set(structure.each, $document.children as $child)`, `set(node, $child)` |
| 62 | Yeni thing (#2–5 gibi); ad mevcut metinlerden (Choice) | `inside(world)`, `after(world/node-view)`; existing texts: `draft`, … | `after(world/node-view)`, `"draft"` | `add(after(world/node-view))`, `set(identity.name, "draft")` |
| 63 | Değerin türü → değer | `constant`, `state or parameter`, `condition`, …; boolean states | `state or parameter` → `$drawing` | `set(existence.visible, $drawing)` |
| 64 | ×4 leaf ← state field (paralel) | `geometry.position.x`, `.y`, `geometry.size.width`, `.height`; fields of `rect` | `$draft.x`, `$draft.y`, `$draft.width`, `$draft.height` | `set(geometry.position.x, $draft.x)` ×4 |
| 65 | ×2 border (#48–49 gibi) | length scale; color variables | `1`, `var(color.selection)` | `set(appearance.border.width, 1)`, `set(appearance.border.color, var(color.selection))` |
| 66 | Yeni thing (#2–5 gibi) | `inside(workspace)`, `after(world)` | `after(world)`, `"overlay"` | `add(after(world))`, `set(identity.name, "overlay")` |
| 67 | ×3 Alan → grup → property → değer | position leaves: `x`, `y`, `z`, `relative`, `absolute`, `fixed`, `sticky`, `anchor`, `alignment`; size leaves: `width`, `height`, `min`, `max`, `fill`, `fit`, …; `true`, `false` | `true`, `true`, `true` | `set(geometry.position.absolute, true)`, `set(geometry.size.fill, true)`, `set(interaction.pointer.passthrough, true)` |
| 68 | Yeni thing (#2–5 gibi) + collection → item adı (text model) | `inside(overlay)`; list states: `$selection`, `$document.children` | `"selection-frame"`, `$selection as $nodeId` | `add(inside(overlay))`, `set(identity.name, "selection-frame")`, `set(structure.each, $selection as $nodeId)` |
| 69 | ×4 leaf ← `runtime value`: thing → capability → space → field | things, `computed thing`\* → `$nodeId`; `geometry.space.bounds`, …; `screen`, `viewport`, `world`, `local` | `@{$nodeId}.geometry.space.bounds(viewport).x`, … | `set(geometry.position.x, @{$nodeId}.geometry.space.bounds(viewport).x)` ×4 |
| 70 | ×2 border (#65 gibi) | length scale; color variables | `1`, `var(color.selection)` | `set(appearance.border.width, 1)`, `set(appearance.border.color, var(color.selection))` |
| 71 | Yeni thing (#2–5 gibi) + `new list`\* → üyeler → item adı (text model) | `inside(selection-frame)`; members of the `edge` union | `"handle"`, `[nw, n, ne, e, se, s, sw, w] as $edge` | `add(inside(selection-frame))`, `set(identity.name, "handle")`, `set(structure.each, [nw, n, ne, e, se, s, sw, w] as $edge)` |
| 72 | ×5 size, fill, border | length scale; color variables | `8`, `8`, `var(color.handle)`, `1`, `var(color.selection)` | `set(geometry.size.width, 8)`, `set(geometry.size.height, 8)`, `set(appearance.fill.color, var(color.handle))`, border ×2 |
| 73 | `interaction.cursor`: `constant` → üye → argument | cursor union; `$edge`, members of `edge` | `resize($edge)` | `set(interaction.cursor, resize($edge))` |
| 74 | Yeni thing (#2–5 gibi; ad mevcut metinlerden), sonra ×8 #63–65 gibi | `inside(overlay)`, `after(selection-frame)` | `"marquee"`, `$marqueeActive`, `$marquee.x`, …, `var(color.selection-fill)`, `1`, `var(color.selection)` | `add(after(selection-frame))`, `set(identity.name, "marquee")`, `set(existence.visible, $marqueeActive)`, geometry ×4, `set(appearance.fill.color, var(color.selection-fill))`, border ×2 |
| 75 | Hangi thing? (Choice), sonra ×3 #26–36 gibi | things | `screen`; `R`, `Escape`, `cmd+0` | `select(screen)`, `set(interaction.keyboard.shortcut("R"), set $tool = add)`, `set(interaction.keyboard.shortcut("Escape"), set $selection = [])`, `set(interaction.keyboard.shortcut("cmd+0"), set $zoom = 1)` |
| 76 | ×2 #26–34 gibi, sonra Değerin türü `operator`\* → operatör → operand | `+`, `-`, `*`, `/`; number scale | `$zoom * 1.25`, `$zoom / 1.25` | `set(interaction.keyboard.shortcut("cmd+="), set $zoom = $zoom * 1.25)`, `set(interaction.keyboard.shortcut("cmd+-"), set $zoom = $zoom / 1.25)` |
| 77 | ×2 #26–33 gibi, sonra Hedef? | `undo`, `redo`; states with history | `undo $document`, `redo $document` | `set(interaction.keyboard.shortcut("cmd+Z"), undo $document)`, `set(interaction.keyboard.shortcut("cmd+shift+Z"), redo $document)` |
| 78 | #26–32 gibi, `action list`: `each` (item adı text model) + `remove` + `set` | 29 actions; `function`\*: `data.tree` functions | `each $selection as $id do remove $id from $document`, `set $selection = []` | `set(interaction.keyboard.shortcut("Delete"), [each …, set $selection = []])` |
| 79 | Hangi thing?, sonra `interaction.pointer.press`: `match` → konu → kollar | things; states; members of `$tool` | `workspace`; `match $tool { add: [set $drawing = true, set $start = interaction.pointer.position(world), set $draft = rect($start, $start)], select: [(if not self.interaction.keyboard.modifiers.shift then set $selection = []), set $marqueeActive = true, set $m0 = interaction.pointer.position(viewport)] }` | `select(workspace)`, `set(interaction.pointer.press, match $tool { … })` |
| 80 | `interaction.pointer.move`: 3 `if` (node-view'un move'u da buraya yükselir) | boolean states; `function`\*: `rect`; `interaction.pointer.position(…)`, `interaction.pointer.delta(world)` | `if $drawing then set $draft = rect($start, interaction.pointer.position(world))`, `if $marqueeActive then set $marquee = rect($m0, interaction.pointer.position(viewport))`, `if $moving then each $selection as $id do …` (adds `interaction.pointer.delta(world)` to the node's position via `data.path`) | `set(interaction.pointer.move, [if …, if …, if …])` |
| 81 | `interaction.pointer.release`: 2 `if` + `set` | 29 actions; `function`\*: `uid`, `intersects`, `data.tree` | `if $drawing then [let $id = uid(), add <node> to $document.children, set $selection = [$id], set $drawing = false, set $tool = select]`, `if $marqueeActive then [set $selection = $selection + <ids in data.tree.flatten($document) where intersects(@{id}.geometry.space.bounds(viewport), $marquee)>, set $marqueeActive = false]`, `set $moving = false` | `set(interaction.pointer.release, [if …, if …, set $moving = false])` |
| 82 | `<node>`: `new record`\* → `Node` field'ları, sonra ×5 `properties` key'i: ontology ağacı (#7–8 gibi) → değer | fields of `Node`: `id`, `properties`, `children`; keys from the property tree | `id: $id`, `children: []`, `geometry.position.x: $draft.x`, `geometry.position.y: $draft.y`, `geometry.size.width: $draft.width == 0 ? 100 : $draft.width`, `geometry.size.height: $draft.height == 0 ? 100 : $draft.height`, `appearance.fill.color: var(color.node-default)` | part of #81 |
| 83 | Hangi thing?, sonra press → `action list`; `events.custom` (event adı text model) | things; `emit`, `stop`, … | `node-view`; `[emit press, stop]`; `[press]` | `select(node-view)`, `set(interaction.pointer.press, [emit press, stop])`, `set(events.custom, [press])` |
| 84 | Hangi thing?, sonra `events.on.press`: `if` → iç `if`'ler | things; states visible to the instance, `$child` | `world/node-view`; `if $tool == select then [(if self.interaction.keyboard.modifiers.shift then (if $child.id in $selection then remove $child.id from $selection else add $child.id to $selection) else set $selection = [$child.id]), set $moving = true]` | `select(world/node-view)`, `set(events.on.press, if $tool == select then […])` |
| 85 | Hangi thing?, sonra `interaction.pointer.move`: `if` → `runtime value` koşul → `match $edge` (8 kol) → `function`\* `max` | things; `self.interaction.pointer.pressed`; members of `edge`; `max` | `handle`; `if self.interaction.pointer.pressed then match $edge { … }` (moves that edge of node `$nodeId` by `interaction.pointer.delta(world)`, at least `1` × `1`, via `data.path`) | `select(handle)`, `set(interaction.pointer.move, if self.interaction.pointer.pressed then match $edge { … })` |
| 86 | Bitti mi? (Noul ×12 ∥ Score) | — | all above the threshold | — |
| 87 | Hangi işlem? (Choice) | same as #2 | `done` | — |

`structure.each`'in key'i sorulmaz; core item'ın `id`'sini kullanır (Core ilkeleri, madde 7).

### Text model çağrıları

Toplam 28 çağrı. Jev sadece var olan seçenekler arasından seçer; yeni bir ad ya da metin seçeneklerin içinde yoktur.

| Değer | Adet | Neden |
|---|---|---|
| Thing adları: `screen`, `toolbar`, `workspace`, `world`, `node-view`, `overlay`, `selection-frame`, `handle` | 8 | Yeni ad. `draft` ve `marquee` state adı olarak belgede var; Choice ile seçilir (#62, #74). |
| State adları: `tool`, `document`, `selection`, `zoom`, `drawing`, `marqueeActive`, `moving`, `draft`, `marquee`, `start`, `m0` | 11 | Yeni ad. |
| `$tool` union'ının üyeleri: `select`, `add` | 1 | Yeni symbol'ler. Button id'leri sonra bunlardan seçilir (#44). |
| Parameter ve item adları: `node`, `child`, `nodeId`, `edge`, `id` | 5 | Yeni ad. İkinci `child` ve handler'lardaki diğer `$id`'ler mevcut metinlerden seçilir. |
| Custom event adı: `press` | 1 | Yeni ad. |
| Button label'ları: `"Select (V)"`, `"Add thing (R)"` | 2 | Text değeri (agent.md, madde 5). |

### Bitti kontrolü

Agent bu Noul cümlelerini tek istekte, aynı state'e karşı paralel sorar. Her biri 0..1 arası bir değer döner:

1. Toolbar'da bir Select tool'u var.
2. Toolbar'da bir Add thing tool'u var.
3. Toolbar'da her zaman tek bir tool seçili.
4. Workspace pointer'ın olduğu yere doğru zoom yapıyor.
5. Workspace pan yapıyor.
6. Add tool'uyla sürüklemek `$document`'e yeni bir node ekliyor.
7. Bir node'a tıklamak onu seçiyor.
8. Boş alanda sürüklemek marquee ile seçim yapıyor.
9. Seçili node'lar sürüklenerek taşınıyor.
10. Seçili bir node handle'larından resize ediliyor.
11. Delete seçili node'ları siliyor.
12. cmd+Z son değişikliği geri alıyor.

Aynı istekte bir Score sorusu da sorulur. Rubric:

| Kriter | Soru |
|---|---|
| Kapsam | İstekteki her davranış tasarımda var mı? |
| Değerler | Renkler ve ölçüler variable'dan ya da ölçekten mi geliyor? |
| Adlar | Thing ve state adları anlaşılır mı? |
| Erişilebilirlik | Toolbar'ın role'ü, button'ların label'ı var mı? |

Bütün Noul değerleri ve Score eşiğin üstündeyse (örneğin 0.9) agent `done` seçer. Değilse en düşük cümle bir sonraki adımın bağlamına girer ve döngü sürer. Jev davranışı belgeyi okuyarak değerlendirir. Kesin doğrulama engine'dedir: checker hatasız olmalı ve Core ilkeleri madde 10'daki headless senaryolar geçmeli.

### Zorlanılan yerler

1. **Template kapsamı.** language.md'ye göre template dışarıdaki `$` değerlerini göremez; engine de bunları template içinde seçenek olarak sunmaz. Sample'da node-view'un press handler'ı `$tool`, `$selection` ve `$moving`'i okuyor. Varsayım: template `emit press` yapar, handler world'deki instance'ın `events.on.press`'ine taşınır (#83–84). Bu sadece en üstteki node'lar için çalışır: iç içe bir node'un id'sini dışarı taşıyacak event payload'u language.md'de yok.
2. **Eksik ifade türleri.** agent.md madde 3'teki türler bu sample'a yetmez. Eksikler: operatör (`*`, `/`, `+`, `==`, `in`), function çağrısı (`rect`, `uid`, `intersects`, `max`), hesaplanan thing referansı (`@{$nodeId}`), list ve record kurma ve liste filtresi (`where`). Tabloda bunlar `*` işaretli türlerdir; engine'in onları da tür olarak sunduğu varsayıldı (#54, #69, #76, #79–82, #85).
3. **Düz yazı logic.** Delete, node ekleme, taşıma, marquee ve resize satırları sample'da düz yazı. `data.tree`, `data.path` ve `logic.functions` function'larının adları ve imzaları hiçbir dokümanda yok. Agent'ın bunları seçebilmesi için `data.schema`'da typed tanımlı oldukları varsayıldı.
4. **Adlar.** language.md'de thing'in adı `thing <ad>` satırındadır; burada `identity.name` ile verildiği varsayıldı. Yeni adlar (thing, state, parameter, item, custom event, union üyesi) sonlu bir kümeden gelmez; text model'den geldiği varsayıldı. agent.md text model'i sadece text değerleri için anıyor. Burada 28 çağrının 26'sı ad.
5. **Ham değerler.** Sample sayıları ve renkleri ham yazıyor. Her sayının package'ta bir ölçek adımı, her rengin bir color variable'ı olduğu varsayıldı (Bağlam). Bu, agent.md'deki "Token'ı olmayan değerler" açık noktasına bağlıdır. Zoom sınırları ve çarpanı (`0.1`, `8`, `1.25`) tasarım ölçüsü değil, yine de bir number ölçeği gerektiriyor.
6. **Type'lar ve package dosyaları.** Sample `$tool`'u text (`"select"`) yazıyor; seçenek sunulabilsin diye `select | add` union'ı olarak kuruldu. `$document`'in ve node'un şekli tanımsız (`{ node: object }`); `types.dsn`'de `Document` ve `Node`, geometry type'ı olarak `rect` ve `point` olduğu varsayıldı. agent.md'nin komutları thing'ler içindir; `types.dsn`'i, `variables/`'ı ve `assets/`'i düzenleyen komut yok. Bu yüzden bunlar ve `button` template'i hazır varsayıldı (#1). `$start` ve `$m0` logic'te yazılıyor ama bildirilmemiş; engine sadece bildirilmiş state'leri hedef olarak sunduğu için agent onları önce bildirdi (#22).
7. **Leaf olmayan değerler ve record alanları.** Sample bazı değerleri bir grubun tamamına ya da alan adı olmadan yazıyor: `geometry: $draft`, `geometry: $marquee`, `geometry: @{nodeId}…`, `geometry.position: { absolute, fill }`. Komutun path'i her zaman bir leaf olduğu için agent bunları leaf'lere böldü (#64, #67, #69, #74). `scroll.zoom`, `scroll.pan` ve `manipulation.selection` gibi record type'lı leaf'lerin alanlarının `data.schema`'da tanımlı olduğu varsayıldı.
8. **Bayat `$draft`.** Pointer hareket etmezse `$draft` bir önceki çizimden kalır ve "100 × 100" koşulu yanlış çalışır. Agent press'e `set $draft = rect($start, $start)` ekledi (#79).
9. **`events.prevent`.** Sample'ın niyeti press'in workspace'e ulaşmaması; language.md'de bunun karşılığı `stop`. Agent `stop`'u seçti (#83).
10. **Handle'lar.** Sample handle'ların konumunu vermiyor. Ayrıca handle'a basmak workspace'e yükselir ve selection'ı temizler. Sample'a sadık bir kurulumda ikisi de eksik kalır; Bitti kontrolündeki 10. cümle bunu yakalar.
