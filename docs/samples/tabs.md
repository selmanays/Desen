---
type: plan
status: planned
scope: core
---

# Sample: Tabs

Bu örnek dilin hedef yeteneklerini açıklar; çalışan engine’in veya App’in bütün örneği desteklediği iddiası değildir. Uygulanan sınır [kapsamda](../engine-scope.md), yetkili kurallar [spec’tedir](../language/README.md).

Dört tab: üçü çalışır, biri disabled. Bir tab'a tıklanınca altındaki alanda o tab'ın panel'i görünür.

Kod Desen language 1'dir ve her dosya canonical biçimiyle verilir ([language.md](../language.md)). Sample üç dosyadır: `settings` screen'i ile `tab` ve `panel` template'leri. Screen'de sadece sample'ın kurduğu `tabs` gösterilir. Variable, contract ve type kullanılmaz; sayılar ve renkler literal'dir.

Elle yazılmış handler yoktur. Tıklama, klavye ve seçim davranışının tamamı `manipulation.selection` ile `interaction.focus.focus-scope`'un yerleşik davranışlarından gelir (Core ilkeleri 1–2). Tüm sample'lar için ilkeler: [README](README.md).

## Dosyalar

### `pages/settings.dsn`

```
page settings

thing settings
  structure.screen: true

  thing tabs
    layout.flow: vertical
    state.local: { $active: text? = "general" }

    thing tab-list
      layout.flow: horizontal
      layout.distribution.gap: 4
      appearance.border.width.bottom: 1
      appearance.border.color: #E5E5E5
      interaction.focus.focus-scope.navigation: horizontal-arrows
      interaction.focus.focus-scope.wrap: true
      interaction.focus.focus-scope.entry: selected
      manipulation.selection.mode: single
      manipulation.selection.value: $active
      manipulation.selection.required: true
      manipulation.selection.follows-focus: true
      accessibility.role: tablist

      thing general
        id: "general"
        label: "General"
        structure.instance: tab

      thing profile
        id: "profile"
        label: "Profile"
        structure.instance: tab

      thing notifications
        id: "notifications"
        label: "Notifications"
        structure.instance: tab

      thing billing
        id: "billing"
        label: "Billing"
        existence.enabled: false
        structure.instance: tab

      thing indicator // the line under the selected tab
        geometry.position: absolute
        geometry.position.anchor.to: @{$active}
        geometry.position.anchor.placement: bottom
        geometry.position.anchor.match-width: true
        geometry.size.height: 2
        appearance.fill.color: #0D99FF
        motion.transition.properties: [geometry.position.x, geometry.size.width]
        motion.transition.duration: self.responsive.preference.reduced-motion ? 0ms : 200ms
        motion.transition.easing: ease-out

    thing panels
      layout.flow: overlay

      thing general-panel
        id: "general"
        existence.visible: $active == "general"
        structure.instance: panel

      thing profile-panel
        id: "profile"
        existence.visible: $active == "profile"
        structure.instance: panel

      thing notifications-panel
        id: "notifications"
        existence.visible: $active == "notifications"
        structure.instance: panel

      thing billing-panel
        id: "billing"
        existence.visible: $active == "billing"
        structure.instance: panel
```

### `templates/tab.dsn`

```
thing tab
  identity.id: $id
  layout.distribution.padding.horizontal: 12
  layout.distribution.padding.vertical: 8
  appearance.fill.color: self.interaction.pointer.hovered and self.existence.enabled and not self.manipulation.selected ? #F5F5F5 : none
  appearance.border.radius: 6
  appearance.effect.shadow: self.interaction.focus.focus-visible ? [{ color: #0D99FF, spread: 2 }] : none
  content.text.value: $label
  content.text.weight: self.manipulation.selected ? 600 : 400
  content.text.size: 14
  content.text.fill: match { not self.existence.enabled: #B3B3B3, self.manipulation.selected: #111111, _: #666666 }
  interaction.focus.focusable: true
  interaction.cursor: self.existence.enabled ? pointer : default
  manipulation.selectable: true
  accessibility.role: tab
  accessibility.relations.controls: @{"{$id}-panel"}
  structure.template: true
  structure.parameters: { $id: text, $label: text }
  structure.example: { id: "general", label: "General" }
```

### `templates/panel.dsn`

```
thing panel
  identity.id: "{$id}-panel"
  layout.distribution.padding: 16
  interaction.focus.focusable: true
  accessibility.role: tabpanel
  accessibility.relations.labelled-by: @{$id}
  structure.template: true
  structure.parameters: { $id: text }

  thing content // an instance's fill things go here
    structure.slot: default
```

## Core ilkeleri

