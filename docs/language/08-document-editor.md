---
type: specification
status: current
scope: core
---

# Document model, canonical form and editor

Editörün tasarım belgesini nasıl açıp düzenleyeceğini belirler. İnsan ve agent aynı genel komut ve belge modelini kullanır. App’in görünümü bu normatif modelin ayrı bir tüketicisidir.

Bu bölüm bir package'ın belgesini ve belge üzerinde çalışan araçları tanımlar: `desen::Package` belge modeli (thing = ad, argument'lar, property'ler, child'lar ve note), değerlerin belgede saklanması ve op tablosu, note'lar, canonical sıra ve satır kırma, normal form ve yasalar, node identity'si ve `desen merge`; editor tarafında typed komutlar ve option set'leri, history, properties panel, canvas (`expand`) ve preview (`structure.package`) modeli, ve hatalı belgelerle çalışma. Metnin nasıl okunduğu [01](01-syntax.md)'de, dosya düzeni [02](02-package.md)'de, burada adı geçen function'ların imzaları [05](05-expressions-types-functions.md)'te, `data.schema`'nın options facet'i ve panel satırları [schema/00](schema/00-model.md)'dadır. Kodların metni [10](10-diagnostics.md)'dadır.

---

## 1. Belge

### 1.1 Genel

1. Bir package'ın belgesi bir `desen::Package` değeridir. `parse-package` dosyaları belgeye, `format-package` belgeyi dosyalara çevirir ([05](05-expressions-types-functions.md) §15.9).
2. Belge sıradan Desen verisidir. Node'lar record'dur. Değerler plain değer ya da `expr` node'udur (§2). `expr` değerleri saklanabilir ve derinlemesine karşılaştırılabilir; bu yüzden Desen'le yazılmış editor belgeyi state'te tutar, geri alır ve saklar.
3. Belge dosya path'i, boş satır, girinti, parantez ve boşluk tutmaz. Bunları `format-package` yeniden üretir (§4). Yorumlar note olarak tutulur (§1.5).
4. Editor sadece belgeyi değiştirir; metni hiç düzenlemez. Diske giden metin her zaman `format-package`'ın yazdığıdır.
5. Bu bölümdeki type'lar `desen::` namespace'indedir. Kaynakta `desen::Thing` diye yazılır; bloklarda önek atılmıştır. Alanların sırası, `expr` değerlerinin saklanan kodlamasında da kullanılan sıradır ([04](04-state-data-contract.md) §3.5).

### 1.2 Package

```
type Package
  language: number // the N of `desen N`
  manifest: Manifest
  contract: Contract? // contract.dsn; none when the file is absent
  types: TypeFile? // types.dsn; none when the file is absent
  variables: map<Collection> // by collection name
  pages: map<Page> // by page name
  templates: map<Thing> // by template root name; independent definitions
  samples: map<Sample> // by member name
  images: list<Asset>
  vectors: list<Asset>
  fonts: list<Asset>
  dependencies: map<Vendored> // by uses alias; read-only
  embedded: map<Vendored> // by "owner/name@x.y.z"; read-only
```

```
type Asset
  name: text // image or vector stem, or font family
  variant: text? // "2x" or "3x" for images; "400" or "700-italic" for fonts
  format: png | jpeg | svg | ttf
  data: file

type Contract
  types: list<TypeDecl>
  data: list<MemberDecl>
  actions: list<MemberDecl>
  file: FileNote?

type TypeFile
  types: list<TypeDecl>
  file: FileNote?

type Vendored
  document: Package
  files: map<text | file> // the exact vendored bytes, by path inside the folder
```

1. `variables`, `pages`, `templates` ve `samples` map'lerinin key'i node'un adıdır. Page adı, içindeki thing adlarından bağımsızdır.
2. `contract` ve `types` dosya yokken `none`'dır. Var olan bir `Contract` ya da `TypeFile` en az bir declaration tutar, çünkü boş bir dosya D6006'dır.
3. Bir asset'in path'i alanlarından kurulur ([02](02-package.md) §1): `assets/images/<name>[@<variant>].png` ya da `.jpg` (`jpeg` için), `assets/vectors/<name>.svg`, `assets/fonts/<name>/<variant>.ttf`.
4. `dependencies` ve `embedded` salt okunurdur. `Vendored.files` yayınlanmış byte'ları tutar; `document` onların parse edilmiş hâlidir. `format-package` `files`'ı byte byte yazar, `document`'ı hiç yazdırmaz ([02](02-package.md) §6.2).

### 1.3 Manifest ve declaration'lar

```
type Manifest
  owner: text
  name: text
  options: map<Member> // version, engine, entry
  uses: { entries: list<Use>, note: Note? }?
  renames: { entries: list<Rename>, note: Note? }?
  note: Note? // before: the comments between `desen N` and `package`
  file: FileNote? // head is always empty

type Rename = { kind: text, from: text, to: text, note: LineNote? }

type Use = { alias: text, pin: text, note: LineNote? }
```

```
type Field = { name: text, type: any, note: LineNote? }

type MemberDecl
  name: text
  params: list<Param>
  result: any // a type node
  options: map<Member>
  note: Note?

type Param = { name: text, type: any }

type TypeDecl
  name: text
  key: text? // `type X key f`
  fields: list<Field>
  alias: any? // the type node of `type X = T`; fields is then empty
  note: Note?
```

```
type Axis = { name: text, modes: list<text>, note: LineNote? }

type Collection
  name: text
  type: any // a type node
  axis: Axis?
  entries: list<VarEntry>
  note: Note?
  file: FileNote?
  description: Member?
  deprecated: Member?
  extensions: map<Member> // by key
  groups: list<Group> // by path
  scope: TokenScope?

type Group
  path: text // NAMEs joined by `.`
  description: Member?
  deprecated: Member?
  extensions: map<Member>
  note: Note?

type TokenScope = { strict: boolean, paths: list<text>, note: LineNote? }

type ModeValue = { mode: text, value: any, note: LineNote? }

type Sample
  name: text
  options: map<Member>
  note: Note?
  file: FileNote?

type VarEntry
  name: text // an entry path, as written
  value: any // the single value; none in the per-mode form
  modes: list<ModeValue>? // none in the single-value form
  note: Note?
  description: Member?
  deprecated: Member?
  extensions: map<Member>
```

1. `Use.pin` `"owner/name@x.y.z"` metnidir. `Rename.kind`, `from` ve `to` yazıldığı gibidir: `parameter`, `button.$label`.
2. `Param`'lar parantez içindedir ve note taşımaz.
3. `VarEntry`: `modes` `none` iken entry tek değer biçimindedir ve değeri `value`'dadır; bu değer T optional ise `none` olabilir. `modes` bir list iken entry mode başına biçimdedir ve `value` `none`'dır; list boş olabilir.
4. Manifest option'larının değerleri: `version` ve `engine` text, `entry` symbol'dür.
5. **Token metadata'sı ve scope.** `description` bir text, `deprecated` bir boolean ya da text, `extensions` key'e (NFC, byte sırası) göre düz sabitlerdir ([02](02-package.md) §8.11). `TokenScope.paths` ontology sırasında ve tekrarsızdır ([02](02-package.md) §8.10). Bu alanlar type'ların sonuna eklenmiştir; eski alanların anlamı değişmez.

### 1.4 Page, thing ve member'lar

```
type Page
  name: text
  things: list<Thing> // independent top-level trees, in source order; may be empty
  placements: map<desen::Point> // top-level thing name → editor canvas position
  note: Note?
  file: FileNote?
  placements-note: LineNote?
```

Page bir thing, lexical scope ya da runtime parent değildir. Her üst düzey thing kendi bağımsız kapsamıdır. `placements` sadece editörün canvas yerleşimidir; thing'in geometry satırlarını ve çalışan ekranını değiştirmez. Yazılmamış konum `{ x: 0, y: 0 }`'dır. Key yalnızca aynı page'in var olan üst düzey thing'ini adlandırır; koordinatlar sonlu number'dır.


```
type Member = { value: any, note: LineNote? }

type Thing
  name: text
  arguments: map<Member> // one-segment names, by name
  properties: map<Member> // canonical key text → member, in key order (§3.2)
  children: list<Thing> // source order; fill things included
  note: Note?
  file: FileNote? // only a template definition root; none on page things and template children
```

1. Thing'in ayrı bir türü yoktur. Template, instance, placeholder, fill thing ve `structure.each` birer property'dir ([03](03-things.md)).
2. `properties`'in key'i canonical key metnidir: path, key'in argument'ları varsa parantez içinde canonical metinleri ([01](01-syntax.md) §7.13). Handler, trigger, handle ve declaration satırları `properties`'in sıradan üyeleridir.
3. `arguments`'ın key'i `$`'sız, tek segmentli addır.
4. Kardeş adları tektir ([03](03-things.md) §1.2). Identity buna dayanır (§6).

### 1.5 Note'lar

```
type FileNote = { head: list<text>, tail: list<text> }

type LineNote = { before: list<text>, after: text? }

type Note = { before: list<text>, after: text?, end: list<text> }
```

1. Bir yorumun hangi node'a bağlandığını [01](01-syntax.md) §3.2 belirler. Note türü node'a göredir:

   | Note | Node'lar |
   |---|---|
   | `Note` | gövde sahibi olabilen construct'lar: `Page`, `Thing`, `Manifest`, manifest bölümleri, `TypeDecl`, `MemberDecl`, `Collection`, `Group`, `VarEntry`, `Sample` |
   | `LineNote` | gövde açamayan satırlar: `Member` (argument, property, option ve metadata satırı), `Use`, `Rename`, `Field`, `Axis`, `TokenScope`, `ModeValue` |
   | `FileNote` | page için `Page`, template dosyası için root `Thing`; diğer dosyaların declaration'ı (`Manifest`, `Collection`, `Sample`), `Contract` ve `TypeFile` |

2. Yorum metni `//`'sız, baştaki tek boşluğu ve sondaki boşlukları atılmış, NFC olarak saklanır ([01](01-syntax.md) §3.1). Sadece `//` olan bir yorum `after: ""` saklar ve korunur.
3. **Boş note.** Bir `LineNote`, `before = []` ve `after = none` iken; bir `Note` ayrıca `end = []` iken; bir `FileNote`, `head = []` ve `tail = []` iken `none`'dır.
4. `end` sadece gövde açabilen bir node'da dolu olabilir. `alias`'lı bir `TypeDecl`'ın ve metadata'sı olmayan tek değer biçimindeki bir `VarEntry`'nin `end`'i boştur (§5.2).
5. `Manifest.file.head` her zaman boştur: `package.dsn`'in head'i yoktur.
6. Parantez içinde yorum yoktur (D0002). Bu yüzden list item'ları, record alanları, declaration entry'leri, match kolları, parametreler ve action'lar note taşımaz.

---

## 2. Değerler

### 2.1 İki biçim

1. Bir argument, property, option ya da variable değeri ya bir **plain değer** ya da bir **`expr` node'u**dur. `expr` değerleri `{ op, … }` biçimindeki runtime türüdür ve hiçbir record ile karışmaz ([05](05-expressions-types-functions.md) §3.6).
2. Sadece literal'lerden oluşan bir alt ağaç plain değer olarak saklanır. Diğer her şey bir `expr` node'udur.
3. Saklanan adlar `$` içermez. Metin ve identity'ler `$`'ı ekler.
4. Parantezler saklanmaz (§4.3).
5. Aşağıdaki op kümesi major 1 için kapalıdır. Bir minor `since` ile op ekleyebilir; var olan bir op'un alanlarını değiştirmez.

### 2.2 Plain değerler

| Tür | Saklanışı | Metni |
|---|---|---|
| number | sonlu bir binary64; `-0` `0` olarak | `12`, `-0.5` |
| length | `{ px, pct }`, `pct ≠ 0`; `pct = 0` olan bir length `px` sayısıdır | `50%`, `100% - 16` |
| fraction | `desen::Flex` | `1fr` |
| duration | ms | `200ms`, `2s` |
| angle | derece | `180deg` |
| color | dört 8-bit kanal (RGBA) | `#0D99FF`, `#0000001A` |
| text | NFC text | `"Hello"` |
| boolean, none | | `true`, `false`, `none` |
| symbol | ad; package taşımaz | `vertical` |
| path | en az iki segment | `geometry.size.width` |
| list | sıralı | `[a, b]` |
| record | text key'li map, yazıldığı sırayla; noktalı bir key tek bir text key'dir | `{ x: 1, "a b": 2 }` |

1. Parser'ın katladığı biçimler (negatif literal, karışık length) [01](01-syntax.md) §5.5'tedir.
2. `alias::name` hiçbir zaman plain değer değildir; bir `qualified` node'udur, çünkü runtime symbol'leri package taşımaz.
3. Literal biçimi olmayan runtime türlerinin (time, thing, handle, source, file, lambda, function) plain değeri yazdırılamaz (§5.2). Editor böyle bir değeri onu üreten bir ifade olarak saklar. Sabit bir time, sabit bir çağrıdır ([05](05-expressions-types-functions.md) §5.9): `time("2026-01-01T00:00:00Z")`.

### 2.3 İfade node'ları

| op | Alanlar | Metin |
|---|---|---|
| `var` | `name` | `$x` |
| `thing` | `name`, `keys: list<any>` | `@x`, `@x[k]` |
| `thing-id` | `id` | `@{e}` |
| `self`, `parent`, `event` | — | keyword |
| `variable` | `collection`, `entry` | `var(c.e)` |
| `variable-part` | `variable`, `path` | `var(c.e, path)`; `variable` tam bir `variable` node'u, `path` literal datapath list'i |
| `qualified` | `package`, `name` | `ui::check` |
| `call` | `fn` (yazıldığı gibi kısa ad), `args: list<any>` | `f(a, b)` |
| `member-call` | `member`, `args: map<any>` (yazıldığı sırayla) | `messages(sessionId: $s)`, sadece `data.binding` entry'lerinde |
| `member` | `target`, `name` | `x.name` |
| `state-of` | `target`, `name` | `x.$name` |
| `apply` | `target`, `args: list<any>` | `x.bounds(viewport)` |
| `index` | `target`, `index` | `x[i]` |
| `select` | `target`, `field`, `value`, `tree: boolean` | `x[f: v]`, `x[tree f: v]` |
| `unary` | `operator` (`-`, `not`), `operand` | `-e`, `not e` |
| `binary` | `operator` (`+ - * / == != < <= > >= in` `not in` `and or ??`), `left`, `right` | `a + b` |
| `cond` | `test`, `then`, `else` | `a ? b : c` |
| `match` | `form` (`subject`, `tuple`, `guard`), `subject`, `arms: list<{ pattern, value }>` | `match s { … }` |
| `list` | `items` | literal olmayan bir list |
| `record` | `entries: list<{ key: text, value }>` | literal olmayan bir record |
| `text` | `parts: list<any>` | interpolation'lı bir text |
| `lambda` | `params: list<text>`, `body` | `$x -> e` |
| `wild`, `alt`, `tuple`, `type-test` | —; `options`; `items`; `type` | pattern'ler: `_`, `a \| b`, `(a, b)`, `number` |
| `hole` | — | `?` |

1. **`match`.** `subject` formunda `subject` tek bir ifadedir; `tuple` formunda subject ifadelerinin listesidir; `guard` formunda `none`'dır. Bir guard kolunun `pattern`'i bir ifade ya da `wild`'dır.
2. **Pattern'ler.** Literal'ler plain değer, bare adlar symbol, `alias::x` `qualified`'dır.
3. **`text.parts`.** Literal parçalar text'tir; interpolation'lar ifadelerinin değeridir. Bir interpolation text literal içeremediği için ([01](01-syntax.md) §5.3) ikisi hiç karışmaz.
4. **`call`** adı yazıldığı gibi saklar. Checker onu `logic.functions.<group>.<name>`'e çözer ([05](05-expressions-types-functions.md)). `parse-package` function tablosuna bakmaz; çıktısı engine version'ına bağlı değildir.

### 2.4 Action node'ları

