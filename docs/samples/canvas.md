# Sample: Canvas

Figma'daki gibi sonsuz bir canvas. Trackpad, mouse wheel ve klavyeyle zoom ve pan yapılır. Toolbar'da iki tool var: **Select** ve **Add thing**. Son kullanıcı runtime'da canvas'a thing ekler; onları seçer, taşır, resize eder, siler ve undo yapar. Canvas, çizdiği thing'leri package formatındaki data'dan üretir; Desen Editor'ün canvas'ıyla aynı yapıdadır.

Kod Desen language 1'dir ve canonical formatter'ın yazdığı biçimdedir ([language.md](../language.md), [language/](../language/01-syntax.md)). Package'ın dosyaları:

| Dosya | İçerik |
|---|---|
| `screens/canvas.dsn` | entry screen: toolbar, workspace (viewport), `world`, overlay ve bütün davranış |
| `templates/node-view.dsn` | bir node'u ve children'ını data'dan çizen recursive template |
| `types.dsn` | son kullanıcının belgesi: `Document` ve recursive `Node` |
| `package.dsn` | manifest |
| `templates/button.dsn`, `variables/color.dsn` | [button](button.md) sample'ının dosyaları, değişmeden |

Gösterilmeyen üç vector asset'i gerekir: `assets/vectors/cursor.svg`, `square.svg` ve button'ın `spinner.svg`'si. Canvas `state.mode` yazmaz; `color` collection'ının ilk mode'u (`light`) geçerlidir. Canvas'ın kendi renkleri ve ölçüleri literal'dir; package onlar için token tanımlamaz.

## `screens/canvas.dsn`

```
thing canvas
  layout.flow: vertical
  // Backspace (the delete key on Apple keyboards) and Delete remove the selected nodes with their subtrees
  interaction.keyboard.shortcut("Backspace"): [
    set $document = tree-filter($document, $n -> $n.id not in $selection),
    set $selection = [],
  ]
  interaction.keyboard.shortcut("Delete"): [
    set $document = tree-filter($document, $n -> $n.id not in $selection),
    set $selection = [],
  ]
  interaction.keyboard.shortcut("Escape"): set $selection = []
  // the zoom leaf clamps the value to its limits and keeps the viewport's center fixed
  interaction.keyboard.shortcut("mod+-"): set $zoom = $zoom / 1.25
  interaction.keyboard.shortcut("mod+0"): set $zoom = 1
  interaction.keyboard.shortcut("mod+="): set $zoom = $zoom * 1.25
  interaction.keyboard.shortcut("r"): set $tool = "add"
  interaction.keyboard.shortcut("v"): set $tool = "select"
  // $document holds the nodes the end user creates; $selection holds their ids
  state.local: { $tool: text? = "select", $document: Document = { children: [] }, $selection: list<text> = [], $zoom = 1, $drawing = false, $marqueeActive = false, $moving = false, $draft: desen::Rect?, $marquee: desen::Rect?, $start: desen::Point = point(0, 0), $m0: desen::Point = point(0, 0) }
  state.persistence: { $document key "document" }
  // undo and redo; mod+z and mod+shift+z come with it
  state.history: { $document }

  thing toolbar
    layout.flow: horizontal
    layout.distribution.gap: 4
    layout.distribution.padding: 8
    manipulation.selection.mode: single
    manipulation.selection.value: $tool
    manipulation.selection.required: true
    accessibility.role: toolbar

    thing select-tool
      content: icon
      icon: cursor
      label: "Select (V)"
      identity.id: "select"
      manipulation.selectable: true
      structure.instance: button

    thing add-tool
      content: icon
      icon: square
      label: "Add thing (R)"
      identity.id: "add"
      manipulation.selectable: true
      structure.instance: button

  // the viewport: a scroller that zooms and pans by itself
  thing workspace
    geometry.size.width: fill
    geometry.size.height: fill
    appearance.fill.color: #F5F5F5
    appearance.clipping: true
    // a press on a node or on a handle stops before it gets here
    interaction.pointer.press: if $tool == "add" then [
      set $drawing = true,
      set $start = event.position(@world),
      set $draft = rect($start, $start),
    ] else [
      if not event.modifiers.shift then set $selection = [],
      set $marqueeActive = true,
      set $m0 = event.position(@overlay),
      set $marquee = rect($m0, $m0),
    ]
    // a press that never passed SLOP adds a 100 × 100 node
    interaction.pointer.release: [
      if $drawing then [
        let $id = uid(),
        add { id: $id, properties: { geometry.position.x: $draft.x, geometry.position.y: $draft.y, geometry.size.width: event.moved ? $draft.width : 100, geometry.size.height: event.moved ? $draft.height : 100, appearance.fill.color: #D9D9D9 }, children: [] } to $document.children,
        set $selection = [$id],
        set $drawing = false,
        set $tool = "select",
      ],
      if $marqueeActive then [
        set $selection = unique($selection + map(filter(tree-flatten($document), $n -> intersects(@{$n.id}.geometry.space.bounds(@overlay), $marquee)), $n -> $n.id)),
        set $marqueeActive = false,
      ],
      set $moving = false,
    ]
    // dragging moves every selected node; each delta is converted to the node's parent space
    interaction.pointer.move: [
      if $drawing then set $draft = rect($start, event.position(@world)),
      if $marqueeActive then set $marquee = rect($m0, event.position(@overlay)),
      if $moving then each $selection as $id do [
        let $node = $document[tree id: $id],
        let $delta = event.delta(@{$id}.parent ?? @world),
        if $node != none then [
          let $x = $node.properties["geometry.position.x"] ?? 0,
          let $y = $node.properties["geometry.position.y"] ?? 0,
          set $document[tree id: $id].properties = merge($node.properties, [], { geometry.position.x: $x + $delta.x, geometry.position.y: $y + $delta.y }),
        ],
      ],
    ]
    interaction.cursor: $tool == "add" ? crosshair : default
    scroll.scrollable: true
    scroll.axis: both
    scroll.zoom.value: $zoom
    scroll.zoom.min: 0.1
    scroll.zoom.max: 8
    scroll.pan.bounds: unbounded
    scroll.pan.drag: [middle, space]
    scroll.virtualization: true

    // the content that pans and zooms
    thing world
      layout.flow: free

      thing node
        node: $child
        pickable: $tool == "select"
        events.on.pick: [
          if event.shift then toggle event.id in $selection else if event.id not in $selection then set $selection = [event.id],
          set $moving = true,
        ]
        structure.instance: node-view
        structure.each: $document.children as $child

      // shown while drawing with the add tool
      thing draft
        existence.visible: $drawing
        geometry.position.x: $draft.x
        geometry.position.y: $draft.y
        geometry.size.width: $draft.width
        geometry.size.height: $draft.height
        appearance.border.width: 1
        appearance.border.color: #0D99FF

    // viewport space: an absolute child of a scroller neither scrolls nor zooms
    thing overlay
      geometry.position: absolute
      geometry.size.width: fill
      geometry.size.height: fill
      layout.flow: free
      interaction.pointer.passthrough: true

      thing selection-frame
        existence.visible: $bounds != none
        geometry.position.x: $bounds.x
        geometry.position.y: $bounds.y
        geometry.size.width: $bounds.width
        geometry.size.height: $bounds.height
        layout.flow: free
        appearance.border.width: 1 / self.responsive.density
        appearance.border.color: #0D99FF
        // presses fall through to the node under the frame
        interaction.pointer.passthrough: true
        state.derived: { $bounds = @{$nodeId}.geometry.space.bounds(@overlay) }
        structure.each: $selection as $nodeId

        thing handle
          geometry.position.x: match $edge { nw | w | sw: -4, n | s: 50% - 4, ne | e | se: 100% - 4 }
          geometry.position.y: match $edge { nw | n | ne: -4, w | e: 50% - 4, sw | s | se: 100% - 4 }
          geometry.size.width: 8
          geometry.size.height: 8
          appearance.fill.color: #FFFFFF
          appearance.border.width: 1 / self.responsive.density
          appearance.border.color: #0D99FF
          // a press on a handle never starts a marquee
          interaction.pointer.press: stop
          // moves this edge of the node by the delta and keeps the node at least 1 × 1
          interaction.pointer.move: if self.interaction.pointer.captured then [
            let $node = $document[tree id: $nodeId],
            let $delta = event.delta(@{$nodeId}.parent ?? @world),
            if $node != none then [
              let $x = $node.properties["geometry.position.x"] ?? 0,
              let $y = $node.properties["geometry.position.y"] ?? 0,
              let $width = $node.properties["geometry.size.width"] ?? 0,
              let $height = $node.properties["geometry.size.height"] ?? 0,
              let $dx = $edge in [nw, w, sw] ? min($delta.x, $width - 1) : 0,
              let $dy = $edge in [nw, n, ne] ? min($delta.y, $height - 1) : 0,
              let $dw = $edge in [ne, e, se] ? max($delta.x, 1 - $width) : -$dx,
              let $dh = $edge in [sw, s, se] ? max($delta.y, 1 - $height) : -$dy,
              set $document[tree id: $nodeId].properties = merge($node.properties, [], { geometry.position.x: $x + $dx, geometry.position.y: $y + $dy, geometry.size.width: $width + $dw, geometry.size.height: $height + $dh }),
            ],
          ]
          interaction.cursor: match $edge { nw | se: resize-diagonal-down, ne | sw: resize-diagonal-up, n | s: resize-vertical, e | w: resize-horizontal }
          structure.each: [nw, n, ne, e, se, s, sw, w] as $edge

      thing marquee
        existence.visible: $marqueeActive
        geometry.position.x: $marquee.x
        geometry.position.y: $marquee.y
        geometry.size.width: $marquee.width
        geometry.size.height: $marquee.height
        appearance.fill.color: #0D99FF1A
        appearance.border.width: 1 / self.responsive.density
        appearance.border.color: #0D99FF
```

