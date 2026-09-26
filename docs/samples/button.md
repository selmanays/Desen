# Sample: Button

Tek bir button template'i ve tüm variant'ları: 3 size, 4 variant, 4 content biçimi ve 6 status. Toplam 288 görünüm, hepsi aynı template'in parameter'ları. Renkler design variable'lardan gelir ve light ya da dark mode'a göre değişir. Button kendisi bir iş yapmaz: basılınca `press` custom event'ini emit eder, ne olacağına instance `events.on.press` ile karar verir.

Kod Desen language 1'dir ve canonical formatter'ın yazdığı biçimdedir ([language.md](../language.md), [language/](../language/01-syntax.md)). Package'ın dosyaları:

| Dosya | İçerik |
|---|---|
| `templates/button.dsn` | template |
| `variables/color.dsn` | 16 renk; `scheme` axis'inde `light` ve `dark` |
| `screens/home.dsn` | entry screen: mode'u seçer; bir `save` demo'su ve bütün variant'ların gallery'si |
| `contract.dsn`, `samples/saveChanges.dsn` | demo'nun çağırdığı `saveChanges` action'ı ve editor'de backend'in yerine cevap veren sample'ı |
| `package.dsn` | manifest |

Gösterilmeyen üç vector asset'i gerekir: `assets/vectors/spinner.svg`, `plus.svg` ve `check.svg`.

## `templates/button.dsn`

```
thing button
  existence.enabled: $enabled
  existence.opacity: $enabled ? 1 : 0.4
  geometry.size.width: $content == icon ? $metrics.height : fit
  geometry.size.height: $metrics.height
  // touch targets are at least 44 high
  geometry.size.min.height: self.responsive.pointer == coarse ? 44 : none
  geometry.transform.scale: $status == pressed ? 0.98 : 1
  layout.flow: horizontal
  layout.distribution.gap: $metrics.gap
  layout.distribution.padding.horizontal: $content == icon ? 0 : $metrics.padding-x
  layout.distribution.alignment: center
  layout.distribution.justification: center
  appearance.fill.color: $background
  appearance.border.width: $variant == secondary ? 1 : none
  appearance.border.color: var(color.border)
  appearance.border.radius: $metrics.radius
  // focus ring: two spread shadows outside the layout; focus-visible is keyboard-only
  appearance.effect.shadow: self.interaction.focus.focus-visible ? [{ spread: 2, color: var(color.surface) }, { spread: 4, color: var(color.focus) }] : none
  // Enter and Space arrive here as a keyboard click (C1); a disabled button gets no click
  interaction.pointer.click: if not $loading then emit press
  interaction.focus.focusable: $enabled
  interaction.cursor: not $enabled ? default : $loading ? progress : pointer
  // status priority: disabled > loading > pressed > hover > default
  state.derived: { $status = not $enabled ? disabled : $loading ? loading : self.interaction.pointer.pressed ? pressed : self.interaction.pointer.hovered ? hover : default, $metrics = match $size { sm: { height: 28, padding-x: 10, icon: 14, font-size: 12, gap: 4, radius: 6 }, md: { height: 36, padding-x: 14, icon: 16, font-size: 14, gap: 6, radius: 8 }, lg: { height: 44, padding-x: 18, icon: 20, font-size: 16, gap: 8, radius: 10 } }, $background = match ($variant, $status) { (primary, hover): var(color.primary-hover), (primary, pressed): var(color.primary-pressed), (primary, _): var(color.primary), (secondary, hover): var(color.surface-hover), (secondary, pressed): var(color.surface-pressed), (secondary, _): var(color.surface), (ghost, hover): var(color.ghost-hover), (ghost, pressed): var(color.ghost-pressed), (ghost, _): none, (danger, hover): var(color.danger-hover), (danger, pressed): var(color.danger-pressed), (danger, _): var(color.danger) }, $foreground = match $variant { primary: var(color.on-primary), secondary: var(color.text), ghost: var(color.text), danger: var(color.on-danger) } }
  events.custom: [press]
  motion.transition.properties: [appearance.fill.color, geometry.transform.scale]
  motion.transition.duration: 100ms
  accessibility.role: button
  // the accessible name; the only name when content is icon
  accessibility.label: $label
  accessibility.state.busy: $loading
  structure.template: true
  structure.parameters: { $size: sm | md | lg = md, $label: text, $icon: vector?, $variant: primary | secondary | ghost | danger = primary, $content: label | icon-label | label-icon | icon = label, $loading: boolean = false, $enabled: boolean = true }
  structure.example: { label: "Button" }

  thing leading-icon
    existence.visible: $content == icon-label or $content == icon
    existence.opacity: $loading ? 0 : 1
    geometry.size.width: $metrics.icon
    geometry.size.height: $metrics.icon
    content.vector: $icon
    content.vector.fill: $foreground

  // opacity 0 hides the label while loading but keeps its width
  thing label
    existence.visible: $content != icon
    existence.opacity: $loading ? 0 : 1
    content.text.value: $label
    content.text.weight: 500
    content.text.size: $metrics.font-size
    content.text.fill: $foreground
    content.text.wrapping: off
    content.text.overflow: ellipsis

  thing trailing-icon
    existence.visible: $content == label-icon
    existence.opacity: $loading ? 0 : 1
    geometry.size.width: $metrics.icon
    geometry.size.height: $metrics.icon
    content.vector: $icon
    content.vector.fill: $foreground

  thing spinner
    existence.visible: $loading
    geometry.position: absolute
    geometry.position.alignment: center
    geometry.size.width: $metrics.icon
    geometry.size.height: $metrics.icon
    content.vector: spinner
    content.vector.fill: $foreground
    motion.animation.from: { geometry.transform.rotate: 0deg }
    motion.animation.to: { geometry.transform.rotate: 360deg }
    motion.animation.duration: 800ms
    motion.animation.easing: linear
    motion.animation.repeat: infinite
```