| op | Alanlar | Metin |
|---|---|---|
| `set` | `target`, `value` | `set lv = v` |
| `let` | `name`, `value` | `let $x = v` |
| `toggle` | `target`, `item: any?` | `toggle lv`, `toggle v in lv` |
| `increment` | `target`, `by: any?` | `increment lv by e` |
| `add` | `value`, `target`, `at: any?` | `add e to lv at i` |
| `remove` | `value`, `target` | `remove e from lv` |
| `show`, `hide` | `thing` | `show @x` |
| `focus` | `thing` (`focus none` için plain `none`) | `focus @x` |
| `scroll` | `thing`, `to`, `animated: boolean` | `scroll @x to end animated` |
| `navigate` | `screen: any?`, `arguments: any?`, `replace: boolean`, `back: boolean` | `navigate s { … } replace`, `navigate back` |
| `open` | `url: boolean`, `target`, `arguments: any?` | `open s { … }`, `open url e` |
| `copy` | `value` | `copy e` |
| `invoke` | `target` (üye adı ya da `system.*` path'i, text olarak), `arguments: map<any>` (yazıldığı sırayla) | `invoke m(a: e)` |
| `cancel` | `handle` | `cancel $h` |
| `reload` | `source` | `reload $s` |
| `emit` | `event`, `payload: any?` | `emit n { … }` |
| `undo`, `redo` | `state` | `undo $s` |
| `clear-history` | `state` | `clear-history $s` |
| `group-history` | `state`, `key` | `group-history $s by k` |
| `if` | `test`, `then`, `else: any?` | `if c then a else b` |
| `each` | `source`, `item`, `index: text?`, `body` | `each s as $x, $i do a` |
| `after`, `every`, `debounce`, `throttle` | `delay`, `body` | `after d do a` |

1. **Adlar.** `let.name`, `each.item`, `each.index`, `reload.source`, `undo.state`, `redo.state`, `clear-history.state`, `group-history.state`, `navigate.screen`, `emit.event` ve bir screen'i hedefleyen `open.target` adı `$`'sız text olarak tutar. `?` yazılmışsa `{ op: hole }` tutar. `navigate back`'te `screen` `none`'dır.
2. **İsteğe bağlı alanlar.** `?` ile işaretli bir alan, operand'ı yazılmadığında `none`'dır. Parse edilmiş değeri plain `none` olan yazılmış bir operand D0120'dir ([01](01-syntax.md) §7.16). Bu yüzden belge yazılmış bir `none` ile yazılmamış bir operand'ı ayırt etmek zorunda kalmaz.
3. **Operand'sız action'lar** plain symbol'lerdir: `prevent`, `stop`, `close`.
4. **Action listeleri** `list` node'udur. Bütün item'ları plain olan bir liste plain list olarak saklanır; bu yüzden bir action slot'undaki `[prevent, stop]` plain bir list'tir. Boş action listesi plain `[]`'dir.
5. **Action match'leri** `match` node'udur.
6. **Lvalue'lar** `var`, `member`, `index` ve `select` zincirleridir. **Thingref'ler** `thing`, `thing-id`, `self`, `parent` ya da `hole`'dur.
7. Action'ların nerede durabildiği ve anlamları [06](06-behavior.md)'dadır.

### 2.5 Declaration, event list ve repeat node'ları

| op | Alanlar | Metin | Durduğu key |
|---|---|---|---|
| `declarations` | `entries: list<{ name: text, type: any?, value: any?, key: text?, range: text? }>` | `{ $a: T = e key "k", $b: number range "0..1" }` | `structure.parameters`, `state.local`, `state.derived`, `state.persistence`, `state.history`, `data.binding` |
| `event-declarations` | `entries: list<{ name: text, payload: any? }>` | `[a, b: T]` | `events.custom` |
| `repeat` | `source`, `item: text?`, `index: text?`, `key: any?` | `s as $x, $i key k` | `structure.each` |

1. `declarations` ve `event-declarations` en az bir entry tutar. Boş bir declaration değeri plain `{}`, boş bir event listesi plain `[]` olarak saklanır ([01](01-syntax.md) §7.4).
2. Bir `data.binding` entry'sinin `value`'su bir `member-call` ya da `hole`'dur; `type` ve `key`'i `none`'dır.
3. Entry'ler yazıldıkları sırayı korur. Entry biçimleri [04](04-state-data-contract.md) §1.2'dedir.
4. Bu üç node sadece kendi key'lerinin bütün değeri olarak durur (§5.2).

### 2.6 Type node'ları

1. Type'lar şu op'larla saklanır: `t-builtin { name, args }`, `t-named { package: text?, name }`, `t-symbol { name }`, `t-token { collection }` (`var(c)`), `t-record { fields: list<{ name, type }> }`, `t-union { members }`, `t-optional { type }`, `t-bind { type }` ve `hole`. Engine type'larında `t-named.package` `"desen"`'dir.
2. Bir `t-union` en az iki üyelidir; üyeleri union, optional ya da `none` değildir. Bir `t-optional` bir optional'ı ya da `none`'ı sarmaz. Tek başına `none` `t-builtin { name: "none" }`'dır.
3. `t-bind` sadece bir parameter entry'sinin type'ının en dışında durur.
4. Parser `T | none`, `none | T` ve `A? | B`'yi `t-optional`'a çevirir; iç içe union'ları düzleştirir; `T??` `T?`'dir. Bu yüzden `vector | none` ile `vector?` tek belgedir ve `vector?` yazılır.

### 2.7 Hole'lar

1. `?`, yazılabildiği her konumda ([01](01-syntax.md) §7.15) `{ op: hole }` olarak saklanır.
2. Hole'lu bir belge parse edilir, yazdırılır ve round-trip eder. Checker her hole'u D6203 olarak bildirir. Hole'ların derlenmesi §11.1'dedir.
3. Key'ler hole tutmaz ([01](01-syntax.md) §7.13).

### 2.8 `data.schema.language`

`data.schema.language` bu bölümün bütün node type'larını ve op'larını, alanlarıyla ve `since`'leriyle yayınlar ([schema/00](schema/00-model.md) §18). Editor'ün panelleri ve agent'ın seçenekleri buradan üretilir.

---

## 3. Canonical sıra

### 3.1 Thing gövdesi

1. Argument'lar, ada göre.
2. Property'ler, key sırasıyla (§3.2).
3. Child thing'ler, yazıldıkları sırayla.

Adlar byte sırasıyla karşılaştırılır. Adlar ASCII olduğu için bu code point sırasıdır: büyük harfler küçüklerden, `-` rakamlardan ve harflerden önce gelir.

### 3.2 Key sırası

1. **Sort key.** Bir path'in sort key'i, `data.schema`'daki `order`'lardan oluşan tuple'dır ([schema/00](schema/00-model.md) §5). Bir node alt ağacından hemen önce gelir ve domain'ler 01–23 sırasındadır. Bir minor'da eklenen entry, var olan path'lerin birbirine göre sırasını değiştirmez.
2. İki key şu adımlarla karşılaştırılır:
   1. key'in schema path'inin sort key'i. Bir prefix key'de (`events.on.N`, `events.capture.E`, `events.listen.T.E`) bu, prefix'in entry'sidir: `events.on`, `events.capture`, `events.listen`;
   2. bir prefix key'de, prefix'ten sonraki ve argument listesinden önceki metin, byte sırasıyla;
   3. argument listesi. Argument'sız key önce gelir. Listeler argument argument, her biri canonical metninin byte sırasıyla karşılaştırılır; diğerinin ön eki olan liste önce gelir.
3. Engine'in bilmediği key'ler bilinen bütün key'lerden sonra, tam key metninin byte sırasıyla gelir.
4. **Sonuçlar.**
   - Declaration, handler, trigger ve `structure.*` satırları diğer satırlarla domain sırasında karışır: `interaction.*` (07), `state.*` (11), `logic.when` (12), `events.on.*`, `events.listen.*`, `events.capture.*`, `events.custom` (13, bu sırayla), `data.binding` (15), `network.*` (16), `lifecycle.*` (22), `structure.*` (23).
   - Bir path içinde: `key("ArrowLeft")` < `key("Enter")` < `key("Space")` < `key("Space", release)`; `logic.when($x)` < `logic.when($x, changes)` < `logic.when($x + 1)`.

### 3.3 Declaration dosyaları ve bölümler

| Yer | Sıra |
|---|---|
| `contract.dsn` | type'lar, sonra `data` üyeleri, sonra `action` üyeleri; her grup ada göre |
| `types.dsn` | ada göre |
| manifest | `version`, `engine`, `entry`, `uses`, `renames` |
| `uses` entry'leri | alias'a göre |
| `renames` satırları | yazıldığı sırayla ([02](02-package.md) §5.5) |
| üye option'ları | `paginated`, `errors`, `progress` |
| sample option'ları | `value`, `pages`, `result`, `chunks`, `interval`, `delay`, `error` |
| variables | axis satırı; metadata (`description`, `deprecated`, extension'lar key'e göre); `scope` (path'ler ontology sırasıyla); group'lar path'e göre, her biri metadata'sıyla; sonra entry'ler yazıldığı sırayla, her entry'nin metadata'sı mode satırlarından önce. Mode satırları yazıldığı sırayla kalır; formatter onları hiç sıralamaz ([02](02-package.md) §8.4). |
| `images`, `vectors`, `fonts` | ada göre, sonra variant'a göre; variant'sız olan önce |
| package map'leri | key'e göre |
| diğer her şey | yazıldığı sırayla: type alanları, parametreler, record alanları, adlı argument'lar, union üyeleri, match kolları, list item'ları, declaration entry'leri, event list entry'leri, child thing'ler |

Bilinmeyen option'lar bilinenlerden sonra ada göre gelir. Option'ların anlamı [04](04-state-data-contract.md) §8.3 ve §9'dadır.

---

## 4. Canonical metin

### 4.1 Dosya ve boş satırlar

1. Girinti seviye başına 2 boşluktur. Satır sonu LF'dir. Satır sonunda boşluk yoktur. Dosya tek bir LF ile biter ve boş satırla başlamaz.
2. Boş satırlar sadece şuralarda vardır, tam birer tane:
   - bir thing gövdesinde, gövdenin ilk satırı olmayan her child thing'in önünde;
   - `contract.dsn` ve `types.dsn`'de ardışık iki declaration arasında;
   - `desen N` satırı ile manifest arasında;
   - boş olmayan bir file `head`'inin arkasında ve boş olmayan bir file `tail`'inin önünde.
3. Boş satır bir node'un `before` yorumlarının üstüne gelir; hiçbir zaman yorumlarla node arasına girmez.
4. Başka boş satır yoktur. Bir `end` yorumunun önünde boş satır yoktur.

### 4.2 Aralıklar

1. **Tek boşluk:** binary operatörlerin, `=`'in, koşulun `?` ve `:`'ının, `??`'ın, `->`'ın ve type'lardaki ve pattern'lerdeki `|`'ın iki yanında; her `,`'den sonra; bir key'i değerinden ayıran her `:`'dan sonra (satırlar, record alanları, adlı argument'lar, match kolları, entry type'ları, type alanları, parametreler).
2. **Boşluk yok:** `:`, `,` ve optional type'ın `?`'ından önce; `( )`, `[ ]`, `< >`, `@{ }`, `var( )` ve interpolation `{ }`'nin içinde; `::` ve `.`'nın yanında. Unary `-` operand'ına bitişiktir. `not`'tan sonra tek boşluk gelir.
3. Tek satırda yazılan boş olmayan record, record type, declaration ve binding süslü parantezlerinin içinde tek boşluk vardır: `{ a: 1 }`, `{ a: text }`, `{ $a = 1 }`. Boşlar `[]`, `{}` ve `()` yazılır. Kırılmış düzen §4.5'tedir.
4. Kelimeler tek boşlukla ayrılır:

   | Construct | Canonical metin |
   |---|---|
   | action'lar | `set $x = 1`, `toggle event.id in $selection`, `increment $count by 2`, `add $tag to $tags at 0`, `scroll @thread to end animated`, `navigate chat { sessionId: $id } replace`, `open url "https://example.com"`, `emit choose { id: $item.id }` |
   | kontrol | `if $a then emit x else emit y`, `each event.files as $file, $i do emit pick { file: $file }`, `after 1500ms do set $saving = false` |
   | `match` | `match $size { sm: 28, md: 36, lg: 44 }`, `match { $a: 1, _: 2 }` |
   | key argument'ları | `interaction.keyboard.key("Space", release)`, `logic.when($count > 9)` |
   | declaration değerleri | `{ $model: text? key "model", $count = 0 }`, `[submit, pick: { file: file }]`, `$items as $item, $i key $item.id` |
   | type'lar | `list<text>`, `handle<stream<Chunk>>`, `{ a: text, b: number }`, `(a \| b)?`, `bind text?`, `desen::Rect` |
   | declaration satırları | `package acme/chat`, `ui: "acme/ui@2.1.0"`, `template chip -> tag`, `type Draft key id`, `type Size = sm \| md \| lg`, `data drafts(): list<Draft>`, `variables color: color`, `mode scheme: light \| dark`, `sample drafts` |

5. Record key'leri bir NAME ya da noktalı bir ad olarak okunabiliyorsa bare, değilse plain text olarak yazılır: `{ label: "Save", "a b": 1 }`.

### 4.3 Parantezler

1. Printer bir operand'ı sadece [01](01-syntax.md) §6.10'daki konumu onu parantezsiz tutamadığında parantez içine alır. `? :` ve `??` sağa, diğer binary operatörler sola bağlıdır.
2. Buna ek olarak:
   - bir karşılaştırmanın ya da `in`/`not in`'in operand'ı olan bir `??` ifadesi parantez alır: `($clipboard.result ?? "") != ""`;
   - karışık bir length, parantez gereksinimi bakımından bir `sum` sayılır: `2 * (100% - 16)`;
   - bir record literal match subject'i parantez alır ([01](01-syntax.md) §7.12).
3. `toggle`'ın item'ı bir `sum`'dır; daha zayıf bağlanan bir ifade parantez alır: `toggle ($a ?? $b) in $list`.
4. Parantezler saklanmaz: `(a)` ile `a` tek belgedir.

### 4.4 Literal'ler

| Tür | Canonical metin |
|---|---|
| number | Aynı binary64'e geri okunan en kısa ondalık basamak dizisi. Üs yok, baştaki sıfırlar yok, kesirde sondaki sıfırlar yok, tamsayıda `.` yok; negatifte `-`; sıfır `0`. `1e21` `1000000000000000000000`, `1e-7` `0.0000001` yazılır. |
| length | `P%`; karışık bir length `P% + N` ya da `P% - N` (N > 0); P ve N number gibi yazılır |
| fraction | `Nfr` |
| duration | Sıfır `0ms`. Aksi halde sayısı tam olan en büyük birim `h`, `min`, `s`; hiçbiri değilse `ms`: `2h`, `90s`, `2min`, `1500ms`, `0.5ms`, `-1h` |
| angle | `Ndeg` |
| color | `#` ve büyük harf hex; alfa FF ise 6, değilse 8 hane. `#fff` `#FFFFFF` yazılır. |
| text | `"…"`. Escape'ler sadece `\\`, `\"`, `\{`, `\}`, LF için `\n`, tab için `\t` ve escape kümesi E'nin ([01](01-syntax.md) §5.4) her karakteri için `\u{H}`'dir (büyük harf hex, baştaki sıfırlar yok). Diğer her karakter olduğu gibi yazılır: `\u{41}` `A` yazılır. |
| symbol, path | segment'leri; `qualified` `alias::name` |
| boolean, none | `true`, `false`, `none` |
| interpolation | `{`, ifadenin tek satırlık canonical metni, `}` |
| VAR | `$` ve saklanan ad |

### 4.5 Satır kırma

1. **Biçim karar verir, genişlik değil.** Bir değerin kırılıp kırılmadığını sadece biçimi belirler: eleman sayısı, iç içelik ve bir elemanın kırılıp kırılmadığı. Satır genişliği hiçbir zaman sayılmaz. Aynı değer bu yüzden her zaman aynı satırlara bölünür ve bir değişikliğin diff'i değişen elemanların satırlarında kalır. Printer schema'ya bakmaz.
2. **Container'lar.** Sadece şu construct'lar kırılır:

   | Container | Elemanları |
   |---|---|
   | list: `list` node'u ya da plain list; action listeleri ve `event-declarations` dahil | item'lar; entry'ler |
   | record: `record` node'u ya da plain record; map literal'leri dahil | alanlar |
   | `declarations` | entry'ler |
   | `match` | kollar |

   Başka hiçbir construct kendisi kırılmaz: function çağrılarının, `invoke`'un ve `member-call`'ın argument listeleri, tuple'lar, `repeat` değerleri, operatör zincirleri, lambda'lar ve type'lar (record type'ları ve union'lar dahil). İçlerindeki container'lar kendi biçimlerine göre kırılır.
3. **Tek satırlık bağlamlar.** Key argument'larının ve interpolation'ların içindeki her şey biçimi ne olursa olsun tek satırdır: `logic.when($step in [cart, address, shipping, payment, review])`. Key metni identity'nin parçasıdır (§6.1).
4. **Derinlik.** Container olmayan bir değerin derinliği 0'dır. Bir container'ın derinliği 1 artı alt ağacındaki container'ların en büyük derinliğidir (container yoksa 0); alt ağaç çağrıların, operatörlerin ve `match` subject'inin içini de kapsar: `[1, 2]` 1, `[[1], 2]` 2, `{ a: [{ b: 1 }] }` 3.
5. **Kural.** Container'lar içten dışa karara bağlanır:
   1. İki ya da daha fazla **action item**'ı olan bir list her zaman kırılır. Action item'ı şunlardan biridir: bir action node'u; `prevent`, `stop` ya da `close` symbol'ü; kol değerlerinden biri action item'ı olan bir `match`.
   2. Başka her container sadece şu üç koşulun hepsi tuttuğunda tek satırdır: en çok 4 elemanı vardır, kırılan hiçbir elemanı yoktur ve derinliği en çok 2'dir. Aksi halde kırılır.
   3. Bir eleman, içinde tek satırlık bir bağlamın dışında kırılan bir container varsa kırılır. Bu yüzden değeri kırılan bir kol `match`'ini, değeri kırılan bir entry declaration değerini, kırılan bir item dıştaki list'i kırar.
   4. Boş bir container (`[]`, `{}`) hiç kırılmaz.
6. **Kırılmış düzen.** Açılış (`[`, `{`, ya da `match … {`) fiziksel satırını bitirir. Her eleman kendi satırındadır, açılışı tutan satırdan 2 fazla girintilidir ve arkasından `,` gelir. Kapanış (`]` ya da `}`), açılışı tutan satırın girintisinde yeni bir satır başlatır; construct'ın geri kalanı onun arkasından devam eder: `] else emit c`, `] as $tool`, `})`. Kırılmış düzende süslü parantezin içinde boşluk yoktur; tek satırlık bir container'da sondaki virgül yoktur.
7. **Parametre listeleri.** Bir `data` ya da `action` üyesinin parametre listesi aynı eşiği izler: en çok 4 parametre tek satırdır, 5 ya da daha fazlası aynı düzenle kırılır. Result `)`'ın arkasından gelir: `): stream<Chunk>`.
8. **Tek satırlık yazım.** `format-value(key, value, true)` kırmayı kapatır ([05](05-expressions-types-functions.md) §15.9). Parser iki biçimi de kabul eder, çünkü parantez içindeki satır sonlarını yok sayar ([01](01-syntax.md) §2). Kuralı dosya yazdırma ve `format-value(key, value, false)` uygular.
9. **Örnek.**

   ```
   thing size-menu
     geometry.size.height: match $size {
       xs: 20,
       sm: 28,
       md: 36,
       lg: 44,
       xl: 52,
     }
     appearance.fill.color: $open ? #F5F5F5 : #FFFFFF
     interaction.keyboard.key("Escape"): if $open then [
       set $open = false,
       set $size = md,
     ] else emit dismiss
     state.local: { $open = false, $size: xs | sm | md | lg | xl = md }
     events.custom: [dismiss]
     structure.template: true
     structure.parameters: { $owner: { name: text, tags: list<text> } }
     structure.example: {
       owner: { name: "Ada", tags: ["admin"] },
     }
   ```

   - `match` beş kolu olduğu için kırılır. `state.local` iki entry'li ve derinliği 1 olduğu için tek satırdır; union'ın beş üyesi sayılmaz, çünkü type'lar container değildir.
   - Action listesi iki action'lı olduğu için kırılır; `else` `]`'nin arkasından devam eder.
   - `structure.example`'ın derinliği 3'tür, bu yüzden kırılır. Tek elemanının derinliği 2'dir; o tek satırdır.

### 4.6 Yorumlar

1. `before` satırları node'un hemen üstünde, node'un girintisinde yazılır: `// ` ve metin; boş metin `//`.
2. `after` node'un baş satırının sonuna yazılır: bir boşluk, `//`, bir boşluk ve metin; boş metin sadece `//`. Gövde sahibi bir construct'ın baş satırı gövdeyi açan satırdır; diğerlerinde logical satırın son fiziksel satırıdır. Kırılmış bir değerde bu, son kapanışı tutan satırdır: `] // …`, `] else emit c // …`.
3. `end` satırları node'un gövdesinin son satırından sonra, son child'ın kendi note'larından da sonra, gövdenin girintisinde yazılır.
4. File `head` dosyanın başında, `tail` sonunda, sütun 0'da yazılır. Aralarındaki boş satırlar §4.1'dedir.
5. Hiçbir şey sütunlara hizalanmaz. Yorumun türü korunur: satır sonu yorumu satır sonunda, üstteki yorum üstte kalır.

### 4.7 Örnek

`pages/drafts.dsn`, canonical biçimde:

```
// The drafts screen.
// Autosaves while typing.

thing drafts
  layout.flow: vertical
  layout.distribution.gap: 8
  interaction.keyboard.shortcut("mod+s"): invoke saveDraft(id: $id, title: $title)
  state.local: { $id = "d1", $title = "" } // the open draft
  // autosave half a second after the last keystroke
  logic.when($title, changes): debounce 500ms do invoke saveDraft(id: $id, title: $title)

  thing title
    input.value: $title
    input.type: line
    input.placeholder: "Title"
    accessibility.label: "Title"

  // saves and returns to the title
  thing save
    label: "Save"
    events.on.press: [
      invoke saveDraft(id: $id, title: $title),
      focus @title,
    ] // one step for pointer and keyboard
    structure.instance: button
    // more actions come here
```

Belgede (`{ op: … }` bir `expr` değerinin alanlarını gösterir):

| Node | Değeri |
|---|---|
| `drafts.file` | `{ head: ["The drafts screen.", "Autosaves while typing."], tail: [] }` |
| `drafts.properties["state.local"]` | `{ value: { op: declarations, entries: [{ name: "id", type: none, value: "d1", key: none }, { name: "title", type: none, value: "", key: none }] }, note: { before: [], after: "the open draft" } }` |
| `save.arguments` | `{ label: { value: "Save", note: none } }` |
| `save.properties["events.on.press"].value` | `{ op: list, items: [{ op: invoke, target: "saveDraft", arguments: { id: { op: var, name: "id" }, title: { op: var, name: "title" } } }, { op: focus, thing: { op: thing, name: "title", keys: [] } }] }` |
| `save.properties["structure.instance"].value` | symbol `button` |
| `save.note` | `{ before: ["saves and returns to the title"], after: none, end: ["more actions come here"] }` |

---

## 5. Normal form ve yasalar

### 5.1 Normal form N(d)

N(d) bir belgenin canonical hâlidir. Şunları uygular:

1. **Literal katlama.** Bütün node'ları literal olan bir alt ağaç plain değerdir: plain item'lı `list` ve `record` node'ları, sadece literal parçaları olan bir `text` node'u, bir numeric literal'e uygulanmış unary `-`, ve sol operand'ı (negatif olabilen) bir yüzde, sağ operand'ı işaretsiz bir sayı olan `+`/`-`.
2. **Text parçaları.** Bir `text` node'unda yan yana literal parçalar birleşir; boş literal parçalar düşer.
3. **Sıfır.** Her numeric türde `-0` `0`'dır. `pct = 0` olan bir length `px` sayısıdır.
4. **Unicode.** Değerlerdeki, key'lerdeki ve note'lardaki her text NFC'dir.
5. **Type'lar** §2.6'nın biçimindedir.
6. **Sıra** §3'ün sırasıdır.
7. **Key'ler** canonical key metinleridir.
8. **Note'lar.** Bütün alanları boş olan bir note `none`'dır.
9. **Dangling `else`.** `else`'i olan bir `if`'in `then` item'ı open-tailed ise ([06](06-behavior.md) §2.2) tek item'lı bir listeye sarılır:

   ```
   thing menu-row
     interaction.keyboard.key("Escape"): if $open then [if $nested then emit collapse] else emit dismiss
   ```

N(d) şunları değiştirmez:
- bütün değeri `none` olan bir üye; onu D2112 bildirir;
- shorthand ile leaf'ler arasındaki seçim: `layout.distribution.padding.horizontal: 12` ile `start` ve `end` satırları iki ayrı belgedir ve ikisi de canonical'dır;
- `[a]` ile `a`; ikisi de canonical'dır;
- default'a eşit satırlar, argument'lar, `key`'ler, entry type'ları ve trailing key argument'ları;
- yazıldığı sırayı koruyan her liste, mode satırları dahil.

### 5.2 Yazdırılamayan node'lar

`format-package` bir belgeyi sadece her node'u yazdırılabilirken yazar. Yazdırılamayan bir node taşıyan belge için boş `files` ve `lines` döndürür; `check` o node'u D6204 olarak bildirir ([10](10-diagnostics.md) §4). Yazdırılamayan node'lar:

1. literal biçimi olmayan bir türün plain değeri (§2.2), ya da sonlu olmayan bir sayı;
2. adı kendi token'ına uymayan bir node: NAME olmayan bir thing, alan, parametre, option, mode ya da symbol adı; entry path'i olmayan bir entry adı; scope ya da group path'i olmayan bir path; text olmayan bir `description`, boolean ya da text olmayan bir `deprecated`, düz sabit olmayan bir extension değeri; TYPENAME olmayan bir type adı; VAR gövdesine uymayan saklanan bir değer adı; `key` olarak parse edilmeyen bir property key metni;
3. key'i adına eşit olmayan bir map üyesi (§1.2), ya da canonical key metinleri aynı olan iki property;
4. satır sonu, CR, tab ya da E'nin bir karakterini içeren bir yorum metni; gövde açamayan bir node'da boş olmayan bir `end` (§1.5); bir page thing'inde veya template'in child thing'inde `file`; boş olmayan bir `Manifest.file.head`;
5. gramerin o konumda kabul etmediği bir node: item konumu dışında bir action; kendi key'inin bütün değeri olmayan bir `declarations`, `event-declarations` ya da `repeat`; `data.binding` entry'si dışında bir `member-call`; lvalue biçiminde olmayan bir yazma hedefi;
6. declaration'ı olmayan bir `Contract` ya da `TypeFile`;
7. [01](01-syntax.md) §2'nin iç içelik sınırını aşan bir node.

### 5.3 Yasalar

1. **Parse normal form üretir.** Parse edilen her metin t için `N(parse(t)) = parse(t)`.
2. **Round-trip.** Yazdırılabilir her belge d için `parse-package(format-package(d)).document = N(d)`. Check hataları ve hole'ları olan belgeler buna dahildir.
3. **`fmt`.** Parse edilen her metin için `fmt(t) = format(parse(t))` ve `fmt(fmt(t)) = fmt(t)`. Parse edilmeyen bir metnin `fmt`'si yoktur.
4. **Canonical metin.** `fmt(t) = t` olan metin canonical'dır.
5. **Yerellik.** Bir dosyanın metni sadece belgenin o dosyaya düşen parçasına, dosyanın türüne ve engine'in ontology sırasına bağlıdır. Formatter type'lara, contract'a, template'lere, başka dosyalara ya da satır genişliğine bakmaz; satır kırma sadece değerin biçimine bağlıdır (§4.5). Ontology sırası sadece eklenerek büyüdüğünden var olan canonical metinler yeni bir minor'da canonical kalır.
6. **Kayıpsızlık.** Formatter belgenin tuttuğu hiçbir şeyi düşürmez, eklemez, §3'ün dışında yeniden sıralamaz ve yuvarlamaz: default'a eşit bir argument, default'a eşit bir `key`, isteğe bağlı bir entry type'ı, boş bir note ya da boş bir gövde dahil.

### 5.4 Araçlar

1. `format-package` N(d)'yi yazar ve `lines`'ı döndürür (§6.3).
2. `check`, d ≠ N(d) olan her node için D6202 bildirir; fix-it node'u normal formuyla değiştirir. Editor her komutun sonucunu normal forma getirir, bu yüzden tuttuğu belge hep normal formdadır ve kayıtta kendiliğinden uygulanacak bir D6202 fix'i kalmaz ([10](10-diagnostics.md) §3.4). Parse edilen bir belge D6202 almaz (§5.3 madde 1).
3. `desen fmt` vendor edilmemiş her `.dsn` dosyasını `fmt(t)` ile yazar ([09](09-engine-publish-security.md) §11). Default'a eşit hiçbir satırı silmez ve hiçbir cover'ı değiştirmez.
4. Publish, byte'ları `fmt(t)`'ye eşit olmayan her dosyayı D6201 ile reddeder ([09](09-engine-publish-security.md) §10.1).

---

## 6. Identity

### 6.1 Belge identity'leri

Package içindeki her node'un tek bir identity'si vardır: dosyası, `#` ve dosya içindeki yolu. Metin hiçbir üretilmiş id taşımaz.

| Node | Identity |
|---|---|
| page | `pages/drafts.dsn#page:drafts` |
| canvas placement | `pages/drafts.dsn#page:drafts@placements:card` |
| thing | `pages/drafts.dsn#drafts/save`, `templates/button.dsn#button/label` |
| argument, property | `pages/drafts.dsn#drafts/save@label`, `…#drafts/save@events.on.press`, `…#drafts@interaction.keyboard.shortcut("mod+s")`, `…#drafts@logic.when($title, changes)` |
| declaration entry | `…#drafts@state.local:$title`, `…@data.binding:$drafts`, `…@events.custom:press`, `templates/button.dsn#button@structure.parameters:$label` |
| manifest | `package.dsn#manifest`, `#manifest/option:version`, `#manifest/uses`, `#manifest/uses:ui`, `#manifest/renames:template:chip` |
| contract ve types | `contract.dsn#type:Draft`, `#type:Draft/field:title`, `#type:Draft/key`, `types.dsn#type:Size/alias`, `contract.dsn#data:drafts`, `#action:saveDraft/param:id`, `#action:saveDraft/result`, `#action:saveDraft/option:errors`, `contract.dsn#file`, `types.dsn#file` |
| variables | `variables/color.dsn#color`, `#color/type`, `#color/axis`, `#color/axis/mode:dark`, `#color/scope`, `#color/description`, `#color/deprecated`, `#color/extension:com.acme`, `#color/group:brand`, `#color/group:brand/description`, `#color/entry:brand.primary`, `#color/entry:primary/mode:dark`, `#color/entry:primary/deprecated` |
| sample | `samples/drafts.dsn#drafts`, `#drafts/option:value` |
| asset | dosyanın path'i: `assets/images/logo@2x.png` |
| vendor edilmiş dosya | dosyanın path'i: `packages/ui/templates/button.dsn` |

1. Bir thing'in yolu root'un adıyla başlar ve her child için `/` ve adını ekler. Fill thing'ler sıradan child'lardır.
2. Bir argument ya da property, thing'in identity'si, `@` ve canonical key metnidir. Bir declaration entry'si, üyesinin identity'si, `:` ve entry'nin adıdır; VAR adları `$` ile yazılır.
3. **Kaçış.** Key metinlerinde, entry adlarında, extension key'lerinde, rename yollarında ve copy key'lerinde `%`, `/`, `#`, `@`, `:`, `[` ve `]` sırasıyla `%25`, `%2F`, `%23`, `%40`, `%3A`, `%5B`, `%5D` yazılır. `renames:<kind>:<from>` biçimindeki iki `:` ayırıcıdır.
4. Bir rename node'un identity'sini değiştirir. Bir thing'in rename'i bütün alt ağacının identity'lerini değiştirir.

### 6.2 Runtime identity'leri

Çalışan screen'in runtime kimliği kaynak page'den bağımsızdır: `screens/<screen>.dsn#<screen>` sanal bir runtime adresidir, bir kaynak dosya yolu değildir. Böylece page'i yeniden adlandırmak çalışan screen'in kimliğini değiştirmez. Canvas kimlikleri ve her node'un `source` kimliği gerçek belge konumundan, `pages/<page>.dsn#<thing>` veya `templates/<name>.dsn#<name>` biçiminden başlar. Aşağıdaki copy, örnek, template içi ve embedded adımları uygun başlangıca eklenir.

Mount edilmiş bir thing'in runtime identity'si belge identity'sini genişletir. `CanvasNode.id` (§9) ve semantics node id'leri ([09](09-engine-publish-security.md) §5.9) bu identity'dir.

1. **Copy'ler.** `structure.each` taşıyan bir thing'in adımına `[`, copy key'inin tek satırlık canonical metni (§4.4, §6.1'in kaçışıyla) ve `]` eklenir: `pages/drafts.dsn#drafts/row["d1"]/title`.
2. **Örnekler.** Adı olan bir örnek çizildiğinde ([03](03-things.md) §6, §9.1 madde 1) root'un adımına, bir copy'deki gibi, `[`, örneğin adının tek satırlık canonical metni ve `]` eklenir: `templates/tool-button.dsn#tool-button[active]`, `templates/property-row.dsn#property-row[invalid]/field`. Record biçimindeki ya da örneği olmayan bir root'un adımına bir şey eklenmez. Örnek adımı bir copy key'i gibidir: seviyeyi ve kapsamı değiştirmez (§9.4 madde 2) ve `source`'a girmez.
3. **Template içi.** Bir instance aracılığıyla mount edilen template içi bir thing, instance'ın runtime identity'sine `/.` ve template tanımındaki adını ekler: `pages/drafts.dsn#drafts/save/.label`. İç içe instance'lar ve recursion aynı kuralla devam eder: `…/panel/.frame/.header`, `…/menu/.entry["a"]/.row/.submenu/.entry["b"]`.
4. **Fill thing'ler** host dosyada yazıldıkları için, placeholder'ın altında mount edilseler de belge identity'lerini korur: `pages/prefs.dsn#prefs/panel/save`.
5. **Embedded package'lar.** Bir sub-engine'deki runtime identity'lerinin önünde host thing'in runtime identity'si ve `/+` bulunur: `pages/editor.dsn#editor/preview/+pages/home.dsn#home/list`.
6. `.` ve `+` bir NAME başlatamadığından ve `/` kaçışlı parçalarda hiç çıplak bulunmadığından bu biçimler çakışmaz. Kardeş adları tek (§1.4), mount edilmiş copy key'leri tek ([03](03-things.md) §8.3) ve bir root'un örnek adları tek (D3805) olduğundan runtime identity'leri tektir.

### 6.3 Line map

`format-package`'ın döndürdüğü `lines`, her belge identity'sini `path:line`'a eşler. Line, node'un ilk satırının 1'den başlayan numarasıdır; `before` yorumları hariçtir. Axis mode üyeleri kendi `mode axis: a | b` bildirim satırına eşlenir; entry mode değerleri kendi değer satırını korur. Bir declaration entry'si, değer kırılmışsa (§4.5) kendi satırını, değilse üyesinin satırını alır. Asset'lerin ve vendor edilmiş dosyaların satırı yoktur. `contract.dsn#file` ve `types.dsn#file` dosyanın ilk satırıdır; `renames` bölümünün identity'si `#manifest/renames`'tir. Diagnostic'ler ve PR notları bu eşlemeyi kullanır ([10](10-diagnostics.md)).

---

## 7. Merge

1. `desen merge`, identity'ye göre üç yönlü bir merge'dür: base, ours ve theirs. `.dsn` dosyaları için git'in merge driver'ıdır; komut satırı ve exit kodları [09](09-engine-publish-security.md) §11'dedir. Editor diskte değişen bir dosyayı da aynı kurallarla birleştirir (§11.3).
2. **Node içeriği.** Bir node'un içeriği, kendi identity'si olan alt node'lar hariç bütün alanlarıdır; note'u dahildir. Bir üyenin değeri tek bir içeriktir: bir action değerinin içindeki eşzamanlı her değişiklik o üyede tek bir çakışmadır. Declaration değerleri istisnadır: entry'leri kendi identity'leriyle birleşir.
3. **Node'lar.** Her identity için:
   - bir tarafta değişen, diğerinde değişmeyen node o tarafınkini alır;
   - iki tarafta aynı biçimde değişen node o değeri alır;
   - iki tarafta farklı değişen node bir çakışmadır;
   - bir tarafta silinip diğerinde değişmeyen node silinir; bir tarafta silinip diğerinde değişen node bir çakışmadır;
   - sadece bir tarafta eklenen node eklenir; iki tarafta aynı identity ile farklı içerikle eklenen node bir çakışmadır.
4. **Sıralı listeler.** Yazıldığı sırayı koruyan listelerde (child'lar, type alanları, parametreler, collection entry'leri, declaration entry'leri, event list entry'leri, rename satırları):
   - base'den kalan elemanların sırası, yalnız bir taraf değiştirdiyse o tarafınkidir; iki taraf aynı biçimde değiştirdiyse o sıradır; farklı değiştirdiyse listenin sahibi olan node'da bir çakışmadır;
   - ours'un yeni elemanları ours'taki yerlerinde durur. Theirs'in yeni bir elemanı, theirs'te ondan önce gelen ve sonuçta bulunan en yakın elemanın hemen arkasına, böyle bir eleman yoksa başa girer.

   Canonical olarak sıralanan map'lerde (property'ler, argument'lar, option'lar, `uses`, collection group'ları ve extension'lar) sıra çakışması yoktur.
