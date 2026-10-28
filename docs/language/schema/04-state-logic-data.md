---
type: specification
status: current
scope: core
---

# data.schema: state, logic, events, actions, data, network and navigation

Bu belge property’lerin yetkili dil tanımıdır; arayüz kontrolü ve engine şeması buradan beslenir. Tablodaki bir yeteneğin tanımlı olması, bugünkü runtime’da tamamlandığını göstermez.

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
| `state` | group | — | — | — | Domain: the thing's own values, values owned outside the package, and how values are kept. No shorthand. |
| `state.local` | declaration | `declarations` | — | entries | syntax: `$n [: T] [= e]`. The thing's state cells. The entry form, when the type may be omitted, the default at mount and scope → [L04]. In an instance the entries name the cells on the host side → [L03]. Another thing reads them only with `@x.$n` → [L05]. |
| `state.derived` | declaration | `declarations` | — | entries | syntax: `$n [: T] = e`. A value computed from other values; never written (D2706) → [L04]. Laziness and recomputation → [L07]. |
| `state.external` | construct | — | — | — | syntax: a contract `data` member bound by a `data.binding` entry; read with `$n.value`. State owned outside the package → [L04]. |
| `state.binding` | construct | — | — | — | syntax: the `bind T` parameter type → [L03]; an lvalue given to a bind leaf → [S00]. Two-way binding. |
| `state.default` | construct | — | — | — | syntax: `= e` in `state.local` entries → [L04] and in `structure.parameters` entries → [L03]; the `default` of every schema entry → [S00]. Initial and fallback values. |
| `state.persistence` | declaration | `declarations` | — | entries name: refs states; key: name | syntax: `$n key "k"`. Keeps a local state of the same thing on the device. Only in screen subtrees (D3007); entry checks D3102, D3103. Addresses, encoding, reading, writing and quota → [L04]. |
| `state.synchronization` | construct | — | — | — | syntax: every write whose lvalue starts at the `.value` of a `data.binding` source: `set`, `add`, `remove`, `toggle`, `increment` and key renames. Optimistic data → [L04]. |
| `state.history` | declaration | `declarations` | — | entries name: refs states | syntax: `$n`. A single undo stack for the listed states of the same thing (D3101). Steps, merging, limits and lifetime → [L04]. The entry is also the parent of the six rows below. conventions C19: the undo keys (Rule B1). |
| `state.history.undo` | construct | — | — | operands state: refs states | syntax: the `undo $n` action; `op undo`. A state in no block: D3112 → [L04]. |
| `state.history.redo` | construct | — | — | operands state: refs states | syntax: the `redo $n` action; `op redo` → [L04]. |
| `state.history.clear` | construct | — | — | operands state: refs states | syntax: the `clear-history $n` action; `op clear-history`. Establishes the listed states' current values as an empty history baseline; savepoints restore it → [L04] §4.6. |
| `state.history.group` | construct | — | — | operands state: refs states; key: values | syntax: the `group-history $n by k` action; `op group-history`. Joins the task's step on the listed states' stack to the history group keyed `k`: consecutive steps of one key are one undo step; another step, another key, `undo`, `redo` or `clear-history` ends it → [L04] §4.3. |
| `state.history.can-undo` | readout | `boolean` | `false` | read | True while the thing's own `state.history` block has a step to undo; false on a thing without a block. Read through its owner: `@canvas.state.history.can-undo`. |
| `state.history.can-redo` | readout | `boolean` | `false` | read | True while the thing's own `state.history` block has a step to redo. |
| `state.variables` | construct | — | — | — | syntax: the collections of `variables/*.dsn` → [L02]; the `var(c.e)` expression → [L05]. Design variables (tokens); storage and resolution by mode → [L04]; model → [tokens.md][tokens]. They reach other rows as `token T` options. |
| `state.mode` | leaf | `map<symbol>` | `{}` | modes | `eff`. Selects modes for the thing's subtree: `{ scheme: dark, locale: tr }`. Effective value: every axis that has an effective mode on the thing, with that mode; an axis without a mode is absent. A key that names no declared axis: D2207. A literal mode the axis does not declare: D2208. Effective mode, layer inheritance and fallback → [L04]. |

---