`content`: `label` sadece yazı, `icon-label` solda icon, `label-icon` sağda icon, `icon` sadece icon. `text` bir built-in type adı olduğu için member olamaz; yazının adı bu yüzden `label`'dır.

### Değer tabloları

Formatter declaration değerlerini hiç kırmaz, bu yüzden `state.derived` tek satırdır. Aynı değerler tablo olarak:

`$metrics = match $size`:

| | sm | md | lg |
|---|---|---|---|
| `height` | 28 | 36 | 44 |
| `padding-x` | 10 | 14 | 18 |
| `icon` | 14 | 16 | 20 |
| `font-size` | 12 | 14 | 16 |
| `gap` | 4 | 6 | 8 |
| `radius` | 6 | 8 | 10 |

`$background = match ($variant, $status)` ve `$foreground = match $variant`. Disabled ve loading default rengi kullanır:

| variant | default | hover | pressed | foreground |
|---|---|---|---|---|
| primary | `color.primary` | `color.primary-hover` | `color.primary-pressed` | `color.on-primary` |
| secondary | `color.surface`, border `color.border` | `color.surface-hover` | `color.surface-pressed` | `color.text` |
| ghost | `none` (boyanmaz) | `color.ghost-hover` | `color.ghost-pressed` | `color.text` |
| danger | `color.danger` | `color.danger-hover` | `color.danger-pressed` | `color.on-danger` |

`$status`, öncelik sırasıyla:

| status | ne zaman | görünüm |
|---|---|---|
| disabled | `not $enabled` | opacity 0.4; engine activation event'lerini düşürür |
| loading | `$loading` | spinner; label görünmez ama yerini tutar; click `press` emit etmez |
| pressed | `self.interaction.pointer.pressed` | pressed rengi, scale 0.98 |
| hover | `self.interaction.pointer.hovered` | hover rengi |
| default | diğer durumlar | default renk |
| focus | `self.interaction.focus.focus-visible` | her status'ün üstüne eklenir: 2 px ring |

## `variables/color.dsn`

```
variables color: color
  mode scheme: light | dark
  primary
    light: #0D99FF
    dark: #0C8CE9
  primary-hover
    light: #0B87E0
    dark: #0A7AD0
  primary-pressed
    light: #0A75C2
    dark: #0968B3
  on-primary: #FFFFFF
  surface
    light: #FFFFFF
    dark: #2C2C2C
  surface-hover
    light: #F5F5F5
    dark: #383838
  surface-pressed
    light: #EBEBEB
    dark: #444444
  border
    light: #D9D9D9
    dark: #4A4A4A
  text
    light: #111111
    dark: #F5F5F5
  ghost-hover
    light: #0000000D
    dark: #FFFFFF14
  ghost-pressed
    light: #0000001A
    dark: #FFFFFF26
  danger
    light: #F24822
    dark: #E5451F
  danger-hover
    light: #DC3E1C
    dark: #CF3D1B
  danger-pressed
    light: #C43516
    dark: #B83617
  on-danger: #FFFFFF
  focus: var(color.primary)
```

## `screens/home.dsn`

```
thing home
  layout.distribution.gap: 32
  layout.distribution.padding: 24
  layout.distribution.alignment: start
  appearance.fill.color: var(color.surface)
  scroll.scrollable: true
  state.local: { $saving: handle<none>? }
  state.mode: { scheme: self.responsive.preference.color-scheme }
  network.response($saving): set $saving = none

  // the template emits no press while loading, so a second save cannot start
  thing save
    content: icon-label
    icon: check
    label: "Save"
    loading: $saving != none
    events.on.press: set $saving = invoke saveChanges()
    structure.instance: button

  // 3 sizes x 4 variants x 4 contents, each idle, disabled and loading;
  // hover, pressed and focus-visible come from using the idle buttons
  thing size-section
    layout.distribution.gap: 12
    structure.each: [sm, md, lg] as $size

    thing size-title
      content.text.value: match $size { sm: "Small", md: "Medium", lg: "Large" }
      content.text.weight: 600
      content.text.size: 16
      content.text.fill: var(color.text)

    thing variant-row
      layout.flow: horizontal
      layout.distribution.gap: 16
      layout.distribution.alignment: start
      structure.each: [primary, secondary, ghost, danger] as $variant

      thing variant-name
        geometry.size.width: 80
        content.text.value: match $variant { primary: "Primary", secondary: "Secondary", ghost: "Ghost", danger: "Danger" }
        content.text.size: 12
        content.text.fill: var(color.text)

      thing content-column
        layout.distribution.gap: 8
        layout.distribution.alignment: start
        structure.each: [label, icon-label, label-icon, icon] as $content

        thing idle
          content: $content
          icon: plus
          label: "Button"
          size: $size
          variant: $variant
          structure.instance: button

        thing disabled
          content: $content
          enabled: false
          icon: plus
          label: "Button"
          size: $size
          variant: $variant
          structure.instance: button

        thing loading
          content: $content
          icon: plus
          label: "Button"
          loading: true
          size: $size
          variant: $variant
          structure.instance: button
```

