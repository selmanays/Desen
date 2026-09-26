# Sample: Dropdown

Bir trigger ve altında açılan option listesi. Option'lar data'dan gelir, biri disabled. Klavyeyle tamamen kullanılabilir; dışarı tıklanınca ya da Escape ile kapanır. Gösterim: [README](README.md).

## Tree

```
template dropdown
│  structure.parameters: { options: collection, value: binding, placeholder: text }
│  state.local: $open = false
│  state.binding: $value ↔ value
│  # example options: English, Turkish, German, French (disabled)
│
├─ trigger
│  │  layout.flow: horizontal
│  │  layout.distribution: { gap: 8, padding: { horizontal: 12 }, alignment: center }
│  │  geometry.size: { width: 240, height: 36 }
│  │  appearance.fill.color: #FFFFFF
│  │  appearance.border: { width: 1, color: $open ? #0D99FF : #D9D9D9, radius: 6 }
│  │  interaction.focus.focusable: true
│  │  interaction.cursor: pointer
│  │  accessibility.role: combobox
│  │  accessibility.state: { expanded: $open }
│  │  accessibility.relations.controls: @list
│  │  accessibility.relations.popup: listbox
│  │
│  ├─ label
│  │     content.text: { value: find(options, item.value == $value).label ?? placeholder,
│  │                     overflow: ellipsis }
│  │     content.text.fill: $value ? #111111 : #999999
│  │     layout.child.grow: 1
│  │
│  └─ chevron
│        content.vector: chevron-down
│        geometry.transform.rotate: $open ? 180 : 0
│        motion.transition: { duration: 150ms }
│
├─ backdrop                                         # catches presses outside while open
│     existence.mounted: $open
│     geometry.position: { fixed, fill }
│     appearance.fill.color: transparent
│
└─ list                                             # floating layer
   │  existence.mounted: $open
   │  geometry.position: { fixed, anchor: { to: @trigger, placement: bottom-start,
   │                       offset: 4, flip: true, match-width: true } }
   │  geometry.size.max.height: 280
   │  layout.flow: vertical
   │  layout.distribution.padding: 4
   │  appearance.fill.color: #FFFFFF
   │  appearance.border: { width: 1, color: #E5E5E5, radius: 8 }
   │  appearance.effect.shadow: { y: 8, blur: 24, color: #00000026 }
   │  scroll.scrollable: { axis: vertical }
   │  interaction.focus.focus-scope: { trap: true, navigation: vertical-arrows,
   │                                   typeahead: true, restore: @trigger }
   │  manipulation.selection: { mode: single, value: $value }
   │  accessibility.role: listbox
   │  motion.transition: { enter: opacity 0 → 1 and y -4 → 0 in 120ms, exit: reverse }
   │
   └─ option
      │  structure.each: options                    # key: item.value
      │  identity.id: item.value
      │  geometry.size.height: 32
      │  layout.flow: horizontal
      │  layout.distribution: { padding: { horizontal: 8 }, alignment: center }
      │  existence.enabled: item.enabled
      │  manipulation.selectable: true
      │  interaction.focus.focusable: true
      │  appearance.border.radius: 4
      │  appearance.fill.color: self.interaction.focus.focused ? #F0F7FF : transparent
      │  accessibility.role: option
      │  accessibility.state: { selected: self.manipulation.selected }
      │
      ├─ label
      │     content.text.value: item.label
      │     content.text.fill: item.enabled ? #111111 : #B3B3B3
      │     layout.child.grow: 1
      │
      └─ check
            content.vector: check
            existence.visible: item.value == $value
```

## Logic

```
when trigger: interaction.pointer.press | Enter | Space | ArrowDown
  → $open = true
    focus moves to the selected option, or to the first enabled one
    actions.scroll brings the selected option into view

when option: interaction.pointer.press | Enter
  → $value = item.value                             # through manipulation.selection
    $open = false

when Escape | Tab | backdrop: interaction.pointer.press
  → $open = false                                   # focus returns to the trigger
```

## Core ilkeleri