## 12 LOGIC

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `logic` | group | — | — | — | Domain: triggers, conditions, operators, locals, timers and the function library. No shorthand. |
| `logic.when` | handler | `action \| list<action>` | — | key condition: test or values; changes: enum changes; actions | `key (<condition>[, changes])`. A reactive trigger: runs when the condition becomes true (for a `T?` condition: when it exists), or with `changes` after every committed change of its value. payload: `{ value: T, previous: T }` with `changes`, otherwise none (D2309). The condition cannot read `event`. `stop`, `prevent`: D3701, D3702. Meaning → [L06]; rounds and order → [L07]. |
| `logic.if` | construct | — | — | operands test: test; then, else: actions or typed | syntax: the `if c then a [else b]` action (`op if`) and the `c ? a : b` expression (`op cond`). Tests and narrowing → [L05]; action → [L06]. |
| `logic.else` | construct | — | — | operands | syntax: `else`, the `:` of `? :` and `a ?? b`; the fallback branch → [L05], [L06]. |
| `logic.match` | construct | — | — | operands subject: typed or none; pattern: patterns; value: actions or typed | syntax: the `match` expression in its subject, tuple and guard forms, and `match` in an action slot; `op match` → [L05], [L06]. |
| `logic.compare` | construct | — | — | operands operator: enum ==, !=, <, <=, >, >=, in, not in | Comparison and membership; `op binary` → [L05]. |
| `logic.and` | construct | — | — | operands left, right: test | Logical and; `op binary` → [L05]. |
| `logic.or` | construct | — | — | operands left, right: test | Logical or; `op binary` → [L05]. |
| `logic.not` | construct | — | — | operands operand: bool | Negation and the `not` of `not in`; `op unary` → [L05]. |
| `logic.calculate` | construct | — | — | operands operator: enum +, -, *, / or enum - | Arithmetic; `op binary`, `op unary` → [L05]. |
| `logic.derive` | construct | — | — | operands name: name; value: typed or actions | syntax: the `let $x = v` action (`op let`) → [L06]; the entries of `state.derived` → [L04]. |
| `logic.validate` | construct | — | — | — | No syntax of its own. Validation is a `text?` expression given to `input.validation.error` ([S03]): `parse($email, email) == none ? "Enter an e-mail address" : none`. |
| `logic.after` | construct | — | — | operands delay: steps 0ms, 100ms, 150ms, 200ms, 300ms, 500ms, 1s, 2s, 5s or token duration; body: actions | syntax: the `after d do a` action; `op after`. Yields a `handle<none>` as the whole right-hand side of a `set` or `let` → [L06]. The delay's `steps` are provisional. |
| `logic.every` | construct | — | — | operands delay: steps 0ms, 100ms, 150ms, 200ms, 300ms, 500ms, 1s, 2s, 5s or token duration; body: actions | syntax: the `every d do a` action; `op every`. Yields a `handle<none>` like `after` → [L06]. |
| `logic.debounce` | construct | — | — | operands delay: steps 0ms, 100ms, 150ms, 200ms, 300ms, 500ms, 1s, 2s, 5s or token duration; body: actions | syntax: the `debounce d do a` action; `op debounce` → [L06]. |
| `logic.throttle` | construct | — | — | operands delay: steps 0ms, 100ms, 150ms, 200ms, 300ms, 500ms, 1s, 2s, 5s or token duration; body: actions | syntax: the `throttle d do a` action; `op throttle` → [L06]. |
| `logic.each` | construct | — | — | operands source: values list<any> or values map<any>; item, index: name; body: actions | syntax: the `each s as $x[, $i] do a` action; `op each` → [L06]. |
| `logic.functions` | group | — | — | — | The standard function library. The index is below. |

### Functions

`logic.functions` standart function kütüphanesinin dizinidir. Her function bir `function` kaydıdır ve path'i `logic.functions.<group>.<name>`'dir. Kısa adıyla çağrılır; property satırında yer almaz ve değer olarak okunmaz (D2104). Kaydın `type`'ı overload imzalarını deneme sırasıyla tutar. İmzalar, argument ve lambda kuralları, saflık, reaktif konumlar ve adım maliyetleri [05-expressions-types-functions][L05]'tedir; `document` grubunun anlamı [08-document-editor][L08]'dedir. `env` etiketi function'ın formatlama locale'ini, saat dilimini ya da platformu okuduğunu gösterir; bir overload'u böyle olan kaydın `env`'i true'dur.

