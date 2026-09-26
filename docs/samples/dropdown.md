# Sample: Dropdown

Bir trigger ve altında açılan option listesi. Option'lar bir parameter'dan gelir, biri disabled. Klavyeyle tamamen kullanılabilir; dışarı tıklanınca ya da Escape ile kapanır.

Kod Desen language 1'dir ([language.md](../language.md), ayrıntılar [language/](../language/01-syntax.md)). Her başlık package'ın bir dosyasıdır; altındaki blok o dosyanın canonical metnidir. Package bir library'dir: bir template, bir type ve bir color collection'ı. `assets/vectors/chevron-down.svg` ve `assets/vectors/check.svg` gösterilmedi. Bir host template'i `structure.instance: dropdown` ile yerleştirir ve seçimi `value: $language` gibi bir `bind` argument'ıyla alır; kullanımı [chat](chat.md)'tedir.

## templates/dropdown.dsn

```
thing dropdown
  state.local: { $open = false }
  state.derived: { $selected = find($options, $o -> $o.value == $value) }
  structure.template: true
  structure.parameters: { $options: list<Option>, $value: bind text?, $placeholder: text }
  structure.example: { options: [{ value: "en", label: "English" }, { value: "tr", label: "Turkish" }, { value: "de", label: "German" }, { value: "fr", label: "French", enabled: false }], placeholder: "Select a language" }

  thing trigger
    geometry.size.width: 240
    geometry.size.height: 36
    layout.flow: horizontal
    layout.distribution.gap: 8
    layout.distribution.padding.horizontal: 12
    layout.distribution.alignment: center
    appearance.fill.color: var(color.surface)
    appearance.border.width: 1
    appearance.border.color: $open ? var(color.accent) : var(color.border)
    appearance.border.radius: 6
    // Enter and Space reach this line as a keyboard click
    interaction.pointer.click: set $open = true
    interaction.keyboard.key("ArrowDown"): [
      prevent,
      set $open = true,
    ]
    interaction.focus.focusable: true
    interaction.cursor: pointer
    accessibility.role: combobox
    accessibility.label: $placeholder
    accessibility.state.expanded: $open
    accessibility.state.has-popup: listbox
    accessibility.relations.controls: $open ? @list : none

    thing label
      layout.child.grow: 1
      content.text.value: $selected.label ?? $placeholder
      content.text.fill: $selected ? var(color.text) : var(color.text-muted)
      content.text.max-lines: 1
      content.text.overflow: ellipsis

    thing chevron
      geometry.transform.rotate: $open ? 180deg : 0deg
      content.vector: chevron-down
      motion.transition.duration: 150ms

  // catches presses outside the list while it is open
  thing backdrop
    existence.mounted: $open
    geometry.position: fixed
    geometry.size: fill
    interaction.pointer.press: set $open = false

  // a floating layer above the main tree
  thing list
    existence.mounted: $open
    geometry.position: fixed
    geometry.position.anchor.to: @trigger
    geometry.position.anchor.offset: 4
    geometry.position.anchor.flip: true
    geometry.position.anchor.shift: true
    geometry.position.anchor.match-width: true
    geometry.size.max.height: 280
    layout.distribution.padding: 4
    appearance.fill.color: var(color.surface)
    appearance.border.width: 1
    appearance.border.color: var(color.border-subtle)
    appearance.border.radius: 8
    appearance.effect.shadow: [{ y: 8, blur: 24, color: var(color.shadow) }]
    // closes only the list: no overlay close, no host handlers
    interaction.keyboard.key("Escape"): [
      prevent,
      stop,
      set $open = false,
    ]
    interaction.keyboard.key("Tab"): [
      prevent,
      set $open = false,
    ]
    // focus enters on the selected option, or on the first enabled one
    interaction.focus.autofocus: true
    interaction.focus.focus-scope.trap: true
    interaction.focus.focus-scope.navigation: vertical-arrows
    interaction.focus.focus-scope.typeahead: true
    interaction.focus.focus-scope.entry: selected
    interaction.focus.focus-scope.restore: @trigger
    manipulation.selection.mode: single
    manipulation.selection.value: $value
    scroll.scrollable: true
    motion.transition.enter.from: self.responsive.preference.reduced-motion ? { existence.opacity: 0 } : { existence.opacity: 0, geometry.transform.translate.y: -4 }
    motion.transition.enter.duration: 120ms
    motion.transition.exit.to: reverse
    accessibility.role: listbox
    accessibility.relations.labelled-by: @trigger

    thing option
      identity.id: $item.value
      existence.enabled: $item.enabled ?? true
      geometry.size.height: 32
      layout.flow: horizontal
      layout.distribution.padding.horizontal: 8
      layout.distribution.alignment: center
      appearance.fill.color: self.interaction.focus.focused ? var(color.highlight) : none
      appearance.border.radius: 4
      // the selection scope writes $value; this line only closes the list
      interaction.pointer.click: set $open = false
      interaction.focus.focusable: true
      manipulation.selectable: true
      accessibility.role: option
      structure.each: $options

      thing label
        layout.child.grow: 1
        content.text.value: $item.label
        content.text.fill: self.existence.enabled ? var(color.text) : var(color.text-disabled)

      thing check
        existence.visible: $item.value == $value
        content.vector: check
```

## types.dsn

```
type Option key value
  value: text
  label: text
  enabled: boolean?
```

