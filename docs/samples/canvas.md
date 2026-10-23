---
type: plan
status: planned
scope: core
---

# Sample: Canvas

Bu örnek dilin hedef yeteneklerini açıklar; çalışan engine’in veya App’in bütün örneği desteklediği iddiası değildir. Uygulanan sınır [kapsamda](../engine-scope.md), yetkili kurallar [spec’tedir](../language/README.md).

Figma'daki gibi sonsuz bir canvas. Trackpad, mouse wheel ve klavyeyle zoom ve pan yapılır. Toolbar'da iki tool var: **Select** ve **Add thing**. Son kullanıcı runtime'da canvas'a thing ekler; onları seçer, taşır, resize eder, siler ve undo yapar. Canvas, çizdiği thing'leri package formatındaki data'dan üretir; Desen App'in canvas'ıyla aynı yapıdadır.

Kod Desen language 1'dir ve canonical formatter'ın yazdığı biçimdedir ([language.md](../language.md), [language/](../language/01-syntax.md)). Package'ın dosyaları:

| Dosya | İçerik |
|---|---|
| `pages/canvas.dsn` | entry screen: toolbar, workspace (viewport), `world`, overlay ve bütün davranış |
| `templates/node-view.dsn` | bir node'u ve children'ını data'dan çizen recursive template |
| `types.dsn` | son kullanıcının belgesi: `Document` ve recursive `Node` |
| `package.dsn` | manifest |
| `templates/button.dsn`, `variables/color.dsn` | [button](button.md) sample'ının dosyaları, değişmeden |

Gösterilmeyen üç vector asset'i gerekir: `assets/vectors/cursor.svg`, `square.svg` ve button'ın `spinner.svg`'si. Canvas `state.mode` yazmaz; `color` collection'ının ilk mode'u (`light`) geçerlidir. Canvas'ın kendi renkleri ve ölçüleri literal'dir; package onlar için token tanımlamaz.

## `pages/canvas.dsn`

