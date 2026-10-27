---
type: specification
status: current
scope: core
---

# data.schema: the model

Bu belge property’lerin yetkili dil tanımıdır; arayüz kontrolü ve engine şeması buradan beslenir. Tablodaki bir yeteneğin tanımlı olması, bugünkü runtime’da tamamlandığını göstermez.

`data.schema`, thing ontology'sinin engine'deki karşılığıdır: her ontology path'i için tek bir entry. Checker path'leri, type'ları ve default'ları buradan doğrular; editor'ün property panelleri ile AI agent'ın seçenek kümeleri buradan üretilir; bir tasarım da aynı veriyi `self.data.schema.entries` ile okur. Bu dosya entry kaydını, class'ları ve bütün domain'lerde geçerli kuralları tanımlar. Satırlar domain dosyalarındadır ve bu kuralları tekrar etmez; dilin kuralları language chapter'larındadır ([01-syntax](../01-syntax.md) … [10-diagnostics](../10-diagnostics.md)).

---

## 1. Dosyalar ve satır biçimi

| Dosya | Domain'ler |
|---|---|
| [01-geometry-layout.md](01-geometry-layout.md) | 01 IDENTITY, 02 EXISTENCE, 03 GEOMETRY, 04 LAYOUT |
| [02-appearance-content.md](02-appearance-content.md) | 05 APPEARANCE, 06 CONTENT |
| [03-interaction-input.md](03-interaction-input.md) | 07 INTERACTION, 08 MANIPULATION, 09 SCROLL & VIEWPORT, 10 INPUT; evrensel convention'ların kataloğu (§16) |
| [04-state-logic-data.md](04-state-logic-data.md) | 11 STATE, 12 LOGIC, 13 EVENTS, 14 ACTIONS, 15 DATA, 16 NETWORK / EXTERNAL, 17 NAVIGATION; `logic.functions` index'i |
| [05-motion-responsive-system-structure.md](05-motion-responsive-system-structure.md) | 18 TIME & MOTION, 19 RESPONSIVENESS, 20 ACCESSIBILITY, 21 SYSTEM, 22 LIFECYCLE, 23 STRUCTURE |

Her domain dosyası her ontology kategorisi için bir tablo verir: `path | class | type | default | options | notes`.

1. Satırlar ontology sırasıyla yazılır. Bir satırın kardeşleri arasındaki konumu onun `order`'ıdır (§5).
2. `type` sütunu [05-expressions-types-functions](../05-expressions-types-functions.md)'ın type grammar'ıyla yazılır. Engine type'ları tablolarda çıplak yazılır (`Point`); kaynakta `desen::Point`'tir.
3. `default` sütununda `—`, class'ın değer tutmadığı demektir.
4. `options` sütunu §15.2'nin notasyonuyla yazılır ve hiçbir zaman boş bırakılmaz.
5. `notes` sütunu aşağıdaki etiketleri taşır; gerisi entry'nin `meaning`'idir. Etiket adından sonraki `:` isteğe bağlıdır. Etiketi yazılmayan sütun boş değerini alır. Bir domain dosyasının Okuma bölümü bir etiketin o dosyanın bütün leaf'lerinde geçerli olduğunu söyleyebilir; o zaman etiket satırlara yazılmaz ve her leaf onu taşır ([04-state-logic-data](04-state-logic-data.md) ve [05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)'te `no-anim`).

| Etiket | Sütun | Boş değer |
|---|---|---|
| `bind held`, `bind edge` (ardından normalizasyon) | `bind` | `no` |
| `static` | `static` | `false` |
| `no-anim` | `animatable: false` | leaf'lerde `true` |
| `frame` | `frame` | `false` |
| `eff` | `runtime: effective` | leaf, mode-group ve readout'ta `resolved`; diğerlerinde `no` |
| `no-read` | `runtime: no` | `eff` gibi |
| `read: T` | construct'ın `type`'ı T, `runtime: resolved` | `runtime: no` |
| `global` | sütunu yok; sadece `meaning`'in parçasıdır (§10 madde 9) | — |
| `layout` | `layout` | `false` |
| `range …`, `px only` | `range` (§13) | `none` |
| `shorthand T → a, b` | `shorthand`, `covers` | `none`, `[]` |
| `composite: a, b` | `composite`, `covers` | `[]` |
| `activators: a, b` | `activators` | `[]` |
| `alternatives: a, b` | `alternatives` | `[]` |
| `key …`, `key —` | `key` | `none` |
| `arguments (…)` | `arguments` | `[]` |
| `payload T` (T bir record type), `payload none` | `payload` | `none` |
| `bubbles yes`, `bubbles no` | `bubbles` | `false` |
| `builtins …`, `builtins —` | `builtins` | `[]` |
| `activation …` | `activation` | `no` |
| `conventions C1, C2` | `conventions` | `[]` |
| `syntax: …`, `op …`, `realized by: …` | `syntax` | `none` |
| `gesture` | `gesture` | `false` |
| `permission p` | `permission` | `none` |
| `env` | `env` | `false` |
| `since x.y` | `since` | `"1.0"` |

Domain dosyaları etiketleri bu tablodaki yazımla kullanır: filter argument'ları `arguments (…)`, construct yazımı `syntax: …` ile. `realized by: …`, kendi yazımı olmayan bir construct'ı gerçekleyen path'leri listeler. `tokens` sütunu satırlara yazılmaz; `options`'tan hesaplanır (§14).

---

## 2. Entry kaydı

```
type SchemaEntry
  path: path
  class: leaf | group | alias | mode-group | alternative | readout | handler
       | declaration | construct | value | function | request
  type: text?
  default: any
  static: boolean
  bind: no | held | edge
  shorthand: text?
  covers: list<path>
  composite: list<text>
  activators: list<path>
  alternatives: list<symbol>
  runtime: no | resolved | effective
  animatable: boolean
  frame: boolean
  layout: boolean
  range: text?
  key: text?
  arguments: list<SchemaArgument>
  payload: text?
  bubbles: boolean
  builtins: list<text>
  activation: yes | no | matching-press | inherit
  conventions: list<text>
  gesture: boolean
  permission: symbol?
  env: boolean
  syntax: text?
  options: text
  tokens: boolean
  since: text
  order: number
  meaning: text

type SchemaArgument
  name: text
  type: text
  default: any
  required: boolean
```

Engine type adları `desen::SchemaEntry` ve `desen::SchemaArgument`'tır ve alanları tam olarak bunlardır. `self.data.schema.entries` bu kayıtların listesini ontology sırasıyla verir ([04-state-logic-data](04-state-logic-data.md)).

| Sütun | Class'lar | Anlamı |
|---|---|---|
| `path` | hepsi | Tam ontology path'i (§4). `data.schema`'da tektir. |
| `class` | hepsi | §3. |
| `type` | §3.2'ye göre | Değer type'ı, imza ya da okunan type. |
| `default` | leaf, mode-group, readout | Type'ın bir sabiti (§6.2). Diğer class'larda `none`. |
| `static` | leaf, group | Değeri sadece sabit olabilir (§12). |
| `bind` | leaf | `held` ya da `edge` bir bind leaf'tir (§9). |
| `shorthand` | group, alias | Shorthand type'ı; `none` shorthand yok demektir (§7.1). |
| `covers` | group, alias | Shorthand'in ya da composite'in atadığı leaf'ler, `data.schema` sırasıyla. |
| `composite` | group | Composite token'ın alanları, yani group'un çocuk segment'leri (§7.3). `[]` composite değil demektir. |
| `activators` | group | Behavior group'un activator'ları (§8). `[]` behavior group değil demektir. |
| `alternatives` | mode-group | Alternative'leri, sırasıyla. |
| `runtime` | hepsi | Readout facet'i: `self.<path>` ne okur. `resolved`, `effective` ya da `no` (okunamaz, D2104) (§10). |
| `animatable` | leaf; group ve alias için hesaplanır | PathMap key'i ve transition hedefi olabilir mi (§11). |
| `frame` | leaf | Motion bu leaf'te layout'u değil boyanan çerçeveyi canlandırır ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)). |
| `layout` | readout | Layout step'inde üretilir (§10). |
| `range` | leaf, readout | Değer aralığı (§13). |
| `key` | handler | Path'ten sonra gelen key biçimi (§15.6). |
| `arguments` | handler | Bir event'in filter argument'ları, imzadaki sırasıyla. Satırın `arguments (…)` etiketinden okunur: `(button: PointerButton? = primary)`. Her kayıt argument'ın adı, `type` sütunu gibi yazılmış type'ı, default'u ve `required`'ıdır. Default'u yazılmamış argument `required`'dır ve `default`'u `none`'dır; required bir argument'ı olan event path'iyle tek başına yazılamaz (D2701). |
| `payload` | handler | `event`'in type'ı: `type` sütunu gibi yazılmış bir record type'ın metni; `none` payload'sız demektir. Parametre alan bir alan parametreli bir readout gibi imzasıyla yazılır: `position: (space: SpaceRef) → Point`. Payload'ı key'e bağlı handler'larda (`events.on`, `.capture`, `.listen`, `logic.when`, `network.*`) satır genel biçimi yazar; `event`'in type'ını key'e göre [05-expressions-types-functions](../05-expressions-types-functions.md) §6.7 belirler. |
| `bubbles` | handler | Event, event path'inde bubble eder mi. |
| `builtins` | handler | `prevent`'in iptal ettiği built-in davranışlar, convention'lar dahil (§16). `interaction.keyboard.key` için yayımlanan key map budur. |
| `activation` | handler | Event'in task'ı bir gesture chain başlatır mı: `yes`, `no`, `matching-press` (press'i başlattıysa), `inherit` (task'ın chain'ini alır) ([06-behavior](../06-behavior.md)). |
| `conventions` | leaf, group, declaration, handler | Capability'nin getirdiği evrensel convention'ların katalog kimlikleri: `C1`, `C17` (§16). |
| `gesture` | request | Gesture chain gerektirir mi ([09-engine-publish-security](../09-engine-publish-security.md)). |
| `permission` | request | Gerektirdiği izin. |
| `env` | function | Environment'ı okur mu ([05-expressions-types-functions](../05-expressions-types-functions.md)). |
| `syntax` | construct, declaration | Construct'ı gerçekleyen sözdizimi ve belge alanları; bir declaration key'inin entry biçimi. |
| `options` | hepsi | Options facet'i (§15). |
| `tokens` | hepsi | Token uygunluğu (§14). |
| `since` | hepsi | `"major.minor"`. Language 1'in bütün satırları `"1.0"`'dır. Bir package'ın kullandığı entry'lerin en yüksek `since`'i required engine'e girer ([09-engine-publish-security](../09-engine-publish-security.md)). |
| `order` | hepsi | Kardeşler arasındaki sıra (§5). |
| `meaning` | hepsi | Satırın normatif açıklaması. `meaning` ve satır notları engine verisidir ve diagnostic mesajları gibi İngilizcedir ([10-diagnostics](../10-diagnostics.md) §1 madde 8). |

Bir class'a uygulanmayan sütun boş değerini taşır: `none`, `false`, `[]` ya da `no`.

---

## 3. Class'lar

### 3.1 Davranış

On iki class vardır.

| Class | Değer tutar | Property satırında | `self.` / `@x.` ile okuma | PathMap key'i | Spread key'i | Çocukları |
|---|---|---|---|---|---|---|
| `leaf` | bir typed değer | evet | `runtime`'a göre resolved ya da effective değer | `animatable` ise | evet; `existence.mounted` ve `structure.*` hariç ([03-things](../03-things.md)) | hiç |
| `group` | hayır | shorthand'i varsa (değer `covers`'taki her leaf'e gider) ya da composite ise (§7.3); aksi halde D2101 | D2104 | shorthand'i var ve `covers`'ın hepsi animatable ise; `covers`'a açılır | shorthand'i varsa | var |
| `alias` | hayır | her zaman; alias'ın her zaman shorthand'i vardır | D2104 | `group` gibi | evet | hiç |
| `mode-group` | `alternatives`'ten bir symbol | evet: bir symbol ya da o union'ın bir ifadesi | seçili symbol | hiç (D2106) | evet | alternative'leri ve sıradan çocukları |
| `alternative` | hayır | D2104 | D2104 | hiç | hiç | sadece seçiliyken etkili olan configuration'ı |
| `readout` | engine hesaplar | D2104 | evet; parametreliyse çağrılır: `self.geometry.space.bounds(viewport)` | hiç | hiç | hiç |
| `handler` | hayır | evet, `key` sütunundaki biçimde bir key olarak; değer `action \| list<action>` | D2104 | hiç | hiç | hiç |
| `declaration` | hayır | evet; değer bir declaration value, entry biçimi `syntax`'ta | D2104; bildirilen adlar `$x` ile okunur | hiç | hiç | construct ve readout olabilir: `state.history` → `undo`, `redo`, `can-undo`, `can-redo` |
| `construct` | hayır | sadece `structure.each`; değeri repeat clause'dur | sadece `read:` etiketli construct'lar | hiç | hiç | olabilir |
| `value` | kendisi bir değerdir | D2102; fix-it onu type'ında taşıyan leaf'e | hayır; değer olarak çıplak yazılır | hiç | hiç | hiç |
| `function` | hayır | D2104 | hayır; kısa adıyla çağrılır | hiç | hiç | hiç |
| `request` | hayır | D2104 | hayır; sadece bir `invoke` hedefidir | hiç | hiç | hiç |

- Bir path class'ının izin vermediği bir yerde kullanılırsa D2104'tür. İstisnalar: `value` class'ı D2102, shorthand'i ve composite'i olmayan bir group'a değer D2101.
- PathMap ya da spread key'i olamayan bir path, literal bir map'te D2106'dır (static leaf D2110); runtime'da oluşan bir map'te giriş atlanır ve R7015 verilir.
- **handler:** ontology'nin her event'i ve prefix ile trigger entry'leri `events.on`, `events.capture`, `events.listen`, `logic.when`. `network.stream` ve `network.response` sadece handle key'i olarak yazılır ([06-behavior](../06-behavior.md)).
- **declaration:** tam olarak yedi key: `structure.parameters`, `state.local`, `state.derived`, `state.persistence`, `state.history`, `data.binding`, `events.custom`. Entry biçimleri [04-state-data-contract](../04-state-data-contract.md)'tedir.
- **construct:** kendi sözdizimiyle ya da hiç sözdizimi olmadan gerçeklenen kavramlar: action biçimleri, `logic.*` ifade biçimleri, `responsive.conditional`, `existence.conditional`, `structure.each`, `structure.recursion`, `identity.name`, `structure.children`, `state.default`, `state.binding`, `state.synchronization` ve satırlarında `syntax:` taşıyan diğerleri. Construct → path tablosu [01-syntax](../01-syntax.md)'tedir.
- **value:** ontology'de gerçekte bir değer olan entry'ler (§4.3, kural 4).

### 3.2 Class'a göre `type`, `default` ve `options`

| Class | `type` | `default` | `options` |
|---|---|---|---|
| `leaf` | değer type'ı | type'ın bir sabiti | değer seçenekleri (§15.3) |
| `group` | `none` | `none` | shorthand type'ının seçenekleri; composite ise `token` seçenekleri; ikisi de yoksa `—` |
| `alias` | `none` | `none` | shorthand type'ının seçenekleri |
| `mode-group` | alternative'lerinin union'ı | alternative'lerinden biri | `enum` (alternative'leri) |
| `alternative` | `none` | `none` | `—` |
| `readout` | `R` ya da `(p: T, …) → R`; parametreli bir readout'ta function'lardaki gibi overload imzaları, deneme sırasıyla | `R`'nin bir sabiti; §10 madde 5'in istisnasında `none` (§10) | `read` |
| `handler` | `action \| list<action>` | `none` | `key …; actions`; key almayan bir event'te `actions` |
| `declaration` | `declarations`; `events.custom` için `event-declarations` | `none` | `entries` |
| `construct` | `none`; `structure.each` için `repeat`; `read:` etiketlilerde okunan type | `none` | `structure.each` için `repeat`; `identity.name` için `name`; action ve ifade biçimleri için `operands …` (ifade ve action türleri olarak kurulurlar, §15.5); diğerleri `—` |
| `value` | ait olduğu type | `none` | `—`; ait olduğu leaf'in `enum`'unda sunulur |
| `function` | overload imzaları, deneme sırasıyla | `none` | `call` |
| `request` | `(named parameters) → R` | `none` | `params …` |