`enabled` optional'dır: `{ value, label }` biçimindeki her list, örneğin chat'in `Model` list'i, `list<Option>`'a atanabilir. `key value`, `structure.each`'in default key'idir.

## variables/color.dsn

```
variables color: color
  surface: #FFFFFF
  accent: #0D99FF
  border: #D9D9D9
  border-subtle: #E5E5E5
  text: #111111
  text-muted: #999999
  text-disabled: #B3B3B3
  highlight: #F0F7FF
  shadow: #00000026
```

## package.dsn

```
desen 1

package acme/dropdown
  version: "0.0.0"
  engine: "1.0"
```

## Core ilkeleri

1. **Overlay:** `fixed` bir thing layer'ının overlay stack'ine taşınır ve ancestor'larının clipping'inden çıkar. Ana tree'nin üstünde, mount sırasına göre çizilir; bu yüzden `list` `backdrop`'un üstündedir.
2. **Anchor placement:** Tercih edilen yere (default `bottom-start`) sığmıyorsa karşı tarafa flip edilir, yine sığmıyorsa viewport'un içine shift edilir. `match-width` trigger'ın width'ini alır. Viewport boyutu ya da scroll değişince yeniden hesaplanır.
3. **Açılışta focus:** `list` focusable değildir. `autofocus`'u focus'u scope'un `entry` üyesine verir: seçili option'a, yoksa ilk enabled option'a. Engine yeni odaklanan option'ı scroll ederek gösterir; tasarım `focus` ya da `scroll` yazmaz.
4. **Focus trap ve restore:** Focus list'teyken Tab dışarı çıkamaz; tasarım Tab'da listeyi kapatır. Kapanınca focus `restore` hedefine, `trigger`'a döner.
5. **Focus ile selection ayrı:** Ok tuşları focus'u taşır; selection ancak click, Enter ya da Space ile değişir. Built-in seçim `$value`'yu, handler'lardan sonra aynı task'ta yazar; option'ın handler'ı sadece listeyi kapatır.
6. **Activation tuşları:** Enter ve Space odaklı bir thing'e `interaction.pointer.click` gönderir. `trigger`'ın ve option'ın tek click satırı pointer'a ve klavyeye birlikte hizmet eder; ayrı bir satır sadece ArrowDown içindir.
7. **Typeahead:** Kısa aralıkla yazılan harfler birleştirilir ve accessible name'i onlarla başlayan ilk enabled option'a focus olunur. Yazma durunca tampon `TYPEAHEAD_RESET` sonra kendiliğinden boşalır; tasarım `debounce` yazmaz.
8. **Escape sadece listeyi kapatır:** `prevent` açık bir overlay'in kendi Escape kapanmasını, `stop` host'un Escape handler'larını durdurur.
9. **Enter ve exit animation:** `existence.mounted: false` olunca list, exit transition'ı bitene kadar bir ghost olarak çizilmeye devam eder ama event almaz. Reduced motion istenmişse enter sadece opacity'yi canlandırır.
10. **Hit-test paint'ten bağımsız:** Fill'i olmayan `backdrop` da press'i yakalar.
11. **Semantics:** `trigger` bir combobox'tır; `has-popup` popup'ın türünü, `controls` açıkken popup'ın kendisini gösterir. Option'ların `selected` ve `disabled` durumları `manipulation.selected`'dan ve `existence.enabled`'dan türetilir.

## Renderer ilkeleri

1. **Ayrı layer:** Overlay stack ana tree'den sonra ayrı bir layer olarak çizilir; list'in shadow'u alttaki içeriğin üstüne düşer.
2. **Rounded clipping:** Her scroller'ın `appearance.clipping`'i etkin olarak true'dur. Scroll edilen içerik, köşeleri yuvarlatılmış bir clipping layer'ının içinde çizilir.
3. **Layer opacity:** Enter ve exit'te opacity list'in tamamına tek seferde uygulanır; sadece list'in alanı yeniden çizilir.

## Ontology'ye katkısı

`structure` (template, parameters, example, each), `geometry.position.anchor`, `interaction.focus` (`autofocus`, `focus-scope`, `focused`), `manipulation.selection`, `manipulation.selectable`, `manipulation.selected`, `content.text.fill`, `accessibility.state.has-popup`, `accessibility.relations`, `logic.functions` (`find`).

## Agent ile kurulum

Agent bu sample'ı Desen kodu yazmadan, [agent.md](../agent.md)'deki döngüyle kurar: engine her adımda sonlu seçenekler sunar, Jev birini seçer, seçim bir editor komutuna dönüşür ([08](../language/08-document-editor.md) §8.3). Metin gereken yerde text model çağrılır.

### İstek

> Bir dropdown template'i yap. Seçenekler dışarıdan gelsin, bazıları disabled olabilsin. Klavyeyle tamamen kullanılabilsin; dışarı tıklayınca ya da Escape'e basınca kapansın. Örnek olarak English, Turkish, German ve French koy, French seçilemesin.

### Bağlam

