# Sample: Context Menu

Bir alana sağ tıklanınca pointer'ın olduğu yerde açılan menu. Row'larda icon, shortcut ve separator var; bazı row'lar submenu açar ve submenu'ler iç içe gidebilir. Gösterim: [README](README.md).

## Tree

```
target-area                                         # the area that is right-clicked, e.g. the canvas
│  state.local: $menu = none                        # when open: { x, y } where it opened
│  state.local: $openPath = []                      # the open submenu at each level
│  state.local: $menuItems = [ … see menu data … ]
│
├─ backdrop
│     existence.mounted: $menu != none
│     geometry.position: { fixed, fill }
│     appearance.fill.color: transparent
│
└─ menu { items: $menuItems, level: 0 }
      existence.mounted: $menu != none
      geometry.position: { fixed, anchor: { to: point($menu.x, $menu.y),
                           placement: right-bottom, flip: true, shift: true } }
```

`menu` template'i kendini submenu'ler için kullanır:

```
template menu
│  structure.parameters: { items: collection, level: number }
│  layout.flow: vertical
│  layout.distribution.padding: 4
│  geometry.size.min.width: 200
│  appearance.fill.color: #FFFFFF
│  appearance.border: { width: 1, color: #E5E5E5, radius: 8 }
│  appearance.effect.shadow: { y: 8, blur: 24, color: #00000026 }
│  interaction.focus.focus-scope: { trap: true, navigation: vertical-arrows, typeahead: true }
│  accessibility.role: menu
│  motion.transition: { enter: opacity 0 → 1 in 100ms }
│
└─ entry
   │  structure.each: items                         # key: item.id
   │
   ├─ separator
   │  │  existence.mounted: item.type == "separator"
   │  │  geometry.size.height: 9
   │  │  layout.distribution.alignment: center
   │  │
   │  └─ line
   │        geometry.size: { width: fill, height: 1 }
   │        appearance.fill.color: #E5E5E5
   │
   └─ row
      │  existence.mounted: item.type != "separator"
      │  identity.id: item.id
      │  layout.flow: horizontal
      │  layout.distribution: { gap: 8, padding: { horizontal: 8 }, alignment: center }
      │  geometry.size.height: 28
      │  appearance.border.radius: 4
      │  existence.enabled: item.enabled ?? true
      │  interaction.focus.focusable: true
      │  appearance.fill.color: self.interaction.focus.focused or $openPath[level] == item.id
      │                         ? #0D99FF : transparent
      │  accessibility.role: menuitem
      │  accessibility.state: { expanded: item.children ? $openPath[level] == item.id : none }
      │  accessibility.relations.popup: item.children ? menu : none
      │
      ├─ icon
      │     content.vector: item.icon
      │     geometry.size: { width: 16, height: 16 }
      │
      ├─ label
      │     content.text.value: item.label
      │     content.text.fill: not @row.existence.enabled ? #B3B3B3
      │                        : @row.interaction.focus.focused ? #FFFFFF : #111111
      │     layout.child.grow: 1
      │
      ├─ shortcut
      │     content.text.value: item.shortcut
      │     content.text.fill: @row.interaction.focus.focused ? #FFFFFF : #999999
      │
      ├─ arrow
      │     content.vector: chevron-right
      │     existence.visible: item.children != none
      │
      └─ menu { items: item.children, level: level + 1 }       # structure.recursion
            existence.mounted: $openPath[level] == item.id
            geometry.position: { fixed, anchor: { to: @row, placement: right-top,
                                 offset: -4, flip: true } }
```

Menu data'sı, üç seviye:

```
Cut                ⌘X
Copy               ⌘C
Paste              ⌘V     enabled: the clipboard is not empty
─────────
Arrange            ▸
   Bring to front     ⌘]
   Send to back       ⌘[
   Align           ▸
      Left
      Center
      Right
─────────
Delete             ⌫
```

## Logic

```
when target-area: interaction.pointer.context
  → $menu = interaction.pointer.position(viewport)
    $openPath = []
    focus moves to the first enabled row of the root menu

when row: interaction.pointer.hover
  → logic.after 150ms: $openPath = slice($openPath, 0, level) + (item.children ? [item.id] : [])

when row: ArrowRight if item.children
  → open its submenu; focus moves to the submenu's first row

when row: ArrowLeft if level > 0
  → close this level; focus returns to the parent row

when row: interaction.pointer.press | Enter if item.action
  → actions.invoke(item.action)
    $menu = none

when Escape
  → close the topmost open level; closing the root sets $menu = none

when backdrop: interaction.pointer.press | the window loses focus
  → $menu = none
```

## Core ilkeleri