**Sembol üyeleri.** Function parametrelerindeki ve sonuç type'larındaki symbol union'ları da schema lint'inden geçer: built-in bir type adı ya da ifadede ayrılmış bir kelime üye olamaz ([01-syntax][L01] §4.3). Bu yüzden `parse`'ın biçimleri `numeric`, `hex-color` ve `symbol-name`; `format-time`'ın saat biçimi `time-of-day`; `highlight`'ın sayı run'ı `numeric`; `desen::Block`'un liste bloğu `item-list`'tir.

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `logic.functions.math` | group | — | — | — | Numbers and units. |
| `logic.functions.math.abs` | function | → [L05] | — | call | Absolute value. |
| `logic.functions.math.floor` | function | → [L05] | — | call | Rounds down; to a whole unit or to a step. |
| `logic.functions.math.ceil` | function | → [L05] | — | call | Rounds up; to a whole unit or to a step. |
| `logic.functions.math.round` | function | → [L05] | — | call | Rounds to the nearest; halves away from zero. |
| `logic.functions.math.min` | function | → [L05] | — | call | The smallest of its arguments or of a list. |
| `logic.functions.math.max` | function | → [L05] | — | call | The largest of its arguments or of a list. |
| `logic.functions.math.clamp` | function | → [L05] | — | call | Limits a value to a range. |
| `logic.functions.math.mod` | function | → [L05] | — | call | The remainder of the division rounded down (floored). |
| `logic.functions.math.sqrt` | function | → [L05] | — | call | Square root. |
| `logic.functions.math.pow` | function | → [L05] | — | call | Exponentiation. |
| `logic.functions.math.sin` | function | → [L05] | — | call | The sine of an angle. |
| `logic.functions.math.cos` | function | → [L05] | — | call | The cosine of an angle. |
| `logic.functions.math.atan2` | function | → [L05] | — | call | The angle of a vector. |
| `logic.functions.geometry` | group | — | — | — | Points and rectangles. |
| `logic.functions.geometry.point` | function | → [L05] | — | call | Builds a `Point`. |
| `logic.functions.geometry.rect` | function | → [L05] | — | call | Builds a `Rect` from numbers or from two corners. |
| `logic.functions.geometry.intersects` | function | → [L05] | — | call | Whether two rectangles have a point in common. |
| `logic.functions.geometry.inside` | function | → [L05] | — | call | Whether a point or a rectangle is inside a rectangle. |
| `logic.functions.geometry.intersection` | function | → [L05] | — | call | The common part of two rectangles. |
| `logic.functions.geometry.union` | function | → [L05] | — | call | The smallest rectangle that contains the given ones. |
| `logic.functions.text` | group | — | — | — | Text. |
| `logic.functions.text.trim` | function | → [L05] | — | call | Removes the surrounding whitespace. |
| `logic.functions.text.lower` | function | → [L05] | — | call | Lowercase mapping. |
| `logic.functions.text.upper` | function | → [L05] | — | call | Uppercase mapping. |
| `logic.functions.text.starts-with` | function | → [L05] | — | call | Prefix test. |
| `logic.functions.text.ends-with` | function | → [L05] | — | call | Suffix test. |
| `logic.functions.text.contains` | function | → [L05] | — | call | Substring test. |
| `logic.functions.text.split` | function | → [L05] | — | call | Splits at a separator. |
| `logic.functions.text.join` | function | → [L05] | — | call | Joins with a separator. |
| `logic.functions.text.replace` | function | → [L05] | — | call | Replaces every occurrence of a part. |
| `logic.functions.text.fill` | function | → [L05] | — | call | Fills `[name]` placeholders from a map; used for localized texts. |
| `logic.functions.text.format-number` | function | → [L05] | — | call; style: enum decimal, percent, compact | `env`. A localized number text. |
| `logic.functions.text.format-shortcut` | function | → [L05] | — | call | `env`. A chord, as the platform writes it. |
| `logic.functions.text.format-json` | function | → [L05] | — | call | A value, as compact JSON text. |
| `logic.functions.text.parse` | function | → [L05] | — | call; format (lit): enum markdown, numeric, email, url, hex-color, symbol-name, json | `env`. Reads structured text. In a `markdown` result a list block is `type: item-list`. |
| `logic.functions.text.highlight` | function | → [L05] | — | call; language: languages | Syntax-highlight runs. The run kind of a number token is `numeric`. |
| `logic.functions.collection` | group | — | — | — | Lists and maps. |
| `logic.functions.collection.count` | function | → [L05] | — | call | The number of elements, entries or graphemes, or the number of matching elements. |
| `logic.functions.collection.first` | function | → [L05] | — | call | The first element. |
| `logic.functions.collection.last` | function | → [L05] | — | call | The last element. |
| `logic.functions.collection.find` | function | → [L05] | — | call | The first matching element. |
| `logic.functions.collection.find-index` | function | → [L05] | — | call | The index of the first matching element. |
| `logic.functions.collection.index-of` | function | → [L05] | — | call | The index of a value or of a text part. |
| `logic.functions.collection.filter` | function | → [L05] | — | call | The matching elements. |
| `logic.functions.collection.map` | function | → [L05] | — | call | Every element transformed. |
| `logic.functions.collection.all` | function | → [L05] | — | call | Whether every element matches. |
| `logic.functions.collection.some` | function | → [L05] | — | call | Whether any element matches. |
| `logic.functions.collection.sort` | function | → [L05] | — | call; order: enum ascending, descending | A stable sort by value or by key. |
| `logic.functions.collection.reverse` | function | → [L05] | — | call | The elements in reverse order. |
| `logic.functions.collection.slice` | function | → [L05] | — | call | A part of a list or of a text. |
| `logic.functions.collection.concat` | function | → [L05] | — | call | Lists joined in order. |
| `logic.functions.collection.flatten` | function | → [L05] | — | call | One level of nesting removed. |
| `logic.functions.collection.compact` | function | → [L05] | — | call | `none` elements removed. |
| `logic.functions.collection.unique` | function | → [L05] | — | call | The first element of each distinct value or key. |
| `logic.functions.collection.group-by` | function | → [L05] | — | call | The elements grouped by key. |
| `logic.functions.collection.sum` | function | → [L05] | — | call | The sum of the elements, or of a key of each. |
| `logic.functions.collection.keys` | function | → [L05] | — | call | The keys of a map. |
| `logic.functions.collection.values` | function | → [L05] | — | call | The values of a map. |
| `logic.functions.collection.entries` | function | → [L05] | — | call | The entries of a map, as `{ key, value }` records. |
| `logic.functions.collection.to-map` | function | → [L05] | — | call | A map built from a list by key. |
| `logic.functions.collection.range` | function | → [L05] | — | call | A list of numbers. |
| `logic.functions.color` | group | — | — | — | Colors. |
| `logic.functions.color.mix` | function | → [L05] | — | call | Interpolates two colors. |
| `logic.functions.color.alpha` | function | → [L05] | — | call | Changes the alpha. |
| `logic.functions.color.rgb` | function | → [L05] | — | call | A color from channels. |
| `logic.functions.color.hsl` | function | → [L05] | — | call | A color from hue, saturation and lightness. |
| `logic.functions.color.rgb-parts` | function | → [L05] | — | call | The channels of a color. |
| `logic.functions.color.hsl-parts` | function | → [L05] | — | call | The hue, saturation and lightness of a color. |
| `logic.functions.color.contrast` | function | → [L05] | — | call | The contrast ratio of two colors. |
| `logic.functions.time` | group | — | — | — | Time. |
| `logic.functions.time.now` | function | → [L05] | — | call | The task's injected clock. Without a step in a reactive position: D2508. |
| `logic.functions.time.time` | function | → [L05] | — | call | Parses an ISO date or date-time. |
| `logic.functions.time.add-time` | function | → [L05] | — | call | A time shifted by a duration. |
| `logic.functions.time.diff` | function | → [L05] | — | call | The duration between two times. |
| `logic.functions.time.time-parts` | function | → [L05] | — | call; zone: enum local, utc | `env`. The calendar parts of a time. |
| `logic.functions.time.make-time` | function | → [L05] | — | call; zone: enum local, utc | `env`. A time from calendar parts. |
| `logic.functions.time.relative-day` | function | → [L05] | — | call | `env`. A localized "today", "yesterday", a weekday or a date. |
| `logic.functions.time.format-time` | function | → [L05] | — | call; style: enum date, short-date, time-of-day, date-time, weekday, weekday-short, month-year | `env`. A localized date or time text. |
| `logic.functions.time.format-relative` | function | → [L05] | — | call | `env`. A localized relative time, like "5 min ago". |
| `logic.functions.identity` | group | — | — | — | Identities. |
| `logic.functions.identity.uid` | function | → [L05] | — | call | A new id from the injected seed. In a reactive position: D2508. |
| `logic.functions.data` | group | — | — | — | Reading and writing in nested data (`data.path`) and in trees (`data.tree`). |
| `logic.functions.data.get` | function | → [L05] | — | call | The value at a `datapath`. |
| `logic.functions.data.put` | function | → [L05] | — | call | A copy with the value at a path replaced. |
| `logic.functions.data.merge` | function | → [L05] | — | call | A copy with fields merged at a path. |
| `logic.functions.data.delete-at` | function | → [L05] | — | call | A copy with an element or a key removed. |
| `logic.functions.data.tree-find` | function | → [L05] | — | call | The first matching descendant. |
| `logic.functions.data.tree-path` | function | → [L05] | — | call | The path of the first matching descendant. |
| `logic.functions.data.tree-flatten` | function | → [L05] | — | call | Every descendant, in pre-order. |
| `logic.functions.data.tree-entries` | function | → [L05] | — | call | Every descendant with its depth and path. |
| `logic.functions.data.tree-map` | function | → [L05] | — | call | Every descendant transformed. |
| `logic.functions.data.tree-filter` | function | → [L05] | — | call | The descendants that do not match removed. |
| `logic.functions.data.tree-insert` | function | → [L05] | — | call | A node inserted into a tree. |
| `logic.functions.document` | group | — | — | — | Package documents. The editor uses them; they never run text as code → [L08]. |
| `logic.functions.document.parse-package` | function | → [L05] | — | call | Parses package files into a document. |
| `logic.functions.document.format-package` | function | → [L05] | — | call | The canonical files and line map of a document. |
| `logic.functions.document.merge-package` | function | → [L05] | — | call | Three native package documents merged by source identity with explicit conflicts and choices; pure, no disk or history writes. |
| `logic.functions.document.check` | function | → [L05] | — | call | Every publish check and the required engine. |
| `logic.functions.document.expand` | function | → [L05] | — | call | `env`. The canvas trees of a top-level thing named by its canonical source identity; returns a list, including every repeated root. |
| `logic.functions.document.examples` | function | → [L05] | — | call | The names of a root's examples. |
| `logic.functions.document.run-commands` | function | → [L05] | — | call | Editor komutlarını atomik transaction olarak uygular; son checker reddinin adayını ayrı draft olarak döndürür. |
| `logic.functions.document.run-command` | function | → [L05] | — | call | Runs one editor command on a document: the resulting document, open page and selection, or why the command was refused. |
| `logic.functions.document.token-import` | function | → [L05] | — | call | Native DTCG codec ile verilen dosyalardan ordinary command taslağı ve konumlu tanılar; belgeye yazmaz. |
| `logic.functions.document.token-export` | function | → [L05] | — | call | Native DTCG codec'in deterministik Format/Resolver metinleri ve tanıları; I/O yapmaz. |
| `logic.functions.document.value-builder` | function | → [L05] | — | call | Ortak native kurucu; aynı mantıksal günlük ücreti, canonical kaynak parçaları hedefe yazılmadan mevcut VM denetimi ve gerçek native alan sınırları. Finish ordinary command verir; belgeyi değiştirmez. |
| `logic.functions.document.value-controls` | function | → [L05] | — | call | A thing line's single-value choice texts and literal input kinds from its schema facet or instance parameter type; does not write the document or search command completion. |
| `logic.functions.document.escape-identity` | function | → [L05] | — | call | Escapes one part of a document identity. |
| `logic.functions.document.parse-expr` | function | → [L05] | — | call | Parses a single expression. |
| `logic.functions.document.format-expr` | function | → [L05] | — | call | Writes a single expression. |
| `logic.functions.document.expr` | function | → [L05] | — | call | Builds a single expression node. |
| `logic.functions.document.parse-type` | function | → [L05] | — | call | Bir declaration type node'unu okur. |
| `logic.functions.document.parse-value` | function | → [L05] | — | call | Parses a single member value as a line with the given key would read it. |
| `logic.functions.document.format-value` | function | → [L05] | — | call | Writes a single member value for a given key. |
| `logic.functions.document.parse-key` | function | → [L05] | — | call | Parses a key into canonical key text. |
| `logic.functions.document.check-value` | function | → [L05] | — | call | Parses a member value for a key and checks it against the key's type without a package. |

