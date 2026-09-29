# Desen Language

Son güncelleme: 2026-09-26 · Durum: çekirdek kurallar onaylandı

Design package'ın içeriği Desen diliyle yazılır. Bu doküman dilin onaylanmış çekirdek kurallarını anlatır; detaylı spec bu çekirdeğe göre yazılır ve onunla çelişemez. Tasarımcı bu dili görmez, editor'de görsel olarak çalışır; ilk MVP'de değerlerin Desen yazımıyla girilmesi geçicidir ([mvp.md](mvp.md)). Editor'ün diske yazdığı ve PR'larda görünen şey bu dosyadır.

## Temel ilkeler

1. **Tek node keyword'ü `thing`.** Her tasarım bir thing ile başlar.
2. **Bir thing'in gövdesinde sadece üç tür satır olur:**
   - property satırları: `path: value`
   - child `thing` satırları
   - argument satırları, sadece instance'larda
3. **Her şey property'dir.** Görünüm, davranış, state, template ya da instance olması: hepsi birer property satırıdır.
4. **Property'nin adı ontology'deki tam path'idir:** `appearance.fill.color`.
5. **Metin ile belge birebir.** Tek bir canonical biçim vardır ve editor tam olarak onu yazar. Her property kendi satırında başlar.
6. **Dili sadece core okur.** Renderer ve shell dili hiç görmez.

## Package

```text
store.desen/
  package.dsn        manifest: name, version, required engine, dependencies
  contract.dsn       data and actions the design expects from the backend
  types.dsn          types used by the package
  variables/*.dsn    design variables and modes
  pages/*.dsn        one page with zero or more independent top-level things
  templates/*.dsn    independent reusable thing definitions
  samples/*.dsn      sample content for contract members
  assets/            images, vectors, fonts
```

Screen ve template dosyaları bir thing ile başlar. `bindings.json` package'ın içinde değil, geliştiricinin reposundadır.

## Bir thing

```dsn id=overview-2 file=pages/fixture.dsn wrap=child
thing card
  geometry.size.width: 240
  layout.flow: vertical
  layout.distribution.padding: 16
  appearance.fill.color: #FFFFFF
  appearance.border.radius: 12

  thing title
    content.text.value: "Hello"
    content.text.size: 18
```

Girinti 2 boşluktur. Canonical sıra şöyledir:
1. argument'lar, alfabetik
2. property'ler, ontology sırasıyla
3. child thing'ler

Küçük değerler tek satırdır. Büyük değerler yapılarına göre bölünür: 2 ya da daha fazla action içeren bir liste, ya da 4'ten fazla elemanı olan, 2 seviyeden derin iç içe olan veya bölünen bir eleman taşıyan bir record, declaration, list ya da `match`, her elemanı kendi satırında olacak şekilde yazılır. Bölünüp bölünmeyeceğini satır uzunluğu değil yapı belirler; aynı değer her zaman aynı biçimde yazılır ([08](language/08-document-editor.md)).

## Değerler

| Tür | Örnek |
|---|---|
| number | `12`, `0.5` |
| length | `16`, `50%` |
| duration | `200ms`, `1.5s` |
| angle | `180deg` |
| color | `#0D99FF`, `#0000001A` |
| text | `"Hello {$name}"` |
| boolean | `true`, `false` |
| symbol | `horizontal`, `primary` |
| list | `[a, b, c]` |
| record | `{ x: 1, y: 2 }` |
| none | `none` |