1. **Tek context event'i:** Sağ tık, touchscreen'de long-press, klavyede menu tuşu ve shift+F10 aynı `interaction.pointer.context` event'ini üretir. Klavyeden gelince position, focus'taki thing'in köşesidir.
2. **Point anchor:** Anchor bir thing'e ya da bir noktaya bağlanabilir. Menu sığmıyorsa sola ya da yukarı flip edilir, yine sığmıyorsa viewport'un içine shift edilir.
3. **Layer stack:** Her submenu yeni bir overlay'dir ve son açılan en üstte çizilir. Escape sadece en üstteki layer'ı kapatır.
4. **Hover intent:** Submenu `logic.after` ile gecikmeli açılır ve kapanır. Pointer açık submenu'ye doğru giderken üst menu'deki başka row'ların üzerinden geçse bile submenu kapanmaz (safe triangle).
5. **Level başına tek submenu:** Aynı level'da yeni bir submenu açılınca önceki ve onun altındakiler kapanır.
6. **Recursion:** `menu` template'i kendini submenu'ler için kullanır; derinliği data belirler. Sonsuz döngüye karşı core bir derinlik sınırı uygular.
7. **Dismiss:** Bir action seçilince, dışarı tıklanınca ya da window focus'u kaybedince tüm menu tree'si kapanır.

## Renderer ilkeleri

1. **Her level ayrı layer:** Shadow'lar üst üste binebilir; sırayı core verir.
2. **Hizalamayı core yapar:** Shortcut'ların sağa hizalanması layout'ta hesaplanır; renderer sadece çizer.
3. **Az yeniden çizim:** Hover hızla gezerken sadece vurgusu değişen row'lar yeniden çizilir.

## Ontology'ye katkısı

`structure` (template, parameters, each, recursion), `logic.after`, `interaction.focus.focused`, `content.text.fill`, `accessibility.relations.popup`, `logic.functions`.

## Agent ile kurulum

Agent bu sample'ı [agent.md](../agent.md)'deki döngüyle kurar: her adımda engine'in sunduğu sonlu seçenekler arasından Jev'e seçtirir ve bir editor komutu verir. Desen kodu yazmaz.

### İstek

> Canvas'a sağ tıklayınca farenin olduğu yerde bir menü açılsın. Cut, Copy, Paste; sonra Arrange, altında Bring to front, Send to back ve Align (Left, Center, Right); en sonda Delete. Paste'ten sonra ve Delete'ten önce ayraç olsun. Kısayollar görünsün, klavyeyle de kullanılabilsin, clipboard boşsa Paste pasif olsun.

### Bağlam

Jev her adımda şu state'e karşı değerlendirir:

- **İstek:** kullanıcının cümlesi, değişmeden.
- **Belge:** o anki belge, `data.schema` ile birlikte agent'ın anlayacağı yapıda: page'ler, thing'ler, property'ler, state'ler, template'ler; package'ın ölçekleri, color variable'ları, asset'leri, type'ları ve contract action'ları. Başlangıçta page boştur.
- **Adımın bağlamı:** seçili thing (`add` ile eklenen thing seçili olur), son komut ve checker sonucu, yarım kalmış değer (ör. kurulmakta olan ifadenin seçilmiş parçaları).
- **Seçenekler engine'den gelir:** `data.schema` ve o anki belgeden üretilir. Jev sadece bu listeden seçer; olmayan bir property, state ya da thing seçemez.
- Choice sonucu seçilen seçenek, olasılıklar ve confidence'tır; tabloda sadece seçilen yazılır. Noul 0..1 arası bir değer döner.
- Aynı isteğin soruları paralel ve aynı state'e karşı değerlendirilir (tabloda 32a–d).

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