---

## 13 EVENTS

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `events` | group | — | — | — | Domain: handling, emitting and declaring events. An ontology event is handled with its own path as the key (`interaction.pointer.click: …`); this domain holds the keys for custom events, the capture phase and listening to other things. No shorthand. |
| `events.on` | handler | `action \| list<action>` | — | key refs custom-events; actions | `key .<custom-event>`. Handles a custom event on the thing and wherever it passes while bubbling. payload: the declared record, or none (D2309). bubbles yes; builtins —; activation inherit. Resolution: D1601, D1602 → [L06]. |
| `events.emit` | construct | — | — | operands event: refs custom-events; payload: record | syntax: the `emit N [record]` action; `op emit`. D1603 → [L06]. |
| `events.listen` | handler | `action \| list<action>` | — | key thing: things; event: refs custom-events or events; actions | `key .<thing>.<event>`. When the event is dispatched at the listened thing, runs right after that thing's own keys: in the bubble phase, or at the target of an event that does not bubble. payload, bubbles, builtins, activation: the event's. Into a thing repeated from outside: D1003 → [L06]. |
| `events.propagate` | construct | — | — | — | syntax: the `stop` symbol in an action slot. Ends propagation after the current thing; D3701 → [L06]. |
| `events.capture` | handler | `action \| list<action>` | — | key refs custom-events or events bubbling; actions | `key .<event>`. Runs the value in the capture phase. payload, builtins, activation: the event's. An event that does not bubble: D3703 → [L06]. |
| `events.prevent` | construct | — | — | — | syntax: the `prevent` symbol in an action slot. Cancels the built-in behaviors of the current event; D3702 → [L06]. |
| `events.custom` | declaration | `event-declarations` | — | entries | syntax: `[n, n: RecordType]`. Declares custom events; on a template root it is the template's interface. On an instance: D3008. A payload that is not a record: D3601 → [L06], [L03]. |