1. **Overlay:** `fixed` position'lı bir thing ancestor'larının clipping'inden çıkar. Ana tree'nin üstünde, açılış sırasına göre çizilir.
2. **Anchor placement:** Tercih edilen yere sığmıyorsa karşı tarafa flip edilir, yine sığmıyorsa viewport'un içine shift edilir. `match-width` trigger'ın width'ini alır. Viewport boyutu ya da scroll değişince yeniden hesaplanır.
3. **Focus trap ve restore:** Açılınca focus list'e girer ve Tab ile dışarı çıkamaz. Kapanınca focus `restore` hedefine döner.
4. **Focus ile selection ayrı:** Ok tuşları focus'u taşır; selection ancak Enter ya da click ile değişir.
5. **Typeahead:** Kısa aralıkla yazılan harfler birleştirilir ve eşleşen ilk enabled option'a focus olunur. Yazma durunca arama `logic.debounce` ile sıfırlanır.
6. **Exit animation:** `existence.mounted: false` olunca thing, exit transition'ı bitene kadar çizilmeye devam eder ama event almaz.
7. **Hit-test paint'ten bağımsız:** Tamamen transparent `backdrop` da click'i yakalar.

## Renderer ilkeleri

1. **Ayrı layer:** Overlay, ana tree'den sonra ayrı bir layer olarak çizilir; shadow'u alttaki içeriğin üstüne düşer.
2. **Rounded clipping:** Scroll edilen içerik, köşeleri yuvarlatılmış bir clipping layer'ının içinde çizilir.
3. **Layer opacity:** Enter ve exit'te opacity list'in tamamına tek seferde uygulanır; sadece list'in alanı yeniden çizilir.

## Ontology'ye katkısı

`structure` (template, parameters, each), `manipulation.selection`, `manipulation.selected`, `interaction.focus.focused`, `content.text.fill`, `accessibility.relations`, `logic.debounce`, `logic.functions`.

## Agent ile kurulum

Agent bu sample'ı Desen kodu yazmadan, [agent.md](../agent.md)'deki döngüyle kurar: engine her adımda sonlu seçenekler sunar, Jev birini seçer, seçim bir editor komutuna dönüşür. Metin gereken yerde text model çağrılır.

### İstek

> Bir dropdown template'i yap. Seçenekler dışarıdan gelsin, bazıları disabled olabilsin. Klavyeyle tamamen kullanılabilsin; dışarı tıklayınca ya da Escape'e basınca kapansın. Örnek olarak English, Turkish, German ve French koy, French seçilemesin.

### Bağlam

- **İstek:** kullanıcının metni. Her adımda Jev'in state'inde aynen durur.
- **Belge:** o anki package, `data.schema` ile birlikte agent'ın anlayacağı yapıda: page, eklenen thing'ler, atanmış property'ler, design variable'lar, ölçekler, `assets/`. Başlangıçta page boştur.
- **Adım bağlamı:** seçili thing (ör. `trigger`), son komut (ör. `set(layout.flow, horizontal)`), yarım kurulmuş değer (ör. `$open ? ? : ?`) ve o an sorulan kademe (alan, grup, property, ifade parçası).
- **Plan yok:** her adımda bir sonraki işlemi Jev seçer ([agent.md](../agent.md), açık noktalar).
- **Seçenekler engine'den gelir:** her soru için `data.schema` ve o anki belgeden üretilir. Belgede olmayan şey seçenek olmaz: `@list` ancak `list` eklendikten, `item.*` ancak `structure.each` atandıktan sonra listelenir.
- **Paralel sorular:** aynı adımın soruları tek istekte, aynı state'e karşı değerlendirilir (tabloda `a`/`b`). Choice seçimi, Score puanı probabilities ve confidence ile birlikte döner; Noul 0..1 arası bir değer döner.

### Adımlar

Varsayım: sample'daki her ham sayı package'ta tanımlı bir ölçek adımı, her hex renk bir color variable'dır. Agent değeri bu listelerden seçer; sonuç belgede renkler `var(…)` olarak yazılır.