Bu tabloya özel:
- 1–35 ve 43–60 arası her satır tek bir Jev isteği ya da text model çağrısıdır; harfli satırlar aynı istekte paralel sorulur. 36–42 ve 61–97 arası satırlar aynı döngüyü gruplar.
- **add + ad:** 2–3'teki add ve 4–8'deki ad döngüsü. Ad belgede varsa Choice ile seçilir, text model çağrılmaz.
- Sample ham sayı ve renk kullanıyor. Package'ın sayıları ölçek adımı (space, size, border, radius, opacity, duration) olarak ve şu color variable'ları tanımladığı varsayılır: `color.surface` #FFFFFF, `color.border-subtle` #E5E5E5, `color.shadow` #00000026, `color.accent` #0D99FF, `color.on-accent` #FFFFFF, `color.text` #111111, `color.text-muted` #999999, `color.text-disabled` #B3B3B3, `color.transparent` #00000000.

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| | **target-area** (tam ayrıntı) | | | |
| 1 | Package hazır mı? (Noul) | `The package defines every type, contract action, design variable, scale, asset and template this request needs.` | `≈ 1` | |
| 2 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `add` | |
| 3 | Nereye? (tek seçenek, Jev'e gitmez) | `page` | `page` | `add(page)` |
| 4 | Hangi işlem? (Choice) | same as 2 | `set` | |
| 5 | Hangi alan? (Choice) | `identity`, `existence`, `geometry`, `layout`, … (23 domains) | `identity` | |
| 6 | Hangi property? (Choice) | `id`, `name`, `role`, `tags`, `metadata` | `name` | |
| 7 | Değer nereden? (tek seçenek, Jev'e gitmez) | `generate with text model` (no texts in the document yet) | `generate with text model` | |
| 8 | Thing'in adı (text model) | | `"target-area"` | `set(identity.name, "target-area")` |
| 9 | Hangi işlem? (Choice) | same as 2 | `set` | |
| 10 | Hangi alan? (Choice) | 23 domains | `state` | |
| 11 | Hangi property? (Choice) | `local`, `derived`, `external`, `binding`, `default`, `persistence`, `synchronization`, `history`, `variables`, `mode` | `local` | |
| 12 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | |
| 13 | State'in adı (text model) | | `"menu"` | |
| 14 | Type? (Choice) | `boolean`, `number`, `text`, `list`, `record`, `point`, `MenuItem`, … | `point` | |
| 15 | Default'un türü? (Choice) | `constant`, `design variable`, `state or parameter`, `runtime value`, `condition`, `match`, `operator`\*, `function`\* | `constant` | |
| 16 | Hangi sabit? (Choice) | `none`, `new record`\* | `none` | |
| 17 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | |
| 18 | State'in adı (text model) | | `"openPath"` | |
| 19 | Type? (Choice) | same as 14 | `list` | |
| 20 | List'in item type'ı? (Choice) | `boolean`, `number`, `text`, `point`, `MenuItem`, … | `text` | |
| 21 | Default'un türü? (Choice) | same as 15 | `constant` | |
| 22 | Hangi sabit? (Choice) | `[]`, `new list`\* | `[]` | |
| 23 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | |
| 24 | State'in adı (text model) | | `"menuItems"` | |
| 25 | Type? (Choice) | same as 14 | `list` | |
| 26 | List'in item type'ı? (Choice) | same as 20 | `MenuItem` | |
| 27 | Default'un türü? (Choice) | same as 15 | `constant` | |
| 28 | Hangi sabit? (Choice) | `[]`, `new list`\* | `new list`\* | |
| 29 | Sonraki item? (Choice) | `add item`, `finish` | `add item` | |
| 30 | "Sıradaki item bir separator." (Noul) | | `0.03` | |
| 31 | Item'ın label'ı (text model) | | `"Cut"` | |
| 32a | "Cut'ın bir shortcut'ı var." (Noul) | | `0.97` | |
| 32b | "Cut bir submenu açıyor." (Noul) | | `0.02` | |
| 32c | "Cut her zaman enabled." (Noul) | | `0.95` | |
| 32d | "Cut'ın bir icon'u var." (Noul) | | `0.08` | |
| 33 | Item'ın id'si (text model) | | `"cut"` | |
| 34 | Shortcut (text model) | | `"⌘X"` | |
| 35 | Hangi action? (Choice) | `cut`, `copy`, `paste`, `bringToFront`, `sendToBack`, `alignLeft`, `alignCenter`, `alignRight`, `delete` | `cut` → `{ id: "cut", label: "Cut", shortcut: "⌘X", action: cut }` | |
| 36 | `Copy` ve `Delete`: 29–35 gibi | | `{ id: "copy", label: "Copy", shortcut: "⌘C", action: copy }`, `{ id: "delete", label: "Delete", shortcut: "⌫", action: delete }` | |
| 37 | `Paste`: 29–35 gibi. 32c düşük çıkar, `enabled` alanı kurulur: `operator`\* → `!=` → `runtime value` → `self` → `system` → `clipboard` → `constant` → `none` | `constant`, `operator`\*, `runtime value`, … | `{ id: "paste", label: "Paste", shortcut: "⌘V", action: paste, enabled: self.system.clipboard != none }` | |
| 38 | İki separator: 30 yüksek çıkar. `type` ilkinde text model'den, ikincisinde mevcut metinlerden; id'ler text model'den | `generate with text model`, existing texts | `{ id: "sep-1", type: "separator" }`, `{ id: "sep-2", type: "separator" }` | |
| 39 | `Arrange` ve `Align`: 32b yüksek çıkar. `children` için 28–42 döngüsü bir seviye içeride | `[]`, `new list`\* | `{ id: "arrange", label: "Arrange", children: [ … ] }`, `{ id: "align", label: "Align", children: [ … ] }` | |
| 40 | `Bring to front`, `Send to back`: 29–35 gibi | | `"⌘]"`, `bringToFront`; `"⌘["`, `sendToBack` | |
| 41 | `Left`, `Center`, `Right`: 29–35 gibi; 32a düşük, shortcut yok | | `alignLeft`, `alignCenter`, `alignRight` | |
| 42 | Sonraki item? (Choice; her seviyenin sonunda, ×3) | `add item`, `finish` | `finish` | |
| 43 | Sonraki entry? (Choice) | `add entry`, `finish` | `finish` | `set(state.local, { $menu: point = none, $openPath: list<text> = [], $menuItems: list<MenuItem> = [ … ] })` |
| 44 | Hangi işlem? (Choice) | same as 2 | `set` | |
| 45 | Hangi alan? (Choice) | 23 domains | `interaction` | |
| 46 | Hangi grup? (Choice) | `pointer`, `gesture`, `keyboard`, `focus`, `cursor` | `pointer` | |
| 47 | Hangi property? (Choice) | `click`, `double-click`, `hover`, `press`, `release`, `move`, `wheel`, `context`, `passthrough` | `context` | |
| 48 | Listeye hangi action eklenir? (Choice) | `set`, `toggle`, `increment`, `focus`, `invoke`, `if`, `after`, …, `finish` | `set` | |
| 49 | Hangi state? (Choice) | `$menu`, `$openPath`, `$menuItems` | `$menu` | |
| 50 | Değerin türü? (Choice) | same as 15 | `runtime value` | |
| 51 | Hangi thing? (tek seçenek, Jev'e gitmez) | `self` | `self` | |
| 52 | Hangi alan? (Choice; sadece `point` type'lı değerler) | `interaction`, `geometry` | `interaction` | |
| 53 | Hangi grup? (Choice) | `pointer`, `gesture` | `pointer` | |
| 54 | Hangi değer? (Choice) | `position`, `delta` | `position` | |
| 55 | Hangi space? (Choice, argument) | `screen`, `viewport`, `world`, `local` | `viewport` | |
| 56 | Listeye hangi action eklenir? (Choice) | same as 48 | `set` | |
| 57 | Hangi state? (Choice) | same as 49 | `$openPath` | |
| 58 | Değerin türü? (Choice) | same as 15 | `constant` | |
| 59 | Hangi sabit? (Choice) | `[]`, `new list`\* | `[]` | |
| 60 | Listeye hangi action eklenir? (Choice) | same as 48 | `finish` | `set(interaction.pointer.context, [set $menu = self.interaction.pointer.position(viewport), set $openPath = []])` |
| | **backdrop** | | | |
| 61 | add + ad | `page`, `inside(target-area)`, `after(target-area)` | `inside(target-area)`, `"backdrop"` | `add(inside(target-area))`, `set(identity.name, "backdrop")` |
| 62 | `existence` → `mounted`; tür `operator`\* → `!=` → `$menu` → `none` | `constant`, `state or parameter`, `operator`\*, `condition`, … | `$menu != none` | `set(existence.mounted, $menu != none)` |
| 63 | `geometry` → `position` → `fixed`; `geometry` → `size` → `fill`; `appearance` → `fill` → `color` (color variable) | position leaves: `relative`, `absolute`, `fixed`, `sticky`, `anchor`, …; `true`, `false`; `color.transparent`, `color.surface`, `color.border-subtle`, … | `true`; `true`; `color.transparent` | `set(geometry.position.fixed, true)`, `set(geometry.size.fill, true)`, `set(appearance.fill.color, var(color.transparent))` |
| 64 | Handler'lar: `interaction` → `pointer` → `press`; `logic` → `when`, koşul `operator`\* → `not` → `runtime value`. Action: `set` → `$menu` → `none` | | `set $menu = none` | `set(interaction.pointer.press, set $menu = none)`, `set(logic.when(not self.system.window.focused), set $menu = none)` |
| | **menu** (template) | | | |
| 65 | add + ad; `structure` → `template` | `page`, `inside(backdrop)`, `after(backdrop)`, …; `true`, `false` | `page`, `"menu"`, `true` | `add(page)`, `set(identity.name, "menu")`, `set(structure.template, true)` |
| 66 | `structure` → `parameters`: ×2 Sonraki entry? → ad (text model) → type (Choice), sonra `finish` | `add entry`, `finish`; `number`, `text`, `list<MenuItem>`, … | `$items: list<MenuItem>`, `$level: number` | `set(structure.parameters, { $items: list<MenuItem>, $level: number })` |
| 67 | `layout` → `flow`; `layout` → `distribution` → `padding` (space scale) | `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free`; `0`, `2`, `4`, `8`, `12`, `16`, `24` | `vertical`; `4` | `set(layout.flow, vertical)`, `set(layout.distribution.padding, 4)` |
| 68 | `geometry` → `size` → `min` → `width` (size scale) | `160`, `200`, `240`, `320` | `200` | `set(geometry.size.min.width, 200)` |
| 69 | `appearance`: `fill` → `color`; `border` → `width` (border scale), `color`, `radius` (radius scale); `effect` → `shadow` (record: `y`, `blur` from the space scale; `color`) | color variables; `1`, `2`; `0`, `4`, `8`, `12` | `color.surface`; `1`, `color.border-subtle`, `8`; `{ y: 8, blur: 24, color: color.shadow }` | `set(appearance.fill.color, var(color.surface))`, `set(appearance.border.width, 1)`, `set(appearance.border.color, var(color.border-subtle))`, `set(appearance.border.radius, 8)`, `set(appearance.effect.shadow, { y: 8, blur: 24, color: var(color.shadow) })` |
| 70 | `interaction` → `focus` → `focus-scope` (record); `accessibility` → `role` | `true`, `false`; navigation symbols; roles | `{ trap: true, navigation: vertical-arrows, typeahead: true }`; `menu` | `set(interaction.focus.focus-scope, { trap: true, navigation: vertical-arrows, typeahead: true })`, `set(accessibility.role, menu)` |
| 71 | `motion` → `transition`: `enter` → alan → from, to (opacity scale) → duration (duration scale) | enter fields: `opacity`, `x`, `y`, `scale`, `duration`; `0`, `0.5`, `1`; `100ms`, `150ms`, `200ms` | `{ enter: { opacity: { from: 0, to: 1 }, duration: 100ms } }` | `set(motion.transition, { enter: { opacity: { from: 0, to: 1 }, duration: 100ms } })` |
| | **entry** | | | |
| 72 | add + ad; `structure` → `each`: `state or parameter` → item adı (text model) | `inside(menu)`; `$items`, `$level` | `inside(menu)`, `"entry"`; `$items as $item` | `add(inside(menu))`, `set(identity.name, "entry")`, `set(structure.each, $items as $item)` |
| | **separator**, **line** | | | |
| 73 | add + ad (ad mevcut metinden); `existence.mounted`: `operator`\* → `==` → `$item` → `type` → existing texts | `inside(entry)`; `"separator"`, `"Cut"`, `"cut"`, … | `"separator"`; `$item.type == "separator"` | `add(inside(entry))`, `set(identity.name, "separator")`, `set(existence.mounted, $item.type == "separator")` |
| 74 | `geometry.size.height` (size scale); `layout.distribution.alignment` | `1`, `9`, `16`, `28`, …; `start`, `center`, `end`, … | `9`; `center` | `set(geometry.size.height, 9)`, `set(layout.distribution.alignment, center)` |
| 75 | line: add + ad; `geometry.size.width`, `geometry.size.height`; `appearance.fill.color` | `inside(separator)`; `fill`, `fit`, size scale; color variables | `fill`, `1`; `color.border-subtle` | `add(inside(separator))`, `set(identity.name, "line")`, `set(geometry.size.width, fill)`, `set(geometry.size.height, 1)`, `set(appearance.fill.color, var(color.border-subtle))` |
| | **row** | | | |
| 76 | add + ad; `existence.mounted` (73 gibi); `identity.id`: `state or parameter` → `$item` → `id` | `after(separator)`, `inside(entry)`, … | `$item.type != "separator"`; `$item.id` | `add(after(separator))`, `set(identity.name, "row")`, `set(existence.mounted, $item.type != "separator")`, `set(identity.id, $item.id)` |
| 77 | `layout.flow`; `layout.distribution` → `gap`, `padding` (record: `horizontal`), `alignment` (space scale); `geometry.size.height` (size scale); `appearance.border.radius` (radius scale) | same scales as 67–69 | `horizontal`; `8`, `{ horizontal: 8 }`, `center`; `28`; `4` | `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.padding, { horizontal: 8 })`, `set(layout.distribution.alignment, center)`, `set(geometry.size.height, 28)`, `set(appearance.border.radius, 4)` |
| 78 | `existence.enabled`: `operator`\* `??` → `$item.enabled` → `true`; `interaction.focus.focusable`; `interaction.focus.autofocus`: `operator`\* `==` | `true`, `false` | `$item.enabled ?? true`; `true`; `$level == 0` | `set(existence.enabled, $item.enabled ?? true)`, `set(interaction.focus.focusable, true)`, `set(interaction.focus.autofocus, $level == 0)` |
| 79 | `appearance.fill.color`: `condition` → koşul `operator`\* `or` → iki operand → iki dal (color variable) | `operator`\*: `or`, `==`, index; color variables | `self.interaction.focus.focused or $openPath[$level] == $item.id ? color.accent : color.transparent` | `set(appearance.fill.color, self.interaction.focus.focused or $openPath[$level] == $item.id ? var(color.accent) : var(color.transparent))` |
| 80 | `accessibility.role`; `accessibility.state`: `expanded` → `condition` | roles | `menuitem`; `{ expanded: $item.children != none ? $openPath[$level] == $item.id : none }` | `set(accessibility.role, menuitem)`, `set(accessibility.state, { expanded: $item.children != none ? $openPath[$level] == $item.id : none })` |
| | **icon**, **label**, **shortcut**, **arrow** | | | |
| 81 | icon: add + ad; `content.vector`: `$item` → `icon`; `geometry.size.width`, `geometry.size.height` (size scale) | `inside(row)` | `$item.icon`; `16`, `16` | `add(inside(row))`, `set(identity.name, "icon")`, `set(content.vector, $item.icon)`, `set(geometry.size.width, 16)`, `set(geometry.size.height, 16)` |
| 82 | label: add + ad; `content.text.value`; `content.text.fill`: `condition`, else dalı yine `condition`; `layout.child.grow` | `after(icon)`; `@row`, `@entry`, `@menu` | `$item.label`; `not @row.existence.enabled ? color.text-disabled : @row.interaction.focus.focused ? color.on-accent : color.text`; `1` | `add(after(icon))`, `set(identity.name, "label")`, `set(content.text.value, $item.label)`, `set(content.text.fill, not @row.existence.enabled ? var(color.text-disabled) : @row.interaction.focus.focused ? var(color.on-accent) : var(color.text))`, `set(layout.child.grow, 1)` |
| 83 | shortcut: add + ad; `content.text.value`; `content.text.fill`: `condition` | `after(label)` | `$item.shortcut`; `@row.interaction.focus.focused ? color.on-accent : color.text-muted` | `add(after(label))`, `set(identity.name, "shortcut")`, `set(content.text.value, $item.shortcut)`, `set(content.text.fill, @row.interaction.focus.focused ? var(color.on-accent) : var(color.text-muted))` |
| 84 | arrow: add + ad; `content.vector` (asset); `existence.visible`: `operator`\* `!=` | `after(shortcut)`; `chevron-right`, … | `chevron-right`; `$item.children != none` | `add(after(shortcut))`, `set(identity.name, "arrow")`, `set(content.vector, chevron-right)`, `set(existence.visible, $item.children != none)` |
| | **submenu** (recursive instance) | | | |
| 85 | add + ad; `structure` → `instance` (template kendini de sunar: `structure.recursion`); argument'lar | `after(arrow)`; `menu` | `"submenu"`; `menu`; `$item.children`; `$level + 1` | `add(after(arrow))`, `set(identity.name, "submenu")`, `set(structure.instance, menu)`, `set(items, $item.children)`, `set(level, $level + 1)` |
| 86 | `existence.mounted`: `operator`\* `==` | | `$openPath[$level] == $item.id` | `set(existence.mounted, $openPath[$level] == $item.id)` |
| 87 | `geometry.position` → `fixed`; `geometry.position` → `anchor` (record): to (thing), placement, offset (space scale), flip | `true`, `false`; `@row`, `@entry`, …; `right-top`, `right-bottom`, …; `-4`, `0`, `4` | `true`; `{ to: @row, placement: right-top, offset: -4, flip: true }` | `set(geometry.position.fixed, true)`, `set(geometry.position.anchor, { to: @row, placement: right-top, offset: -4, flip: true })` |
| | **row**'un popup ilişkisi ve handler'ları | | | |
| 88 | `select`; `accessibility` → `relations` → `popup`: `condition` → thing | `target-area`, …, `row`, …; `@submenu`, … | `row`; `$item.children != none ? @submenu : none` | `select(row)`, `set(accessibility.relations.popup, $item.children != none ? @submenu : none)` |
| 89 | `interaction.pointer.hover`: `after` → duration scale → `set $openPath` → `function`\* `slice` + `operator`\* `+` | `100ms`, `150ms`, `200ms` | `after 150ms do set $openPath = slice($openPath, 0, $level) + ($item.children != none ? [$item.id] : [])` | `set(interaction.pointer.hover, after 150ms do set $openPath = slice($openPath, 0, $level) + ($item.children != none ? [$item.id] : []))` |
| 90 | `interaction` → `keyboard` → `key`: tuş → `if` → iki action | `ArrowRight`, `ArrowLeft`, `Enter`, `Escape`, … | `"ArrowRight"`: `if $item.children != none then [set $openPath = slice($openPath, 0, $level) + [$item.id], focus @submenu]` | `set(interaction.keyboard.key("ArrowRight"), …)` |
| 91 | 90 gibi; focus hedefi `computed thing`\* | | `"ArrowLeft"`: `if $level > 0 then [focus @{$openPath[$level - 1]}, set $openPath = slice($openPath, 0, $level - 1)]` | `set(interaction.keyboard.key("ArrowLeft"), …)` |
| 92 | `interaction.pointer.press` ve `key("Enter")`: aynı değer; `invoke` hedefi `$item` → `action` | | `if $item.action != none then [invoke $item.action, set $menu = none]` | `set(interaction.pointer.press, …)`, `set(interaction.keyboard.key("Enter"), …)` |
| | **menu** (root instance) | | | |
| 93 | add + ad (ad mevcut metinden); `structure.instance`; argument'lar | `after(backdrop)`, `inside(target-area)`, …; `menu`; `$menuItems`, …; `0`, `1` | `"menu"`; `menu`; `$menuItems`; `0` | `add(after(backdrop))`, `set(identity.name, "menu")`, `set(structure.instance, menu)`, `set(items, $menuItems)`, `set(level, 0)` |
| 94 | `existence.mounted` (62 gibi); `geometry.position` → `fixed`; `geometry.position` → `anchor`: to: `function`\* `point` → `$menu.x`, `$menu.y`; placement, flip, shift | `@target-area`, `@backdrop`, `point`, …; `right-bottom`, `right-top`, … | `$menu != none`; `true`; `{ to: point($menu.x, $menu.y), placement: right-bottom, flip: true, shift: true }` | `set(existence.mounted, $menu != none)`, `set(geometry.position.fixed, true)`, `set(geometry.position.anchor, { to: point($menu.x, $menu.y), placement: right-bottom, flip: true, shift: true })` |
| 95 | `key("Escape")`: `if` → `function`\* `count` → `operator`\* `>` → iki dal | | `if count($openPath) > 0 then set $openPath = slice($openPath, 0, count($openPath) - 1) else set $menu = none` | `set(interaction.keyboard.key("Escape"), …)` |
| | **bitti** | | | |
| 96 | Bitti mi? (Noul ×7 ∥ Score; aşağıda) | | | |
| 97 | Hangi işlem? (Choice) | same as 2 | `done` | |

- Sample'daki "focus root menu'nün ilk enabled row'una gider" kısmı context handler'da değil, row'daki `interaction.focus.autofocus` ile kurulur (78). Bu yüzden agent 48'de `focus` seçmez.
- Core ve renderer ilkeleri (tek context event'i, flip ve shift hesabı, layer stack, safe triangle, derinlik sınırı, çizim) engine'in işidir; agent bunlar için komut vermez.

### Text model çağrıları

Text model sadece değerin type'ı text olduğunda ve belgedeki mevcut metinlerden hiçbiri uymadığında çağrılır. Sayılar, renkler, symbol'ler, boolean'lar, state'ler, thing'ler, action'lar ve asset'ler hep Choice ile seçilir.

| Değer | Adet | Neden |
|---|---|---|
| Thing adları (`identity.name`): `target-area`, `backdrop`, `menu`, `entry`, `line`, `row`, `icon`, `label`, `shortcut`, `arrow`, `submenu` | 11 | Serbest metin; engine'in sunabileceği sonlu bir liste yok. `separator` (73) ve ikinci `menu` (93) belgede var, Choice ile seçilir. |
| State, parameter ve item adları: `menu`, `openPath`, `menuItems`, `items`, `level`, `item` | 6 | Aynı neden. |
| Item id'leri | 13 | Serbest metin; `identity.id` ve `$openPath` bunlarla çalışır. |
| Item label'ları | 11 | İstekte geçen adlar; text model istekten çıkarır. |
| Shortcut'lar: `⌘X`, `⌘C`, `⌘V`, `⌘]`, `⌘[`, `⌫` | 6 | Package'ta shortcut listesi yok. |
| `"separator"` | 1 | İlk kullanım. Sonraki kullanımlar (ikinci separator, 73'teki thing adı, 73 ve 76'daki karşılaştırmalar) mevcut metinlerden seçilir. |
| **Toplam** | **48** | |

### Bitti kontrolü

Agent `done` seçmeden önce son belgeye karşı tek istekte, paralel sorar.

**Noul** ifadeleri:

1. "target-area'ya sağ tıklanınca pointer'ın olduğu yerde bir menu açılıyor."
2. "Root menu'de sırayla Cut, Copy, Paste, separator, Arrange, separator ve Delete var."
3. "Arrange'ın submenu'sünde Bring to front, Send to back ve Align; Align'ın submenu'sünde Left, Center ve Right var."
4. "Shortcut'ı olan her row shortcut'ını gösteriyor."
5. "Submenu'ler hover ve ArrowRight ile açılıyor, ArrowLeft ile kapanıyor."
6. "Escape en üstteki seviyeyi, dışarıya tıklamak tüm menu'yü kapatıyor."
7. "Clipboard boşken Paste disabled."

**Score** rubric'i:

- **İstek:** istenen item'lar doğru sırada ve doğru seviyede.
- **Klavye:** yön tuşları, Enter, Escape ve typeahead çalışıyor.
- **Accessibility:** `menu` ve `menuitem` role'leri, `expanded` state'i ve `popup` ilişkisi var.
- **Tutarlılık:** değerler package'ın ölçek ve variable'larından geliyor.

Checker hata vermiyorsa, Noul değerlerinin hepsi yüksekse (örneğin ≥ 0.9) ve Score yeterliyse agent 97'de `done` seçer. Düşük çıkan ifade sonraki adımın bağlamına girer; agent eksiği `select` ve `set` ile kapatır. Eşikler agent'ın ayarıdır.

### Zorlanılan yerler

1. **Template kapsamı.** language.md'ye göre template dışarıdaki `$` değerlerini göremez; engine de bunları template içinde seçenek olarak sunmaz. `menu` template'i target-area'nın `$menu` ve `$openPath` state'lerini okuyup yazıyor (79, 80, 86, 89–92). Tablo sample'a uymak için görünür olduklarını varsayar. Doğru kurgu (parameter ve custom event, ya da state'i template'e taşımak) açık.
2. **Eksik ifade türleri.** agent.md madde 3'teki türler bu sample'a yetmez. Eksikler: `operator`\* (`==`, `!=`, `>`, `and`/`or`/`not`, `??`, index `$openPath[$level]`, list `+`), `function`\* (`point`, `slice`, `count`) ve `computed thing`\* (`@{…}`). List ve record değerlerinin nasıl kurulacağı da tanımlı değil; tablo bunları `new list`\* ve `new record`\* ile, item item ve alan alan kurar (29–42).
3. **Type'lar ve package dosyaları.** `MenuItem` ve `point` type'ları, contract'taki `cut`, `copy`, `paste`, `bringToFront`, `sendToBack`, `alignLeft`, `alignCenter`, `alignRight`, `delete` action'ları ve `chevron-right` asset'i hazır varsayıldı (1). agent.md'nin komutları thing'ler içindir; `types.dsn`'i, `contract.dsn`'i ve `assets/`'i düzenleyen komut yok.
4. **Ham değerler.** Sample sayıları ve renkleri ham yazıyor. Her sayının package'ta bir ölçek adımı, her rengin bir color variable'ı olduğu varsayıldı (9, 200, negatif `-4` ve `150ms` dahil). Bu, agent.md'deki "Token'ı olmayan değerler" açık noktasına bağlıdır. `level: 0`, `$level + 1` ve `slice`'taki `0` ise mantık sayıları; bir tasarım ölçeğinden gelmezler ve nereden seçilecekleri agent.md'de tanımlı değil.
5. **Düz yazı logic.** Tablo şu çevirileri varsayar:
   - "clipboard boş değil" → `self.system.clipboard != none` (37); "window focus'u kaybedince" → `logic.when(not self.system.window.focused)` (64). Ontology'de `system.clipboard` ve `system.window` var ama bu runtime alanları tanımlı değil.
   - "ilk enabled row'a focus" → `interaction.focus.autofocus: $level == 0` (78). Birden çok thing'de autofocus varken ilk enabled olanın focus aldığı varsayılır.
   - "submenu'nün ilk row'una focus" → `focus @submenu` (90). `focus-scope`'lu bir thing'e verilen focus'un ilk enabled row'a geçtiği varsayılır.
   - "Escape en üstteki seviyeyi kapatır" → root menu instance'ında (95); sample handler'ın yerini söylemiyor.
6. **Data'daki action ve ifade.** `invoke $item.action` çağrılacak action'ı data'dan alıyor, oysa engine'in `invoke` seçenekleri contract üyeleri; action referansının bir data değeri olabildiği varsayılır. Paste'in `enabled` ifadesi de `state.local` default'unun içinde; default'un reaktif kaldığı varsayılır.
7. **Adlar.** language.md'de thing'in adı `thing <ad>` satırındadır; burada `identity.name` ile verildiği varsayıldı. Yeni adlar (thing, state, parameter, item) sonlu bir kümeden gelmez; text model'den geldiği varsayıldı. agent.md text model'i sadece text değerleri için anıyor. Sample'da nested instance'ın adı yok; agent `submenu` adını verir ve `accessibility.relations.popup` sample'daki `menu` yerine `@submenu`'yü gösterir.