---

## 14 ACTIONS

Action'lar handler, trigger ve handle satırlarının değeridir; action slot'ları ve sıra [06-behavior][L06]'da, savepoint'ler ve maliyetler [07-runtime][L07] §4'tedir. Bu kategori ontology'nin action kelimelerini tutar. Diğer action kelimelerinin kayıtları kendi alanlarındadır: `let` → `logic.derive`; `if` → `logic.if`; `each` → `logic.each`; `after`, `every`, `debounce`, `throttle` → `logic.*`; `emit`, `stop`, `prevent` → `events.emit`, `events.propagate`, `events.prevent`; `reload` → `data.async.reload`; `undo`, `redo`, `clear-history` → `state.history.undo`, `state.history.redo`, `state.history.clear`.

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `actions` | group | — | — | — | Domain: action words. No shorthand. |
| `actions.set` | construct | — | — | operands target: lvalue; value: typed or actions | syntax: `set lv = v`; `op set`. A target that cannot be written: D2706 → [L06]. |
| `actions.toggle` | construct | — | — | operands target: lvalue | syntax: `toggle lv`, `toggle v in lv`; `op toggle` → [L06]. |
| `actions.increment` | construct | — | — | operands target: lvalue | syntax: `increment lv [by e]`; `op increment` → [L06]. |
| `actions.add` | construct | — | — | operands target: lvalue | syntax: `add e to lv [at i]`; `op add` → [L06]. |
| `actions.remove` | construct | — | — | operands target: lvalue | syntax: `remove e from lv`; `op remove` → [L06]. |
| `actions.show` | construct | — | — | operands thing: things | syntax: `show t`; `op show`. Computed visibility: D3201 → [L06]. |
| `actions.hide` | construct | — | — | operands thing: things | syntax: `hide t`; `op hide` → [L06]. |
| `actions.focus` | construct | — | — | operands thing: things focusable | syntax: `focus t`, `focus none`; `op focus` → [L06]. |
| `actions.scroll` | construct | — | — | operands thing: things scrollable; to: enum start, end or things or record or token number; animated: bool | syntax: `scroll t to e [animated]`; `op scroll`. A target that is not statically a descendant: D3705 → [L06]. |
| `actions.navigate` | construct | — | — | operands screen: refs screens; arguments: record; replace, back: bool | syntax: `navigate s [r] [replace]`, `navigate back`; `op navigate`. `navigate s` only in screen subtrees (D3006); `navigate back` anywhere. `navigate back` realizes `navigation.back` without dispatching it → [L06]; stack → [L07]. |
| `actions.open` | construct | — | — | operands url: bool; target: refs screens or text; arguments: record | syntax: `open s [r]`, `open url e`; `op open`. The screen form opens an overlay layer; the layer's root brings C20 (Rule B2). `open s` only in screen subtrees (D3006); `open url` anywhere. `open url` is bound to a gesture (D3603) → [L06]. |
| `actions.close` | construct | — | — | — | syntax: the `close` symbol in an action slot. Closes the overlay layer that contains `self` → [L06]. |
| `actions.copy` | construct | — | — | operands value: values | syntax: `copy e`; `op copy`. Operand type: D2705. Bound to a gesture (D3603) → [L06]. |
| `actions.invoke` | construct | — | — | operands target: refs contract-actions or refs requests | syntax: `invoke m(p: e, …)`, `invoke system.<group>.<request>(p: e, …)`; `op invoke`. Yields a `handle<T>` with the fields `id`, `status`, `progress`, `result`, `last`, `error`. A missing argument: D4010 on a contract member, D3001 on a system request; a contract member outside a screen subtree: D3006 → [L06]. |
| `actions.cancel` | construct | — | — | operands handle: refs handles | syntax: `cancel h`; `op cancel` → [L06]. |

