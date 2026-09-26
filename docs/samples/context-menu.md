# Sample: Context Menu

Bir alana sağ tıklanınca pointer'ın olduğu yerde açılan menu. Row'larda icon, shortcut ve separator var; bazı row'lar submenu açar ve submenu'ler iç içe gidebilir. Menu kendisi bir iş yapmaz: seçilen row'un id'siyle `choose` custom event'ini emit eder, ne olacağına host `events.on.choose` ile karar verir.

Kod Desen language 1'dir ve canonical formatter'ın yazdığı biçimdedir ([language.md](../language.md), [language/](../language/01-syntax.md)). Package'ın dosyaları:

| Dosya | İçerik |
|---|---|
| `templates/menu.dsn` | bir menu seviyesi; kendini bir row'un submenu'sü olarak yerleştirir |
| `screens/target-area.dsn` | entry screen: sağ tıklanan alan (ör. canvas), menu data'sı, backdrop, root menu ve seçilen komutun çalıştırılması |
| `types.dsn` | `MenuItem` |
| `contract.dsn` | menu komutlarının dokuz action'ı |
| `variables/color.dsn` | 8 renk |
| `package.dsn` | manifest |

Gösterilmeyenler: `assets/vectors/chevron-right.svg` ve `create(action-member, …)`'ın her action için yazdığı gövdesiz `samples/<ad>.dsn` dosyaları (`sample cut` gibi). Action'ların result'u `none` olduğu için editor bu sample'larla hemen başarılı cevap verir.

## `templates/menu.dsn`

```
thing menu
  geometry.size.min.width: 200
  layout.distribution.padding: 4
  appearance.fill.color: var(color.surface)
  appearance.border.width: 1
  appearance.border.color: var(color.border)
  appearance.border.radius: 8
  appearance.effect.shadow: [{ y: 8, blur: 24, color: var(color.shadow) }]
  // clicks, right clicks and arrow keys stay in this level: the parent row and the screen would act on them too
  interaction.pointer.click: stop
  interaction.pointer.context: stop
  interaction.keyboard.key("ArrowEnd"): stop
  interaction.keyboard.key("ArrowStart"): stop
  // Escape bubbles up to the root level: it closes the topmost submenu, or dismisses the menu
  interaction.keyboard.key("Escape"): if $level == 0 then if count($openPath) == 0 then emit dismiss else [
    focus @{last($openPath)},
    set $openPath = slice($openPath, 0, count($openPath) - 1),
  ]
  interaction.focus.autofocus: $level == 0
  interaction.focus.focus-scope.trap: true
  interaction.focus.focus-scope.navigation: vertical-arrows
  interaction.focus.focus-scope.typeahead: true
  state.local: { $hoverTimer: handle<none>? }
  // true while the pointer heads for the open submenu of this level (safe triangle)
  state.derived: { $aiming = @submenu[$openPath[$level] ?? ""].interaction.pointer.approaching ?? false }
  events.custom: [choose: { id: text }, dismiss]
  motion.transition.enter.from: { existence.opacity: 0 }
  motion.transition.enter.duration: 100ms
  accessibility.role: menu
  structure.template: true
  structure.parameters: { $items: list<MenuItem>, $level: number = 0, $openPath: bind list<text> = [] }
  structure.example: { items: [{ id: "cut", label: "Cut", shortcut: "mod+x" }, { id: "paste", label: "Paste", shortcut: "mod+v", enabled: false }, { id: "sep-1", type: separator }, { id: "arrange", label: "Arrange", children: [{ id: "bring-to-front", label: "Bring to front" }] }] }

  thing entry
    structure.each: $items

    thing separator
      existence.mounted: $item.type == separator
      geometry.size.height: 9
      layout.distribution.justification: center

      thing line
        geometry.size.width: fill
        geometry.size.height: 1
        appearance.fill.color: var(color.border)

    thing row
      identity.id: $item.id
      existence.enabled: $item.enabled
      existence.mounted: $item.type != separator
      geometry.size.height: 28
      layout.flow: horizontal
      layout.distribution.gap: 8
      layout.distribution.padding.horizontal: 8
      layout.distribution.alignment: center
      appearance.fill.color: $highlighted ? var(color.primary) : none
      appearance.border.radius: 4
      // Enter and Space arrive here as a keyboard click (C1)
      interaction.pointer.click: if $item.children != none then [
        set $openPath = slice($openPath, 0, $level) + [$item.id],
        focus @submenu,
      ] else emit choose { id: $item.id }
      // ArrowEnd and ArrowStart mirror in rtl, like the end-top placement of the submenu
      interaction.keyboard.key("ArrowEnd"): if $item.children != none then [
        set $openPath = slice($openPath, 0, $level) + [$item.id],
        focus @submenu,
      ]
      interaction.keyboard.key("ArrowStart"): if $level > 0 then [
        focus @{$openPath[$level - 1]},
        set $openPath = slice($openPath, 0, $level - 1),
      ]
      interaction.focus.focusable: true
      state.derived: { $highlighted = self.interaction.focus.focused or $openPath[$level] == $item.id }
      // hover intent: the highlight follows the pointer at once, the submenu 150ms later;
      // rows crossed on the way to the open submenu are skipped
      logic.when(self.interaction.pointer.hovered and not $aiming): [
        focus self,
        cancel $hoverTimer,
        set $hoverTimer = after 150ms do set $openPath = slice($openPath, 0, $level) + ($item.children ? [$item.id] : []),
      ]
      accessibility.role: menuitem
      accessibility.state.expanded: $item.children ? $openPath[$level] == $item.id : none
      accessibility.state.has-popup: $item.children ? menu : none
      accessibility.relations.controls: @submenu

      thing icon
        geometry.size: 16
        content.vector: $item.icon
        content.vector.fill: $highlighted ? var(color.on-primary) : var(color.text)

      // grows, so the shortcuts line up at the end
      thing label
        layout.child.grow: 1
        content.text.value: $item.label
        content.text.fill: not self.existence.enabled ? var(color.text-disabled) : $highlighted ? var(color.on-primary) : var(color.text)

      thing shortcut
        content.text.value: $item.shortcut ? format-shortcut($item.shortcut) : none
        content.text.fill: $highlighted ? var(color.on-primary) : var(color.text-muted)

      thing arrow
        existence.visible: $item.children != none
        content.vector: chevron-right
        content.vector.fill: $highlighted ? var(color.on-primary) : var(color.text-muted)

      // structure.recursion, guarded by existence.mounted: the data sets the depth
      thing submenu
        items: $item.children ?? []
        level: $level + 1
        openPath: $openPath
        existence.mounted: $openPath[$level] == $item.id
        geometry.position: fixed
        geometry.position.anchor.to: @row
        geometry.position.anchor.placement: end-top
        geometry.position.anchor.cross-offset: -4
        geometry.position.anchor.flip: true
        geometry.position.anchor.shift: true
        structure.instance: menu
```

- Bütün seviyeler `$openPath`'in tek bir cell'ini paylaşır: parameter `bind`'dır ve her seviye onu `openPath: $openPath` ile bir sonrakine geçirir. Argument vermeyen bir host'ta template `[]` ile başlayan kendi cell'ini tutar.
- `identity.id: $item.id` row'ları `@{…}` ile bulunur yapar. Escape ve ArrowStart bir üst seviyenin açık row'una focus'u böyle geri verir.
- Template page'i menu'yü `structure.example`'daki dört item'la çizer: disabled bir Paste, bir separator ve submenu ok'u olan bir Arrange. `openPath` boş olduğu için submenu açık değildir.