5. **Rename'ler.** Bir rename node'un identity'sini değiştirir. `desen merge` belgeleri karşılaştırır ve rename görmez: bir tarafta rename, diğer tarafta aynı node'da bir değişiklik "silinmiş ve değişmiş" çakışmasıdır.
6. **Çakışma çıktısı.** Driver çakışan her node'u, iki taraftaki hâliyle ve alt ağacıyla, sütun 0'daki üç işaret satırı arasına yazar: `<<<<<<< ours`, `=======` ve `>>>>>>> theirs`. Her taraf node'unu canonical biçimde, kendi girintisinde yazar; silinmiş taraf boştur. İç içe çakışmalarda dıştaki kazanır. Dosyanın geri kalanı birleşmiş belgenin canonical metnidir. Böyle bir dosya parse edilmez, bu yüzden yanlışlıkla publish edilemez. Driver bir çakışma yazdığında 1 ile çıkar.
7. **Parse edilmeyen taraflar.** Üç version'dan biri parse edilmezse bütün dosya tek bir çakışmadır: işaretler ours'un ve theirs'in bütün metnini sarar.
8. **Bütün dosyalar.** Asset'ler ve `packages/` ile `embedded/` altındaki dosyalar node node birleşmez: bir tarafta değişen dosya o tarafınkini alır; iki tarafta farklı değişen dosya bir çakışmadır. Bir `.dsn` dosyasında driver bu çakışmayı madde 7'deki gibi yazar; diğer dosyaları git'in kendisi ele alır.

---

## 8. Editor

