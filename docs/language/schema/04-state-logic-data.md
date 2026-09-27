# data.schema: state, logic, events, actions, data, network and navigation

Bu dosya ontology'nin 11 STATE, 12 LOGIC, 13 EVENTS, 14 ACTIONS, 15 DATA, 16 NETWORK / EXTERNAL ve 17 NAVIGATION alanlarının bütün `data.schema` satırlarını ve bu satırlara ait kuralları verir. Construct, declaration ve handler satırları kuralın sahibi olan dil bölümüne bağlanır; leaf, readout ve bu alanlara ait event'lerin kuralları burada, entry modeli [00-model][S00]'dedir.

## Okuma

- Her ontology kategorisi bir tablodur. Satırlar ontology sırasıyla yazılır ([thing-ontology.md][ontology]); bu sıra satırların `order`'ı ve dolayısıyla canonical property sırasıdır ([00-model][S00] §5). Ontology'nin listelemediği kayıtların yeri de bu tablolardaki sıradır: `logic.each` `logic.throttle`'dan, `navigation.current` `navigation.destination`'dan sonra gelir; `logic.functions`'ın grupları ontology'deki yedi grup, ardından `data` ve `document`'tir. Bütün satırların `since` değeri `"1.0"`'dır.
- Bu alanlarda bind leaf, animatable leaf ve layout readout'u yoktur: her leaf'in `bind`'ı `no`'dur ve her leaf `no-anim`'dir, yani `animatable`'ı `false`'tur. Etiket tablolarda ayrıca yazılmaz ([00-model][S00] §1). Tek static leaf `navigation.route`'tur; `runtime`'ı `effective` olan tek leaf `state.mode`'dur; activator'ı olan tek group `data.pagination`'dır.
- `—`, sütunun o class'a uygulanmadığını gösterir; kayıtta o alan `none`'dır. Handler ve declaration kayıtlarının `default`'u `none`'dır: satır yoksa hiçbir şey yoktur.
- Her handler'ın değer type'ı `action | list<action>`'dır. Her declaration'ın değer type'ı `declarations`'dır, `events.custom`'ınki `event-declarations`'dır.
- Notes etiketleri [00-model][S00] §1'de, options notasyonu §15.2'de tanımlıdır.
- Tablolardaki büyük harfli type adları `desen::` namespace'indedir (`Error`, `Easing`, `Point`, `SchemaEntry`, `LanguageNode`); tanımları [05-expressions-types-functions][L05] ve [00-model][S00]'dadır.
- `→ [L06]` gibi bağlantılar dil bölümlerine (`L` + bölüm numarası), `[S03]` gibileri diğer schema dosyalarına gider. Kodlar numarayla anılır; anlamları [10-diagnostics][L10]'dadır.
- Satırlar ölçek adı yazmaz; uzunluk ve süre seçenekleri `token T` ile package'ın type'ı uyan token'larıdır ([00-model][S00] §15.2, §15.4). Options'taki `steps …` literal'leri (`logic.after` ve onu izleyen timer'lar, `navigation.transition.duration`) geçici yer tutuculardır, normatif default değildir. Token'sız bir package'a sunulacak default değerler tek açık sorudur ve [00-model][S00] §15.4'tedir.

---

## 11 STATE

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `state` | group | — | — | — | Domain: thing'in kendi değerleri, package dışında sahip olunan değerler ve değerlerin nasıl tutulduğu. Shorthand'i yok. |
| `state.local` | declaration | `declarations` | — | `entries`: `name`; type kurucusundan type ([L08] §8.5; bir contract üyesinin ya da system request'in sonucunun handle'ı tek bir seçenektir); entry'nin type'ına göre default | syntax: `$n [: T] [= e]`. Thing'in state cell'leri. Entry biçimi, type'ın ne zaman yazılmayabileceği, mount anındaki default ve scope → [L04]. Bir instance'ta entry'ler host tarafındaki cell'leri adlandırır → [L03]. Başka bir thing onları sadece `@x.$n` ile okur → [L05]. |
| `state.derived` | declaration | `declarations` | — | `entries`: `name`; değer ifadesi | syntax: `$n [: T] = e`. Başka değerlerden hesaplanan bir değer; hiç yazılmaz (D2706) → [L04]. Tembellik ve yeniden hesaplama → [L07]. |
| `state.external` | construct | — | — | — | syntax: bir `data.binding` entry'sinin bağladığı bir contract `data` üyesi; `$n.value` ile okunur. Package dışında sahip olunan state → [L04]. |
| `state.binding` | construct | — | — | — | syntax: `bind T` parameter type'ı → [L03]; bir bind leaf'e verilen lvalue → [S00]. İki yönlü bağlama. |
| `state.default` | construct | — | — | — | syntax: `state.local` entry'lerinde `= e` → [L04] ve `structure.parameters` entry'lerinde → [L03]; her schema entry'sinin `default`'u → [S00]. Başlangıç ve fallback değerleri. |
| `state.persistence` | declaration | `declarations` | — | `entries`: `refs states` (thing'in `state.local` entry'leri); `key`: state'in adı, package bu adı zaten kullanıyorsa en küçük boş `-2`, `-3` … son ekiyle | syntax: `$n key "k"`. Aynı thing'in bir local state'ini cihazda tutar. Sadece screen dosyalarında (D3007); entry kontrolleri D3102, D3103. Adresler, kodlama, okuma, yazma ve kota → [L04]. |
| `state.synchronization` | construct | — | — | — | syntax: lvalue'su bir `data.binding` source'unun `.value`'sunda başlayan her yazma: `set`, `add`, `remove`, `toggle`, `increment` ve key rename'leri. Optimistic data → [L04]. |
| `state.history` | declaration | `declarations` | — | `entries`: `refs states` (thing'in `state.local` entry'leri) | syntax: `$n`. Aynı thing'in listelenen state'leri için tek bir undo stack'i (D3101). Adımlar, birleştirme, sınırlar ve yaşam süresi → [L04]. Entry aşağıdaki dört satırın da parent'ıdır. conventions C19: geri alma tuşları (Kural B1). |
| `state.history.undo` | construct | — | — | `operands`: `refs states` (kapsamdaki bir `state.history` bloğunda listelenen state'ler) | syntax: `undo $n` action'ı; `op undo`. Hiçbir blokta olmayan bir state: D3112 → [L04]. |
| `state.history.redo` | construct | — | — | `operands`: `undo`'daki gibi | syntax: `redo $n` action'ı; `op redo` → [L04]. |
| `state.history.can-undo` | readout | `boolean` | `false` | `read` | Thing'in kendi `state.history` bloğunun geri alınacak bir adımı varken true; bloğu olmayan bir thing'de false. Sahibi üzerinden okunur: `@canvas.state.history.can-undo`. |
| `state.history.can-redo` | readout | `boolean` | `false` | `read` | Thing'in kendi `state.history` bloğunun ileri alınacak bir adımı varken true. |
| `state.variables` | construct | — | — | — | syntax: `variables/*.dsn`'in collection'ları → [L02]; `var(c.e)` ifadesi → [L05]. Design variable'lar (token'lar); saklama ve mode'a göre çözümleme → [L04]; model → [tokens.md][tokens]. Diğer satırlara `token T` seçenekleri olarak ulaşırlar. |
| `state.mode` | leaf | `map<symbol>` | `{}` | `modes` | `eff`. Thing'in subtree'si için mode seçer: `{ scheme: dark, locale: tr }`. Effective değer: thing'de effective bir mode'u olan her axis, o mode'la; mode'u olmayan axis yer almaz. Bildirilmiş hiçbir axis'i adlandırmayan bir key: D2207. Axis'in bildirmediği literal bir mode: D2208. Effective mode, layer mirası ve fallback → [L04]. |