| Ölçek / variable | Adımlar |
|---|---|
| spacing | `0`, `2`, `4`, `8`, `12`, `16`, `24`, `32` |
| size | `24`, `32`, `36`, `44`, `240`, `280`, `320` |
| radius | `0`, `2`, `4`, `6`, `8`, `12` |
| border width | `0`, `1`, `2` |
| angle | `0deg`, `90deg`, `180deg`, `270deg` |
| opacity | `0`, `0.5`, `1` |
| translate | `-8`, `-4`, `0`, `4`, `8` |
| duration | `100ms`, `120ms`, `150ms`, `200ms` |
| grow | `0`, `1` |
| color | `color.surface` #FFFFFF, `color.accent` #0D99FF, `color.border` #D9D9D9, `color.border-subtle` #E5E5E5, `color.text` #111111, `color.text-muted` #999999, `color.text-disabled` #B3B3B3, `color.highlight` #F0F7FF, `color.shadow` #00000026, `color.transparent` #00000000 |
| vector asset | `chevron-down`, `check` |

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
- Her satır bir soru ya da bir text model çağrısıdır. Tam ayrıntı: 1–40 `dropdown` template'inin bütün soruları, 42–50 `trigger`'ın ilk sabit olmayan değerinin bütün soruları.
- **set dizisi** = Hangi işlem → alan → (grup) → property → (değerin türü) → değer, hepsi Choice. Sabit olmayan değerler 46–50'deki gibi önce tür, sonra parçalar sırasıyla kurulur.
- **ekle ve adlandır** = Hangi işlem (`add`) → Nereye → set dizisi (`identity.name`) → değer (`generate with text model` ya da mevcut metin) → ad için text model.
- Ad sorularında text model'den önce `generate with text model` / mevcut metinler Choice'u sorulur; tabloda sadece text model satırı yazıldı (belgede henüz metin yoksa bu soru tek seçeneklidir).

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| 1 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `add` | — |
| 2 | Nereye? (tek seçenek, Jev'e gitmez) | `page` | `page` | `add(page)` |
| 3 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `set` | — |
| 4 | Hangi alan? (Choice) | `identity`, `existence`, `geometry`, … `structure` (23) | `identity` | — |
| 5 | Hangi property? (Choice) | `id`, `name`, `role`, `tags`, `metadata` | `name` | — |
| 6 | Ad (text model) | — | `"dropdown"` | `set(identity.name, "dropdown")` |
| 7 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `set` | — |
| 8 | Hangi alan? (Choice) | `identity` … `structure` (23) | `structure` | — |
| 9 | Hangi property? (Choice) | `children`, `slot`, `template`, `parameters`, `instance`, `each`, `spread`, `recursion`, `package` | `template` | — |
| 10 | Hangi değer? (Choice) | `true`, `false` | `true` | `set(structure.template, true)` |
| 11 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `set` | — |
| 12 | Hangi alan? (Choice) | `identity` … `structure` (23) | `structure` | — |
| 13 | Hangi property? (Choice) | `children`, `slot`, `template`, `parameters`, … | `parameters` | — |
| 14 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 15 | Entry adı (text model) | — | `"options"` | — |
| 16 | Type? (Choice) → item type? (Choice) | `text`, `number`, `boolean`, `color`, `symbol`, `list`, `binding`, …; `text`, `number`, `Option`, … | `list` → `Option` | — |
| 17 | Default? (Choice) | `none`, `empty list` | `none` | — |
| 18 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 19 | Entry adı (text model) | — | `"value"` | — |
| 20 | Type? (Choice; `binding`'in default'u sorulmaz) | `text`, `number`, `boolean`, `color`, `symbol`, `list`, `binding`, … | `binding` | — |
| 21 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 22 | Entry adı (text model) | — | `"placeholder"` | — |
| 23 | Type? (Choice) | `text`, `number`, `boolean`, `color`, `symbol`, `list`, `binding`, … | `text` | — |
| 24 | Default? (Choice) | `none`, `generate with text model` | `none` | — |
| 25 | Sonraki entry? (Choice) | `add entry`, `finish` | `finish` | `set(structure.parameters, { $options: list<Option>, $value: binding, $placeholder: text })` |
| 26 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `set` | — |
| 27 | Hangi alan? (Choice) | `identity` … `structure` (23) | `state` | — |
| 28 | Hangi property? (Choice) | `local`, `derived`, `external`, `binding`, `default`, `persistence`, `synchronization`, `history`, `variables`, `mode` | `local` | — |
| 29 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 30 | Entry adı (text model) | — | `"open"` | — |
| 31 | Type? (Choice) | `text`, `number`, `boolean`, `color`, `symbol`, `list`, … | `boolean` | — |
| 32 | Default? (Choice) | `true`, `false` | `false` | — |
| 33 | Sonraki entry? (Choice) | `add entry`, `finish` | `finish` | `set(state.local, { $open: boolean = false })` |
| 34 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `set` | — |
| 35 | Hangi alan? (Choice) | `identity` … `structure` (23) | `state` | — |
| 36 | Hangi property? (Choice) | `local`, `derived`, `external`, `binding`, … | `binding` | — |
| 37 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 38 | Entry adı (Choice; ad belgede var, text model çağrılmaz) | `generate with text model`, existing texts: `"dropdown"`, `"options"`, `"value"`, `"placeholder"`, `"open"` | `"value"` | — |
| 39 | Bağlanan parameter (tek seçenek, Jev'e gitmez) | `value` (the only `binding` parameter) | `value` | — |
| 40 | Sonraki entry? (Choice) | `add entry`, `finish` | `finish` | `set(state.binding, { $value ↔ value })` |
| 41 | `trigger`: ekle ve adlandır (Choice ×5, text model) | `inside(dropdown)`, `before(dropdown)`, `after(dropdown)`, `page` | `inside(dropdown)`, `"trigger"` | `add(inside(dropdown))`<br>`set(identity.name, "trigger")` |
| 42 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `set` | — |
| 43 | Hangi alan? (Choice) | `identity` … `structure` (23) | `appearance` | — |
| 44 | Hangi grup? (Choice) | `fill`, `border`, `effect`, `clipping`, `overflow` | `border` | — |
| 45 | Hangi property? (Choice) | `width`, `color`, `style`, `radius` | `color` | — |
| 46 | Değerin türü? (Choice) | `design variable`, `state or parameter`, `runtime value`, `condition`, `match` | `condition` | — |
| 47 | Koşul: değerin türü? (Choice) | `state or parameter`, `runtime value`, `operator`\* | `state or parameter` | — |
| 48 | Koşul: hangisi? (Choice) | `$open`, `$value`, `$placeholder` | `$open` | — |
| 49a | true dalı: değerin türü? (Choice) | `design variable`, `state or parameter`, `runtime value`, `condition`, `match` | `design variable` | — |
| 49b | false dalı: değerin türü? (Choice) | aynı | `design variable` | — |
| 50a | true dalı: variable? (Choice) | `color.surface`, `color.accent`, `color.border`, … (color) | `color.accent` | — |
| 50b | false dalı: variable? (Choice) | aynı | `color.border` | `set(appearance.border.color, $open ? var(color.accent) : var(color.border))` |
| 51 | `trigger`: set dizisi ×6 (Choice) | flow: `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free`; spacing; padding field: `all`, `horizontal`, `vertical`, `top`, …; alignment: `start`, `center`, `end`, `stretch`; size | `horizontal`, `8`, `{ horizontal: 12 }`, `center`, `240`, `36` | `set(layout.flow, horizontal)`<br>`set(layout.distribution.gap, 8)`<br>`set(layout.distribution.padding, { horizontal: 12 })`<br>`set(layout.distribution.alignment, center)`<br>`set(geometry.size.width, 240)`<br>`set(geometry.size.height, 36)` |
| 52 | `trigger`: set dizisi ×3 (Choice) | color; border width; radius | `color.surface`, `1`, `6` | `set(appearance.fill.color, var(color.surface))`<br>`set(appearance.border.width, 1)`<br>`set(appearance.border.radius, 6)` |
| 53 | `trigger`: set dizisi ×2 (Choice) | `true`, `false`; cursor: `default`, `pointer`, `text`, `grab`, … | `true`, `pointer` | `set(interaction.focus.focusable, true)`<br>`set(interaction.cursor, pointer)` |
| 54 | `trigger`: set dizisi ×3; state alanı ve değeri (Choice) | role: `button`, `combobox`, `listbox`, `option`, `menu`, …; state field: `expanded`, `selected`, `checked`, …; popup: `menu`, `listbox`, `dialog`, … | `combobox`, `{ expanded: $open }`, `listbox` | `set(accessibility.role, combobox)`<br>`set(accessibility.state, { expanded: $open })`<br>`set(accessibility.relations.popup, listbox)` |
| 55 | `trigger`: event property ×4: Hangi işlem, alan, grup, property, tuş (Choice) | group: `pointer`, `gesture`, `keyboard`, `focus`, `cursor`; pointer: `click`, `press`, `hover`, …; keyboard: `key`, `shortcut`, …; key: `Enter`, `Space`, `ArrowDown`, `Escape`, `Tab`, … | `pointer.press`, `keyboard.key("Enter")`, `keyboard.key("Space")`, `keyboard.key("ArrowDown")` | — |
| 56 | `trigger`: action listesi, 3 action; her biri için tür ve hedef (Choice) | action: `set`, `toggle`, `focus`, `scroll`, `show`, `hide`, …; state: `$open`, `$value`; thing: things in the document, `computed thing`\* | `set $open = true`, `focus @{…}`, `scroll @{$value}` | — |
| 57 | `focus` hedefi: tür ve parçalar (Choice); aynı liste 4 event'e ayrı ayrı atanır | `computed thing`\*; `operator`\* (`??`); `state or parameter`; `function`\*: `find`, `filter`, `count`, …; `Option` fields: `value`, `label`, `enabled` | `@{$value ?? find($options, item.enabled).value}` | `set(interaction.pointer.press, [set $open = true, focus @{$value ?? find($options, item.enabled).value}, scroll @{$value}])`<br>`set(interaction.keyboard.key("Enter"), […])`<br>`set(interaction.keyboard.key("Space"), […])`<br>`set(interaction.keyboard.key("ArrowDown"), […])` |
| 58 | `label`: ekle ve adlandır (Choice ×5, text model) | `inside(trigger)`, `after(trigger)`, `before(trigger)`, … | `inside(trigger)`, `"label"` | `add(inside(trigger))`<br>`set(identity.name, "label")` |
| 59 | `label`: set dizisi; `operator`\* `??` → sol: `function`\* `find` → `$options` → koşul `operator`\* `==` (`item.value == $value`) → field `label`; sağ: parameter (Choice) | `operator`\*: `??`, `==`, …; `function`\*: `find`, `filter`, …; `Option` fields; parameters: `$options`, `$value`, `$placeholder` | `find($options, item.value == $value).label ?? $placeholder` | `set(content.text.value, find($options, item.value == $value).label ?? $placeholder)` |
| 60 | `label`: set dizisi ×3; fill için koşul (Choice) | overflow: `clip`, `ellipsis`, `fade`; color; grow | `ellipsis`, `$value ? color.text : color.text-muted`, `1` | `set(content.text.overflow, ellipsis)`<br>`set(content.text.fill, $value ? var(color.text) : var(color.text-muted))`<br>`set(layout.child.grow, 1)` |
| 61 | `chevron`: ekle ve adlandır (Choice ×5, text model) | `inside(trigger)`, `after(label)`, `before(label)`, … | `after(label)`, `"chevron"` | `add(after(label))`<br>`set(identity.name, "chevron")` |
| 62 | `chevron`: set dizisi ×3; rotate için koşul (Choice) | vector asset; angle; duration | `chevron-down`, `$open ? 180deg : 0deg`, `{ duration: 150ms }` | `set(content.vector, chevron-down)`<br>`set(geometry.transform.rotate, $open ? 180deg : 0deg)`<br>`set(motion.transition, { duration: 150ms })` |
| 63 | `backdrop`: ekle ve adlandır (Choice ×5, text model) | `inside(dropdown)`, `after(trigger)`, `before(trigger)`, … | `after(trigger)`, `"backdrop"` | `add(after(trigger))`<br>`set(identity.name, "backdrop")` |
| 64 | `backdrop`: set dizisi ×4 (Choice) | `state or parameter`: `$open`, `$value`, …; `true`, `false`; color | `$open`, `true`, `true`, `color.transparent` | `set(existence.mounted, $open)`<br>`set(geometry.position.fixed, true)`<br>`set(geometry.size.fill, true)`<br>`set(appearance.fill.color, var(color.transparent))` |
| 65 | `backdrop`: event property ve action (Choice) | 55–56'daki gibi | `pointer.press`, `set $open = false` | `set(interaction.pointer.press, set $open = false)` |
| 66 | `list`: ekle ve adlandır (Choice ×5, text model) | `inside(dropdown)`, `after(backdrop)`, `before(backdrop)`, … | `after(backdrop)`, `"list"` | `add(after(backdrop))`<br>`set(identity.name, "list")` |
| 67 | `list`: set dizisi ×4; `anchor` record alanları (Choice) | thing: `@dropdown`, `@trigger`, `@label`, `@chevron`, `@backdrop`; placement: `bottom-start`, `bottom-end`, `top-start`, …; spacing; `true`, `false`; size | `$open`, `true`, `{ to: @trigger, … }`, `280` | `set(existence.mounted, $open)`<br>`set(geometry.position.fixed, true)`<br>`set(geometry.position.anchor, { to: @trigger, placement: bottom-start, offset: 4, flip: true, match-width: true })`<br>`set(geometry.size.max.height, 280)` |
| 68 | `list`: set dizisi ×7; `shadow` alanları (Choice) | flow; spacing; color; border width; radius; shadow field: `x`, `y`, `blur`, `spread`, `color` | `vertical`, `4`, `color.surface`, `1`, `color.border-subtle`, `8`, `{ y: 8, blur: 24, color: color.shadow }` | `set(layout.flow, vertical)`<br>`set(layout.distribution.padding, 4)`<br>`set(appearance.fill.color, var(color.surface))`<br>`set(appearance.border.width, 1)`<br>`set(appearance.border.color, var(color.border-subtle))`<br>`set(appearance.border.radius, 8)`<br>`set(appearance.effect.shadow, { y: 8, blur: 24, color: var(color.shadow) })` |
| 69 | `list`: set dizisi ×6; record alanları (Choice) | axis: `vertical`, `horizontal`, `both`; focus-scope field: `trap`, `navigation`, `typeahead`, `restore`; navigation: `vertical-arrows`, `horizontal-arrows`, …; selection mode: `single`, `multiple`; role; transition field: `enter`, `exit`, `duration`; opacity; translate; duration; exit: `reverse`, … | `true`, `vertical`, `{ trap: true, … }`, `{ mode: single, value: $value }`, `listbox`, `{ enter: …, exit: reverse }` | `set(scroll.scrollable, true)`<br>`set(scroll.axis, vertical)`<br>`set(interaction.focus.focus-scope, { trap: true, navigation: vertical-arrows, typeahead: true, restore: @trigger })`<br>`set(manipulation.selection, { mode: single, value: $value })`<br>`set(accessibility.role, listbox)`<br>`set(motion.transition, { enter: { opacity: { from: 0, to: 1 }, y: { from: -4, to: 0 }, duration: 120ms }, exit: reverse })` |
| 70 | `list`: event property ×2 ve action (Choice); focus'un `trigger`'a dönüşü `restore`'dan gelir | key: `Escape`, `Tab`, `Enter`, …; action | `key("Escape")`, `key("Tab")`, `set $open = false` | `set(interaction.keyboard.key("Escape"), set $open = false)`<br>`set(interaction.keyboard.key("Tab"), set $open = false)` |
| 71 | Hangi işlem, thing, set dizisi (Choice); `@list` artık seçenek | thing: `dropdown`, `trigger`, `label`, `chevron`, `backdrop`, `list`; thing ref: `@list`, `@backdrop`, … | `select`, `trigger`, `@list` | `select(trigger)`<br>`set(accessibility.relations.controls, @list)` |
| 72 | `option`: ekle ve adlandır (Choice ×5, text model) | `inside(list)`, `after(list)`, … | `inside(list)`, `"option"` | `add(inside(list))`<br>`set(identity.name, "option")` |
| 73 | `option`: set dizisi ×2 (Choice); `each` önce, `item` sonra seçenek olur; `id` aynı zamanda key | collection: `$options`; `item` field: `value`, `label`, `enabled` | `$options`, `item.value` | `set(structure.each, $options)`<br>`set(identity.id, item.value)` |
| 74 | `option`: set dizisi ×5 (Choice) | size; flow; padding field; spacing; alignment; radius | `32`, `horizontal`, `{ horizontal: 8 }`, `center`, `4` | `set(geometry.size.height, 32)`<br>`set(layout.flow, horizontal)`<br>`set(layout.distribution.padding, { horizontal: 8 })`<br>`set(layout.distribution.alignment, center)`<br>`set(appearance.border.radius, 4)` |
| 75 | `option`: set dizisi ×6; koşul ve runtime değer (Choice) | `item` field; `true`, `false`; runtime: `self.interaction.focus.focused`, `self.interaction.pointer.hovered`, `self.manipulation.selected`, …; color; role; state field | `item.enabled`, `true`, `true`, `focused ? color.highlight : color.transparent`, `option`, `{ selected: self.manipulation.selected }` | `set(existence.enabled, item.enabled)`<br>`set(manipulation.selectable, true)`<br>`set(interaction.focus.focusable, true)`<br>`set(appearance.fill.color, self.interaction.focus.focused ? var(color.highlight) : var(color.transparent))`<br>`set(accessibility.role, option)`<br>`set(accessibility.state, { selected: self.manipulation.selected })` |
| 76 | `option`: event property ×2 ve action (Choice); `$value = item.value` işini `manipulation.selection` yapar | 55–56'daki gibi | `pointer.press`, `key("Enter")`, `set $open = false` | `set(interaction.pointer.press, set $open = false)`<br>`set(interaction.keyboard.key("Enter"), set $open = false)` |
| 77 | `option` › `label`: ekle ve adlandır (Choice ×6; ad belgede var, text model çağrılmaz) | `inside(option)`, `after(option)`, …; existing texts: `"label"`, … | `inside(option)`, `"label"` | `add(inside(option))`<br>`set(identity.name, "label")` |
| 78 | `option` › `label`: set dizisi ×3; field ve koşul (Choice) | `item` field; color; grow | `item.label`, `item.enabled ? color.text : color.text-disabled`, `1` | `set(content.text.value, item.label)`<br>`set(content.text.fill, item.enabled ? var(color.text) : var(color.text-disabled))`<br>`set(layout.child.grow, 1)` |
| 79 | `check`: ekle ve adlandır (Choice ×5, text model) | `inside(option)`, `after(option/label)`, `before(option/label)`, … | `after(option/label)`, `"check"` | `add(after(option/label))`<br>`set(identity.name, "check")` |
| 80 | `check`: set dizisi ×2; `operator`\* `==` (Choice) | vector asset; `==`; `item` field; state | `check`, `item.value == $value` | `set(content.vector, check)`<br>`set(existence.visible, item.value == $value)` |
| 81 | `preview`: ekle ve adlandır (Choice ×5, text model) | `page`, `inside(dropdown)`, `after(dropdown)`, … | `page`, `"preview"` | `add(page)`<br>`set(identity.name, "preview")` |
| 82 | `preview`: set dizisi, Sonraki entry?, entry adı (text model), Type, Default, Sonraki entry? (Choice) | `add entry`, `finish`; type; default: `none`, … | `"language"`, `text`, `none` | `set(state.local, { $language: text })` |
| 83 | Hangi işlem, Nereye (Choice ×2) | `inside(preview)`, `after(preview)`, `page`, … | `add`, `inside(preview)` | `add(inside(preview))` |
| 84 | set dizisi (Choice): `structure` → `instance` → template (tek template, Jev'e gitmez) | template: `dropdown` | `dropdown` | `set(structure.instance, dropdown)` |
| 85 | Alan `arguments` → `options`: `new list`\*; `add item` ×4, her item'da `enabled` (Choice); `value` ve `label` (text model ×8); `finish` | argument: `options`, `value`, `placeholder`; `add item`, `finish`; `true`, `false` | 4 item, French'te `enabled: false` | `set(options, [{ value: "en", label: "English", enabled: true }, { value: "tr", label: "Turkish", enabled: true }, { value: "de", label: "German", enabled: true }, { value: "fr", label: "French", enabled: false }])` |
| 86 | Argument `value`: değerin türü ve state (Choice) | `state or parameter`: `$language` | `$language` | `set(value, $language)` |
| 87 | Argument `placeholder`: değer (Choice) → text model | `generate with text model`, existing texts | `"Select a language"` | `set(placeholder, "Select a language")` |
| 88 | Bitti mi? (Noul ×8 ∥ Score) → Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `done` | — |

### Text model çağrıları

Toplam 23 çağrı. Template'in içinde görünen metinler ifadedir (`item.label`, `$placeholder`), bu yüzden orada text model gerekmez. Jev sadece sonlu seçenekten seçer; adlar ve içerik metni sonlu bir listeden gelmez.

| Değer | Adet | Neden |
|---|---|---|
| Thing adları: `dropdown`, `trigger`, `label`, `chevron`, `backdrop`, `list`, `option`, `check`, `preview` | 9 | `@trigger` ve `@list` referansları bu adlarla kurulur; diğerleri layers'ta okunurluk içindir. İkinci `label` mevcut metinden seçilir (77). |
| Parameter adları: `options`, `value`, `placeholder` | 3 | Template'in dışa açtığı arayüz. |
| State adları: `open`, `language` | 2 | Ad bir text değeridir. `$value` state'inin adı parameter adı olarak belgede var; Choice ile seçilir (38). |
| Önizleme option'ları: 4 `label`, 4 `value` | 8 | İstekteki dil adlarından türetilir. |
| `placeholder` argument'ı: `"Select a language"` | 1 | Kullanıcıya görünen metin. |

Çağrıların 14'ü ad. Adlar için tek bir toplu çağrı daha ucuz olabilir, ama agent.md bunu tanımlamıyor.

### Bitti kontrolü

Agent aşağıdaki Noul ifadelerini ve Score rubric'ini tek istekte, paralel sorar. Bütün Noul değerleri yüksekse (ör. ≥ 0.9) ve Score yeterliyse `done` seçer. Düşük çıkan ifade, ilgili thing'i `select` edip döngüye dönmesine yol açar. Geçerlilik ayrıca sorulmaz, çünkü checker her komuttan sonra çalışır.

Noul:

```
The dropdown template has an options parameter.
The list is mounted only while $open is true.
Pressing the trigger opens the list.
ArrowDown on the focused trigger opens the list.
Escape closes the open list.
A press outside the list closes it.
A disabled option cannot be selected.
The check is visible only on the selected option.
```

Score rubric:

```
Request coverage: every behavior in the request exists.
Keyboard: open keys, arrow navigation, typeahead, Enter, Escape and Tab work.
Accessibility: roles, expanded and selected states, controls and popup relations are set.
Consistency: every number and color comes from a scale or a design variable.
Preview: the example options are shown and French is disabled.
```

### Zorlanılan yerler

1. **Eksik ifade türleri.** agent.md madde 3'teki türler bu sample'a yetmez. `find(…)` function çağrısı (`function`\*), `==` ve `??` (`operator`\*) ve hesaplanan thing referansı (`@{…}`, `computed thing`\*) varsayıldı (57, 59, 80). Seçenekleri `logic.functions`'tan ve item type'ından gelebilir. `find` item başına bir ifade alıyor (`item.enabled`); language.md bunu tanımlamıyor.
2. **Type'lar ve package dosyaları.** `list` type'ı `item.value`, `item.label`, `item.enabled` field'larını ancak item type'ı varsa bilir. `types.dsn`'de `Option { value: text, label: text, enabled: boolean }` olduğu ve parameter'ın `list<Option>` olduğu varsayıldı (16). agent.md'nin komutları thing'ler içindir; `types.dsn`'i, `variables/`'ı ve `assets/`'i düzenleyen komut yok. `structure.template: true` olan thing'in engine tarafından `templates/dropdown.dsn`'e yazıldığı varsayıldı; komutlarda template dosyası açmak yok.
3. **`binding` type'ı ve `state.binding`.** `value: binding` ve `$value ↔ value` language.md'de tanımlı değil. Bir state'i `binding` type'lı parameter'a bağlayan bir entry olarak kuruldu (37–40).
4. **Leaf olmayan değerler ve record alanları.** Sample bazı değerleri alan adı olmadan yazıyor. Komutun path'i her zaman bir leaf olduğu için agent bunları leaf'lere böldü: `geometry.position: { fixed, fill }` → `geometry.position.fixed` + `geometry.size.fill`; `scroll.scrollable: { axis: vertical }` → `scroll.scrollable` + `scroll.axis`. İkisi de yorumdur. `anchor`, `padding`, `shadow`, `focus-scope`, `selection`, `accessibility.state` ve `motion.transition`'ın alanlarının `data.schema`'da tanımlı olduğu varsayıldı. `motion.transition`'ın `enter … in 120ms, exit: reverse` yazımı tanımlı bir biçime karşılık gelmiyor; `enter`/`exit` record'u olarak kuruldu.
5. **Düz yazı logic.** "focus moves to the selected option, or to the first enabled one" bir `focus` action'ı olarak kuruldu. `$value = item.value` `manipulation.selection`'a bırakıldı. Escape ve Tab handler'larının `list`'te durduğu varsayıldı.
6. **Ham değerler.** Sample sayıları ve renkleri ham yazıyor. Her sayının package'ta bir ölçek adımı, her rengin bir color variable'ı olduğu varsayıldı (Adımlar'daki tablo). Bu, agent.md'deki "Token'ı olmayan değerler" açık noktasına bağlıdır. `chevron-down` ve `check` `assets/`'te yoksa agent bir vector path'ini sonlu seçimle çizemez.
7. **Adlar.** language.md'de thing'in adı `thing <ad>` satırındadır; burada `identity.name` ile verildiği varsayıldı. Yeni adlar (thing, parameter, state) sonlu bir kümeden gelmez; text model'den geldiği varsayıldı. agent.md text model'i sadece text değerleri için anıyor.
8. **Tuş adları.** `interaction.keyboard.key(…)`'in argümanının `data.schema`'da sonlu bir tuş listesi olduğu varsayıldı.
9. **Örnek option'lar.** Sample'da sadece bir yorum olarak geçiyor. Agent bunları page'deki `preview` thing'inin içinde bir instance'ın argument'ı olarak kurdu; `value` argument'ı için `preview`'a bir state (`$language`) eklemek gerekti (81–87).
10. **Kopyalama.** Bir değeri ya da subtree'yi kopyalayan komut yok. Aynı action listesi `trigger`'ın 4 event'ine ayrı ayrı kurulur.