`type` sütunundaki `action | list<action>`, `declarations`, `event-declarations` ve `repeat` schema notasyonudur; kaynakta type olarak yazılamazlar ([05-expressions-types-functions](../05-expressions-types-functions.md)).

Function imzasının `where T: Key` son eki, yalnız o overload’daki T’nin [05 §14.3](../05-expressions-types-functions.md#143-tip-değişkenleri) Key sınırına uymasını ister; birden çok bound virgülle ayrılır. Argument’lardan ve sonra callback sonuçlarından bağlanan tipler aynı kısıtı taşır. Bu schema imza notasyonudur, kaynakta bir type veya function bildirimi sözdizimi değildir. Başka bir overload’ın ya da function’ın aynı harfi kullanan değişkeni bu bound’u devralmaz.

---

## 4. Path ağacı

### 4.1 Domain'ler

Domain segment'leri sabittir:

| No | Ontology başlığı | Segment | No | Ontology başlığı | Segment |
|---|---|---|---|---|---|
| 01 | IDENTITY | `identity` | 13 | EVENTS | `events` |
| 02 | EXISTENCE | `existence` | 14 | ACTIONS | `actions` |
| 03 | GEOMETRY | `geometry` | 15 | DATA | `data` |
| 04 | LAYOUT | `layout` | 16 | NETWORK / EXTERNAL | `network` |
| 05 | APPEARANCE | `appearance` | 17 | NAVIGATION | `navigation` |
| 06 | CONTENT | `content` | 18 | TIME & MOTION | `motion` |
| 07 | INTERACTION | `interaction` | 19 | RESPONSIVENESS | `responsive` |
| 08 | MANIPULATION | `manipulation` | 20 | ACCESSIBILITY | `accessibility` |
| 09 | SCROLL & VIEWPORT | `scroll` | 21 | SYSTEM | `system` |
| 10 | INPUT | `input` | 22 | LIFECYCLE | `lifecycle` |
| 11 | STATE | `state` | 23 | STRUCTURE | `structure` |
| 12 | LOGIC | `logic` | | | |

### 4.2 Segment'ler

1. Ontology tree'sindeki büyük harfli bir başlık, ilk kelimesinin küçük harfli haliyle bir segment olur: `geometry.position`, `layout.child` (Child constraints), `content.canvas` (Canvas / custom drawing), `content.embedded`, `logic.functions`, `accessibility.relations`.
2. Bir entry'nin segment'i ilk kelimesinin küçük harfli halidir: `state.local` (local state), `responsive.pointer` (pointer capability), `events.custom` (custom events), `data.async` (async source), `network.external` (external action), `responsive.conditional` (conditional properties). Tireli kelime tek segment'tir: `double-click`, `focus-visible`, `aspect-ratio`.
3. `/` ile birleşen küçük harfli kelimeler soldan sağa ayrı kardeşlerdir: `x / y / z`, `width / height`, `add / remove`, `show / hide`, `open / close`, `and / or / not`. `composition / IME` tek entry'dir: `interaction.keyboard.composition`. Parantez içi açıklamadır: `geometry.space.convert`.
4. Tree'nin göstermediği path'ler (group'ların leaf'leri, alternative'lerin configuration'ı, readout'lar, event'ler) domain dosyalarında tanımlanır. Path'lerin normatif listesi satırlardır; [thing-ontology.md](../../thing-ontology.md) onların özet ağacıdır.

### 4.3 Ağaç kuralları

1. **Leaf'lerin çocuğu olmaz.** Hiçbir path bir leaf path'ini uzatmaz. `appearance.fill.gradient.offset` gibi her `<leaf>.<field>` bilinmeyen bir path'tir (D2102). Record değerli bir leaf'in alanına sadece ifadelerle (`get`, `put`, `merge`) ulaşılır.
2. **Primary-value pattern.** Tek bir asıl değeri, ayrıca configuration'ı ya da event'leri olan bir kavram bir `group`'tur ve shorthand'i tam olarak asıl leaf'ini kapsar: `content.vector: arrow-up`, `content.vector.source`'u atar. Shorthand ile leaf iki ayrı belgedir ve ikisi de canonical'dır ([08-document-editor](../08-document-editor.md)).
3. **Mode group'lar** sadece bir symbol alternatifler arasında seçim yaptığında ve en az bir alternative configuration taşıdığında ya da seçim kardeş leaf'lerin anlamını değiştirdiğinde kullanılır: `geometry.position`, `layout.flow`, `motion.timeline`. Her alternative'in bir entry'si vardır ve alternative'ler tam olarak mode group type'ının üyeleridir.
4. **Değerler path değildir.** Ontology'de gerçekte bir değer olan entry `value` class'ındadır ve ait olduğu type'ı söyler: `geometry.size.fill`, `geometry.size.fit`, `geometry.space.screen`, `.viewport`, `.world`, `.local`.
5. **Bir ya da çok.** Bir thing'in bir tane sahip olduğu şey bir path'tir: `geometry.position.anchor.placement`. Çok sahip olduğu şey list değerli bir leaf'in içindeki record'dur: shadow'lar, `content.text.runs`, keyframe'ler. Bir değer alanı bir çocuk entry ile aynı adı taşımaz.
6. **Her path'in tek bir static type'ı vardır.** Hiçbir type başka bir leaf'in değerine bağlı değildir; checker bir leaf'in type'ını kardeşinden daraltmaz.
7. **Keyed path'ler** (`events.on`, `events.capture`, `events.listen`, `logic.when`, `network.stream`, `network.response` ve filter argument'lı event'ler) tek entry'dir. Key'in path'ten sonraki kısmı (`.press`, `($count > 9)`) bir path değildir; `key` ya da `arguments` sütununun biçimine uyar ([01-syntax](../01-syntax.md), [06-behavior](../06-behavior.md)).

---

## 5. Ontology sırası

1. Her entry'nin `order`'ı kardeşleri arasındaki konumudur ve 1'den başlar. Bir domain'in `order`'ı numarasıdır (1–23).
2. Bir path'in **sıralama anahtarı**, önekleri boyunca `order`'ların tuple'ıdır ve eleman eleman karşılaştırılır. Bu yüzden bir entry kendi alt ağacından hemen önce gelir (pre-order). Bir mode group'un alternative'leri sıradan çocuklarıyla `order`'a göre karışır.
3. Ontology tree'sinin listelediği entry'ler onun sırasını alır; `/` ile birleşenler soldan sağa kardeştir. Listelemediklerini domain dosyası sıralar.
4. Sıra bir major içinde append-only'dir: bir minor yeni bir entry'yi kardeşlerinin sonuna ekler ve var olan path'lerin göreli sırasını hiçbir zaman değiştirmez.
5. `data.schema.entries` ve domain dosyalarındaki satırlar bu sıradadır. Canonical property sırası bu anahtarı kullanır. Prefix key'lerin, key argument'larının ve bilinmeyen path'lerin sırası [08-document-editor](../08-document-editor.md)'dadır: engine'in bilmediği bir path bilinen bütün path'lerden sonra, byte sırasıyla gelir.

---

## 6. `none` ve default'lar

### 6.1 `none` "atanmamış" demektir

1. Her leaf ve readout için: type optional'dır (`T?`) **ancak ve ancak** default `none` ise. Tek istisna §10 madde 5'teki argument'ına düşen parametreli readout'tur.
2. Default'undan farklı bir "X yok" anlamı gereken leaf bunun için bir symbol üyesi kullanır: `content.text.wrapping: off`, `content.image.fit: natural`, `navigation.transition: instant`, `scroll.pan.bounds: unbounded`, `interaction.focus.focus-scope.restore: skip`.
3. `none` hiçbir zaman bir property ya da argument satırının bütün değeri değildir (D2112). Bir değeri temizlemek satırı siler. Bir değerin içinde, örneğin bir koşulun dalında, `none` yazılır ve bir seçenektir (§15.3).
4. **Düşme.** Bir property değeri `none`'a değerlendiğinde, kapsadığı leaf'ler o değerlendirme için atanmamış kalır ve her biri bir sonraki aday kaynağa düşer. Bu optional olsun olmasın her leaf, group shorthand'i, alias, composite ve mode group için geçerlidir. Adayların sırası [03-things](../03-things.md)'tedir.
5. **Başarısızlık `none` değildir.** Kazanan kaynağın ifadesi runtime'da başarısız olursa leaf schema default'unu alır; daha zayıf bir kaynağa düşülmez.
6. `none`'a değerlenen bir argument parameter'ını atanmamış bırakır; parameter default'u geçerli olur ([03-things](../03-things.md)).
7. `none` hiçbir zaman spread, path map ya da JSON eşlemesinde kaybolabilecek bir anlam taşımaz. Atanmamış bir leaf'in türetilmiş bir anlamı varsa (`structure.slot.fill`'in `default` slot'unu doldurması, domain 20'de "diğer capability'lerden türetilir"), bu `meaning`'in parçasıdır, ikinci bir default değildir.