```
page canvas

thing canvas
  layout.flow: vertical
  // Backspace (the delete key on Apple keyboards) and Delete remove the selected nodes with their subtrees
  interaction.keyboard.shortcut("Backspace"): [
    set $document = tree-filter($document, $x1 -> $x1.id not in $selection),
    set $selection = [],
  ]
  interaction.keyboard.shortcut("Delete"): [
    set $document = tree-filter($document, $x1 -> $x1.id not in $selection),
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
  state.local: {
    $tool: text? = "select",
    $document: Document = { children: [] },
    $selection: list<text> = [],
    $zoom = 1,
    $drawing = false,
    $marqueeActive = false,
    $moving = false,
    $draft: desen::Rect?,
    $marquee: desen::Rect?,
    $start: desen::Point = point(0, 0),
    $m0: desen::Point = point(0, 0),
  }
  state.persistence: { $document key "document" }
  // undo and redo; mod+z and mod+shift+z come with it
  state.history: { $document }
  structure.screen: true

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
        add {
          id: $id,
          properties: {
            geometry.position.x: $draft.x,
            geometry.position.y: $draft.y,
            geometry.size.width: event.moved ? $draft.width : 100,
            geometry.size.height: event.moved ? $draft.height : 100,
            appearance.fill.color: #D9D9D9,
          },
          children: [],
        } to $document.children,
        set $selection = [$id],
        set $drawing = false,
        set $tool = "select",
      ],
      if $marqueeActive then [
        set $selection = unique($selection + map(filter(tree-flatten($document), $x1 -> intersects(@{$x1.id}.geometry.space.bounds(@overlay), $marquee)), $x1 -> $x1.id)),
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
          structure.each: [
            nw,
            n,
            ne,
            e,
            se,
            s,
            sw,
            w,
          ] as $edge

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
  structure.example: {
    node: { id: "example", properties: { geometry.size.width: 100, geometry.size.height: 100, appearance.fill.color: #D9D9D9 }, children: [] },
  }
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
- Template'in bağımsız çalışma alanı `structure.example`'daki node'u, 100 × 100'lük gri bir kutuyu çizer.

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
2. **Data-driven rendering:** `structure.spread` ile her node'un property'leri data'dan gelir; key'ler ontology path'leri olduğu için package formatıyla aynıdır. İç içe node'lar `structure.recursion` ile çizilir. Bu canvas herhangi bir Desen tasarımını çizebilir; Desen App'in canvas'ı da aynı recursive template'le çizer ([08](../language/08-document-editor.md) §9.3).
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

Page kuran satırlar sırasıyla boş page yaratma, sıradan üst düzey thing ekleme, adlandırma ve rol verme komutlarını birlikte gösterir. Bunlar ayrı komutlardır; screen’in entry seçimi de ayrıdır.

**Tablonun okunuşu** (altı sample'da ortak):

- **Sorular.** Bir satır bir ya da birkaç atomik sorudur: `→` sırayla, `∥` aynı istekte paralel sorulur; `×n` soru sayısıdır. Üç soru türü vardır ([agent.md](../agent.md)):
  - **Choice:** engine'in sunduğu sonlu kümeden bir seçenek. Seçimi, olasılıkları ve confidence'ı döner; tabloda sadece seçim yazılır.
  - **Noul:** tek bir önermenin doğru olma olasılığı, 0..1; tabloda `≈ 1` gibi yazılır.
  - **Score:** bir rubric'e göre puan.

  "Package hazır mı?" gibi evet/hayır soruları Noul'dur. Bitti kontrolünde Noul önermeleri ve Score rubric'i aynı istekte paralel sorulur (`Noul ×n ∥ Score`); checker temizse ve hepsi eşiğin üstündeyse agent `done` seçer. Tek seçenekli bir soru Jev'e gitmez; engine o seçeneği doğrudan uygular. Text model çağrısı bir Jev sorusu değildir, ayrı bir sağlayıcıdır; tabloda "(text model)" diye yazılır.
- **İşlem.** Her komuttan önce "Hangi işlem?" Choice'u sorulur. Seçenekleri [08](../language/08-document-editor.md) §8.3'ün komutları (`open`, `select`, `add`, `place`, `set-entry`, `set`, `remove`, `duplicate`, `move`, `delete`, `create`, `add-asset`, `rename`, `fix`, `undo`, `redo`) ve agent protokolünün `done` seçimidir; `done` bir editor komutu değildir. Sadece o an en az bir global geçerli seçeneği olan komutlar sunulur; tabloda `…` geri kalanları gösterir. Tablolar bu soruyu çoğu satırda yazmaz; nerede kısaltıldığını "Bu tabloya özel" söyler.
- **Seçim ve page'ler.** `set` ve `remove` düzenlenen node S'ye uygulanır: seçili canvas node'unu tanımlayan belge thing'i, ya da seçili belge thing'inin kendisi ([08](../language/08-document-editor.md) §8.2 madde 4). Template içi bir node’u düzenlemek bağımsız template dosyasını değiştirir. Seçim yokken hiçbir `set` ya da `remove` sunulmaz. `select`'in seçenekleri açık page'in canvas node'ları, canvas node'u olmayan thing'leri (belge thing'i olarak; örneğin kaynağı editor'de boş bir `structure.each`'in ya da mount edilmemiş bir thing'in altındakiler), declaration node'ları ve `none`'dır. Bir thing'i seçmek ilk canvas node'unu, yoksa belge thing'ini seçmektir; seçili canvas node'u bir komuttan sonra kaybolursa thing'i böyle yeniden seçilir ([08](../language/08-document-editor.md) §8.2 madde 3, 5). `open(page)` bağımsız bir page’i açar ve seçimi kaldırır. `create(page, …)` boş page yaratır ve açar. `add(area(page))` sıradan bir üst düzey thing yaratır ve seçer; screen rolü sonra `structure.screen` ile verilir. `create(template, …)` ayrı bir tekrar kullanılabilir template tanımı yaratır ve açar. Entry ayrı `set-entry` komutudur.
- **Yerleştirme.** `add` ve `move`'un placement seçenekleri: `area(page)` (açık page’in yeni bağımsız üst düzey thing’i), düzenlenen dosyadaki her thing x için `inside(x)` (x'in son child'ı), her thing için kendi kardeşleri arasında `before(x)` ve `after(x)`. `add` satırsız bir thing doğurur ve onu seçer: ilk canvas node'unu, yoksa belge thing'ini. Tablolar thing'leri kısa adıyla, ad tek değilse parent'larıyla yazar (`world/node-view`); komutlar hedeflerini identity'leriyle adlandırır ([08](../language/08-document-editor.md) §6.1).
- **Property.** `set`'in hedefi iki gruptan seçilir; ilk kademe ikisini birlikte sunar ([schema/00](../language/schema/00-model.md) §15.7):
  - **`existing lines`** (var olan satırlar): thing'in argument'ları, satırları ve declaration entry'leri. `set` birini yeniden yazar; `remove` sadece bu gruptan seçer. Bir satır ancak şimdiki değerinden farklı, geçerli bir değer alabiliyorsa sunulur: belgeyi değiştirmeyen bir komut hiçbir zaman seçenek değildir.
  - **Yeni satırlar:** ontology ağacında kademe kademe, alan → grup(lar) → entry; grubu olmayan alanda alan → entry. Instance'ta alan listesinde `arguments` da vardır; seçilince template'in henüz verilmemiş parameter'ları sunulur.

  Tablolar `existing lines`'ı sadece seçildiği yerde yazar. Sunulan entry'ler bir satırda durabilenlerdir: leaf, shorthand'li ya da composite group, alias, mode group, handler, declaration ve `structure.each`. Shorthand'i olmayan bir group'a record yazılmaz (D2101); leaf'leri ayrı ayrı `set` edilir. Thing'de zaten olan bir key yeni satırlarda, satırı hata doğuracak bir entry hiç sunulmaz; sunulacak entry'si kalmayan bir alan ya da grup (`actions`, `responsive`, `geometry.space`) da sunulmaz. İki istisna key'i varken de sunulur: keyed bir path yeni bir key ekler ve key kısmı ayrıca seçilir, `set(interaction.keyboard.key("Enter"), …)` ([schema/00](../language/schema/00-model.md) §15.6); var olan bir declaration yeni bir entry ekler. Bir declaration entry'si de hedeftir: `S@state.local:$x`, kısa yazımıyla `set(state.local:$x, { $x = 0 })`; `state.derived`, `state.persistence`, `state.history`, `structure.parameters`, `data.binding` ve `events.custom` (`S@events.custom:press`) aynı biçimdedir.
- **Instance.** `set(structure.instance, T)` required parameter'ları olan bir T için de sunulur. Komut S'de argument'ı olmayan her required parameter'ın argument'ını da yazar: değeri T'nin `structure.example`'ındaki alanı, alan yoksa type'ının zero value'sudur ([05](../language/05-expressions-types-functions.md) §2.3). S T'nin kendi açılımındaysa (recursion) example kullanılmaz, değer zero value'dur ([08](../language/08-document-editor.md) §8.3 madde 8). Geçerlilik bu argument'larla birlikte komutun bütün sonucuna göre değerlendirilir. Agent argument'ları sonra `existing lines`'tan seçip `set(label, …)` gibi komutlarla değiştirir.
- **Değer.** Önce tür, sonra parçaları seçilir ([agent.md](../agent.md) madde 3, [08](../language/08-document-editor.md) §8.6). Türler, sunuluş sırasıyla: `constant` (facet'in sabitleri: symbol üyeleri, boolean'lar, adımlar, asset'ler, mevcut metinler), `design variable` (type'ı uyan token, `var(c.e)`), `state or parameter`, `runtime value` (capability okumaları), `thing reference`, `operator`, `function`, `condition` (`? :`), `match` (konulu ya da konusuz), `text template` (`"{$count} items"`), `new list`, `new record`, sadece action slot'larında `action`, ve `none`. Engine bir türü sadece onu hatasız tamamlayabiliyorsa sunar. Parçalar aynı kurallarla, kendi beklenen type'larıyla sorulur: operatörün iki tarafı, function'ın argument'ları, koşul ve iki dalı, `match`'in konusu ve kolları, list ve record'un elemanları.
  - **Kapsam.** Bir hole'un seçenekleri site'ında görünen adlardır: thing'in ve ancestor'larının `structure.each` alias'ları ve declaration'ları (`existence.mounted` de alias'ları ve ancestor'ların declaration'larını görür, thing'in kendi state'lerini görmez), içinde bulunulan `let`'ler, alias'lar ve lambda parametreleri, handler'larda `event`'in alanları ([05](../language/05-expressions-types-functions.md) §6.1).
  - **`none`** "atanmamış" demektir. Beklenen type optional olduğunda ya da leaf atanmamış kalabildiğinde sunulur: koşulun dalları, `match` kolları, optional alanlar ve argument'lar, örneğin `self.responsive.pointer == coarse ? 44 : none`. Bir satırın bütün değeri olarak sunulmaz; satırı temizlemek `remove`'dur.
  - **Sabit konumlar.** Parameter default'ları, `structure.example` ve variables değerleri sadece sabit kuran türleri alır: literal'ler, token'lar, list ve record kurma, argument'ları sabit olan saf function çağrıları (`time("2026-01-01T00:00:00Z")`).
  - **Type'lar.** Entry type'ları ve `create`'in type'ı type kurucusundan seçilir: built-in'ler, package ve dependency type'ları, symbol union'ları, record, `list`, `map`, optional. Handle ve source type'ları tek seçenektir: "M contract action'ının result'unun handle'ı", "S system request'inin result'unun handle'ı", timer için `handle<none>`, "M data üyesinin source'u" ([08](../language/08-document-editor.md) §8.5). Bir custom event'in payload'ı `no payload`, package'ın bir record type'ı ya da alan alan kurulan `new record` type'ıdır.
  - **Lambda.** Parametreleri seçenek değildir: editor onları `$x<n>` ve `($x<n>, $i<n>)` diye, `$item`, `$index` ve görünen adlarla çakışmadan adlandırır. Gövde, beklenen type'ı lambda'nın result type'ı olan sıradan bir hole'dur ([08](../language/08-document-editor.md) §8.6 madde 10).
  - **Record alanları.** Type'ı bilinen bir record'un alanları o type'tan seçilir. Type'ı olmayan bir record'da alan adı bir ad sorusudur: aynı değerde önce kurulan record'ların (önceki kollar, dallar, item'lar) henüz yazılmamış alanları, engine'in adı `field-<n>` ve `generate with text model` ([08](../language/08-document-editor.md) §8.6 madde 11).
  - **Sayılar ve renkler.** Type'ı uyan her token bir seçenektir; bir number ya da length collection'ının entry'leri o ölçeğin adımlarıdır. Engine'in ayrılmış ölçek kataloğu yoktur. Package'ta token yokken sunulacak değerler açık sorudur; her sample kullandığı değerleri Bağlam'da verir.
- **Değişken uzunluk.** List item'ları, record alanları, declaration entry'leri, `match` kolları ve action listesi item'ları tek tek kurulur; her öğeden önce `add …` / `finish` Choice'u sorulur (`add item`, `add field`, `add entry`, `add arm`). Tablolar aynı döngüyü bir `and`/`or` zincirinin operand'ları ve bir tuple `match`'in konuları için de gösterir. `finish` sadece değer hatasız tamamlanabiliyorsa sunulur: required alanlar dolu, guard `match`'in son kolu `_`, konulu `match`'in kolları konunun type'ını kapsıyor. Bir kolun deseni bir ya da birkaç üyedir (`nw | w | sw`). Symbol'lerden oluşan bir list literal'inin alias'ı üyelerin union'ıdır: `structure.each: [sm, md, lg]` için üç kollu bir `match $item` `_` istemez. Bir declaration bütün olarak (`set(state.local, { … })`, entry'ler döngüyle) ya da entry entry (`set(state.local:$x, …)`) yazılır; yazılan entry'ler sonraki komutların seçeneklerinde görünür.
- **Adlar ve text model.** Yeni bir thing, state, parameter, custom event, `let`, alias, collection entry'si, symbol, record alanı ya da persistence key'i adını engine'den hemen alır, model çağrısı olmadan: `thing-<n>`, `$state<n>`, `$param<n>`, `event-<n>`, `entry-<n>`, `symbol-<n>`, `field-<n>`, state'in adı ([08](../language/08-document-editor.md) §8.7). n, adın kapsamında (üst düzey thing’ler için page’de, child ve `$` adları için bağımsız tanım alt ağacında) boş olan en küçük sayıdır; önceki `thing-1` yeniden adlandırıldıysa sonraki `add` yine `thing-1` doğurur. Agent çıktısında engine adı kalmaz; her yeni thing ve tanım anlamlı ad alır, typed choice sağlayıcısında ad text model'den gelir ([agent.md](../agent.md) madde 5). Bir ad sorusunun seçenekleri engine'in adı ve `generate with text model`'dir. Bir thing'in anlamlı adını `rename(thing-1, …)` verir; bir değerin içindeki yeni adlar değer kurulurken seçilir. `rename`'de engine'in adı sadece şimdiki addan farklıysa sunulur: `thing-1`'in ad sorusunun tek seçeneği `generate with text model`'dir ve Jev'e gitmez, `button` instance'ı olan bir `thing-1`'inkinde `button-1` de vardır. Örtük `$item`'ı yeniden adlandırmak `as`'ı yazar ([08](../language/08-document-editor.md) §8.10 madde 5). Text model'in asıl işi görünen metinlerdir: text bir değerin seçenekleri `generate with text model`, package'ta zaten geçen text'ler ve text token'larıdır. Metin belgede varsa Choice ile seçilir ve text model çağrılmaz. `text template`'in sabit parçaları text'tir; `{…}` yuvaları ifade olarak kurulur.
- **Komut sütunu.** Değerler okunsun diye [language.md](../language.md) yazımıyla, tek satır olarak gösterilir; agent metin yazmaz, engine değeri seçimlerden kurar. Kısa yazım S'ye göredir: `set(p, v)`, `set(S@p, v)`'dir. Dosyalarda aynı değer biçimine göre kırılır: en çok 4 elemanlı, kırılan elemanı olmayan ve derinliği en çok 2 olan list, record, declaration ve `match` tek satırdır; 2 ya da daha çok action'lı bir list her zaman kırılır ([08](../language/08-document-editor.md) §4.5).
- **Geçerlilik.** Her komuttan sonra checker çalışır. Sunulan her seçenek global geçerlidir: uygulandığında belgeye yeni bir hata eklemez; uyarılar engellemez ([08](../language/08-document-editor.md) §8.4). Birden çok node yazan bir komut (iskeletler, `set(structure.instance, T)`'nin argument'ları, bir rename'in referansları) bütün sonucuyla değerlendirilir. Agent hole'lu bir değer yazmaz; değeri bütün parçaları dolunca tek bir `set` ile yazar. Bu yüzden geçersiz bir package üretemez ve olmayan bir property uyduramaz.

Bu tabloya özel:
- **Hangi işlem?** #2, #6, #10, #26 ve #87'de ayrı satırdır; #5, #23, #37, #39 ve #57'de zincirin başındadır. Başka satırlarda yazılmaz; seçim `set`'tir ya da Komut sütunundaki komuttur (`create`, `open`, `select`, `add`, `rename`). #2 ve #5'te seçim yoktur, bu yüzden `set` ve `remove` sunulmaz. `remove` `canvas`'ın ilk satırından (#9) sonra sunulur.
- **Adlar.** Bu sample'da agent her yeni ad için text model'i seçer. Ad sorusunun Choice'u (engine'in adı: `page-1`, `template-1`, `$state1`, `$param1`, `$derived1`, `$let1`, `$item1`, `event-1`, `structure.each` için `as`'sız `$item`; ya da `generate with text model`) #4'te ve #13'te yazılıdır; diğer satırlarda sadece text model'in adı yazılır. `rename`'de engine'in adı sadece şimdiki addan farklıysa sunulur: `rename(thing-1, …)`'nın ad sorusu çoğu satırda tek seçeneklidir (`generate with text model`) ve Jev'e gitmez; #60 ve #61'de thing önce `node-view`'ün instance'ı olduğu için `node-view-1` de sunulur. Bir adın belgede başka bir şeyin adı olarak geçmesi onu seçenek yapmaz. Lambda parametreleri sorulmaz; editor onları `$x1` diye adlandırır (#78, #81).
- **add + ad:** `add(…)` satırsız bir `thing-1` doğurur ve seçer; `rename(thing-1, …)` ona text model'in adını verir. Önceki `thing-1` yeniden adlandırıldığı için her `add` yine `thing-1` doğurur.
- **Instance'lar.** `set(structure.instance, button)` button'ın required `label` parameter'ının argument'ını `structure.example`'ındaki `"Button"` ile de yazar (#43); agent onu #46'da `existing lines`'tan seçip değiştirir. `set(structure.instance, node-view)` required `node`'u #61'de example'ın node'uyla, #60'ta zero value'yla (`{ id: "", properties: {}, children: [] }`) yazar, çünkü `child` `node-view`'ün kendi gövdesindedir ve komut bir recursion kurar ([08](../language/08-document-editor.md) §8.3 madde 8). Agent iki yerde de onu `existing lines` → `node` ile `set(node, $child)` yapar.
- **Recursion.** `node-view`'ün kendi gövdesindeki instance guard'sızken D3303'tür ([03](../language/03-things.md) §10). `child`'da `node-view` bu yüzden ancak `structure.each` yazıldıktan sonra seçenek olur (#60).
- **Kopyası olmayan thing'ler.** `$document.children`, `$selection` ve example node'unun `children`'ı editor'de boştur. Onlardan çoğaltılan `node`, `child`, `selection-frame` ve `handle`'ın canvas node'u yoktur; `select` onları belge thing'i olarak sunar ([08](../language/08-document-editor.md) §8.2 madde 3). `set(structure.each, …)` seçili thing'in kopyalarını kaldırınca seçim belge thing'ine geçer (#60, #61, #68); böyle bir parent'ın içine `add` yeni thing'i belge thing'i olarak seçer (#71).
- Shorthand'i olmayan group'ların leaf'leri ayrı ayrı `set` edilir: #40, #51, #52.

İlk thing (`canvas`) tam ayrıntıyla (#1–36), gerisi gruplanarak. "#N gibi" aynı soru zincirini gösterir.

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| 1 | Package hazır mı? (Noul) | `The package defines every type, asset and template this request needs.` | ≈ 1 | — |
| 2 | Hangi işlem? (Choice) | `open`, `select`, `add`, `create`, `rename`, …, `done` | `create` | — |
| 3 | Ne yaratılsın? (Choice) | `page`, `type`, `contract-type`, `data-member`, `action-member`, `collection` | `page` | — |
| 4 | Ad nereden? (Choice) → screen adı (text model) | `page-1` (engine), `generate with text model` | `generate with text model` → `canvas` | `create(page, canvas, none)`, `add(area(canvas))`, `rename(thing-1, canvas)`, `set(structure.screen, true)`, `set-entry(canvas)`; yeni page açılır |
| 5 | Hangi işlem? (Choice) → Hangi node? (Choice) | same as #2; `canvas` (canvas node), `Document`, `Node`, `color` collection, manifest, `none` | `select`, `canvas` | `select(canvas)` |
| 6 | Hangi işlem? (Choice) | `open`, `select`, `add`, `set`, `create`, `rename`, …, `done` | `set` | — |
| 7 | Hangi alan? (Choice) | domains with an offerable entry: `identity`, `existence`, `geometry`, `layout`, …, `structure`; never `actions` or `responsive` | `layout` | — |
| 8 | Hangi property? (Choice) | `flow`, `direction`, `distribution`, `child` | `flow` | — |
| 9 | Hangi değer? (Choice) | `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free` | `vertical` | `set(layout.flow, vertical)` |
| 10 | Hangi işlem? (Choice) | same as #6, and `remove` | `set` | — |
| 11 | Hangi alan? (Choice) | domains, as in #7 | `state` | — |
| 12 | Hangi property? (Choice) | `local`, `derived`, `persistence`, `history`, `mode` | `local` | — |
| 13 | Sonraki entry? (Choice) → Ad nereden? (Choice) → state adı (text model) | `add entry`, `finish`; `$state1` (engine), `generate with text model` | `add entry` → `generate with text model` → `tool` | — |
| 14 | Type? (Choice) | `boolean`, `number`, `text`, `list`, `map`, `record`, `new symbol union`, types in `types.dsn`, `desen::` types | `text` | — |
| 15 | `none` alabilir mi? (Choice) | `required`, `or none` | `or none` | — |
| 16 | Default? (Choice) → metin (text model) | `generate with text model`, existing texts: `"Button"`; `no default` | `generate with text model` → `"select"` | — |
| 17 | #13–16 zinciri: `$document` | type: `Document`, `required`; default: `new record` → `children: []` | `Document = { children: [] }` | — |
| 18 | aynı: `$selection` | type: `list` → `text`, `required`; default: `[]` | `list<text> = []` | — |
| 19 | aynı: `$zoom` | type: `number`, `required`; default: literal numbers | `number = 1` | — |
| 20 | aynı ×3: `$drawing`, `$marqueeActive`, `$moving` | type: `boolean`, `required`; default: `true`, `false` | `boolean = false` | — |
| 21 | aynı ×2: `$draft`, `$marquee` | type: `desen::Rect`, `or none`; default: `no default` | `desen::Rect?` | — |
| 22 | aynı ×2: `$start`, `$m0`; sonra Sonraki entry? (Choice) | type: `desen::Point`, `required`; default: `function` → `point` → `0`, `0`; `add entry`, `finish` | `desen::Point = point(0, 0)`; `finish` | `set(state.local, { $tool: text? = "select", $document: Document = { children: [] }, $selection: list<text> = [], $zoom = 1, $drawing = false, $marqueeActive = false, $moving = false, $draft: desen::Rect?, $marquee: desen::Rect?, $start: desen::Point = point(0, 0), $m0: desen::Point = point(0, 0) })`; literal default'un type'ına eşit entry type'ı yazılmaz (08 §8.10) |
| 23 | Hangi işlem → alan → property (Choice ×3) | same as #10–12 | `set`, `state`, `persistence` | — |
| 24 | Hangi state? → key (Choice ×2) | 11 states; key: engine's proposal `"document"` | `$document`, `"document"` | `set(state.persistence, { $document key "document" })` |
| 25 | #23–24 gibi: `history`, key yok | 11 states | `$document` | `set(state.history, { $document })` |
| 26 | Hangi işlem? (Choice) | same as #10 | `set` | — |
| 27 | Hangi alan? (Choice) | domains, as in #7 | `interaction` | — |
| 28 | Hangi grup? (Choice) | `pointer`, `gesture`, `keyboard`, `focus`, `cursor` | `keyboard` | — |
| 29 | Hangi property? (Choice) | event leaves: `key`, `shortcut`, `composition` | `shortcut` | — |
| 30 | Modifier? (Choice) | `none`, `mod`, `shift`, `alt`, `ctrl`, `cmd`, `mod+shift`, … | `none` | — |
| 31 | Tuş? (Choice) | `a`–`z`, `0`–`9`, `=`, `-`, `Escape`, `Delete`, `Backspace`, … | `v` | — |
| 32 | Değerin türü? (Choice, event'e uyanlar) | `action`, `action list` | `action` | — |
| 33 | Hangi action? (Choice) | 26 action kelimesi ve `prevent`, `stop`, `close`: `set`, `let`, `toggle`, …, `emit`, `stop`, `if`, `each`, … | `set` | — |
| 34 | Hedef? (Choice) | 11 states | `$tool` | — |
| 35 | Değerin türü? (Choice) | `constant`, `state or parameter`, `condition`, `match`, `operator`, `function` | `constant` | — |
| 36 | Hangi değer? (Choice) | `generate with text model`, existing texts: `"select"`, `"document"`, `"Button"` | `"select"` | `set(interaction.keyboard.shortcut("v"), set $tool = "select")` |
| 37 | Yeni thing: Hangi işlem? → Nereye? (Choice ×2), sonra Hangi işlem? → ad (text model) | `add`; `area(canvas)`, `inside(canvas)`; `rename` | `add`, `inside(canvas)`; `rename`, `toolbar` | `add(inside(canvas))`, `rename(thing-1, toolbar)` |
| 38 | `layout.flow` (#6–9 gibi) | `horizontal`, `vertical`, … | `horizontal` | `set(layout.flow, horizontal)` |
| 39 | ×2 Hangi işlem → alan → grup → property → değerin türü → değer (Choice ×6) | properties: `gap`, `padding`, `alignment`, `justification`, `distribution`; kinds: `constant`, `state or parameter`, …; literal lengths `4`, `8` | `4`, `8` | `set(layout.distribution.gap, 4)`, `set(layout.distribution.padding, 8)` |
| 40 | ×3 Alan → grup → property → değer (Choice) | `mode`, `value`, `values`, `required`, `follows-focus`; mode: `single`, `multiple`; value: `lvalue text?`: `$tool`; `true`, `false` | `single`, `$tool`, `true` | `set(manipulation.selection.mode, single)`, `set(manipulation.selection.value, $tool)`, `set(manipulation.selection.required, true)` |
| 41 | `accessibility.role` (Choice ×3) | role union: `button`, `toolbar`, `tab`, `menu`, … | `toolbar` | `set(accessibility.role, toolbar)` |
| 42 | ×2 Yeni thing (#37 gibi) | `inside(toolbar)`; second: `after(select-tool)` | `inside(toolbar)`, `select-tool`; `after(select-tool)`, `add-tool` | `add(inside(toolbar))`, `rename(thing-1, select-tool)`, `add(after(select-tool))`, `rename(thing-1, add-tool)` |
| 43 | ×2 Alan → property (Choice ×2); template tek seçenektir, Jev'e gitmez | `structure`; `instance`, `each`, `spread`, …; template: `button` | `button` | `set(structure.instance, button)` ×2; her biri `label: "Button"`'ı da yazar |
| 44 | ×2 `identity.id`: Hangi değer? (Choice), gerekirse text model; sonra `manipulation.selectable` | `generate with text model`, existing texts: `"select"`, `"document"`, …; `true`, `false` | `"select"`; `"add"` (text model); `true` | `set(identity.id, "select")`, `set(identity.id, "add")`, `set(manipulation.selectable, true)` ×2 |
| 45 | ×2 Alan (`arguments`) → argument → değer (Choice ×3) | not yet given: `size`, `icon`, `variant`, `content`, `loading`, `enabled`; content: `label`, `icon-label`, `label-icon`, `icon`; icon: vectors in package | `content: icon`; `icon: cursor`, `icon: square` | `set(content, icon)`, `set(icon, cursor)`, `set(icon, square)` |
| 46 | ×2 `existing lines` → `label` (#43'ün yazdığı argument): Hangi değer? (Choice), sonra text model | `generate with text model`, texts in the package: `"Button"`, `"select"`, … | `"Select (V)"`, `"Add thing (R)"` | `set(label, "Select (V)")`, `set(label, "Add thing (R)")` |
| 47 | Yeni thing (#37 gibi) | `area(canvas)`, `inside(canvas)`, `inside(toolbar)`, …, `after(toolbar)` | `after(toolbar)`, `workspace` | `add(after(toolbar))`, `rename(thing-1, workspace)` |
| 48 | ×2 Alan → grup → property → değer | `fill`, `fit`, literal lengths | `fill` | `set(geometry.size.width, fill)`, `set(geometry.size.height, fill)` |
| 49 | Alan → grup → property → değerin türü → değer | `constant`, `design variable`, …; literal colors; the `color` tokens | `constant` → `#F5F5F5` | `set(appearance.fill.color, #F5F5F5)` |
| 50 | `appearance.clipping` | `true`, `false` | `true` | `set(appearance.clipping, true)` |
| 51 | `scroll.scrollable`, `scroll.axis`, sonra `scroll.zoom`'un leaf'leri (Choice) | `true`, `false`; `horizontal`, `vertical`, `both`; value: `lvalue number`: number states; min, max: literal numbers; origin: `pointer`, `center` | `true`, `both`, `$zoom`, `0.1`, `8`; origin default'unda kalır | `set(scroll.scrollable, true)`, `set(scroll.axis, both)`, `set(scroll.zoom.value, $zoom)`, `set(scroll.zoom.min, 0.1)`, `set(scroll.zoom.max, 8)` |
| 52 | `scroll.pan`'ın leaf'leri, `scroll.virtualization` | bounds: `content`, `unbounded`; drag: `new list` of `primary`, `middle`, `space`; `true`, `false` | `unbounded`, `[middle, space]`, `true` | `set(scroll.pan.bounds, unbounded)`, `set(scroll.pan.drag, [middle, space])`, `set(scroll.virtualization, true)` |
| 53 | `interaction.cursor`: Değerin türü? (Choice) | `constant`, `state or parameter`, `condition`, `match`, `operator` | `condition` | — |
| 54 | Koşul: tür → operatör → sol → sağ (Choice ×4) | kinds: `state or parameter`, `runtime value`, `operator`; `==`, `!=`, `in`, …; left: states; right: existing texts `"select"`, `"add"`, … | `operator` → `==` → `$tool` → `"add"` | — |
| 55 | ×2 Dal değeri? (Choice) | cursor union: `default`, `pointer`, `crosshair`, `i-beam`, `grab`, `resize-horizontal`, …; `none` | `crosshair`, `default` | `set(interaction.cursor, $tool == "add" ? crosshair : default)` |
| 56 | Yeni thing (#37 gibi), sonra `layout.flow` (#6–9 gibi) | `inside(workspace)`; flow alternatives | `inside(workspace)`, `world`, `free` | `add(inside(workspace))`, `rename(thing-1, world)`, `set(layout.flow, free)` |
| 57 | Yeni template (#2–5 gibi) | `create`; `template`; `template-1` (engine), `generate with text model`; `select`; `node-view` (canvas node), `Document`, `Node`, …, `none` | `create`, `template`, `node-view`; `select`, `node-view` | `create(template, node-view, none)` (bağımsız template tanımı), `select(node-view)` |
| 58 | `structure.parameters`: ×2 Sonraki entry? → ad (text model) → type → default (Choice), sonra `finish` | `add entry`, `finish`; types: `boolean`, …, `Node`; defaults: `true`, `false`, `no default` | `node: Node`; `pickable: boolean = false` | `set(structure.parameters, { $node: Node, $pickable: boolean = false })` |
| 59 | ×2 Değerin türü `state or parameter` → field; sonra `structure.example`: `new record` → `node` → `Node` alanları | `$node.id`, `$node.properties`, `$node.children`; example: `id` (text model), `properties` (`new record`, keys from the property tree), `children` | `$node.id`, `$node.properties`; `{ node: { id: "example", properties: { geometry.size.width: 100, geometry.size.height: 100, appearance.fill.color: #D9D9D9 }, children: [] } }` | `set(identity.id, $node.id)`, `set(structure.spread, $node.properties)`, `set(structure.example, { node: { … } })` |
| 60 | Child: Nereye → collection → item adı (text model) → template → argument'lar → ad (text model) | `inside(node-view)`; `$node.children`; `button`, `node-view` (itself: recursion, guarded by `structure.each`); `existing lines`: `node` (written by the instance); `arguments`: `pickable` | `$node.children as $child`, `node-view`, `node: $child`, `pickable: $pickable`, `child` | `add(inside(node-view))`, `set(structure.each, $node.children as $child)`, `set(structure.instance, node-view)` (recursive: `node`'u zero value'yla da yazar), `set(node, $child)`, `set(pickable, $pickable)`, `rename(thing-1, child)` |
| 61 | #60 gibi, `canvas` page'inde world'de | pages; `inside(world)`; `$document.children`; `pickable`: `condition` | `$document.children as $child`, `node-view`, `node: $child`, `pickable: $tool == "select"`, `node` | `open(canvas)`, `add(inside(world))`, `set(structure.each, $document.children as $child)`, `set(structure.instance, node-view)`, `set(node, $child)`, `set(pickable, $tool == "select")`, `rename(thing-1, node)` |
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
| 72 | ×2 konum: `match` → konu → kollar; ×5 size, fill, border | members of `$edge`; arm values: literal lengths `-4`, `50% - 4`, `100% - 4`, `none`; literal lengths `8`; literal colors | `match $edge { nw \| w \| sw: -4, n \| s: 50% - 4, ne \| e \| se: 100% - 4 }` ve `.y` için eşi; `8`, `8`, `#FFFFFF`, `1 / self.responsive.density`, `#0D99FF` | `set(geometry.position.x, match $edge { … })`, `set(geometry.position.y, match $edge { … })`, `set(geometry.size.width, 8)`, `set(geometry.size.height, 8)`, `set(appearance.fill.color, #FFFFFF)`, border ×2 |
| 73 | `interaction.cursor`: `match` → konu → kollar | cursor union, `none`; members of `$edge` | `match $edge { nw \| se: resize-diagonal-down, ne \| sw: resize-diagonal-up, n \| s: resize-vertical, e \| w: resize-horizontal }` | `set(interaction.cursor, match $edge { … })` |
| 74 | Yeni thing (#37 gibi), sonra ×8 #63–65 gibi | `inside(overlay)`, `after(selection-frame)` | `marquee`, `$marqueeActive`, `$marquee.x`, …, `#0D99FF1A`, `1 / self.responsive.density`, `#0D99FF` | `add(after(selection-frame))`, `rename(thing-1, marquee)`, `set(existence.visible, $marqueeActive)`, geometry ×4, `set(appearance.fill.color, #0D99FF1A)`, border ×2 |
| 75 | Hangi thing? (Choice), sonra ×3 #26–36 gibi | things | `canvas`; `r`, `Escape`, `mod+0` | `select(canvas)`, `set(interaction.keyboard.shortcut("r"), set $tool = "add")`, `set(interaction.keyboard.shortcut("Escape"), set $selection = [])`, `set(interaction.keyboard.shortcut("mod+0"), set $zoom = 1)` |
| 76 | ×2 #26–34 gibi, sonra Değerin türü `operator` → operatör → operand | `+`, `-`, `*`, `/`; literal numbers | `$zoom * 1.25`, `$zoom / 1.25` | `set(interaction.keyboard.shortcut("mod+="), set $zoom = $zoom * 1.25)`, `set(interaction.keyboard.shortcut("mod+-"), set $zoom = $zoom / 1.25)` |
| 77 | Undo ve redo tuşları | — | `state.history` mod+z ve mod+shift+z'yi kendisi getirir (C19); komut yok | — |
| 78 | ×2 #26–32 gibi, `action list`: `set` ← `function` `tree-filter` (lambda ile) + `set` | 28 actions; functions: `tree-filter`, `tree-flatten`, …; `Backspace`, `Delete` | `[set $document = tree-filter($document, $x1 -> $x1.id not in $selection), set $selection = []]` (`$x1` is the editor's name) | `set(interaction.keyboard.shortcut("Backspace"), […])`, `set(interaction.keyboard.shortcut("Delete"), […])` |
| 79 | Hangi thing?, sonra `interaction.pointer.press`: `if` → iki dal | things; `$tool`, existing texts; `event` fields: `position`, `modifiers`; things `@world`, `@overlay` | `workspace`; `if $tool == "add" then [set $drawing = true, set $start = event.position(@world), set $draft = rect($start, $start)] else [if not event.modifiers.shift then set $selection = [], set $marqueeActive = true, set $m0 = event.position(@overlay), set $marquee = rect($m0, $m0)]` | `select(workspace)`, `set(interaction.pointer.press, if $tool == "add" then […] else […])` |
| 80 | `interaction.pointer.move`: 3 `if` (node'ların move'u da buraya yükselir) | boolean states; functions `rect`, `merge`; `event.position(…)`, `event.delta(…)`; `@{$id}`, `.parent`, `@world`; selector `$document[tree id: …]` | `if $drawing then set $draft = rect($start, event.position(@world))`, `if $marqueeActive then set $marquee = rect($m0, event.position(@overlay))`, `if $moving then each $selection as $id do […]` (the node's position moves by `event.delta(@{$id}.parent ?? @world)` via `merge`) | `set(interaction.pointer.move, [if …, if …, if …])` |
| 81 | `interaction.pointer.release`: 2 `if` + `set` | 28 actions; functions: `uid`, `unique`, `map`, `filter`, `tree-flatten`, `intersects` | `if $drawing then [let $id = uid(), add <node> to $document.children, set $selection = [$id], set $drawing = false, set $tool = "select"]`, `if $marqueeActive then [set $selection = unique($selection + map(filter(tree-flatten($document), $x1 -> intersects(@{$x1.id}.geometry.space.bounds(@overlay), $marquee)), $x1 -> $x1.id)), set $marqueeActive = false]`, `set $moving = false` | `set(interaction.pointer.release, [if …, if …, set $moving = false])` |
| 82 | `<node>`: `new record` → `Node` field'ları, sonra ×5 `properties` key'i: ontology ağacı (#7–8 gibi) → değer | fields of `Node`: `id`, `properties`, `children`; keys from the property tree; `event.moved` | `id: $id`, `children: []`, `geometry.position.x: $draft.x`, `geometry.position.y: $draft.y`, `geometry.size.width: event.moved ? $draft.width : 100`, `geometry.size.height: event.moved ? $draft.height : 100`, `appearance.fill.color: #D9D9D9` | part of #81 |
| 83 | Hangi page?, sonra `events.custom` (event adı ve payload alanları text model), sonra press → `if` → `action list` | pages; custom events: `pick`; `emit`, `stop`, … | `node-view`; `[pick: { id: text, shift: boolean }]`; `if $pickable then [emit pick { id: $node.id, shift: event.modifiers.shift }, stop]` | `open(node-view)`, `select(node-view)`, `set(events.custom, [pick: { id: text, shift: boolean }])`, `set(interaction.pointer.press, if $pickable then [emit pick { … }, stop])` |
| 84 | Hangi page?, Hangi thing? (belge thing'i: `$document` boşken canvas node'u yok), sonra `events.on.pick`: `action list` | pages; things; `event` fields: `id`, `shift` | `canvas`, `node`; `[if event.shift then toggle event.id in $selection else if event.id not in $selection then set $selection = [event.id], set $moving = true]` | `open(canvas)`, `select(node)`, `set(events.on.pick, […])` |
| 85 | Hangi thing? (belge thing'i), sonra `interaction.pointer.press` → `stop`; `interaction.pointer.move`: `if` → `runtime value` koşulu → `let`'li bir `action list` | things; `self.interaction.pointer.captured`; members of `$edge`; functions `min`, `max`, `merge` | `handle`; `stop`; `if self.interaction.pointer.captured then [let $node = $document[tree id: $nodeId], let $delta = event.delta(@{$nodeId}.parent ?? @world), if $node != none then […]]` (moves that edge of the node by `$delta`, at least `1` × `1`) | `select(handle)`, `set(interaction.pointer.press, stop)`, `set(interaction.pointer.move, if self.interaction.pointer.captured then […])` |
| 86 | Bitti mi? (Noul ×12 ∥ Score) | — | all above the threshold | — |
| 87 | Hangi işlem? (Choice) | same as #10 | `done` | — |

`structure.each`'in key'i sorulmaz: editor default key'e eşit bir key yazmaz ([08](../language/08-document-editor.md) §8.10 madde 3), bu yüzden tek seçenek kalır. Core `Node`'un `key id`'sini kullanır (Core ilkeleri, madde 7).

### Text model çağrıları

Jev sadece var olan seçenekler arasından seçer. Engine'in adları (`page-1`, `$state1` …) seçeneklerdedir; anlamlı yeni bir ad ya da metin seçeneklerde yoktur, onu text model üretir.

| Değer | Adet | Neden |
|---|---|---|
| Page ve thing adları: `canvas`, `toolbar`, `select-tool`, `add-tool`, `workspace`, `world`, `node-view`, `child`, `node`, `draft`, `overlay`, `selection-frame`, `handle`, `marquee` | 14 | Yeni ad (#4, #37, #42, #47, #56, #57, #60–62, #66, #68, #71, #74). `draft` ve `marquee`'nin state adı olarak belgede geçmesi onları seçenek yapmaz ([08](../language/08-document-editor.md) §8.5). |
| State adları: `tool`, `document`, `selection`, `zoom`, `drawing`, `marqueeActive`, `moving`, `draft`, `marquee`, `start`, `m0`, `bounds` | 12 | Yeni ad (#13–22, #69). |
| Parameter adları: `node`, `pickable` | 2 | Yeni ad (#58). |
| `structure.each` item adları: `child` ×2, `nodeId`, `edge` | 4 | Yeni ad (#60, #61, #68, #71); engine'in adı `as`'sız `$item` olurdu. |
| Handler değerlerindeki `let` ve action `each` adları | 3 | Değer başına bir çağrı: `id` (#81); `id`, `node`, `delta`, `x`, `y` (#80); `node`, `delta`, `x`, `y`, `width`, `height`, `dx`, `dy`, `dw`, `dh` (#85). Lambda parametrelerini editor adlandırır (`$x1`, #78, #81); onlar için çağrı yoktur. |
| Kenar symbol'leri: `nw`, `n`, `ne`, `e`, `se`, `s`, `sw`, `w` | 1 | Yeni symbol'ler (#71). |
| Custom event: `pick`; payload alanları `id`, `shift` | 2 | Yeni ad ve yeni alan adları (#83). |
| Metin değerleri: `"select"`, `"add"`, `"example"` | 3 | `$tool`'un ve tool id'lerinin değerleri, örnek node'un id'si (#16, #44, #59). Sonraki kullanımları mevcut metinlerden seçilir. |
| Button label'ları: `"Select (V)"`, `"Add thing (R)"` | 2 | Text değeri (agent.md, madde 5). |
| **Toplam** | **43** | |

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
4. **Adlar.** Thing'in adı `thing <ad>` satırındadır ve `rename` komutuyla verilir; `add` yeni thing'i engine'in adıyla (`thing-1`) doğurur, `create` page'i verilen adla kurar ve açar (08 §8.3, §8.7). Engine her yeni ada kendi adını hemen verir (`$state1`, `$param1`, `$let1`, `event-1`, `as`'sız `$item` …); bu sample'da agent anlamlı adlar için text model'i seçer. Lambda parametrelerini editor adlandırır (`$x1`). agent.md text model'i asıl olarak görünen metinler için anar; burada 43 çağrının 38'i ad ya da symbol.
5. **Literal değerler.** Sample renkleri ve sayıları literal yazar ve package canvas için token tanımlamaz. Token'ı olmayan bir değer için sunulan seçenekler açık bir sorudur ([agent.md](../agent.md) Açık noktalar, 08 §8.6); tablo onların sample'ın değerlerini içerdiğini varsayar (Bağlam). Zoom sınırları ve çarpanı (`0.1`, `8`, `1.25`) da bu varsayıma girer.
6. **Type'lar ve package dosyaları.** `$tool` `text?`'tir: toolbar'ın `manipulation.selection.value`'su iki yönlüdür ve lvalue'nun type'ı tam olarak `text?` olmalıdır (D2107). Agent bunu bağlamayı yapmadan önce, #15'te seçmek zorundadır; `text` seçseydi #40'ta `$tool` seçenek olmazdı. Tool id'leri bu yüzden text'tir. `Document` ve `Node` `types.dsn`'dedir; geometri type'ları `desen::Rect` ve `desen::Point`'tir. 08'in `create(type, …)` ve alan komutları `types.dsn`'i de kurabilir; tablo onu, button template'ini ve vector'leri yine hazır varsayar (#1). `$start` ve `$m0` logic'te yazıldığı için önce bildirilir (#22).
7. **Record değerleri ve leaf'ler.** Sample bazı değerleri bir grubun tamamına yazıyordu: `geometry: $draft`, `geometry: $marquee`, `geometry.position: { absolute, fill }`, `scroll.zoom: { … }`, `scroll.pan: { … }`, `manipulation.selection: { … }`. Bu group'ların record shorthand'i yoktur ([schema/00](../language/schema/00-model.md) §7.1); agent leaf'leri ayrı ayrı `set` eder (#40, #51, #52, #64, #67, #69).
8. **Bayat `$draft`.** Pointer hareket etmezse `$draft` bir önceki çizimden kalır ve bir an görünür. Agent press'e `set $draft = rect($start, $start)` ekledi (#79). 100 × 100 kuralı release'in `event.moved`'ını okur (#82).
9. **`events.prevent`.** Sample'ın niyeti press'in workspace'e ulaşmaması; bunun karşılığı `stop`'tur. Agent `stop`'u seçti (#83, #85).
10. **Handle'lar.** Sample handle'ların konumunu vermiyordu ve handle'a basmak workspace'e yükselip selection'ı temizliyordu. Agent konumları `match $edge` ile kurar (#72), handle'ın press'ini `stop` eder ve resize'ı capture sürerken yapar (#85).