---

## 12 LOGIC

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `logic` | group | — | — | — | Domain: trigger'lar, koşullar, operatörler, local'ler, timer'lar ve function kütüphanesi. Shorthand'i yok. |
| `logic.when` | handler | `action \| list<action>` | — | `key`: yükselen kenar için kapsamdaki boolean ve optional state'ler, derived state'ler, parameter'lar ve readout'lar ile değillenmişleri; `changes` ile bunlardan herhangi bir değer; diğer her koşul ifade kurucusuyla | `key (<condition>[, changes])`. Reaktif bir trigger: koşul true olduğunda (`T?` bir koşulda: var olduğunda) ya da `changes` ile değerinin commit edilen her değişiminden sonra çalışır. payload: `changes` ile `{ value: T, previous: T }`, yoksa none (D2309). Koşul `event` okuyamaz. `stop`, `prevent`: D3701, D3702. Anlam → [L06]; round'lar ve sıra → [L07]. |
| `logic.if` | construct | — | — | `operands`: test (bir boolean ya da presence test); `then` ve `else`: bir action slot'unda `actions`, başka yerde değerler; bir property satırının dallarında ve optional bir konumda `none` dahil ([00-model][S00] §15.3) | syntax: `if c then a [else b]` action'ı (`op if`) ve `c ? a : b` ifadesi (`op cond`). Test'ler ve daraltma → [L05]; action → [L06]. |
| `logic.else` | construct | — | — | `operands`: `logic.if`'in bir parçası olarak, ve `??`'nin iki tarafı | syntax: `else`, `? :`'nin `:`'sı ve `a ?? b`; fallback dalı → [L05], [L06]. |
| `logic.match` | construct | — | — | `operands`: konu, ya da guard match için yok; konunun type'ından pattern'ler (üyeleri ve literal'leri, sonra `_`); kol değerleri: bir action slot'unda `actions`, başka yerde değerler; `none` `logic.if`'teki gibi | syntax: konulu, tuple ve guard biçimlerinde `match` ifadesi ve bir action slot'unda `match`; `op match` → [L05], [L06]. |
| `logic.compare` | construct | — | — | `operands`: `enum ==, !=, <, <=, >, >=, in, not in`, sonra iki taraf | Karşılaştırma ve üyelik; `op binary` → [L05]. |
| `logic.and` | construct | — | — | `operands`: iki boolean ya da presence test | Mantıksal ve; `op binary` → [L05]. |
| `logic.or` | construct | — | — | `operands`: `and`'deki gibi | Mantıksal veya; `op binary` → [L05]. |
| `logic.not` | construct | — | — | `operands`: bir boolean | Değilleme ve `not in`'in `not`'u; `op unary` → [L05]. |
| `logic.calculate` | construct | — | — | `operands`: `enum +, -, *, /` ya da tekli `-`, sonra kabul edilen kind'lardan operand'lar | Aritmetik; `op binary`, `op unary` → [L05]. |
| `logic.derive` | construct | — | — | `operands`: local'in `name`'i; değeri, ya da `invoke`, `after`, `every` | syntax: `let $x = v` action'ı (`op let`) → [L06]; `state.derived`'in entry'leri → [L04]. |
| `logic.validate` | construct | — | — | — | Kendi sözdizimi yok. Validation, `input.validation.error`'a verilen bir `text?` ifadesidir ([S03]): `parse($email, email) == none ? "Enter an e-mail address" : none`. |
| `logic.after` | construct | — | — | `operands`: gecikme, `steps 0ms, 100ms, 150ms, 200ms, 300ms, 500ms, 1s, 2s, 5s` ya da `token duration`; gövde, `actions` | syntax: `after d do a` action'ı; `op after`. `set` ya da `let`'in bütün sağ tarafı olarak bir `handle<none>` verir → [L06]. Gecikmenin `steps`'i geçicidir. |
| `logic.every` | construct | — | — | `operands`: `after`'daki gibi | syntax: `every d do a` action'ı; `op every`. `after` gibi bir `handle<none>` verir → [L06]. |
| `logic.debounce` | construct | — | — | `operands`: `after`'daki gibi | syntax: `debounce d do a` action'ı; `op debounce` → [L06]. |
| `logic.throttle` | construct | — | — | `operands`: `after`'daki gibi | syntax: `throttle d do a` action'ı; `op throttle` → [L06]. |
| `logic.each` | construct | — | — | `operands`: source (kapsamdaki list'ler ve map'ler); alias'ların `name`'i; gövde, `actions` | syntax: `each s as $x[, $i] do a` action'ı; `op each` → [L06]. |
| `logic.functions` | group | — | — | — | Standart function kütüphanesi. Dizin aşağıda. |

### Functions

`logic.functions` standart function kütüphanesinin dizinidir. Her function bir `function` kaydıdır ve path'i `logic.functions.<group>.<name>`'dir. Kısa adıyla çağrılır; property satırında yer almaz ve değer olarak okunmaz (D2104). Kaydın `type`'ı overload imzalarını deneme sırasıyla tutar. İmzalar, argument ve lambda kuralları, saflık, reaktif konumlar ve adım maliyetleri [05-expressions-types-functions][L05]'tedir; `document` grubunun anlamı [08-document-editor][L08]'dedir. `env` etiketi function'ın formatlama locale'ini, saat dilimini ya da platformu okuduğunu gösterir; bir overload'u böyle olan kaydın `env`'i true'dur.

**Sembol üyeleri.** Function parametrelerindeki ve sonuç type'larındaki symbol union'ları da schema lint'inden geçer: built-in bir type adı ya da ifadede ayrılmış bir kelime üye olamaz ([01-syntax][L01] §4.3). Bu yüzden `parse`'ın biçimleri `numeric`, `hex-color` ve `symbol-name`; `format-time`'ın saat biçimi `time-of-day`; `highlight`'ın sayı run'ı `numeric`; `desen::Block`'un liste bloğu `item-list`'tir.

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `logic.functions.math` | group | — | — | — | Sayılar ve birimler. |
| `logic.functions.math.abs` | function | → [L05] | — | `call` | Mutlak değer. |
| `logic.functions.math.floor` | function | → [L05] | — | `call` | Aşağı yuvarlar; tam birime ya da bir adıma. |
| `logic.functions.math.ceil` | function | → [L05] | — | `call` | Yukarı yuvarlar; tam birime ya da bir adıma. |
| `logic.functions.math.round` | function | → [L05] | — | `call` | En yakına yuvarlar; yarımlar sıfırdan uzağa. |
| `logic.functions.math.min` | function | → [L05] | — | `call` | Argument'larının ya da bir list'in en küçüğü. |
| `logic.functions.math.max` | function | → [L05] | — | `call` | Argument'larının ya da bir list'in en büyüğü. |
| `logic.functions.math.clamp` | function | → [L05] | — | `call` | Bir değeri bir aralığa sınırlar. |
| `logic.functions.math.mod` | function | → [L05] | — | `call` | Aşağı yuvarlanan bölmenin kalanı (floored). |
| `logic.functions.math.sqrt` | function | → [L05] | — | `call` | Karekök. |
| `logic.functions.math.pow` | function | → [L05] | — | `call` | Üs. |
| `logic.functions.math.sin` | function | → [L05] | — | `call` | Bir açının sinüsü. |
| `logic.functions.math.cos` | function | → [L05] | — | `call` | Bir açının kosinüsü. |
| `logic.functions.math.atan2` | function | → [L05] | — | `call` | Bir vektörün açısı. |
| `logic.functions.geometry` | group | — | — | — | Noktalar ve dikdörtgenler. |
| `logic.functions.geometry.point` | function | → [L05] | — | `call` | Bir `Point` kurar. |
| `logic.functions.geometry.rect` | function | → [L05] | — | `call` | Sayılardan ya da iki köşeden bir `Rect` kurar. |
| `logic.functions.geometry.intersects` | function | → [L05] | — | `call` | İki dikdörtgenin ortak bir noktası olup olmadığı. |
| `logic.functions.geometry.inside` | function | → [L05] | — | `call` | Bir noktanın ya da dikdörtgenin bir dikdörtgenin içinde olup olmadığı. |
| `logic.functions.geometry.intersection` | function | → [L05] | — | `call` | İki dikdörtgenin ortak kısmı. |
| `logic.functions.geometry.union` | function | → [L05] | — | `call` | Verilenleri içeren en küçük dikdörtgen. |
| `logic.functions.text` | group | — | — | — | Metin. |
| `logic.functions.text.trim` | function | → [L05] | — | `call` | Çevreleyen boşlukları siler. |
| `logic.functions.text.lower` | function | → [L05] | — | `call` | Küçük harf eşlemesi. |
| `logic.functions.text.upper` | function | → [L05] | — | `call` | Büyük harf eşlemesi. |
| `logic.functions.text.starts-with` | function | → [L05] | — | `call` | Önek testi. |
| `logic.functions.text.ends-with` | function | → [L05] | — | `call` | Sonek testi. |
| `logic.functions.text.contains` | function | → [L05] | — | `call` | Alt metin testi. |
| `logic.functions.text.split` | function | → [L05] | — | `call` | Bir ayırıcıdan böler. |
| `logic.functions.text.join` | function | → [L05] | — | `call` | Bir ayırıcıyla birleştirir. |
| `logic.functions.text.replace` | function | → [L05] | — | `call` | Bir parçanın her geçişini değiştirir. |
| `logic.functions.text.fill` | function | → [L05] | — | `call` | `[name]` yer tutucularını bir map'ten doldurur; yerelleştirilmiş metinler için kullanılır. |
| `logic.functions.text.format-number` | function | → [L05] | — | `call`; `style`: `enum decimal, percent, compact` | `env`. Yerelleştirilmiş bir sayı metni. |
| `logic.functions.text.format-shortcut` | function | → [L05] | — | `call` | `env`. Bir chord, platformun yazdığı gibi. |
| `logic.functions.text.format-json` | function | → [L05] | — | `call` | Bir değer, kompakt JSON metni olarak. |
| `logic.functions.text.parse` | function | → [L05] | — | `call`; `format` (`lit`): `enum markdown, numeric, email, url, hex-color, symbol-name, json` | `env`. Yapılı metin okur. `markdown` sonucunda bir list bloğu `type: item-list`'tir. |
| `logic.functions.text.highlight` | function | → [L05] | — | `call`; `language`: [L05]'te listelenen diller | Syntax-highlight run'ları. Bir sayı token'ının run kind'ı `numeric`'tir. |
| `logic.functions.collection` | group | — | — | — | List'ler ve map'ler. |
| `logic.functions.collection.count` | function | → [L05] | — | `call` | Eleman, entry ya da grapheme sayısı, ya da eşleşen elemanların sayısı. |
| `logic.functions.collection.first` | function | → [L05] | — | `call` | İlk eleman. |
| `logic.functions.collection.last` | function | → [L05] | — | `call` | Son eleman. |
| `logic.functions.collection.find` | function | → [L05] | — | `call` | Eşleşen ilk eleman. |
| `logic.functions.collection.find-index` | function | → [L05] | — | `call` | Eşleşen ilk elemanın indeksi. |
| `logic.functions.collection.index-of` | function | → [L05] | — | `call` | Bir değerin ya da bir metin parçasının indeksi. |
| `logic.functions.collection.filter` | function | → [L05] | — | `call` | Eşleşen elemanlar. |
| `logic.functions.collection.map` | function | → [L05] | — | `call` | Her eleman dönüştürülmüş. |
| `logic.functions.collection.all` | function | → [L05] | — | `call` | Her elemanın eşleşip eşleşmediği. |
| `logic.functions.collection.some` | function | → [L05] | — | `call` | Bir elemanın eşleşip eşleşmediği. |
| `logic.functions.collection.sort` | function | → [L05] | — | `call`; `order`: `enum ascending, descending` | Değere ya da key'e göre stabil sıralama. |
| `logic.functions.collection.reverse` | function | → [L05] | — | `call` | Elemanlar ters sırada. |
| `logic.functions.collection.slice` | function | → [L05] | — | `call` | Bir list'in ya da metnin bir parçası. |
| `logic.functions.collection.concat` | function | → [L05] | — | `call` | Sırayla birleştirilmiş list'ler. |
| `logic.functions.collection.flatten` | function | → [L05] | — | `call` | İç içeliğin bir düzeyi kaldırılmış. |
| `logic.functions.collection.compact` | function | → [L05] | — | `call` | `none` elemanlar kaldırılmış. |
| `logic.functions.collection.unique` | function | → [L05] | — | `call` | Her ayrı değerin ya da key'in ilk elemanı. |
| `logic.functions.collection.group-by` | function | → [L05] | — | `call` | Key'e göre gruplanmış elemanlar. |
| `logic.functions.collection.sum` | function | → [L05] | — | `call` | Elemanların ya da her birinin bir key'inin toplamı. |
| `logic.functions.collection.keys` | function | → [L05] | — | `call` | Bir map'in key'leri. |
| `logic.functions.collection.values` | function | → [L05] | — | `call` | Bir map'in değerleri. |
| `logic.functions.collection.entries` | function | → [L05] | — | `call` | Bir map'in entry'leri, `{ key, value }` record'ları olarak. |
| `logic.functions.collection.to-map` | function | → [L05] | — | `call` | Bir list'ten key'e göre kurulan bir map. |
| `logic.functions.collection.range` | function | → [L05] | — | `call` | Bir sayı list'i. |
| `logic.functions.color` | group | — | — | — | Renkler. |
| `logic.functions.color.mix` | function | → [L05] | — | `call` | İki rengi ara değerler. |
| `logic.functions.color.alpha` | function | → [L05] | — | `call` | Alpha'yı değiştirir. |
| `logic.functions.color.rgb` | function | → [L05] | — | `call` | Kanallardan bir renk. |
| `logic.functions.color.hsl` | function | → [L05] | — | `call` | Hue, saturation ve lightness'tan bir renk. |
| `logic.functions.color.rgb-parts` | function | → [L05] | — | `call` | Bir rengin kanalları. |
| `logic.functions.color.hsl-parts` | function | → [L05] | — | `call` | Bir rengin hue, saturation ve lightness'ı. |
| `logic.functions.color.contrast` | function | → [L05] | — | `call` | İki rengin kontrast oranı. |
| `logic.functions.time` | group | — | — | — | Zaman. |
| `logic.functions.time.now` | function | → [L05] | — | `call`; reaktif bir konumda sadece adımlı biçim | Task'ın enjekte edilen saati. Reaktif bir konumda adımsız: D2508. |
| `logic.functions.time.time` | function | → [L05] | — | `call` | ISO bir tarihi ya da tarih-saati parse eder. |
| `logic.functions.time.add-time` | function | → [L05] | — | `call` | Bir süre kadar kaydırılmış bir zaman. |
| `logic.functions.time.diff` | function | → [L05] | — | `call` | İki zaman arasındaki süre. |
| `logic.functions.time.time-parts` | function | → [L05] | — | `call`; `zone`: `enum local, utc` | `env`. Bir zamanın takvim parçaları. |
| `logic.functions.time.make-time` | function | → [L05] | — | `call`; `zone`: `enum local, utc` | `env`. Takvim parçalarından bir zaman. |
| `logic.functions.time.relative-day` | function | → [L05] | — | `call` | `env`. Yerelleştirilmiş "bugün", "dün", bir haftanın günü ya da bir tarih. |
| `logic.functions.time.format-time` | function | → [L05] | — | `call`; `style`: `enum date, short-date, time-of-day, date-time, weekday, weekday-short, month-year` | `env`. Yerelleştirilmiş bir tarih ya da saat metni. |
| `logic.functions.time.format-relative` | function | → [L05] | — | `call` | `env`. Yerelleştirilmiş göreli bir zaman, "5 dk önce" gibi. |
| `logic.functions.identity` | group | — | — | — | Kimlikler. |
| `logic.functions.identity.uid` | function | → [L05] | — | `call`; reaktif bir konumda hiç sunulmaz | Enjekte edilen seed'den yeni bir id. Reaktif bir konumda: D2508. |
| `logic.functions.data` | group | — | — | — | İç içe data'da (`data.path`) ve ağaçlarda (`data.tree`) okuma ve yazma. |
| `logic.functions.data.get` | function | → [L05] | — | `call` | Bir `datapath`'teki değer. |
| `logic.functions.data.put` | function | → [L05] | — | `call` | Bir path'teki değeri değiştirilmiş bir kopya. |
| `logic.functions.data.merge` | function | → [L05] | — | `call` | Bir path'te alanları birleştirilmiş bir kopya. |
| `logic.functions.data.delete-at` | function | → [L05] | — | `call` | Bir elemanı ya da key'i kaldırılmış bir kopya. |
| `logic.functions.data.tree-find` | function | → [L05] | — | `call` | Eşleşen ilk descendant. |
| `logic.functions.data.tree-path` | function | → [L05] | — | `call` | Eşleşen ilk descendant'ın path'i. |
| `logic.functions.data.tree-flatten` | function | → [L05] | — | `call` | Her descendant, pre-order'da. |
| `logic.functions.data.tree-entries` | function | → [L05] | — | `call` | Derinliği ve path'iyle her descendant. |
| `logic.functions.data.tree-map` | function | → [L05] | — | `call` | Her descendant dönüştürülmüş. |
| `logic.functions.data.tree-filter` | function | → [L05] | — | `call` | Eşleşmeyen descendant'lar kaldırılmış. |
| `logic.functions.data.tree-insert` | function | → [L05] | — | `call` | Bir ağaca eklenmiş bir node. |
| `logic.functions.document` | group | — | — | — | Package belgeleri. Editor bunları kullanır; metni hiçbir zaman kod olarak çalıştırmazlar → [L08]. |
| `logic.functions.document.parse-package` | function | → [L05] | — | `call` | Package dosyalarını bir belgeye parse eder. |
| `logic.functions.document.format-package` | function | → [L05] | — | `call` | Bir belgenin canonical dosyaları ve line map'i. |
| `logic.functions.document.check` | function | → [L05] | — | `call` | Her publish kontrolü ve gereken engine. |
| `logic.functions.document.expand` | function | → [L05] | — | `call` | Bir root'un canvas ağacı. |
| `logic.functions.document.parse-expr` | function | → [L05] | — | `call` | Tek bir ifadeyi parse eder. |
| `logic.functions.document.format-expr` | function | → [L05] | — | `call` | Tek bir ifadeyi yazar. |
| `logic.functions.document.expr` | function | → [L05] | — | `call` | Tek bir ifade node'u kurar. |
| `logic.functions.document.parse-value` | function | → [L05] | — | `call` | Tek bir üye değerini, verilen key'li bir satırın okuyacağı gibi parse eder. |
| `logic.functions.document.format-value` | function | → [L05] | — | `call` | Verilen bir key için tek bir üye değerini yazar. |
| `logic.functions.document.parse-key` | function | → [L05] | — | `call` | Bir key'i canonical key metnine parse eder. |
| `logic.functions.document.check-value` | function | → [L05] | — | `call` | Bir key için bir üye değerini parse eder ve package olmadan key'in type'ına karşı kontrol eder. |

---

## 13 EVENTS

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `events` | group | — | — | — | Domain: event'leri işlemek, emit etmek ve bildirmek. Bir ontology event'i kendi path'iyle key olarak işlenir (`interaction.pointer.click: …`); bu domain custom event'lerin, capture phase'inin ve başka thing'leri dinlemenin key'lerini tutar. Shorthand'i yok. |
| `events.on` | handler | `action \| list<action>` | — | `key`: `refs custom-events` (satırın site'ında çözülenler) | `key .<custom-event>`. Thing'de ve bubble ederken geçtiği yerde bir custom event'i işler. payload: bildirilen record, ya da none (D2309). bubbles yes; builtins —; activation inherit. Çözümleme: D1601, D1602 → [L06]. |
| `events.emit` | construct | — | — | `operands`: `refs custom-events` (thing'de, bir instance'ta template'inin interface event'leri, ya da dosyasındaki lexical bir ancestor'ında bildirilenler); payload record'u, alan alan, bildirilen type'tan | syntax: `emit N [record]` action'ı; `op emit`. D1603 → [L06]. |
| `events.listen` | handler | `action \| list<action>` | — | `key`: satırın site'ının adlandırabildiği `things`, sonra o thing'in filter argument'larıyla custom ve ontology event'leri | `key .<thing>.<event>`. Event dinlenen thing'de dispatch edildiğinde, o thing'in kendi key'lerinden hemen sonra çalışır: bubble phase'inde, ya da bubble etmeyen bir event'in target'ında. payload, bubbles, builtins, activation: event'inkiler. Dışarıdan tekrarlanan bir thing'in içine: D1003 → [L06]. |
| `events.propagate` | construct | — | — | — | syntax: bir action slot'unda `stop` symbol'ü. Propagation'ı o anki thing'den sonra bitirir; D3701 → [L06]. |
| `events.capture` | handler | `action \| list<action>` | — | `key`: kapsamdaki `refs custom-events` ve bubble eden ontology event'leri | `key .<event>`. Değeri capture phase'inde çalıştırır. payload, builtins, activation: event'inkiler. Bubble etmeyen bir event: D3703 → [L06]. |
| `events.prevent` | construct | — | — | — | syntax: bir action slot'unda `prevent` symbol'ü. O anki event'in built-in davranışlarını iptal eder; D3702 → [L06]. |
| `events.custom` | declaration | `event-declarations` | — | `entries`: `name`; record type kurucusundan payload | syntax: `[n, n: RecordType]`. Custom event'leri bildirir; bir template root'unda template'in interface'idir. Bir instance'ta: D3008. Record olmayan bir payload: D3601 → [L06], [L03]. |

---

## 14 ACTIONS

Action'lar handler, trigger ve handle satırlarının değeridir; action slot'ları ve sıra [06-behavior][L06]'da, savepoint'ler ve maliyetler [07-runtime][L07] §4'tedir. Bu kategori ontology'nin action kelimelerini tutar. Diğer action kelimelerinin kayıtları kendi alanlarındadır: `let` → `logic.derive`; `if` → `logic.if`; `each` → `logic.each`; `after`, `every`, `debounce`, `throttle` → `logic.*`; `emit`, `stop`, `prevent` → `events.emit`, `events.propagate`, `events.prevent`; `reload` → `data.async.reload`; `undo`, `redo` → `state.history.undo`, `state.history.redo`.

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `actions` | group | — | — | — | Domain: action kelimeleri. Shorthand'i yok. |
| `actions.set` | construct | — | — | `operands`: hedef, `lvalue` (local state'ler, `bind` parameter'lar, bir source'un `.value`'su altındaki path'ler); değer, hedefin type'ına göre, ya da `invoke`, `after`, `every` | syntax: `set lv = v`; `op set`. Yazılamayan bir hedef: D2706 → [L06]. |
| `actions.toggle` | construct | — | — | `operands`: bir boolean `lvalue`; ya da bir item ve bir list `lvalue`'su | syntax: `toggle lv`, `toggle v in lv`; `op toggle` → [L06]. |
| `actions.increment` | construct | — | — | `operands`: bir number, length, duration, angle ya da time `lvalue`'su; hedefin kind'ından `by` (time için bir duration) | syntax: `increment lv [by e]`; `op increment` → [L06]. |
| `actions.add` | construct | — | — | `operands`: eleman type'ına göre değer; bir list ya da text `lvalue`'su; `at`, bir indeks | syntax: `add e to lv [at i]`; `op add` → [L06]. |
| `actions.remove` | construct | — | — | `operands`: değer; bir list ya da map `lvalue`'su | syntax: `remove e from lv`; `op remove` → [L06]. |
| `actions.show` | construct | — | — | `operands`: görünürlüğü hesaplanmayan `things`, `self`, `@{…}` | syntax: `show t`; `op show`. Hesaplanan görünürlük: D3201 → [L06]. |
| `actions.hide` | construct | — | — | `operands`: `show`'daki gibi | syntax: `hide t`; `op hide` → [L06]. |
| `actions.focus` | construct | — | — | `operands`: focusable `things`, `self`, `@{…}` ya da `none` | syntax: `focus t`, `focus none`; `op focus` → [L06]. |
| `actions.scroll` | construct | — | — | `operands`: scroll eden `things`, `self`; hedef `enum start, end`, bir descendant thing, bir `Point` ya da bir sayı; `animated` | syntax: `scroll t to e [animated]`; `op scroll`. Statik olarak descendant olmayan bir hedef: D3705 → [L06]. |
| `actions.navigate` | construct | — | — | `operands`: `refs screens` (bu package'ın screen'leri, sadece screen dosyalarında), sonra o screen'in parameter'larının bir record'u, sonra `replace`; ya da `back` | syntax: `navigate s [r] [replace]`, `navigate back`; `op navigate`. `navigate s` sadece screen dosyalarında (D3006); `navigate back` her yerde. `navigate back`, `navigation.back`'i dispatch etmeden gerçekler → [L06]; stack → [L07]. |
| `actions.open` | construct | — | — | `operands`: `refs screens` (sadece screen dosyalarında), sonra o screen'in parameter'larının bir record'u; ya da `url` ve bir text | syntax: `open s [r]`, `open url e`; `op open`. Screen biçimi bir overlay layer açar; layer'ın root'u C20'yi getirir (Kural B2). `open s` sadece screen dosyalarında (D3006); `open url` her yerde. `open url` gesture'a bağlıdır (D3603) → [L06]. |
| `actions.close` | construct | — | — | — | syntax: bir action slot'unda `close` symbol'ü. `self`'i içeren overlay layer'ı kapatır → [L06]. |
| `actions.copy` | construct | — | — | `operands`: kapsamdaki bir text, JSON'a eşlenebilir bir değer, ya da bunlardan birinin handle'ı | syntax: `copy e`; `op copy`. Operand type'ı: D2705. Gesture'a bağlıdır (D3603) → [L06]. |
| `actions.invoke` | construct | — | — | `operands`: `refs contract-actions` (sadece screen dosyalarında) ve `refs requests` ([S05]); sonra her named argument, parameter type'ına göre | syntax: `invoke m(p: e, …)`, `invoke system.<group>.<request>(p: e, …)`; `op invoke`. `id`, `status`, `progress`, `result`, `last`, `error` alanlı bir `handle<T>` verir. Eksik bir argument: contract üyesinde D4010, system request'te D3001; screen dosyası dışında bir contract üyesi: D3006 → [L06]. |
| `actions.cancel` | construct | — | — | `operands`: `refs handles` | syntax: `cancel h`; `op cancel` → [L06]. |

---

## 15 DATA

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `data` | group | — | — | — | Domain: değerler, data source'lar, sayfalama, iç içe data ve schema'nın kendisi. Shorthand'i yok. |
| `data.value` | construct | — | — | — | syntax: literal'ler, symbol'ler, text'ler ve `$x` okumaları → [L05]. |
| `data.object` | construct | — | — | — | syntax: record literal'leri, record type'ları ve `key`'li adlandırılmış type'lar → [L05]. |
| `data.collection` | construct | — | — | — | syntax: list literal'leri, `list<T>`, `map<T>` ve index ile select adımları → [L05]. |
| `data.binding` | declaration | `declarations` | — | `entries`: `name`; üye, `refs contract-data`; her named argument, parameter type'ına göre | syntax: `{ $n = member(p: e, …) }`. Bir contract `data` üyesini bağlar; `$n` bir `source<T>` okur (`data.async`). Sadece screen dosyalarında (D3006). Yükleme, gated argument'lar ve reload'lar → [L04]. |
| `data.query` | construct | — | — | — | syntax: bir `data.binding` çağrısının named argument'ları; `bindings.json` her birini path'e, query'ye ya da body'ye koyar → [L04]. |
| `data.filter` | construct | — | — | — | syntax: `filter`, `find`, `find-index`, `compact`, `unique`, `tree-filter` function'ları. |
| `data.sort` | construct | — | — | — | syntax: `sort`, `reverse` function'ları. |
| `data.map` | construct | — | — | — | syntax: `map`, `to-map`, `tree-map` function'ları. |
| `data.aggregate` | construct | — | — | — | syntax: `count`, `sum`, `min`, `max`, `all`, `some`, `group-by` function'ları. |
| `data.pagination` | group | — | — | — | `activators: source`. Kullanıcı kaydırdıkça sayfalı bir source'un sonraki sayfalarını yükler. Kurallar D1–D5. Shorthand'i yok. |
| `data.pagination.source` | leaf | `source<list<any>>?` | `none` | `refs sources` (bu dosyanın, üyesi `paginated` olan `data.binding` entry'leri ve type'ı `source<list<T>>` olan `structure.parameters` entry'leri) | Statik bir referans: böyle bir entry'nin `$name`'i. Başka her şey: D3501; bir parameter için kontrol, argument'ı bir `data.binding` entry'si olan her instance'ta çalışır. Her `source<list<T>>` bu type'a atanabilir ([L05] §3.7 madde 9). |
| `data.pagination.threshold` | leaf | `length` | `400` | `token length` | `range ≥ 0`. Bir sayfanın, yükleme kenarına ne kadar yakınken istendiği (Kural D2). `%`, scroller'ın sayfalama eksenindeki görünen boyunun yüzdesidir. |
| `data.pagination.edge` | leaf | `start \| end` | `end` | `enum end, start` | Daha fazlasını yükleyen kenar: `end` sona ekler, `start` başa ekler. Başa eklenen içerik scroll anchoring ile yerini korur ([S03]). |
| `data.async` | construct | — | — | — | syntax: bir `data.binding` entry'sinin `source<T>`'su; alanları `value`, `status` (`loading`, `empty`, `error`, `ready`), `error`, `more`, `reloading`, `paging`. Durumlar ve geçişler → [L04]; type → [L05]. |
| `data.async.reload` | construct | — | — | `operands`: `refs sources` | syntax: `reload $s` action'ı; `op reload` → [L04], [L06]. |
| `data.path` | construct | — | — | — | syntax: `datapath` type'ı, `.f`, `[i]`, `[f: v]` lvalue adımları ve `get`, `put`, `merge`, `delete-at` function'ları → [L05]. |
| `data.tree` | construct | — | — | — | syntax: `[tree f: v]` selector'ı ve `tree-*` function'ları; bir ağaç, `children`'ı aynı biçimde record'lar tutan bir record'dur → [L05]. |
| `data.schema` | group | — | — | — | Ontology ve dil, data olarak. Readout'ları global'dir: her thing aynı değeri okur ([S00] §10). Shorthand'i yok. |
| `data.schema.entries` | readout | `list<SchemaEntry>` | `[]` | `read` | Çalışan engine'in her entry'si, canonical sırayla ([S00]). |
| `data.schema.language` | readout | `list<LanguageNode>` | `[]` | `read` | Belge node type'ları ve op'lar (her op'un path'iyle), action kelimeleri, action symbol'leri ve key-directed key'ler ([S00] §18). [L01] §8'in `data.schema.language.*` path'leri bu değerin içindeki dil node'larını adlandırır; schema entry'si değildirler. |
| `data.schema.diagnostics` | readout | `list<{ code: text, severity: error \| warning, message: text, since: text }>` | `[]` | `read` | Çalışan engine'in kod registry'si ([L10]). |

### Kurallar

`data.pagination.source` bir kaynağa çözüldüğünde group aktiftir ve şu kurallar geçerlidir.

**D1. Scroller ve eksen.** S, thing `scroll.scrollable: true` ise thing'in kendisi, değilse en yakın scroll eden ancestor'ı, o da yoksa pencerenin viewport'udur. Sayfalama ekseni S'in `scroll.axis`'idir; `both` için `vertical`'dır.

**D2. Tetik.** Ölçüm her layout pass'inden sonra ve sadece thing effectively visible iken yapılır. `end` için uzaklık, thing'in eksendeki bitiş kenarının S'in görünen alanının bitiş kenarını geçtiği miktardır; `start` için başlangıç kenarlarında aynı ölçüdür; geçmiyorsa uzaklık 0'dır. Uzaklık `threshold`'u aşmıyorsa sonraki sayfa istenir. Böylece görünen alanı doldurmayan bir liste, doluncaya ya da `more` false oluncaya kadar sayfa yükler.

**D3. Koşullar.** Bir sayfa isteğinin gönderilme koşulları [04-state-data-contract][L04] §5.4 madde 2'dedir. Aynı kaynağı birden çok thing sayfalayabilir; bir kaynağın aynı anda en çok bir sayfa isteği olur.

**D4. Başarısızlık.** Başarısız bir sayfadan sonra yeni istek ancak S'in offset'i ya da boyutu değiştiğinde veya kaynak yeniden yüklendiğinde gönderilir; aynı ölçüm tekrar istek üretmez.

**D5. Sonuç.** Sayfanın değere eklenmesi, `paging` ve `error` alanları ve optimistic overlay ile ilişkisi [04-state-data-contract][L04]'tedir.

---

## 16 NETWORK / EXTERNAL

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `network` | group | — | — | — | Domain: binding adapter'ın yaptığı request'ler, response'ları ve stream'leri. Shorthand'i yok. |
| `network.request` | construct | — | — | — | syntax: dilde yok. Bir contract action'ının her `invoke`'u ve her data yüklemesi: binding adapter'ın `bindings.json`'dan kurduğu HTTP request. Tasarım hiçbir zaman bir URL görmez → [L04]. |
| `network.response` | handler | `action \| list<action>` | — | `key`: `refs handles` | `key (<handle>)`. Handle terminal olduğunda bir kez teslim edilir: contract-action, system-request ve timer handle'ları. payload `{ status: success \| error \| cancelled, result: T?, error: Error? }`. bubbles no: sadece key argument'ı handle'ı tutan thing'ler alır. builtins —; activation no. Argument: D3602 → [L06]. |
| `network.stream` | handler | `action \| list<action>` | — | `key`: `refs handles` (stream handle'ları) | `key (<handle>)`. Bir stream handle'ının her chunk'ı için, geliş sırasıyla bir kez teslim edilir. payload: bir `handle<stream<T>>`'nin chunk'ı, `T`. bubbles no; builtins —; activation no. Argument: D3602, D3704 → [L06]. |
| `network.websocket` | construct | — | — | — | syntax: sonucu `stream<T>` olan ve `bindings.json`'da `"stream": "websocket"` ile bağlanan bir contract action'ı → [L04]. |
| `network.upload` | construct | — | — | — | syntax: `file` parameter'lı ve `progress: true` olan, `"body": "multipart"` ile bağlanan bir contract action'ı; ilerleme handle'ın `.progress`'inden okunur → [L04]. |
| `network.download` | construct | — | — | — | syntax: `invoke system.file.save(name: …, url: …)` ([S05]). |
| `network.external` | construct | — | — | — | syntax: `invoke` ile kullanılan bir contract `action` bildirimi. Sonucu `T`, `stream<T>` ya da `none`'dır; handle status'leri `pending`, `streaming`, `success`, `error`, `cancelled`'dır → [L04]. |

---

## 17 NAVIGATION

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `navigation` | group | — | — | — | Domain: destination olarak screen'ler, destination stack'i, geri istekleri, deep link'ler ve screen geçişleri. Shorthand'i yok. |
| `navigation.route` | leaf | `text?` | `none` | text | `static`. Bir screen'in URL deseni: `/`, literal segmentler ve screen'in route'un adlandırabileceği parameter'larından `:name` segmentleriyle kurulan bir route; ya da `"*"`. Desen, parameter'lar, sadece screen root'larında (D3401), sadece literal (D3404) → [L03] §14. Eşleşme ve web adresi: Kural N1–N3. conventions C22 (Kural B4). |
| `navigation.destination` | construct | — | — | — | syntax: `navigate` ya da `open`'ın adlandırdığı, record'u `structure.parameters`'ını dolduran bir screen → [L03]; destination stack'i → [L07]. |
| `navigation.current` | readout | `{ screen: text, arguments: map<any>, overlay: boolean }` | `{ screen: "", arguments: {}, overlay: false }` | `read` | Thing'i içeren destination ya da overlay layer: screen'in adı, `$`'sız parameter adına göre argument'ları ve layer'ın bir overlay layer olup olmadığı. |
| `navigation.history` | readout | `list<{ screen: text, arguments: map<any> }>` | `[]` | `read` | Destination stack'i, en alttaki ilk; overlay layer'lar içinde değildir. Çalışan bir package içinde global; gömülü bir package'ın kendi stack'i vardır. |
| `navigation.back` | handler | `action \| list<action>` | — | `actions` | `key —`. Platformun geri isteği; kaynakları Kural B3'tedir. payload none. bubbles yes: odaktaki thing'den, hiçbir şey odakta değilse top layer'ın root'undan. builtins: top overlay layer'ı kapatmak; yoksa top destination'ı pop etmek; yoksa isteği platforma geri vermek, platform sayfadan ya da app'ten çıkar. activation no → [L06]. conventions C21. |
| `navigation.deep-link` | construct | — | — | — | syntax: kendine ait yok. App'i bir URL'de açmak; URL `navigation.route` değerleriyle eşleştirilir: Kural N1–N3. Launch stack'i → [L03] §13, [L07]. |
| `navigation.transition` | mode-group | `push \| fade \| instant` | `push` | `enum push, fade, instant` | `alternatives: push, fade, instant`. Bir destination screen'in nasıl girip çıktığı: Kural N4–N6. Sadece screen root'larında (D3401). |
| `navigation.transition.push` | alternative | — | — | — | Screen `from` kenarından kayarak girer ve oraya geri kayarak çıkar. |
| `navigation.transition.push.from` | leaf | `end \| bottom` | `end` | `enum end, bottom` | `end`: sondaki kenar, sağdan sola layout'larda aynalanır. `bottom`: bir sheet. |
| `navigation.transition.fade` | alternative | — | — | — | Gelen screen'in opacity'si çıkanın üstünde 0'dan 1'e gider; pop edilen bir screen'inki 1'den 0'a. |
| `navigation.transition.instant` | alternative | — | — | — | Hareket yok. `duration` ve `easing` etkisizdir (`instant` literal ise D2105). |
| `navigation.transition.duration` | leaf | `duration` | `300ms` | `steps 150ms, 200ms, 250ms, 300ms, 400ms, 500ms`; `token duration` | `range ≥ 0ms`. `push` ve `fade`'in süresi. `steps` geçicidir. |
| `navigation.transition.easing` | leaf | `Easing` | `ease-in-out` | `enum` adlandırılmış `Easing` üyeleri; record kurucusundan record biçimi | `push` ve `fade`'in easing'i. `spring`, destination root'unun `motion.spring`'ini kullanır ([S05]). |

### Kurallar

**N1. Eşleşme.** Gelen bir URL'nin path'i `/` ile segmentlere ayrılır; sondaki `/` yok sayılır. Literal segmentler percent-decode edilmiş URL segmentiyle byte byte karşılaştırılır. Bir `:name` segmenti percent-decode edilir ve parameter'ın type'ına çevrilir; query parametreleri aynı adlı diğer parameter'ları doldurur, bilinmeyen query anahtarları yok sayılır, tekrar eden bir anahtarın ilk değeri geçer. Çevirme: `text` olduğu gibi; `number` ASCII ondalık (`-12.5`); `boolean` `true` ya da `false`; symbol union bir üyenin adı. Çevrilemeyen bir değer ya da URL'de karşılığı olmayan required bir parameter route'u eşleşmemiş sayar ([03-things][L03] §14).

**N2. Seçim ve deep link.** Birden çok route eşleşirse daha çok literal segmenti olan kazanır; eşitlikte, farklı oldukları ilk segmentte literal olan kazanır. `"*"` sadece başka hiçbir route eşleşmezse seçilir. Launch'ta eşleşen screen stack'i [03-things][L03] §13'teki gibi kurar. Çalışırken gelen bir link'in eşleşen screen'i, argument'larıyla `navigate` gibi push edilir. Eşleşme yoksa link yok sayılır (R7101).

**N3. Web adresi.** Web shell adres çubuğunda en üstteki destination'ın route'unu gösterir. `:name` segmentleri argument'larla, percent-encode edilerek doldurulur. Segmentte olmayan ve bir route'un adlandırabileceği type'taki parameter'lardan argument'ı default'undan farklı olanlar, bildirim sırasıyla query parametresi olur. Değerler N1'deki biçimle yazılır. Route'u olmayan bir screen en üste geldiğinde adres değişmez. Tarayıcının ileri tuşu, gittiği girişin URL'sini çalışırken gelen bir link olarak verir (N2).

**N4. Ne zaman oynar.** `navigate` ile push ya da replace edilen, ve çalışırken bir link ile push edilen screen'in kökündeki `navigation.transition` oynar; değer commit anında değerlendirilir. Pop'ta (`navigate back` ve `navigation.back`'in varsayılanı) çıkan screen'in değeri tersine oynar.

**N5. Ne zaman oynamaz.** Launch'ta kurulan ilk stack geçiş oynamaz. `open` ile açılan bir overlay layer bu leaf'i kullanmaz; kökünün `motion.transition.enter` ve `exit`'i oynar ([S05]).

**N6. Geçiş sırasında** iki screen de boyanır ve sadece gelen screen input alır ([07-runtime][L07]).

---

## Evrensel davranışlar

Bu alanların capability'leri aşağıdaki evrensel davranışları getirir; katalog kimlikleri C19–C22'dir ([03-interaction-input][S03]). Tasarımcı bunları tasarlamaz ve açmaz; capability bir thing'de bulunduğunda kendiliğinden çalışırlar. Uygulama bunlara sıradan handler satırlarıyla tepki verebilir ya da `prevent` ile iptal edebilir. Tuş adımlarının yerleşik tuş zincirindeki yeri [06-behavior][L06] §6.6'dadır.

**B1 (C19). `state.history`: geri alma tuşları.** Tuş zincirinde text editing adımından sonra `mod+z` `undo`'yu, `mod+shift+z` `redo`'yu çalıştırır; `responsive.platform.os` `windows` iken `ctrl+y` de `redo`'yu çalıştırır. Hedef, tuşun gittiği thing'in (focus'taki thing ya da en üst layer'ın root'u) geri alınacak (ileri alınacak) adımı olan `state.history` bloğunu taşıyan en yakın ancestor-or-self'idir. Böyle bir blok yoksa tuş tüketilmez. Kendi undo'su açık olan, focus'taki bir text input bu tuşları önce tüketir ([S03]). İptal: o tuş basışının bir handler'ında `prevent`.

**B2 (C20). Overlay layer: odak ve Escape.** `open` ile açılan bir overlay layer'ın kökü focus'u tuzağa alır ve modal semantics taşır ([06-behavior][L06]). En üst layer bir overlay layer iken tuş zincirinin hiçbir adımının tüketmediği bir `Escape` basışı, tuşun gittiği thing'e takip eden bir görev olarak `navigation.back` dispatch eder; onun varsayılanı o layer'ı kapatır. İptal: o tuş basışının ya da `navigation.back`'in bir handler'ında `prevent`.

**B3 (C21). `navigation.back`: kaynaklar.** Shell'in `back` input'u bu event'i dispatch eder: Android'in geri tuşu ve geri hareketi, native iOS shell'inde ekranın leading kenarından kaydırma, ve tarayıcının geri tuşu; web shell destination stack'ini tarayıcı geçmişine yansıtır. `prevent` edilmemiş bir fare geri tuşu basışı ve B2'deki `Escape` de onu dispatch eder. Varsayılanı satırındaki `builtins`'tir. İptal: bir `navigation.back` handler'ında `prevent`.

**B4 (C22). `navigation.route`: adres ve link'ler.** Web shell'in adres çubuğu ve gelen link'ler, tarayıcının ileri tuşu dahil, route'lar üzerinden çalışır (N1–N3). İptal edilmez.

[ontology]: ../../thing-ontology.md
[tokens]: ../../tokens.md
[L01]: ../01-syntax.md
[L02]: ../02-package.md
[L03]: ../03-things.md
[L04]: ../04-state-data-contract.md
[L05]: ../05-expressions-types-functions.md
[L06]: ../06-behavior.md
[L07]: ../07-runtime.md
[L08]: ../08-document-editor.md
[L10]: ../10-diagnostics.md
[S00]: 00-model.md
[S03]: 03-interaction-input.md
[S05]: 05-motion-responsive-system-structure.md