### 6.2 Default'lar

1. Bir `leaf`'in ve `mode-group`'un default'u type'ının bir sabitidir, `range`'inin içindedir ve bir plain value olarak saklanır. Bir mode group'unki alternative'lerinden biridir.
2. Default şu durumlarda kullanılır:
   - hiçbir kaynak leaf'i atamadığında;
   - kazanan kaynak runtime'da başarısız olduğunda;
   - `expand`'e verilen scope'ta olmayan path'ler için ([08-document-editor](../08-document-editor.md)).
3. Bir readout'un default'u, engine'in raporlayacak bir şeyi olmadığında raporladığı değerdir (§10).
4. `group`, `alias`, `alternative`, `handler`, `declaration`, `construct`, `value`, `function` ve `request` entry'lerinin default'u `none`'dır. Satırı olmayan bir handler ya da declaration hiçbir şey yapmaz.
5. Editor'ün default'a eşit satırları nasıl ele aldığı [08-document-editor](../08-document-editor.md) §8.10'dadır. Editor tasarımcının açıkça yazdığı bir satırı, özellikle bir instance override'ını, default'a ya da template'in değerine eşit olsa bile hiçbir zaman kendiliğinden silmez.
6. **Açık sabitleme.** Değeri, yerini aldığı default'a (schema default'u, alt layer'ın değeri ya da parameter default'u) eşit bir sabit olan satır ya da argument hiçbir zaman D2105 değildir: açık sabitleme kasıtlıdır ([10-diagnostics](../10-diagnostics.md)). Bu, bu dosyadaki (§8, §9.1) ve domain dosyalarındaki her D2105 durumu için geçerlidir; etkisiz bir group'un configuration satırı da, değeri default'una eşit bir sabitse D2105 almaz.

---

## 7. Shorthand'ler, alias'lar, composite'ler ve coverage

### 7.1 Shorthand

1. `shorthand: T` olan bir group ya da alias, `path: expr` satırını kabul eder; `expr`'in type'ı T'dir. O tek değer `covers`'taki **her** leaf'e atanır ve her covered leaf'in type'ı T'yi kabul eder.
2. Shorthand type'ı hiçbir zaman bir record type değildir; destructuring shorthand yoktur. `geometry: $draft` dört leaf satırı olarak yazılır.
3. Shorthand'i olan bir group ya da alias'a bir record literal, ya da shorthand'i ve composite'i olmayan bir group'a herhangi bir değer D2101'dir; fix-it record literal'i alan başına bir satıra böler.

### 7.2 Alias

Alias, çocuğu olmayan ve shorthand'i parent group'unun bildirilen kardeş leaf'lerini kapsayan bir path'tir. Sadece birkaç kardeş leaf'i tek satırda yazmak için vardır: `layout.distribution.padding.horizontal: 12`.

### 7.3 Composite

1. `composite` sütunu boş olmayan bir group bir **composite token** alır ([02-package](../02-package.md)). Composite, group'un record alan shorthand'idir ve §7.1'in scalar shorthand'inden ayrı olarak `composite` sütununda tutulur. `composite`'in her elemanı group'un bir çocuk segment'idir; o çocuk bir leaf, shorthand'i olan bir group ya da bir alias'tır.
2. **Composite type**, her `f` elemanı için bir `f: T?` alanı olan record type'tır. T, o çocuğun leaf type'ı ya da shorthand type'ıdır.
3. Satır `path: expr` biçimindedir. `expr`'in type'ı composite type'a atanabilir olmalıdır (D2406). Değer her alanı kendi çocuğuna atar. Yazılmamış ya da `none` olan bir alan o çocuğun leaf'lerini atanmamış bırakır (§6.1).
4. Bir composite group'a record literal D2101'dir ve fix-it onu satırlara böler. Composite değer bu yüzden bir token ya da record type'ında bir ifadedir: `appearance.border: var(border.default)`.
5. Language 1'in composite group'ları tam olarak şunlardır:

   | Group | `composite` | Composite type | Engine type |
   |---|---|---|---|
   | `appearance.border` | `width, color, style` | `{ width: length?, color: Paint?, style: (solid \| dashed \| dotted)? }` | `desen::Border` |
   | `content.text` | `font, weight, size, line-height, tracking` | `{ font: font?, weight: number?, size: length?, line-height: number?, tracking: length? }` | `desen::Typography` |
   | `motion.transition` | `duration, delay, easing` | `{ duration: duration?, delay: duration?, easing: Easing? }` | `desen::Transition` |

   Composite type, çocukların satırlarındaki type'lardan türetilir (§14 madde 5, [02-appearance-content](02-appearance-content.md) PA0); tablo ile satırlar ayrışırsa satırlar geçerlidir. Her composite group'un composite type'ı adlandırılmış engine type'ına eşdeğerdir; schema lint bunu denetler.
6. Composite bir group PathMap key'i, transition hedefi ya da spread key'i değildir (D2106); bu yerlerde çocukları ayrı key'lerle yazılır.
7. Shadow bir composite group değildir: `appearance.effect.shadow` bir `list<Shadow>` leaf'idir ve token'ı doğrudan o type'tadır (§14).

### 7.4 Coverage

1. Bir satırın **coverage**'ı atadığı leaf sayısıdır: bir leaf ya da mode-group satırı için 1, bir group ya da alias satırı için `count(covers)`, bir composite satırı için alanlarının kapsadığı bütün leaf'lerin sayısı.
2. Aynı rank'teki ([03-things](../03-things.md)) kaynaklardan aynı leaf'i atayanlar arasında coverage'ı küçük olan önce gelir. Satır sırası hiçbir zaman önemli değildir.
3. Aynı rank içinde eşit coverage'lı iki kaynağın ortak bir leaf'i ataması D2103'tür. Aynı leaf'in iki kez yazılması da, ortak leaf'i olan iki alias da buna girer: `appearance.border.radius.top` ile `appearance.border.radius.start` ikisi de `top-start`'ı atar. Bu kontrol property satırlarına ve tek bir literal spread map'ine uygulanır.

### 7.5 Map'lerde shorthand

PathMap'lerde (§11), `motion.transition.properties`'te ve `structure.spread` map'lerinde bir group ya da alias key'i kapsadığı leaf'lere açılır ve §7.4'ün kuralı geçerlidir. Literal bir map'te ortak bir leaf'i atayan eşit coverage'lı iki key D2103'tür. Runtime'da oluşan bir map'te map sırasında sonra gelen key kazanır ve R7016 verilir.

### 7.6 Mantıksal kenarlar ve köşeler

1. Box kenarları saat yönünde `top`, `end`, `bottom`, `start`; köşeler `top-start`, `top-end`, `bottom-end`, `bottom-start` sırasındadır.
2. `start`, thing'in effective `layout.direction`'ı `ltr` iken sol, `rtl` iken sağ kenardır ([01-geometry-layout](01-geometry-layout.md)).
3. Padding, border width ve radius için fiziksel kenar ya da köşe leaf'i yoktur (`padding.left`, `radius.top-left`: D2102, fix-it mantıksal ada). Fiziksel yerleşim `geometry.position.x` / `.y`, `Align` ve `Placement` symbol'leriyle yapılır.

Editor'ün bir group'u yazarken seçtiği minimal cover [08-document-editor](../08-document-editor.md)'dadır; `desen fmt` yazarın seçtiği cover'ı hiçbir zaman değiştirmez.

---

## 8. Behavior group'ları ve activator'lar

