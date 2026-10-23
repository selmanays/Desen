---
type: plan
status: planned
scope: core
---

# Sample: Dropdown

Bu örnek dilin hedef yeteneklerini açıklar; çalışan engine’in veya App’in bütün örneği desteklediği iddiası değildir. Uygulanan sınır [kapsamda](../engine-scope.md), yetkili kurallar [spec’tedir](../language/README.md).

Bir trigger ve altında açılan option listesi. Option'lar bir parameter'dan gelir, biri disabled. Klavyeyle tamamen kullanılabilir; dışarı tıklanınca ya da Escape ile kapanır.

Kod Desen language 1'dir ([language.md](../language.md), ayrıntılar [language/](../language/01-syntax.md)). Her başlık package'ın bir dosyasıdır; altındaki blok o dosyanın canonical metnidir. Package bir library'dir: bir template, bir type ve bir color collection'ı. `assets/vectors/chevron-down.svg` ve `assets/vectors/check.svg` gösterilmedi. Bir host template'i `structure.instance: dropdown` ile yerleştirir ve seçimi `value: $language` gibi bir `bind` argument'ıyla alır; kullanımı [chat](chat.md)'tedir.

## templates/dropdown.dsn

```
thing dropdown
  state.local: { $open = false }
  state.derived: { $selected = find($options, $x1 -> $x1.value == $value) }
  structure.template: true
  structure.parameters: { $options: list<Option>, $value: bind text?, $placeholder: text }
  structure.example: {
    options: [{ value: "en", label: "English" }, { value: "tr", label: "Turkish" }, { value: "de", label: "German" }, { value: "fr", label: "French", enabled: false }],
    placeholder: "Select a language",
  }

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
- **Belge:** o anki package, `data.schema` ile birlikte agent'ın anlayacağı yapıda: page’ler ve içlerindeki bağımsız thing’ler, thing'ler, atanmış property'ler, type'lar, token'lar, `assets/`. Başlangıçta package'ta manifest, `types.dsn`'deki `Option`, `variables/color.dsn` ve iki vector asset vardır; page yoktur.
- **Adım bağlamı:** seçili thing (ör. `trigger`), son komut (ör. `set(layout.flow, horizontal)`), yarım kurulmuş değer (ör. `$open ? ? : ?`) ve o an sorulan kademe (alan, grup, property, ifade parçası).
- **Plan yok:** her adımda bir sonraki işlemi Jev seçer ([agent.md](../agent.md), açık noktalar).
- **Seçenekler engine'den gelir:** her soru için `data.schema` ve o anki belgeden üretilir. Belgede olmayan şey seçenek olmaz: `@list` ancak `list` eklendikten, `$item.*` ancak `structure.each` atandıktan sonra listelenir.
- **Paralel sorular:** aynı adımın soruları tek istekte, aynı state'e karşı değerlendirilir (tabloda `a`/`b`). Choice seçimi, Score puanı probabilities ve confidence ile birlikte döner; Noul 0..1 arası bir değer döner.
- **Değerler:** renkler `variables/color.dsn`'in token'larıdır; agent onları `design variable` olarak seçer ve belgede `var(…)` olarak yazılır. Package'ta number ya da length token'ı yoktur; sayılar, token yokken sunulacak varsayılan adımlardan seçilir. Bu adımlar açık bir sorudur ([agent.md](../agent.md), açık noktalar); aşağıdaki listeler bir varsayımdır.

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
- **Tam ayrıntı:** 1–28 template'in, parameter'larının ve `state.local`'ın, 36–44 `trigger`'ın ilk sabit olmayan değerinin bütün sorularıdır; buralarda ad Choice'ları dışında hiçbir soru atlanmadı. Diğer satırlar birkaç soruyu tek satırda toplar.
- **Hangi işlem?** 1–28'de ve 36'da kendi satırında yazılır. "Hangi işlem, …" diye başlayan satırlar (29, 65, 75) onu diğer sorularla birlikte yazar; "set dizisi", "ekle ve adlandır" ve "event property" onu kısaltmanın içinde sayar. 30–34, 37–44, 50, 76 ve 77 yeni bir işlem başlatmaz, önceki satırın komutunu kurar.
- **set dizisi** = Hangi işlem → alan → (grup) → property → (değerin türü) → değer, hepsi Choice. Sabit olmayan değerler 40–44'teki gibi önce tür, sonra parçalar sırasıyla kurulur.
- **ekle ve adlandır** = Hangi işlem (`add`) → Nereye → Hangi işlem (`rename`) → Hangi node → ad için text model. Ad sorusu tek seçeneklidir ve Jev'e gitmez: engine'in adı `thing-1` thing'in şimdiki adıdır ve sunulmaz ([08](../language/08-document-editor.md) §8.7 madde 2). Önceki `thing-1` yeniden adlandırıldığı için her `add` yine `thing-1` doğurur.
- **Ad soruları:** text model'den önce engine'in adı (`template-1`, `$param1`, `$state1`, `$derived1`) ile `generate with text model` arasında bir Choice sorulur ve agent ikincisini seçer; tabloda sadece text model satırı yazıldı. `structure.each`'in alias'ında agent engine'in adını seçer: ağaçta başka `structure.each` olmadığı için `as` yazılmaz ve örtük `$item` kullanılır (67). Lambda parametresi bir ad sorusu değildir; editor onu `$x1` diye kendisi adlandırır (32).
- **Template:** `create(template)` bağımsız tanımı açar ve seçimi kaldırır. 4–5 root seçimini açıkça gösterir.

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| 1 | Hangi işlem? (Choice; page yok, `open` sunulmaz) | `select`, `delete`, `create`, `add-asset`, `rename`, `done` | `create` | — |
| 2 | Hangi tür? (Choice; page yaratılır; library yayım kuralları ayrıca uygulanır) | `page`, `type`, `collection` | `page` | — |
| 3 | Ad (text model) | — | `"dropdown"` | `create(template, dropdown, none)` |
| 4 | Hangi işlem? (Choice; page ve thing yaratıldı, `add` thing’i seçti) | `create`, `open`, `select`, `add`, … `done` | `select` | — |
| 5 | Hangi node? (Choice) | `dropdown`, `Option`, `color`, manifest, `none` | `dropdown` | `select(dropdown)` |
| 6 | Hangi işlem? (Choice; template rolü açıkça yazıldı) | `create`, `open`, `select`, `add`, `set`, `rename`, … `done` | `set` | — |
| 7 | Hangi alan? (Choice) | `identity`, `existence`, `geometry`, … `structure`: entry'si sunulabilen domain'ler; `actions` ve `responsive` hiç sunulmaz | `structure` | — |
| 8 | Hangi property? (Choice) | `slot`, `parameters`, `example`, `spread`, `package` | `parameters` | — |
| 9 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 10 | Entry adı (text model) | — | `"options"` | — |
| 11 | Type? (Choice) → item type? (Choice) | `text`, `number`, `boolean`, `color`, `symbol`, `list`, `Option`, …; `text`, `number`, `Option`, … | `list` → `Option` | — |
| 12 | Default? (Choice) | `default yok`, `[]` | `default yok` | — |
| 13 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 14 | Entry adı (text model) | — | `"value"` | — |
| 15 | Type? → optional? → `bind`? (Choice ×3; optional bir parameter'ın default'u sorulmaz, D3010) | `text`, `number`, `boolean`, `list`, `Option`, …; `text`, `text?`; `bind text?`, `text?` | `text` → `text?` → `bind text?` | — |
| 16 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 17 | Entry adı (text model) | — | `"placeholder"` | — |
| 18 | Type? (Choice) | `text`, `number`, `boolean`, `color`, `symbol`, `list`, … | `text` | — |
| 19 | Default? (Choice) | `default yok`, `generate with text model` | `default yok` | — |
| 20 | Sonraki entry? (Choice) | `add entry`, `finish` | `finish` | `set(structure.parameters, { $options: list<Option>, $value: bind text?, $placeholder: text })` |
| 21 | Hangi işlem? (Choice) | `create`, `open`, `select`, `add`, `place`, `set-entry`, `set`, `remove`, `rename`, … `done` | `set` | — |
| 22 | Hangi alan? (Choice) | 7'deki gibi | `state` | — |
| 23 | Hangi property? (Choice) | `local`, `derived`, `history`, `mode` | `local` | — |
| 24 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 25 | Entry adı (text model) | — | `"open"` | — |
| 26 | Type? (Choice) | `text`, `number`, `boolean`, `color`, `symbol`, `list`, … | `boolean` | — |
| 27 | Default? (Choice) | `true`, `false` | `false` | — |
| 28 | Sonraki entry? (Choice; type default'un literal type'ı olduğu için yazılmaz, [08](../language/08-document-editor.md) §8.10) | `add entry`, `finish` | `finish` | `set(state.local, { $open = false })` |
| 29 | Hangi işlem, alan, property (Choice ×3; var olan `local` yeni bir entry eklemek için yine sunulur) | …; `identity` … `structure`; `local`, `derived`, `history`, `mode` | `set`, `state`, `derived` | — |
| 30 | Sonraki entry? (Choice) → entry adı (text model) | `add entry`, `finish` | `add entry` → `"selected"` | — |
| 31 | Değerin türü? (Choice) | `constant`, `state or parameter`, `operator`, `function`, `condition`, `match`, … | `function` | — |
| 32 | Function: group → function → list argument'ı → lambda gövdesinin türü (Choice ×4); lambda parametresini editor `$x1` diye adlandırır ([08](../language/08-document-editor.md) §8.6 madde 10) | `math`, `text`, `collection`, …; `find`, `filter`, `count`, `first`, …; `$options`; `operator`, `state or parameter`, … | `collection` → `find` → `$options` → `operator` | — |
| 33 | Lambda: operator ve iki yanı (Choice ×3) | `==`, `!=`, `and`, …; `$x1.value`, `$x1.label`, `$x1.enabled`; `$value`, `$placeholder` | `==`, `$x1.value`, `$value` | — |
| 34 | Sonraki entry? (Choice) | `add entry`, `finish` | `finish` | `set(state.derived, { $selected = find($options, $x1 -> $x1.value == $value) })` |
| 35 | `trigger`: ekle ve adlandır (Choice ×4, text model) | `area(dropdown)`, `inside(dropdown)` | `inside(dropdown)`, `"trigger"` | `add(inside(dropdown))`<br>`rename(thing-1, trigger)` |
| 36 | Hangi işlem? (Choice; `trigger`'ın satırı yok, `remove` sunulmaz) | `create`, `open`, `select`, `add`, `set`, `rename`, … `done` | `set` | — |
| 37 | Hangi alan? (Choice) | 7'deki gibi | `appearance` | — |
| 38 | Hangi grup? (Choice) | `fill`, `border`, `effect`, `clipping` | `border` | — |
| 39 | Hangi property? (Choice) | `width`, `color`, `style`, `alignment`, `radius` | `color` | — |
| 40 | Değerin türü? (Choice; leaf'in type'ı `Paint`, type'ı uyan state ya da parameter yok) | `design variable`, `runtime value`, `function`, `condition`, `match`, `new record` | `condition` | — |
| 41 | Koşul: değerin türü? (Choice) | `constant`, `state or parameter`, `runtime value`, `operator`, `function`, … | `state or parameter` | — |
| 42 | Koşul: hangisi? (Choice) | `$open`, `$value`, `$selected` | `$open` | — |
| 43a | true dalı: değerin türü? (Choice) | `design variable`, `runtime value`, `function`, `condition`, `match`, `new record`, `none` | `design variable` | — |
| 43b | false dalı: değerin türü? (Choice) | aynı | `design variable` | — |
| 44a | true dalı: design variable? (Choice) | `color.surface`, `color.accent`, `color.border`, … (color) | `color.accent` | — |
| 44b | false dalı: design variable? (Choice) | aynı | `color.border` | `set(appearance.border.color, $open ? var(color.accent) : var(color.border))` |
| 45 | `trigger`: set dizisi ×6 (Choice) | flow: `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free`; spacing; padding: `padding`, `horizontal`, `vertical`, `top`, `end`, `bottom`, `start`; alignment: `start`, `center`, `end`, `stretch`, `baseline`; size | `horizontal`, `8`, `horizontal` → `12`, `center`, `240`, `36` | `set(layout.flow, horizontal)`<br>`set(layout.distribution.gap, 8)`<br>`set(layout.distribution.padding.horizontal, 12)`<br>`set(layout.distribution.alignment, center)`<br>`set(geometry.size.width, 240)`<br>`set(geometry.size.height, 36)` |
| 46 | `trigger`: set dizisi ×3 (Choice) | token; border width; radius | `color.surface`, `1`, `6` | `set(appearance.fill.color, var(color.surface))`<br>`set(appearance.border.width, 1)`<br>`set(appearance.border.radius, 6)` |
| 47 | `trigger`: set dizisi ×2 (Choice) | `auto`, `true`, `false`; cursor: `auto`, `default`, `pointer`, `i-beam`, `grab`, … | `true`, `pointer` | `set(interaction.focus.focusable, true)`<br>`set(interaction.cursor, pointer)` |
| 48 | `trigger`: set dizisi ×4 (Choice) | role: `button`, `combobox`, `listbox`, `option`, `menu`, …; label ve expanded: `state or parameter`; has-popup: `menu`, `listbox`, `tree`, `grid`, `dialog` | `combobox`, `$placeholder`, `$open`, `listbox` | `set(accessibility.role, combobox)`<br>`set(accessibility.label, $placeholder)`<br>`set(accessibility.state.expanded, $open)`<br>`set(accessibility.state.has-popup, listbox)` |
| 49 | `trigger`: event property ×2: Hangi işlem, alan, grup, property, tuş (Choice) | group: `pointer`, `gesture`, `keyboard`, `focus`, `cursor`; pointer: `click`, `double-click`, `press`, …; keyboard: `key`, `shortcut`, …; key: `Enter`, `Space`, `ArrowDown`, `Escape`, `Tab`, … | `pointer.click`, `keyboard.key("ArrowDown")` | — |
| 50 | `trigger`: action'lar (Choice); Enter ve Space click'i activation tuşu olarak üretir ([06](../language/06-behavior.md) §6.7) | action: `set`, `toggle`, `focus`, `scroll`, `prevent`, `stop`, …; state: `$open`, `$value`; `true`, `false` | `set $open = true`; `prevent`, `set $open = true` | `set(interaction.pointer.click, set $open = true)`<br>`set(interaction.keyboard.key("ArrowDown"), [prevent, set $open = true])` |
| 51 | `label`: ekle ve adlandır (Choice ×4, text model) | `inside(trigger)`, `after(trigger)`, `before(trigger)`, … | `inside(trigger)`, `"label"` | `add(inside(trigger))`<br>`rename(thing-1, label)` |
| 52 | `label`: set dizisi; `operator` `??` → sol: state → alan; sağ: parameter (Choice) | `operator`: `??`, `==`, …; state: `$selected`, …; `Option` alanları: `value`, `label`, `enabled`; parameters: `$options`, `$value`, `$placeholder` | `$selected.label ?? $placeholder` | `set(content.text.value, $selected.label ?? $placeholder)` |
| 53 | `label`: set dizisi ×4; fill için koşul (Choice) | color token; satır sayısı; overflow: `visible`, `clip`, `ellipsis`, `middle-ellipsis`; grow | `$selected ? color.text : color.text-muted`, `1`, `ellipsis`, `1` | `set(content.text.fill, $selected ? var(color.text) : var(color.text-muted))`<br>`set(content.text.max-lines, 1)`<br>`set(content.text.overflow, ellipsis)`<br>`set(layout.child.grow, 1)` |
| 54 | `chevron`: ekle ve adlandır (Choice ×4, text model) | `inside(trigger)`, `after(label)`, `before(label)`, … | `after(label)`, `"chevron"` | `add(after(label))`<br>`rename(thing-1, chevron)` |
| 55 | `chevron`: set dizisi ×3; rotate için koşul (Choice) | vector asset; angle; duration | `chevron-down`, `$open ? 180deg : 0deg`, `150ms` | `set(content.vector, chevron-down)`<br>`set(geometry.transform.rotate, $open ? 180deg : 0deg)`<br>`set(motion.transition.duration, 150ms)` |
| 56 | `backdrop`: ekle ve adlandır (Choice ×4, text model) | `inside(dropdown)`, `after(trigger)`, `before(trigger)`, … | `after(trigger)`, `"backdrop"` | `add(after(trigger))`<br>`rename(thing-1, backdrop)` |
| 57 | `backdrop`: set dizisi ×3 (Choice) | `state or parameter`: `$open`, …; position: `relative`, `absolute`, `fixed`, `sticky`; size: `fill`, `fit`, … | `$open`, `fixed`, `fill` | `set(existence.mounted, $open)`<br>`set(geometry.position, fixed)`<br>`set(geometry.size, fill)` |
| 58 | `backdrop`: event property ve action (Choice) | 49–50'deki gibi | `pointer.press`, `set $open = false` | `set(interaction.pointer.press, set $open = false)` |
| 59 | `list`: ekle ve adlandır (Choice ×4, text model) | `inside(dropdown)`, `after(backdrop)`, `before(backdrop)`, … | `after(backdrop)`, `"list"` | `add(after(backdrop))`<br>`rename(thing-1, list)` |
| 60 | `list`: set dizisi ×8; anchor alanları (Choice) | `state or parameter`; position; thing: `@dropdown`, `@trigger`, `@label`, `@chevron`, `@backdrop`; spacing; `true`, `false`; size | `$open`, `fixed`, `@trigger`, `4`, `true`, `true`, `true`, `280` | `set(existence.mounted, $open)`<br>`set(geometry.position, fixed)`<br>`set(geometry.position.anchor.to, @trigger)`<br>`set(geometry.position.anchor.offset, 4)`<br>`set(geometry.position.anchor.flip, true)`<br>`set(geometry.position.anchor.shift, true)`<br>`set(geometry.position.anchor.match-width, true)`<br>`set(geometry.size.max.height, 280)` |
| 61 | `list`: set dizisi ×6; `shadow` için `new list` → `new record` ve alanları (Choice) | spacing; color token; border width; radius; shadow alanları: `x`, `y`, `blur`, `spread`, `color`, `inset` | `4`, `color.surface`, `1`, `color.border-subtle`, `8`, `[{ y: 8, blur: 24, color: color.shadow }]` | `set(layout.distribution.padding, 4)`<br>`set(appearance.fill.color, var(color.surface))`<br>`set(appearance.border.width, 1)`<br>`set(appearance.border.color, var(color.border-subtle))`<br>`set(appearance.border.radius, 8)`<br>`set(appearance.effect.shadow, [{ y: 8, blur: 24, color: var(color.shadow) }])` |
| 62 | `list`: set dizisi ×11; focus, seçim, scroll ve semantics (Choice) | `true`, `false`; navigation: `horizontal-arrows`, `vertical-arrows`, `arrows`, `grid`; entry: `first`, `last`, `selected`, `last-focused`; restore: `previous`, `skip`, things; selection mode: `single`, `multiple`; value: `$value`; role; things | `true`, `true`, `vertical-arrows`, `true`, `selected`, `@trigger`, `single`, `$value`, `true`, `listbox`, `@trigger` | `set(interaction.focus.autofocus, true)`<br>`set(interaction.focus.focus-scope.trap, true)`<br>`set(interaction.focus.focus-scope.navigation, vertical-arrows)`<br>`set(interaction.focus.focus-scope.typeahead, true)`<br>`set(interaction.focus.focus-scope.entry, selected)`<br>`set(interaction.focus.focus-scope.restore, @trigger)`<br>`set(manipulation.selection.mode, single)`<br>`set(manipulation.selection.value, $value)`<br>`set(scroll.scrollable, true)`<br>`set(accessibility.role, listbox)`<br>`set(accessibility.relations.labelled-by, @trigger)` |
| 63 | `list`: set dizisi ×3; enter için `condition`: runtime değer, iki dalda `new record` (path map) (Choice) | runtime: `self.responsive.preference.reduced-motion`, …; path: `existence.opacity`, `geometry.transform.translate.y`, …; opacity; translate; duration; exit: `reverse`, `new record` | `reduced-motion ? { opacity: 0 } : { opacity: 0, translate.y: -4 }`, `120ms`, `reverse` | `set(motion.transition.enter.from, self.responsive.preference.reduced-motion ? { existence.opacity: 0 } : { existence.opacity: 0, geometry.transform.translate.y: -4 })`<br>`set(motion.transition.enter.duration, 120ms)`<br>`set(motion.transition.exit.to, reverse)` |
| 64 | `list`: event property ×2 ve action'lar (Choice); focus'un `trigger`'a dönüşü `restore`'dan gelir | key: `Escape`, `Tab`, `Enter`, …; action: `prevent`, `stop`, `set`, … | `key("Escape")`: `prevent`, `stop`, `set $open = false`; `key("Tab")`: `prevent`, `set $open = false` | `set(interaction.keyboard.key("Escape"), [prevent, stop, set $open = false])`<br>`set(interaction.keyboard.key("Tab"), [prevent, set $open = false])` |
| 65 | Hangi işlem, node, set dizisi; koşul (Choice); `@list` artık seçenek | node: `dropdown`, `trigger`, `label`, `chevron`, `backdrop`, `list`; `condition`: `$open`; thing: `@list`, `@backdrop`, …; `none` | `select`, `trigger`, `$open ? @list : none` | `select(trigger)`<br>`set(accessibility.relations.controls, $open ? @list : none)` |
| 66 | `option`: ekle ve adlandır (Choice ×4, text model) | `inside(list)`, `after(list)`, … | `inside(list)`, `"option"` | `add(inside(list))`<br>`rename(thing-1, option)` |
| 67 | `option`: set dizisi ×2 (Choice); `each` önce, `$item` sonra seçenek olur; alias engine'in adıdır: ağaçta başka `structure.each` yok, `as` yazılmaz ([08](../language/08-document-editor.md) §8.7); key `Option`'ın `key value`'sundan gelir | source: `$options`; alias: örtük `$item`, `generate with text model`; `$item` alanları: `value`, `label`, `enabled` | `$options`, örtük `$item`, `$item.value` | `set(structure.each, $options)`<br>`set(identity.id, $item.value)` |
| 68 | `option`: set dizisi ×5 (Choice) | size; flow; padding; spacing; alignment; radius | `32`, `horizontal`, `horizontal` → `8`, `center`, `4` | `set(geometry.size.height, 32)`<br>`set(layout.flow, horizontal)`<br>`set(layout.distribution.padding.horizontal, 8)`<br>`set(layout.distribution.alignment, center)`<br>`set(appearance.border.radius, 4)` |
| 69 | `option`: set dizisi ×5; `??`, koşul ve runtime değer (Choice); `accessibility.state.selected` `manipulation.selected`'dan türetilir, set edilmez | `$item` alanları; `operator`: `??`, …; `true`, `false`; runtime: `self.interaction.focus.focused`, `self.interaction.pointer.hovered`, `self.manipulation.selected`, …; color token, `none`; role | `$item.enabled ?? true`, `true`, `true`, `focused ? color.highlight : none`, `option` | `set(existence.enabled, $item.enabled ?? true)`<br>`set(interaction.focus.focusable, true)`<br>`set(manipulation.selectable, true)`<br>`set(appearance.fill.color, self.interaction.focus.focused ? var(color.highlight) : none)`<br>`set(accessibility.role, option)` |
| 70 | `option`: event property ve action (Choice); `$value`'yu `manipulation.selection` yazar, Enter ve Space click üretir | 49–50'deki gibi | `pointer.click`, `set $open = false` | `set(interaction.pointer.click, set $open = false)` |
| 71 | `option` › `label`: ekle ve adlandır (Choice ×4, text model; ad sorusunun tek seçeneği `generate with text model`'dir, belgedeki `label` adı seçenek olmaz) | `inside(option)`, `after(option)`, … | `inside(option)`, `"label"` | `add(inside(option))`<br>`rename(thing-1, label)` |
| 72 | `option` › `label`: set dizisi ×3; alan ve koşul (Choice) | `$item` alanları; runtime: `self.existence.enabled`, …; color token; grow | `$item.label`, `self.existence.enabled ? color.text : color.text-disabled`, `1` | `set(content.text.value, $item.label)`<br>`set(content.text.fill, self.existence.enabled ? var(color.text) : var(color.text-disabled))`<br>`set(layout.child.grow, 1)` |
| 73 | `check`: ekle ve adlandır (Choice ×4, text model) | `inside(option)`, `after(option/label)`, `before(option/label)`, … | `after(option/label)`, `"check"` | `add(after(option/label))`<br>`rename(thing-1, check)` |
| 74 | `check`: set dizisi ×2; `operator` `==` (Choice) | vector asset; `==`; `$item` alanları; parameter | `check`, `$item.value == $value` | `set(content.vector, check)`<br>`set(existence.visible, $item.value == $value)` |
| 75 | Hangi işlem, node, Hangi işlem, alan, property (Choice ×5) | …; `dropdown`, …; …; `structure`; `slot`, `parameters` (var olan, yeni entry), `example`, `spread`, `package` | `select`, `dropdown`, `set`, `structure`, `example` | `select(dropdown)` |
| 76 | Alan `options`: `new list`; `add item` ×4, her item `new record`: `value` ve `label` (text model ×8), French'te ayrıca `enabled` → `false`; `finish` | alanlar: `options`, `value`, `placeholder`; `add item`, `finish`; `add field`, `finish`; `true`, `false` | 4 item, French'te `enabled: false` | — |
| 77 | Alan `placeholder`: değer (Choice) → text model; `finish` | `generate with text model`, existing texts | `"Select a language"` | `set(structure.example, { options: [{ value: "en", label: "English" }, { value: "tr", label: "Turkish" }, { value: "de", label: "German" }, { value: "fr", label: "French", enabled: false }], placeholder: "Select a language" })` |
| 78 | Bitti mi? (Noul ×8 ∥ Score) → Hangi işlem? (Choice) | `create`, `open`, `select`, `add`, `place`, `set-entry`, `set`, `remove`, `rename`, … `done` | `done` | — |

### Text model çağrıları

Toplam 23 çağrı. Template'in içinde görünen metinler ifadedir (`$item.label`, `$placeholder`), bu yüzden orada text model gerekmez. Jev sadece sonlu seçenekten seçer. Engine her yeni ada kendi adını verir; anlamlı adlar ve içerik metni text model'den gelir.

| Değer | Adet | Neden |
|---|---|---|
| Thing adları: `dropdown`, `trigger`, `label` (iki kez), `chevron`, `backdrop`, `list`, `option`, `check` | 9 | `@trigger` ve `@list` referansları bu adlarla kurulur; diğerleri layers'ta okunurluk içindir. İkinci `label` de text model'den gelir, çünkü bir ad sorusu belgedeki metinleri sunmaz (71). |
| Parameter adları: `options`, `value`, `placeholder` | 3 | Template'in dışa açtığı arayüz. |
| State adları: `open`, `selected` | 2 | Ad bir text değeridir. |
| Örnek option'lar: 4 `label`, 4 `value` | 8 | İstekteki dil adlarından türetilir. |
| Örnek `placeholder`: `"Select a language"` | 1 | Kullanıcıya görünen metin. |

Çağrıların 14'ü ad. Agent thing'leri yeniden adlandırmasaydı ve engine'in adlarını (`$param1` gibi) seçseydi bu çağrılar olmazdı. Adlar için tek bir toplu çağrı daha ucuz olabilir, ama agent.md bunu tanımlamıyor.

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

1. **Lambda.** `find` bir lambda alır: `$x1 -> $x1.value == $value` (32–33). Parametrenin adı bir seçenek değildir; editor onu `$x1` diye kendisi verir. Gövde, `find`'ın imzasındaki lambda result type'ını (`boolean`) bekleyen sıradan bir hole'dur ([08](../language/08-document-editor.md) §8.6 madde 10).
2. **Type'lar.** `Option`'ın `types.dsn`'de hazır olduğu varsayıldı (11). Agent onu `create(type, Option, none)` ve alan başına `set` ile de kurabilirdi ([08](../language/08-document-editor.md) §8.3). `key value` sayesinde `structure.each` açık bir key istemez (67).
3. **`bind` ve seçimin type'ı.** `$value` `bind text?` olmalıdır (15). `bind` olmadan `manipulation.selection.value: $value` tek yönlü olur ve kullanıcının seçimi atılır; `bind text` ile lvalue'nun type'ı leaf'inkine tam eşit olmaz (D2107). Agent bu type'ı, parameter'ın ileride hangi satıra bağlanacağını bilmeden seçer.
4. **Group'lar.** Shorthand'i olmayan group'lar (`geometry.position.anchor`, `interaction.focus.focus-scope`, `manipulation.selection`, `accessibility.state`, `motion.transition`) record almaz (D2101). Agent her alanı ayrı bir `set` ile yazar (60–64); birkaç leaf'i tek seçimde yazan bir komut yok.
5. **Built-in davranışlar.** Açılışta focus'u ve kaydırmayı `interaction.focus.autofocus` ile `focus-scope.entry: selected` yapar ([06](../language/06-behavior.md) §7.3, §7.8); `$value`'yu seçim yazar; Enter ve Space activation tuşları olduğu için tek bir click satırı yeter ([06](../language/06-behavior.md) §6.7). Agent bunları seçeneklerden değil, row'ların `meaning`'inden ve `conventions`'ından öğrenmelidir; isteğin "klavyeyle tamamen kullanılabilsin" kısmı bu bilgiye dayanır.
6. **Ham değerler.** Sayılar literal'dir: package'ta sayı token'ı yoktur ve token yokken sunulacak varsayılan adımlar açık bir sorudur ([agent.md](../agent.md), "Token'ı olmayan değerler"). `chevron-down` ve `check` `assets/`'te yoksa agent bir vector path'ini sonlu seçimle çizemez.
7. **Adlar.** Engine her yeni ada hemen bir ad verir (`template-1`, `$param1`, `$state1`, `$derived1`, `thing-1`; [08](../language/08-document-editor.md) §8.7); anlamlı bir ad text model ister. Bir thing'e anlamlı ad vermek iki komut ister: `add`'in placement dışında parametresi yoktur, ad `rename(thing-1, …)` ile verilir ve `rename`'in hedefi ayrıca seçilir. Ad sorusunda engine'in adı sunulmaz, çünkü `thing-1` zaten şimdiki addır. Bir ad sorusu belgedeki adları sunmadığı için ikinci `label` de text model'den gelir (71).
8. **Tuş adları.** `interaction.keyboard.key(…)`'in seçenekleri row'un options facet'indedir: [06](../language/06-behavior.md) §6.2'nin adları ve karakter tuşları, sonra phase (49, 64). Liste uzundur; agent.md'nin "Seçenek sayısı" açık noktasına girer.
9. **Örnek.** Örnek option'lar template root'un `structure.example`'ıdır ([03](../language/03-things.md) §6); agent bir preview screen'i kurmaz (75–77). French'in `enabled` alanı optional olduğu için sadece o item'da eklenir. Bir host `set(structure.instance, dropdown)` seçtiğinde required `options` ve `placeholder` argument'ları da bu alanlardan yazılır ([08](../language/08-document-editor.md) §8.3 madde 8); `$value` optional olduğu için yazılmaz.
10. **Kopyalama.** Bir değeri kopyalayan komut yok; `duplicate` sadece thing'leri kopyalar. `set $open = true` iki handler'a ayrı ayrı kurulur (50).
11. **Relation.** `accessibility.relations.controls` `$open ? @list : none` olarak kurulur (65), [schema/05](../language/schema/05-motion-responsive-system-structure.md) A6'daki örnek gibi. `list` kapalıyken mount'lu değildir; düz `@list` da o zaman `none` okunur ([05](../language/05-expressions-types-functions.md) §6.3 madde 6) ve relation tree'ye yazılmaz. Koşul bunu satırda açıkça gösterir.