- `save`'e basmak `saveChanges` action'ını çağırır. Handle bitene kadar `$saving` doludur ve button loading'dir; `network.response($saving)` handle bitince onu boşaltır.
- `state.mode` `scheme` axis'ini seçer; `var(color.…)` değerleri bu screen'in altında seçilen mode'la çözülür.

## `contract.dsn`

```
action saveChanges(): none
```

## `samples/saveChanges.dsn`

```
sample saveChanges
  delay: 1500ms
```

Editor'ün canvas'ı ve preview'ı `saveChanges` çağrılarına bu sample ile cevap verir: 1,5 saniye sonra başarılı olur. Yayınlanan app'te cevap `bindings.json`'daki binding'den gelir.

## `package.dsn`

```
desen 1

package acme/button
  version: "0.0.0"
  engine: "1.0"
  entry: home
```

## Core ilkeleri

1. **Variant ayrı thing değildir:** Size, variant ve content aynı template'in parameter'larıdır; `state.derived`'deki `match`'ler (`logic.match`) onları `$metrics`'e ve renklere çevirir.
2. **Status önceliği:** disabled > loading > pressed > hover > default; `$status` bu sırayla yazılmış iç içe bir koşuldur. `focus-visible` bunlardan bağımsızdır ve üstüne eklenir.
3. **focus-visible:** Sadece klavyeyle focus olununca true'dur; mouse ile tıklayınca focus ring çıkmaz. Engine ring çizmez; ring template'in `appearance.effect.shadow` satırıdır.
4. **Click'in tanımı:** Press ve release aynı thing üzerinde olmalı. Basılıyken dışarı çıkılırsa `pressed` false olur ve release dışarıdaysa click button'a değil, ortak bir ataya gider; içeri geri girilirse `pressed` geri gelir ([06](../language/06-behavior.md) §5.7).
5. **Loading:** Width değişmez, çünkü label `existence.opacity: 0` ile gizlenir ve yer kaplamaya devam eder. Button enabled kalır, focus'unu ve `progress` cursor'ını korur; sadece click satırı `press` emit etmez. Semantics tree'ye "busy" yazılır (`accessibility.state.busy`).
6. **Disabled:** `existence.enabled` false iken engine button'a hiçbir activation event'i ulaştırmaz, focus'u ondan alır, `hovered` ve `pressed`'i false okur ve `accessibility.state.disabled`'ı kendisi türetir ([06](../language/06-behavior.md) §4.11).
7. **Klavye:** Button focusable olduğu için Enter press'te, Space release'te ona `type: keyboard` bir `interaction.pointer.click` dispatch eder (C1, [06](../language/06-behavior.md) §6.7). Tek click satırı pointer'a da klavyeye de hizmet eder; tuş handler'ı yazılmaz. Auto-repeat aktivasyon üretmez, Space'in press'i tüketildiği için scroll eden bir ata kaymaz.
8. **Press:** Kararı host verir. Template `press` emit eder, instance ne olacağını `events.on.press` ile yazar. Aynı handler key'i instance'ta da yazılırsa ikisi de çalışır, önce template'inki ([03](../language/03-things.md) §5).
9. **Design variables:** `var(...)` değerleri en yakın ancestor'daki `state.mode`'a göre çözülür; mode değişince sadece o variable'a bağlı property'ler yeniden hesaplanır.
10. **Accessible name:** Button'ın adı `$label`'dır. Adı olmayan focusable bir thing D5002 uyarısı alır; tipik durum sadece icon'lu bir button'dır.
11. **Touch:** Pointer coarse (touch) iken button en az 44 yüksekliğindedir; değilken satır `none` verir ve min height atanmamış kalır.
12. **Tek başına çizim:** Template page'i button'ı `structure.example`'daki `label: "Button"` ve parameter default'larıyla çizer.

## Renderer ilkeleri

1. **Focus ring:** Blur'suz, spread'li shadow'larla çizilir; button'ın layout'unu değiştirmez.
2. **Scale:** Basılıyken 0.98 scale, part'a transform olarak gelir. Text ve icon o scale'de yeniden çizilir, bulanıklaşmaz.
3. **Spinner:** Her frame'de sadece kendi alanı yeniden çizilir. Spinner görünmezken animation çalışmaz ve frame üretilmez.
4. **Keskin border:** 1 piksellik border'lar pixel grid'e oturtulur.
5. **Layer opacity:** Disabled opacity button'a tek bir layer olarak uygulanır; icon ve text ayrı ayrı soluklaşıp üst üste binmez.

## Ontology'ye katkısı

`structure` (`template`, `parameters`), `interaction.pointer.hovered`, `interaction.pointer.pressed`, `interaction.focus.focus-visible`, `content.text.fill`, `state.variables`, `state.mode`.