### 8.1 İlkeler

1. Editor Desen'le yazılmış bir app'tir ([decisions.md](../decisions.md) #9). Bir package'ın belgesini state'te tutar, onu açmak ve yeni proje başlatmak dışında (§8.11) sadece komutlarla (§8.3) değiştirir ve diske `format-package` ile yazar. Bir komutu `run-command`, birlikte kabul edilecek komutları atomik `run-commands` ile çalıştırır ([05](05-expressions-types-functions.md) §15.9): komutu bir `desen::Command` değeri olarak verir; komuttan sonraki belgeyi, açık page'i, komutun bıraktığı seçimi ve reddedilen bir komutun nedenini alır, ve state'indeki belgenin yerine dönen belgeyi yazar. Belgenin bir parçasını doğrudan yazmak, örneğin bir `set` action'ıyla ya da `put` ile, komutların geçerliliğini (§8.4), yerini ve normal formunu (§5) atlardı.
2. İnsan tasarımcının arayüzü ve AI agent aynı komutları ve aynı option set'lerini kullanır. Agent'ın arayüzü "typed soru, typed cevap"tır ve modelden bağımsızdır; sağlayıcılar değişse de komutlar ve option set'ler değişmez ([agent.md](../agent.md)).
3. Her komutun veya atomik komut transaction'ının son adayında checker çalışır; transaction'ın ara adayları kabul edilen belge değildir. Checker dosya başına, bir interface graph'ının arkasında önbellekler; bir tuş vuruşu hiçbir zaman yeniden parse'a yol açmaz.
4. Editor vendor edilmiş içeriği salt okunur gösterir ve hiç değiştirmez.
5. Desen App bir `desen::Package`'ı bu bölümün komutlarıyla, `run-command` veya atomik `run-commands` üzerinden düzenler ([05](05-expressions-types-functions.md) §15.9). Metin girişli satırlar, araçlar ve panellerin yerleşimi gibi arayüz kararları sadece app'e aittir ve dil kuralı değildir ([sürüm 1](../../apps/desen-app/docs/version-1.md)). Bu bölüm genel belge düzenleme modelini tanımlar.
6. **Normatif ve geçici kurallar.** Komut seti (§8.3), option set'leri (§8.5, §8.6), geçerlilik (§8.4), history (§8.8) ve canvas yalıtımı (§9.1–§9.3) normatiftir. Desen App'in UX davranışları Desen App arayüzü olgunlaşana kadar geçicidir (provisional): açılış page'i (§8.2), etiket slug'ları (§8.7 madde 3), canvas'ta isabet ve çift tıklamayla instance'ın içine girme (§9.4) ve benzerleri. Geçici kurallar `> Geçici` notuyla işaretlidir.
7. **Açık satırlar.** Editor tasarımcının açıkça yazdığı bir satırı hiçbir zaman kendiliğinden silmez; özellikle bir instance override'ını ([03](03-things.md) §11). Bu kural normatiftir; ayrıntısı §8.10 madde 3'tedir.

### 8.2 Page, template çalışma alanı ve seçim

1. **Page.** Page, sıfır ya da daha çok bağımsız üst düzey thing taşıyan çalışma alanıdır. Screen veya template değildir; otomatik thing doğurmaz. Canvas her üst düzey thing'i ve onun örneklerini çizer (§9.5). Screen page'deki bir thing'in rolüdür. Template page'den bağımsız, `templates/` altında saklanan tekrar kullanım tanımıdır; kendi çalışma alanında açılır ([03](03-things.md)).
2. Komutların `page` alanı açık çalışma alanını adlandırır: page veya bağımsız template dosyası. Template çalışma alanı bir `Page` belgesi değildir. Açılışta entry screen'in bulunduğu page açılır; entry yoksa ada göre ilk page, page yoksa ada göre ilk template; ikisi de yoksa hiçbiri. Bu açılış page'idir. Açık page silinirse açılış page'i açılır ve seçim `none` olur, başka bir page'in thing'i seçili olsa da. `run-command` girişte `page: none` değerini açılış page’i olarak yorumlar; sonuçta açık page’in gerçek dosya yolunu verir. Sonuç `page` yalnız hiç page veya template kalmadıysa `none`’dır ([05](05-expressions-types-functions.md) §15.9).

   > Geçici: Madde 2, Desen App arayüzü olgunlaşana kadar geçici UX davranışlarıdır (§8.1 madde 6).
3. **Seçim** en çok bir node'dur: açık page'in bir canvas node'u (runtime identity'siyle, §6.2), bir belge thing'i (belge identity'siyle, §6.1), bir declaration node'u (bir type, bir contract üyesi, bir collection, bir sample ya da manifest), yazılmış bir kaynak alt-node'u, property/argument satırı veya declaration entry'si (§6.1) veya `none`. Belge thing'i seçimi canvas node'u olmayan thing'ler içindir: kaynağı editor'de boş olan bir `structure.each`'in, mount edilmemiş bir ancestor'ın ya da çözülmeyen bir instance'ın altındakiler (§9.1).
4. **Düzenlenen node ve dosya.** Seçili bir canvas node'unun düzenlenen node'u `source`'udur: onu tanımlayan belge thing'i. Seçili bir belge thing'inin veya yazılmış kaynak node'unun düzenlenen node'u kendisidir. Kaynak satırının dosyası açık page'den ayrıdır; başka template'in satırı seçiliyken düzenlenen çalışma alanı o template'tir. Page/template olmayan bir declaration dosyası açık page'e geri düşmez. Yerel source identity aynı native index'ten gelir; yazılmamış default satır seçilmez. Düzenlenen dosya, düzenlenen node'un dosyasıdır; seçim yokken açık page'in dosyasıdır. Template içi bir node'u düzenlemek bağımsız template dosyasını değiştirir ve değişiklik o template'in bütün instance'larına yansır.

   Bir page'in bütün örnekleri aynı belge thing'lerinden çizilir; bir canvas node'unun `source`'u örneği taşımaz. Bu yüzden hangi örnekte seçilirse seçilsin düzenlenen node aynıdır ve bir satırı değiştirmek her örneğe yansır. Örneklerin kendisi root'un `structure.example` satırının değeridir ve o satırla düzenlenir. Arayüz seçilen çizimin örnek bağlamını ayrıca tutabilir: örneğin argument/state/forced alanını değiştirmek root'un bu satırını, ortak property değiştirmek kaynak Thing'in kendi satırını yazar. Örnek dalı belge Thing'i değildir; kendi kaynak alt ağacını göstermesi belgeye katman eklemez.
5. **Seçimin korunması.** Bir thing'i seçmek, onun açık page'deki ilk canvas node'unu (§8.5 `select.target` sırasıyla, yani onu çizen ilk örnekte), yoksa belge thing'ini seçmektir. Seçim her komuttan sonra şöyle güncellenir:
   - `add` yeni thing'i seçer; canvas node'u olmayan bir parent'ın içine eklenen thing bu yüzden belge thing'i olarak seçilir;
   - komut seçili node'un ya da bir ancestor'ının identity'sini değiştirirse (`rename`, `move`) seçim aynı node'u yeni identity'siyle izler;
   - seçili canvas node'u artık yoksa, örneğin `structure.each` source'u editor'de boşaldığı, thing copy'lere ayrıldığı ya da bir ancestor'ın `existence.mounted`'ı false olduğu için, `source`'u olan thing seçilir;
   - seçili bir belge thing'inin canvas node'u olursa seçim onun ilk canvas node'una geçer;
   - seçili node silindiyse seçim `none` olur.

### 8.3 Komutlar

Proje açmak ve yeni proje başlatmak (§8.11) dışında her editor işlemi aşağıdaki komutlardan biridir. Komutlar hedeflerini identity'leriyle adlandırır (§6). S düzenlenen kaynak node'dur (§8.2 madde 4). `editedThing` bunun yalnız gerçek Thing görünümüdür; seçili kaynak satırı ya da declaration için başka dosyadan Thing uydurulmaz. Thing seçiliyken `set(p, v)`, `set(S@p, v)`; `remove(p)`, `remove(S@p)` kısa yazımıdır. Bir kaynak satırı seçiliyken tam satır identity'si hedef olur; satır identity'sine ikinci `@p` eklenmez. Düzenlenen node yokken, yani seçim `none` iken, hiçbir `set` ya da `remove` hiçbir option set'inde yoktur.

| Komut | Parametreler | Etki |
|---|---|---|
| `open(page)` | bir page veya template dosyası | çalışma alanını açar ve seçimi kaldırır |
| `select(target)` | bir canvas node'u, bir belge thing'i, bir declaration veya yazılmış kaynak node'u (§8.2) ya da `none` | tek native seçimi değiştirir; belgeyi değiştirmez |
| `add(placement, name)` | bir placement; isteğe bağlı bir ad | satırsız bir `thing <ad>` doğurur ve onu seçer (§8.2 madde 5); ad verilirse ad kurallarına uyar, kardeşleri arasında benzersizdir ve alınmış bir ad numaralandırılmaz, komut reddedilir; ad yoksa engine'in adı (§8.7) |
| `set(target, value)` | değer tutan bir node; bir değer | değeri yazar; node yoksa oluşturur |
| `remove(target)` | değer tutan, var olan bir node | node'u siler |
| `duplicate(target)` | bir thing | alt ağacının kopyasını onun hemen arkasına kardeş olarak ekler |
| `move(target, placement)` | bir thing, ya da sıralı bir eleman | taşır |
| `delete(target)` | bir thing, bir page veya template dosyası, bir type, bir contract üyesi, bir collection ya da bir asset | siler |
| `create(kind, name, type)` | `page`, `template`, `type`, `contract-type`, `data-member`, `action-member` ya da `collection`; bir ad; `data-member`, `action-member` ve `collection` için bir type, diğerlerinde `none` | bir declaration ve dosyasını oluşturur; `page` için boş page'i, `template` için bağımsız tanımı `open` gibi açar |
| `place(target, x, y)` | page'deki üst düzey thing identity'si; sonlu iki number | page'in canvas placement'ını yazar; geometry'ye dokunmaz |
| `set-entry(target)` | bir screen adı ya da `none` | manifest entry'yi yazar ya da kaldırır; seçim ve açık page korunur |
| `add-asset(folder, name, variant, file)` | `images`, `vectors` ya da `fonts`; bir ad; bir variant ya da `none`; bir dosya | bir asset ekler |
| `rename(target, name)` | adı olan bir node; yeni ad | yeniden adlandırır ve referansları yeniden yazar (§8.10) |
| `fix(diagnostic, index)` | bir diagnostic; fix-it'lerinden birinin sırası | fix-it'in edit'lerini uygular ([10](10-diagnostics.md)) |
| `undo()`, `redo()` | — | §8.8 |

**Değer tutan node'lar**, yani `set` ve `remove`'un hedefleri. Hedef node'un §6.1'deki tam identity'sidir; aşağıdaki `S@p` yazımlarında S gerçek Thing'dir, seçili bir satırın identity'si değildir:

| Node | Hedef | Değeri |
|---|---|---|
| bir thing'in argument'ı ya da property'si | `S@label`, `S@appearance.fill.color`, `S@interaction.keyboard.key("Enter")` | bir belge değeri (§2) |
| bir declaration entry'si | üyenin hedefi, `:` ve entry'nin adı: `S@state.local:$x`, `S@state.derived:$empty`, `S@state.persistence:$filter`, `S@state.history:$selection`, `S@structure.parameters:$label`, `S@data.binding:$drafts`, `S@events.custom:press` | tek entry'lik bir declaration değeri: `{ $x = 0 }`, `{ $draft: Draft? }`, `[press]`; `set` sadece o entry'yi yazar |
| bir type'ın alanı, `key`'i, `alias`'ı | `contract.dsn#type:Draft/field:title`, `#type:Draft/key`, `types.dsn#type:Size/alias` | bir type node'u; bir alan adı; bir type node'u |
| bir contract üyesinin parametresi, result'ı, option'ı | `contract.dsn#action:saveDraft/param:id`, `…/result`, `…/option:errors` | bir type node'u; bir type node'u; bir belge değeri |
| bir collection'ın type'ı, axis'i, scope'u, entry'si, bir entry'nin mode değeri | `variables/color.dsn#color/type`, `#color/axis`, `#color/scope`, `#color/entry:primary`, `#color/entry:primary/mode:dark` | bir type node'u; `{ name: symbol, modes: list<symbol> }`; `{ strict: boolean, paths: list<path> }`; bir belge değeri; bir belge değeri |
| bir collection'ın, group'un ya da entry'nin metadata satırı | `#color/description`, `#color/deprecated`, `#color/extension:com.acme`, `#color/group:brand/description`, `#color/entry:primary/deprecated` | bir text; bir boolean ya da text; düz bir sabit ([02](02-package.md) §8.11) |
| bir sample option'ı | `samples/drafts.dsn#drafts/option:value` | bir belge değeri |
| manifest'in `entry` option'ı, bir `uses` entry'si | `package.dsn#manifest/option:entry`, `#manifest/uses:ui` | bir screen adı; bir pin metni |

Kısa yazımda bir declaration entry'si de S'siz adlandırılır: `set(state.local:$x, { $x = 0 })`, `remove(events.custom:press)`.

**Komut değeri.** Desen'le yazılmış bir editor bir komutu `desen::Command` record'u olarak `run-command`'a verir ([05](05-expressions-types-functions.md) §15.9). `op` komutun adıdır; komutun kullanmadığı alanlar `none`'dır. Hedefler §6.1'in identity'leridir ve bir page dosyasıyla adlandırılır; değerler metin değil, belge değerleridir (§2).

```
type Command
  op: open | select | add | set | remove | duplicate | move | delete | create | place | set-entry | add-asset | rename | fix | undo | redo
  target: text? // the target's identity (§6.1); a page by its file
  placement: { at: area | inside | before | after, target: text }? // item 4; area names a page by its file
  value: any // set's value, a document value (§2)
  kind: (page | template | type | contract-type | data-member | action-member | collection)?
  name: text? // add's, create's and rename's name; none: the engine's name (§8.7)
  type: any // create's type node (§2.6)
  folder: (images | vectors | fonts)?
  variant: text?
  file: file?
  diagnostic: desen::Diagnostic?
  index: number?
  x: number? // place, or add of an independent page root
  y: number? // place, or add of an independent page root
```

Örnekler: `{ op: set, target: "pages/home.dsn#home/save@label", value: "Save" }`, `{ op: add, placement: { at: inside, target: "pages/home.dsn#home/list" } }`, `{ op: open, target: "pages/chip.dsn" }`.