---

## 15 DATA

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `data` | group | — | — | — | Domain: values, data sources, pagination, nested data and the schema itself. No shorthand. |
| `data.value` | construct | — | — | — | syntax: literals, symbols, texts and `$x` reads → [L05]. |
| `data.object` | construct | — | — | — | syntax: record literals, record types and named types with `key` → [L05]. |
| `data.collection` | construct | — | — | — | syntax: list literals, `list<T>`, `map<T>`, and index and select steps → [L05]. |
| `data.binding` | declaration | `declarations` | — | entries value: refs contract-data | syntax: `{ $n = member(p: e, …) }`. Binds a contract `data` member; `$n` reads a `source<T>` (`data.async`). Only in screen subtrees (D3006). Loading, gated arguments and reloads → [L04]. |
| `data.query` | construct | — | — | — | syntax: the named arguments of a `data.binding` call; `bindings.json` puts each into the path, the query or the body → [L04]. |
| `data.filter` | construct | — | — | — | syntax: the `filter`, `find`, `find-index`, `compact`, `unique`, `tree-filter` functions. |
| `data.sort` | construct | — | — | — | syntax: the `sort`, `reverse` functions. |
| `data.map` | construct | — | — | — | syntax: the `map`, `to-map`, `tree-map` functions. |
| `data.aggregate` | construct | — | — | — | syntax: the `count`, `sum`, `min`, `max`, `all`, `some`, `group-by` functions. |
| `data.pagination` | group | — | — | — | `activators: source`. Loads the next pages of a paged source as the user scrolls. Rules D1–D5. No shorthand. |
| `data.pagination.source` | leaf | `source<list<any>>?` | `none` | refs sources | A static reference: the `$name` of such an entry. Anything else: D3501; for a parameter the check runs at every instance whose argument is a `data.binding` entry. Every `source<list<T>>` is assignable to this type ([L05] §3.7 item 9). |
| `data.pagination.threshold` | leaf | `length` | `400` | token length | `range ≥ 0`. How close to the loading edge a page is requested (Rule D2). `%` is a percentage of the scroller's visible size on the paging axis. |
| `data.pagination.edge` | leaf | `start \| end` | `end` | enum end, start | The edge that loads more: `end` appends, `start` prepends. Prepended content keeps its place through scroll anchoring ([S03]). |
| `data.async` | construct | — | — | — | syntax: the `source<T>` of a `data.binding` entry; its fields are `value`, `status` (`loading`, `empty`, `error`, `ready`), `error`, `more`, `reloading`, `paging`. States and transitions → [L04]; type → [L05]. |
| `data.async.reload` | construct | — | — | operands source: refs sources | syntax: the `reload $s` action; `op reload` → [L04], [L06]. |
| `data.path` | construct | — | — | — | syntax: the `datapath` type, the `.f`, `[i]`, `[f: v]` lvalue steps and the `get`, `put`, `merge`, `delete-at` functions → [L05]. |
| `data.tree` | construct | — | — | — | syntax: the `[tree f: v]` selector and the `tree-*` functions; a tree is a record whose `children` hold records of the same shape → [L05]. |
| `data.schema` | group | — | — | — | The ontology and the language, as data. Its readouts are global: every thing reads the same value ([S00] §10). No shorthand. |
| `data.schema.entries` | readout | `list<SchemaEntry>` | `[]` | read | Every entry of the running engine, in canonical order ([S00]). |
| `data.schema.language` | readout | `list<LanguageNode>` | `[]` | read | Document node types and ops (each op with its path), action words, action symbols and key-directed keys ([S00] §18). The `data.schema.language.*` paths of [L01] §8 name the language nodes inside this value; they are not schema entries. |
| `data.schema.diagnostics` | readout | `list<{ code: text, severity: error \| warning, message: text, since: text }>` | `[]` | read | The code registry of the running engine ([L10]). |
| `data.package` | group | — | — | — | The running package's own files, as data. Its readouts are global: every thing reads the same value ([S00] §10). No shorthand. |
| `data.package.files` | readout | `map<text \| file>` | `{}` | read | Exactly the entries of the archive the running package was loaded from ([L09] §7.1), in its order: by path relative to the package folder, `packages/` and `embedded/` included. A `.dsn` file whose bytes are NFC UTF-8 is that text; every other file is a `file` named by the path's last segment. Reading it has no effect. An embedded package reads its own files, never its host's. `parse-package(self.data.package.files).document` is the running package's document ([L05] §15.9). |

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
| `network` | group | — | — | — | Domain: the requests the binding adapter makes, their responses and their streams. No shorthand. |
| `network.request` | construct | — | — | — | syntax: not in the language. Every `invoke` of a contract action and every data load: the HTTP request the binding adapter builds from `bindings.json`. The design never sees a URL → [L04]. |
| `network.response` | handler | `action \| list<action>` | — | key refs handles; actions | `key (<handle>)`. Delivered once when the handle is terminal: contract-action, system-request and timer handles. payload `{ status: success \| error \| cancelled, result: T?, error: Error? }`. bubbles no: only the things whose key argument holds the handle receive it. builtins —; activation no. Argument: D3602 → [L06]. |
| `network.stream` | handler | `action \| list<action>` | — | key refs handles; actions | `key (<handle>)`. Delivered once for each chunk of a stream handle, in arrival order. payload: the chunk of a `handle<stream<T>>`, `T`. bubbles no; builtins —; activation no. Argument: D3602, D3704 → [L06]. |
| `network.websocket` | construct | — | — | — | syntax: a contract action whose result is `stream<T>` and that is bound with `"stream": "websocket"` in `bindings.json` → [L04]. |
| `network.upload` | construct | — | — | — | syntax: a contract action with a `file` parameter and `progress: true`, bound with `"body": "multipart"`; progress is read from the handle's `.progress` → [L04]. |
| `network.download` | construct | — | — | — | syntax: `invoke system.file.save(name: …, url: …)` ([S05]). |
| `network.external` | construct | — | — | — | syntax: a contract `action` declaration used with `invoke`. Its result is `T`, `stream<T>` or `none`; the handle statuses are `pending`, `streaming`, `success`, `error`, `cancelled` → [L04]. |