## Agent ile kurulum

Agent bu sample'ı [agent.md](../agent.md)'deki döngüyle kurar ve Desen kodu yazmaz. Her adımda engine'in sunduğu sonlu seçeneklerden birini seçip bir editor komutu çalıştırır; değerler burada sadece okunsun diye [language.md](../language.md) gösterimiyle yazıldı.

### İstek

> Bir button template'i yap. sm, md ve lg boyutları, primary, secondary, ghost ve danger variant'ları olsun. Sadece yazı, solda icon, sağda icon ya da sadece icon gösterebilsin. Loading ve disabled halleri, hover ve pressed renkleri, klavyeyle gelince focus ring'i olsun. Renkler design variable'lardan gelsin, light ve dark mode'a uysun.

### Bağlam

Jev'in state'i (Desen'in `state` alanı değil) her adımda şunları içerir:

- **İstek:** kullanıcının yukarıdaki metni.
- **Belge:** o anki package, `data.schema` ile birlikte agent'ın anlayacağı yapıda. Package'ta `home` screen'i (root thing'i `home`), `variables/`'ta light ve dark mode'lu renkler ve `assets/`'te vector'ler olduğu varsayılır.
- **Adımın bağlamı:** seçili thing, son komut ve checker'ın sonucu, yarım kalan seçim zinciri (ör. `geometry → size`) ve kurulmakta olan ifade (ör. `$content == icon ? _ : _`).
- **Seçenekler:** Her sorunun seçeneklerini engine `data.schema`'dan ve o anki belgeden üretir. Agent path ya da değer yazmaz. Bir state, örneğin `$metrics`, ancak tanımlandıktan sonra seçenek olur.
- **Ölçekler:** Sample ham sayılar kullanır; package'ta number ya da length token'ı yoktur. Token'sız bir package'a sunulacak değerler açık bir soru olduğundan ([08](../language/08-document-editor.md) §8.6), engine'in şu adımları sunduğu varsayılır: control height `28 36 44`, space `0 2 4 6 8 10 14 18`, icon `14 16 20`, font size `12 14 16`, radius `6 8 10`, border width `1`, font weight `500`, opacity `0 0.4 1`, scale `0.98 1`, duration `100ms 800ms`, angle `0deg 360deg`. Her sayı bu adımlardan Choice ile seçilir ve literal olarak yazılır.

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
- Her komuttan önce "Hangi işlem?" Choice'u sorulur. Tabloda satır 2, 6, 8 ve 10'da, sonra seçimin `set` olmadığı yerlerde görünür; diğer satırlarda seçim `set`'tir.
- Her text model çağrısından önce "Değer nereden?" ya da "Ad nereden?" Choice'u sorulur (satır 4).

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| | **`button` template'i, tam ayrıntı** | | | |
| 1 | Package hazır mı? (Noul) | `The package defines every color variable this request needs, in light and dark modes.` | ≈ 1 | — |
| 2 | Hangi işlem? (Choice) | `open`, `select`, `add`, `set`, `remove`, `create`, `rename`, …, `done` | `create` | — |
| 3 | Ne yaratılsın? (Choice) | `screen`, `template`, `type`, `contract-type`, `data-member`, `action-member`, `collection` | `template` | — |
| 4 | Ad nereden? (Choice) | `template-1` (engine), `generate with text model` | `generate with text model` | — |
| 5 | Template adı (text model) | — | `button` | `create(template, button, none)` |
| 6 | Hangi işlem? (Choice) | same as #2 | `open` | — |
| 7 | Hangi page? (Choice) | `button`, `home` | `button` | `open(button)` |
| 8 | Hangi işlem? (Choice) | same as #2 | `select` | — |
| 9 | Hangi node? (Choice) | `button` (canvas), `color` collection, manifest, `none` | `button` | `select(button)` |
| 10 | Hangi işlem? (Choice) | same as #2 | `set` | — |
| 11 | Alan → property (Choice ×2) | domains; `slot`, `parameters`, `example`, `spread`, `package` | `structure` → `parameters` | — |
| 12 | Sonraki entry? (Choice) → parameter adı (text model) | `add entry`, `finish` | `add entry` → `size` | — |
| 13 | Type (Choice) | `text`, `number`, `length`, `boolean`, `color`, `vector`, `new symbol union`, types of `types.dsn` | `new symbol union` | — |
| 14 | Union üyeleri (text model) | — | `sm`, `md`, `lg` | — |
| 15 | `none` alabilir mi? (Choice) | `required`, `or none` | `required` | — |
| 16 | Default (Choice) | `sm`, `md`, `lg`, `no default` | `md` | — |
| 17 | Diğer 6 parameter için #12–16 (text model: 6 ad, 2 üye listesi; Choice ×~24), sonra Sonraki entry? → `finish` | same as #12, #13, #15, #16 | `label: text`; `icon: vector?`; `variant: primary \| secondary \| ghost \| danger = primary`; `content: label \| icon-label \| label-icon \| icon = label`; `loading: boolean = false`; `enabled: boolean = true` | `set(structure.parameters, { $size: sm \| md \| lg = md, $label: text, $icon: vector?, $variant: primary \| secondary \| ghost \| danger = primary, $content: label \| icon-label \| label-icon \| icon = label, $loading: boolean = false, $enabled: boolean = true })` |
| 18 | Alan → property (Choice ×2) | domains; `local`, `derived`, `mode` | `state` → `derived` | — |
| 19 | Sonraki entry? (Choice) → state adı (text model) | `add entry`, `finish` | `add entry` → `status` | — |
| 20 | Değerin türü? (Choice) | `constant`, `design variable`, `state or parameter`, `runtime value`, `condition`, `match`, `operator`, `function` | `condition` | — |
| 21 | Status değerleri (text model) | — | `disabled`, `loading`, `pressed`, `hover`, `default` | — |
| 22 | 4 koşul ve 5 dal (Choice) | conditions: boolean parameters, runtime values, `operator` (`not`, `and`, `or`); branches: the 5 new symbols, `condition` | `not $enabled ? disabled : $loading ? loading : self.interaction.pointer.pressed ? pressed : self.interaction.pointer.hovered ? hover : default` | — |
| 23 | Sonraki entry? → state adı (text model); tür → konu (Choice ×2) | `add entry`, `finish`; kinds as #20; `$size`, `$variant`, `$content`, `$loading`, `$enabled`, `$status` | `add entry` → `metrics`; `match` → `$size` | — |
| 24 | `sm` kolunun değeri (Choice; engine `sm`, `md`, `lg` kollarını açar) | kinds as #20, `new record` | `new record` | — |
| 25 | Record alanları (text model) | — | `height`, `padding-x`, `icon`, `font-size`, `gap`, `radius` | — |
| 26 | Alan başına adım kümesi (Choice ×6) | the step sets of Bağlam | control height, space, icon, font size, space, radius | — |
| 27 | Alan değerleri (Choice ×18; `md` ve `lg` alanları `sm`'den gelir) | steps of the chosen set | sm `28 10 14 12 4 6`; md `36 14 16 14 6 8`; lg `44 18 20 16 8 10` | — |
| 28 | Sonraki entry? → state adı (text model); tür → 2 konu (Choice ×3) | `add entry`, `finish`; kinds as #20; subjects, `add subject`, `finish` | `add entry` → `background`; `match` → `$variant`, `$status` | — |
| 29 | 12 kol, her biri desen ve değer (Choice) | patterns: member pairs and `_`; values: 16 color variables, `none` | per variant `(v, hover)`, `(v, pressed)`, `(v, _)` with the colors of the variant table; `(ghost, _)` → `none` | — |
| 30 | Sonraki entry? → state adı (text model); tür → konu (Choice ×2); 4 kol (Choice ×4); Sonraki entry? → `finish` | kinds as #20; subjects; 16 color variables; `add entry`, `finish` | `foreground`; `match` → `$variant`; `var(color.on-primary)`, `var(color.text)`, `var(color.text)`, `var(color.on-danger)`; `finish` | `set(state.derived, { $status = …, $metrics = match $size { sm: {…}, md: {…}, lg: {…} }, $background = match ($variant, $status) {…}, $foreground = match $variant {…} })` (values from #22, #27, #29, #30) |
| 31 | Hangi alan? (Choice) | 23 domains | `geometry` | — |
| 32 | Hangi grup? (Choice) | `position`, `size`, `transform`, `space` | `size` | — |
| 33 | Hangi property? (Choice) | `width`, `height`, `min`, `max`, `aspect-ratio` | `width` | — |
| 34 | Değerin türü? (Choice) | same as #20 | `condition` | — |
| 35 | Koşulun türü → operatör (Choice ×2) | `state or parameter`, `runtime value`, `operator`; `==`, `!=`, `in`, `and`, `or`, `not`, … | `operator` → `==` | — |
| 36 | Sol operand (Choice) | `$enabled`, `$loading`, `$size`, `$variant`, `$content`, `$status`, `runtime value` | `$content` | — |
| 37 | Sağ operand (Choice) | `label`, `icon-label`, `label-icon`, `icon` | `icon` | — |
| 38 | True dalının türü (Choice) | same as #20 | `state or parameter` | — |
| 39 | Hangi değer? (Choice; engine type'a uyanları sunar) | `$metrics.height`, `$metrics.padding-x`, `$metrics.icon`, `$metrics.font-size`, `$metrics.gap`, `$metrics.radius` | `$metrics.height` | — |
| 40 | False dalının türü (Choice) | same as #20 | `constant` | — |
| 41 | Hangi sabit? (Choice) | `fit`, `fill`, control height `28`, `36`, `44` | `fit` | `set(geometry.size.width, $content == icon ? $metrics.height : fit)` |
| 42 | Property (Choice ×3); değer (Choice ×2) | same as #31–41 | `geometry` → `size` → `height`; `$metrics.height` | `set(geometry.size.height, $metrics.height)` |
| 43 | Property (Choice ×4); koşul (Choice) | same as #31–41; runtime values: `responsive` → `pointer` | `geometry` → `size` → `min` → `height`; `self.responsive.pointer == coarse`; `44` : `none` | `set(geometry.size.min.height, self.responsive.pointer == coarse ? 44 : none)` |
| 44 | Property (Choice ×3); koşul (Choice) | same as #31–41; scale `0.98`, `1` | `geometry` → `transform` → `scale`; `$status == pressed`; `0.98` : `1` | `set(geometry.transform.scale, $status == pressed ? 0.98 : 1)` |
| 45 | Property (Choice ×2); değer (Choice ×2) | `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free` | `layout` → `flow`; `horizontal` | `set(layout.flow, horizontal)` |
| 46 | Property (Choice ×3); değer (Choice ×2) | same as #31–41 | `layout` → `distribution` → `gap`; `$metrics.gap` | `set(layout.distribution.gap, $metrics.gap)` |
| 47 | Property (Choice ×3) ×2; değer (Choice ×2) ×2 | alignment symbols of `data.schema` | `alignment` → `center`; `justification` → `center` | `set(layout.distribution.alignment, center)`, `set(layout.distribution.justification, center)` |
| 48 | Property (Choice ×4); koşul (Choice) | same as #31–41; `padding`, `horizontal`, `vertical`, `top`, `end`, `bottom`, `start` | `layout` → `distribution` → `padding` → `horizontal`; `$content == icon`; `0` : `$metrics.padding-x` | `set(layout.distribution.padding.horizontal, $content == icon ? 0 : $metrics.padding-x)` |
| 49 | Property (Choice ×3); değer (Choice ×2) | color states, 16 color variables | `appearance` → `fill` → `color`; `$background` | `set(appearance.fill.color, $background)` |
| 50 | Property (Choice ×3); koşul (Choice) | same as #31–41; border width `1` | `appearance` → `border` → `width`; `$variant == secondary`; `1` : `none` | `set(appearance.border.width, $variant == secondary ? 1 : none)` |
| 51 | Property (Choice ×3); değer (Choice ×2) | 16 color variables | `appearance` → `border` → `color`; `design variable` → `var(color.border)` | `set(appearance.border.color, var(color.border))` |
| 52 | Property (Choice ×3); değer (Choice ×2) | same as #31–41 | `appearance` → `border` → `radius`; `$metrics.radius` | `set(appearance.border.radius, $metrics.radius)` |
| 53 | Property (Choice ×3); koşul, liste ve 2 record (Choice) | runtime values; `new list`; `new record` with the `Shadow` fields of `data.schema`; space steps; color variables | `appearance` → `effect` → `shadow`; `self.interaction.focus.focus-visible`; `[{ spread: 2, color: var(color.surface) }, { spread: 4, color: var(color.focus) }]` : `none` | `set(appearance.effect.shadow, self.interaction.focus.focus-visible ? [{…}, {…}] : none)` |
| 54 | Property (Choice ×2); koşul (Choice) | opacity `0`, `0.4`, `1` | `existence` → `opacity`; `$enabled ? 1 : 0.4` | `set(existence.opacity, $enabled ? 1 : 0.4)` |
| 55 | Property (Choice ×2); değer (Choice ×2) | boolean parameters | `existence` → `enabled`; `$enabled` | `set(existence.enabled, $enabled)` |
| 56 | Property (Choice ×3); değer (Choice ×2) | boolean parameters and states | `interaction` → `focus` → `focusable`; `$enabled` | `set(interaction.focus.focusable, $enabled)` |
| 57 | Property (Choice ×2); iç içe koşul (Choice) | cursor symbols of `data.schema` | `interaction` → `cursor`; `not $enabled` → `default`, `$loading` → `progress`, else `pointer` | `set(interaction.cursor, not $enabled ? default : $loading ? progress : pointer)` |
| 58 | Property (Choice ×3) ×2; değer (Choice) ×2 | leaves of `motion.transition`; animatable paths, `add item`, `finish`; duration steps | `motion` → `transition` → `properties`: `appearance.fill.color`, `geometry.transform.scale`; `duration`: `100ms` | `set(motion.transition.properties, [appearance.fill.color, geometry.transform.scale])`, `set(motion.transition.duration, 100ms)` |
| 59 | Property (Choice ×2); değer (Choice) | roles of `data.schema` | `accessibility` → `role`; `button` | `set(accessibility.role, button)` |
| 60 | Property (Choice ×2); değer (Choice) | `$label`, `generate with text model`, existing texts | `accessibility` → `label`; `$label` | `set(accessibility.label, $label)` |
| 61 | Property (Choice ×3); değer (Choice) | leaves of `accessibility.state`: `selected`, `checked`, `pressed`, `expanded`, `disabled`, `busy`, …; boolean parameters | `accessibility` → `state` → `busy`; `$loading` | `set(accessibility.state.busy, $loading)` |
| 62 | Alan → property (Choice ×2); Sonraki entry? → event adı (text model); Sonraki entry? → `finish` | domains; entries of `events`; `add entry`, `finish` | `events` → `custom`; `add entry` → `press`; `finish` | `set(events.custom, [press])` |
| 63 | Handler: event (Choice ×3); action (Choice) | action kinds: `emit`, `set`, `toggle`, `if … then … else`, …; custom events in scope | `interaction` → `pointer` → `click`; `if` → `not $loading` → `emit` → `press`; no else | `set(interaction.pointer.click, if not $loading then emit press)` |
| 64 | Property (Choice ×2); alan (Choice); değer (Choice → text model) | fields of `structure.example`: the parameters of `button`; `generate with text model`, existing texts | `structure` → `example`; `label`; `generate with text model` → `"Button"` | `set(structure.example, { label: "Button" })` |
| | **Children** | | | |
| 65 | Hangi işlem? (Choice); nereye? (Choice); hangi işlem? (Choice); ad (text model) | `area(button)`, `inside(button)`; `rename` | `add`; `inside(button)`; `rename`; `leading-icon` | `add(inside(button))`, `rename(thing-1, leading-icon)` |
| 66 | 6 property (her biri property Choice ×2–3, değer Choice) | same as #31–41; vectors: `$icon`, vector assets | `existence.visible`: `$content == icon-label or $content == icon`; `existence.opacity`: `$loading ? 0 : 1`; `content.vector`: `$icon`; `content.vector.fill`: `$foreground`; `geometry.size.width`, `height`: `$metrics.icon` | `set(…)` ×6 |
| 67 | #65, `label` için | `before(leading-icon)`, `after(leading-icon)`, `inside(leading-icon)`, …; `rename` | `add`; `after(leading-icon)`; `rename`; `label` | `add(after(leading-icon))`, `rename(thing-1, label)` |
| 68 | 8 property | texts: `$label`, `generate with text model`, existing texts; wrapping and overflow symbols; font weight steps | `existence.visible`: `$content != icon`; `existence.opacity`: `$loading ? 0 : 1`; `content.text.value`: `$label`; `content.text.size`: `$metrics.font-size`; `content.text.weight`: `500`; `content.text.wrapping`: `off`; `content.text.overflow`: `ellipsis`; `content.text.fill`: `$foreground` | `set(…)` ×8 |
| 69 | #65–66, `trailing-icon` için | same as #65–66 | `add`; `after(label)`; `rename`; `trailing-icon`; the 6 properties of #66, but `existence.visible`: `$content == label-icon` | `add(after(label))`, `rename(thing-1, trailing-icon)`, `set(…)` ×6 |
| 70 | #65, `spinner` için | same as #65 | `add`; `after(trailing-icon)`; `rename`; `spinner` | `add(after(trailing-icon))`, `rename(thing-1, spinner)` |
| 71 | 12 property | vector assets; leaves of `motion.animation`; animatable paths; angle and duration steps; easing symbols | `existence.visible`: `$loading`; `geometry.position`: `absolute`; `geometry.position.alignment`: `center`; `geometry.size.width`, `height`: `$metrics.icon`; `content.vector`: asset `spinner`; `content.vector.fill`: `$foreground`; `motion.animation.from`: `{ geometry.transform.rotate: 0deg }`; `motion.animation.to`: `{ geometry.transform.rotate: 360deg }`; `motion.animation.duration`: `800ms`; `motion.animation.easing`: `linear`; `motion.animation.repeat`: `infinite` | `set(…)` ×12 |
| | **Screen ve bitiş** | | | |
| 72 | Mode var mı? (Noul) | `The root thing of home sets state.mode.` | ≈ 0 | — |
| 73 | Hangi işlem? (Choice); hangi page? (Choice); hangi işlem? (Choice); hangi node? (Choice) | pages: `button`, `home`; canvas nodes of `home` | `open`; `home`; `select`; `home` | `open(home)`, `select(home)` |
| 74 | Property (Choice ×2); değer: record → axis (Choice) → tür → runtime value (Choice ×4) | domains; leaves of `state`; axes: `scheme`; runtime values | `state` → `mode`; `scheme`; `runtime value` → `responsive` → `preference` → `color-scheme` | `set(state.mode, { scheme: self.responsive.preference.color-scheme })` |
| 75 | Bitti mi? (Noul ×14 ∥ Score) | see "Bitti kontrolü" | all above the threshold | — |
| 76 | Hangi işlem? (Choice) | same as #2 | `done` | — |

`home`'daki instance'lar (`save` ve gallery), `contract.dsn` ve `samples/saveChanges.dsn` bu tablonun dışındadır. Bir instance `add(…)` ile doğar; `set(structure.instance, button)`, `set(label, …)`, `set(variant, …)` gibi argument komutlarıyla kurulur ve basılınca ne olacağı `set(events.on.press, …)` ile yazılır.

### Text model çağrıları

Text model burada neredeyse sadece ad üretir. Adlar açık metindir; `data.schema`'da ya da belgede seçilecek bir listeleri yoktur. Sayılar, renkler, symbol'ler, path'ler ve ifadeler hep Choice'tan gelir.

| Değer | Adet | Neden |
|---|---|---|
| Template adı: `button` | 1 | Yeni ad (#5). |
| Parameter adları: `size`, `label`, `icon`, `variant`, `content`, `loading`, `enabled` | 7 | Yeni ad (#12, #17). |
| Union üyeleri: `size`, `variant`, `content` | 3 | Yeni symbol'ler; union başına bir çağrı (#14, #17). |
| State adları: `status`, `metrics`, `background`, `foreground` | 4 | Yeni ad (#19, #23, #28, #30). |
| `status` değerleri | 1 | Yeni symbol'ler (#21). |
| `metrics` alan adları | 1 | Yeni alan adları; `md` ve `lg` kolları bunları `sm`'den alır (#25). |
| Event adı: `press` | 1 | Yeni ad (#62). |
| Örnek label: `"Button"` | 1 | Template page'indeki tek başına çizimin metni (#64). |
| Child adları: `leading-icon`, `label`, `trailing-icon`, `spinner` | 4 | Yeni ad (#65, #67, #69, #70). Bir adın seçenekleri engine'in önerisi ve text model'dir; `label`'ın parameter adı olarak belgede geçmesi onu seçenek yapmaz ([08](../language/08-document-editor.md) §8.5). |
| **Toplam** | **23** | |

- Üyeler istekte geçse bile değer olarak text model'den gelir; örneğin "solda icon" `icon-label` olur.
- Üretilen tek görünen metin `structure.example`'ın `"Button"`'ıdır (#64) ve sadece template page'inde görünür. Button'ın metni `label` parameter'ıdır; `content.text.value` ve `accessibility.label` için `$label` Choice ile seçilir (satır 60, 68). Metni instance verir; o zaman text model orada çağrılır.

### Bitti kontrolü

Önce engine'in checker'ı temiz olmalıdır; bu bir Jev sorusu değildir. Sonra şu sorular tek istekte, aynı state'e karşı paralel sorulur:

**Noul:**

- "button is a template."
- "The size parameter has the members sm, md and lg."
- "The size parameter defaults to md."
- "The variant parameter has the members primary, secondary, ghost and danger."
- "The content parameter has the members label, icon-label, label-icon and icon."
- "status gives disabled, loading, pressed, hover and default in this priority."
- "Every color in button comes from a design variable or is none."
- "button shows a focus ring only when focus-visible is true."
- "While loading, label keeps its space and is not visible."
- "button declares the custom event press."
- "A click emits press only when button is not loading."
- "button is focusable while it is enabled."
- "On a coarse pointer, button is at least 44 high."
- "The root thing of home takes its mode from the color scheme preference."

**Score rubric:**

- coverage: every size, variant, content kind and status in the request exists
- tokens: colors come from design variables; sizes, spacing and radius come from the offered steps
- accessibility: role, label, state and focusable are set
- consistency: sm, md and lg grow together

Her Noul eşiğin (ör. 0.9) üstündeyse ve Score yüksekse agent `done` seçer (satır 76). Düşük çıkan ifade bir sonraki adımın bağlamına eklenir ve agent onu düzeltmeye döner.

### Zorlanılan yerler

1. **Type'lar ve package dosyaları.** 16 renk ve light/dark hex değerleri package'ta var sayıldı (satır 1). [08](../language/08-document-editor.md) collection'lar için `create` ve `set`, asset'ler için `add-asset` komutlarını tanımlar; ama hex değerleri sonlu bir seçenek değildir ve vector dosyaları kullanıcıdan gelir. `create(template, button, none)` `templates/button.dsn`'i `structure.template: true` ile yazar; `spinner` vector'ünün `assets/`'te olduğu varsayıldı.
2. **Sıra.** `$metrics` gibi state'ler tanımlanmadan seçenek olmaz; parameter → derived state → property sırası gerekir. Jev her adımda sadece bir sonraki işlemi seçerken bu sıranın bulunması, agent.md'deki "Büyük isteklerin planlanması" açık noktasına bağlıdır.
3. **Type'ı olmayan değerler.** `state.derived` entry'lerinin type'ı yok. Engine'in `status` için "new symbol" seçeneği, `metrics` alanları için Bağlam'daki bütün adım kümelerini sunduğu varsayıldı; kümeyi agent seçer (satır 26).
4. **`background`'da disabled ve loading.** Sample bu status'lere renk vermez. `(variant, _)` kolunun default rengi verdiği varsayıldı. Ghost'un `transparent`'ı `none` olarak seçildi.
5. **Leaf olmayan değerler ve record alanları.** Eski gösterimin çevirisi: `appearance.border: cond ? {…} : none` koşullu `width` ve sabit `color` oldu; `responsive.pointer: coarse → …` `self.responsive.pointer == coarse ? 44 : none` oldu; `geometry.position: { absolute, … }` mode group ile leaf'e (`geometry.position: absolute`, `geometry.position.alignment: center`) bölündü; `[fill, scale]` property path'lerine, `rotate: 0 → 360` `motion.animation.from` ve `.to` path map'lerine çevrildi. Shorthand'i olmayan group'lar (`motion.transition`, `motion.animation`, `accessibility.state`) ve record alan padding leaf satırlarıyla yazıldı. `fit` `width`'in değeridir.
6. **Adlar.** Yeni adlar (template, parameter, state, union üyesi, record alanı, event, child) sonlu bir kümeden gelmez. [08](../language/08-document-editor.md) §8.5'e göre bir ad ya engine'in önerisidir (`template-1`, `thing-1`) ya da text model'den gelir; anlamlı ad için agent text model'i seçer. agent.md text model'i asıl görünen metinler için anar.
7. **Seçenek sayısı.** Alan sorusunda 23, `background` kollarında 20'den fazla desen seçeneği var. Jev'in bu sayılarda ne kadar iyi seçtiği ölçülmeli (agent.md açık nokta).