- `$tool` `text?`'tir: toolbar'ın `manipulation.selection.value`'su ona iki yönlü bağlıdır ve lvalue'nun type'ı tam olarak `text?` olmalıdır. Button'ların `identity.id`'leri seçimin değerleridir; basılan button'ı engine seçer, button'ların `press`'ine handler gerekmez.
- Zoom ve pan için handler yazılmaz: `workspace` bir scroller'dır. Undo ve redo tuşları için de handler yazılmaz: `state.history` onları getirir.
- `world` zoom'lanan ve pan edilen içeriktir; node'ların konumları onun space'indedir (`@world`). `overlay` scroller'ın `absolute` child'ıdır, kaymaz ve zoom'lanmaz; selection frame'in ve marquee'nin konumları onun space'indedir (`@overlay`).
- Bir node'a ya da handle'a basmak `stop` eder; workspace'in press'i bu yüzden select tool'unda sadece boş alana basınca marquee başlatır.
- Taşıma ve resize node'u `$document[tree id: …]` ile bulur ve property'lerini `merge` ile yazar. Undo sonrası `$selection`'da kalmış bir id'nin node'u yoksa satır hiçbir şey yapmaz; selection frame'i de gizlenir.

## `templates/node-view.dsn`

```
thing node-view
  identity.id: $node.id
  // while pickable, a press picks this node and never reaches the workspace
  interaction.pointer.press: if $pickable then [
    emit pick { id: $node.id, shift: event.modifiers.shift },
    stop,
  ]
  events.custom: [pick: { id: text, shift: boolean }]
  structure.template: true
  structure.parameters: { $node: Node, $pickable: boolean = false }
  structure.example: { node: { id: "example", properties: { geometry.size.width: 100, geometry.size.height: 100, appearance.fill.color: #D9D9D9 }, children: [] } }
  // keys are full ontology paths
  structure.spread: $node.properties

  // structure.recursion, guarded by structure.each
  thing child
    node: $child
    pickable: $pickable
    structure.instance: node-view
    structure.each: $node.children as $child
```

- Template dışarıdaki `$tool`'u ve `$selection`'ı göremez. Host basılabilirliği `pickable` argument'ıyla verir; template seçimi `pick` event'iyle bildirir. İç içe bir node'un `pick`'i de en üstteki instance'a yükselir ve kendi id'sini taşır.
- `identity.id` satırı spread'deki aynı key'i yener.
- Template page'i `structure.example`'daki node'u, 100 × 100'lük gri bir kutuyu çizer.

## `types.dsn`

```
type Document
  children: list<Node>

// a design node; properties are keyed by full ontology paths
type Node key id
  id: text
  properties: map<any>
  children: list<Node>
```

`Node` `key id` ile bildirilir; `structure.each` node'ları bu key'le eşler. Bir `Node` ağacı hem `tree-*` function'larının hem de `[tree id: …]` seçicisinin tree type'ıdır.

## `package.dsn`

```
desen 1

package acme/canvas
  version: "0.0.0"
  engine: "1.0"
  entry: canvas
```

## Core ilkeleri