---

## 17 NAVIGATION

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `navigation` | group | — | — | — | Domain: screens as destinations, the destination stack, back requests, deep links and screen transitions. No shorthand. |
| `navigation.route` | leaf | `text?` | `none` | text | `static`. A screen's URL pattern: a route built from `/`, literal segments and `:name` segments from the screen's parameters that the route can name; or `"*"`. Pattern, parameters, only on screen roots (D3401), literal only (D3404) → [L03] §14. Matching and the web address: Rules N1–N3. conventions C22 (Rule B4). |
| `navigation.destination` | construct | — | — | — | syntax: a screen named by `navigate` or `open`, whose record fills its `structure.parameters` → [L03]; the destination stack → [L07]. |
| `navigation.current` | readout | `{ screen: text, arguments: map<any>, overlay: boolean }` | `{ screen: "", arguments: {}, overlay: false }` | read | The destination or overlay layer that contains the thing: the screen's name, its arguments by parameter name without `$`, and whether the layer is an overlay layer. |
| `navigation.history` | readout | `list<{ screen: text, arguments: map<any> }>` | `[]` | read | The destination stack, bottom first; overlay layers are not in it. Global within a running package; an embedded package has its own stack. |
| `navigation.back` | handler | `action \| list<action>` | — | actions | `key —`. The platform's back request; its sources are in Rule B3. payload none. bubbles yes: from the focused thing, or from the top layer's root if nothing is focused. builtins: closing the top overlay layer; otherwise popping the top destination; otherwise handing the request back to the platform, which leaves the page or the app. activation no → [L06]. conventions C21. |
| `navigation.deep-link` | construct | — | — | — | syntax: none of its own. Opening the app at a URL; the URL is matched against the `navigation.route` values: Rules N1–N3. The launch stack → [L03] §13, [L07]. |
| `navigation.transition` | mode-group | `push \| fade \| instant` | `push` | enum push, fade, instant | `alternatives: push, fade, instant`. How a destination screen enters and leaves: Rules N4–N6. Only on screen roots (D3401). |
| `navigation.transition.push` | alternative | — | — | — | The screen enters sliding from the `from` edge and leaves sliding back to it. |
| `navigation.transition.push.from` | leaf | `end \| bottom` | `end` | enum end, bottom | `end`: the end edge, mirrored in right-to-left layouts. `bottom`: a sheet. |
| `navigation.transition.fade` | alternative | — | — | — | The incoming screen's opacity goes from 0 to 1 above the outgoing one; a popped screen's from 1 to 0. |
| `navigation.transition.instant` | alternative | — | — | — | No motion. `duration` and `easing` have no effect (D2105 if `instant` is a literal). |
| `navigation.transition.duration` | leaf | `duration` | `300ms` | steps 150ms, 200ms, 250ms, 300ms, 400ms, 500ms; token duration | `range ≥ 0ms`. The duration of `push` and `fade`. `steps` are provisional. |
| `navigation.transition.easing` | leaf | `Easing` | `ease-in-out` | enum of Easing; token; record | The easing of `push` and `fade`. `spring` uses the destination root's `motion.spring` ([S05]). |

`navigation.back` satırındaki `builtins`, adres taşımayan isteklerin varsayılanıdır. Hedef adres taşıyan tarayıcı Back'i B3'e göre önceki mount'a döner veya adresten yeniden kurar. Her iki kaynak aynı event'i dispatch eder; payload `none`, bubbles yes ve activation no değişmez.

### Kurallar

**N1. Eşleşme.** Gelen bir URL'nin path'i `/` ile segmentlere ayrılır; sondaki `/` yok sayılır. Literal segmentler percent-decode edilmiş URL segmentiyle byte byte karşılaştırılır. Bir `:name` segmenti percent-decode edilir ve parameter'ın type'ına çevrilir; query parametreleri aynı adlı diğer parameter'ları doldurur, bilinmeyen query anahtarları yok sayılır, tekrar eden bir anahtarın ilk değeri geçer. Çevirme: `text` olduğu gibi; `number` ASCII ondalık (`-12.5`); `boolean` `true` ya da `false`; symbol union bir üyenin adı. Çevrilemeyen bir değer ya da URL'de karşılığı olmayan required bir parameter route'u eşleşmemiş sayar ([03-things][L03] §14).