`none`, property'nin atanmadığı anlamına gelir ve sadece bir ifadenin içinde yazılır: `… ? 44 : none`. Atanmamış bir property'nin satırı hiç yazılmaz; o zaman daha zayıf bir kaynak (template root'un satırı ya da `structure.spread`), o da yoksa `data.schema`'daki default geçerlidir.

## İfadeler

```dsn id=overview-3 file=pages/fixture.dsn wrap=properties scope=visual-expression
geometry.size.height: match $size { sm: 28, md: 36, lg: 44 }
geometry.size.min.height: self.responsive.pointer == coarse ? 44 : none
appearance.fill.color: self.interaction.pointer.hovered == true ? #F5F5F5 : #FFFFFF
content.text.value: "{count($items)} items"
```

| Yazım | Anlamı |
|---|---|
| `$name` | bir değer: state, binding, parameter ya da `each` item'ı |
| `@name` | bir thing |
| `self` | satırın ait olduğu thing |
| `self.interaction.pointer.hovered` | bir capability'nin runtime değeri |
| `var(color.primary)` | bir design variable; aktif mode'a göre çözülür |
| `button`, `ui::button` | `structure.instance`'ta bir template adı (`@` almaz); `::` başka bir package'tan gelir |
| `count(...)`, `products()` | `logic.functions`'tan bir function ya da bir contract üyesi |

Operatörler: `+ - * /`, `== != < <= > >=`, `and or not`, `in`, `? :`, `??` ve `match`.

## State

```dsn id=overview-4 file=pages/fixture.dsn wrap=properties
state.local: { $open: boolean = false, $count = 0 }
state.derived: { $empty = $count == 0 }
```

State de bir property'dir; değeri bir declaration record'dur. Declaration record'un entry'leri `$` ile başlar, bu yüzden normal record'la karışmaz.

## Davranış

Bir event bir property'dir. Değeri bir action ya da sırayla çalışan bir action listesidir:

```dsn id=overview-5 file=pages/fixture.dsn wrap=properties scope=events fixture=simple-actions
interaction.pointer.click: toggle $open
interaction.keyboard.key("Enter", press): if not $loading then emit press
logic.when($count > 9): set $count = 0
lifecycle.mount: [
  set $count = 0,
  invoke loadProfile(),
]
```

| Satır | Ne zaman çalışır |
|---|---|
| `interaction.pointer.click: …` | ontology'deki bir event olunca |
| `logic.when(<koşul>): …` | koşul true olduğu anda |
| `events.on.press: …` | `press` adlı custom event gelince |
| `events.listen.<thing>.<event path>: …` | başka bir thing'deki event olunca |

Action'lar:
- **State:** `set`, `let`, `toggle`, `increment`, `add`, `remove`, `undo`, `redo`
- **Ekran:** `show`, `hide`, `focus`, `scroll`, `navigate`, `open`, `close`, `copy`
- **Backend:** `invoke`, `cancel`, `reload`
- **Event:** `emit`, `prevent`, `stop`
- **Kontrol:** `if … then … else …`, `match`, `each … as $x do …`, `after … do …`, `every … do …`, `debounce … do …`, `throttle … do …`

## Template ve instance

`templates/button.dsn`:

```dsn id=overview-6 file=templates/button.dsn include=01-10
thing button
  appearance.fill.color: $variant == primary ? var(color.primary) : var(color.surface)
  interaction.pointer.click: emit press
  events.custom: [press]
  accessibility.role: button
  structure.template: true
  structure.parameters: { $label: text, $variant: primary | secondary = primary }

  thing label
    content.text.value: $label
```

Bir screen'de kullanımı:

```dsn id=overview-7 file=pages/fixture.dsn wrap=child include=overview-6 fixture=simple-actions
thing save
  label: "Save"
  variant: primary
  events.on.press: invoke saveDraft()
  structure.instance: button
```

- `structure.template: true` olan thing tanımlandığı yerde çizilmez; sadece instance'ları aracılığıyla var olur.
- Nokta içermeyen satırlar (`label`, `variant`) template'in parameter'larına giden argument'lardır.
- Template dışarıdaki `$` değerlerini göremez. Dışarıdan değerler parameter ile, thing'ler `structure.slot` ile gelir.
- Instance, template'in davranışına ekleme yapar ama onu değiştiremez. İkisi aynı event'e tepki veriyorsa önce template'inki, sonra instance'ınki çalışır.
- Editor bir template'i bağımsız template çalışma alanında `structure.example`'daki örnekleriyle gösterir. Tek bir örnek argument'lardan oluşan bir record'dur: `structure.example: { label: "Save", variant: primary }`. Adlı örneklerin listesi durumları yan yana gösterir: `structure.example: [{ name: inactive, arguments: { label: "Add" } }, { name: active, arguments: { active: true, label: "Select" } }]`.
- Listeden çoğaltmak için `structure.each` kullanılır:

  ```dsn id=overview-each file=pages/fixture.dsn wrap=child include=overview-6
  thing tool
    label: $tool
    structure.instance: button
    structure.each: ["Select", "Add"] as $tool
  ```

## Contract

`contract.dsn`:

```dsn id=overview-8 file=contract.dsn fixture=catalog-types
data products(): list<Product>
action login(email: text, password: text): User
```

Tasarım bunları şöyle kullanır:

```dsn id=overview-9 file=pages/fixture.dsn wrap=properties scope=credentials include=overview-8
interaction.pointer.click: invoke login(email: $email, password: $password)
data.binding: { $products = products() }
```

Geliştirici `bindings.json`'da her birini bir endpoint'e bağlar.

## Engine ve renderer

```text
.dsn → parse → check → compile → runtime thing tree → layout → draw parts
```

- Dili sadece `desen-core` bilir. Core, Rust ile sıfır dependency yazılır.
- Renderer'a sadece beş draw part gider: rect, text, image, path, layer.
- Shell'e sadece semantics tree ve request'ler gider: HTTP, clipboard, cursor ve benzerleri.

## Diğer kararlar

1. **Dosyalar:** Package bir klasördür (`store.desen/`), dosyaların uzantısı `.dsn`'dir. Bu, önceki JSON biçiminin yerine geçer ([decisions.md](decisions.md) #10).
2. **Girinti:** 2 boşluktur; süslü parantezle blok açılmaz.
3. **Referans işaretleri:** `$` değeri, `@` thing'i, `var()` design variable'ı, `::` başka bir package'ı gösterir.
4. **Yorumlar:** `//` ile yazılır.
5. **Package dosyaları:** Manifest, contract, types, variables ve samples dosyaları thing ile başlamaz, çünkü bir tasarımı değil package'ı anlatırlar. Kendi bildirim satırlarıyla yazılırlar; örneğin contract'ta `data` ve `action`.
6. **Çıkarma:** Çıkarma işaretinin iki yanında boşluk olur (`$a - 1`), çünkü `focus-visible` gibi ontology adları tire içerir.
7. **Text birleştirme:** Text değerleri sadece `"…{$x}…"` ile birleştirilir; `+` text için kullanılmaz.