## `screens/target-area.dsn`

```
// The area that is right-clicked, e.g. the canvas.
thing target-area
  geometry.size: fill
  // right click, long press, the Menu key and Shift+F10 all arrive as this one event
  interaction.pointer.context: [
    set $menu = event.position(viewport),
    set $openPath = [],
  ]
  state.local: { $menu: desen::Point?, $openPath: list<text> = [], $pasting: handle<{ text: text?, files: list<file> }>? }
  state.derived: { $canPaste = plain-text in (self.system.clipboard.formats ?? [plain-text]), $menuItems: list<MenuItem> = [{ id: "cut", label: "Cut", shortcut: "mod+x" }, { id: "copy", label: "Copy", shortcut: "mod+c" }, { id: "paste", label: "Paste", shortcut: "mod+v", enabled: $canPaste }, { id: "sep-1", type: separator }, { id: "arrange", label: "Arrange", children: [{ id: "bring-to-front", label: "Bring to front", shortcut: "mod+]" }, { id: "send-to-back", label: "Send to back", shortcut: "mod+[" }, { id: "align", label: "Align", children: [{ id: "align-left", label: "Left" }, { id: "align-center", label: "Center" }, { id: "align-right", label: "Right" }] }] }, { id: "sep-2", type: separator }, { id: "delete", label: "Delete", shortcut: "Backspace" }] }
  network.response($pasting): [
    if event.result.text != none then invoke paste(text: event.result.text),
    set $pasting = none,
  ]

  // catches presses outside the menu; hit-testing ignores paint, so it needs no fill
  thing backdrop
    existence.mounted: $menu != none
    geometry.position: fixed
    geometry.size: fill
    interaction.pointer.press: set $menu = none
    logic.when(not self.system.window.focused): set $menu = none

  thing menu
    items: $menuItems
    openPath: $openPath
    existence.mounted: $menu != none
    geometry.position: fixed
    geometry.position.anchor.to: $menu
    geometry.position.anchor.placement: end-top
    geometry.position.anchor.flip: true
    geometry.position.anchor.shift: true
    // the template knows no commands: it reports the chosen id, and the screen runs it
    events.on.choose: [
      match event.id { "cut": invoke cut(), "copy": invoke copy(), "paste": set $pasting = invoke system.clipboard.read(), "bring-to-front": invoke bringToFront(), "send-to-back": invoke sendToBack(), "align-left": invoke alignLeft(), "align-center": invoke alignCenter(), "align-right": invoke alignRight(), "delete": invoke delete() },
      set $menu = none,
    ]
    events.on.dismiss: set $menu = none
    structure.instance: menu
```

Formatter declaration değerlerini ve `match`'i hiç kırmaz ([08](../language/08-document-editor.md) §4.5); `state.derived` ve `events.on.choose`'un `match`'i bu yüzden tek satırdır. Menu data'sı, üç seviye:

| Seviye 1 | Seviye 2 | Seviye 3 | Shortcut |
|---|---|---|---|
| Cut | | | `mod+x` |
| Copy | | | `mod+c` |
| Paste (clipboard'da metin yokken disabled) | | | `mod+v` |
| separator | | | |
| Arrange ▸ | Bring to front | | `mod+]` |
| | Send to back | | `mod+[` |
| | Align ▸ | Left, Center, Right | |
| separator | | | |
| Delete | | | `Backspace` |

- `$menuItems` bir derived state'tir: Paste'in `enabled`'ı clipboard'la değişir, bir `state.local` default'u ise sadece mount'ta hesaplanır.
- Paste'in `enabled`'ı `system.clipboard.formats`'tan gelir; bu readout clipboard'un içeriğini açmaz. Metin sadece Paste seçilince `system.clipboard.read` ile okunur. Bu request gesture chain ister; `choose` click'in chain'inde dispatch edildiği için onu karşılar. Cevap `network.response($pasting)`'e gelir ve metin `paste` action'ına gider.
- Root instance `level` argument'ı almaz; default'u `0`'dır.

## `types.dsn`

```
type MenuItem key id
  id: text
  type: separator?
  label: text?
  icon: vector?
  shortcut: text?
  enabled: boolean?
  children: list<MenuItem>?
```

`shortcut` bir chord'dur (`mod+x`); row onu `format-shortcut` ile platformun yazdığı gibi gösterir: macOS'ta ⌘X, diğerlerinde Ctrl+X. `key id`, `structure.each`'in copy key'ini verir.

## `contract.dsn`

```
action alignCenter(): none

action alignLeft(): none

action alignRight(): none

action bringToFront(): none

action copy(): none

action cut(): none

action delete(): none

action paste(text: text): none

action sendToBack(): none
```

## `variables/color.dsn`

```
variables color: color
  surface: #FFFFFF
  border: #E5E5E5
  shadow: #00000026
  primary: #0D99FF
  on-primary: #FFFFFF
  text: #111111
  text-muted: #999999
  text-disabled: #B3B3B3
```

Adlar [button](button.md) sample'ının `surface`, `border`, `primary`, `on-primary` ve `text` adlarıyla aynıdır; `menu` template'ini kullanan bir package bunlara `shadow`, `text-muted` ve `text-disabled`'ı ekler.

## `package.dsn`

```
desen 1

package acme/context-menu
  version: "0.0.0"
  engine: "1.0"
  entry: target-area
```

## Core ilkeleri

1. **Tek context event'i:** Sağ tık, touchscreen'de long-press, klavyede Menu tuşu ve shift+F10 aynı `interaction.pointer.context` event'ini üretir. Klavyeden gelince konum focus'taki thing'in alt-başlangıç köşesidir; handler bu yüzden pointer'ın değil event'in konumunu okur (`event.position(viewport)`). Text input'ta ve seçilebilir metinde aynı event'in built-in'i platformun native edit menüsüdür; başka her menu, bunun gibi, tasarlanır.
2. **Point anchor:** `geometry.position.anchor.to` bir thing ya da bir `desen::Point` alır. Root menu tıklanan noktaya, submenu kendi row'una `end-top` ile bağlanır; submenu'nün `-4` `cross-offset`'i menu'nün üst padding'ini geri alır, böylece ilk row'u onu açan row'la aynı hizadadır. Yatayda sığmayan menu `flip` ile karşı yana geçer, dikeyde `shift` ile viewport'un içine kayar. `end` ve `start` rtl'de aynalanır.
3. **Layer stack:** Her seviye `fixed` bir thing'dir ve overlay stack'te son mount olan en üstte çizilir. Escape sadece en üstteki seviyeyi kapatır.
4. **Hover intent:** Row hover'da focus'u hemen alır; submenu değişikliği `after 150ms` ile gelir ve yeni bir hover bekleyen timer'ı `cancel` eder. Pointer açık submenu'ye doğru giderken üst menu'deki başka row'ların üzerinden geçse bile submenu kapanmaz: submenu'nün `interaction.pointer.approaching`'i bu sırada true'dur ve o row'ların `logic.when`'i tetiklenmez (safe triangle).
5. **Level başına tek submenu:** `$openPath` her seviyenin açık row'unu tutar. Bir seviyede yeni bir submenu açmak `slice` ile o seviyeden derindekileri atar.
6. **Recursion:** `menu` template'i kendini `submenu` olarak yerleştirir; derinliği data belirler. Instance literal olmayan `existence.mounted` ile guard'lıdır (D3303); sonsuz döngüye karşı engine bir derinlik sınırı uygular (R7204).
7. **Dismiss:** Bir komut seçilince, backdrop'a basılınca, window focus'u kaybedince ya da root seviyede Escape'e basılınca bütün menu tree'si kapanır. Focus, focus scope'un `restore`'uyla menu açılmadan önceki yerine döner.
8. **Klavye:** Menu açılınca ilk enabled row focus alır. Yukarı ve aşağı oklar, Home, End ve typeahead focus scope'un built-in'leridir ve disabled row'ları atlar; Tab menu'nün içinde döner. Enter ve Space focus'taki row'a klavye click'i olarak gelir (C1). ArrowEnd submenu'yü açıp ilk row'una girer, ArrowStart kapatıp üst row'a döner. Shortcut'ların görünen biçimi platformu izler.
9. **Menu karar vermez:** Template komutları bilmez ve contract'a dokunamaz ([03](../language/03-things.md) §2.3). Seçilen row'un id'sini `choose` ile bildirir; komutu host çalıştırır ve menu'yü kapatır.

## Renderer ilkeleri

1. **Her level ayrı layer:** Her seviye overlay stack'te ayrı bir `fixed` thing'dir. Shadow'lar üst üste binebilir; sırayı core verir.
2. **Hizalamayı core yapar:** Shortcut'ların sona hizalanması label'ın `layout.child.grow`'uyla layout'ta hesaplanır; renderer sadece çizer.
3. **Az yeniden çizim:** Hover hızla gezerken sadece `$highlighted`'ı değişen row'lar yeniden çizilir.

## Ontology'ye katkısı

`structure` (`template`, `parameters`, `example`, `instance`, `each`, `recursion`), `logic.after`, `logic.when`, `interaction.pointer.approaching`, `interaction.focus.focused`, `interaction.focus.focus-scope`, `geometry.position.anchor`, `content.text.fill`, `accessibility.state.has-popup` ile `accessibility.relations.controls` (`accessibility.relations.popup`'ı gerçekler), `system.clipboard`, `system.window.focused`, `logic.functions`.

## Agent ile kurulum

Agent bu sample'ı [agent.md](../agent.md)'deki döngüyle kurar: her adımda engine'in sunduğu sonlu seçenekler arasından Jev'e seçtirir ve bir editor komutu verir. Desen kodu yazmaz.

### İstek

> Canvas'a sağ tıklayınca farenin olduğu yerde bir menü açılsın. Cut, Copy, Paste; sonra Arrange, altında Bring to front, Send to back ve Align (Left, Center, Right); en sonda Delete. Paste'ten sonra ve Delete'ten önce ayraç olsun. Kısayollar görünsün, klavyeyle de kullanılabilsin, clipboard boşsa Paste pasif olsun.

### Bağlam

Jev her adımda şu state'e karşı değerlendirir:

- **İstek:** kullanıcının cümlesi, değişmeden.
- **Belge:** o anki belge, `data.schema` ile birlikte agent'ın anlayacağı yapıda: page'ler, thing'ler, property'ler, state'ler, template'ler; package'ın token'ları, asset'leri, type'ları ve contract action'ları. Başlangıçta `target-area` entry screen'i açıktır ve root'u boştur; `MenuItem` type'ı, dokuz contract action'ı, `color` collection'ı ve `chevron-right` vector'ü hazırdır.
- **Adımın bağlamı:** seçili thing (`add` ile eklenen thing seçili olur), son komut ve checker sonucu, yarım kalmış değer (ör. kurulmakta olan ifadenin seçilmiş parçaları).
- **Seçenekler engine'den gelir:** `data.schema` ve o anki belgeden üretilir. Jev sadece bu listeden seçer; olmayan bir property, state ya da thing seçemez.
- Choice sonucu seçilen seçenek, olasılıklar ve confidence'tır; tabloda sadece seçilen yazılır. Noul 0..1 arası bir değer döner.
- Aynı isteğin soruları paralel ve aynı state'e karşı değerlendirilir (tabloda 38a–d).
- **Ölçekler:** Sample ham sayılar kullanır; package'ta number ya da length token'ı yoktur. Token'sız bir package'a sunulacak değerler açık bir soru olduğundan ([schema/00](../language/schema/00-model.md) §15.4), engine'in şu adımları sunduğu varsayılır: size `1 9 16 28 200`, space `-4 0 4 8`, radius `4 8`, border width `1`, shadow offset ve blur `8 24`, opacity `0 1`, grow `0 1`, duration `100ms 150ms 200ms`. Her sayı bu adımlardan Choice ile seçilir ve literal olarak yazılır.

### Adımlar

**Tablonun okunuşu** (altı sample'da ortak):

- Bir satır bir ya da birkaç atomik sorudur: `→` sırayla, `∥` aynı istekte paralel sorulur; `×n` soru sayısıdır. Choice seçimi, olasılıkları ve confidence'ı döner; tabloda sadece seçim yazılır.
- Tek seçenekli soru Jev'e gitmez; engine seçeneği doğrudan uygular.
- **İşlem:** [08](../language/08-document-editor.md) §8.3'ün komutları (`open`, `select`, `add`, `set`, `remove`, `create`, `rename` …) ve agent protokolünün `done`'ı. Yeni bir template ya da screen `create` ile kendi dosyası ve page'iyle doğar; bir page `open` ile açılır.
- **Yerleştirme:** `area(page)` (page root'unun son child'ı), `inside(x)`, `before(x)`, `after(x)`. `add` yeni thing'i `thing-<n>` adıyla doğurur ve seçili yapar; anlamlı adı `rename` verir. `set` seçili thing'e uygulanır. Aynı adı taşıyan thing'ler seçeneklerde parent'larıyla ayrılır: `world/node-view`.
- **Property:** alan → grup → leaf; grubu olmayan alanda alan → leaf. Komutun path'i bir satırda durabilen bir entry'dir: leaf, shorthand'li group, alias, mode group, handler ya da declaration ([schema/00](../language/schema/00-model.md) §15.7). language.md'deki `geometry.size.min.height` gibi, `min` ve `max`'ın alanları da path olarak seçilir. Type'ı record olan bir leaf'in değeri tek bir record olarak kurulur. Instance'ta alan listesinde `arguments` da vardır; seçilince template'in parameter'ları sunulur.
- **Değer:** önce türü, sonra parçaları seçilir. [08](../language/08-document-editor.md) §8.6'nın türleri: `constant`, `design variable`, `state or parameter`, `runtime value`, `thing reference`, `operator`, `function`, `condition`, `match`, `text template`, `new list`, `new record`, action slot'larında `action`.
- **Değişken uzunluk:** declaration entry'leri, list item'ları, record alanları ve operand'lar tek tek eklenir; her öğeden önce `add …` / `finish` Choice'u sorulur. `match`'in konusu bir union ise engine her üye için bir kol açar. Declaration record'u (`state.local`, `state.derived`, `structure.parameters`) `finish`'te tek bir `set` ile yazılır; önceki entry'ler sonrakilerin ifadelerinde seçenek olur.
- **Metin:** text bir değerin seçenekleri `generate with text model` ve belgedeki mevcut metinlerdir. Metin belgede varsa (bir ad ya da label) Choice ile seçilir, text model çağrılmaz.
- **Komut sütunu:** değerler okunsun diye [language.md](../language.md) yazımıyla gösterilir. Agent bunları yazmaz; engine seçimlerden kurar. Renkler `var(…)` ile design variable, sayılar Bağlam'daki adımlardan seçilen literal'lerdir. Her komuttan sonra checker çalışır.

Bu tabloya özel:
- Her komuttan önce "Hangi işlem?" Choice'u sorulur. Tabloda satır 2'de görünür; diğer satırlarda seçim `set`'tir ya da hücrede yazılıdır (`create`, `open`, `select`, `add`, `rename`).
- Her text model çağrısından önce "Ad nereden?" ya da "Değer nereden?" Choice'u sorulur; tabloda yazılmaz.
- 1–60 arası satırlar, 29 ve 41–47 dışında, tek bir Jev isteği ya da text model çağrısıdır; harfli satırlar aynı istekte paralel sorulur. 29, 41–47 ve 61–104 arası satırlar birden çok soruyu gruplar.
- **add + ad:** `add(…)` satırsız bir `thing-1` doğurur, `rename(thing-1, …)` ona text model'den gelen adı verir. Önceki `thing-1` yeniden adlandırıldığı için her `add` yine `thing-1` doğurur.

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| | **target-area** (tam ayrıntı) | | | |
| 1 | Package hazır mı? (Noul) | `The package defines every type, contract action, color variable and vector asset this request needs.` | ≈ 1 | — |
| 2 | Hangi işlem? (Choice) | `open`, `select`, `add`, `set`, `remove`, `create`, `rename`, …, `done` | `select` | — |
| 3 | Hangi node? (Choice) | `target-area` (canvas), `MenuItem`, contract members, `color`, manifest, `none` | `target-area` | `select(target-area)` |
| 4 | Hangi alan? (Choice) | `identity`, `existence`, `geometry`, `layout`, … (23 domains) | `geometry` | — |
| 5 | Hangi grup? (Choice) | `position`, `size`, `transform`, `space` | `size` | — |
| 6 | Hangi property? (Choice) | `size` (shorthand: `width`, `height`), `width`, `height`, `min`, `max`, `aspect-ratio` | `size` | — |
| 7 | Hangi değer? (Choice) | `fill`, `fit`, size steps | `fill` | `set(geometry.size, fill)` |
| 8 | Hangi alan? (Choice) | 23 domains | `state` | — |
| 9 | Hangi property? (Choice) | `local`, `derived`, `persistence`, `history`, `mode` | `local` | — |
| 10 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 11 | State'in adı (text model) | — | `menu` | — |
| 12 | Type? (Choice) | `boolean`, `number`, `text`, `list`, `record`, `desen::Point`, `MenuItem`, … | `desen::Point` | — |
| 13 | `none` alabilir mi? (Choice) | `required`, `or none` | `or none` | — |
| 14 | Default? (Choice) | `no default` (cell `none` ile başlar), `constant`, `state or parameter`, `runtime value`, … | `no default` | — |
| 15 | Sonraki entry? (Choice) | same as 10 | `add entry` | — |
| 16 | State'in adı (text model) | — | `openPath` | — |
| 17 | Type? (Choice) | same as 12 | `list` | — |
| 18 | List'in item type'ı? (Choice) | `boolean`, `number`, `text`, `desen::Point`, `MenuItem`, … | `text` | — |
| 19 | `none` alabilir mi? (Choice) | same as 13 | `required` | — |
| 20 | Default'un türü? (Choice) | `constant`, `state or parameter`, `runtime value`, `operator`, `function`, `new list` | `constant` | — |
| 21 | Hangi sabit? (tek seçenek, Jev'e gitmez) | `[]` | `[]` | — |
| 22 | Sonraki entry? (Choice) | same as 10 | `finish` | `set(state.local, { $menu: desen::Point?, $openPath: list<text> = [] })` |
| 23 | Hangi alan? (Choice) | 23 domains | `state` | — |
| 24 | Hangi property? (Choice) | `derived`, `persistence`, `history`, `mode` (`local` artık var, sunulmaz) | `derived` | — |
| 25 | Sonraki entry? (Choice) | same as 10 | `add entry` | — |
| 26 | Derived state'in adı (text model) | — | `canPaste` | — |
| 27 | Değerin türü? (Choice) | `constant`, `design variable`, `state or parameter`, `runtime value`, `thing reference`, `operator`, `function`, `condition`, `match`, `new list`, `new record` | `operator` | — |
| 28 | Hangi operatör? (Choice) | `==`, `!=`, `<`, `>`, `in`, `not in`, `and`, `or`, `not`, `??`, … | `in` | — |
| 29 | Operand'lar (Choice ×10) | kinds as 27; readouts whose type is a list: `system.clipboard.formats`, `interaction.keyboard.held`, …; symbols `plain-text`, `files`, `payload` | sağ: `operator` → `??` → `runtime value` → `self` → `system` → `clipboard` → `formats`, sonra `new list` → `plain-text`; sol: `constant` → `plain-text` | — |
| 30 | Sonraki entry? (Choice) | same as 10 | `add entry` | — |
| 31 | Derived state'in adı (text model) | — | `menuItems` | — |
| 32 | Type? (Choice) | same as 12 | `list` | — |
| 33 | List'in item type'ı? (Choice) | same as 18 | `MenuItem` | — |
| 34 | Değerin türü? (Choice) | same as 27 | `new list` | — |
| 35 | Sonraki item? (Choice) | `add item`, `finish` | `add item` | — |
| 36 | "Sıradaki item bir separator." (Noul) | — | `0.03` | — |
| 37 | Item'ın label'ı (text model) | — | `"Cut"` | — |
| 38a | "Cut'ın bir shortcut'ı var." (Noul) | — | `0.97` | — |
| 38b | "Cut bir submenu açıyor." (Noul) | — | `0.02` | — |
| 38c | "Cut her zaman enabled." (Noul) | — | `0.95` | — |
| 38d | "Cut'ın bir icon'u var." (Noul) | — | `0.08` | — |
| 39 | Item'ın id'si (text model) | — | `"cut"` | — |
| 40 | Shortcut'ın chord'u (text model) | — | `"mod+x"` → `{ id: "cut", label: "Cut", shortcut: "mod+x" }` | — |
| 41 | `Copy` ve `Delete`: 35–40 gibi | — | `{ id: "copy", label: "Copy", shortcut: "mod+c" }`, `{ id: "delete", label: "Delete", shortcut: "Backspace" }` | — |
| 42 | `Paste`: 35–40 gibi. 38c düşük çıkar, `enabled` alanı kurulur: `state or parameter` → `$canPaste` | `constant`, `state or parameter`, `operator`, … | `{ id: "paste", label: "Paste", shortcut: "mod+v", enabled: $canPaste }` | — |
| 43 | İki separator: 36 yüksek çıkar. `type` alanı tek seçeneklidir; id'ler text model'den | `separator` | `{ id: "sep-1", type: separator }`, `{ id: "sep-2", type: separator }` | — |
| 44 | `Arrange` ve `Align`: 38b yüksek çıkar. `children` için 34–47 döngüsü bir seviye içeride | `new list` | `{ id: "arrange", label: "Arrange", children: [ … ] }`, `{ id: "align", label: "Align", children: [ … ] }` | — |
| 45 | `Bring to front`, `Send to back`: 35–40 gibi | — | `"bring-to-front"`, `"mod+]"`; `"send-to-back"`, `"mod+["` | — |
| 46 | `Left`, `Center`, `Right`: 35–39 gibi; 38a düşük, shortcut yok | — | `"align-left"`, `"align-center"`, `"align-right"` | — |
| 47 | Sonraki item? (Choice; her seviyenin sonunda, ×3), sonra Sonraki entry? (Choice) | `add item`, `finish`; `add entry`, `finish` | `finish`; `finish` | `set(state.derived, { $canPaste = plain-text in (self.system.clipboard.formats ?? [plain-text]), $menuItems: list<MenuItem> = [ … ] })` |
| 48 | Hangi alan? (Choice) | 23 domains | `interaction` | — |
| 49 | Hangi grup? (Choice) | `pointer`, `gesture`, `keyboard`, `focus`, `cursor` | `pointer` | — |
| 50 | Hangi property? (Choice) | `click`, `double-click`, `hover`, `press`, `release`, `move`, `wheel`, `context`, `passthrough` | `context` | — |
| 51 | Listeye hangi action eklenir? (Choice) | `set`, `toggle`, `increment`, `focus`, `invoke`, `emit`, `if`, `after`, …, `finish` | `set` | — |
| 52 | Hangi state? (Choice) | `$menu`, `$openPath` | `$menu` | — |
| 53 | Değerin türü? (Choice) | `constant`, `state or parameter`, `runtime value`, `condition`, `operator`, `function` | `state or parameter` | — |
| 54 | Hangi değer? (Choice; type'ı `desen::Point` olanlar, event alanları dahil) | `$menu`, `event.position`, `event.delta` | `event.position` | — |
| 55 | Hangi space? (Choice, argument) | `screen`, `viewport`, `world`, `local`, things | `viewport` | — |
| 56 | Listeye hangi action eklenir? (Choice) | same as 51 | `set` | — |
| 57 | Hangi state? (Choice) | same as 52 | `$openPath` | — |
| 58 | Değerin türü? (Choice) | same as 53 | `constant` | — |
| 59 | Hangi sabit? (tek seçenek, Jev'e gitmez) | `[]` | `[]` | — |
| 60 | Listeye hangi action eklenir? (Choice) | same as 51 | `finish` | `set(interaction.pointer.context, [set $menu = event.position(viewport), set $openPath = []])` |
| | **backdrop** | | | |
| 61 | add + ad | `area(target-area)` | `area(target-area)`; `backdrop` | `add(area(target-area))`, `rename(thing-1, backdrop)` |
| 62 | `existence` → `mounted`; tür `operator` → `!=` → `$menu` → `none` | `constant`, `state or parameter`, `operator`, `condition`, … | `$menu != none` | `set(existence.mounted, $menu != none)` |
| 63 | `geometry` → `position` (mode group); `geometry` → `size` | `relative`, `absolute`, `fixed`, `sticky`; `fill`, `fit`, size steps | `fixed`; `fill` | `set(geometry.position, fixed)`, `set(geometry.size, fill)` |
| 64 | Handler'lar: `interaction` → `pointer` → `press`; `logic` → `when`, koşul `operator` → `not` → `runtime value` → `self` → `system` → `window` → `focused`. Action: `set` → `$menu` → `none` | — | `set $menu = none` | `set(interaction.pointer.press, set $menu = none)`, `set(logic.when(not self.system.window.focused), set $menu = none)` |
| | **menu** (template) | | | |
| 65 | `create` → kind → ad (text model); `open`; `select` | `screen`, `template`, `type`, …; pages `menu`, `target-area`; canvas nodes of `menu` | `template`, `menu`; `menu`; `menu` | `create(template, menu, none)`, `open(menu)`, `select(menu)` |
| 66 | `structure` → `parameters`: ×3 Sonraki entry? → ad (text model) → type → default, sonra `finish` | `add entry`, `finish`; `number`, `text`, `list<MenuItem>`, `bind …`, …; `no default`, constants | `$items: list<MenuItem>`; `$level: number = 0`; `$openPath: bind list<text> = []` | `set(structure.parameters, { $items: list<MenuItem>, $level: number = 0, $openPath: bind list<text> = [] })` |
| 67 | `structure` → `example`: `items` alanı → `new list` → 4 item, 35–46'daki gibi; metinler belgede var | fields: `items`, `level`, `openPath`; existing texts | Cut; Paste, `enabled: false`; `sep-1`; Arrange ve bir child | `set(structure.example, { items: [{ id: "cut", label: "Cut", shortcut: "mod+x" }, …] })` |
| 68 | `events` → `custom`: ×2 Sonraki entry? → ad (text model) → payload (`none` ya da `new record type`: alan adı text model'den, type Choice), sonra `finish` | `add entry`, `finish`; `text`, `number`, … | `choose: { id: text }`; `dismiss` | `set(events.custom, [choose: { id: text }, dismiss])` |
| 69 | `layout` → `distribution` → `padding`; `geometry` → `size` → `min` → `width`. `layout.flow`'un default'u `vertical`'dır; satırı yazılmaz | space steps; size steps | `4`; `200` | `set(layout.distribution.padding, 4)`, `set(geometry.size.min.width, 200)` |
| 70 | `appearance`: `fill` → `color`; `border` → `width`, `color`, `radius`; `effect` → `shadow` (`new list` → record: `y`, `blur`, `color`) | color variables; border width `1`; radius `4`, `8`; shadow `8`, `24` | `color.surface`; `1`, `color.border`, `8`; `[{ y: 8, blur: 24, color: var(color.shadow) }]` | `set(appearance.fill.color, var(color.surface))`, `set(appearance.border.width, 1)`, `set(appearance.border.color, var(color.border))`, `set(appearance.border.radius, 8)`, `set(appearance.effect.shadow, [{ y: 8, blur: 24, color: var(color.shadow) }])` |
| 71 | `interaction` → `focus` → `autofocus` (`operator` → `==` → `$level` → `0`); `focus-scope` → `trap`, `navigation`, `typeahead`; `accessibility` → `role` | `true`, `false`; `horizontal-arrows`, `vertical-arrows`, `arrows`, `grid`; roles | `$level == 0`; `true`, `vertical-arrows`, `true`; `menu` | `set(interaction.focus.autofocus, $level == 0)`, `set(interaction.focus.focus-scope.trap, true)`, `set(interaction.focus.focus-scope.navigation, vertical-arrows)`, `set(interaction.focus.focus-scope.typeahead, true)`, `set(accessibility.role, menu)` |
| 72 | `motion` → `transition` → `enter` → `from` (path map: `existence.opacity` → `0`), `duration` | animatable paths; opacity `0`, `1`; duration steps | `{ existence.opacity: 0 }`; `100ms` | `set(motion.transition.enter.from, { existence.opacity: 0 })`, `set(motion.transition.enter.duration, 100ms)` |
| | **entry** | | | |
| 73 | add + ad; `structure` → `each`: source, `as`'sız (alias `$item`) | `inside(menu)`; `$items`; `as` yok, `as` ve bir ad | `inside(menu)`, `entry`; `$items` | `add(inside(menu))`, `rename(thing-1, entry)`, `set(structure.each, $items)` |
| | **separator**, **line** | | | |
| 74 | add + ad; `existence.mounted`: `operator` → `==` → `$item` → `type` → üye | `inside(entry)`; `separator` | `inside(entry)`, `separator`; `$item.type == separator` | `add(inside(entry))`, `rename(thing-1, separator)`, `set(existence.mounted, $item.type == separator)` |
| 75 | `geometry.size.height`; `layout.distribution.justification` | size steps; `start`, `center`, `end` | `9`; `center` | `set(geometry.size.height, 9)`, `set(layout.distribution.justification, center)` |
| 76 | line: add + ad; `geometry.size.width`, `geometry.size.height`; `appearance.fill.color` | `inside(separator)`; `fill`, `fit`, size steps; color variables | `line`; `fill`, `1`; `color.border` | `add(inside(separator))`, `rename(thing-1, line)`, `set(geometry.size.width, fill)`, `set(geometry.size.height, 1)`, `set(appearance.fill.color, var(color.border))` |
| | **row** | | | |
| 77 | add + ad; `existence.mounted` (74 gibi, `!=`); `identity.id`: `$item` → `id`; `existence.enabled`: `$item` → `enabled` | `after(separator)`, `inside(entry)`, … | `after(separator)`, `row`; `$item.type != separator`; `$item.id`; `$item.enabled` | `add(after(separator))`, `rename(thing-1, row)`, `set(existence.mounted, $item.type != separator)`, `set(identity.id, $item.id)`, `set(existence.enabled, $item.enabled)` |
| 78 | `geometry.size.height`; `layout.flow`; `layout.distribution` → `gap`, `padding` → `horizontal` (alias), `alignment`; `appearance.border.radius`; `interaction.focus.focusable`; `accessibility.role` | steps; flows; alignments; roles | `28`; `horizontal`; `8`, `8`, `center`; `4`; `true`; `menuitem` | `set(geometry.size.height, 28)`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 8)`, `set(layout.distribution.padding.horizontal, 8)`, `set(layout.distribution.alignment, center)`, `set(appearance.border.radius, 4)`, `set(interaction.focus.focusable, true)`, `set(accessibility.role, menuitem)` |
| 79 | `state` → `derived`: ad (text model); `operator` `or` → `runtime value` `self.interaction.focus.focused` → `operator` `==` → index `$openPath[$level]` → `$item.id` | runtime values of type `boolean`; states and parameters | `$highlighted = self.interaction.focus.focused or $openPath[$level] == $item.id` | `set(state.derived, { $highlighted = self.interaction.focus.focused or $openPath[$level] == $item.id })` |
| 80 | `appearance.fill.color`: `condition` → `$highlighted` → iki dal | color variables, `none` | `$highlighted ? var(color.primary) : none` | `set(appearance.fill.color, $highlighted ? var(color.primary) : none)` |
| 81 | `accessibility` → `state` → `expanded`, `has-popup`: `condition`, test `$item.children` | `true`, `false`, `none`; `menu`, `listbox`, `tree`, `grid`, `dialog` | `$item.children ? $openPath[$level] == $item.id : none`; `$item.children ? menu : none` | `set(accessibility.state.expanded, …)`, `set(accessibility.state.has-popup, …)` |
| | **icon**, **label**, **shortcut**, **arrow** | | | |
| 82 | icon: add + ad; `geometry.size`; `content.vector`: `$item` → `icon`; `content.vector.fill`: `condition` | `inside(row)`; size steps; color variables | `icon`; `16`; `$item.icon`; `$highlighted ? var(color.on-primary) : var(color.text)` | `add(inside(row))`, `rename(thing-1, icon)`, `set(geometry.size, 16)`, `set(content.vector, $item.icon)`, `set(content.vector.fill, $highlighted ? var(color.on-primary) : var(color.text))` |
| 83 | label: add + ad; `layout.child.grow`; `content.text.value`; `content.text.fill`: `condition`, else dalı yine `condition` | `after(icon)`; grow steps; runtime values: `self.existence.enabled`, … | `label`; `1`; `$item.label`; `not self.existence.enabled ? var(color.text-disabled) : $highlighted ? var(color.on-primary) : var(color.text)` | `add(after(icon))`, `rename(thing-1, label)`, `set(layout.child.grow, 1)`, `set(content.text.value, $item.label)`, `set(content.text.fill, …)` |
| 84 | shortcut: add + ad; `content.text.value`: `condition` → test `$item.shortcut` → `function` → `format-shortcut` → `$item.shortcut`, else `none`; `content.text.fill`: `condition` | `after(label)`; functions whose result is `text`: `format-shortcut`, `lower`, `trim`, … | `shortcut`; `$item.shortcut ? format-shortcut($item.shortcut) : none`; `$highlighted ? var(color.on-primary) : var(color.text-muted)` | `add(after(label))`, `rename(thing-1, shortcut)`, `set(content.text.value, …)`, `set(content.text.fill, …)` |
| 85 | arrow: add + ad; `existence.visible`: `operator` `!=`; `content.vector` (asset); `content.vector.fill` | `after(shortcut)`; `chevron-right`, `$item.icon` | `arrow`; `$item.children != none`; `chevron-right`; `$highlighted ? var(color.on-primary) : var(color.text-muted)` | `add(after(shortcut))`, `rename(thing-1, arrow)`, `set(existence.visible, $item.children != none)`, `set(content.vector, chevron-right)`, `set(content.vector.fill, …)` |
| | **submenu** (recursive instance) | | | |
| 86 | add + ad; `structure` → `instance` (template kendini de sunar: `structure.recursion`); argument'lar: `items` (`operator` `??`), `level` (`operator` `+`), `openPath` (lvalue) | `after(arrow)`; templates: `menu`; lvalues: `$openPath` | `submenu`; `menu`; `$item.children ?? []`; `$level + 1`; `$openPath` | `add(after(arrow))`, `rename(thing-1, submenu)`, `set(structure.instance, menu)`, `set(items, $item.children ?? [])`, `set(level, $level + 1)`, `set(openPath, $openPath)` |
| 87 | `existence.mounted`: `operator` `==` | — | `$openPath[$level] == $item.id` | `set(existence.mounted, $openPath[$level] == $item.id)` |
| 88 | `geometry.position` (mode group); `geometry.position.anchor` → `to` (thing), `placement`, `cross-offset`, `flip`, `shift` | `relative`, `absolute`, `fixed`, `sticky`; `@row`, `@entry`, `@menu`, …; `Placement` members; ±space steps; `true`, `false` | `fixed`; `@row`, `end-top`, `-4`, `true`, `true` | `set(geometry.position, fixed)`, `set(geometry.position.anchor.to, @row)`, `set(geometry.position.anchor.placement, end-top)`, `set(geometry.position.anchor.cross-offset, -4)`, `set(geometry.position.anchor.flip, true)`, `set(geometry.position.anchor.shift, true)` |
| | **menu** root'unun state'i ve handler'ları | | | |
| 89 | `select`; `state.local`: `$hoverTimer` → `handle<none>` → `or none` → `no default`; `state.derived`: `$aiming` = `thing reference` `@submenu` → copy key `$openPath[$level] ?? ""` → `runtime value` `interaction.pointer.approaching`, `?? false` | canvas nodes; types; things: `@submenu[…]`, `@row[…]`, …; readouts of type `boolean` | `menu`; `$hoverTimer: handle<none>?`; `$aiming = @submenu[$openPath[$level] ?? ""].interaction.pointer.approaching ?? false` | `select(menu)`, `set(state.local, { $hoverTimer: handle<none>? })`, `set(state.derived, { $aiming = … })` |
| 90 | `interaction.pointer.click`, `interaction.pointer.context`, `interaction.keyboard.key("ArrowEnd")`, `interaction.keyboard.key("ArrowStart")`: action `stop` | key names: `ArrowUp`, `ArrowDown`, `ArrowStart`, `ArrowEnd`, `Enter`, `Escape`, …; actions | `stop` ×4 | `set(interaction.pointer.click, stop)`, `set(interaction.pointer.context, stop)`, `set(interaction.keyboard.key("ArrowEnd"), stop)`, `set(interaction.keyboard.key("ArrowStart"), stop)` |
| 91 | `key("Escape")`: `if` → `$level == 0` → `if` → `function` `count` → `== 0` → `emit` → `dismiss`; `else` → list: `focus` → `thing reference` `@{…}` → `function` `last`; `set $openPath` → `function` `slice` | — | `if $level == 0 then if count($openPath) == 0 then emit dismiss else [focus @{last($openPath)}, set $openPath = slice($openPath, 0, count($openPath) - 1)]` | `set(interaction.keyboard.key("Escape"), …)` |
| | **row**'un handler'ları ve popup ilişkisi | | | |
| 92 | `select`; `accessibility` → `relations` → `controls` (thing) | canvas nodes; `@submenu`, `@icon`, … | `entry["cut"]/row`; `@submenu` | `select(entry["cut"]/row)`, `set(accessibility.relations.controls, @submenu)` |
| 93 | `logic` → `when`: koşul `and` → `self.interaction.pointer.hovered` → `not` → `$aiming`; değer: `focus` → `self`, `cancel` → `$hoverTimer`, `set $hoverTimer` → `after` → duration → `set $openPath` → `function` `slice` + `operator` `+` → `condition` | duration `100ms`, `150ms`, `200ms` | `[focus self, cancel $hoverTimer, set $hoverTimer = after 150ms do set $openPath = slice($openPath, 0, $level) + ($item.children ? [$item.id] : [])]` | `set(logic.when(self.interaction.pointer.hovered and not $aiming), …)` |
| 94 | `interaction` → `keyboard` → `key`: tuş → `if` → `$item.children != none` → list: `set $openPath`, `focus` → `@submenu` | `ArrowUp`, `ArrowDown`, `ArrowStart`, `ArrowEnd`, `ArrowLeft`, `ArrowRight`, `Enter`, `Escape`, … | `"ArrowEnd"`: `if $item.children != none then [set $openPath = slice($openPath, 0, $level) + [$item.id], focus @submenu]` | `set(interaction.keyboard.key("ArrowEnd"), …)` |
| 95 | 94 gibi; focus hedefi `thing reference` `@{…}` | — | `"ArrowStart"`: `if $level > 0 then [focus @{$openPath[$level - 1]}, set $openPath = slice($openPath, 0, $level - 1)]` | `set(interaction.keyboard.key("ArrowStart"), …)` |
| 96 | `interaction.pointer.click`: 94'ün `if`'i, `else` → `emit` → `choose` → payload `id` → `$item.id` | custom events in scope: `choose`, `dismiss` | `if $item.children != none then [ … ] else emit choose { id: $item.id }` | `set(interaction.pointer.click, …)` |
| | **menu** (root instance) | | | |
| 97 | `open`; add + ad; `structure.instance`; argument'lar | pages; `after(backdrop)`, `area(target-area)`, …; templates: `menu`; `$menuItems`, …; lvalues: `$openPath` | `target-area`; `after(backdrop)`, `menu`; `menu`; `$menuItems`; `$openPath` | `open(target-area)`, `add(after(backdrop))`, `rename(thing-1, menu)`, `set(structure.instance, menu)`, `set(items, $menuItems)`, `set(openPath, $openPath)` |
| 98 | `existence.mounted` (62 gibi); `geometry.position`; `geometry.position.anchor` → `to`, `placement`, `flip`, `shift` | `$menu`, `@backdrop`, …; `Placement` members; `true`, `false` | `$menu != none`; `fixed`; `$menu`, `end-top`, `true`, `true` | `set(existence.mounted, $menu != none)`, `set(geometry.position, fixed)`, `set(geometry.position.anchor.to, $menu)`, `set(geometry.position.anchor.placement, end-top)`, `set(geometry.position.anchor.flip, true)`, `set(geometry.position.anchor.shift, true)` |
| 99 | `events` → `on` → event; action `set` → `$menu` → `none` | the template's events: `choose`, `dismiss` | `dismiss`; `set $menu = none` | `set(events.on.dismiss, set $menu = none)` |
| 100 | `select`; `state.local`'e bir entry: ad (text model) → type (Choice ×5: `handle` → `new record type` → `text?`, `list<file>`) → `or none` → `no default` | canvas nodes; types | `target-area`; `$pasting: handle<{ text: text?, files: list<file> }>?` | `select(target-area)`, `set(state.local:$pasting, { $pasting: handle<{ text: text?, files: list<file> }>? })` |
| 101 | `network` → `response`: key → list: `if` → `event.result.text != none` → `invoke` → `paste` → `text: event.result.text`; `set $pasting = none` | handles in scope: `$pasting`; contract actions | `[if event.result.text != none then invoke paste(text: event.result.text), set $pasting = none]` | `set(network.response($pasting), …)` |
| 102 | `select`; `events.on.choose`: list → `match` → konu `event.id` → ×9 kol: desen (mevcut metinler) → `invoke` → contract action; `paste` kolunda `set` → `$pasting` → `invoke` → `system.clipboard.read`; sonra `set $menu = none` | patterns: item ids, `_`; `alignCenter`, `alignLeft`, `alignRight`, `bringToFront`, `copy`, `cut`, `delete`, `paste`, `sendToBack`; requests: `system.clipboard.read`, … | `menu`; `[match event.id { "cut": invoke cut(), …, "delete": invoke delete() }, set $menu = none]` | `select(menu)`, `set(events.on.choose, …)` |
| | **bitti** | | | |
| 103 | Bitti mi? (Noul ×8 ∥ Score; aşağıda) | | | |
| 104 | Hangi işlem? (Choice) | same as 2 | `done` | |

- Sample'daki "focus root menu'nün ilk enabled row'una gider" kısmı context handler'da değil, template root'undaki `interaction.focus.autofocus: $level == 0` ile kurulur (71). Root focusable değildir ama bir focus scope'tur; autofocus onun entry'sine, yani ilk enabled row'a gider ([06](../language/06-behavior.md) §7.3). Bu yüzden agent 51'de `focus` seçmez.
- Root instance'ın `level` argument'ı yazılmaz, çünkü default'u `0`'dır ve editor default'a eşit argument yazmaz ([08](../language/08-document-editor.md) §8.10). Backdrop'un fill'i de yoktur: hit-testing boyamaya bakmaz ([06](../language/06-behavior.md) §4.12).
- Core ve renderer ilkeleri (tek context event'i, flip ve shift hesabı, layer stack, `approaching`'in üçgeni, derinlik sınırı, çizim) engine'in işidir; agent bunlar için komut vermez.

### Text model çağrıları

Text model sadece değerin type'ı text olduğunda ya da yeni bir ad gerektiğinde, belgedeki mevcut metinlerden hiçbiri uymadığında çağrılır. Sayılar, renkler, symbol'ler, boolean'lar, state'ler, thing'ler, action'lar ve asset'ler hep Choice ile seçilir.

| Değer | Adet | Neden |
|---|---|---|
| Template ve thing adları: `menu` (template), `backdrop`, `entry`, `separator`, `line`, `row`, `icon`, `label`, `shortcut`, `arrow`, `submenu`, `menu` (instance) | 12 | Serbest metin; bir adın seçenekleri engine'in önerisi ve text model'dir ([08](../language/08-document-editor.md) §8.5). Belgede geçen bir symbol ya da template adı (`separator`, `menu`) ad seçeneği olmaz. |
| State, derived state ve parameter adları: `menu`, `openPath`, `canPaste`, `menuItems`, `items`, `level`, `openPath`, `hoverTimer`, `aiming`, `highlighted`, `pasting` | 11 | Aynı neden. Template'in `openPath` parameter'ı screen'deki state'le aynı adı taşısa da başka bir dosyada yeni bir addır. |
| Custom event adları ve payload alanı: `choose`, `dismiss`, `id` | 3 | Aynı neden. |
| Item id'leri | 13 | Serbest metin; `identity.id`, `$openPath` ve `choose`'un kolları bunlarla çalışır. |
| Item label'ları | 11 | İstekte geçen adlar; text model istekten çıkarır. |
| Shortcut chord'ları: `mod+x`, `mod+c`, `mod+v`, `mod+]`, `mod+[`, `Backspace` | 6 | `MenuItem.shortcut` bir `text`'tir, bu yüzden engine chord kurucusunu sunmaz. Görünen biçimi `format-shortcut` yazar. |
| **Toplam** | **56** | |

`structure.example`'ın metinleri (67) ve `choose`'un kol desenleri (102) belgede zaten vardır; Choice ile seçilir. `separator` bir `MenuItem.type` üyesidir.

### Bitti kontrolü

Agent `done` seçmeden önce son belgeye karşı tek istekte, paralel sorar.

**Noul** ifadeleri:

1. "target-area'ya sağ tıklanınca pointer'ın olduğu yerde bir menu açılıyor."
2. "Root menu'de sırayla Cut, Copy, Paste, separator, Arrange, separator ve Delete var."
3. "Arrange'ın submenu'sünde Bring to front, Send to back ve Align; Align'ın submenu'sünde Left, Center ve Right var."
4. "Shortcut'ı olan her row shortcut'ını gösteriyor."
5. "Submenu'ler hover, click ve ArrowEnd ile açılıyor, ArrowStart ile kapanıyor."
6. "Escape en üstteki seviyeyi, dışarıya tıklamak tüm menu'yü kapatıyor."
7. "Clipboard'da metin yokken Paste disabled."
8. "Seçilen komut contract'taki action'ını çağırıyor ve menu kapanıyor."

**Score** rubric'i:

- **İstek:** istenen item'lar doğru sırada ve doğru seviyede.
- **Klavye:** yön tuşları, Enter, Escape ve typeahead çalışıyor.
- **Accessibility:** `menu` ve `menuitem` role'leri, `expanded` ve `has-popup` state'leri ve `controls` ilişkisi var.
- **Tutarlılık:** renkler package'ın variable'larından, sayılar sunulan adımlardan geliyor.

Checker hata vermiyorsa, Noul değerlerinin hepsi yüksekse (örneğin ≥ 0.9) ve Score yeterliyse agent 104'te `done` seçer. Düşük çıkan ifade sonraki adımın bağlamına girer; agent eksiği `select` ve `set` ile kapatır. Eşikler agent'ın ayarıdır.

### Zorlanılan yerler

1. **Template kapsamı ve komutlar.** Template dışarıdaki `$` değerlerini göremez ve contract action'ı çağıramaz (D3006, [03](../language/03-things.md) §2.3). `menu` açık yolu bu yüzden `$openPath: bind list<text>` parameter'ıyla alır; seçimi `choose { id }`, Escape ile kapanmayı `dismiss` ile bildirir. Komutları screen'deki `events.on.choose` çalıştırır (102). Eski sample'daki item'ların `action` alanı yoktur: bir action değeri data'da saklanamaz (D2410) ve `invoke`'un hedefi statiktir. Id'lerle contract action'ları arasındaki eşlemeyi agent `match` kollarında Choice ile kurar; engine'in bu bağı bilebileceği bir yer yoktur.
2. **Handle type'ı.** `$pasting`'in type'ı `system.clipboard.read`'in sonucunun handle'ıdır: `handle<{ text: text?, files: list<file> }>?` (100). Type kurucusunda "şu request'in handle'ı" gibi bir seçenek yok; agent record'u alan alan kurar ve bunun için request satırının type'ını bilmesi gerekir.
3. **Eksik required argument.** `set(structure.instance, menu)` (86, 97) `items` verilene kadar D3001 bırakır. [03](../language/03-things.md) §4.2 madde 8 bu durumu [08](../language/08-document-editor.md)'e gönderir, ama [08]'de bir kural yok; global geçerlilik (§8.4 madde 3) harfiyen uygulanırsa `menu` seçeneği hiç sunulmaz. Tablo instance'ın argument'larıyla birlikte kurulduğunu varsayar.
4. **Type'lar ve package dosyaları.** `MenuItem`, dokuz contract action'ı, sekiz renk ve `chevron-right` vector'ü hazır varsayıldı (1). [08](../language/08-document-editor.md) bunlar için `create` ve `add-asset` komutlarını verir; ama alan type'ları, hex değerleri ve vector dosyası sonlu birer seçenek değildir.
5. **Ham değerler.** Sayılar literal'dir; Bağlam'daki adımlar varsayımdır (9, 200, negatif `-4` ve `150ms` dahil). `level`'ın default'u `0`, `$level + 1`, `slice`'taki `0` ve `count(…) - 1`'deki `1` ise mantık sayılarıdır; bir tasarım ölçeğinden gelmezler ve nereden seçilecekleri agent.md'de tanımlı değil.
6. **Kurgu seçimleri.** Düz yazı logic şu satırlara çevrildi:
   - "clipboard boş değil" → `plain-text in (self.system.clipboard.formats ?? [plain-text])` (29). Platform formatları söyleyemezse (`none`) Paste enabled kalır; okunan metin yoksa `paste` çağrılmaz (101).
   - "window focus'u kaybedince" → `logic.when(not self.system.window.focused)` (64).
   - Klavyeyle açılan submenu'nün ilk row'una focus → `focus @submenu` (94, 96): aynı task'ta mount olan bir thing focus alabilir ve focusable olmayan bir focus scope'a verilen focus entry'sine gider ([06](../language/06-behavior.md) §2.5, §7.3).
   - "Escape en üstteki seviyeyi kapatır" → template root'ta, sadece `$level == 0` iken (91); event her seviyeden root seviyeye bubble eder.
   - Row'ların event'leri üst seviyenin row'una ve screen'e de bubble ettiği için her seviye click, context ve iki ok tuşunu `stop` eder (90).
7. **Adlar.** Yeni adlar sonlu bir kümeden gelmez; engine'in önerisi (`thing-1`, `$state1`) ya da text model'dir ([08](../language/08-document-editor.md) §8.5, §8.7). Sample'da adı olmayan nested instance'a agent `submenu` adını verir; `accessibility.relations.controls: @submenu` bu adla yazılır (92).