1. **Selection scope:** `tab-list` `manipulation.selection.mode: single` ile bir selection scope'tur; her `tab` `manipulation.selectable: true` ile onun item'ıdır ve değeri `identity.id`'sidir. Tab'a tıklamak ya da focus'tayken Enter veya Space'e basmak onu seçer; seçim `manipulation.selection.value` üzerinden `$active`'e yazılır, bu yüzden `$active`'in type'ı tam olarak `text?`'tir. Single mode'da bir item seçilince önceki bırakılır. `required: true` ise kullanıcı seçimi boşaltamaz. `existence.enabled: false` olan item seçilemez.
2. **Focus scope:** Sol ve sağ ok tuşları focus'u tab'lar arasında taşır, disabled tab'ları atlar ve `wrap: true` ile sona gelince başa döner; Home ve End ilk ve son enabled tab'a gider. `follows-focus: true` ile focus'un gittiği tab seçilir de. Tab list tek bir Tab durağıdır: Tab ile çıkılır, geri girince `entry: selected` ile seçili tab'a focus olunur. Tuşlar platformu izler; yatay oklar `rtl`'de aynalanır.
3. **Visibility:**
   - `existence.visible: false`: çizilmez, event almaz, layout'ta yer kaplamaz, state'i korunur.
   - `existence.opacity: 0`: çizilmez ama yer kaplar ve event alır.
   - `existence.mounted: false`: tree'den çıkar, state'i kaybolur.

   Panel'ler `visible` ile gizlenir; tab değişince içlerindeki state kaybolmaz.
4. **Dynamic anchor:** Indicator'ın bağlandığı thing (`@{$active}`) değişince position'ı ve width'i yeni hedefe göre hesaplanır; `motion.transition` boyanan çerçeveyi yeni yere kaydırır. Kullanıcı daha az hareket istediyse (`reduced-motion`) süre 0'dır ve indicator geçişsiz yer değiştirir.
5. **Interaction readout'ları core'da:** `hovered`, `pressed`, `focus-visible` ve `selected` değerlerini core tutar. Biri değişince sadece onu okuyan property'ler yeniden hesaplanır.
6. **Accessibility kendiliğinden:** Selection scope `selected`, `existence.enabled` de `disabled` state'ini semantics tree'ye kendisi yazar; template'te `accessibility.state` satırı yoktur. Tab'ın adı kendi metnidir; panel adını `labelled-by` ile tab'dan alır.

## Renderer ilkeleri

1. **Focus ring:** Blur'suz, spread'li shadow olarak çizilir; layout'u etkilemez.
2. **Indicator kayarken:** Sadece tab list'in alt şeridi yeniden çizilir.
3. **Sadece çizim:** Weight 400'den 600'e çıkınca tab genişler; bu layout'u core hesaplar, renderer sadece sonucu çizer.

## Ontology'ye katkısı

`structure` (`template`, `parameters`, `example`, `instance`, `slot`), `manipulation.selection` (`follows-focus` dahil), `manipulation.selected`, `interaction.focus.focus-scope` (`entry` dahil), `interaction.pointer.hovered`, `interaction.focus.focus-visible`, `geometry.position.anchor`, `content.text.fill`, `accessibility.relations`.

## Agent ile kurulum

Agent bu sample'ı [agent.md](../agent.md)'deki döngüyle kurar: her adımda Jev'e typed sorular sorar, seçilen seçeneği bir editor komutuna çevirir. Desen kodu yazmaz; yukarıdaki dosyalar sadece varılacak sonucu gösterir.

### İstek

> Settings sayfasına tab ekle: General, Profile, Notifications, Billing. Billing şimdilik tıklanamasın. Seçili tab'ın altında mavi bir çizgi olsun, tab değişince kayarak geçsin. Her tab'ın altında kendi paneli açılsın.

### Bağlam

- **Başlangıç belgesi:** `settings` page'i açık, içinde sadece bir `header` var (sample'ın parçası değil).
- **Jev'in state'i, her istekte:**
  - kullanıcının isteği, aynen;
  - o anki belge: page'ler, template'ler, thing'ler ve property'leri, `data.schema` ile birlikte agent'ın anlayacağı yapıda;
  - adımın bağlamı: seçili thing, son komut ve yarım kalan seçim (seçilmiş alan ya da kurulmakta olan ifadenin o ana kadarki parçaları).