- **İstek:** kullanıcının metni. Her adımda Jev'in state'inde aynen durur.
- **Belge:** o anki package, `data.schema` ile birlikte agent'ın anlayacağı yapıda: page'ler (screen'ler ve template'ler), thing'ler, atanmış property'ler, type'lar, token'lar, `assets/`. Başlangıçta package'ta manifest, `types.dsn`'deki `Option`, `variables/color.dsn` ve iki vector asset vardır; page yoktur.
- **Adım bağlamı:** seçili thing (ör. `trigger`), son komut (ör. `set(layout.flow, horizontal)`), yarım kurulmuş değer (ör. `$open ? ? : ?`) ve o an sorulan kademe (alan, grup, property, ifade parçası).
- **Plan yok:** her adımda bir sonraki işlemi Jev seçer ([agent.md](../agent.md), açık noktalar).
- **Seçenekler engine'den gelir:** her soru için `data.schema` ve o anki belgeden üretilir. Belgede olmayan şey seçenek olmaz: `@list` ancak `list` eklendikten, `$item.*` ancak `structure.each` atandıktan sonra listelenir.
- **Paralel sorular:** aynı adımın soruları tek istekte, aynı state'e karşı değerlendirilir (tabloda `a`/`b`). Choice seçimi, Score puanı probabilities ve confidence ile birlikte döner; Noul 0..1 arası bir değer döner.

### Adımlar

Varsayım: renkler `variables/color.dsn`'in token'larıdır; agent onları seçer ve belgede `var(…)` olarak yazılır. Package'ta sayı ya da length token'ı yoktur; sayılar, token yokken sunulacak varsayılan adımlardan seçilir. Bu adımlar açık bir sorudur ([agent.md](../agent.md), açık noktalar); aşağıdaki listeler bir varsayımdır.

| Adım / token | Değerler |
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
| satır sayısı | `1`, `2`, `3` |
| color token'ları | `color.surface` #FFFFFF, `color.accent` #0D99FF, `color.border` #D9D9D9, `color.border-subtle` #E5E5E5, `color.text` #111111, `color.text-muted` #999999, `color.text-disabled` #B3B3B3, `color.highlight` #F0F7FF, `color.shadow` #00000026 |
| vector asset | `chevron-down`, `check` |