1. **Coordinate spaces:** Her thing'in local space'inden screen'e kadar olan transform zincirini core tutar. `event.position(…)`, `event.delta(…)`, `geometry.space.convert` ve `geometry.space.bounds` bu zincirle hesaplanır; space argument'ı `world` ya da `viewport` gibi bir symbol veya bir thing (`@world`, `@overlay`) olabilir. `world` space'i en yakın zoom ve pan yapan scroller'ın content space'idir; `world` thing'i onun başında durur. İç içe node'larda delta, node'un parent space'ine çevrilir: `event.delta(@{$id}.parent ?? @world)`.
2. **Data-driven rendering:** `structure.spread` ile her node'un property'leri data'dan gelir; key'ler ontology path'leri olduğu için package formatıyla aynıdır. İç içe node'lar `structure.recursion` ile çizilir. Bu canvas herhangi bir Desen tasarımını çizebilir; Desen Editor'ün canvas'ı da aynı recursive template'le çizer ([08](../language/08-document-editor.md) §9.3).
3. **Built-in zoom ve pan:** `workspace` bir scroller'dır. Pinch ve ctrl ya da cmd ile wheel zoom yapar, merkez pointer'dır (`scroll.zoom.origin`'in default'u). Wheel ve iki parmak pan yapar; space+drag ve orta tuş `scroll.pan.drag` ile açılır. Klavyeyle zoom viewport'un ortasını sabit tutar. `$zoom` `scroll.zoom.value`'ya iki yönlü bağlıdır; engine değeri `min..max`'a clamp eder ve geri yazar.
4. **Pointer capture:** Press alan thing, pointer dışarı çıksa bile release'e kadar move ve release event'lerini alır ve onları ancestor'larına yükseltir. Handle resize'ı `self.interaction.pointer.captured` ile izler.
5. **Drag threshold:** Pointer SLOP'tan (mouse'ta 3 screen px) az hareket ettiyse bu bir click'tir, drag başlamaz. Release'in `event.moved`'ı false'tur ve add tool 100 × 100'lük bir node ekler.
6. **Hit-test:** Event, pointer'ın altındaki en üstteki thing'e gider; transform, clipping ve `interaction.pointer.passthrough` hesaba katılır. Event `stop` edilmedikçe ancestor'lara yükselir.
7. **Keyed identity:** `structure.each` ile üretilen thing'ler item'ın key'ine (`type Node key id`) bağlıdır. Collection değişince var olan thing'ler yeniden yaratılmaz, state'leri kaybolmaz.
8. **Undo:** `state.history` bir kullanıcı eylemini tek adım olarak kaydeder; press'ten release'e bir drag'in tamamı tek adımdır. mod+z ve mod+shift+z `state.history`'nin kendi tuşlarıdır (C19); tasarım onlar için satır yazmaz.
9. **Culling:** `scroll.virtualization` ile viewport'un dışındaki node'lar layout'a ve çizime girmez; mount'lu kalırlar.
10. **Headless test:** Press, drag, release → `$document`'te yeni node var mı; marquee → `$selection` doğru mu; undo → önceki hal geldi mi. Package test dosyaları language 1'in dışındadır; senaryolar kaydedilmiş message stream'ler olarak engine'in Rust test suite'inde oynatılır.

## Renderer ilkeleri

1. **Zoom'da keskinlik:** Vector ve text her zoom seviyesinde yeniden çizilir. Hareket sırasında önceki frame büyütülerek gösterilebilir; hareket bitince keskin çizilir.
2. **Pan'de yeniden kullanım:** Pan'de mevcut pikseller kaydırılır, sadece yeni açılan şerit çizilir.
3. **Overlay viewport space'te:** Selection frame, handle'lar ve marquee zoom'lanmaz. Çizgileri `1 / self.responsive.density` kalınlığındadır, yani 1 device pixel'dir, ve pixel grid'e oturtularak çizilir.
4. **Clipping:** Workspace içeriğini kendi kutusuna clip eder; dışına taşan part'lar hiç çizilmez.
5. **Frame pacing:** Bir frame'de gelen tüm pointer move'ları birleştirilir; cursor değişikliği shell'e bir request'tir.

## Ontology'ye katkısı

`structure` (`template`, `instance`, `parameters`, `example`, `each`, `spread`, `recursion`), `events.custom`, `manipulation.selection`, `interaction.pointer.passthrough`, `interaction.pointer.captured`, `interaction.keyboard.shortcut`, `interaction.keyboard.modifiers`, `interaction.gesture`, `scroll.zoom`, `scroll.pan`, `scroll.virtualization`, `geometry.space.bounds`, `state.history`, `data.tree`, `data.path`, `logic.functions`.

## Agent ile kurulum

Agent bu sample'ı [agent.md](../agent.md)'deki döngüyle kurar: her adımda Jev'e typed sorular sorar, cevapları editor komutlarına çevirir ve hiç Desen kodu yazmaz. Komutlar [08](../language/08-document-editor.md) §8.3'ün komutlarıdır; sonuçları yukarıdaki dosyalardır.

### İstek

> Figma'daki gibi sonsuz bir canvas yap. Üstte Select ve Add thing tool'ları olsun. Add ile sürükleyerek kutu çizeyim; kutuları seçip taşıyayım, köşelerinden boyutlandırayım, silip geri alabileyim. Zoom ve pan da olsun.

### Bağlam

- **İstek:** Kullanıcının cümlesi her adımda Jev'in state'inde aynen durur.
- **Belge:** O anki belge, `data.schema` ile birlikte agent'ın anlayacağı yapıda verilir (agent.md, madde 8). Başlangıçta canvas'ın screen'i yoktur; agent onu `create` ile kurar (#2–5). Her komuttan sonra checker'dan geçmiş hali gelir.
- **Adım bağlamı:** Seçili thing, son komut, bu adımda şimdiye kadar yapılan seçimler (örneğin `interaction` → `keyboard`) ve sorulan sorunun konusu.
- **Seçenekler:** Engine'den gelir: `data.schema` + o anki belge. Yerleştirme için mevcut thing'ler, property için ontology ağacının bir kademesi, değer için type'a uyanlar. Jev sadece bunlardan birini seçer; Choice'un döndürdüğü seçim komutun parametresi olur.
- **Paralel sorular:** Birbirine bağlı olmayan sorular (örneğin bir rect'in 4 leaf'i) tek istekte paralel sorulur. Birbirine bağlı olanlar (alan → grup → leaf) sırayla sorulur.
- **Package varsayımı:** Package'ta `types.dsn`'deki `Document` ve `Node`, [button](button.md) template'i ve `color` collection'ı, `cursor` ve `square` vector'leri hazırdır (#1). Canvas literal değerler kullanır ve package onlar için token tanımlamaz. Token'sız değerler için sunulacak seçenekler açık bir soru olduğundan ([08](../language/08-document-editor.md) §8.6), engine'in sample'ın literal'lerini sunduğu varsayılır: `0.1`, `1`, `1.25`, `4`, `8`, `100`; `#F5F5F5`, `#0D99FF`, `#0D99FF1A`, `#FFFFFF`, `#D9D9D9`.

### Adımlar