1. **Yer.** `set` yeni bir node'u canonical yerine koyar: canonical sıralı map'lerde sırasına (§3), yazıldığı sırayı koruyan listelerde sona. Yeni bir mode değeri axis sırasındaki yerine girer.
2. **Biçim değişimleri.** Bir collection entry'sine tek değer yazmak onu tek değer biçimine çevirir; var olmayan entry sona eklenir. Bir mode değeri yazmak onu mode başına biçime çevirir; diğer mode'lar önceki tek değeri alır. Axis'e yeni mode listesi yazmak kalan mode'ların satırlarını korur, kalkanlarınkini siler ve her yeni mode'a entry'nin ilk korunan mode değerini kopyalar; axis'i `remove` etmek her mode başına entry'yi ilk mode değeriyle tek değer biçimine çevirir. Bir mode değeri tek başına `remove` edilmez, axis değiştirilir; collection'ın type'ı kaldırılmaz. Bir group'un metadata'sını yazmak group'u yoksa oluşturur; `remove(#c/group:p)` group'u siler. Bir type'a `alias` yazmak alanlarını, bir alan yazmak `alias`'ını siler.
3. **Salt okunur hedefler.** `version`, `engine`, `renames` ve vendor edilmiş her node'u sadece araçlar yazar ([02](02-package.md) §5.3, §5.5, §6.2). Bunlardan birini yazan/silen ya da var olmayan bir hedefi adlandıran bir düzenleme komutu hiçbir option set'inde yoktur; verilirse reddedilir ve belge değişmez. Yerel, yazılmış salt okunur satırın seçilmesi yazma değildir.
4. **Placement'lar.** `inside(T)`: T'nin son child'ı. `before(S)`, `after(S)`: S'nin hemen önü ya da arkası. `area(page)`: page'in üst düzey thing listesinin sonu; template çalışma alanında `area` gerçek template root'unun son child'ıdır ve yeni root yaratmaz. Page parent değildir. Page'deki üst düzey thing'ler `before` ve `after` ile birbirlerinin yanına yerleştirilebilir. Template root'u tek tanımdır; taşınmaz, yanına root eklenmez. Template içine child eklemek veya taşımak `inside` ile yapılır. Thing başka bir page’e taşınabilir; page bir scope oluşturmaz. Bağımsız bir root başka page’e taşındığında rolü, alt ağacı ve yazılmış canvas placement’ı korunur. Bir child alt ağacı başka bağımsız ağaca taşınacaksa, kaynak root’un `structure.example` değeri bu alt ağacına state veya forced override ile başvuruyorsa taşıma açıkça reddedilir; örnek kendi kapsamının dışına başvuramaz. Aynı ağaç içindeki taşımada örnek yolları yeniden yazılır. Sıralı elemanlar (type alanları, parametreler, collection entry'leri) sadece kendi container'larının içinde `before` ve `after` ile taşınır. Bir collection entry'sinin placement hedefi aynı collection'ın başka bir entry'sidir: `move(variables/space.dsn#space/entry:4, before(variables/space.dsn#space/entry:2))`; entry'lerin yazıldığı sıra değişir, `inside`, `area` ve başka bir collection'ın entry'si reddedilir.

   `add` record'unda `x` ve `y` birlikte verilebilir: yeni bağımsız page root'u bu workspace koordinatlarında oluşturulur. İkisi de sonlu sayı olmalıdır; birinin eksik olması veya eklenen Thing'in bağımsız page root'u olmaması komutu reddeder ve hiçbir Thing eklenmez. Alanlar verilmezse mevcut `add` davranışı sürer. Sonuç ayrı `add` ve `place` işlemleriyle aynıdır; tek belge düzenlemesi ve tek sonuç kontrolü yapılır. Koordinatlar geometry satırlarına yazılmaz (§8.10).

5. **İskeletler.** `create` şunları yazar:

   | kind | Yazılan |
   |---|---|
   | `page` | `pages/<name>.dsn`: `page <name>`; thing yoktur |
   | `template` | `templates/<name>.dsn`: `thing <name>` ve `structure.template: true`; geometry yoktur |
   | `type`, `contract-type` | `types.dsn`'e ya da `contract.dsn`'e `type <Name>`, alansız bir record |
   | `data-member`, `action-member` | `contract.dsn`'e `data <name>(): <type>` ya da `action <name>(): <type>`, ve `samples/<name>.dsn`: `sample <name>` |
   | `collection` | `variables/<name>.dsn`: `variables <name>: <type>` ve tek entry'si `entry-1`, değeri type'ın zero value'su ([05](05-expressions-types-functions.md) §2.3); zero value'su belge değeri olarak yazılamayan bir type'ta entry'siz |

   Type taşıyan declaration alanlarına `set` gerçek type node'u yazar. Bu node `parse-type("map<file>").value` ile veya §2.6'daki belge yapısıyla oluşturulur. `contract.dsn#action:submit/param:files`, `#action:submit/result` ve `#type:Receipt/field:id` aynı genel komut yolunu kullanır; application'a özel bir yazma yolu yoktur. `option:errors` gibi alanların değeri ordinary member value'dur. Bir field yazmak alias biçimini record'a, alias yazmak record'u alias'a çevirir; alias dönüşümünde record field'ları ve `key` kalkar. Üye oluşturulurken boş sample aynı atomik komuta dahildir. Eksik veya yanlış type node'u bütün komutu reddeder.

   Geliştiricinin önce başladığı akışta editor bir üyeyi result'u `any` olan bir taslak olarak ekler ([04](04-state-data-contract.md) §11.4). Böyle bir üye yayınlanabilir: D4008 bir uyarıdır ve tasarım result'un alanlarını dinamik okur. Result'a `any` olmayan bir type yazmak (`set`) onu sıradan bir üye yapar. Type'ların geliştiricinin tarafından gelmesi sonraki bir özelliktir.
6. **Silme.** Son üst düzey thing'i silmek page'i silmez; ilgili placement da kaldırılır. `delete` bir page'in dosyasını, bir contract üyesinin sample'ını da siler. Son declaration'ı silinen `contract.dsn` ya da `types.dsn` file note'uyla birlikte kalkar. `delete` bir collection'ı dosyasıyla siler; onu okuyan `var()`'lar D1104 olur ve komutu engellemez (§8.4 madde 2).
7. **Kopya ve taşıma adları.** `duplicate`'in kopyası, ve yeni kardeşleri arasında adı çakışan taşınmış bir thing, adına en küçük boş `-<n>` ekini alır (n ≥ 2); referansları §8.10'daki gibi yeniden yazılır. Kopyanın alt ağacı adlarını korur.
8. **Instance kurmak.** Required parameter'ları olan bir T template'i için de `set(S@structure.instance, T)` sunulur. Komut, S'de argument'ı olmayan her required parameter için bir argument da yazar:
   1. değeri T'nin ana örneğinin argument'larındaki alanıdır ([03](03-things.md) §6 madde 1, 3); alan yoksa, ya da instance recursive'se (alt madde 3), parameter type'ının zero value'sudur ([05](05-expressions-types-functions.md) §2.3). Literal biçimi olmayan bir zero value onu üreten sabit çağrıyla yazılır (§2.2 madde 3): `time("1970-01-01T00:00:00Z")`;
   2. bir `bind` parameter'ının argument'ı bir sabit değil, bir lvalue'dur ([03](03-things.md) §4.3). Bu argument'lar ve ne alanı ne zero value'su olan parameter'larınki, komutun değeriyle birlikte değer kurmayla (§8.6) kurulur; seçenek bu argument'lar tamamlanabildiğinde sunulur (§8.6 madde 4). Değer kurucu bu argument'ları komuta katmadıysa komut yerel geçerli değildir ve reddedilir; argument'sız instance D3001 doğururdu (§8.4 madde 6);
   3. **Recursive instance.** Komut bir recursion kuruyorsa, yani S'nin bulunduğu template T'nin kendisi ya da T'nin gövdesinden instance'larla ulaşılan bir template'se ([03](03-things.md) §10), `structure.example` kullanılmaz ve değer zero value'dur. Örnekler tanımın editörde çizimi içindir; her seviyede tekrarlansaydı template çalışma alanı data'dan bağımsız olarak derinlik sınırına (R7204) kadar iç içe çizilebilirdi. `[]` gibi bir zero value recursion'ı ilk seviyede bitirir.

   Komut S'nin var olan argument'larına dokunmaz ve hiçbirini silmez (§8.1 madde 7). Geçerliliği satırın ve argument'ların birlikte oluşturduğu sonuca göre değerlendirilir (§8.4 madde 6); argument'lar da aynı history adımındadır.
9. Agent'ın `done` seçimi bir editor komutu değildir; agent protokolüne aittir ([agent.md](../agent.md)).

### 8.4 Geçerlilik

1. **Yerel geçerlilik.** Bir komut şu iki koşulda kabul edilir:
   - değeri, key'i ve adı hatasız parse edilir (`parse-value`, `parse-key`; bir thing adı bir NAME'dir, [01](01-syntax.md) §4.1);
   - komuttan sonra checker, komutun yazdığı node'lar ve onların içi için D6203 dışında yeni bir hata bildirmez.

   Kabul edilmeyen bir komut belgeyi değiştirmez; nedeni diagnostic'leriyle gösterilir.