1. Configuration'ı sadece bir özellik açıkken etkili olan bir group `activators` bildirir: bir ya da daha fazla leaf path'i. Özellik bir thing'de, activator'lardan en az birinin resolved değeri schema default'undan farklıyken **aktif**tir. Başka bir leaf'i atayan satır, default'undan farklı olsa bile group'u aktif etmez.
2. Aktif olmayan bir group'un configuration leaf'lerinin etkisi yoktur. Checker group'un bir thing'de aktif olmadığını kanıtlayabildiğinde (her activator her kaynakta atanmamış ya da default'una eşit bir literal), group'un her configuration satırı D2105'tir; değeri default'una eşit bir sabit olan satır hariç (§6.2 madde 6).
3. Kendi activator'larını bildiren bir alt group onlarla yönetilir: `motion.transition.enter`, `motion.transition` içinde kendi `from`'uyla aktif olur.
4. "Altındaki herhangi bir leaf default'undan farklıysa aktif" kuralı hiçbir yerde kullanılmaz. Her domain'in behavior group'ları satırlarında `activators:` etiketiyle yazılır.
5. Literal bir mode'un seçmediği bir alternative'in configuration satırı D2105'tir. Mode bir ifadeyse uyarı yoktur; configuration o alternative seçiliyken etkilidir.
6. Bir capability'nin convention'ları, capability aktifken çalışır (§16).

---

## 9. Bind leaf'ler

### 9.1 Liste

Language 1'in bütün bind leaf'leri bunlardır:

| Leaf | Type | Tür | Normalizasyon (effective value) | Ayrıntılar |
|---|---|---|---|---|
| `interaction.focus.focused` | `boolean` | edge | focus alamayan bir thing'de `true`, `false` olur | [03-interaction-input](03-interaction-input.md) |
| `input.value` | `text` | held | yok | [03-interaction-input](03-interaction-input.md) |
| `input.selection` | `TextRange` | edge | değerin grapheme sayısına clamp edilir; `start <= end` | [03-interaction-input](03-interaction-input.md) |
| `manipulation.selection.value` | `text?` | held | yok; single mode | [03-interaction-input](03-interaction-input.md) |
| `manipulation.selection.values` | `list<text>` | held | tekrarlar atılır, ilk geçiş kalır; multiple mode | [03-interaction-input](03-interaction-input.md) |
| `scroll.offset` | `Point` | held | her eksende `0..scroll.extent`'e clamp edilir; `scroll.pan.bounds: unbounded` iken edilmez | [03-interaction-input](03-interaction-input.md) |
| `scroll.zoom.value` | `number` | held | `scroll.zoom.min..scroll.zoom.max`'a clamp edilir | [03-interaction-input](03-interaction-input.md) |
| `content.video.time` | `duration` | edge | süre bilinince `0ms..duration`'a clamp edilir | [02-appearance-content](02-appearance-content.md) |
| `content.audio.time` | `duration` | edge | aynı | [02-appearance-content](02-appearance-content.md) |

Seçimin diğer mode'unun leaf'inin etkisi yoktur; mode literal ise D2105'tir.

### 9.2 Üç yazım

1. **Atanmamış: uncontrolled.** Engine değeri kendisi tutar. Mount'ta schema default'uyla başlar, built-in davranışlar onu değiştirir, unmount'ta kaybolur.
2. **Bir lvalue: two-way.** Lvalue'nun static type'ı leaf'in type'ına **tam olarak** eşit olmalıdır (D2107). Her built-in değişiklik, onu doğuran task'ta, o dispatch'in handler'larından sonra lvalue'ya yazılır.
3. **Başka bir ifade: one-way.**
   - `held`: leaf'in değeri her an ifadenin değeridir; built-in değişiklikler atılır.
   - `edge`: ifadenin değeri mount'ta ve değeri her değiştiğinde uygulanır. Arada built-in davranışlar leaf'i serbestçe değiştirir ve hiçbir yere bir şey yazılmaz. Focus, caret ve medya konumu kullanıcının hareket ettirebilmesi gereken cursor'lar olduğu için `edge`'dir.

### 9.3 Effective value ve geri yazma

1. Bir bind leaf'in effective value'su normalize edilmiş değeridir, artı domain'inin tanımladığı bağlı düzeltme. Language 1'deki tek bağlı düzeltme: `scroll.zoom.value`'nun değişmesi `scroll.offset`'i düzeltir ([03-interaction-input](03-interaction-input.md)).
2. `self.<bind leaf>` effective value'yu okur.
3. Engine'in uyguladığı bir değer two-way bir lvalue'nun değerinden farklıysa, sync step onu lvalue'ya yazar ([07-runtime](../07-runtime.md)).
4. One-way `held` bir leaf hiçbir zaman geri yazılmaz; effective value'su bu yüzden ifadenin değerinden farklı olabilir. Bağlı düzeltme, ifadenin değeri değişene kadar geçerli kalır.
5. **Kaynak değişince.** Uncontrolled'dan controlled'a geçen leaf controlled değeri alır. Controlled'dan uncontrolled'a geçen leaf'te engine son effective value'yu kendi başlangıç değeri olarak tutar.

### 9.4 Diğer bağlamlar

- Spread'den gelen bir bind leaf one-way'dir; türüne göre `held` ya da `edge`.
- `expand` uncontrolled bir bind leaf'e default'unu, controlled bir bind leaf'e scope'taki ifadesinin değerini verir ([08-document-editor](../08-document-editor.md)).
- Bind leaf'ler animatable, static ya da PathMap key'i değildir (D2106).
- Parameter'lardaki `bind T` [03-things](../03-things.md)'tedir.

---

## 10. Readout'lar ve capability okumaları

1. **Okuma.** Bir readout engine tarafından hesaplanır ve bir thing üzerinden okunur: `self.<path>`, `parent.<path>`, `@name.<path>`, `@{expr}.<path>`. Hiçbir zaman atanmaz (D2104). Çıplak bir path bir okuma değil, bir path değeridir.
2. **Leaf'ler de okunur.** `runtime`'ı `resolved` olan bir leaf resolved değerini, `effective` olan effective değerini okur. Effective okuma, bir değerin ancestor'lardan miras alınmasının tek yoludur: `existence.visible`, `existence.enabled`, `layout.direction`, `state.mode`, `interaction.cursor` gibi. Motion hiçbir zaman resolved değeri değiştirmez ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)).
3. **Parametreler.** Parametreli bir readout'un `type`'ı `(p1: T1, …) → R` ya da deneme sırasıyla overload imzalarıdır (§3.2) ve positional argument'larla çağrılır. Bir space alan her parametrenin type'ı `SpaceRef`'tir; bir thing, o thing'in local space'i demektir ([05-expressions-types-functions](../05-expressions-types-functions.md)). Bir readout'ta `local` ve `world` readout'un üzerinden okunduğu thing'e göredir; space parametresi `thing?` de kabul eder ([01-geometry-layout](01-geometry-layout.md) G13).
4. **Layout readout'ları.** `layout: true` olan bir readout layout step'inde güncellenir. Onu okuyan her türetilmiş değer dirty olur ve layout feedback döngüsü uygulanır ([07-runtime](../07-runtime.md)).
5. **Default'lar.** Her readout'un sabit bir default'u vardır. Engine'in raporlayacak bir şeyi olmadığında (thing mounted değil, layout görmemiş, oynamıyor, etkileşimde değil) raporlanır; `expand` scope'unda zorlanmış değer yoksa onu kullanır; ama zorlanmamış `data.schema.*` canvas'ı çizen engine'in schema'sıdır, `responsive.*` ve `system.window.*` ise scope'un environment'ını okur ([08-document-editor](../08-document-editor.md) §9.1 madde 3). Satırda aksi yazılmadıkça: boolean için `false`, number için `0`, `Point`, `Size`, `Rect` ve `TextMetrics` için sıfır record'lar, optional'lar için `none`, list'ler için `[]`, `LoadStatus` ve `MediaStatus` için `empty`. İstisnalar: `input.validation.valid` `true`, `system.window.focused` `true`, her `responsive.*` readout'u default environment'taki değeridir ([07-runtime](../07-runtime.md)). Raporlayacak bir şey yokken argument'larından birini döndüren parametreli bir readout `default: none` saklar ve o argument'ı `meaning`'de söyler: `geometry.space.convert` `value`'sunu değiştirmeden döndürür.
6. **Settled geometry.** Geometry readout'ları (`bounds`, `content`, `convert`, `intrinsic`, `overflow`, `metrics`, `sticky.stuck`) settled geometry'yi, yani layout'un çerçevelerini ve resolved transform'ları bildirir; havadaki motion'ı hiçbir zaman bildirmez. Hit-testing ve event payload'larındaki konumlar boyanan geometry'yi kullanır ([06-behavior](../06-behavior.md)).
7. **Layout görmemiş thing'ler.** Mounted olup layout görmeyen bir thing'in (kendisi ya da bir ancestor'ı effectively görünmez, ya da ilk layout'u henüz olmamış) geometry readout'ları son layout'unun settled geometry'sini bildirir. Hiç layout görmemişse `bounds`, parent'ının content box origin'inde sıfır boyutlu bir rect'tir (fixed bir thing için viewport origin'inde); parent'ı da layout görmemişse en yakın layout görmüş ancestor'ın content box origin'inde, hiçbiri görmemişse viewport origin'indedir. `content` da aynı rect'tir. Diğer geometry readout'ları default'larını bildirir.
8. **Eksik thing'ler.** Kopmuş ya da olmayan bir thing üzerinden okuma, ya da kopmuş, olmayan veya hiç layout görmemiş bir thing'i adlandıran space argument'ı R7011'dir; satır başarısız olur (§6.1).
9. **Global readout'lar.** Bazı readout'ların bütün pencere ya da package için tek değeri vardır: `responsive.container.*` dışındaki `responsive.*`, `system.window.*`, `system.permissions.*`, `system.clipboard.formats`, `navigation.history`, `data.schema.*`, `data.package.files`. Yine bir thing üzerinden okunurlar ve her thing aynı değeri verir.
10. Group, alias, alternative, handler, declaration, value, function ve request okunamaz (D2104). Bir construct sadece `read:` etiketiyle okunur: `self.identity.name`.

---

## 11. Path map'ler

1. **Type.** `PathMap = map<any>`'dir. Key'leri tam path'lerdir ve record literal'lerinde noktalı yazılır: `{ existence.opacity: 0, geometry.transform.translate.y: 8 }`. Property adlandıran değerler de tam path'tir: `motion.transition.properties: [geometry.position.x, geometry.size.width]`.
2. **İzin verilen key'ler.** Animatable bir leaf; ya da shorthand'i olan ve bütün covered leaf'leri animatable olan bir group veya alias. Group ve alias key'leri kapsadıkları leaf'lere açılır (§7.5).
3. **İzin verilmeyen key'ler (D2106):** readout'lar, handler'lar, declaration'lar, construct'lar, value'lar, function'lar, request'ler, alternative'ler, mode group'lar, shorthand'i olmayan group'lar (composite'ler dahil), bind leaf'ler, static leaf'ler ve `no-anim` işaretli leaf'ler.
4. `<leaf>.<field>` biçiminde bir key D2102'dir (§4.3).
5. **Değerler.** Her değer key'in type'ında olmalıdır; group key'i için shorthand type'ında. Literal bir map'te uymayan değer D2106'dır. Runtime'da hesaplanan bir map'te izin verilmeyen bir key ya da uymayan bir değer atlanır ve R7015 verilir.
6. Aynı kurallar `motion.transition.properties`'in elemanlarına (path değerleri olarak) ve `Keyframe.values`'a uygulanır.

---

## 12. Static leaf'ler

1. Language 1'in static leaf'leri tam olarak şunlardır: `structure.screen`, `structure.template`, `structure.instance`, `structure.slot.placeholder` (ve onu kapsayan `structure.slot` shorthand'i), `structure.slot.fill`, `structure.example` ve `navigation.route`.
2. Static bir leaf'in değeri şudur:
   - `structure.screen` ve `structure.template`: `true` ya da `false`;
   - `structure.instance`: bir template referansı, `NAME` ya da `NAME::NAME`;
   - `structure.slot`, `structure.slot.placeholder`, `structure.slot.fill`: bir symbol literal'i;
   - `structure.example`: alanları sabit olan bir record literal'i ya da her biri böyle bir record literal'i olan örneklerin list literal'i ([03-things](../03-things.md) §6); sabitler: literal'ler, bare adlar, path değerleri, `var()` referansları, sabitlerden oluşan list ve record literal'leri ve sabit argument'lı saf function çağrıları (sabit çağrılar), örneğin `time("2026-01-01T00:00:00Z")`;
   - `navigation.route`: interpolation içermeyen bir text literal'i.
3. Başka her değer (bir koşul, bir `$`, `@`, `self` ya da `event` okuması, `structure.example` dışında bir `var()` ya da çağrı, `structure.example`'da sabit çağrı olmayan bir çağrı, örneğin `now()`) D2110'dur; `navigation.route` için D3404'tür. Static bir leaf için bir spread girişi D2110'dur; runtime'da oluşan bir map'te atlanır (R7015).
4. Bu yüzden template'lik, instance'lık, slot işaretleri, örnekler ve route'lar hiçbir zaman koşullu değildir.
5. Static leaf'ler animatable, bind ya da token alan leaf'ler değildir ve ifade türleri sunmaz (§15.5). `structure.example`'ın değerleri, yani record biçiminin ve bir örneğin `arguments`'ının alanları ile `states` ve `forced` değerleri, beklenen type'larının ([03-things](../03-things.md) §6 madde 3, 7) sabit seçeneklerini, token'lar ve sabit çağrılar dahil, alır (§15.5).
6. `structure.example`'ın satır type'ı `map<any> | list<desen::Example>`'dır; checker record biçimini ve her örneğin `arguments`'ını root'un parameter'larından türetilen record type'ına karşı kontrol eder ([03-things](../03-things.md) §6 madde 3). §4.3 madde 6'nın tek istisnası budur.

---

## 13. Değer aralıkları

### 13.1 Notasyon

`range` sütunu ve satırlardaki `range …` etiketi şu biçimlerdedir:

| Biçim | Anlamı | Runtime'da aralık dışındaki değer |
|---|---|---|
| `a..b` | a ile b arası, ikisi dahil | clamp edilir |
| `≥ a`, `≤ b` | bir sınır, dahil | clamp edilir |
| `> a` | a'dan büyük | leaf schema default'unu alır |
| `integer ≥ a`, `integer a..b` | tam sayı | önce aşağı yuvarlanır, sonra clamp edilir |
| `px` (satırlarda `px only`) | `%` kısmı 0 olan bir `length` | satır başarısız olur (R7004) ve leaf default'unu alır |

Biçimler virgülle birleşir: `px, ≥ 0`. Bir `number | infinite` gibi union'larda aralık sayısal üyeye uygulanır. Satırın `meaning`'i başka bir davranış yazıyorsa o geçerlidir.

### 13.2 Kurallar

1. Aralık dışındaki resolved bir değer runtime'da tablodaki gibi, sessizce ele alınır.
2. Aralık dışındaki bir sabit D2108'dir: bir literal, ya da bir mode'daki değeri aralık dışında kalan bir `var()` referansı. Satırların tanımladığı biçim hataları (key adları, chord'lar, input mask'leri) da D2108'dir.
3. Aralığı yazılmamış duration ve delay'ler `≥ 0ms`'dir. Aralığı yazılmamış offset'ler, konumlar, `z`, `order` ve `tracking` serbesttir.
4. Engine type alanlarının aralıkları:

| Alan | Aralık | Dışındaki değer |
|---|---|---|
| `Stop.at`, `Keyframe.at` | `0..1` | clamp edilir; literal bir keyframe listesinin `at`'leri ayrıca azalmayan sıradadır (D2108) ve hesaplanan bir liste `at`'e göre stabil sıralanır |
| `Shadow.blur`, `Shape.stroke-width`, `Shape.radius`, `Shape.size`, `Run.size`, `RunStyle.size` | `px, ≥ 0` | 0; `%` kısmı olan bir değer alanı yazılmamış bırakır |
| `Shadow.x`, `Shadow.y`, `Shadow.spread`, `Shape.x`, `Shape.y`, `Shape.width`, `Shape.height`, `Shape.x2`, `Shape.y2` | `px` | `%` kısmı olan bir değer alanı yazılmamış bırakır |
| `Shape.opacity` | `0..1` | clamp edilir |
| `Filter.amount` | `brightness`, `contrast`, `saturate` için `≥ 0`; `grayscale`, `sepia`, `invert` için `0..1`; `hue-rotate` için serbest | clamp edilir |
| `Easing` record'unun `x1`, `x2`'si | `0..1` | clamp edilir |
| `Gradient.offset` | serbest | — |

Leaf aralıkları satırlarındadır.

### 13.3 Parametre aralıkları

1. Bir `structure.parameters` entry'si `range "R"` taşıyabilir ([04-state-data-contract](../04-state-data-contract.md) §1.2). R §13.1'in yalnız clamp eden biçimlerini kullanır: `a..b`, `≥ a`, `≤ b`, `integer …` ve `px`, virgülle birleşmiş. `> a` gibi geri düşen bir biçim ya da sayısal olmayan bir parameter type'ı D3017'dir.
2. Parametrenin default'u ve sabit argument'ları aralıktadır; bir `var()` argument'ı her mode'daki değeriyle (D3016). Satır aralıkları §13.2 madde 2'nin D2108'inde kalır.
3. Hesaplanan bir argument, satır değeri gibi (§13.1), argument sınırında aralığa clamp edilir ([05-expressions-types-functions](../05-expressions-types-functions.md) §3.8 madde 2).

---

## 14. Token uygunluğu

1. **Literal ya da token.** Token alan bir property literal bir değer de bir token referansı `var(<collection>.<name>)` da alır. Belge referansı saklar, çözülmüş değeri değil; çözümleme core'da, değerlendirme anında ve thing'in mode'una göre yapılır ([04-state-data-contract](../04-state-data-contract.md)). Renderer ve shell sadece çözülmüş değeri görür.
2. **Checker.** `var(c.e)`, type'ı c'nin type'ı olan bir ifadedir. Beklenen type'a atanabilirliği her ifade gibi kontrol edilir (D2406, [05-expressions-types-functions](../05-expressions-types-functions.md)). Static bir leaf token almaz (D2110); `structure.example`'ın değerleri bunun dışındadır (§12).
3. **`tokens` sütunu** bir entry'nin options facet'i token seçenekleri sunduğunda `true`'dur: facet bir `token` biçimi içerir (§15.2).
4. **Zorunlu token'lar.** Static olmayan ve bir satırla atanabilen her leaf, alias ve shorthand'li group, değer type'ı (ya da shorthand type'ı) üst düzeyde, optional olarak ya da bir union üyesi olarak `color`, `Paint`, `length`, `number`, `duration`, `angle`, `font` ya da `Easing` içeriyorsa `tokens: true` olmalıdır. Composite group'lar ve `appearance.effect.shadow` da token alır. Diğer entry'ler facet'lerine `token` yazarak token alabilir: `Gradient` gibi.
5. **Px uzunlukları.** Bir px mesafesi ([05-expressions-types-functions](../05-expressions-types-functions.md) §2.2'nin px'i: padding, gap, border ve stroke width, offset'ler, font size, blur yarıçapı), yazılan her değer konumunda `length` type'ındadır ve `px` aralığı taşır: satırında `px only`, bir engine record alanında §13.2 madde 4'ün `px` aralığı. `number` yazılmaz. `number`; sayılar, çarpanlar, kesirler, `line-height` gibi katlar, ağırlıklar, sıralar ve fiziksel ekran pikselleri (`manipulation.*.hit-size`, `hit-offset`) içindir. Engine'in ürettiği geometri (readout'lar, payload'lar, `Point`, `Size`, `Rect`, `TextMetrics`) `number` px kalır ve `number ≤ length` ile length konumlarına akar. Böylece `layout.distribution.padding: var(space.4)` ve `appearance.border.width: var(border-width.thin)` type'ça geçerlidir; `%` içeren bir değer §13'e göre ele alınır.
6. **Composite'ler.** Border, typography ve transition token'ları composite group'lara verilir (§7.3). Shadow token'ı `list<Shadow>` type'ındadır ve `appearance.effect.shadow`'a doğrudan verilir.
7. **Setler ve yönetim.** Bir collection hizmet ettiği ontology path'lerini ve strict olup olmadığını kendi `scope` satırıyla söyler ([02-package](../02-package.md) §8.10). Kapsam class, `tokens`, static ve değer/shorthand/composite type sütunlarından türer; adlar okunmaz. Strict bir collection'ın kapsadığı satırda değer yalnız onun token'larından gelir (D2210). Template parametreleri `var(c)` type'ıyla bir collection'a ([05-expressions-types-functions](../05-expressions-types-functions.md) §3.9) ve `range` ile bir aralığa (§13.3) sınırlanır. DTCG 2025.10 içe/dışa aktarımı [token kararıyla](../../decisions/design-tokens.md) planlıdır ([02-package](../02-package.md) §8.9). Schema satırları yine collection adı yazmaz (§15.4). Token ve mode yönetim arayüzü dil özelliği değil, genel editor komutlarıyla çalışan sıradan bir tasarımdır. Library'ler arası token paylaşımı language 1'in dışındadır.

---

## 15. Options facet

### 15.1 İlke

1. Her entry bir `options` facet'i taşır: değerlerinin editor'e ve agent'a nasıl listeleneceği. Ontology'ye eklenen her capability böylece kendiliğinden bir seçenek olur ([agent.md](../../agent.md)).
2. Engine her seçenek kümesini o anki belgeden, satırın site'ından ve `data.schema`'dan hesaplar. İnsan arayüzü ve agent aynı kümeleri kullanır; editor komutları ve seçenek sorgusu [08-document-editor](../08-document-editor.md)'dadır.
3. **Geçerlilik.** Sunulan her seçenek o site'ta geçerlidir: değeri beklenen type'a atanabilir, aralığın içindedir ve yazıldığında bir check hatası doğurmaz. Uyarı doğuran seçenekler dışarıda bırakılmaz. Checker her komuttan sonra çalışır. Geçerlilik komutun bütün sonucuna göre değerlendirilir: `set(structure.instance, T)` T'nin her required parameter'ı için bir argument satırı da yazar, değerini T'nin ana örneğinin argument'larındaki alandan, alan yoksa ya da instance recursive'se parameter type'ının zero value'sundan alarak; `bind` parameter'larının argument'larını ve ne alanı ne zero value'su olan parameter'larınkini değer kurmayla kurar. Required parameter'lı bir template de, bu argument'lar tamamlanabildiğinde ve sonuç bu satırlarla birlikte yeni bir hata taşımadığında seçenektir ([03-things](../03-things.md) §4.2 madde 9, [08-document-editor](../08-document-editor.md) §8.3 madde 8).
4. Kümeler sonludur. Bir kaynak hiyerarşikse (token'lar collection → entry, path'ler domain → group → entry) seçim kademe kademe yapılır.

Bir satırın giriş biçimi `value-controls(document, target)` ile okunur ([05](../05-expressions-types-functions.md) §15.9): tek değer adayları ve serbest literal türleri. Bu okuma hiçbir komut uygulamaz; satırın henüz yazılmamış değeri `run-command` ile yazılırken yerinde kontrol edilir. §15.1 madde 3'ün bütün komut seçeneklerini kapsayan geçerlilik kuralı, [08](../08-document-editor.md) §8.4'teki komut seçenek kümeleri için sürer.

### 15.2 Notasyon

`options` sütunu `;` ile ayrılmış biçimlerden oluşur. Yazılış sırası sunuluş sırasıdır. Bu tablo options notasyonunun tek tanımıdır; domain dosyaları onu tekrarlamaz, buraya bağlanır. Bir biçim bir seçenek türünü adlandırır; o site'ta geçersiz olan seçenekler zaten sunulmadığı için (§15.1 madde 3) satırlar notes'taki kodların getirdiği kısıtları biçime yazmaz: bir screen alt ağacı dışında `refs screens` boştur (D3006).

| Biçim | Sunduğu seçenekler |
|---|---|
| `enum a, b, …`, `enum of T` | Listelenen symbol üyeleri, ya da T union type'ının bütün üyeleri; type sırasıyla. Mode group'ta alternative'leri. |
| `bool` | `true`, `false`. |
| `steps a, b, …` | Literal değerler, yazıldığı sırayla. Package onları değiştiremez. Biçim normatiftir; satırlarda listelenen değerler normatif değildir, §15.4'ün açık sorusunu bekleyen geçici yer tutuculardır. |
| `token T` | Bu package'ın, referansı T'ye atanabilen design variable'ları, `var(c.e)` olarak: önce collection (ada göre), sonra entry (yazıldığı sırayla). `scope`'u olan bir collection yalnız kapsadığı satırlarda sunulur; strict bir collection'ın kapsadığı satırda yalnız o satırı kapsayan strict collection'lar sunulur ([02-package](../02-package.md) §8.10). Bir ölçeğin adımları böylece kendi sırasıyla sunulur (§15.4). `token` tek başına entry'nin kendi type'ı demektir: group ve alias için shorthand type'ı, composite group için composite type. |
| `token ±T` | `token T`'nin seçenekleri, ardından her birinin negatifi, `-var(c.e)` olarak. T `number` ya da `length`'tir; biçim negatif olabilen offset'ler içindir. |
| `text` | "Text model ile üret"; package'ta zaten geçen text'ler, yani screen ve template satırlarındaki text literal'leri, interpolation parçaları hariç (önce bu path'inkiler, sonra diğerleri, belge sırasıyla, tekrarsız); type'ı `text` olan design variable'lar `var(c.e)` olarak. |
| `symbols p` | Package'ta p path'inin değeri olarak zaten kullanılan symbol'ler (p'nin kendi satırıyla ya da p'yi kapsayan bir shorthand group ya da alias satırıyla yazılmış), ve yeni bir symbol: engine onu model çağrısı olmadan üretir (`symbol-<n>`; [08-document-editor](../08-document-editor.md) §8.7); insanın komutunda varsayılan budur. Agent çıktısında anlamlı ad politikası [agent.md](../../agent.md) madde 5'tedir; ad agent modelinin kendisinden veya text model'den gelebilir. İkisi de symbol member kuralına uyar (D1005). |
| `name` | Engine'in ürettiği yeni bir ad, `thing-3` gibi; model çağrısı yoktur ([08-document-editor](../08-document-editor.md) §8.7); insanın komutunda varsayılan budur. Agent çıktısında anlamlı ad politikası [agent.md](../../agent.md) madde 5'tedir; ad agent modelinin kendisinden veya text model'den gelebilir ve yine ad kurallarına uyar. Text model'in asıl işi görünen metindir (`text`). |
| `things`, `things focusable`, `things scrollable` | `self`, `parent` ve satırın site'ının `@name` ile adlandırabildiği thing'ler, ağaç sırasıyla ([05-expressions-types-functions](../05-expressions-types-functions.md)). `focusable` ve `scrollable`, `interaction.focus.focusable`'ı ya da `scroll.scrollable`'ı o thing'de true olabilenlerle sınırlar. |
| `ids` | Belgede selection scope'un item'larına yazılmış `identity.id` değerleri, text olarak. |
| `refs K` | Site'ın ulaşabildiği K türündeki var olan adlar. K şunlardan biridir: `states`, `sources`, `handles`, `screens`, `templates`, `slots`, `contract-data`, `contract-actions`, `requests`, `custom-events`, `axes`. `templates` bu package'ın template'leri, sonra her direct dependency'ninkiler `alias::name` olarak; `slots` instance'ın template'indeki placeholder adları, `default` hariç (işaretsiz fill onu doldurur); `custom-events` [06-behavior](../06-behavior.md) §4.8'in çözümlemesiyle satırın thing'inde, `events.listen`'in `event` parçasında ise dinlenen thing'de çözülen adlar. `structure.package`'ın satırlarında `contract-data` ve `contract-actions` gömülü package'ın (`structure.package.source`) üyeleridir. |
| `templates`, `screens`, `slots` | `refs templates`, `refs screens`, `refs slots`'ın kısa yazımı. |
| `assets K` | Package'ın ve direct dependency'lerin K türündeki asset'leri (`image`, `vector`, `font`) ([02-package](../02-package.md)). `vectors`, `assets vector`'ün kısa yazımıdır. |
| `paths`, `paths animatable`, `paths spread` | Ontology path'leri, kademe kademe; `animatable` PathMap key'i olabilenlerle (§11), `spread` spread key'i olabilenlerle (§3.1) sınırlar. |
| `events`, `events bubbling` | Ontology event'leri ([06-behavior](../06-behavior.md) §3.1 madde 1), kademe kademe; seçilen event'in filter argument'ları o event'in kendi `key X`'inden. `bubbling`, `bubbles`'ı true olanlarla sınırlar. |
| `list of X` | Item item kurulan bir list (`add …` / `finish`); her item X'ten. |
| `map`, `map key: X`, `map; known key k (T)` | Entry entry kurulan bir map: önce key (bilinen key'ler ya da yeni bir ad), sonra değeri. `key: X` key'leri X'in seçenekleriyle sınırlar; bir key biçiminin ardından `(T)`, `known key k (T)`'deki gibi o key'lerin değer type'ıdır. |
| `path map` | Key'leri `paths animatable`'dan gelen bir `map`; her değer key'inin type'ının seçenekleriyle (§11). |
| `record`, `record f: X; …` | Alan alan kurulan bir record; her alan kendi type'ının seçenekleriyle, ya da `f` alanı X'in seçenekleriyle; optional alanlar atlanabilir. Beklenen type'ı olmayan bir record literal'inin alan adları [08-document-editor](../08-document-editor.md) §8.6 madde 11'dedir. |
| `chord` | Chord kurucusu ([06-behavior](../06-behavior.md) §6.2): `mod`, `cmd`, `ctrl`, `alt`, `shift`'ten bir modifier kümesi, bu sırayla yazılır ve `mod`'u `cmd` ya da `ctrl` ile birleştirmez; sonra modifier tuşu olmayan bir `keyname`. |
| `keyname` | Bir key adı ([06-behavior](../06-behavior.md) §6.2): `named-key`'ler grammar sırasıyla, `ArrowStart` ve `ArrowEnd` dahil; sonra karakter tuşları, yani boşluk, `+` ve `A`–`Z` dışındaki yazdırılabilir ASCII; sonra `plus`. |
| `locales` | Engine'in sabit CLDR verisindeki locale tag'leri, tag sırasıyla ([07-runtime](../07-runtime.md) §14 madde 10). |
| `languages` | `highlight`'ın dilleri, text olarak, listelendikleri sırayla ([05-expressions-types-functions](../05-expressions-types-functions.md) §16.3). |
| `params p: X; …`, `params —` | Bir request: action kurucusunda `invoke` hedefi olarak sunulur; named parameter `p` X'in seçeneklerini alır. `params —` parametresiz request'tir. |
| `modes` | Mode map'leri için: bildirilmiş axis'ler, sonra seçilen axis'in mode'ları ([04-state-data-contract](../04-state-data-contract.md)). |
| `lvalue T` | Scope'taki yazılabilir değerler (state'ler, `bind` parameter'lar, data source `.value`'ları ve alanları), type'ı tam olarak T olanlar. T yazılmazsa entry'nin type'ıdır; bir operand'da operand'ın kabul ettiği type'lardır ([06-behavior](../06-behavior.md) §2.4). Seçilmesi bir bind leaf'i two-way yapar. |
| `values`, `values T` | Scope'taki okunabilir değerler (state'ler, derived state'ler, parameter'lar, alias'lar, `let`'ler, data source'lar ve readout okumaları), type'ı T'ye atanabilenler; T yazılmazsa her type'tan. |
| `test` | Bir test konumu ([05-expressions-types-functions](../05-expressions-types-functions.md) §8.4). Sabit seçeneği yoktur: önce scope'taki boolean ve optional state'ler, derived state'ler, parameter'lar ve readout'lar ile değillenmişleri, sonra ifade kurucusuyla başka her koşul (§15.5). |
| `patterns` | Bir `match` kolunun pattern'i ([05-expressions-types-functions](../05-expressions-types-functions.md) §10): konunun type'ının üyeleri ve literal'leri, sonra `_`. |
| `typed` | Konumun beklenen type'ından türeyen facet (§15.3). Type başka bir parçaya bağlıysa (`set`'in değeri hedefinin type'ındadır) o parça seçilince hesaplanır. |
| `none` | `none` seçeneği, yazıldığı sırada. Sadece §15.3'ün `none` kuralının kapsamadığı konumlarda yazılır: optional bir filter argument'ı ve bir `match`'in konusu (konusuz guard match). |
| `key X`, `key a: X; …` | Keyed bir handler'ın key kısmı. Tek parçalı bir key'de X o parçanın biçimleridir; çok parçalı bir key'de her parça adıyla yazılır: filter argument'ları imzadaki ad ve sırasıyla, prefix, trigger ve handle key'lerinde key biçiminin parçaları (`.<thing>.<event>`'in `thing`'i ve `event`'i, `(<condition>[, changes])`'in `condition`'ı ve `changes`'i). Prefix, trigger ve handle key'lerinin kümeleri §15.6'dadır. |
| `actions` | Action kurucusu (§15.5). |
| `operands`, `operands o: X; …` | Bir action ya da ifade biçimi olan construct'ın operand'ları. `o` bir op alanıdır ([08-document-editor](../08-document-editor.md) §2.3, §2.4) ve alanlar op'taki sırayla yazılır; bir list operand'ının item alanları da adıyla yazılır (`match` kollarının `pattern`'i ve `value`'su). Yazılmayan operand `typed`'dır. |
| `entries` | Declaration kurucusu: `add entry` / `finish`; her entry'nin adı `name`'den, type'ı type kurucusundan ([08-document-editor](../08-document-editor.md) §8.5; bir contract üyesinin ya da system request'in sonucunun handle'ı tek bir seçenektir), default'u o type'ın seçeneklerinden, `key`'i (persistence) `name`'den; key'in `syntax`'taki entry biçimine göre ([04-state-data-contract](../04-state-data-contract.md)). `data.binding` entry'lerinin sağ tarafı contract'ın data üyeleri ve named argument'larıdır. `events.custom` entry'sinin payload'ı "payload yok", bir record type ya da yeni bir record type'tır ([08-document-editor](../08-document-editor.md) §8.5). |
| `repeat` | Repeat clause kurucusu: source (scope'taki list ve map değerleri ve onların optional'ları), alias'lar (`as`'sız, yani `$item` ve `$index`, ya da `name`'den; `as $item[, $index]` `as`'sız yazıma eşdeğerdir), isteğe bağlı key (item type'ının scalar alanları ya da index alias'ı) ([03-things](../03-things.md) §8.2, §8.3). |
| `read` | Yok: bir readout. İfade kurulurken type'ı uyan bir runtime değeri olarak sunulur; parametreleri kendi type'larının seçeneklerini alır. |
| `call` | Yok: bir function. Function çağrısı ifade kurulurken sunulur: önce group, sonra function. Argument'ları parametre type'larının seçeneklerini alır; lambda parametreleri lambda kurucusuyla kurulur ve adlarını editor, `$item`, `$index` ve görünen adlarla hiç çakışmayan bir şemayla verir (D1001, D1005); gövdesi, beklenen type'ı lambda'nın result type'ı olan sıradan bir hole'dur ([08-document-editor](../08-document-editor.md) §8.6 madde 10). Request'ler `params` ile yazılır. |
| `—` | Yok: satır değer tutmaz. |
| `f: X`, `f, g: X` | Bir biçimi izleyen parça: biçimin kurduğu şeyin f adlı parçası (record alanı, map key'i, request parameter'ı, readout ya da function argument'ı, construct operand'ı, declaration entry alanı, key parçası) X'in seçeneklerini alır. Parçalar `;` ile ayrılır. Yazılmayan parça `typed`'dır. |
| `X or Y` | Tek bir konumun birden çok biçimi, yazıldığı sırayla: `enum start, end or things`. `or` ayrılmış bir kelime olduğu için bir listenin üyesi olamaz; önündeki listeyi bitirir. |
| `X (offered only on a pages/ root)` | X'in seçenekleri sadece bir `pages/` root'unda sunulur. |

### 15.3 Type'a göre facet

Satırlar facet'lerini bu tabloya göre yazar; bir satır ancak daha dar ya da daha özel bir biçim yazarak ayrılır.

| Değer type'ı | Facet |
|---|---|
| `boolean` | `bool` |
| symbol union, mode group | `enum …` |
| `number`, `length`, `angle` | `token T`; negatif olabilen bir offset'te `token ±T`; önünde isteğe bağlı `steps …` |
| `duration` | `token duration`; önünde isteğe bağlı `steps …` |
| `color` | `token color` |
| `Paint` | `token Paint; record` (bir `Gradient` için) |
| `font` | `token font; assets font` |
| `text` | `text` |
| açık `symbol` | `symbols p` |
| `image`, `vector` | `assets image`, `assets vector` |
| `thing` | `things` |
| `path` | `paths` |
| record ya da engine record type'ı | `record` |
| `list<T>` | `list of X`, X T'nin facet'i |
| `map<T>` | `map` |
| `T?` | T'nin facet'i, ardından `none` (aşağıdaki kural). |
| birden çok kind'ın union'ı | her kind'ın facet'i, union sırasıyla; token biçimleri sabit seçeneklerden sonra gelir: `length \| fill \| fit` → `enum fill, fit; token length` |
| bind leaf | type'ın facet'i ve `lvalue T` |
| handler | `key …; actions` ya da `actions` |
| declaration | `entries` |
| `any`, `file`, `time`, `expr`, `datapath`, `source<…>`, `handle<…>` | `—`: sabit seçenek yok; sadece ifade türleri (§15.5) |

Bir instance'ın argument satırlarının facet'i parameter type'larından bu tabloyla türetilir; `bind T` bir parameter'ın facet'i `lvalue T`'dir ([03-things](../03-things.md)). `var(c)` bir parameter'ın facet'i yalnız c'nin token'larıdır ([05-expressions-types-functions](../05-expressions-types-functions.md) §3.9 madde 8).

**`none` seçeneği.** `none` "atanmamış" demektir (§6.1). Bir değer konumunda, konumun sabit ve token seçeneklerinden sonra şu durumlarda sunulur:
1. Konumun beklenen type'ı optional'dır: bir record alanı ya da list elemanı, bir function, request ya da contract argument'ı, `set`'in değeri gibi bir action operand'ı (`set $picking = none`, `focus none`), bir `structure.example` alanı ve bunlara `? :` dalları ya da `match` kolları üzerinden ulaşılan konumlar.
2. Konum, bir property satırının ya da default'lu veya optional bir parameter'ın argument satırının değerinden `? :` dalları ve `match` kolları üzerinden ulaşılan bir daldır; leaf'in type'ı optional olmasa da. Bir argument'ta `none` parameter'ı atanmamış bırakır ([03-things](../03-things.md) §4.2 madde 7). Bir property satırında `none` kapsanan leaf'leri o değerlendirme için atanmamış bırakır ve her leaf bir sonraki kaynağına düşer (§6.1 madde 4, [05-expressions-types-functions](../05-expressions-types-functions.md) §8.3): `geometry.size.min.height: self.responsive.pointer == coarse ? 44 : none`.

`none` bir satırın bütün değeri olarak hiçbir zaman sunulmaz (D2112): değeri temizlemek `remove` komutudur ([08-document-editor](../08-document-editor.md) §8.3). Bir action slot'unda da sunulmaz (D2707).

### 15.4 Ölçekler ve token'sız değerler

1. **Katalog yok.** Engine'in adlandırılmış ölçek kataloğu yoktur ve hiçbir collection adı ayrılmış değildir; bir collection'ın adı engine için anlam taşımaz. Type'ı `number` ya da `length` olan bir variables collection'ı bir **ölçektir**: adımları entry'leridir, yazıldıkları sırayla ([02-package](../02-package.md) §8.7).
2. **Token seçenekleri.** Bir değer konumunda referansı beklenen type'a atanabilen token'lar §15.2'nin `scope` ve strict kuralıyla sunulur (`token T`); bir ölçeğin adımları da bu token'lardır. Referansı atanamayan ya da bir mode'daki değeri aralık dışında kalan entry sunulmaz. Engine adayları her belge sürümü için bir kez kurulan tek bir token dizininden type, scope, strict ve `var(c)`'ye göre ön süzer; geçerlilik (§15.1 madde 3) yalnız bu adayları yargılar.
3. **Satırlar ölçeğe bağlı değildir.** Hiçbir satır bir collection adı yazmaz ya da token seçeneklerini bir ölçekle sınırlamaz. Bağlantıyı satır değil, collection'ın kendi `scope` satırı kurar ([02-package](../02-package.md) §8.10, [tokens.md](../../tokens.md)).
4. **Normatif default yok.** Language 1 default bir adım, palet ya da ölçek adı tanımlamaz. `steps …` biçimi normatiftir; satırlarda listelenen değerleri aşağıdaki soruyu bekleyen geçici yer tutuculardır.

> Açık soru: Package'ta type'ı uyan token yokken sunulan default değerler karara bağlanmadı ([agent.md](../../agent.md) Açık noktalar).

> Geçici: Soru kararlaşana kadar editor sabit ve token seçeneklerinden sonra literal türleri için serbest girişler sunar ([08-document-editor](../08-document-editor.md) §8.6 madde 6). Strict bir collection'ın kapsadığı satırda ve `var(c)` bir parameter'ın argument'ında literal geçerli olmadığı için serbest giriş sunulmaz.

### 15.5 İfade türleri

1. Static olmayan her değer konumunda, facet'in sabit ve token seçeneklerinden sonra ifade türleri sunulur: state ya da parameter (scope'taki `$x`'ler; handler değerlerinde `event` alanları), capability'nin runtime değeri (type'ı uyan leaf ve readout okumaları), thing referansı (`things`, `@{…}`), operatör, function çağrısı (`logic.functions`, sonucu uyanlar), koşul (`? :`), `match` (konulu ya da konusuz), metin şablonu (text için), list ya da record kurma, ve sadece action slot'larında action ([agent.md](../../agent.md)).
2. Bir tür, sadece engine onu atanabilir parçalarla tamamlayabildiğinde sunulur. Parçaları (operand'lar, argument'lar, dallar, kollar, elemanlar) aynı kurallarla, kendi beklenen type'larına göre sunulur.
3. Static bir leaf'te sadece facet'in sabit seçenekleri sunulur. `structure.example`'ın değerlerinde (§12 madde 5) bunlara sabit çağrılar eklenir ([05-expressions-types-functions](../05-expressions-types-functions.md) §5.9): sonucu değerin beklenen type'ına uyan bir function'ın, argument'ları `var()` içermeyen sabit seçeneklerden kurulan çağrısı, `time("2026-01-01T00:00:00Z")` gibi. *env* olarak değerlendirilen çağrılar, `now` ve `uid` sunulmaz.
4. **Action kurucusu.** Önce action kelimesi (§18'in 27 action kelimesi ve `prevent`, `stop`, `close`), sonra operand'ları, her biri kendi construct satırının `operands` seçenekleriyle ([04-state-logic-data](04-state-logic-data.md)): yazma hedefleri için `lvalue T`, `show`, `hide`, `focus`, `scroll` için `things`, `navigate` ve `open` için `refs screens`, `invoke` için `refs contract-actions` ve `refs requests`, `emit` için `refs custom-events`, `reload` için `refs sources`, `undo`, `redo` ve `clear-history` için `state.history`'deki state'ler, zaman operand'ları için `duration` facet'i (§15.3). İki ya da daha çok action bir list olarak item item kurulur. Bir action'ın izinli olmadığı yer (slot kuralları, `stop` ve `prevent`'in yerleri) seçenek üretmez ([06-behavior](../06-behavior.md)).

### 15.6 Key seçenekleri

Handler entry'lerinin `key` sütunu path'ten sonraki biçimi verir; `key X` facet biçimi onun seçeneklerini sunar:

| Entry | `key` | Key seçenekleri |
|---|---|---|
| ontology event | `none` (filter'lar `arguments`'ta) | her filter argument'ının satırda listelenen değerleri, argument sırasıyla: key adları, chord'lar, phase symbol'leri ve benzerleri |
| `events.on` | `.<custom-event>` | scope'taki custom event'ler |
| `events.capture` | `.<event>` | scope'taki custom event'ler ve bubble eden ontology event'leri |
| `events.listen` | `.<thing>.<event>` | site'ın `@T` ile adlandırabildiği thing'ler, sonra o thing'in event'leri |
| `logic.when` | `(<condition>[, changes])` | yükselen kenar için scope'taki boolean ve optional state'ler, derived state'ler, parameter'lar ve readout'lar ile değillenmişleri, ve ifade kurucusuyla başka her koşul (bir test konumu, [05-expressions-types-functions](../05-expressions-types-functions.md) §8.4); `changes` ile scope'taki herhangi bir değer ([04-state-logic-data](04-state-logic-data.md)) |
| `network.stream`, `network.response` | `(<handle>)` | scope'taki handle VAR'ları; `network.stream` için sadece stream handle'ları |

`set(path, value)` komutunun path'i tam key metnidir: path ve seçilen key kısmı. Agent böylece bir key'i de her değer gibi sonlu bir kümeden seçer.

### 15.7 Property seçimi

1. **İki grup.** Seçili bir thing'de `set`'in hedefi iki gruptan seçilir; ilk kademe ikisini birlikte sunar ([08-document-editor](../08-document-editor.md) §8.5):
   - **Var olan satırlar** (tablolarda `existing lines`): thing'in argument'ları, property satırları (keyed olanlar tam key'leriyle) ve declaration entry'leri, canonical sırayla. Bir satır, şimdiki değerinden farklı ve global geçerli bir değer alabiliyorsa bu gruptadır. `set` birini yeniden yazar; `remove`'un hedefleri sadece bu gruptandır.
   - **Yeni satırlar:** ontology ağacında kademe kademe property seçimi, önce domain, sonra group'lar, sonra entry; bir instance'ta ayrıca `arguments`, template'inin henüz verilmemiş parameter'larıyla. Sadece `set` içindir.
2. Sunulan entry'ler bir satırda durabilen class'lardır: leaf, shorthand'li ya da composite group, alias, mode group, handler, declaration ve `structure.each`.
3. Thing'de zaten bulunan bir key yeni satırlarda sunulmaz; onun yeri var olan satırlardır. İki istisna yeni bir satır ekler ve key'i zaten varken de sunulur: keyed bir path yeni bir key ekler (§15.6), var olan bir declaration yeni bir entry ekler (`state.local` varken seçilmesi `S@state.local:$x`'i kurar, [08-document-editor](../08-document-editor.md) §8.3).
4. Satırının o thing'de bir check hatası doğuracağı entry'ler sunulmaz: yerleşim kuralları satırların notlarındaki kodlarla verilir (`navigation.route` sadece screen root'ta, `structure.parameters` instance'ta değil gibi).
5. Literal bir mode'un seçmediği bir alternative'in configuration'ı sunulmaz. Mode satırı yazılmamışsa, alternative mode'un default'u olsa bile configuration'ı sunulmaz: önce mode satırı yazılır.
6. **Boş kademeler.** Altında sunulabilecek hiçbir entry kalmayan bir domain ya da group kademede hiç sunulmaz: satırda durabilen entry'si olmayan `actions` ve `responsive`, sadece value ve readout taşıyan `geometry.space`, bütün key'leri thing'de zaten yazılmış bir group. Boş bir var olan satırlar grubu ve verilecek parameter'ı kalmamış `arguments` da sunulmaz.

---

## 16. Evrensel convention'lar

1. **Tanım.** Convention, bilgisayar kullanmanın evrensel bir yoludur ve engine onu bir capability'nin built-in davranışı olarak uygular: line input'ta Enter ile commit, Tab ile focus değiştirme, metin seçimi, text input'larda kopyala, yapıştır ve tümünü seç, text input'larda ve seçilebilir metinde platformun native edit menüsü, caret hareketi, IME, scroll ve zoom hareketleri, focusable kontrollerde activation tuşları.
2. **Katalog.** Her convention tek bir kez, bir katalog kimliğiyle (`C1`, `C2` …) tanımlanır: onu getiren satır, built-in davranışları ve kuralının yeri. Tek katalog [03-interaction-input](03-interaction-input.md)'tedir: `C1`–`C22`, [04-state-logic-data](04-state-logic-data.md)'nın convention'ları (`C19`–`C22`) dahil. Sıraları ve dispatch'teki yerleri [06-behavior](../06-behavior.md)'dedir.
3. **Kaynak.** `conventions` sütunu, convention'ı getiren entry'de kimliğini listeler: bir leaf (`interaction.focus.focusable`, `scroll.scrollable`), bir behavior group (`input`), bir declaration (`state.history`) ya da bir handler (`navigation.back`). Convention, capability aktifken çalışır: leaf default'undan farklıyken, group activator'larıyla aktifken (§8), declaration thing'de yazılıyken; bir handler'ınki her zaman. Her package'ın satırsız sahip olduğu bir convention (clipboard komutları) hiçbir entry'de listelenmez.
4. **Tasarımcı seçmez.** Hiçbir property bir convention'ı açmaz, kapatmaz ya da ayarlamaz. Convention'lar capability ile kendiliğinden gelir.
   1. **Platformu izler.** Convention'lar platformu ve shell'i izler: web shell tarayıcıyı, native shell'ler işletim sistemini. İşletim sisteminin kullanıcı ayarları (çift tıklama süresi, tuş tekrarı, caret yanıp sönmesi, scroll satır boyu gibi) environment mesajıyla gelir; engine sabitleri sadece fallback'tir. Değerler mesaj akışında taşındığı için replay deterministik kalır ([07-runtime](../07-runtime.md)).
   2. **Platform hissi ayar değildir.** Platform hissini değiştiren davranışlar (caret'in yanıp sönmesi, scroll momentum'u, sınırda sekme ya da durma) ayarlanabilir leaf değil, engine davranışıdır; ontology'deki entry'leri gerektiği yerde readout olarak kalır. Tasarım düzeyindeki seçimler ayarlanabilir leaf'lerdir: `scroll.overscroll.chain`, `scroll.scrollbar.visibility` ([03-interaction-input](03-interaction-input.md)).
5. **Uygulama tepki verir.** Bir uygulama bir convention'a sıradan handler satırlarıyla tepki verir. Onu, `builtins` sütunu o davranışı listeleyen event'in handler değerinde `prevent` ile o event için iptal eder. Katalog, iptal edilemeyen bir davranışı (IME composition gibi) açıkça söyler. Shell'in gösterdiği native edit menü (touch'ta selection callout) `interaction.pointer.context`'in ve touch long-press'in built-in'idir ve `prevent` onu iptal eder; başka her menüyü tasarım kurar ([06-behavior](../06-behavior.md)).
6. Effectively disabled ya da effectively görünmez bir thing'de hiçbir convention çalışmaz ([01-geometry-layout](01-geometry-layout.md)).

---

## 17. Panel satırları

Bu bölüm panelin bütün satırlarını tanımlar. Desen App, tek değer seçimlerini `value-controls` ile açılabilir bir listede sunar; serbest literal'ler, key'ler (`("Enter")` gibi) ve tek seçimle kurulamayan değerler metin girdisinde kalır. Bu metin girdileri henüz dili gösterir; ileride karmaşık değerler de §15'in kurucularıyla seçilerek kurulabilir ([agent.md](../../agent.md), madde 10).

Desen App’in kendi tasarımı bu satırları ana parent accordion’larında sunar ([08](../08-document-editor.md) §8.9). Kapalı bir grup satırlarını kaldırmaz; açılınca aynı girişlere erişilir. Satırların kapsamı ve grup içi sırası aşağıdaki kurallardır.

1. `data.schema`'dan kurulan bir panel, seçili thing'in her key'i için bir satır gösterir. Her satır bir etiket ve tek bir değer girdisidir.
2. **Sabit satırlar.** Leaf'lerin, mode group'ların, alias'ların, shorthand'li ve composite group'ların, declaration key'lerinin, `structure.each`'in ve argümansız durabilen her handler'ın, yani `key`'i `none` olan ve `arguments`'ında `required` bir argument'ı olmayan handler'ın (`interaction.pointer.click`, `interaction.keyboard.key`, `lifecycle.mount`), birer sabit satırı vardır. Bir instance, template'inin her parameter'ı için bir argument satırı gösterir.
3. **Key satırları.** Keyed her path'in ayrıca bir sabit key satırı vardır. Keyed path'ler `key`'i `none` olmayan handler'lar ve filter argument'ı olan ontology event'leridir (§15.6); required filter argument'ı olmayan bir event'in sabit satırı da vardır. Etiketi path ve key biçimidir; girdisi sadece key kısmını alır: `("Enter")`, `.press`, `.list.interaction.pointer.press`, `($count > 9)`, `($generation)`.
   1. Key satırının commit'i path ile girdiye `parse-key` uygular ([01-syntax](../01-syntax.md)). Bir parse hatası, key kısmı path'in key biçimi gibi (`.` ya da `(` ile) başlamayan bir girdi, ya da thing'in bir üyesinde veya bekleyen satırında zaten bulunan bir key (D0106) key satırının altında gösterilir ve hiçbir şey yaratılmaz. Boş girdi hiçbir şey yaratmaz.
   2. Aksi halde editor bir **bekleyen satır** yaratır. Belgeye yazılmaz; canonical key metniyle etiketlidir ve boş bir değer girdisi vardır. Key satırının girdisi temizlenir.
   3. Üye ancak bekleyen satırın değeri boş ya da `none` olmayan bir değer commit ettiğinde yazılır. Seçim thing'den ayrılınca bekleyen satır düşer.
   4. Keyed bir path'in var olan bir üyesi canonical key'iyle etiketli sıradan bir satırdır. Key'i düzenlenemez: argument'larını değiştirmek o satırı temizleyip yeni key'i key satırından eklemektir.
4. **Değerler ve template katmanı.** Bir değerin commit'i ve instance satırında template katmanının gösterilmesi [08-document-editor](../08-document-editor.md) §8.9 madde 3–4'tedir. Bir instance satırı template'in değerine eşit olsa bile override olarak kalır; editor onu kendiliğinden silmez (§6.2).
5. **Desen App.** Desen App'in paneli bu bölümün bütün satırlarını gösterir: sabit satırlar, argument satırları, key satırları ve bekleyen satırlar. Panelin başındaki ad satırı ve hangi satırların salt okunur olduğu [sürüm 1](../../../apps/desen-app/docs/version-1.md)'nin kararıdır.

---

## 18. `data.schema.language`

`self.data.schema.language` dilin kendisini data olarak verir. Type'ı `list<LanguageNode>`'dır ([04-state-logic-data](04-state-logic-data.md)); her kayıt `kind`'ına göre bir şeyi anlatır.

```
LanguageNode = { name: text, kind: node | op | type | construct | word,
                 fields: map<text>, text: text?, path: path?, values: list<any>, since: text }
```

| `kind` | `name` | Diğer alanlar |
|---|---|---|
| `node` | belge modelinin bir node type'ı ([08-document-editor](../08-document-editor.md)) | `fields`: alan adı → type metni |
| `op` | belgenin bir op'u: ifade, pattern, type, action ya da declaration op'u | `fields`; `text`: metin biçimi; `path`: gerçekleştirdiği ontology path'i |
| `type` | bir built-in type adı ya da bir `desen::` engine type'ı ([05-expressions-types-functions](../05-expressions-types-functions.md)) | `fields`: record alanları; `text`: record olmayan bir type'ın tanımı |
| `construct` | construct → path tablosunun bir yazımı ([01-syntax](../01-syntax.md)) | `text`: belgedeki yeri; `path` |
| `word` | `actions`, `action-symbols`, `key-directed`, `reserved` ya da `connectors` | `values`: kelimeler |

- `actions`: parser'ın 27 action kelimesi, `set let toggle increment add remove show hide focus scroll navigate open copy invoke cancel reload emit undo redo clear-history group-history if each after every debounce throttle`.
- `action-symbols`: `prevent`, `stop`, `close`.
- `key-directed`: değer biçimi key'e göre okunan üç key, `data.binding`, `events.custom`, `structure.each`.
- `reserved` ve `connectors`: [01-syntax](../01-syntax.md)'in listeleri.
- Uygulanmayan alan boştur: `{}`, `none` ya da `[]`. Her kaydın `since`'i vardır.
- [01-syntax](../01-syntax.md)'in construct tablosundaki `data.schema.language.*` path'leri bu değerin içindeki kayıtları adlandırır; `data.schema` entry'si değildirler.

Bu kayıtlar ve `SchemaEntry` birlikte editor'ün panellerinin ve agent'ın seçeneklerinin tek kaynağıdır. `data.schema.diagnostics` diagnostic registry'sini yayımlar ([10-diagnostics](../10-diagnostics.md)).

---

## 19. Schema lint

Engine kurulurken `data.schema` üzerinde bir lint çalışır. Bir ihlal engine'in kurulmasını durdurur; package diagnostic'i değildir.

1. **Adlar.** Her path segment'i bir NAME'dir. Her symbol üyesi (her type'ta, `alternatives`'te, `value` entry'lerinde, `SchemaEntry`'nin ve `data.schema.language`'ın kendi enumeration'larında) küçük bir ASCII harfle başlar ve ifadede ayrılmış bir kelime, bir built-in type adı, `bind` ya da `_` değildir ([01-syntax](../01-syntax.md)). Hiçbir enumeration `none` içermez. Engine type'ları büyük harfle başlayan `desen::` adlarıdır.
2. **Ağaç.** Path'ler tektir; leaf'lerin çocuğu yoktur; her alternative'in bir entry'si vardır ve alternative'ler mode group type'ının üyeleridir; `order` kardeşler arasında tektir.
3. **Major içinde değişmezlik.** Bir önceki engine minor'ının schema'sına göre hiçbir entry silinmez; sırası, class'ı, type'ı, default'u, `static`'i, `bind`'ı ve `range`'i değişmez. Yeni entry'ler kardeşlerinin sonuna eklenir ve `since`'leri yeni minor'dır.
4. **Sütunlar class'a uyar** (§2, §3.2); uygulanmayan sütun boş değerindedir.
5. **`none` kuralı** (§6.1): optional type ⇔ default `none`. Default type'ın bir sabitidir ve `range`'in içindedir. Tek istisna, argument'ına düşen parametreli readout'un `default: none`'ıdır (§10 madde 5).
6. **Shorthand ve composite.** Shorthand type'ı record değildir; her covered leaf onu kabul eder; bir alias'ın `covers`'ı parent'ının kardeş leaf'leridir. `composite`'in elemanları çocuk segment'lerdir ve her biri leaf, shorthand'li group ya da alias'tır.
7. **Listeler.** `activators` leaf path'leridir. Bind leaf'ler tam olarak §9.1'in listesi, static leaf'ler tam olarak §12'nin listesidir; ikisi de `animatable: false`'tur.
8. **Handler'lar ve convention'lar.** `key` §15.6'nın biçimlerinden biridir; `arguments`'ta required olmayan her argument'ın `default`'u type'ının bir sabitidir, required olanınki `none`'dır; `bubbles` ve `activation` her event'te yazılıdır; `conventions`'daki her kimlik §16'nın kataloğundadır.
9. **Options.** Facet §15.2'ye göre parse edilir; her biçim entry'nin type'ına uyar; `token ±T`'nin T'si `number` ya da `length`'tir; bir satırla atanabilen her entry'nin facet'i en az bir sabit ya da token seçeneği ya da `lvalue` üretebilir; static bir entry'nin facet'inde `lvalue` yoktur ve `token` sadece `structure.example`'ın alanlarında bulunur; §14 madde 4'teki her entry `tokens: true`'dur. Lint hiçbir satırdan literal default değer istemez (§15.4). `enum a, b` biçiminin üyeleri symbol üyeleridir (madde 1); bir type `enum of T` ile yazılır.
10. **Sürüm.** `since` engine'in sürümünü geçmez. Language 1'in satırları `"1.0"`'dır.

Reserved-word kuralına uyan yazımlar; satırlar sadece sağ sütundakileri kullanır:

| Olmayan yazım | Yazım | Yer |
|---|---|---|
| `none` | `off` | `content.text.wrapping` |
| `none` | `natural` | `content.image.fit` |
| `none` | `instant` | `navigation.transition` |
| `none` | `unbounded` | `scroll.pan.bounds` |
| `none` | `skip` | `interaction.focus.focus-scope.restore` |
| `none` | `hidden` | `Cursor` |
| `text`, `vertical-text` | `i-beam`, `vertical-i-beam` | `Cursor` |
| `list` | `item-list` | `accessibility.role` |
| `text`, `number` | `default`, `numeric` | `input.keyboard-type` |
| `text` | `plain-text` | droppable ve clipboard formatları |
| `time` | `clock` | `motion.timeline` |
| `color` | `hue-saturation` | `Blend` |
| `path`, `text`, `image` | `curve`, `label`, `picture` | `Shape.kind` |
| `none` üyesi | `(line \| multiline)?` | `input.type` |
| `symbol` | `value` | `SchemaEntry.class` |
| `none` üyesi | `no` | `SchemaEntry.runtime` |