**Tablonun okunuşu** (altı sample'da ortak):

- Bir satır bir ya da birkaç atomik sorudur: `→` sırayla, `∥` aynı istekte paralel sorulur; `×n` soru sayısıdır. Choice seçimi, olasılıkları ve confidence'ı döner; tabloda sadece seçim yazılır.
- Tek seçenekli soru Jev'e gitmez; engine seçeneği doğrudan uygular.
- **İşlem:** [08](../language/08-document-editor.md) §8.3'ün komutları (`open`, `select`, `add`, `set`, `remove`, `duplicate`, `move`, `delete`, `create`, `add-asset`, `rename`, `fix`, `undo`, `redo`) ve agent protokolünün `done`'u. Seçeneklerde sadece o an global geçerli olanlar bulunur; tabloda `…` geri kalanları gösterir. Page'ler screen'ler ve template'lerdir; bir page'i ve dosyasını `create` açar.
- **Yerleştirme:** `area(page)` (page root'unun son child'ı), `inside(x)`, `before(x)`, `after(x)`. `add` satırsız bir `thing-<n>` doğurur ve onu seçer; `rename` ona ad verir; `set` seçili thing'e uygulanır. Aynı adı taşıyan thing'ler seçeneklerde parent'larıyla ayrılır: `world/node-view`.
- **Property:** alan → grup → leaf; grubu olmayan alanda alan → leaf. Komutun path'i bir leaf, bir alias ya da shorthand'i olan bir group'tur: `layout.distribution.padding.horizontal`, `geometry.size`. Shorthand'i olmayan bir group'un (`geometry.position.anchor`, `interaction.focus.focus-scope`, `accessibility.state`) alanları ayrı leaf'lerdir; ona record yazılmaz (D2101). language.md'deki `geometry.size.min.height` gibi, `min` ve `max`'ın alanları da path olarak seçilir. Type'ı record ya da list olan bir leaf'in değeri tek bir değer olarak kurulur. Instance'ta alan listesinde `arguments` da vardır; seçilince template'in parameter'ları sunulur.
- **Değer:** önce türü, sonra parçaları seçilir. agent.md madde 3'teki türler ([08](../language/08-document-editor.md) §8.6): `constant`, `token`, `state or parameter`, `runtime value`, `thing`, `operator`, `function`, `condition`, `match`, `text template`, `new list`, `new record`, `action`.
- **Değişken uzunluk:** declaration entry'leri, list item'ları, record alanları ve operand'lar tek tek eklenir; her öğeden önce `add …` / `finish` Choice'u sorulur. `match`'in konusu bir union ise engine her üye için bir kol açar. Declaration record'u (`state.local`, `state.derived`, `structure.parameters`) `finish`'te tek bir `set` ile yazılır; önceki entry'ler sonrakilerin ifadelerinde seçenek olur.
- **Metin:** text bir değerin seçenekleri `generate with text model` ve belgedeki mevcut metinlerdir. Metin belgede varsa (bir ad ya da label) Choice ile seçilir, text model çağrılmaz.
- **Komut sütunu:** değerler okunsun diye [language.md](../language.md) yazımıyla gösterilir. Agent bunları yazmaz; engine seçimlerden kurar. Renkler `var(…)` ile token, sayılar varsayılan adımlardır. Her komuttan sonra checker çalışır.

Bu tabloya özel:
- Her satır bir soru ya da bir text model çağrısıdır. Tam ayrıntı: 1–30 template'in, parameter'larının ve `state.local`'ın bütün soruları, 38–46 `trigger`'ın ilk sabit olmayan değerinin bütün soruları.
- **set dizisi** = Hangi işlem → alan → (grup) → property → (değerin türü) → değer, hepsi Choice. Sabit olmayan değerler 42–46'daki gibi önce tür, sonra parçalar sırasıyla kurulur.
- **ekle ve adlandır** = Hangi işlem (`add`) → Nereye → Hangi işlem (`rename`) → Hangi node → ad (engine'in adı, `generate with text model` ya da mevcut metin) → ad için text model.
- Ad sorularında text model'den önce engine'in adı (`thing-1` gibi), `generate with text model` ve mevcut metinler arasında bir Choice sorulur; tabloda sadece text model satırı yazıldı.

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| 1 | Hangi işlem? (Choice) | `create`, `add-asset`, `done` | `create` | — |
| 2 | Hangi tür? (Choice; library'de screen ve contract türleri yok, D6112) | `template`, `type`, `collection` | `template` | — |
| 3 | Ad (text model) | — | `"dropdown"` | `create(template, dropdown, none)` |
| 4 | Hangi işlem? (Choice) | `create`, `open`, `select`, … `done` | `open` | — |
| 5 | Hangi page? (tek seçenek, Jev'e gitmez) | `dropdown` | `dropdown` | `open(dropdown)` |
| 6 | Hangi işlem? (Choice) | `create`, `open`, `select`, `add`, … `done` | `select` | — |
| 7 | Hangi node? (Choice) | `dropdown`, `Option`, `color`, manifest, `none` | `dropdown` | `select(dropdown)` |
| 8 | Hangi işlem? (Choice) | `create`, `open`, `select`, `add`, `set`, `remove`, `rename`, … `done` | `set` | — |
| 9 | Hangi alan? (Choice) | `identity`, `existence`, `geometry`, … `structure` (23) | `structure` | — |
| 10 | Hangi property? (Choice) | `slot`, `parameters`, `example`, `spread`, `package` | `parameters` | — |
| 11 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 12 | Entry adı (text model) | — | `"options"` | — |
| 13 | Type? (Choice) → item type? (Choice) | `text`, `number`, `boolean`, `color`, `symbol`, `list`, `Option`, …; `text`, `number`, `Option`, … | `list` → `Option` | — |
| 14 | Default? (Choice) | `default yok`, `[]` | `default yok` | — |
| 15 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 16 | Entry adı (text model) | — | `"value"` | — |
| 17 | Type? → optional? → `bind`? (Choice ×3; optional bir parameter'ın default'u sorulmaz, D3010) | `text`, `number`, `boolean`, `list`, `Option`, …; `text`, `text?`; `bind text?`, `text?` | `text` → `text?` → `bind text?` | — |
| 18 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 19 | Entry adı (text model) | — | `"placeholder"` | — |
| 20 | Type? (Choice) | `text`, `number`, `boolean`, `color`, `symbol`, `list`, … | `text` | — |
| 21 | Default? (Choice) | `default yok`, `generate with text model` | `default yok` | — |
| 22 | Sonraki entry? (Choice) | `add entry`, `finish` | `finish` | `set(structure.parameters, { $options: list<Option>, $value: bind text?, $placeholder: text })` |
| 23 | Hangi işlem? (Choice) | `create`, `open`, `select`, `add`, `set`, `remove`, `rename`, … `done` | `set` | — |
| 24 | Hangi alan? (Choice) | `identity` … `structure` (23) | `state` | — |
| 25 | Hangi property? (Choice) | `local`, `derived`, `history`, `mode` | `local` | — |
| 26 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 27 | Entry adı (text model) | — | `"open"` | — |
| 28 | Type? (Choice) | `text`, `number`, `boolean`, `color`, `symbol`, `list`, … | `boolean` | — |
| 29 | Default? (Choice) | `true`, `false` | `false` | — |
| 30 | Sonraki entry? (Choice; type default'un literal type'ı olduğu için yazılmaz, [08](../language/08-document-editor.md) §8.10) | `add entry`, `finish` | `finish` | `set(state.local, { $open = false })` |
| 31 | Hangi işlem, alan, property (Choice ×3) | …; `identity` … `structure`; `local`, `derived`, `history`, `mode` | `set`, `state`, `derived` | — |
| 32 | Sonraki entry? (Choice) → entry adı (text model) | `add entry`, `finish` | `add entry` → `"selected"` | — |
| 33 | Değerin türü? (Choice) | `constant`, `state or parameter`, `operator`, `function`, `condition`, `match`, … | `function` | — |
| 34 | Function? → list argument'ı → lambda'nın değerinin türü (Choice ×3) | `find`, `filter`, `count`, `first`, …; `$options`; `operator`, `state or parameter`, … | `find` → `$options` → `operator` | — |
| 35 | Lambda: operator ve iki yanı (Choice ×3) | `==`, `!=`, `and`, …; `$o.value`, `$o.label`, `$o.enabled`; `$value`, `$placeholder` | `==`, `$o.value`, `$value` | — |
| 36 | Sonraki entry? (Choice) | `add entry`, `finish` | `finish` | `set(state.derived, { $selected = find($options, $o -> $o.value == $value) })` |
| 37 | `trigger`: ekle ve adlandır (Choice ×5, text model) | `area(dropdown)`, `inside(dropdown)` | `inside(dropdown)`, `"trigger"` | `add(inside(dropdown))`<br>`rename(thing-1, trigger)` |
| 38 | Hangi işlem? (Choice) | `create`, `open`, `select`, `add`, `set`, `remove`, `rename`, … `done` | `set` | — |
| 39 | Hangi alan? (Choice) | `identity` … `structure` (23) | `appearance` | — |
| 40 | Hangi grup? (Choice) | `fill`, `border`, `effect`, `clipping` | `border` | — |
| 41 | Hangi property? (Choice) | `width`, `color`, `style`, `alignment`, `radius` | `color` | — |
| 42 | Değerin türü? (Choice) | `token`, `state or parameter`, `runtime value`, `condition`, `match` | `condition` | — |
| 43 | Koşul: değerin türü? (Choice) | `state or parameter`, `runtime value`, `operator` | `state or parameter` | — |
| 44 | Koşul: hangisi? (Choice) | `$open`, `$value`, `$selected` | `$open` | — |
| 45a | true dalı: değerin türü? (Choice) | `token`, `state or parameter`, `runtime value`, `condition`, `match` | `token` | — |
| 45b | false dalı: değerin türü? (Choice) | aynı | `token` | — |
| 46a | true dalı: token? (Choice) | `color.surface`, `color.accent`, `color.border`, … (color) | `color.accent` | — |
| 46b | false dalı: token? (Choice) | aynı | `color.border` | `set(appearance.border.color, $open ? var(color.accent) : var(color.border))` |
| 47 | `trigger`: set dizisi ×6 (Choice) | flow: `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free`; spacing; padding: `padding`, `horizontal`, `vertical`, `top`, `end`, `bottom`, `start`; alignment: `start`, `center`, `end`, `stretch`, `baseline`; size | `horizontal`, `8`, `horizontal` → `12`, `center`, `240`, `36` | `set(layout.flow, horizontal)`<br>`set(layout.distribution.gap, 8)`<br>`set(layout.distribution.padding.horizontal, 12)`<br>`set(layout.distribution.alignment, center)`<br>`set(geometry.size.width, 240)`<br>`set(geometry.size.height, 36)` |
| 48 | `trigger`: set dizisi ×3 (Choice) | token; border width; radius | `color.surface`, `1`, `6` | `set(appearance.fill.color, var(color.surface))`<br>`set(appearance.border.width, 1)`<br>`set(appearance.border.radius, 6)` |
| 49 | `trigger`: set dizisi ×2 (Choice) | `auto`, `true`, `false`; cursor: `auto`, `default`, `pointer`, `i-beam`, `grab`, … | `true`, `pointer` | `set(interaction.focus.focusable, true)`<br>`set(interaction.cursor, pointer)` |
| 50 | `trigger`: set dizisi ×4 (Choice) | role: `button`, `combobox`, `listbox`, `option`, `menu`, …; label ve expanded: `state or parameter`; has-popup: `menu`, `listbox`, `tree`, `grid`, `dialog` | `combobox`, `$placeholder`, `$open`, `listbox` | `set(accessibility.role, combobox)`<br>`set(accessibility.label, $placeholder)`<br>`set(accessibility.state.expanded, $open)`<br>`set(accessibility.state.has-popup, listbox)` |
| 51 | `trigger`: event property ×2: Hangi işlem, alan, grup, property, tuş (Choice) | group: `pointer`, `gesture`, `keyboard`, `focus`, `cursor`; pointer: `click`, `double-click`, `press`, …; keyboard: `key`, `shortcut`, …; key: `Enter`, `Space`, `ArrowDown`, `Escape`, `Tab`, … | `pointer.click`, `keyboard.key("ArrowDown")` | — |
| 52 | `trigger`: action'lar (Choice); Enter ve Space click'i activation tuşu olarak üretir ([06](../language/06-behavior.md) §6.7) | action: `set`, `toggle`, `focus`, `scroll`, `prevent`, `stop`, …; state: `$open`, `$value`; `true`, `false` | `set $open = true`; `prevent`, `set $open = true` | `set(interaction.pointer.click, set $open = true)`<br>`set(interaction.keyboard.key("ArrowDown"), [prevent, set $open = true])` |
| 53 | `label`: ekle ve adlandır (Choice ×5, text model) | `inside(trigger)`, `after(trigger)`, `before(trigger)`, … | `inside(trigger)`, `"label"` | `add(inside(trigger))`<br>`rename(thing-1, label)` |
| 54 | `label`: set dizisi; `operator` `??` → sol: state → alan; sağ: parameter (Choice) | `operator`: `??`, `==`, …; state: `$selected`, …; `Option` alanları: `value`, `label`, `enabled`; parameters: `$options`, `$value`, `$placeholder` | `$selected.label ?? $placeholder` | `set(content.text.value, $selected.label ?? $placeholder)` |
| 55 | `label`: set dizisi ×4; fill için koşul (Choice) | color token; satır sayısı; overflow: `visible`, `clip`, `ellipsis`, `middle-ellipsis`; grow | `$selected ? color.text : color.text-muted`, `1`, `ellipsis`, `1` | `set(content.text.fill, $selected ? var(color.text) : var(color.text-muted))`<br>`set(content.text.max-lines, 1)`<br>`set(content.text.overflow, ellipsis)`<br>`set(layout.child.grow, 1)` |
| 56 | `chevron`: ekle ve adlandır (Choice ×5, text model) | `inside(trigger)`, `after(label)`, `before(label)`, … | `after(label)`, `"chevron"` | `add(after(label))`<br>`rename(thing-1, chevron)` |
| 57 | `chevron`: set dizisi ×3; rotate için koşul (Choice) | vector asset; angle; duration | `chevron-down`, `$open ? 180deg : 0deg`, `150ms` | `set(content.vector, chevron-down)`<br>`set(geometry.transform.rotate, $open ? 180deg : 0deg)`<br>`set(motion.transition.duration, 150ms)` |
| 58 | `backdrop`: ekle ve adlandır (Choice ×5, text model) | `inside(dropdown)`, `after(trigger)`, `before(trigger)`, … | `after(trigger)`, `"backdrop"` | `add(after(trigger))`<br>`rename(thing-1, backdrop)` |
| 59 | `backdrop`: set dizisi ×3 (Choice) | `state or parameter`: `$open`, …; position: `relative`, `absolute`, `fixed`, `sticky`; size: `fill`, `fit`, … | `$open`, `fixed`, `fill` | `set(existence.mounted, $open)`<br>`set(geometry.position, fixed)`<br>`set(geometry.size, fill)` |
| 60 | `backdrop`: event property ve action (Choice) | 51–52'deki gibi | `pointer.press`, `set $open = false` | `set(interaction.pointer.press, set $open = false)` |
| 61 | `list`: ekle ve adlandır (Choice ×5, text model) | `inside(dropdown)`, `after(backdrop)`, `before(backdrop)`, … | `after(backdrop)`, `"list"` | `add(after(backdrop))`<br>`rename(thing-1, list)` |
| 62 | `list`: set dizisi ×8; anchor alanları (Choice) | `state or parameter`; position; thing: `@dropdown`, `@trigger`, `@label`, `@chevron`, `@backdrop`; spacing; `true`, `false`; size | `$open`, `fixed`, `@trigger`, `4`, `true`, `true`, `true`, `280` | `set(existence.mounted, $open)`<br>`set(geometry.position, fixed)`<br>`set(geometry.position.anchor.to, @trigger)`<br>`set(geometry.position.anchor.offset, 4)`<br>`set(geometry.position.anchor.flip, true)`<br>`set(geometry.position.anchor.shift, true)`<br>`set(geometry.position.anchor.match-width, true)`<br>`set(geometry.size.max.height, 280)` |
| 63 | `list`: set dizisi ×6; `shadow` için `new list` → `new record` ve alanları (Choice) | spacing; color token; border width; radius; shadow alanları: `x`, `y`, `blur`, `spread`, `color`, `inset` | `4`, `color.surface`, `1`, `color.border-subtle`, `8`, `[{ y: 8, blur: 24, color: color.shadow }]` | `set(layout.distribution.padding, 4)`<br>`set(appearance.fill.color, var(color.surface))`<br>`set(appearance.border.width, 1)`<br>`set(appearance.border.color, var(color.border-subtle))`<br>`set(appearance.border.radius, 8)`<br>`set(appearance.effect.shadow, [{ y: 8, blur: 24, color: var(color.shadow) }])` |
| 64 | `list`: set dizisi ×11; focus, seçim, scroll ve semantics (Choice) | `true`, `false`; navigation: `horizontal-arrows`, `vertical-arrows`, `arrows`, `grid`; entry: `first`, `last`, `selected`, `last-focused`; restore: `previous`, `skip`, things; selection mode: `single`, `multiple`; value: `$value`; role; things | `true`, `true`, `vertical-arrows`, `true`, `selected`, `@trigger`, `single`, `$value`, `true`, `listbox`, `@trigger` | `set(interaction.focus.autofocus, true)`<br>`set(interaction.focus.focus-scope.trap, true)`<br>`set(interaction.focus.focus-scope.navigation, vertical-arrows)`<br>`set(interaction.focus.focus-scope.typeahead, true)`<br>`set(interaction.focus.focus-scope.entry, selected)`<br>`set(interaction.focus.focus-scope.restore, @trigger)`<br>`set(manipulation.selection.mode, single)`<br>`set(manipulation.selection.value, $value)`<br>`set(scroll.scrollable, true)`<br>`set(accessibility.role, listbox)`<br>`set(accessibility.relations.labelled-by, @trigger)` |
| 65 | `list`: set dizisi ×3; enter için `condition`: runtime değer, iki dalda `new record` (path map) (Choice) | runtime: `self.responsive.preference.reduced-motion`, …; path: `existence.opacity`, `geometry.transform.translate.y`, …; opacity; translate; duration; exit: `reverse`, `new record` | `reduced-motion ? { opacity: 0 } : { opacity: 0, translate.y: -4 }`, `120ms`, `reverse` | `set(motion.transition.enter.from, self.responsive.preference.reduced-motion ? { existence.opacity: 0 } : { existence.opacity: 0, geometry.transform.translate.y: -4 })`<br>`set(motion.transition.enter.duration, 120ms)`<br>`set(motion.transition.exit.to, reverse)` |
| 66 | `list`: event property ×2 ve action'lar (Choice); focus'un `trigger`'a dönüşü `restore`'dan gelir | key: `Escape`, `Tab`, `Enter`, …; action: `prevent`, `stop`, `set`, … | `key("Escape")`: `prevent`, `stop`, `set $open = false`; `key("Tab")`: `prevent`, `set $open = false` | `set(interaction.keyboard.key("Escape"), [prevent, stop, set $open = false])`<br>`set(interaction.keyboard.key("Tab"), [prevent, set $open = false])` |
| 67 | Hangi işlem, node, set dizisi; koşul (Choice); `@list` artık seçenek | node: `dropdown`, `trigger`, `label`, `chevron`, `backdrop`, `list`; `condition`: `$open`; thing: `@list`, `@backdrop`, …; `none` | `select`, `trigger`, `$open ? @list : none` | `select(trigger)`<br>`set(accessibility.relations.controls, $open ? @list : none)` |
| 68 | `option`: ekle ve adlandır (Choice ×5, text model) | `inside(list)`, `after(list)`, … | `inside(list)`, `"option"` | `add(inside(list))`<br>`rename(thing-1, option)` |
| 69 | `option`: set dizisi ×2 (Choice); `each` önce, `$item` sonra seçenek olur; key `Option`'ın `key value`'sundan gelir | source: `$options`; `$item` alanları: `value`, `label`, `enabled` | `$options`, `$item.value` | `set(structure.each, $options)`<br>`set(identity.id, $item.value)` |
| 70 | `option`: set dizisi ×5 (Choice) | size; flow; padding; spacing; alignment; radius | `32`, `horizontal`, `horizontal` → `8`, `center`, `4` | `set(geometry.size.height, 32)`<br>`set(layout.flow, horizontal)`<br>`set(layout.distribution.padding.horizontal, 8)`<br>`set(layout.distribution.alignment, center)`<br>`set(appearance.border.radius, 4)` |
| 71 | `option`: set dizisi ×5; `??`, koşul ve runtime değer (Choice); `accessibility.state.selected` `manipulation.selected`'dan türetilir, set edilmez | `$item` alanları; `operator`: `??`, …; `true`, `false`; runtime: `self.interaction.focus.focused`, `self.interaction.pointer.hovered`, `self.manipulation.selected`, …; color token, `none`; role | `$item.enabled ?? true`, `true`, `true`, `focused ? color.highlight : none`, `option` | `set(existence.enabled, $item.enabled ?? true)`<br>`set(interaction.focus.focusable, true)`<br>`set(manipulation.selectable, true)`<br>`set(appearance.fill.color, self.interaction.focus.focused ? var(color.highlight) : none)`<br>`set(accessibility.role, option)` |
| 72 | `option`: event property ve action (Choice); `$value`'yu `manipulation.selection` yazar, Enter ve Space click üretir | 51–52'deki gibi | `pointer.click`, `set $open = false` | `set(interaction.pointer.click, set $open = false)` |
| 73 | `option` › `label`: ekle ve adlandır (Choice ×5; ad belgede var, text model çağrılmaz) | `inside(option)`, `after(option)`, …; `thing-1`, `generate with text model`, existing texts: `"label"`, … | `inside(option)`, `"label"` | `add(inside(option))`<br>`rename(thing-1, label)` |
| 74 | `option` › `label`: set dizisi ×3; alan ve koşul (Choice) | `$item` alanları; runtime: `self.existence.enabled`, …; color token; grow | `$item.label`, `self.existence.enabled ? color.text : color.text-disabled`, `1` | `set(content.text.value, $item.label)`<br>`set(content.text.fill, self.existence.enabled ? var(color.text) : var(color.text-disabled))`<br>`set(layout.child.grow, 1)` |
| 75 | `check`: ekle ve adlandır (Choice ×5, text model) | `inside(option)`, `after(option/label)`, `before(option/label)`, … | `after(option/label)`, `"check"` | `add(after(option/label))`<br>`rename(thing-1, check)` |
| 76 | `check`: set dizisi ×2; `operator` `==` (Choice) | vector asset; `==`; `$item` alanları; parameter | `check`, `$item.value == $value` | `set(content.vector, check)`<br>`set(existence.visible, $item.value == $value)` |
| 77 | Hangi işlem, node, alan, property (Choice ×4) | …; `dropdown`, …; `structure`; `slot`, `parameters`, `example`, `spread`, `package` | `select`, `dropdown`, `structure`, `example` | `select(dropdown)` |
| 78 | Alan `options`: `new list`; `add item` ×4, her item `new record`: `value` ve `label` (text model ×8), French'te ayrıca `enabled` → `false`; `finish` | alanlar: `options`, `value`, `placeholder`; `add item`, `finish`; `add field`, `finish`; `true`, `false` | 4 item, French'te `enabled: false` | — |
| 79 | Alan `placeholder`: değer (Choice) → text model; `finish` | `generate with text model`, existing texts | `"Select a language"` | `set(structure.example, { options: [{ value: "en", label: "English" }, { value: "tr", label: "Turkish" }, { value: "de", label: "German" }, { value: "fr", label: "French", enabled: false }], placeholder: "Select a language" })` |
| 80 | Bitti mi? (Noul ×8 ∥ Score) → Hangi işlem? (Choice) | `create`, `open`, `select`, `add`, `set`, `remove`, `rename`, … `done` | `done` | — |

### Text model çağrıları

Toplam 22 çağrı. Template'in içinde görünen metinler ifadedir (`$item.label`, `$placeholder`), bu yüzden orada text model gerekmez. Jev sadece sonlu seçenekten seçer; adlar ve içerik metni sonlu bir listeden gelmez.

| Değer | Adet | Neden |
|---|---|---|
| Thing adları: `dropdown`, `trigger`, `label`, `chevron`, `backdrop`, `list`, `option`, `check` | 8 | `@trigger` ve `@list` referansları bu adlarla kurulur; diğerleri layers'ta okunurluk içindir. İkinci `label` mevcut metinden seçilir (73). |
| Parameter adları: `options`, `value`, `placeholder` | 3 | Template'in dışa açtığı arayüz. |
| State adları: `open`, `selected` | 2 | Ad bir text değeridir. |
| Örnek option'lar: 4 `label`, 4 `value` | 8 | İstekteki dil adlarından türetilir. |
| Örnek `placeholder`: `"Select a language"` | 1 | Kullanıcıya görünen metin. |

Çağrıların 13'ü ad. Adlar için tek bir toplu çağrı daha ucuz olabilir, ama agent.md bunu tanımlamıyor.

### Bitti kontrolü

Agent aşağıdaki Noul ifadelerini ve Score rubric'ini tek istekte, paralel sorar. Bütün Noul değerleri yüksekse (ör. ≥ 0.9) ve Score yeterliyse `done` seçer. Düşük çıkan ifade, ilgili thing'i `select` edip döngüye dönmesine yol açar. Geçerlilik ayrıca sorulmaz, çünkü checker her komuttan sonra çalışır.

Noul:

```
The dropdown template has an options parameter.
The list is mounted only while $open is true.
Clicking the trigger opens the list.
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
Accessibility: roles, names, the expanded and has-popup states and the controls relation are set.
Consistency: every color is a token and every number is one of the offered steps.
Example: structure.example shows the four options and French is disabled.
```

### Zorlanılan yerler

1. **Lambda.** `find` bir lambda alır: `$o -> $o.value == $value` (34–35). [08](../language/08-document-editor.md) §8.6 function çağrısını bir ifade türü olarak sunar ama lambda'nın nasıl kurulduğunu ve parametresinin adını tanımlamaz; §8.7'nin ad tablosunda lambda parametresi yoktur. Engine'in `$o` gibi bir ad verdiği varsayıldı.
2. **Type'lar.** `Option`'ın `types.dsn`'de hazır olduğu varsayıldı (13). Agent onu `create(type, Option, none)` ve alan başına `set` ile de kurabilirdi ([08](../language/08-document-editor.md) §8.3). `key value` sayesinde `structure.each` açık bir key istemez (69).
3. **`bind` ve seçimin type'ı.** `$value` `bind text?` olmalıdır (17). `bind` olmadan `manipulation.selection.value: $value` tek yönlü olur ve kullanıcının seçimi atılır; `bind text` ile lvalue'nun type'ı leaf'inkine tam eşit olmaz (D2107). Agent bu type'ı, parameter'ın ileride hangi satıra bağlanacağını bilmeden seçer.
4. **Group'lar.** Shorthand'i olmayan group'lar (`geometry.position.anchor`, `interaction.focus.focus-scope`, `manipulation.selection`, `accessibility.state`, `motion.transition`) record almaz (D2101). Agent her alanı ayrı bir `set` ile yazar (62–66); birkaç leaf'i tek seçimde yazan bir komut yok.
5. **Built-in davranışlar.** Açılışta focus'u ve kaydırmayı `interaction.focus.autofocus` ile `focus-scope.entry: selected` yapar ([06](../language/06-behavior.md) §7.3, §7.8); `$value`'yu seçim yazar; Enter ve Space activation tuşları olduğu için tek bir click satırı yeter ([06](../language/06-behavior.md) §6.7). Agent bunları seçeneklerden değil, row'ların `meaning`'inden ve `conventions`'ından öğrenmelidir; isteğin "klavyeyle tamamen kullanılabilsin" kısmı bu bilgiye dayanır.
6. **Ham değerler.** Sayılar literal'dir: package'ta sayı token'ı yoktur ve token yokken sunulacak varsayılan adımlar açık bir sorudur ([agent.md](../agent.md), "Token'ı olmayan değerler"). `chevron-down` ve `check` `assets/`'te yoksa agent bir vector path'ini sonlu seçimle çizemez.
7. **Adlar.** Her thing önce `thing-1` adıyla doğar ve `rename` ile adlandırılır; anlamlı bir ad iki komut ve bir text model çağrısı ister. Yeni adlar (thing, parameter, state) sonlu bir kümeden gelmez.
8. **Tuş adları.** `interaction.keyboard.key(…)`'in seçenekleri row'un options facet'indedir: [06](../language/06-behavior.md) §6.2'nin adları ve karakter tuşları, sonra phase (51, 66). Liste uzundur; agent.md'nin "Seçenek sayısı" açık noktasına girer.
9. **Örnek.** Örnek option'lar template root'un `structure.example`'ıdır ([03](../language/03-things.md) §6); agent bir preview screen'i kurmaz (77–79). French'in `enabled` alanı optional olduğu için sadece o item'da eklenir.
10. **Kopyalama.** Bir değeri kopyalayan komut yok; `duplicate` sadece thing'leri kopyalar. `set $open = true` iki handler'a ayrı ayrı kurulur (52).
11. **Relation.** `accessibility.relations.controls` `$open ? @list : none` olarak kurulur (67): `list` kapalıyken mount'lu değildir ve düz `@list` her seferinde R7018 uyarısı verirdi.