2. Komutun başka node'larda doğurduğu hatalar komutu engellemez. Örneğin bir state'i silmek onu okuyan satırlarda hata doğurur; belge hatalarıyla çalışmaya devam eder (§11) ve publish her hatayı engeller.
3. **Global geçerlilik.** Option set'lerdeki her seçenek global geçerlidir: uygulandığında belgeye hiçbir yeni hata eklemez ([schema/00](schema/00-model.md) §15.1). Agent sadece seçeneklerden seçtiği için geçersiz bir package üretemez ve olmayan bir property uyduramaz.
4. Yeni hata, komuttan önce olmayan bir (kod, hedef identity'si) çiftidir. Uyarılar geçerliliği etkilemez.
   - Komutun taşıdığı identity'ler (rename, move, silme) karşılaştırmada izlenir: node'uyla birlikte taşınan bir hata yeni değildir, silinen node'un hatası düşer.
   - Identity'si olmayan bir diagnostic'in hedefi dosyasıdır; komut o dosyaya yazdıysa hata komutun yazdıklarına sayılır.
5. Tek istisna hole'dur: bir değer kurucusu hole bırakabilir (D6203) ve komut yine yerel geçerlidir. Agent hole'lu bir değer yazmaz (§8.6).
6. **Bütün komut.** Birden çok node yazan bir komut tek bir birimdir: iskeletler (§8.3 madde 5), `set(structure.instance, T)`'nin argument'ları (§8.3 madde 8), bir rename'in yeniden yazdığı referanslar (§8.10 madde 5). Yerel ve global geçerlilik ara durumlara değil komutun bütün sonucuna bakar; kabul edilmeyen bir komutun hiçbir parçası yazılmaz. Örneğin argument'sız bir `structure.instance` satırı tek başına D3001 doğururdu; komut argument'larıyla birlikte değerlendirildiği için geçerlidir.
   `run-commands` birden fazla ordinary komutu aynı atomik sınır içinde yürütür. Komutlar önceki komutun adayına uygulanır; yalnız son aday kontrol edilir. Bu, kullanılmadan önce hata veren contract type'ı ve onu kullanan üyeyi birlikte kurar. Kontrol veya yapısal işlem reddedilirse hiçbir komut kabul edilen belgeyi değiştirmez. Son checker reddinin aday belgesi ayrı `draft` alanında tutulabilir; düzenleme arayüzü onu gösterip komut ekleyebilir. Tasarımcı Apply ile geçerli transaction'ı tek belge/history adımı olarak kabul eder. `check` ve publish bütün olağan hata kurallarını korur.

7. **Referanslar.** Global geçerli bir komut, yani her seçenek ve tamamlanan her serbest giriş (§8.6 madde 12), var olan bir `@name`'in adlandırdığı thing'i değiştirmez. Yeni bir ad bir referansı sessizce kendine çekiyor ya da belirsizleştiriyorsa (D1002) komut sunulmaz ve tamamlanmaz. Hiçbir şeyi adlandırmayan bir referansın bir thing'i adlandırmaya başlaması engel değildir. Komutun kendisinin sildiği ya da üzerine yazdığı bir referans bu kurala girmez: bir satırı kaldırmak ya da değerini değiştirmek satırdaki `@name`'lerin adlandırdığı thing'i değiştirmez, onları belgeden çıkarır.

### 8.5 Option set'ler

Her komut parametresinin değeri, engine'in o anki belgeden ve `data.schema`'dan ürettiği sonlu bir kümeden gelir. Bir seçenek sadece global geçerliyse ve belgeyi değiştiriyorsa kümeye girer: bir node'a şimdiki değerini yazan `set` ya da şimdiki adını veren `rename` sunulmaz.

| Parametre | Seçenekler |
|---|---|
| `open.page` | bütün page'ler, ada göre |
| `select.target` | açık page'in canvas node'ları örnek/pre-order sırasında ve kaynak Thing'leri belge sırasında (§8.2); diğer yerel yazılmış kaynak node'ları dosya/identity sırasında, aynı native index'ten; `none`. Şimdiki seçim sunulmaz; yazılmamış default satır ve örtük `structure.each` alias'ı kaynak seçeneği değildir. Yazılmış `as $x, $i` alias'ları gerçek span'larıyla sunulur. |
| `add.placement` | `area(düzenlenen çalışma alanı)`; aynı dosyadaki her thing için `inside`; her thing için `before` ve `after` |
| `set.target` | iki grup ([schema/00](schema/00-model.md) §15.7). **Var olan satırlar:** düzenlenen node'un var olan değer tutan node'ları (argument'lar, property'ler, declaration entry'leri), canonical sırayla; bir node, şimdiki değerinden farklı ve global geçerli bir değer alabiliyorsa. **Yeni satırlar:** bir thing için property seçimi, instance'ta henüz verilmemiş parameter'lar (`arguments`) ve keyed path'lerin key kısmı ([schema/00](schema/00-model.md) §15.6); declaration node'ları için eklenebilecek alan, parametre, entry ve mode değerleri. Düzenlenen node yokken boştur. |
| `set.value` | §8.6 |
| bir collection’ın `scope` node’unun `set.value`’su | En az iki segmentli her schema path’i: onda ya da altında collection’ın T’sini alan token satırı olmalı ([02](02-package.md) §8.10) ve scope’un yazdığı path’te veya altında olmamalı. Seçenek yazılmış path’lere eklenir, strict korunur; scope yokken tek path ve strict olmayan değer sunulur. Ontology sırası ve normal global geçerlilik yargısı kullanılır. |
| `remove.target` | var olan satırlar grubu. Düzenlenen node yokken boştur. |
| `duplicate`, `move`, `delete` hedefi | düzenlenen dosyanın bütün thing'leri; `delete` için ayrıca page'ler, type'lar, contract üyeleri, collection'lar ve asset'ler |
| `move.placement` | `add.placement` gibi, hedefin kendi alt ağacı hariç |
| `create.kind` | `page`, `type`, `contract-type`, `data-member`, `action-member`, `collection`; yayınlanacak library'nin kısıtları [02](02-package.md) §5.4'tedir |
| `place.target` | açık page'in üst düzey thing'leri |
| `set-entry.target` | required parameter'ı olmayan screen'ler, ada göre; `none` |
| `create.type`, type değerleri | type kurucusu: built-in type'lar, package ve dependency type'ları, symbol union'ları, record'lar, `list`, `map` ve optional. Handle ve source type'ları parça parça kurulmaz; her biri tek bir seçenektir: "M contract action'ının result'unun handle'ı" (`handle<R>`, R M'nin yazıldığı gibi result type'ı, örneğin `stream<Chunk>`), "S system request'inin result'unun handle'ı", timer'lar için `handle<none>`, ve "M data üyesinin source'u" (`source<R>`). Böylece type `handle<S> ≤ handle<T>`'nin istediği eşdeğerliği kendiliğinden taşır ([05](05-expressions-types-functions.md) §3.5). Bir contract konumunda sadece data type'ları sunulur. |
| `events.custom` entry'sinin payload'ı | "payload yok"; package'ın ve dependency'lerin record type'ları; yeni bir record type, alan alan: alan adı §8.7'den, alan type'ı type kurucusundan. Payload bir record'dur (D3601, [05](05-expressions-types-functions.md) §3.4). |
| `rename.target` | adı olan node'lar: düzenlenen dosyanın bütün thing'leri, declaration entry'leri ve `structure.each` alias'ları (§8.10 madde 5); page'ler, type'lar ve alanları, contract üyeleri, collection'lar ve entry'leri, asset'ler |
| `create.name`, `rename.name` | engine'in adı (§8.7), hiçbir model çağrısı olmadan; insanın komutunda varsayılan budur. Ad kurallarına uyan anlamlı bir ad da seçenektir. Agent çıktısında anlamlı ad politikası [agent.md](../agent.md) madde 5'tedir; ad agent modelinin kendisinden veya text model'den gelebilir. `rename`'de engine'in adı, node'un kendi adı yok sayılarak hesaplanır ve şimdiki addan farklıysa sunulur (§8.7 madde 2) |
| `add-asset.file` | kullanıcının editor'e verdiği dosyalar |
| `fix` | var olan diagnostic'lerin fix-it'leri |

`set` bir keyed path'in key'ini path ve seçilen key kısmıyla adlandırır: `set(interaction.keyboard.key("Enter"), …)`.

Düzenlenen çalışma alanı seçimin gerçek source dosyasından bulunur; seçim yokken açık page kullanılır. Bir declaration dosyası page/template değilse Thing placement seçeneği üretilmez. Not taşıyan boş `placements: {}` printer'ın aynı yazılmışlık kuralıyla index'te kalır; yalnız eksik satır atlanır. Structural index mevcut native printer'ın visited, lexical identity ve MAX_NESTING denetimini paylaşır; malformed cyclic/shared IR sınırsız yürütülmez. Arena compaction yalnız erişilemeyen storage’ı çıkarır; geçersiz child/shared/cycle kenarını sessizce silerek yazılabilir bir belgeye dönüştürmez. Bu native Rust sınırıdır; transport'un canonical belge önkoşulu sürer.

`open` ve `select` belgeyi değiştirmez; onlarda ölçüt editor'ün durumudur: açık page'i ya da seçimi değiştirmeyen seçenek sunulmaz.

**Etiketler.** Her seçeneğin kümesinde tek olan bir etiketi vardır:
- komutlar adlarıyla, page'ler dosyalarıyla, thing'ler belge identity'leriyle;
- placement'lar `area(…)`, `inside(…)`, `before(…)`, `after(…)` ile;
- satırlar key metinleriyle, property ağacının kademeleri `<path>.*` ile (`appearance.*`, `arguments.*`);
- değerler tek satırlık canonical metinleriyle;
- serbest girişler `<text>`, `<number>`, `<length>`, `<duration>`, `<angle>`, `<color>`, `<fraction>`, `<name>` ile.

### 8.6 Değer kurma

1. Bir `set`'in değeri tek bir seçim olabileceği gibi kademe kademe kurulan bir ifade de olabilir. Kurulan değer belgede değil, editor'ün seçim durumunda durur; açık her parça bir hole'dur.
2. Her hole'un beklenen bir type'ı ve bir kapsamı vardır. Kapsam, hole'un site'ında görünen adlardır ([05](05-expressions-types-functions.md) §6.1): `existence.mounted` dahil her property değerinde thing'in ve ancestor'larının `structure.each` alias'ları ve ancestor'ların declaration'ları da görünür. Seçenekleri önce facet'in sabit ve token seçenekleri, sonra ifade türleridir ([schema/00](schema/00-model.md) §15): state ya da parameter, capability'nin runtime değeri, thing referansı, operatör, function çağrısı, koşul, `match`, metin şablonu, list ya da record kurma, ve action slot'larında action. Bir tür seçilince parçaları aynı kurallarla, kendi beklenen type'larıyla sorulur.

   Sabit isteyen bir konumda (parameter default'ları, `structure.example`, variables değerleri) sadece sabit kuran türler sunulur: literal'ler, token'lar, list ve record kurma, ve sabit çağrılar, yani argument'ları sabit olan saf function çağrıları, örneğin `time("2026-01-01T00:00:00Z")` ([05](05-expressions-types-functions.md) §5.9).
3. **Değişken uzunluk.** List elemanları, record alanları, declaration entry'leri, `match` kolları ve action listesi item'ları "bir tane daha ekle" ya da "bitir" seçimiyle kurulur.
4. **Tamamlanabilirlik.** Engine bir seçeneği, "bitir" dahil, sadece değer onunla hatasız ve satırın şimdiki değerinden farklı olarak tamamlanabiliyorsa sunar (§8.5). Örneğin bir guard `match` için "bitir", son kol `_` olmadan sunulmaz. Konulu bir `match`'te "bitir", kollar subject'in type'ını kapsadığında `_` olmadan da sunulur: `structure.each: [sm, md, lg]`'nin alias'ı `sm | md | lg` type'lıdır ([05](05-expressions-types-functions.md) §5.5), bu yüzden üç kolu olan bir `match $item { … }` `_` istemez. Bu yüzden tamamlanan değer global geçerlidir.
5. Agent değeri bütün hole'ları dolunca `set` ile yazar.
6. **Token'lar ve ölçekler.** Engine'in ayrılmış ölçek adları kataloğu yoktur. Type'ı hole'a uyan token'lar, scope ve strict kuralıyla, seçenektir ([02](02-package.md) §8.10, [schema/00](schema/00-model.md) §15.2); bir number ya da length collection'ının entry'leri onun adımlarıdır. Satırları ölçeklere collection'ın kendi `scope` satırı bağlar; schema satırları collection adı yazmaz. Package'ta hiç token yokken sunulacak değerler açık bir sorudur ([schema/00](schema/00-model.md) §15).

   **Mode'lar.** `modes` facet'li bir satırda (`state.mode`, [schema/04](schema/04-state-logic-data.md)) seçenekler, package'ın collection'larının bildirdiği her axis'in her mode'udur: axis'ler onları bildiren ilk collection'ın ad sırasıyla, mode'lar axis sırasıyla. Her seçenek satırın literal map'ine o axis'i o mode'la yazar; satırın literal map'i yoksa tek girdili bir map'tir. Diğer değerler gibi yargılanır; satırın şimdiki değeri sunulmaz.

   > Geçici: Satırın type'ı `number`, `length`, `duration`, `angle`, `color` ya da `desen::Flex` kabul ediyorsa, facet'in sabit ve token seçeneklerinden sonra her tür için bir serbest giriş sunulur (`<number>`, `<length>` …). Seçenek, o türden bir değerle satır hatasız ve şimdiki değerinden farklı tamamlanabildiğinde sunulur; bu yüzden strict bir collection'ın kapsadığı satırda ve `var(c)` bir parametrenin argument'ında sunulmaz (D2210, D2406). Girilen metin madde 12'ye göre tamamlanır.
7. Desen App’in geçici insan arayüzü değeri text olarak girer (§8.9). Desen App'de aynı option model insan arayüzünün seçicilerini besler ([agent.md](../agent.md) madde 10).
8. **`none`.** Beklenen type'ı optional olan ya da bir leaf'in atanmamış kalabildiği her hole'da `none` bir seçenektir ve "atanmamış" demektir ([schema/00](schema/00-model.md) §15.3): koşulun dalları, `match` kolları, optional record alanları ve function argument'ları. Örneğin `self.responsive.pointer == coarse ? 44 : none`'ın `else` dalı. `none`'ın hata olduğu yerde sunulmaz: bir satırın ya da argument'ın bütün değeri (D2112), bir entry'nin default'u ve yazılmış bir action operand'ı (D0120). Oralarda atanmamışlık yazmamaktır; bir satırın değerini temizlemek `remove`'dur (§8.10 madde 1).
9. **Yeni adlar.** Değerin içinde yeni bir ad isteyen her parça (declaration entry'si, custom event ve payload alanı, `let`, action `each` alias'ı, `structure.each` alias'ı, yeni bir symbol, beklenen type'ı olmayan bir record literal'inin alanı) adını §8.7'den alır: engine'in ürettiği ad, model çağrısı olmadan; insanın komutunda varsayılan budur. Agent çıktısında anlamlı ad politikası [agent.md](../agent.md) madde 5'tedir; ad agent modelinin kendisinden veya text model'den gelebilir. Text model'in asıl işi görünen metinlerdir: text değerleri için "text model ile üret" seçeneği ([schema/00](schema/00-model.md) §15.2).
10. **Lambda parametreleri.** Editor lambda parametrelerini kendisi adlandırır; ad bir seçenek değildir. Tek parametreli bir lambda `$x<n> -> …`, iki parametreli bir lambda `($x<n>, $i<n>) -> …` yazılır. n, bu adların hiçbirinin lambda'nın yazıldığı yerde görünmediği ([05](05-expressions-types-functions.md) §6.1) en küçük tamsayıdır (n ≥ 1): `sum($items, $x1 -> $x1.price)`, iç içe bir lambda'da `$x2`. Adlar her zaman bir sayı eki taşıdığından örtük `$item` ve `$index` alias'larıyla hiçbir zaman aynı olmaz ve görünen hiçbir adı yeniden kullanmaz (D1001). §8.7'nin ürettiği adların önekleri farklı olduğu için sonradan eklenen bir declaration da onlarla çakışmaz.

    **Gövde.** Lambda'nın gövdesi sıradan bir hole'dur. Beklenen type'ı, function imzasındaki lambda type'ının result'udur; type değişkenleri önce lambda olmayan argument'lardan bağlanır ([05](05-expressions-types-functions.md) §14.3). Sadece lambda'nın result'unda geçen bir değişken bağlı değildir: gövdenin beklenen type'ı serbesttir (`any`) ve kurulan gövdenin type'ı değişkeni bağlar (`map`'in U'su gibi). Kapsamı, lambda'nın yazıldığı site'ın kapsamı ve lambda'nın parametreleridir ([05](05-expressions-types-functions.md) §14.4).
11. **Record alanları.** Beklenen type'ı bir record type olan bir record literal'inin alanları o type'ın alanlarından seçilir (`add field` → alan); yeni bir ad sunulmaz. Beklenen type'ı olmayan bir record literal'inde ([05](05-expressions-types-functions.md) §5.5) alan adı yeni bir addır ve seçenekleri şunlardır:
    - aynı değerde önce kurulan ve bu record'la join'lenecek record'ların (önceki `match` kolları, koşulun öbür dalı, önceki list item'ları) bu record'da henüz olmayan alan adları, yazıldıkları sırayla;
    - engine'in adı `field-<n>` (§8.7);
    - ad kurallarına uyan anlamlı bir ad; agent modelinden ya da text model'den gelir (agent çıktısındaki politika [agent.md](../agent.md) madde 5).
12. **Serbest girişin tamamlanması.** Serbest bir giriş seçeneği (`<text>`, `<number>` … `<name>`, §8.5) girilen metinle tamamlanır. Metin girişin türüne göre okunur. Çıkan komut seçeneklerin ölçütüne tabidir (§8.4 madde 3 ve 7): belgeyi değiştirir, yeni hata eklemez ve var olan her `@name`'in adlandırdığı thing'i korur. Bunları karşılamayan metin reddedilir ve belge değişmez; nedeni gösterilir.

### 8.7 Adlar

1. Editor yeni bir node'a ya da yeni bir ada kendiliğinden, hiçbir model çağrısı olmadan ad verir:

   | Node | Ad |
   |---|---|
   | thing | `thing-<n>` |
   | T template'inin instance'ı | `<T>-<n>`; T alias'sız |
   | page | `page-<n>` |
   | template | `template-<n>` |
   | type | `Type-<n>` |
   | data ve action üyesi | `data-<n>`, `action-<n>` |
   | collection, collection entry'si | `collection-<n>`, `entry-<n>` |
   | type alanı, üye parametresi | `field-<n>`, `param-<n>` |
   | beklenen type'ı olmayan bir record literal'inin alanı (§8.6 madde 11) | `field-<n>` |
   | yeni bir symbol: kurulan bir symbol union'ının üyesi, `symbols p`'nin yeni symbol'ü ([schema/00](schema/00-model.md) §15.2) | `symbol-<n>` |
   | `state.local`, `state.derived`, `data.binding` ve `structure.parameters` entry'si | `$state<n>`, `$derived<n>`, `$source<n>`, `$param<n>` |
   | `state.persistence` key'i | state'in `$`'sız adı, text olarak: `$filter` için `"filter"`; package bu key'i zaten kullanıyorsa en küçük boş `-2`, `-3` … eki; üretilen key, ek dahil 64 karakteri aşacaksa state adının sonundan gerektiği kadar kısaltılır. Açıkça yazılmış key değiştirilmez ([schema/04](schema/04-state-logic-data.md), [04](04-state-data-contract.md) §3.1) |
   | `let` | `$let<n>` |
   | `structure.each` alias'ları | thing'in ancestor'larında ve descendant'larında hiçbir `structure.each` `$item` ya da `$index` tanımlamıyorsa `as` yazılmaz ve örtük `$item`, `$index` kullanılır; aksi halde `as $item<n>`, index istenirse `as $item<n>, $index<n>` |
   | action `each` alias'ları | `$item<n>`; index istenirse `$index<n>` |
   | lambda parametresi | §8.6 madde 10 |
   | custom event | `event-<n>` |
   | `structure.example`'ın list biçimindeki bir örneği | `example-<n>` |
   | `uses` alias'ı | pin'in package adı: `"acme/ui@2.1.0"` için `ui`; çakışırsa ya da `desen` ise `<ad>-<n>` (n ≥ 2) |

   n, adın tek olması gereken kapsamda tek kalan en küçük tamsayıdır (n ≥ 1). Kapsam thing'ler ve VAR adları (declaration entry'leri, `let`'ler, alias'lar) için bağımsız üst düzey alt ağaç; yeni üst düzey thing'ler için page, diğerleri için adın grubudur ([02](02-package.md) §4): bir record alanı için record'un alanları, bir symbol için kurulan union'ın üyeleri ya da `symbols p`'de p'nin package'taki değerleri, bir örnek için root'un örnekleri. Yeni bir VAR adı aynı bağımsız alt ağaçtaki hiçbir VAR adıyla aynı olmadığından görünen bir adı yeniden kullanmaz ve göründüğü yerde başka bir adla çakışmaz (D1001); sayı eki onu `$item` ve `$index`'ten de ayırır.
2. Engine'in adı hemen yazılır ve bir seçenektir; insanın `add`'i ve diğer komutları için varsayılan budur ve hiçbir model çağrısı gerekmez. Agent çıktısında anlamlı ad politikası [agent.md](../agent.md) madde 5'tedir; ad agent modelinin kendisinden veya text model'den gelebilir. Agent `add`'in ad alanını kullanır (§8.3). Ad yine ad kurallarına uyar ([01](01-syntax.md) §4, [02](02-package.md) §2) ve global geçerlidir (§8.4). Text model'in asıl işi görünen metinlerdir (§8.6 madde 9).

   **Yeniden adlandırma.** `rename`'de engine'in adı, node'un türü için madde 1'in ürettiği addır; n hesaplanırken node'un kendi adı yok sayılır. Ad şimdiki addan farklıysa sunulur (§8.5): `thing-1`'e `thing-1` sunulmaz ve ad sorusunda yalnız anlamlı ad kalır (madde 2); `button` instance'ı olan bir `thing-1`'e `button-1` sunulur. Örtük `$item` ve `$index`'in engine adı kendileridir ve sunulmaz.
3. **Etiketler.** İnsanın okuduğu etiket `identity.metadata`'nın `label` anahtarındadır. Tasarımcı bir thing'e ad kurallarına uymayan bir ad verdiğinde editor metni etiket olarak yazar ve ad olarak slug'ını kullanır:
   1. metin NFD'ye çevrilir ve birleşen işaretler atılır; `ı` `i`, `ß` `ss`, `æ` `ae`, `œ` `oe`, `ø` `o`, `ł` `l`, `đ` `d`, `þ` `th` olur;
   2. küçük harfe çevrilir; `[a-z0-9]` dışındaki her dizi tek bir `-` olur; baştaki ve sondaki `-` atılır;
   3. sonuç boşsa ya da harfle başlamıyorsa başına `thing-` eklenir; 64 karakterde kesilir;
   4. kardeşlerle çakışırsa `-2`, `-3` … eklenir.

   `Gönder butonu` `gonder-butonu` olur.

   > Geçici: Etiket ve slug davranışı Desen App arayüzü olgunlaşana kadar geçicidir (§8.1 madde 6).

### 8.8 History

1. Belgeyi değiştiren her komut bir history adımıdır. `open` ve `select` belgeyi değiştirmez ve adım değildir.
2. Bir adım, komutun editor'e yazdırdığı her şeyi içerir: normal form fix-it'leri, bir rename'in yeniden yazdığı referanslar ve rename satırı, iskeletler, `set(structure.instance, T)`'nin argument'ları.
3. `undo()` son adımı geri alır: belgeyi, seçimi ve açık page'i adımdan önceki hâline getirir. `redo()` geri alınan son adımı yeniden uygular. Yeni bir adım redo'ları siler.
4. History editing oturumu boyunca bellekte yaşar ve package'a yazılmaz.
5. Desen App belgeyi ortak `state.history` ve `undo $document` / `redo $document` action’larıyla geri alır ([sürüm 1](../../apps/desen-app/docs/version-1.md)). Buradaki `run-command` undo/redo komutlarının desteği ayrıdır; App’in mevcut history bloğu belgeyi ve template çizim konumlarını izler, seçimi ve açık page’i izlemez. Ayrı task'larda uygulanan bir üretimin birimleri `group-history $document by k` ile tek undo adımıdır: her birim uygulandığı anda geçerli bir belgedir, group dışındaki bir düzenleme group'u bitirir ([04](04-state-data-contract.md) §4.3 madde 5).

### 8.9 Properties panel

1. Panel düzenlenen node'un satırlarını gösterir. Satırlar, key satırları ve bekleyen satırlar [schema/00](schema/00-model.md) §17'dedir. Declaration node'larının panelleri aynı biçimdedir: değer tutan her node için bir satır.
2. **Seçiciler.** Tasarımcı Desen dilini görmez. Desen App'de bir satırın değeri §8.5–§8.6'nın option set'lerinden kurulan seçicilerle girilir ([agent.md](../agent.md) madde 10).
3. **Property girişleri.** Desen App'in giriş kontrolleri kendi `.dsn` tasarımındadır ([sürüm 1](../../apps/desen-app/docs/version-1.md)). Boolean ve sonlu seçenekler `value-controls` metadata'sından açılır seçicide gösterilebilir; seçmek mevcut `set`, temizlemek `remove` komutudur. Canonical Desen metni gösteren text input, sayı/birim, renk, metin, ifade ve bileşik değerler için korunur. Satırın input'u değerin tek satırlık canonical metnini gösterir: `format-value(key, value, true)`. Atanmamış bir satırın input'u boştur. Satır, input'un `input.commit` event'iyle değer atar ([06](06-behavior.md) §9.3):
   - boş metin ya da `none`: `remove`;
   - aksi halde metin `check-value(key, text)` ile okunur ve kontrol edilir ([05](05-expressions-types-functions.md) §15.9); hata yoksa `set` edilir;
   - `check-value`'nun hataları ya da reddedilen komutun diagnostic'leri (§8.4 madde 1) satırın altında görünür ve hiçbir şey yazılmaz.

   Desen App bu satırları kendi accordion template’inde ana parentlerine göre gruplar; argument’lar ayrı gruptadır. Yeni seçimde yazılmış en az bir satırı olan grup açık, diğerleri kapalı başlar. Başlık sadece yerel açıklık state’ini değiştirir. Kapalı satırlar mevcut `existence.visible` kuralıyla state’lerini korur ([schema/01](schema/01-geometry-layout.md), E1); gruplama engine’e özel bir panel davranışı eklemez.

   | Satır | Input |
   |---|---|
   | `appearance.fill.color` | `#0D99FF` |
   | `interaction.pointer.click` | `[increment $count, if $count > 9 then set $count = 0]` |
   | `state.local` | `{ $open = false, $count = 0 }` |
   | `interaction.keyboard.key` key satırı | `("Enter")` |
4. **Template katmanı.** Bir instance'ın satırının key'ini template root da yazıyorsa ya da aynı leaf'leri kapsıyorsa, satır template katmanının satırını input'un altında salt okunur gösterir. Handler key'lerinde not, template'in handler'ının önce çalıştığını söyler ([03](03-things.md) §5); leaf'lerde instance'ın değeri template'inkini override eder ([03](03-things.md) §11).
5. §8.3'ün salt okunur hedeflerinin satırları salt okunurdur.

### 8.10 Editor'ün yazdıkları

1. **Bütün değer olarak `none` yok.** Editor bütün değeri `none` olan bir satır ya da argument yazmaz (D2112); değeri temizlemek üyeyi siler. Bir ifadenin içindeki `none` ise sıradan bir seçenektir (§8.6 madde 8). Default'a eşit trailing key argument'ı yazmaz (D3706).
2. **Bare action.** Tek bir action'ı tek item'lı bir list olarak değil, bare yazar. Tek istisna dangling `else` sarmasıdır (§5.1).
3. **Açık satırlar kalır.** Editor bir `set`'in değerini, satır olmadan leaf'in alacağı değere (bir sonraki kaynağın değeri ya da schema default'u) ya da parameter'ın default'una eşit olsa da yazar. Böyle bir satır bir override'dır: sonraki kaynağın değeri, örneğin template'inki, sonra değişirse satır kendi değerini korur ([03](03-things.md) §11). Açık sabitleme bilinçlidir: default'a eşit açık bir sabit uyarı da almaz, D2105 onu etkisiz saymaz ([10](10-diagnostics.md)). Editor bir satırı, argument'ı ya da entry'yi sadece tasarımcının komutuyla siler: `remove`, `delete` ya da değeri temizlemek (madde 1). Minimal cover (madde 4), rename'ler ve normal form hiçbir atanmış leaf'i ya da argument'ı düşürmez.

   Editor kurduğu bir değerin içine sadece şu etkisiz parçaları yazmaz:
   - default key'e eşit bir `structure.each` key'i (D3304);
   - örtük alias'ın aynısı olan bir `as $item` ya da `as $item, $index`;
   - default'unun literal type'ına eşit bir `state.local` entry type'ı.

   `desen fmt` hiçbir parçayı silmez (§5.4).
4. **Minimal cover.** Bir shorthand group'unun kapsadığı bir leaf değiştiğinde editor, düzenlenen thing'in o group'a ait property satırlarını minimal cover olarak yeniden yazar:
   1. satırların her leaf'e verdiği değer hesaplanır; satırı olmayan leaf'ler atanmamış kalır;
   2. group'un bütün leaf'leri atanmış ve değerleri eşitse tek bir group satırı yazılır;
   3. aksi halde alias'lar `data.schema` sırasıyla alınır: leaf'lerinin hepsi atanmış, eşit ve önceki bir alias satırınca yazılmamış her alias için bir alias satırı yazılır;
   4. kalan her atanmış leaf için bir leaf satırı yazılır.

   Tek leaf’i kapsayan shorthand grup ile leaf aynı düzenlenebilir değerdir; `set` mevcut satırı yorumuyla koruyarak günceller, ikinci bir satır eklemez.

   Kural sadece bu satırların hepsi sabitken, hiçbiri yorum taşımıyorken ve eşit coverage'lı iki satır aynı leaf'i atamıyorken (D2103) uygulanır. Aksi halde editor sadece değişen leaf'in satırını yazar; coverage onun kazanmasını sağlar ([schema/00](schema/00-model.md) §7.4). Composite satırlar ([schema/00](schema/00-model.md) §7.3) minimal cover'a girmez; editor bir composite satırını hiçbir zaman leaf satırlarına açmaz ve token referansı korunur.
5. **Rename'ler referansları yeniden yazar:**

   | Yeniden adlandırılan | Yeniden yazılanlar |
   |---|---|
   | thing | değerlerde ve key argument'larında `@name`; `events.listen.T.…` key'lerinin T segment'i; örneklerin `states` ve `forced` yollarındaki adımı ([03](03-things.md) §6 madde 6) |
   | custom event | `events.on.N`, `events.capture.N` ve `events.listen.T.N` key'leri; `emit N` |
   | state, derived state, binding, `each` alias'ı, `let` | değerlerde ve key argument'larında `$x`; örneklerin `states` key'lerindeki `$x` |
   | parameter | template'teki `$x`; her instance'taki argument'ın adı; record biçimindeki `structure.example`'ın ve her örneğin `arguments`'ının alanı |
   | template | root adı, `templates/<name>.dsn` dosyası, belge/canvas identity'leri ve `structure.instance` değerleri |
   | screen | `navigate` ve `open` hedefleri; manifest'in `entry`'si |
   | type, type alanı | type referansları; static type'ı o type olan alan erişimleri ve record literal key'leri |
   | contract üyesi | `data.binding` ve `invoke` çağrıları; sample dosyası |
   | collection | `variables/<name>.dsn` dosyası, `variables` satırı, identity'ler, `var(c.…)` referansları ve `var(c)` type'ları; `var()` package'lar arasında okunmadığı için rename satırı yazılmaz ([02](02-package.md) §8.9) |
   | entry | entry path'i ve `var(c.p)` referansları |
   | yerel shared axis | o axis’i paylaşan yerel collection bildirimleri ve checker’ın bağladığı mode map key/erişimleri |
   | shared mode | o axis’in mode sırası, entry mode satırları ve checker’ın bağladığı local state type/default/write, örnek override, karşılaştırma ve match symbol’ları |
   | asset | bare adlar |
   | page | page adı, dosya yolu ve bu dosyayı içeren belge/canvas identity'leri; thing ve screen adları aynı kalır |

   **Üst düzey thing.** Yeniden adlandırılması page'i yeniden adlandırmaz. Placement key'i ve ilgili örnek yolları yeni thing adına geçer. Thing screen ise screen referansları da güncellenir. Template root'unun adı tanım ve dosya adıyla birlikte değişir.

   Bu engine build'inin declaration düzenleme API'sinde son yayınlanan belge bağlamı henüz yoktur. Bu nedenle `manifest.version` `0.0.0` dışında bir version taşıyorsa üst düzey type ve contract üyesi `rename` komutu açık bir desteklenmiyor nedeni ile reddedilir; belge veya `renames` değişmez. Taslak package'ta (`0.0.0`) declaration yeniden adlandırma ordinary referanslarını ve sample'ı birlikte taşır. Yayınlanmış declaration yeniden adlandırması gerçek son yayınlanan baseline geldikten sonra desteklenecektir.

   **Mode provenance.** Axis/mode rename anlamı kanıtlanmış yerel producer ve consumer’ları birlikte yeniden yazar; aynı yazımlı sıradan map/record değerini değiştirmez. Dış/persisted/dinamik belirsiz producer, read-only vendor katılımı, eksik dependency kaynağı ve çakışan hedef atomik olarak reddedilir. Bu ret, bilinmeyen değeri uydurmak veya kısmen yazmak değildir.

   Son yayınlanan version'da var olan bir item'ı yeniden adlandırmak ayrıca bir rename satırı yazar ([02](02-package.md) §5.5).

   **Örnek yolları.** Bir thing'in page dosyasındaki yolu `move` ile ya da bir `-<n>` ekiyle (§8.3 madde 7) değiştiğinde örneklerin `states` ve `forced` key'lerindeki yolu da yeni yola yeniden yazılır ([03](03-things.md) §6 madde 6). Silinen bir thing'in key'leri kalır ve D3806 olur.

   **`structure.each` alias'ları.** Bir alias `rename`'in hedefi olarak satırının hedefi, `:` ve adıyla adlandırılır: `S@structure.each:$item`. `as`'sız yazımın örtük `$item` ve `$index`'i de böyle adlandırılır ve yeniden adlandırılabilir; önce `as` yazmak gerekmez. Örtük bir alias'ı yeniden adlandırmak `as`'ı yazar ve öteki alias'ın adını korur: `$item` → `$x` `as $x, $index`, `$index` → `$i` `as $item, $i` yazar. `$index` thing'de ve descendant'larında hiç okunmuyorsa `$item`'ın rename'i onu yazmaz: `as $x`. Sonuç örtük yazıma eşitse `as` yazılmaz (madde 3).
6. **Canonical key'ler.** Yeni key'ler canonical key metniyle yazılır.
7. **Sayılar.** Pointer ile doğrudan manipülasyondan gelen değerler yuvarlanır: length'ler 0.01 px'e, açılar 0.01deg'e, süreler 1ms'ye, oranlar 0.001'e. Yazılarak girilen değerler parse edildiği gibi saklanır. Formatter hiç yuvarlamaz.
8. **Kayıt.** Her kayıtta editor `engine`'i yeniden hesaplar ([02](02-package.md) §5.3) ve sadece değişen dosyaları yazar. Kayıt bir history adımı değildir.
9. **Dependency'ler.** Bir `uses` pin'i eklenince ya da değişince editor dependency'yi, bir `structure.package.source` metni eklenince ya da değişince embedded package'ı vendor eder ([02](02-package.md) §6). Bunun dışında `packages/` ve `embedded/`'a dokunmaz.
10. **Sample'lar.** Bir contract üyesini silmek ya da yeniden adlandırmak sample'ını da siler ya da yeniden adlandırır.

### 8.11 Proje açmak ve yeni proje

1. Editor bir anda tek bir package'ın belgesini tutar. Bir projeyi açmak ya da yeni bir proje başlatmak çalışan editor'ün bir eylemidir; §8.3'ün bir komutu ve bir history adımı değildir. Eylem tuttuğu belgeyi değiştirir, history'yi boşaltır (§8.8), seçimi `none` yapar ve page'i §8.2 madde 2'ye göre açar. `state.history` kullanan tasarım, bu yazmaların ardından `clear-history $document` çalıştırır ([04](04-state-data-contract.md) §4.6); açılışın kendi input adımı da başlangıca katılır. Önceki belgenin kaydedilmemiş değişiklikleri kaybolur.
2. **Açmak.** Belge `parse-package(files).document`'tır ([05](05-expressions-types-functions.md) §15.9): `files` çalışan package'ın kendi dosyaları (`self.data.package.files`) ya da kullanıcının editor'e verdiği bir package'ın dosyalarıdır.
3. **Yeni proje.** Tasarımcının verdiği kimlikle ([02](02-package.md) §5.2) `package.dsn` (`version: "0.0.0"`, boş package'ın required engine'i) ve `pages/page-1.dsn` (`page page-1`) kurulur. Page boştur; entry, screen ve otomatik thing yoktur. Bu geçerli bir düzenleme taslağıdır. Çalıştırılacak şey, thing'e `structure.screen: true` yazıldıktan sonra ayrı `set-entry` komutuyla seçilir. Parse ya da check hatası veren bir kimlikle yeni proje başlatılmaz ve neden gösterilir.
4. Canvas hiçbir eylemi çalıştırmadığı için (§9.1 madde 3) çizilen bir editor proje açmaz ve yeni proje başlatmaz.
5. Agent için proje açmak ve yeni proje, host'un oturuma verdiği çalışma bağlamıdır (`WorkScope` modu `existing` ya da `new`; [agent.md](../agent.md) madde 8); `done` gibi agent protokolüne aittir, §8.3 komutu değildir.

> Geçici: Bu eylemlerin arayüzü ve yeni projenin ilk page'inin adı Desen App arayüzü olgunlaşana kadar geçicidir (§8.1 madde 6).

---

## 9. Canvas

### 9.1 `expand`

`expand(document, root, scope)` ([05](05-expressions-types-functions.md) §15.9) bir üst düzey thing'in canvas'ta çizilecek ağaçlarını `list<desen::CanvasNode>` olarak hesaplar. Saftır: aynı belge, root, scope, engine ortamı ve iç içe canvas derinliği (madde 7) aynı ağaçları verir. Engine derlediği ifadeleri içeriğe göre önbellekler. Açtığı ağaçları da çağıran engine'de saklayabilir: belge yalnız property satırlarının değerlerinde ayrılıyorsa açık ağacı yerinde günceller. Saklanan ağaçlar her çağrıdan ve her task'tan sonra engine'in kendi tuttuğu belleğe sığar: ağaçlar tuttuklarından az, engine'in payı kendi tuttuğundan çok tartılmaz; en son kullanılan önce tutulur, sığmayan hemen bırakılır; sınırı tasarım ya da tasarımcı seçmez. Saklanan ağaçlar sonucu, diagnostic'leri ve maliyeti (05 §14.8) değiştirmez.

1. **Root ve örnek.** Sonuç listedir: sıradan bir `structure.each` her copy için bir root üretir; boş source boş liste üretir. Root, bir page'in üst düzey thing'inin (`pages/home.dsn#card`) veya bağımsız template tanımının (`templates/card.dsn#card`) canonical identity'sidir; sıradan thing, screen veya template olabilir. Page root değildir ve scope vermez. `scope.example` root'un çizilecek örneğini adıyla seçer; `none` ana örnektir ([03](03-things.md) §6 madde 1). Root'un öyle adlı bir örneği yoksa `expand` R7005 ile başarısız olur. Çizilen örneğin adı varsa root'un adımına eklenir (§6.2 madde 2). Root'un her parameter'ı değerini önce `scope.arguments`'tan, sonra [03](03-things.md) §6 madde 9'un sırasıyla alır. Değer bulunamayan required bir parameter root'u child'sız bırakır (D3804).

   **Örneğin scope'u.** Örneğin `states` ve `forced` map'leri scope'un aynı alanlarının altına birleşir: scope'un verdiği bir key, `forced`'da bir (id, path) çifti, kazanır. Örneğin yolları tam runtime identity'ye çevrilir: page dosyası, `#`, root'un adı ve örnek adımı (§6.2 madde 2), yolun geri kalanı. Çizilen hiçbir node'a denk gelmeyen bir key etkisizdir.
2. **Ağaç.**
   - Leaf'ler [03](03-things.md) §11'e göre çözülür; koşullu değerler değerlendirilir.
   - Instance'lar template belgelerinden açılır: bu package'tan ya da `dependencies`'ten. Argument'lar host scope'unda değerlendirilir.
   - Slot'lar doldurulur; fill yoksa fallback çizilir ([03](03-things.md) §7).
   - `structure.each`, değerlendirilen source'un her elemanı için bir node üretir.
   - `existence.mounted`'ı false olan bir node'un `mounted`'ı false'tur ve child'ları açılmaz.
3. **Değerlendirme.**
   - `state.local`: `scope.states`'teki değeri, yoksa default'u, entry sırasıyla. `state.derived` değerlendirilir.
   - `data.binding` bir source'tur. `value`'su `scope.data[member]`, yoksa sample'ın `value`'su ya da ilk page'i, yoksa boş değerdir. `status`'ü `scope.statuses[member]`, yoksa değere göre `ready` ya da `empty`'dir. `error`'u, status `error` iken sample'ın `error`'udur. `more`, `reloading` ve `paging` false'tur. Sample ifadeleri `$arguments` ile binding'in değerlendirilen argument'larını okur ([04](04-state-data-contract.md) §9); gecikmeler yok sayılır.
   - Handle state'leri, `scope.states`'te değilse `none`'dır.
   - `self` ya da `@x` üzerinden bir readout `scope.forced[id][path]`, yoksa `scope.forced["*"][path]`, yoksa schema default'udur; `responsive.*` ve `system.window.*` zorlanmaz (aşağıda). Layout readout'ları (bounds, extent'ler, text metrikleri) hep bu yoldan gelir, çünkü `expand` layout'tan önce çalışır.
   - `responsive.*` ve `system.window.*` dışındaki global readout'ların ([schema/00](schema/00-model.md) §10 madde 9) bütün çizimde tek değeri vardır: sadece `scope.forced["*"][path]` ile zorlanır, bir id'nin kaydı onları zorlamaz. `data.schema.*` forced değilse canvas'ı çizen engine'in schema'sıdır, çünkü tasarımı çalıştıracak engine odur. `data.package.files` forced değilse schema default'u `{}`'dir: çizilen tasarım yüklenmiş bir package değildir ve hiçbir dosya okumaz. Bu yüzden çizilen bir tasarım, kendi dosyalarını açan bir değer taşısa da hiçbir projeyi açmaz.
   - Uncontrolled bir bind leaf default'unu, controlled bir bind leaf ifadesinin değerini alır ([schema/00](schema/00-model.md) §9.4).
   - `@name` ve `@{e}` açılan ağacın node'larına çözülür; `.$x` bir node'un state'ini aynı kurallarla okur.
   - `var()` root'ta `scope.modes` ile, ağaç boyunca değerlendirilen `state.mode` satırlarıyla çözülür ([04](04-state-data-contract.md) §7).
   - `responsive.*` ve `system.window.*` readout'ları `scope.environment`'ı, `expand`'i çağıran engine'in kendi environment'ı üzerine, alan alan birleştirip okur. Çağıran bir engine yoksa (headless çağrılar, testler) `DEFAULT_ENVIRONMENT` üzerine birleştirir ([07](07-runtime.md) §17). `scope.environments` verilmişse bağımsız root'un runtime identity'sindeki environment bu ortak ortamın üzerine birleşir; root'un bütün alt ağacı aynı ortamı okur. Böylece `structure.each` köklerinin her kopyası kendi ortamını alabilir. Bir kaydın eksik alanları ortak ortamı izler; kaydı olmayan root ortak ortamı alır. Root kopyaları oluşmadan değerlendirilen `structure.each` source'u ortak ortamı okur. Çizim, çağıran engine'in ortamından sadece kullandığı ve bu katmanların override etmediği alanlara bağlıdır.
   - Environment katmanlarının her birindeki `viewport` bir kutu için verilir ve kutunun kendi safe-area'sı yoktur: `safe-area`'sını vermeyen bir viewport'un inset'leri sıfırdır. Viewport'u override etmeyen bir katman alttaki viewport'u ve inset'lerini alır. Embedded package'lar da aynı kuralla okur (§10 madde 8).
   - `now()` `scope.now`'dur. `uid()`, `scope.seed`'den, açılış sırasıyla ilerleyen deterministik bir dizidir.
   - Handler'lar, trigger'lar, handle teslimleri, timer'lar, lifecycle event'leri ve motion hiç çalışmaz.
4. **Başarısızlık.** Runtime'da başarısız olan bir ifadenin leaf'i schema default'unu alır. `expr`, handle, source ya da function olan bir değer `properties`'e girmez (R7015).
5. **Diagnostic'ler.** Bir node'un `diagnostics`'i kaynak node'unun check diagnostic'lerini (D6203 ve D3804 dahil) ve o node değerlendirilirken oluşan runtime diagnostic'lerini tutar ([10](10-diagnostics.md) §4).
6. **Hatalı belgeler** §11.1'deki gibi derlenir.
7. **İç içe canvas'lar.** Bir canvas'ta değerlendirilen `expand` bir canvas daha açar; eksik environment alanları çağrının bulunduğu bağımsız root'un environment'ını alır (madde 3). En çok EMBED_DEPTH canvas iç içe açılır; daha derin bir `expand` R7213 ile başarısız olur ve o canvas hiçbir şey göstermez ([07](07-runtime.md) §16).

### 9.2 `Scope` ve `CanvasNode`

```
type CanvasNode key id
  id: text // the runtime identity (§6.2)
  source: text // the document identity of the thing that defines it
  name: text
  template: text? // "button" or "ui::button" on an instance root
  mounted: boolean
  properties: map<any> // resolved leaf and mode-group values, by path
  children: list<CanvasNode>
  diagnostics: list<desen::Diagnostic>

type Scope
  environment: desen::Environment // partial; missing fields take the calling engine's environment (§9.1 item 3)
  environments: map<desen::Environment>? // independent root runtime identity → partial override of environment
  modes: map<symbol>
  arguments: map<any> // root parameters by name, without $
  example: symbol? // the root's example to draw, by name; none: its main example (§9.1 item 1)
  states: map<any> // "<runtime identity>@state.local:$x" → value
  data: map<any> // by data member
  statuses: map<symbol> // by contract member
  forced: map<map<any>> // runtime identity or "*" → readout path → value
  now: time
  seed: number

type Example
  name: symbol // unique among the root's examples (D3805)
  arguments: map<any>? // the root's parameters by name, without $
  states: map<any>? // "<path>@state.local:$x" → value; the path as in 03 §6 item 6
  forced: map<map<any>>? // "<path>" or "*" → readout path → value
```

1. `properties` bir leaf'i ya da mode group'u, bir kaynak onu yazdığında tutar. Key'ler tam leaf ve mode-group path'leridir; group ve alias satırları kapsadıkları leaf'lere açılır. Değerler çözülmüş değerlerdir: token'lar aktif mode'a göre çözülür, thing type'lı değerler hedef node'un `id`'sidir.
2. **Canvas'ta etkisiz path'ler.** Etkisi thing'in kendi çiziminin dışına taşan path'ler `properties`'e hiç girmez: `system.*`, `navigation.*`, `motion.*`, `interaction.focus.*`, `accessibility.live-region.*`, `accessibility.semantics.modal` (editor'ün arayüzünü assistive teknolojiden gizlerdi), `content.video.playing`, `content.audio.playing` ve `content.embedded` ile altındakiler. `existence.mounted` da girmez; onu `mounted` taşır (§9.1 madde 2) ve spread onu kabul etmez ([03](03-things.md) §9). Handler, declaration ve `structure.*` path'leri değer değildir ve zaten girmez.

### 9.3 Canvas'ın çizimi

Canvas her `CanvasNode`'u aşağıdaki recursive template ile çizer. Template'in satırları bu bölümün kuralıdır:

```
thing node-view
  identity.id: $node.id
  existence.enabled: false
  existence.mounted: $node.mounted
  geometry.position: match $node.properties["geometry.position"] { fixed: absolute, sticky: relative, _: none }
  interaction.pointer.passthrough: true
  structure.template: true
  structure.parameters: { $node: desen::CanvasNode }
  structure.spread: $node.properties

  thing child
    node: $child
    structure.instance: node-view
    structure.each: $node.children as $child
```

1. `structure.spread` tasarımın değerlerini uygular; açık satırlar spread'i yener ([03](03-things.md) §9).
2. `identity.id` canvas node'unun runtime identity'sidir ve tasarımın kendi `identity.id`'sini yener.
3. `existence.enabled: false` node'ları focus alamaz, düzenlenemez, seçilemez ve sürüklenemez yapar ([06](06-behavior.md) §4.11). Tasarımın input'ları, scroller'ları ve convention'ları canvas'ta çalışmaz.
4. `interaction.pointer.passthrough: true` pointer girdisini, hover'ı ve cursor'ı node'ların altındaki canvas yüzeyine bırakır ([schema/03](schema/03-interaction-input.md)).
5. `fixed` bir node canvas'ta `absolute` çizilir; editor'ün panellerini örtmez. `sticky` bir node `relative` çizilir; en yakın scroller'ı editor'ün canvas'ı olabileceği için ona yapışmaz ([schema/01](schema/01-geometry-layout.md) G9).
6. Page'in her üst düzey thing'i, her örneği için, canvas'a doğrudan çizilir; etrafında editöre ait bir kutu yoktur ve seçilebilir bir thing'dir. Sonsuz çalışma alanının görünür kutusu yalnız kameradır; çizimin boyutunu belirlemez. Root kendi boyut satırlarıyla ölçülür; min/max ve aspect ratio olağan yerleşim kurallarıyla uygulanır. Screen root'ta `fill` geçersizdir ([schema/01](schema/01-geometry-layout.md) L13); children kendi parent'ının ölçüsünü kullanır. Çizilen root'un `geometry.space.bounds(local)` ölçüsü o bağımsız alt ağacın `scope.environments[rootId].viewport` değeridir; `structure.each` kökleri de kendi ölçülerini taşır. İlk çizim/layout öncesindeki sıfır kutu, mevcut readout kuralıdır; gerçek ölçü sonraki yerleşim pass'inde okunur ([07](07-runtime.md) §7.5). Pencere boyutu, panel açılması, pan ve zoom bu yerel tasarım ölçüsünü değiştirmez. Root boyutunu değiştirmek ise çizimin viewport'unu da değiştirir. `fit` boyutu responsive içeriğe bağlıysa olağan layout feedback ve diagnostic kuralları geçerlidir; cihaz ölçüsüne düşülmez.
7. Canvas böylece düzenleme modundadır: thing'ler property'lerine göre görünür ama hiçbir davranışları çalışmaz, ve tasarımın property'leri editor'ün kendi arayüzünü etkilemez.

### 9.4 Canvas'ta seçim

> Geçici: Bu bölüm, çift tıklamayla instance'ın içine girme ve layers panel dahil, Desen App arayüzü olgunlaşana kadar geçicidir (§8.1 madde 6).

1. **İsabet.** Pointer girdisi canvas yüzeyine gelir; çizilen node'lar passthrough'tur (§9.3). Editor isabet eden node H'yi kendisi bulur. Dilde nokta isabeti readout'u yoktur; geometry readout'ları paint sırasını ve boyanmış geometriyi değil, settled kutuyu bildirir ([schema/00](schema/00-model.md) §10 madde 6). Bu yüzden H, Desen App'inda da, yaklaşıktır: editor mount edilmiş ve effectively görünür node'ları belge ağacının ters pre-order'ında gezer ve `geometry.space.bounds(viewport)`'u noktayı içeren ilk node'u alır. Tasarımın `interaction.pointer.passthrough` değeri düzenleme seçimini etkilemez; çalışma etkileşimleri çizimde etkisizdir (§9.3 madde 7). Bağımsız çizim kökü gövdesinden yeni seçilmez ve kök hover'ı almaz; bu işlemler kökün adından gelir (§9.5 madde 3). İç node'lar olağan isabet ve kapsam kurallarını izler. `geometry.position.z`, clip eden ancestor'lar, rotate ve skew (sadece bounding box) ve yuvarlatılmış köşeler hesaba girmez ([engine-scope.md](../engine-scope.md)).
2. **Runtime hiyerarşisi.** Instance sınırı kaynak identity'nin yazılışından değil, çizilen runtime ağacındaki ancestor'lardan gelir. Slot fill'ler de yerleştirildikleri instance'ın içindedir.
3. **Seçim.** Primary basışta isabet eden H'nin en dış instance ancestor-or-self'i D bulunur. D yoksa H adaydır. Basıştan önce seçili S, D ile H arasındaki ancestor-or-self zincirindeyse S korunur; değilse D adaydır. Aday bağımsız çizim köküyse yalnız zaten seçiliyken korunur; yeni kök seçimi adından veya Layers'tan yapılır. İsabet yoksa seçim `none` olur.
   1. Tek tıklama ve sürükleme bu seçimi korur; instance içindeki child'a doğrudan geçmez.
   2. S parent'ı seçiliyken, instance içindeki H'ye hareket olmadan çift tıklamak S'den H'ye giden runtime yolundaki ilk child'ı seçer. Her çift tıklama bir gerçek parent–child adımıdır; slot ve iç içe instance'lar da aynı kurala uyar. `interaction.pointer.double-click` olayı kullanılır ([schema/03](schema/03-interaction-input.md) P2).
   3. Instance sınırının dışındaki Thing kendi basışında seçilebilir. Bağımsız template tanımının instance altında olmayan çocukları doğrudan seçilebilir; Layers satırı ise iç node'u her zaman tam identity'siyle seçer.

   **İşaret.** Template tanımındaki ve instance içindeki seçili Thing düz mor, sıradan Thing düz mavi çizilir. Instance içindeki kesikli mor çizgi yalnız hover'da görünür. Seçili instance'ın pasif child çizgileri yoktur; seçili iç Thing'in düz çizgisinin üzerine kesikli hover çizilmez. Seçili olmayan instance hover'ında yalnız doğrudan çocukları pasif kesikli mor gösterilir. Bu görünüm App tasarımındadır; engine seçim türünü tanımaz.
4. Layers panel kaynak belge ağacını instance'ların runtime alt ağaçlarıyla birlikte gösterir. Instance'ların her örnek ve kopyadaki iç Thing'leri runtime sırasıyla altında açılır; satırları ilgili runtime node'u seçer ve Properties onun `source`'unu düzenler (§8.2 madde 4). Slot fill'ler her runtime kopyasında kendi yuvalarında bir kez gösterilir. Mount edilmemiş node'lar soluk kalır; canvas node'u olmayan kaynak Thing belge thing'i olarak seçilir (§8.2 madde 3). Bir iç node'u canvas'tan seçmek kapalı üst dallarını açar.
5. **Taşıma.** App'in kendi canvas yüzeyi `manipulation.movable` olaylarını kullanır ([schema/03](schema/03-interaction-input.md) M1). Seçim sürükleme boyunca ve bırakıldığında kalır. Bağımsız kök önce adından veya Layers'tan seçilir; sonra gövdesinden sürüklenebilir. Page kökü genel `place` komutuyla, instance altında olmayan iç Thing kendi konum satırlarıyla taşınır; tasarımın kendi handler'ları çalıştırılmaz. Çizilen runtime ağacında bir instance ancestor’ı bulunan Thing sürüklemeyle taşınmaz; slot fill’ler de bu sınıra dahildir. Bağımsız template çalışma alanındaki kendi iç Thing’leri taşınabilir. Bu App gesture kuralı, Properties’ten kaynak template’i düzenleme kuralını (§8.2 madde 4) değiştirmez. App genel belge komutlarıyla geçici sonucu çizer, bırakınca belgeye geçirir; iptalde başlangıç belgesi kalır. Template kökü yalnız çalışma alanının App state'indeki sunum konumunu değiştirir. Boş tuval sürüklemesi bir Thing oluşturmaz veya taşımaz.

6. **Boyutlandırma.** Runtime ağacında instance ancestor'ı bulunan Thing seçiliyken App seçim template'inin ekseni `none` olur: köşe tutamaçları, resize/rotate isabet bölgeleri, imleçleri ve jestleri yoktur. Instance ancestor'ı bulunmayan instance kökleri dahil, diğer düzenlenebilir Thing'lerin kenarları ve köşeleri App'in kendi seçim template'inde genel `manipulation.resizable` ile tanımlıdır. Küçük köşe tutamaçları normal/hover örnekleri olan bağımsız `selection-handle` template’inin instance’larıdır; `selection-mark` bunları yerleştirir, engine çizmez. Gövde girdiyi altındaki tuvale geçirir. Oran kilidi seçili Thing'in `manipulation.resizable.lock-aspect-ratio` değerinden gelir; numeric `geometry.size.aspect-ratio` farklı bir layout kuralıdır. App boyutları genel `set` komutuyla yazar; sol/üst kenar hareketinde ilgili konum veya page placement'ı da değişir. Instance kökünde boyut satırları instance'a override olarak yazılır; template tanımı değişmez. Template kökünün boyutları tanıma yazılır, sunum konumu App state'inde kalır. Geçici belge, iptal ve seçim kuralları taşıma ile aynıdır. Children'ın boyut ve konum satırları değiştirilmez; mevcut yerleşim kuralları sonucu belirler.

7. **Döndürme.** Madde 6'nın izin verdiği seçimlerde App template’inin genel `manipulation.rotatable` köşe bölgeleri açıyı bildirir. App seçili kaynağın `geometry.transform.rotate.z` satırını `set` ile yazar; instance kökünde bu satır instance'ın override'ıdır. Geçici belge, bırakma, iptal ve seçim kuralları boyutlandırmayla aynıdır. Seçim çizgisi ve tutamaçlar çizilen Thing’in gerçek iki boyutlu yönünü ve boyutunu izler.

### 9.5 Örneklerin çizimi

Template çalışma alanı yalnız kendi bağımsız tanımını ve örneklerini gösterir. İlk örnek editörün seçtiği sunum konumundadır; tasarımcı kökü sürükleyerek bu konumu değiştirebilir. Diğerleri aynı örnek aralığıyla yan yana çizilir. Sunum konumu App state'inde tutulur; template belgesine geometry veya placement eklemez.

> Geçici: Örneklerin canvas'taki yerleşimi ve adlarının gösterilmesi Desen App arayüzü olgunlaşana kadar geçicidir (§8.1 madde 6). Her örneğin ayrı çizilmesi, identity'si ve scope'u (§6.2, §9.1) normatiftir.

1. Canvas açık page'in her üst düzey thing'ini canonical identity'siyle `examples(document, root)` ve `expand(document, root, scope)` üzerinden çizer ([05](05-expressions-types-functions.md) §15.9). Her örnek adı `scope.example` olur; dönen listedeki bütün root'lar çizilir. Page boşsa çağrı ve çizim yoktur.
2. Page'in her üst düzey thing'i `placements` içindeki canvas konumuna yerleşir. Aynı thing'in örnekleri o noktadan başlayarak örnek sırasıyla soldan sağa, üstleri hizalı ve aralarında sabit bir boşlukla dizilir. Her thing §9.3 madde 6'daki gibi doğrudan çizilir; çevresinde editöre ait bir kutu yoktur. Placement, thing'in geometry satırlarını ve çalışan ekranın konumunu değiştirmez. Boş page hiçbir thing çizmez.
3. Her bağımsız root’un sol üst köşesinin hemen üstünde bir ad görünür: adlandırılmış örnekte örnek adı; adsız örnekte veya örneksiz Thing’de kaynak Thing’in adı. Etiket root’un yerleşimini ve boyutunu değiştirmez; açık tasarımın bir thing’i değildir, Layers’ta veya Properties’te ayrı bir node olarak görünmez. Etiket yalnız kendi hover’ında veya kendi kökü seçiliyken seçim kenarlığıyla aynı renktedir; diğer durumlarda gridir. Gövde veya child hover’ı kök adını renklendirmez. Ad hover’ı kökün hover işaretini, ad tıklaması kökün seçimini üretir. Bu görünüm ve davranış App’in `.dsn` tasarımında tanımlıdır; engine etiketi veya editor seçimini tanımaz.
4. İsabet ve seçim §9.4'teki gibidir: bağımsız kök adından, iç node gövdesinden seçilir; seçim o örnektedir ve çerçeve seçili node'un etrafındadır. Layers page'in kaynak ağacını bir kez, instance içlerini §9.4 madde 4'teki gibi gösterir. Kaynak satırı örnek sırasındaki ilk canvas node'unu mount edilmemiş olsa da seçer (§8.2 madde 5); runtime satırı gösterdiği node'u seçer. Template çalışma alanında her örnek ayrı bir dalda kendi runtime ağacını gösterir; kaynak Thing'ler ortaktır.

---

## 10. Preview ve embedded package'lar

1. Preview package'ı canlı çalıştırır: editor `structure.package.source`'u o anki belge, `.entry`'si seçilen screen veya template adı olan bir thing kullanır. Satırlar [schema/05](schema/05-motion-responsive-system-structure.md)'te, sub-engine'in zamanlaması, `uid` seed'i ve derinlik sınırı [07](07-runtime.md) §13'te, store'u [04](04-state-data-contract.md) §3.6'da, güvenlik sonuçları [09](09-engine-publish-security.md) §12.5'tedir. Bu bölümün kuralları bir tasarımın kendi `structure.package` thing'leri için de geçerlidir.

**Kaynak, entry ve derleme**

2. Bir metin kaynağı `embedded/`'a vendor edilir ([02](02-package.md) §6.5) ve runtime'da hiç fetch edilmez.
3. Template entry'sinin her parameter'ı değerini önce `.parameters`'tan, sonra [03](03-things.md) §6'nın sırasıyla alır. Screen entry'sinin parameter'ları `.parameters`'tan gelir.
4. Bir belge kaynağı check hataları olsa da çalışır: §11.1'deki gibi derlenir ve diagnostic'leri `.diagnostics`'tedir. Belge kaynağıyla çalışan embedded package'ın dosyaları `format-package(source).files`'tır.
5. **Hot reload.** `.source` değişince embedded package yeniden derlenir. Identity'si ve declared type'ı değişmeyen her state cell'i değerini korur; navigation stack, screen'leri var olduğu sürece korunur. Diğer her şey baştan başlar.

**Yalıtım**

6. **Contract.** Üyelere sadece sample'lar, `.data` ve `.statuses` cevap verir ([04](04-state-data-contract.md) §9). `structure.package.invoked` sample cevap verdikten sonra host thing'de çalışır. Embedded package network'e hiç çıkmaz.
7. **System request'leri ve effect'ler** (system request'leri, `copy`, `open url` ve clipboard okumaları) `.system`'a göre çalışır; iki durumda da host thing'de `structure.package.requested` çalışır. Embedded stack'in dibindeki bir `navigate back` sadece `structure.package.requested { request: navigation.back }` üretir.
8. **Environment ve mode'lar.** Embedded package host'un environment'ını görür; `viewport` host thing'in content box'ıdır ve bir kutunun kendi safe-area'sı olmadığı için inset'leri sıfırdır (§9.1 madde 3). `.environment` alanları tek tek override eder; `safe-area`'sını vermeyen bir `.environment.viewport`'un inset'leri de sıfırdır. Mode'lar sadece `.modes`'tan gelir.
9. **Okuma.** Host embedded package'ı sadece `.diagnostics` ve event'leri üzerinden okur. Embedded package host'un hiçbir değerini okumaz.

**Girdi, focus ve semantics**

10. **Tek focus.** Pencerede tek bir focus vardır ve embedded package'ın içinde olabilir. O zaman host thing `interaction.focus.focus-within`'i true okur. Tab sırası embedded package'ın durak'larını host thing'in yerine koyar.
11. **Dispatch.** Host thing P'ye isabet eden bir pointer girdisi, ya da focus P'nin içindeyken bir tuş için:
    1. host'un capture phase'i host layer root'undan P'ye kadar çalışır; burada bir `stop` dispatch'i bitirir;
    2. girdi P'nin viewport'una çevrilerek sub-engine'e iletilir ve orada bir task olarak çalışır: kendi hit-test'i, dispatch'i, built-in'leri ve emit'leriyle ([07](07-runtime.md) §13);
    3. sub-engine'deki bubbling `stop`'suz root'una ulaşırsa host'un bubble phase'i P'den devam eder; `event.target` P'dir ve pozisyonlar host space'lerindedir.

    Host'un built-in'leri sadece sub-engine hiçbir built-in çalıştırmadıysa ve kimse `prevent` çalıştırmadıysa çalışır. Host girdisi bir activation input'uysa sub-engine task'ı da öyledir ([06](06-behavior.md) §4.9).
12. Embedded package'ın semantics node'ları host thing'in node'unun child'larıdır; id'leri §6.2'nin `/+` önekini taşır.

---

## 11. Hatalı belgelerle çalışma

### 11.1 Hatalı belgeyi derlemek

Canvas, preview ve editor'ün çalıştırdığı her belge check hataları olsa da derlenir. Yüklenen bir package ise hiç hata taşımaz ([09](09-engine-publish-security.md) §7.3).

1. Check hatası olan ya da hole içeren bir property ya da argument satırı yok sayılır; leaf bir sonraki kaynağa düşer ([03](03-things.md) §11). Check hatası taşıyan bir `structure.example` satırı bütünüyle yok sayılır; tanım örneksiz çizilir.
2. Key'inde ya da değerinde hata veya hole olan bir handler, trigger ya da handle satırı bağlanmaz.
3. Type'ı ya da default'u hatalı ya da hole olan bir state entry'si, type'ı `any` ve değeri `none` olan bir cell'dir.
4. Hole olan ya da çağrısı hole içeren bir `data.binding` entry'si, status'ü `empty` olan ve hiç yüklenmeyen bir source'tur.
5. Template'i çözülmeyen bir instance boş bir thing'dir: satırları ve child'ları yoktur.
6. Bilinmeyen bir slot'a giden fill thing düşer.
7. Argument'ı eksik required bir parameter type'ının zero value'sunu alır ([05](05-expressions-types-functions.md) §2.3); zero value yoksa instance boş bir thing'dir.
8. Parse edilmeyen bir dosya son iyi version'ıyla katkı yapar (§11.2), yoksa hiçbir şey katmaz.

### 11.2 Parse edilmeyen dosyalar

1. Editor metin düzenlemez. Parse edilmeyen bir dosya, editor'ün bu oturumda o dosyadan son parse ettiği ya da kaydettiği version'la salt okunur açılır; parse diagnostic'leri gösterilir. Böyle bir version yoksa dosya belgeye hiçbir şey katmaz.
2. Dosya dışarıda düzeltilir ya da tasarımcı son iyi version'ı geri yazmayı seçer. Editor o dosyayı, tasarımcı seçmedikçe hiç yazmaz.
3. **Çakışma işaretleri.** Sütun 0'da `<<<<<<<` ile başlayan, `=======` olan ve `>>>>>>>` ile başlayan satırlar taşıyan bir `.dsn` dosyasında editor iki tarafı ayrı ayrı parse eder; `|||||||` ile başlayan base bölümleri yok sayılır. Her çakışma için "benimkini koru" ya da "onlarınkini al" seçeneği sunulur. Seçimler bitince dosya canonical biçimde yazılır.

### 11.3 Diskte değişen dosyalar

1. Açık bir package'ın bir dosyası diskte değişirse editor onu §7'nin kurallarıyla birleştirir: base editor'ün o dosyayı en son yüklediği ya da kaydettiği version, ours editor'ün belgesi, theirs diskteki version'dır.
2. Çakışmasız sonuç editor'ün belgesi olur ve bir history adımıdır. Çakışan her node için tasarımcı "benimkini koru" ya da "onlarınkini al" seçer; dosyaya işaret yazılmaz.
3. Diskteki version parse edilmezse editor o dosya için kendi belgesini salt okunur gösterir. Tasarımcı "benimkini koru" seçene kadar, ya da disk dosyası parse edilene kadar, o dosyayı yazmaz.
4. Asset'ler bütün dosya olarak aynı seçimle çözülür.