- **Seçenekler engine'den gelir.** Engine her sorunun seçeneklerini `data.schema`'dan ve o anki belgeden üretir: yerleştirmeler, ontology ağacının o kademesi, type'a uyan değerler (union üyeleri, design variable'lar, ölçek adımları, kapsamdaki state ve parameter'lar, mevcut thing'ler ve metinler, `generate with text model`). Agent liste dışında bir şey seçemez.
- **Cevaplar:** Choice seçimi, olasılıkları ve confidence'ı; Noul 0..1 arası bir değeri; Score puanı, olasılıkları ve confidence'ı döndürür.
- **Paralellik:** Birbirine bağlı olmayan sorular tek istekte, aynı state'e karşı sorulur. Cevabı bir öncekine bağlı olanlar (alan → grup → property) sırayla sorulur.
- **Package varsayımı:** Sample ham sayı ve renk yazar. Package'ın sayılar için, entry'leri ölçek adımı olarak sunulan length ve number collection'ları ile şu color variable'larını tanımladığı varsayılır: `color.border-subtle` (#E5E5E5), `color.hover` (#F5F5F5), `color.accent` (#0D99FF), `color.text` (#111111), `color.text-secondary` (#666666), `color.text-disabled` (#B3B3B3).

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
- **Yol** = Hangi işlem → alan → [grup(lar) →] entry; var olan bir satır için Hangi işlem → `existing lines` → satır (65, 75). "Hangi işlem?" Choice'u 1, 6 ve 22'de ayrı bir satırdır; diğer satırlarda Yol'un ilk adımıdır ya da satırın tarifinde `Hangi işlem →` diye yazılır. Bir değeri kurmaya devam eden satırlarda yeni komut olmadığı için sorulmaz.
- 56'dan sonraki satırların Seçilen sütunu kısalık için çoğu yerde `set` ve `rename` seçimlerini yazmaz; seçilen komut Komut sütunundadır.
- Noul değerleri örnektir.

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| | **Template `tab` (tam ayrıntı)** | | | |
| 1 | Hangi işlem? (Choice; seçim yok, `set` ve `remove` sunulmaz) | `open`, `select`, `add`, `duplicate`, `move`, `delete`, `create`, `rename`, `done` | `create` | — |
| 2 | Ne oluşturulsun? (Choice) | `page`, `template`, `type`, `contract-type`, `data-member`, `action-member`, `collection` | `template` | — |
| 3 | Ad (Choice) → text model | `template-1`, `generate with text model` | `generate with text model` → `tab` | `create(template, tab, none)` |
| 4 | Hangi işlem → hangi page (Choice ×2) | `open`, `select`, `add`, `delete`, `create`, `rename`, `done`; `settings`, `tab` | `open` → `tab` | `open(tab)` |
| 5 | Hangi işlem → hangi node (Choice ×2) | as in 4; `tab`, `manifest`, `none` | `select` → `tab` | `select(tab)` |
| 6 | Hangi işlem? (Choice; `tab`’ın template rolü açıkça yazıldı) | `open`, `select`, `add`, `set`, `delete`, `create`, `rename`, `done` | `set` | — |
| 7 | Hangi alan? (Choice) | `identity`, `existence`, `geometry`, `layout`, `appearance`, `content`, `interaction`, …, `accessibility`, `lifecycle`, `structure`: the domains with an offerable entry; `actions` and `responsive` have none | `structure` | — |
| 8 | Hangi property? (Choice; `template` zaten var, sunulmaz) | `slot`, `parameters`, `example`, `spread`, `package` | `parameters` | — |
| 9 | Sonraki entry? (Choice) | `add entry`, `finish` | `add entry` | — |
| 10 | 1. entry adı (Choice) → text model | `$param1`, `generate with text model` | `generate with text model` → `id` | — |
| 11 | Type (Choice) → Sonraki entry? (Choice) | `text`, `number`, `boolean`, `color`, …; `add entry`, `finish` | `text` → `add entry` | — |
| 12 | 2. entry adı (Choice) → text model | as in 10 | `generate with text model` → `label` | — |
| 13 | Type (Choice) → Sonraki entry? (Choice) | as in 11 | `text` → `finish` | `set(structure.parameters, { $id: text, $label: text })` |
| 14 | Yol (Choice ×3) → tür → hangisi (Choice ×2) | `constant`, `state or parameter`, `runtime value`, `condition`, `match`, …; `$id`, `$label` | `set` → `identity` → `id`; `state or parameter` → `$id` | `set(identity.id, $id)` |
| 15 | Yol (Choice ×3) → tür → değer (Choice ×2) | `constant`, `runtime value`, `condition`, …; `true`, `false` | `set` → `manipulation` → `selectable`; `constant` → `true` | `set(manipulation.selectable, true)` |
| 16 | Yol (Choice ×4) → tür → değer (Choice ×2) | `focusable`, `autofocus`, `focus-order`, `focus-scope`, `focused`; `true`, `false` | `set` → `interaction` → `focus` → `focusable`; `constant` → `true` | `set(interaction.focus.focusable, true)` |
| 17 | Yol (Choice ×3) → tür (Choice) → koşul (Choice ×4) | `pointer`, `gesture`, `keyboard`, `focus`, `cursor`; `constant`, `runtime value`, `condition`, `match`; boolean values only | `set` → `interaction` → `cursor`; `condition`; `runtime value` → `self` → `existence` → `enabled` | — |
| 18 | true dalı ∥ false dalı: tür → değer (Choice ×2 ∥ Choice ×2) | `constant`, …; `default`, `pointer`, … | `constant` → `pointer` ∥ `constant` → `default` | `set(interaction.cursor, self.existence.enabled ? pointer : default)` |
| 19 | Yol (Choice ×5) → tür → değer (Choice ×2) | `gap`, `padding`, `alignment`, `justification`, `distribution`; `padding`'in kendisi, `horizontal`, `vertical`, `top`, `end`, `bottom`, `start`; `constant`, …; spacing scale: `0`, `4`, `8`, `12`, `16`, `24`, … | `set` → `layout` → `distribution` → `padding` → `horizontal`; `constant` → `12` | `set(layout.distribution.padding.horizontal, 12)` |
| 20 | 19'un aynısı | as in 19 | `set` → `layout` → `distribution` → `padding` → `vertical`; `constant` → `8` | `set(layout.distribution.padding.vertical, 8)` |
| 21 | Yol (Choice ×4) → tür → değer (Choice ×2) | `width`, `color`, `style`, `alignment`, `radius`; radius scale: `0`, `4`, `6`, `8`, `12`, … | `set` → `appearance` → `border` → `radius`; `constant` → `6` | `set(appearance.border.radius, 6)` |
| 22 | Hangi işlem? (Choice) | `open`, `select`, `add`, `place`, `set-entry`, `set`, `remove`, `delete`, `create`, `rename`, `done` | `set` | — |
| 23 | Hangi alan? (Choice) | domains, as in 7 | `appearance` | — |
| 24 | Hangi grup? (Choice) | `fill`, `border`, `effect`, `clipping` | `fill` | — |
| 25 | Hangi property? (Choice) | `color`, `gradient`, `image`, `material` | `color` | — |
| 26 | Değerin türü? (Choice) | `constant`, `design variable`, `state or parameter`, `runtime value`, `condition`, `match`, `operator`, `function` | `condition` | — |
| 27 | Koşulun türü → operatör (Choice ×2) | `runtime value`, `state or parameter`, `operator`; `and`, `or`, `not`, `==`, `!=`, … | `operator` → `and` | — |
| 28 | 1. operand: tür → thing (Choice ×2) | `runtime value`, `state or parameter`, `operator`; `self` | `runtime value` → `self` | — |
| 29 | 1. operand: alan → grup → property (Choice ×3) | boolean values only: `existence`, `interaction`, `manipulation`; `pointer`, `focus`; `hovered`, `pressed` | `interaction` → `pointer` → `hovered` | — |
| 30 | Sonraki operand? (Choice) | `add operand`, `finish` | `add operand` | — |
| 31 | 2. operand (Choice ×4) | as in 28–29 | `runtime value` → `self` → `existence` → `enabled` | — |
| 32 | Sonraki operand? (Choice) | as in 30 | `add operand` | — |
| 33 | 3. operand: tür → operatör (Choice ×2) | `runtime value`, `state or parameter`, `operator`; `not`, … | `operator` → `not` | — |
| 34 | `not`'un operand'ı (Choice ×4) | as in 28–29 | `runtime value` → `self` → `manipulation` → `selected` | — |
| 35 | Sonraki operand? (Choice) | as in 30 | `finish` | — |
| 36 | true dalı ∥ false dalı: tür → değer (Choice ×2 ∥ Choice ×2) | `constant`, `design variable`, …; color variables: `color.hover`, `color.accent`, `color.border-subtle`, …; `none` | `design variable` → `color.hover` ∥ `constant` → `none` | `set(appearance.fill.color, self.interaction.pointer.hovered and self.existence.enabled and not self.manipulation.selected ? var(color.hover) : none)` |
| 37 | Yol (Choice ×4) → tür (Choice) → koşul (Choice ×5) | `shadow`, `blur`, `backdrop-blur`, …; `constant`, `condition`, …; boolean values only | `set` → `appearance` → `effect` → `shadow`; `condition`; `runtime value` → `self` → `interaction` → `focus` → `focus-visible` | — |
| 38 | true dalı ∥ false dalı: tür (Choice ∥ Choice) | `new list`, `constant` (`none`), … | `new list` ∥ `constant` → `none` | — |
| 39 | 1. item: `new record` → alanlar (`add field` / `finish`) → `color` ∥ `spread` (Choice ∥ Choice) → Sonraki item? (Choice) | shadow fields: `color`, `x`, `y`, `blur`, `spread`, `inset`; color variables ∥ spread scale: `0`, `1`, `2`, `4`, …; `add item`, `finish` | `color`, `spread`; `color.accent` ∥ `2`; `finish` | `set(appearance.effect.shadow, self.interaction.focus.focus-visible ? [{ color: var(color.accent), spread: 2 }] : none)` |
| 40 | Yol (Choice ×4) → tür → hangisi (Choice ×2) | `value`, `font`, `weight`, `size`, `fill`, …; `constant`, `state or parameter`, …; `$id`, `$label` | `set` → `content` → `text` → `value`; `state or parameter` → `$label` | `set(content.text.value, $label)` |
| 41 | Yol (Choice ×4) → tür → değer (Choice ×2) | font size scale: `12`, `14`, `16`, `20`, … | `set` → `content` → `text` → `size`; `constant` → `14` | `set(content.text.size, 14)` |
| 42 | Yol (Choice ×4) → tür (Choice) → koşul (Choice ×4) | `constant`, `condition`, …; boolean values only | `set` → `content` → `text` → `weight`; `condition`; `runtime value` → `self` → `manipulation` → `selected` | — |
| 43 | true dalı ∥ false dalı (Choice ∥ Choice) | weight scale: `400`, `500`, `600`, `700` | `600` ∥ `400` | `set(content.text.weight, self.manipulation.selected ? 600 : 400)` |
| 44 | Yol (Choice ×4) → tür → konu (Choice ×2) | `design variable`, `condition`, `match`, …; `no subject`, `state or parameter`, `runtime value` | `set` → `content` → `text` → `fill`; `match` → `no subject` | — |
| 45 | 1. kol: koşul (Choice ×6) | boolean values only, `operator` | `operator` → `not` → `runtime value` → `self` → `existence` → `enabled` | — |
| 46 | 1. kol: değer (Choice) → Sonraki kol? (Choice) | color variables; `add arm`, `finish` | `color.text-disabled` → `add arm` | — |
| 47 | 2. kol: koşul (Choice ×4) → değer (Choice) → Sonraki kol? (Choice) | as in 45–46 | `runtime value` → `self` → `manipulation` → `selected`; `color.text`; `finish` | — |
| 48 | `_` kolu: değer (Choice) | color variables | `color.text-secondary` | `set(content.text.fill, match { not self.existence.enabled: var(color.text-disabled), self.manipulation.selected: var(color.text), _: var(color.text-secondary) })` |
| 49 | Yol (Choice ×3) → tür → değer (Choice ×2) | `role`, `label`, `state`, `relations`, …; `button`, `tab`, `tablist`, `tabpanel`, … | `set` → `accessibility` → `role`; `constant` → `tab` | `set(accessibility.role, tab)` |
| 50 | Yol (Choice ×4) → tür → id türü (Choice ×2) → 1. parça ∥ 2. parça (Choice ∥ Choice) | `controls`, `labelled-by`, `described-by`, `owns`; `constant`, `thing reference`; `text template`, `state or parameter`; `$id`, `$label`, `constant` | `set` → `accessibility` → `relations` → `controls`; `thing reference` → `text template`; `$id` ∥ `constant` | — |
| 51 | 2. parça: değer (Choice) → text model | `generate with text model`, package texts | `generate with text model` → `"-panel"` | `set(accessibility.relations.controls, @{"{$id}-panel"})` |
| 52 | Yol (Choice ×3) → alanlar (`add field` / `finish`) → `id` ∥ `label`: değer (Choice ∥ Choice) → text model ∥ text model | `slot`, `example`, `spread`, `package`; example fields: `id`, `label`; `generate with text model`, package texts | `set` → `structure` → `example`; `id`, `label`; `generate with text model` → `"general"` ∥ `generate with text model` → `"General"` | `set(structure.example, { id: "general", label: "General" })` |
| | **Template `panel`** | | | |
| 53 | 1–5'in aynısı; ad text model'den | as in 22; `template`, …; `template-1`, `generate with text model`; `settings`, `tab`, `panel`; `panel`, `manifest`, `none` | `create` → `template` → `panel`; `open` → `panel`; `select` → `panel` | `create(template, panel, none)`, `open(panel)`, `select(panel)` |
| 54 | 6–13'ün aynısı, tek entry; ad yine text model'den, çünkü belgedeki `id` adı bir ad seçeneği değildir | `add entry`, `finish`; `$param1`, `generate with text model`; `text`, … | `add entry` → `generate with text model` → `id` → `text` → `finish` | `set(structure.parameters, { $id: text })` |
| 55 | Yol (Choice ×3) → tür → 1. parça ∥ 2. parça → değer | `text template`, `state or parameter`; `$id`; package texts | `set` → `identity` → `id`; `text template`; `$id` ∥ `"-panel"` | `set(identity.id, "{$id}-panel")` |
| 56 | 19, 16 ve 49'un aynısı; padding'de group'un kendisi | `constant`, …; spacing scale; `true`, `false`; roles | `padding` → `constant` → `16`; `true`; `tabpanel` | `set(layout.distribution.padding, 16)`, `set(interaction.focus.focusable, true)`, `set(accessibility.role, tabpanel)` |
| 57 | Yol (Choice ×4) → tür → id (Choice ×2) | `constant`, `thing reference`; `state or parameter` → `$id` | `set` → `accessibility` → `relations` → `labelled-by`; `thing reference` → `$id` | `set(accessibility.relations.labelled-by, @{$id})` |
| 58 | `content`: Hangi işlem → Nereye; ad (text model); Yol → değer | `inside(panel)`, `area(panel)`; ad: sadece `generate with text model` (engine'in adı `thing-1` şimdiki addır, sunulmaz); `structure` → `slot`; `default`, … | `add` → `inside(panel)`; `rename` → `content`; `structure` → `slot` → `default` | `add(inside(panel))`, `rename(thing-1, content)`, `set(structure.slot, default)` |
| | **Screen `settings`** | | | |
| 59 | `tabs`: Hangi işlem → hangi page; Hangi işlem → Nereye; ad (text model); Yol → tür → değer | `settings`, `tab`, `panel`; `area(settings)`, `inside(settings)`, `inside(header)`, `before(header)`, `after(header)`; `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free` | `open` → `settings`; `add` → `after(header)`; `tabs`; `layout` → `flow`; `constant` → `vertical` | `open(settings)`, `add(after(header))`, `rename(thing-1, tabs)`, `set(layout.flow, vertical)` |
| 60 | `tab-list`: 59'un aynısı, page açık; üstüne gap | `inside(tabs)`, `after(tabs)`, …; flow values; spacing scale | `add` → `inside(tabs)`; `tab-list`; `horizontal`; `distribution` → `gap` → `4` | `add(inside(tabs))`, `rename(thing-1, tab-list)`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 4)` |
| 61 | İki kez Yol (Choice ×5 ∥ Choice ×4) → tür → değer | border width: `width`'in kendisi, `horizontal`, `vertical`, `top`, `end`, `bottom`, `start`; border width scale: `0`, `1`, `2`, …; color variables | `appearance` → `border` → `width` → `bottom` → `constant` → `1`; `appearance` → `border` → `color` → `design variable` → `color.border-subtle` | `set(appearance.border.width.bottom, 1)`, `set(appearance.border.color, var(color.border-subtle))` |
| 62 | Üç kez Yol (Choice ×5) → değer (Choice) | focus-scope leaves: `trap`, `navigation`, `wrap`, `typeahead`, `entry`, `restore`; `horizontal-arrows`, …; `true`, `false`; `first`, `last`, `selected`, `last-focused` | `interaction` → `focus` → `focus-scope` → `navigation` → `horizontal-arrows`; `wrap` → `true`; `entry` → `selected` | `set(interaction.focus.focus-scope.navigation, horizontal-arrows)`, `set(interaction.focus.focus-scope.wrap, true)`, `set(interaction.focus.focus-scope.entry, selected)` |
| 63 | Yol (Choice ×3) → tür → değer (Choice ×2) | roles, as in 49 | `accessibility` → `role`; `constant` → `tablist` | `set(accessibility.role, tablist)` |
| 64 | Her tab için ×4: Hangi işlem → Nereye; Yol → değer; Hangi işlem → ad (Choice) → text model | `inside(tab-list)`, `after(general)`, …; templates: `tab`, `panel`; `tab-1` (engine'in adı: thing artık `tab`'ın instance'ı), `generate with text model` | `add`; `structure` → `instance` → `tab`; `rename` → `general` (sonra `profile`, `notifications`, `billing`). Komut required `id` ve `label` argument'larını da `structure.example`'dan `"general"` ve `"General"` ile yazar | `add(inside(tab-list))`, sonra `add(after(general))`, …; `set(structure.instance, tab)` (+ `id: "general"`, `label: "General"`); `rename(thing-1, general)`, … |
| 65 | ×3 (`profile`, `notifications`, `billing`): Hangi işlem → `existing lines` → argument → değer (Choice ×4) → text model; önce `id`, sonra `label` | `existing lines`, domains (`arguments` yok: verilecek parameter kalmadı); `id`, `label`; `generate with text model`, package texts | `id` → `generate with text model` → `"profile"`; `label` → `generate with text model` → `"Profile"` (sonra notifications ve billing). `general` 64'te yazılan argument'larıyla kalır | `set(id, "profile")`, `set(label, "Profile")`, … |
| 66 | `billing`: Yol (Choice ×3) → tür → değer (Choice ×2) | `visible`, `enabled`, `mounted`, `opacity`; `true`, `false` | `existence` → `enabled`; `constant` → `false` | `set(existence.enabled, false)` |
| 67 | Hangi işlem → hangi thing (Choice ×2) | `select`; `settings`, `header`, `tabs`, `tab-list`, `general`, … | `select` → `tabs` | `select(tabs)` |
| 68 | Yol (Choice ×3) → Sonraki entry? → ad (Choice) → text model → type → başlangıç: tür → değer (Choice ×2) → Sonraki entry? | `local`, `derived`, …; `add entry`, `finish`; `$state1`, `generate with text model`; `text`, `text?`, …; package texts: `"general"`, `"profile"`, `"notifications"`, `"billing"`, … | `state` → `local`; `add entry`; `active`; `text?`; `constant` → `"general"`; `finish` | `set(state.local, { $active: text? = "general" })` |
| 69 | Hangi işlem → thing (Choice ×2); dört kez Yol (Choice ×4) → değer | `single`, `multiple`; `state or parameter` → `$active`; `true`, `false` | `select` → `tab-list`; `manipulation` → `selection` → `mode` → `single`; `value` → `$active`; `required` → `true`; `follows-focus` → `true` | `select(tab-list)`, `set(manipulation.selection.mode, single)`, `set(manipulation.selection.value, $active)`, `set(manipulation.selection.required, true)`, `set(manipulation.selection.follows-focus, true)` |
| 70 | `indicator`: Hangi işlem → Nereye; ad (text model) | `inside(tab-list)`, `after(billing)`, … | `add` → `after(billing)`; `indicator` | `add(after(billing))`, `rename(thing-1, indicator)` |
| 71 | Yol (Choice ×3) → değer; üç kez Yol (Choice ×5) → değer | `position`'ın kendisi, `x`, `y`, `z`, `anchor`, `alignment`; `relative`, `absolute`, `fixed`, `sticky`; anchor leaves: `to`, `placement`, `offset`, `cross-offset`, `flip`, `shift`, `match-width`, `match-height`; `constant`, `thing reference` ∥ `bottom`, `top`, … ∥ `true`, `false` | `geometry` → `position` → `absolute`; `anchor` → `to` → `thing reference` → `$active`; `placement` → `bottom`; `match-width` → `true` | `set(geometry.position, absolute)`, `set(geometry.position.anchor.to, @{$active})`, `set(geometry.position.anchor.placement, bottom)`, `set(geometry.position.anchor.match-width, true)` |
| 72 | İki kez Yol (Choice ×4) → tür → değer | length scale: `1`, `2`, `4`, …; color variables | `geometry` → `size` → `height` → `2`; `appearance` → `fill` → `color` → `design variable` → `color.accent` | `set(geometry.size.height, 2)`, `set(appearance.fill.color, var(color.accent))` |
| 73 | Üç kez Yol (Choice ×4) → değer: `properties` (item → Sonraki item? döngüsü), `duration` (koşul), `easing` | animatable paths: `geometry` → `position` → `x`, `geometry` → `size` → `width`, …; `add item`, `finish`; `condition`; boolean values only; duration scale: `0ms`, `100ms`, `200ms`, `300ms`, …; `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`, … | `motion` → `transition` → `properties`: `geometry.position.x`, `add item`, `geometry.size.width`, `finish`; `duration`: `condition` → `runtime value` → `self` → `responsive` → `preference` → `reduced-motion`, `0ms` ∥ `200ms`; `easing` → `ease-out` | `set(motion.transition.properties, [geometry.position.x, geometry.size.width])`, `set(motion.transition.duration, self.responsive.preference.reduced-motion ? 0ms : 200ms)`, `set(motion.transition.easing, ease-out)` |
| 74 | `panels`: 60'ın aynısı | `after(tab-list)`, …; flow values | `add` → `after(tab-list)`; `panels`; `overlay` | `add(after(tab-list))`, `rename(thing-1, panels)`, `set(layout.flow, overlay)` |
| 75 | Her panel için ×4: 64–65'in aynısı; ad text model'den. `panel`'in `structure.example`'ı yok, bu yüzden komut `id`'yi zero value `""` ile yazar; `existing lines` → `id`: değer (Choice), text model yok | templates: `tab`, `panel`; `panel-1`, `generate with text model`; package texts: `"general"`, `"profile"`, `"notifications"`, `"billing"`, … | `panel`; `general-panel`; `"general"` (sonra diğerleri) | `add(inside(panels))`, sonra `add(after(general-panel))`, …; `set(structure.instance, panel)` (+ `id: ""`); `rename(thing-1, general-panel)`, …; `set(id, "general")`, … |
| 76 | ×4: Yol (Choice ×3) → tür → operatör → sol ∥ sağ | `operator`, …; `==`, `!=`, `in`, …; `$active` ∥ package texts | `existence` → `visible`; `operator` → `==`; `$active` ∥ `"general"` (sonra diğerleri) | `set(existence.visible, $active == "general")`, … |
| 77 | Bitti mi? (Noul ×8 ∥ Score) → Hangi işlem? (Choice) | see Bitti kontrolü; `open`, `select`, `add`, `place`, `set-entry`, `set`, `remove`, `duplicate`, `move`, `delete`, `create`, `rename`, `done` | all high; `done` | — |

Handler yok: sample'da elle yazılmış logic olmadığı için agent hiçbir handler satırı yazmaz. Tıklama, ok tuşları ve seçim davranışı 62 ve 69'daki `focus-scope` ile `selection`'dan gelir.

### Text model çağrıları

Toplam 28 çağrı. Her çağrıya istek, belge ve değerin yeri (thing ve property, ya da adlandırılan node) verilir; dönen tek metin değer olur.

| Değer | Adet | Neden |
|---|---|---|
| Thing adları: `tab`, `panel` (`create`), `content`, `tabs`, `tab-list`, `indicator`, `panels` (`rename`) | 7 | Engine'in adı (`template-1`) anlamsız, `rename(thing-1, …)`'da hiç sunulmaz; ad package'ta hazır değil. |
| Instance adları: `general`, `profile`, `notifications`, `billing`, `general-panel`, `profile-panel`, `notifications-panel`, `billing-panel` | 8 | Engine'in adı (`tab-1`, `panel-1`) anlamsız. |
| Parameter ve state adları: `id`, `label` (`tab`), `id` (`panel`), `active` | 4 | Aynı sebep. Belgedeki `id` adı `panel`'in parameter'ı için bir seçenek olmaz (54). |
| Tab label'ları: `"General"` (`structure.example`'da), `"Profile"`, `"Notifications"`, `"Billing"` | 4 | Görünen metin; text model istekten alır. |
| Örnek id: `"general"` | 1 | `structure.example` kurulurken belgede henüz yok (52). |
| `"-panel"` metin parçası | 1 | İlk kullanımı (50–51). |
| Tab id'leri: `"profile"`, `"notifications"`, `"billing"` | 3 | Package'ta henüz böyle bir text yok; thing adları text seçeneği değildir ([schema/00](../language/schema/00-model.md) §15.2, `text`) (65). |

Şu metinlerde text model çağrılmaz: `general`'ın `id` ve `label`'ı (`set(structure.instance, tab)` onları `structure.example`'dan yazar), panel instance'larının `id`'leri, `$active`'in başlangıç değeri, `existence.visible` karşılaştırmaları ve `"-panel"`'in ikinci kullanımı. Bunlar mevcut bir metinle birebir aynı olmak zorunda. Agent onları package'taki metinler arasından Choice ile seçer; böylece yazım farkı oluşmaz.

### Bitti kontrolü

Agent `done` seçmeden önce (77) şu soruları tek istekte, paralel sorar.

**Noul** (her cümle 0..1):

1. "`tab-list`'te dört tab var."
2. "Tab label'ları sırasıyla General, Profile, Notifications ve Billing."
3. "Billing tab'ı disabled."
4. "General, Profile ve Notifications tab'ları enabled."
5. "Her tab için aynı id'yi alan bir panel var."
6. "Bir panel sadece kendi tab'ı seçiliyken görünür."
7. "Seçili tab'ın altında mavi bir çizgi var."
8. "Seçim değişince çizgi yeni tab'a kayarak geçer."

**Score** rubric'i:

| Kriter | Tam puan için |
|---|---|
| Durumlar | Hover, selected, disabled ve focus-visible birbirinden ayırt ediliyor. |
| Klavye | Ok tuşları enabled tab'lar arasında geziyor, disabled tab atlanıyor. |
| Accessibility | `tablist`, `tab`, `tabpanel` rolleri ile `controls` ve `labelled-by` ilişkileri tam. |
| Tutarlılık | Tekrar eden yapılar template'ten; sayılar ve renkler package'ın ölçeklerinden. |

**Karar:** Noul'ların hepsi yüksekse (örneğin ≥ 0.9) ve Score yeterliyse agent `done` seçer. Biri düşük kalırsa o cümle adımın bağlamına eklenir ve agent `select`, `set` ya da `remove` ile döngüye döner.

### Zorlanılan yerler

1. **Required parameter'lı bir template'i yerleştirmek.** `set(structure.instance, tab)` (64) required `id` ve `label` argument'larını `structure.example`'dan yazar ve bu satırlarla birlikte değerlendirilir; bu yüzden D3001 bırakmaz ([08-document-editor.md](../language/08-document-editor.md) §8.3 madde 8, §8.4 madde 6). Diğer üç tab bu değerleri 65'te `existing lines`'tan seçip değiştirir ([schema/00](../language/schema/00-model.md) §15.7); `arguments` sadece henüz verilmemiş parameter'ları sunar. Relation'lar da ara durumdan geçer. `tab`'ın `controls`'u `@{"general-panel"}`'e, `panel`'in `labelled-by`'ı `@{"general"}`'e çözülür. 64'te `identity.id`'si `"general-panel"` olan bir panel instance'ı henüz yoktur; panel'leri önce kurmak aynı durumu `labelled-by` ile doğurur, panel'in zero value `id`'si `""` de hiçbir thing'e çözülmez. Bu ara durumlar D5001 uyarısı verir; uyarılar seçenekleri engellemez ([schema/05](../language/schema/05-motion-responsive-system-structure.md) A6, [08](../language/08-document-editor.md) §8.4 madde 4). Bitmiş sample'da her `@{}` bir thing'e çözülür ve uyarı kalmaz.
2. **Yeni page'de seçim.** `create` yeni page'i açar ve seçimi kaldırır; seçim yokken `set` sunulmaz ([08-document-editor.md](../language/08-document-editor.md) §8.3). Agent 4'te ve 53'te yine `open` seçer; page zaten açık olduğu için bu adım belgeyi değiştirmez ve atlanabilirdi. Root'a satır yazmadan önce `select` gelir (5, 53).
3. **Default'a eşit satırlar.** `layout.flow: vertical` (59) ve `content.text.size: 14` (41) schema default'una eşittir. Editor böyle bir `set`'i yine yazar ve satırı hiçbir zaman kendiliğinden silmez ([08-document-editor.md](../language/08-document-editor.md) §8.10 madde 3); satırlar tasarımcının açıkça verdiği değerlerdir.
4. **Ham değerler.** Sample sayıları ve renkleri ham yazıyor. Sayılar için ölçek adımı veren collection'lar ve her renk için bir color variable olduğu varsayıldı (Bağlam). Token'ı olmayan bir package'a sunulacak değerler açık sorudur (agent.md, "Token'ı olmayan değerler"). Bu yüzden agent'ın ürettiği belgede renkler ham değer değil `var(…)` olur; sample'dan farkı budur.
5. **Adlar.** Yeni bir thing adı (`create`, `rename`) sadece engine'in adından ya da text model'den gelir; `rename`'de engine'in adı şimdiki addan farklıysa sunulur (`thing-1`'e sunulmaz, bir `tab` instance'ına `tab-1`). Bu yüzden `general` gibi, belgede aynı yazımla bir metin olarak zaten bulunan adlar da bir text model çağrısı ister (8 instance adı). Tersine, bir thing'in adı bir text seçeneği değildir: `profile`'ın `id`'si `"profile"` de text model'den gelir (65).
6. **Sıra.** Template'ler instance'lardan, `$active` tab id'lerinden, indicator da `$active`'ten sonra kurulmalı; engine henüz olmayan şeyi seçenek olarak sunmaz. Jev her adımda sadece bir sonraki işlemi seçerken bu sıranın bulunması, agent.md'deki "Büyük isteklerin planlanması" açık noktasına bağlıdır.