**Tablonun okunuşu** (altı sample'da ortak):

- Bir satır bir ya da birkaç atomik sorudur: `→` sırayla, `∥` aynı istekte paralel sorulur; `×n` soru sayısıdır. Choice seçimi, olasılıkları ve confidence'ı döner; tabloda sadece seçim yazılır.
- Tek seçenekli soru Jev'e gitmez; engine seçeneği doğrudan uygular.
- **İşlem:** [08](../language/08-document-editor.md) §8.3'ün komutları (`open`, `select`, `add`, `set`, `remove`, `create`, `rename` …) ve agent protokolünün `done`'ı. Yeni bir template ya da screen `create` ile kendi dosyası ve page'iyle doğar; bir page `open` ile açılır.
- **Yerleştirme:** `area(page)` (page root'unun son child'ı), `inside(x)`, `before(x)`, `after(x)`. `add` yeni thing'i `thing-<n>` adıyla doğurur ve seçili yapar; anlamlı adı `rename` verir. `set` seçili thing'e uygulanır. Aynı adı taşıyan thing'ler seçeneklerde parent'larıyla ayrılır: `world/node`.
- **Property:** alan → grup → leaf; grubu olmayan alanda alan → leaf. Komutun path'i bir satırda durabilen bir entry'dir: leaf, shorthand'li group, alias, mode group, handler ya da declaration ([schema/00](../language/schema/00-model.md) §15.7). language.md'deki `geometry.size.min.height` gibi, `min` ve `max`'ın alanları da path olarak seçilir. Type'ı record olan bir leaf'in değeri tek bir record olarak kurulur. Instance'ta alan listesinde `arguments` da vardır; seçilince template'in parameter'ları sunulur.
- **Değer:** önce türü, sonra parçaları seçilir. [08](../language/08-document-editor.md) §8.6'nın türleri: `constant`, `design variable`, `state or parameter`, `runtime value`, `thing reference`, `operator`, `function`, `condition`, `match`, `text template`, `new list`, `new record`, action slot'larında `action`.
- **Değişken uzunluk:** declaration entry'leri, list item'ları, record alanları, `match` kolları ve operand'lar tek tek eklenir; her öğeden önce `add …` / `finish` Choice'u sorulur. Bir `match` kolunun deseni bir ya da birkaç üyedir (`nw | w | sw`); `finish` ancak değer tamamlanabiliyorsa, yani kollar bütün üyeleri kapsıyorsa sunulur (08 §8.6). Declaration record'u (`state.local`, `state.derived`, `structure.parameters`) `finish`'te tek bir `set` ile yazılır; önceki entry'ler sonrakilerin ifadelerinde seçenek olur.
- **Metin:** text bir değerin seçenekleri `generate with text model` ve belgedeki mevcut metinlerdir. Metin belgede varsa (bir ad ya da label) Choice ile seçilir, text model çağrılmaz.
- **Komut sütunu:** değerler okunsun diye [language.md](../language.md) yazımıyla gösterilir. Agent bunları yazmaz; engine seçimlerden kurar. Renkler ve sayılar Bağlam'daki literal'lerdir. Her komuttan sonra checker çalışır.

Bu tabloya özel:
- Bir adın seçenekleri engine'in önerisi ve text model'dir (08 §8.5). Anlamlı her ad text model'den gelir; bir adın belgede başka bir şeyin adı olarak geçmesi onu seçenek yapmaz.
- Shorthand'i olmayan bir group'un leaf'leri ayrı ayrı `set` edilir (#40, #51, #52).

İlk thing (`canvas`) tam ayrıntıyla (#1–36), gerisi gruplanarak. "#N gibi" aynı soru zincirini gösterir.

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| 1 | Package hazır mı? (Noul) | `The package defines every type, asset and template this request needs.` | ≈ 1 | — |
| 2 | Hangi işlem? (Choice) | `open`, `select`, `add`, `set`, `remove`, `create`, `rename`, …, `done` | `create` | — |
| 3 | Ne yaratılsın? (Choice) | `screen`, `template`, `type`, `contract-type`, `data-member`, `action-member`, `collection` | `screen` | — |
| 4 | Ad nereden? (Choice) → screen adı (text model) | `screen-1` (engine), `generate with text model` | `generate with text model` → `canvas` | `create(screen, canvas, none)` |
| 5 | Hangi page? (Choice) → Hangi node? (Choice) | `button`, `canvas`; `canvas` (canvas), `Document`, `Node`, `color` collection, manifest, `none` | `canvas`, `canvas` | `open(canvas)`, `select(canvas)` |
| 6 | Hangi işlem? (Choice) | same as #2 | `set` | — |
| 7 | Hangi alan? (Choice) | 23 domains: `identity`, `existence`, `geometry`, `layout`, …, `structure` | `layout` | — |
| 8 | Hangi property? (Choice) | `flow`, `direction`, `distribution`, `child` | `flow` | — |
| 9 | Hangi değer? (Choice) | `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free` | `vertical` | `set(layout.flow, vertical)` |
| 10 | Hangi işlem? (Choice) | same as #2 | `set` | — |
| 11 | Hangi alan? (Choice) | 23 domains | `state` | — |
| 12 | Hangi property? (Choice) | `local`, `derived`, `persistence`, `history`, `mode` | `local` | — |
| 13 | Sonraki entry? (Choice) → state adı (text model) | `add entry`, `finish` | `add entry` → `tool` | — |
| 14 | Type? (Choice) | `boolean`, `number`, `text`, `list`, `map`, `record`, `new symbol union`, types in `types.dsn`, `desen::` types | `text` | — |
| 15 | `none` alabilir mi? (Choice) | `required`, `or none` | `or none` | — |
| 16 | Default? (Choice) → metin (text model) | `generate with text model`, `no default` | `generate with text model` → `"select"` | — |
| 17 | #13–16 zinciri: `$document` | type: `Document`, `required`; default: `new record` → `children: []` | `Document = { children: [] }` | — |
| 18 | aynı: `$selection` | type: `list` → `text`, `required`; default: `[]` | `list<text> = []` | — |
| 19 | aynı: `$zoom` | type: `number`, `required`; default: literal numbers | `number = 1` | — |
| 20 | aynı ×3: `$drawing`, `$marqueeActive`, `$moving` | type: `boolean`, `required`; default: `true`, `false` | `boolean = false` | — |
| 21 | aynı ×2: `$draft`, `$marquee` | type: `desen::Rect`, `or none`; default: `no default` | `desen::Rect?` | — |
| 22 | aynı ×2: `$start`, `$m0`; sonra Sonraki entry? (Choice) | type: `desen::Point`, `required`; default: `function` → `point` → `0`, `0`; `add entry`, `finish` | `desen::Point = point(0, 0)`; `finish` | `set(state.local, { $tool: text? = "select", $document: Document = { children: [] }, $selection: list<text> = [], $zoom = 1, $drawing = false, $marqueeActive = false, $moving = false, $draft: desen::Rect?, $marquee: desen::Rect?, $start: desen::Point = point(0, 0), $m0: desen::Point = point(0, 0) })`; literal default'un type'ına eşit entry type'ı yazılmaz (08 §8.10) |
| 23 | Hangi işlem → alan → property (Choice ×3) | same as #10–12 | `set`, `state`, `persistence` | — |
| 24 | Hangi state? → key (Choice ×2) | 11 states; key: engine's proposal `"document"` | `$document`, `"document"` | `set(state.persistence, { $document key "document" })` |
| 25 | #23–24 gibi: `history`, key yok | 11 states | `$document` | `set(state.history, { $document })` |
| 26 | Hangi işlem? (Choice) | same as #2 | `set` | — |
| 27 | Hangi alan? (Choice) | 23 domains | `interaction` | — |
| 28 | Hangi grup? (Choice) | `pointer`, `gesture`, `keyboard`, `focus`, `cursor` | `keyboard` | — |
| 29 | Hangi property? (Choice) | event leaves: `key`, `shortcut`, `composition` | `shortcut` | — |
| 30 | Modifier? (Choice) | `none`, `mod`, `shift`, `alt`, `ctrl`, `cmd`, `mod+shift`, … | `none` | — |
| 31 | Tuş? (Choice) | `a`–`z`, `0`–`9`, `=`, `-`, `Escape`, `Delete`, `Backspace`, … | `v` | — |
| 32 | Değerin türü? (Choice, event'e uyanlar) | `action`, `action list` | `action` | — |
| 33 | Hangi action? (Choice) | the 25 action words and `prevent`, `stop`, `close`: `set`, `let`, `toggle`, …, `emit`, `stop`, `if`, `each`, … | `set` | — |
| 34 | Hedef? (Choice) | 11 states | `$tool` | — |
| 35 | Değerin türü? (Choice) | `constant`, `state or parameter`, `condition`, `match`, `operator`, `function` | `constant` | — |
| 36 | Hangi değer? (Choice) | `generate with text model`, existing texts: `"select"`, `"document"` | `"select"` | `set(interaction.keyboard.shortcut("v"), set $tool = "select")` |
| 37 | Yeni thing: Hangi işlem? → Nereye? (Choice ×2), sonra Hangi işlem? → ad (text model) | `add`; `area(canvas)`, `inside(canvas)`; `rename` | `add`, `inside(canvas)`; `rename`, `toolbar` | `add(inside(canvas))`, `rename(thing-1, toolbar)` |
| 38 | `layout.flow` (#6–9 gibi) | `horizontal`, `vertical`, … | `horizontal` | `set(layout.flow, horizontal)` |
| 39 | ×2 Hangi işlem → alan → grup → property → değerin türü → değer (Choice ×6) | properties: `gap`, `padding`, `alignment`, `justification`, `distribution`; kinds: `constant`, `state or parameter`, …; literal lengths `4`, `8` | `4`, `8` | `set(layout.distribution.gap, 4)`, `set(layout.distribution.padding, 8)` |
| 40 | ×3 Alan → grup → property → değer (Choice) | `mode`, `value`, `values`, `required`, `follows-focus`; mode: `single`, `multiple`; value: `lvalue text?`: `$tool`; `true`, `false` | `single`, `$tool`, `true` | `set(manipulation.selection.mode, single)`, `set(manipulation.selection.value, $tool)`, `set(manipulation.selection.required, true)` |
| 41 | `accessibility.role` (Choice ×3) | role union: `button`, `toolbar`, `tab`, `menu`, … | `toolbar` | `set(accessibility.role, toolbar)` |
| 42 | ×2 Yeni thing (#37 gibi) | `inside(toolbar)`; second: `after(select-tool)` | `inside(toolbar)`, `select-tool`; `after(select-tool)`, `add-tool` | `add(inside(toolbar))`, `rename(thing-1, select-tool)`, `add(after(select-tool))`, `rename(thing-1, add-tool)` |
| 43 | ×2 Alan → property → template (Choice ×3) | templates in package: `button`, … | `button` | `set(structure.instance, button)` |
| 44 | ×2 `identity.id`: Hangi değer? (Choice), gerekirse text model; sonra `manipulation.selectable` | `generate with text model`, existing texts: `"select"`, `"document"`, …; `true`, `false` | `"select"`; `"add"` (text model); `true` | `set(identity.id, "select")`, `set(identity.id, "add")`, `set(manipulation.selectable, true)` ×2 |
| 45 | ×2 Alan (`arguments`) → argument → değer (Choice ×3) | `size`, `label`, `icon`, `variant`, `content`, `loading`, `enabled`; content: `label`, `icon-label`, `label-icon`, `icon`; icon: vectors in package | `content: icon`; `icon: cursor`, `icon: square` | `set(content, icon)`, `set(icon, cursor)`, `set(icon, square)` |
| 46 | ×2 `label`: Hangi değer? (Choice), sonra text model | `generate with text model`, texts in the document | `"Select (V)"`, `"Add thing (R)"` | `set(label, "Select (V)")`, `set(label, "Add thing (R)")` |
| 47 | Yeni thing (#37 gibi) | `area(canvas)`, `inside(canvas)`, `inside(toolbar)`, …, `after(toolbar)` | `after(toolbar)`, `workspace` | `add(after(toolbar))`, `rename(thing-1, workspace)` |
| 48 | ×2 Alan → grup → property → değer | `fill`, `fit`, literal lengths | `fill` | `set(geometry.size.width, fill)`, `set(geometry.size.height, fill)` |
| 49 | Alan → grup → property → değerin türü → değer | `constant`, `design variable`, …; literal colors; the `color` tokens | `constant` → `#F5F5F5` | `set(appearance.fill.color, #F5F5F5)` |
| 50 | `appearance.clipping` | `true`, `false` | `true` | `set(appearance.clipping, true)` |
| 51 | `scroll.scrollable`, `scroll.axis`, sonra `scroll.zoom`'un leaf'leri (Choice) | `true`, `false`; `horizontal`, `vertical`, `both`; value: `lvalue number`: number states; min, max: literal numbers; origin: `pointer`, `center` | `true`, `both`, `$zoom`, `0.1`, `8`; origin default'unda kalır | `set(scroll.scrollable, true)`, `set(scroll.axis, both)`, `set(scroll.zoom.value, $zoom)`, `set(scroll.zoom.min, 0.1)`, `set(scroll.zoom.max, 8)` |
| 52 | `scroll.pan`'ın leaf'leri, `scroll.virtualization` | bounds: `content`, `unbounded`; drag: `new list` of `primary`, `middle`, `space`; `true`, `false` | `unbounded`, `[middle, space]`, `true` | `set(scroll.pan.bounds, unbounded)`, `set(scroll.pan.drag, [middle, space])`, `set(scroll.virtualization, true)` |
| 53 | `interaction.cursor`: Değerin türü? (Choice) | `constant`, `state or parameter`, `condition`, `match`, `operator` | `condition` | — |
| 54 | Koşul: tür → operatör → sol → sağ (Choice ×4) | kinds: `state or parameter`, `runtime value`, `operator`; `==`, `!=`, `in`, …; left: states; right: existing texts `"select"`, `"add"`, … | `operator` → `==` → `$tool` → `"add"` | — |
| 55 | ×2 Dal değeri? (Choice) | cursor union: `default`, `pointer`, `crosshair`, `i-beam`, `grab`, `resize-horizontal`, … | `crosshair`, `default` | `set(interaction.cursor, $tool == "add" ? crosshair : default)` |
| 56 | Yeni thing (#37 gibi), sonra `layout.flow` (#6–9 gibi) | `inside(workspace)`; flow alternatives | `inside(workspace)`, `world`, `free` | `add(inside(workspace))`, `rename(thing-1, world)`, `set(layout.flow, free)` |
| 57 | Yeni template (#2–5 gibi) | `template`; `template-1`, `generate with text model`; pages `button`, `canvas`, `node-view` | `template`, `node-view`, `node-view` | `create(template, node-view, none)` (`structure.template: true` ile), `open(node-view)`, `select(node-view)` |
| 58 | `structure.parameters`: ×2 Sonraki entry? → ad (text model) → type → default (Choice), sonra `finish` | `add entry`, `finish`; types: `boolean`, …, `Node`; defaults: `true`, `false`, `no default` | `node: Node`; `pickable: boolean = false` | `set(structure.parameters, { $node: Node, $pickable: boolean = false })` |
| 59 | ×2 Değerin türü `state or parameter` → field; sonra `structure.example`: `new record` → `node` → `Node` alanları | `$node.id`, `$node.properties`, `$node.children`; example: `id` (text model), `properties` (`new record`, keys from the property tree), `children` | `$node.id`, `$node.properties`; `{ node: { id: "example", properties: { geometry.size.width: 100, geometry.size.height: 100, appearance.fill.color: #D9D9D9 }, children: [] } }` | `set(identity.id, $node.id)`, `set(structure.spread, $node.properties)`, `set(structure.example, { node: { … } })` |
| 60 | Child: Nereye → template → collection → item adı (text model) → argument'lar → ad (text model) | `inside(node-view)`; `button`, `node-view` (itself: recursion); `$node.children`; `node`, `pickable` | `node-view`, `$node.children as $child`, `node: $child`, `pickable: $pickable`, `child` | `add(inside(node-view))`, `set(structure.instance, node-view)`, `set(structure.each, $node.children as $child)`, `set(node, $child)`, `set(pickable, $pickable)`, `rename(thing-1, child)` |
| 61 | #60 gibi, `canvas` page'inde world'de | pages; `inside(world)`; `$document.children`; `pickable`: `condition` | `$document.children as $child`, `node: $child`, `pickable: $tool == "select"`, `node` | `open(canvas)`, `add(inside(world))`, `set(structure.instance, node-view)`, `set(structure.each, $document.children as $child)`, `set(node, $child)`, `set(pickable, $tool == "select")`, `rename(thing-1, node)` |
| 62 | Yeni thing (#37 gibi) | `inside(world)`, `after(node)` | `after(node)`, `draft` | `add(after(node))`, `rename(thing-1, draft)` |
| 63 | Değerin türü → değer | `constant`, `state or parameter`, `condition`, …; boolean states | `state or parameter` → `$drawing` | `set(existence.visible, $drawing)` |
| 64 | ×4 leaf ← state field (paralel) | `geometry.position.x`, `.y`, `geometry.size.width`, `.height`; fields of `desen::Rect` | `$draft.x`, `$draft.y`, `$draft.width`, `$draft.height` | `set(geometry.position.x, $draft.x)` ×4 |
| 65 | ×2 border (#48–49 gibi) | literal lengths; literal colors | `1`, `#0D99FF` | `set(appearance.border.width, 1)`, `set(appearance.border.color, #0D99FF)` |
| 66 | Yeni thing (#37 gibi) | `inside(workspace)`, `after(world)` | `after(world)`, `overlay` | `add(after(world))`, `rename(thing-1, overlay)` |
| 67 | ×5 Alan → grup → property → değer | position modes: `relative`, `absolute`, `fixed`, `sticky`; size: `fill`, `fit`, literal lengths; flow alternatives; `true`, `false` | `absolute`, `fill`, `fill`, `free`, `true` | `set(geometry.position, absolute)`, `set(geometry.size.width, fill)`, `set(geometry.size.height, fill)`, `set(layout.flow, free)`, `set(interaction.pointer.passthrough, true)` |
| 68 | Yeni thing (#37 gibi) + collection → item adı (text model) | `inside(overlay)`; list states: `$selection`, `$document.children` | `selection-frame`, `$selection as $nodeId` | `add(inside(overlay))`, `rename(thing-1, selection-frame)`, `set(structure.each, $selection as $nodeId)` |
| 69 | `state.derived`: ad (text model) → `runtime value`: thing → capability → space; sonra `existence.visible` ve ×4 leaf ← `$bounds` | `thing reference` → `@{…}` → `$nodeId`; `geometry.space.bounds`, …; spaces: `screen`, `viewport`, `world`, `local`, things | `$bounds = @{$nodeId}.geometry.space.bounds(@overlay)`; `$bounds != none`; `$bounds.x`, … | `set(state.derived, { $bounds = @{$nodeId}.geometry.space.bounds(@overlay) })`, `set(existence.visible, $bounds != none)`, `set(geometry.position.x, $bounds.x)` ×4 |
| 70 | ×2 border, sonra `layout.flow` ve passthrough (#67 gibi) | `operator` → `/` → `1`, `runtime value` → `responsive.density`; literal colors | `1 / self.responsive.density`, `#0D99FF`, `free`, `true` | `set(appearance.border.width, 1 / self.responsive.density)`, `set(appearance.border.color, #0D99FF)`, `set(layout.flow, free)`, `set(interaction.pointer.passthrough, true)` |
| 71 | Yeni thing (#37 gibi) + `new list` → üyeler (text model: yeni symbol'ler) → item adı (text model) | `inside(selection-frame)` | `handle`, `[nw, n, ne, e, se, s, sw, w] as $edge` | `add(inside(selection-frame))`, `rename(thing-1, handle)`, `set(structure.each, [nw, n, ne, e, se, s, sw, w] as $edge)` |
| 72 | ×2 konum: `match` → konu → kollar; ×5 size, fill, border | members of `$edge`; literal lengths `-4`, `50% - 4`, `100% - 4`, `8`; literal colors | `match $edge { nw \| w \| sw: -4, n \| s: 50% - 4, ne \| e \| se: 100% - 4 }` ve `.y` için eşi; `8`, `8`, `#FFFFFF`, `1 / self.responsive.density`, `#0D99FF` | `set(geometry.position.x, match $edge { … })`, `set(geometry.position.y, match $edge { … })`, `set(geometry.size.width, 8)`, `set(geometry.size.height, 8)`, `set(appearance.fill.color, #FFFFFF)`, border ×2 |
| 73 | `interaction.cursor`: `match` → konu → kollar | cursor union; members of `$edge` | `match $edge { nw \| se: resize-diagonal-down, ne \| sw: resize-diagonal-up, n \| s: resize-vertical, e \| w: resize-horizontal }` | `set(interaction.cursor, match $edge { … })` |
| 74 | Yeni thing (#37 gibi), sonra ×8 #63–65 gibi | `inside(overlay)`, `after(selection-frame)` | `marquee`, `$marqueeActive`, `$marquee.x`, …, `#0D99FF1A`, `1 / self.responsive.density`, `#0D99FF` | `add(after(selection-frame))`, `rename(thing-1, marquee)`, `set(existence.visible, $marqueeActive)`, geometry ×4, `set(appearance.fill.color, #0D99FF1A)`, border ×2 |
| 75 | Hangi thing? (Choice), sonra ×3 #26–36 gibi | things | `canvas`; `r`, `Escape`, `mod+0` | `select(canvas)`, `set(interaction.keyboard.shortcut("r"), set $tool = "add")`, `set(interaction.keyboard.shortcut("Escape"), set $selection = [])`, `set(interaction.keyboard.shortcut("mod+0"), set $zoom = 1)` |
| 76 | ×2 #26–34 gibi, sonra Değerin türü `operator` → operatör → operand | `+`, `-`, `*`, `/`; literal numbers | `$zoom * 1.25`, `$zoom / 1.25` | `set(interaction.keyboard.shortcut("mod+="), set $zoom = $zoom * 1.25)`, `set(interaction.keyboard.shortcut("mod+-"), set $zoom = $zoom / 1.25)` |
| 77 | Undo ve redo tuşları | — | `state.history` mod+z ve mod+shift+z'yi kendisi getirir (C19); komut yok | — |
| 78 | ×2 #26–32 gibi, `action list`: `set` ← `function` `tree-filter` (lambda ile) + `set` | 28 actions; functions: `tree-filter`, `tree-flatten`, …; `Backspace`, `Delete` | `[set $document = tree-filter($document, $n -> $n.id not in $selection), set $selection = []]` | `set(interaction.keyboard.shortcut("Backspace"), […])`, `set(interaction.keyboard.shortcut("Delete"), […])` |
| 79 | Hangi thing?, sonra `interaction.pointer.press`: `if` → iki dal | things; `$tool`, existing texts; `event` fields: `position`, `modifiers`; things `@world`, `@overlay` | `workspace`; `if $tool == "add" then [set $drawing = true, set $start = event.position(@world), set $draft = rect($start, $start)] else [if not event.modifiers.shift then set $selection = [], set $marqueeActive = true, set $m0 = event.position(@overlay), set $marquee = rect($m0, $m0)]` | `select(workspace)`, `set(interaction.pointer.press, if $tool == "add" then […] else […])` |
| 80 | `interaction.pointer.move`: 3 `if` (node'ların move'u da buraya yükselir) | boolean states; functions `rect`, `merge`; `event.position(…)`, `event.delta(…)`; `@{$id}`, `.parent`, `@world`; selector `$document[tree id: …]` | `if $drawing then set $draft = rect($start, event.position(@world))`, `if $marqueeActive then set $marquee = rect($m0, event.position(@overlay))`, `if $moving then each $selection as $id do […]` (the node's position moves by `event.delta(@{$id}.parent ?? @world)` via `merge`) | `set(interaction.pointer.move, [if …, if …, if …])` |
| 81 | `interaction.pointer.release`: 2 `if` + `set` | 28 actions; functions: `uid`, `unique`, `map`, `filter`, `tree-flatten`, `intersects` | `if $drawing then [let $id = uid(), add <node> to $document.children, set $selection = [$id], set $drawing = false, set $tool = "select"]`, `if $marqueeActive then [set $selection = unique($selection + map(filter(tree-flatten($document), $n -> intersects(@{$n.id}.geometry.space.bounds(@overlay), $marquee)), $n -> $n.id)), set $marqueeActive = false]`, `set $moving = false` | `set(interaction.pointer.release, [if …, if …, set $moving = false])` |
| 82 | `<node>`: `new record` → `Node` field'ları, sonra ×5 `properties` key'i: ontology ağacı (#7–8 gibi) → değer | fields of `Node`: `id`, `properties`, `children`; keys from the property tree; `event.moved` | `id: $id`, `children: []`, `geometry.position.x: $draft.x`, `geometry.position.y: $draft.y`, `geometry.size.width: event.moved ? $draft.width : 100`, `geometry.size.height: event.moved ? $draft.height : 100`, `appearance.fill.color: #D9D9D9` | part of #81 |
| 83 | Hangi page?, sonra `events.custom` (event adı ve payload alanları text model), sonra press → `if` → `action list` | pages; custom events: `pick`; `emit`, `stop`, … | `node-view`; `[pick: { id: text, shift: boolean }]`; `if $pickable then [emit pick { id: $node.id, shift: event.modifiers.shift }, stop]` | `open(node-view)`, `select(node-view)`, `set(events.custom, [pick: { id: text, shift: boolean }])`, `set(interaction.pointer.press, if $pickable then [emit pick { … }, stop])` |
| 84 | Hangi page?, Hangi thing? (Layers panel'den; `$document` boşken canvas'ta kopyası yok), sonra `events.on.pick`: `action list` | pages; things; `event` fields: `id`, `shift` | `canvas`, `node`; `[if event.shift then toggle event.id in $selection else if event.id not in $selection then set $selection = [event.id], set $moving = true]` | `open(canvas)`, `select(node)`, `set(events.on.pick, […])` |
| 85 | Hangi thing?, sonra `interaction.pointer.press` → `stop`; `interaction.pointer.move`: `if` → `runtime value` koşulu → `let`'li bir `action list` | things; `self.interaction.pointer.captured`; members of `$edge`; functions `min`, `max`, `merge` | `handle`; `stop`; `if self.interaction.pointer.captured then [let $node = $document[tree id: $nodeId], let $delta = event.delta(@{$nodeId}.parent ?? @world), if $node != none then […]]` (moves that edge of the node by `$delta`, at least `1` × `1`) | `select(handle)`, `set(interaction.pointer.press, stop)`, `set(interaction.pointer.move, if self.interaction.pointer.captured then […])` |
| 86 | Bitti mi? (Noul ×12 ∥ Score) | — | all above the threshold | — |
| 87 | Hangi işlem? (Choice) | same as #2 | `done` | — |

`structure.each`'in key'i sorulmaz; core `Node`'un `key id`'sini kullanır (Core ilkeleri, madde 7).

### Text model çağrıları

Jev sadece var olan seçenekler arasından seçer; yeni bir ad ya da metin seçeneklerin içinde yoktur.

| Değer | Adet | Neden |
|---|---|---|
| Page ve thing adları: `canvas`, `toolbar`, `select-tool`, `add-tool`, `workspace`, `world`, `node-view`, `child`, `node`, `draft`, `overlay`, `selection-frame`, `handle`, `marquee` | 14 | Yeni ad (#4, #37, #42, #47, #56, #57, #60–62, #66, #68, #71, #74). `draft` ve `marquee`'nin state adı olarak belgede geçmesi onları seçenek yapmaz ([08](../language/08-document-editor.md) §8.5). |
| State adları: `tool`, `document`, `selection`, `zoom`, `drawing`, `marqueeActive`, `moving`, `draft`, `marquee`, `start`, `m0`, `bounds` | 12 | Yeni ad (#13–22, #69). |
| Parameter adları: `node`, `pickable` | 2 | Yeni ad (#58). |
| `structure.each` item adları: `child` ×2, `nodeId`, `edge` | 4 | Yeni ad (#60, #61, #68, #71). |
| Handler değerlerindeki local, item ve lambda adları | 5 | Değer başına bir çağrı: `n` (#78 ×2); `id`, `n` (#81); `id`, `node`, `delta`, `x`, `y` (#80); `node`, `delta`, `x`, `y`, `width`, `height`, `dx`, `dy`, `dw`, `dh` (#85). |
| Kenar symbol'leri: `nw`, `n`, `ne`, `e`, `se`, `s`, `sw`, `w` | 1 | Yeni symbol'ler (#71). |
| Custom event: `pick`; payload alanları `id`, `shift` | 2 | Yeni ad ve yeni alan adları (#83). |
| Metin değerleri: `"select"`, `"add"`, `"example"` | 3 | `$tool`'un ve tool id'lerinin değerleri, örnek node'un id'si (#16, #44, #59). Sonraki kullanımları mevcut metinlerden seçilir. |
| Button label'ları: `"Select (V)"`, `"Add thing (R)"` | 2 | Text değeri (agent.md, madde 5). |
| **Toplam** | **45** | |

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
12. mod+z son değişikliği geri alıyor.

Aynı istekte bir Score sorusu da sorulur. Rubric:

| Kriter | Soru |
|---|---|
| Kapsam | İstekteki her davranış tasarımda var mı? |
| Değerler | Aynı rolü taşıyan renkler ve ölçüler aynı değeri mi kullanıyor? |
| Adlar | Thing ve state adları anlaşılır mı? |
| Erişilebilirlik | Toolbar'ın role'ü, button'ların label'ı var mı? |

Bütün Noul değerleri ve Score eşiğin üstündeyse (örneğin 0.9) agent `done` seçer. Değilse en düşük cümle bir sonraki adımın bağlamına girer ve döngü sürer. Jev davranışı belgeyi okuyarak değerlendirir. Kesin doğrulama engine'dedir: checker hatasız olmalı ve Core ilkeleri madde 10'daki senaryolar engine'in test suite'inde geçmeli.

### Zorlanılan yerler

1. **Template kapsamı.** Template dışarıdaki `$` değerlerini göremez ([03](../language/03-things.md) §2.3). `node-view` bu yüzden `pickable` parameter'ı alır ve seçimi `pick { id, shift }` custom event'iyle bildirir; handler world'deki instance'ın `events.on.pick`'indedir (#83–84). Payload iç içe node'ların id'sini de taşıdığı için seçim her derinlikte çalışır.
2. **İfade türleri.** Operatör, function çağrısı, thing referansı, metin şablonu, list ve record kurma artık agent.md madde 3'te ve 08 §8.6'da birer ifade türüdür; tabloda ayrıca işaretlenmez.
3. **Logic function'ları.** Delete, node ekleme, taşıma, marquee ve resize [05](../language/05-expressions-types-functions.md) §15'in function'larıyla (`tree-filter`, `tree-flatten`, `merge`, `rect`, `point`, `intersects`, `unique`, `uid`, `min`, `max`) ve `[tree id: …]` seçicisiyle yazılır. Agent onları `data.schema`'nın `function` satırlarından seçer.
4. **Adlar.** Thing'in adı `thing <ad>` satırındadır ve `rename` komutuyla verilir; `add` yeni thing'i engine'in adıyla (`thing-1`) doğurur, `create` page'i verilen adla kurar (08 §8.3, §8.7). Yeni adlar (thing, state, parameter, local, item, custom event, symbol) sonlu bir kümeden gelmez; text model'den gelir. agent.md text model'i asıl olarak görünen metinler için anar; burada 45 çağrının 40'ı ad ya da symbol.
5. **Literal değerler.** Sample renkleri ve sayıları literal yazar ve package canvas için token tanımlamaz. Token'ı olmayan bir değer için sunulan seçenekler açık bir sorudur ([agent.md](../agent.md) Açık noktalar, 08 §8.6); tablo onların sample'ın değerlerini içerdiğini varsayar (Bağlam). Zoom sınırları ve çarpanı (`0.1`, `8`, `1.25`) da bu varsayıma girer.
6. **Type'lar ve package dosyaları.** `$tool` `text?`'tir: toolbar'ın `manipulation.selection.value`'su iki yönlüdür ve lvalue'nun type'ı tam olarak `text?` olmalıdır (D2107). Agent bunu bağlamayı yapmadan önce, #15'te seçmek zorundadır; `text` seçseydi #40'ta `$tool` seçenek olmazdı. Tool id'leri bu yüzden text'tir. `Document` ve `Node` `types.dsn`'dedir; geometri type'ları `desen::Rect` ve `desen::Point`'tir. 08'in `create(type, …)` ve alan komutları `types.dsn`'i de kurabilir; tablo onu, button template'ini ve vector'leri yine hazır varsayar (#1). `$start` ve `$m0` logic'te yazıldığı için önce bildirilir (#22).
7. **Record değerleri ve leaf'ler.** Sample bazı değerleri bir grubun tamamına yazıyordu: `geometry: $draft`, `geometry: $marquee`, `geometry.position: { absolute, fill }`, `scroll.zoom: { … }`, `scroll.pan: { … }`, `manipulation.selection: { … }`. Bu group'ların record shorthand'i yoktur ([schema/00](../language/schema/00-model.md) §7.1); agent leaf'leri ayrı ayrı `set` eder (#40, #51, #52, #64, #67, #69).
8. **Bayat `$draft`.** Pointer hareket etmezse `$draft` bir önceki çizimden kalır ve bir an görünür. Agent press'e `set $draft = rect($start, $start)` ekledi (#79). 100 × 100 kuralı release'in `event.moved`'ını okur (#82).
9. **`events.prevent`.** Sample'ın niyeti press'in workspace'e ulaşmaması; bunun karşılığı `stop`'tur. Agent `stop`'u seçti (#83, #85).
10. **Handle'lar.** Sample handle'ların konumunu vermiyordu ve handle'a basmak workspace'e yükselip selection'ı temizliyordu. Agent konumları `match $edge` ile kurar (#72), handle'ın press'ini `stop` eder ve resize'ı capture sürerken yapar (#85).