**N2. Seçim ve deep link.** Birden çok route eşleşirse daha çok literal segmenti olan kazanır; eşitlikte, farklı oldukları ilk segmentte literal olan kazanır. `"*"` sadece başka hiçbir route eşleşmezse seçilir. Launch'ta eşleşen screen stack'i [03-things][L03] §13'teki gibi kurar. Çalışırken gelen bir link'in eşleşen screen'i, argument'larıyla `navigate` gibi push edilir. Eşleşme yoksa link yok sayılır (R7101).

**N3. Web adresi.** Web shell adres çubuğunda en üstteki destination'ın route'unu gösterir. `:name` segmentleri argument'larla, percent-encode edilerek doldurulur. Segmentte olmayan ve bir route'un adlandırabileceği type'taki parameter'lardan argument'ı default'undan farklı olanlar, bildirim sırasıyla query parametresi olur. Değerler N1'deki biçimle yazılır. Route'u olmayan bir screen en üste geldiğinde adres değişmez. Tarayıcının ileri tuşu, gittiği girişin URL'sini çalışırken gelen bir link olarak verir (N2). Geri tuşu aynı URL'yi `history-back` input'uyla taşır (B3). Shell mount önekini kaldırır; core yalnız package'a göre route'u görür. Tarayıcı geçmişinde yalnız adres ve giriş kimliği bulunur; tasarımın state'i core'daki destination mount'larında kalır.

**N4. Ne zaman oynar.** `navigate` ile push ya da replace edilen, ve çalışırken bir link ile push edilen screen'in kökündeki `navigation.transition` oynar; değer commit anında değerlendirilir. Pop'ta (`navigate back` ve `navigation.back`'in varsayılanı) çıkan screen'in değeri tersine oynar.

**N5. Ne zaman oynamaz.** Launch'ta kurulan ilk stack geçiş oynamaz. `open` ile açılan bir overlay layer bu leaf'i kullanmaz; kökünün `motion.transition.enter` ve `exit`'i oynar ([S05]).

**N6. Geçiş sırasında** iki screen de boyanır ve sadece gelen screen input alır ([07-runtime][L07]).

---

## Evrensel davranışlar

Bu alanların capability'leri aşağıdaki evrensel davranışları getirir; katalog kimlikleri C19–C22'dir ([03-interaction-input][S03]). Tasarımcı bunları tasarlamaz ve açmaz; capability bir thing'de bulunduğunda kendiliğinden çalışırlar. Uygulama bunlara sıradan handler satırlarıyla tepki verebilir ya da `prevent` ile iptal edebilir. Tuş adımlarının yerleşik tuş zincirindeki yeri [06-behavior][L06] §6.6'dadır.

**B1 (C19). `state.history`: geri alma tuşları.** Tuş zincirinde text editing adımından sonra `mod+z` `undo`'yu, `mod+shift+z` `redo`'yu çalıştırır; `responsive.platform.os` `windows` iken `ctrl+y` de `redo`'yu çalıştırır. Hedef, tuşun gittiği thing'in (focus'taki thing ya da en üst layer'ın root'u) geri alınacak (ileri alınacak) adımı olan `state.history` bloğunu taşıyan en yakın ancestor-or-self'idir. Aynı thing'de iki katman da history taşıyorsa önce adımı olan instance stack'i, o uygun değilse adımı olan template stack'i seçilir; readout'ların katman önceliği değişmez ([L04] §4.5). Böyle bir blok yoksa tuş tüketilmez. Kendi undo'su açık olan, focus'taki bir text input bu tuşları önce tüketir ([S03]). İptal: o tuş basışının bir handler'ında `prevent`.

**B2 (C20). Overlay layer: odak ve Escape.** `open` ile açılan bir overlay layer'ın kökü focus'u tuzağa alır ve modal semantics taşır ([06-behavior][L06]). En üst layer bir overlay layer iken tuş zincirinin hiçbir adımının tüketmediği bir `Escape` basışı, tuşun gittiği thing'e takip eden bir görev olarak `navigation.back` dispatch eder; onun varsayılanı o layer'ı kapatır. İptal: o tuş basışının ya da `navigation.back`'in bir handler'ında `prevent`.

**B3 (C21). `navigation.back`: kaynaklar.** Shell'in `back` input'u bu event'i dispatch eder: Android'in geri tuşu ve geri hareketi, native iOS shell'inde ekranın leading kenarından kaydırma. Tarayıcı geri tuşu `history-back` ile hedef URL'yi taşır ve aynı event'i dispatch eder. İptal edilmezse N1 ile çözülen screen ve argument'larına sahip en yakın önceki destination'a döner; böyle bir mount yoksa hedef top destination'ın yerine kurulur. Bu ikinci durum sayfa yenilendikten sonraki geri geçişi de kapsar. Eşleşme yoksa R7101 verir, input tüketilmez. `prevent` edilmemiş bir fare geri tuşu basışı ve B2'deki `Escape` de bu event'i dispatch eder; adres taşımayan bu kaynakların varsayılanı satırındaki `builtins`'tir. İptal: bir `navigation.back` handler'ında `prevent`.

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
[L09]: ../09-engine-publish-security.md
[L10]: ../10-diagnostics.md
[S00]: 00-model.md
[S03]: 03-interaction-input.md
[S05]: 05-motion-responsive-system-structure.md
