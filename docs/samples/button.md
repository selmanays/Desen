# Sample: Button

Tek bir button template'i ve tüm variant'ları: 3 size, 4 variant, 4 content biçimi ve 6 status. Toplam 288 görünüm, hepsi aynı template'in parameter'ları. Renkler design variable'lardan gelir ve light ya da dark mode'a göre değişir. Gösterim: [README](README.md).

## Parameters

```
template button
   structure.parameters:
      label       text
      icon        vector | none
      size        sm | md | lg                                   = md
      variant     primary | secondary | ghost | danger           = primary
      content     text | icon-text | text-icon | icon            = text
      loading     boolean                                        = false
      enabled     boolean                                        = true
      action      action
```

`content`: sadece text, solda icon, sağda icon, sadece icon.

## Variants

Size, `metrics = match(size)`:

| | sm | md | lg |
|---|---|---|---|
| height | 28 | 36 | 44 |
| padding-x | 10 | 14 | 18 |
| icon | 14 | 16 | 20 |
| font-size | 12 | 14 | 16 |
| gap | 4 | 6 | 8 |
| radius | 6 | 8 | 10 |

Variant ve status, `background = match(variant, status)` ve `foreground = match(variant)`:

| variant | default | hover | pressed | foreground |
|---|---|---|---|---|
| primary | `color.primary` | `color.primary-hover` | `color.primary-pressed` | `color.on-primary` |
| secondary | `color.surface`, border `color.border` | `color.surface-hover` | `color.surface-pressed` | `color.text` |
| ghost | transparent | `color.ghost-hover` | `color.ghost-pressed` | `color.text` |
| danger | `color.danger` | `color.danger-hover` | `color.danger-pressed` | `color.on-danger` |

Status'ler, öncelik sırasıyla:

| status | when | appearance |
|---|---|---|
| disabled | `enabled` is false | opacity 0.4, no events |
| loading | `loading` is true | spinner; the label is hidden but keeps its space; no clicks |
| pressed | `self.interaction.pointer.pressed` | pressed color, scale 0.98 |
| hover | `self.interaction.pointer.hovered` | hover color |
| default | otherwise | default color |
| focus | `self.interaction.focus.focus-visible` | added on top of any status: a 2 px ring |

## Design variables

Package seviyesinde tanımlanır; mode, root thing'de `state.mode: responsive.preference.color-scheme` ile seçilir.

```
state.variables                light        dark
   color.primary               #0D99FF      #0C8CE9
   color.primary-hover         #0B87E0      #0A7AD0
   color.primary-pressed       #0A75C2      #0968B3
   color.on-primary            #FFFFFF      #FFFFFF
   color.surface               #FFFFFF      #2C2C2C
   color.surface-hover         #F5F5F5      #383838
   color.surface-pressed       #EBEBEB      #444444
   color.border                #D9D9D9      #4A4A4A
   color.text                  #111111      #F5F5F5
   color.ghost-hover           #0000000D    #FFFFFF14
   color.ghost-pressed         #0000001A    #FFFFFF26
   color.danger                #F24822      #E5451F
   color.danger-hover          #DC3E1C      #CF3D1B
   color.danger-pressed        #C43516      #B83617
   color.on-danger             #FFFFFF      #FFFFFF
   color.focus                 #0D99FF      #0C8CE9
```

## Tree

```
button
│  state.derived: status = not enabled ? disabled
│                        : loading ? loading
│                        : self.interaction.pointer.pressed ? pressed
│                        : self.interaction.pointer.hovered ? hover
│                        : default
│  state.derived: metrics = match(size) { … size table … }
│  state.derived: background = match(variant, status) { … variant table … }
│  state.derived: foreground = match(variant) { … variant table … }
│  layout.flow: horizontal
│  layout.distribution: { gap: metrics.gap, alignment: center, justification: center,
│                         padding: { horizontal: content == icon ? 0 : metrics.padding-x } }
│  geometry.size: { height: metrics.height, width: content == icon ? metrics.height : fit }
│  geometry.transform.scale: status == pressed ? 0.98 : 1
│  appearance.fill.color: background
│  appearance.border: variant == secondary ? { width: 1, color: var(color.border) } : none
│  appearance.border.radius: metrics.radius
│  appearance.effect.shadow: self.interaction.focus.focus-visible
│                            ? [{ spread: 2, color: var(color.surface) },
│                               { spread: 4, color: var(color.focus) }]
│                            : none
│  existence.opacity: enabled ? 1 : 0.4
│  existence.enabled: enabled and not loading
│  interaction.focus.focusable: enabled
│  interaction.cursor: not enabled ? default : loading ? progress : pointer
│  motion.transition: { properties: [fill, scale], duration: 100ms }
│  responsive.pointer: coarse → geometry.size.min.height: 44
│  accessibility.role: button
│  accessibility.label: label                       # required when content == icon
│  accessibility.state: { disabled: not enabled, busy: loading }
│
├─ leading-icon
│     existence.visible: content == icon-text or content == icon
│     existence.opacity: loading ? 0 : 1
│     content.vector: icon
│     content.vector.fill: foreground
│     geometry.size: { width: metrics.icon, height: metrics.icon }
│
├─ label
│     existence.visible: content != icon
│     existence.opacity: loading ? 0 : 1
│     content.text: { value: label, size: metrics.font-size, weight: 500,
│                     wrapping: none, overflow: ellipsis }
│     content.text.fill: foreground
│
├─ trailing-icon
│     existence.visible: content == text-icon
│     existence.opacity: loading ? 0 : 1
│     content.vector: icon
│     content.vector.fill: foreground
│     geometry.size: { width: metrics.icon, height: metrics.icon }
│
└─ spinner
      existence.visible: loading
      geometry.position: { absolute, alignment: center }
      geometry.size: { width: metrics.icon, height: metrics.icon }
      content.vector: spinner
      content.vector.fill: foreground
      motion.animation: { rotate: 0 → 360, duration: 800ms, easing: linear, repeat: infinite }
```

## Logic

```
when interaction.pointer.click if enabled and not loading
  → actions.invoke(action)

when Enter (on press) | Space (on release) if self.interaction.focus.focused
  → actions.invoke(action)
```

## Core ilkeleri

1. **Variant ayrı thing değildir:** Size, variant ve content aynı template'in parameter'larıdır; `logic.match` bunları metrics'e ve renklere çevirir.
2. **Status önceliği:** disabled > loading > pressed > hover > default. `focus-visible` bunlardan bağımsızdır ve üstüne eklenir.
3. **focus-visible:** Sadece klavyeyle focus olununca true'dur; mouse ile tıklayınca focus ring çıkmaz.
4. **Click'in tanımı:** Press ve release aynı thing üzerinde olmalı. Basılıyken dışarı çıkılırsa `pressed` false olur ve release'te click olmaz; içeri geri girilirse `pressed` geri gelir.
5. **Loading:** Width değişmez çünkü label `existence.opacity: 0` ile gizlenir ve yer kaplamaya devam eder. Click engellenir; semantics tree'ye "busy" yazılır.
6. **Klavye:** Enter press'te, Space release'te tetikler.
7. **Design variables:** `var(...)` değerleri en yakın ancestor'daki `state.mode`'a göre çözülür; mode değişince sadece o variable'a bağlı property'ler yeniden hesaplanır.
8. **Publish check:** Sadece icon'lu bir button'ın `accessibility.label`'ı boşsa publish uyarı verir.
9. **Touch:** Pointer coarse (touch) ise button en az 44 yüksekliğinde olur.

## Renderer ilkeleri

1. **Focus ring:** Blur'suz, spread'li shadow'larla çizilir; button'ın layout'unu değiştirmez.
2. **Scale:** Basılıyken 0.98 scale, part'a transform olarak gelir. Text ve icon o scale'de yeniden çizilir, bulanıklaşmaz.
3. **Spinner:** Her frame'de sadece kendi alanı yeniden çizilir; animasyon bitince frame üretilmez.
4. **Keskin border:** 1 piksellik border'lar pixel grid'e oturtulur.
5. **Layer opacity:** Disabled opacity button'a tek bir layer olarak uygulanır; icon ve text ayrı ayrı soluklaşıp üst üste binmez.

## Ontology'ye katkısı

`structure` (template, parameters), `interaction.pointer.hovered`, `interaction.pointer.pressed`, `interaction.focus.focus-visible`, `content.text.fill`, `state.variables`, `state.mode`.

## Agent ile kurulum

Agent bu sample'ı [agent.md](../agent.md)'deki döngüyle kurar ve Desen kodu yazmaz. Her adımda engine'in sunduğu sonlu seçeneklerden birini seçip bir editor komutu çalıştırır; değerler burada sadece okunsun diye [language.md](../language.md) gösterimiyle yazıldı.

### İstek

> Bir button template'i yap. sm, md ve lg boyutları, primary, secondary, ghost ve danger variant'ları olsun. Sadece yazı, solda icon, sağda icon ya da sadece icon gösterebilsin. Loading ve disabled halleri, hover ve pressed renkleri, klavyeyle gelince focus ring'i olsun. Renkler design variable'lardan gelsin, light ve dark mode'a uysun.

### Bağlam

Jev'in state'i (Desen'in `state` alanı değil) her adımda şunları içerir:

- **İstek:** kullanıcının yukarıdaki metni.
- **Belge:** o anki package, `data.schema` ile birlikte agent'ın anlayacağı yapıda. Package'ta `home` screen'i (root thing'i `home`), `variables/`'ta light ve dark mode'lu renkler, ölçekler ve `assets/`'te vector'ler olduğu varsayılır.
- **Adımın bağlamı:** seçili thing, son komut ve checker'ın sonucu, yarım kalan seçim zinciri (ör. `geometry → size`) ve kurulmakta olan ifade (ör. `$content == icon ? _ : _`).
- **Seçenekler:** Her sorunun seçeneklerini engine `data.schema`'dan ve o anki belgeden üretir. Agent path ya da değer yazmaz. Bir state, örneğin `$metrics`, ancak tanımlandıktan sonra seçenek olur.
- **Ölçekler:** Sample ham sayılar kullanır. Package'ın en az şu adımları tanımladığı varsayılır: control height `28 36 44`, space `0 2 4 6 8 10 14 18`, icon `14 16 20`, font size `12 14 16`, radius `6 8 10`, border width `1`, font weight `500`, opacity `0 0.4 1`, scale `0.98 1`, duration `100ms 800ms`, angle `0deg 360deg`. Her sayı bu ölçeklerden Choice ile seçilir.

### Adımlar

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
- Her komuttan önce "Hangi işlem?" Choice'u sorulur. Tabloda satır 2 ve 4'te, sonra seçimin `add`, `select` ya da `done` olduğu yerlerde görünür; diğer satırlarda seçim `set`'tir.
- Her text model çağrısından önce "Değer nereden?" Choice'u sorulur (satır 7).

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| | **`button` template'i, tam ayrıntı** | | | |
| 1 | Package hazır mı? (Noul) | `The package defines every color variable this request needs, in light and dark modes.` | ≈ 1 | — |
| 2 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `add` | — |
| 3 | Nereye? (Choice) | `page`, `inside(home)`, `before(…)` and `after(…)` for the children of `home` | `page` | `add(page)` |
| 4 | Hangi işlem? (Choice) | same as #2 | `set` | — |
| 5 | Hangi alan? (Choice) | 23 domains: `identity`, `existence`, … `structure` | `identity` | — |
| 6 | Hangi property? (Choice) | `id`, `name`, `role`, `tags`, `metadata` | `name` | — |
| 7 | Değer nereden? (Choice) | `generate with text model`, existing texts of the package | `generate with text model` | — |
| 8 | Template adı (text model) | — | `"button"` | `set(identity.name, "button")` |
| 9 | Alan → property (Choice ×2) | domains; `children`, `slot`, `template`, `parameters`, `instance`, `each`, `spread`, `recursion`, `package` | `structure` → `template` | — |
| 10 | Hangi değer? (Choice) | `true`, `false` | `true` | `set(structure.template, true)` |
| 11 | Alan → property (Choice ×2) | same as #9 | `structure` → `parameters` | — |
| 12 | Sonraki entry? (Choice) → parameter adı (text model) | `add entry`, `finish` | `add entry` → `size` | — |
| 13 | Type (Choice) | `text`, `number`, `length`, `boolean`, `color`, `vector`, `action`, `new symbol union`, types of `types.dsn` | `new symbol union` | — |
| 14 | Union üyeleri (text model) | — | `sm`, `md`, `lg` | — |
| 15 | `none` alabilir mi? (Choice) | `required`, `or none` | `required` | — |
| 16 | Default (Choice) | `sm`, `md`, `lg`, `no default` | `md` | — |
| 17 | Diğer 7 parameter için #12–16 (text model: 7 ad, 2 üye listesi; Choice ×~28), sonra Sonraki entry? → `finish` | same as #12, #13, #15, #16 | `label: text`; `icon: vector \| none`; `variant: primary \| secondary \| ghost \| danger = primary`; `content: text \| icon-text \| text-icon \| icon = text`; `loading: boolean = false`; `enabled: boolean = true`; `action: action` | `set(structure.parameters, { $size: sm \| md \| lg = md, $label: text, $icon: vector \| none, $variant: primary \| secondary \| ghost \| danger = primary, $content: text \| icon-text \| text-icon \| icon = text, $loading: boolean = false, $enabled: boolean = true, $action: action })` |
| 18 | Alan → property (Choice ×2) | domains; `local`, `derived`, `external`, `binding`, `default`, `persistence`, `synchronization`, `history`, `variables`, `mode` | `state` → `derived` | — |
| 19 | Sonraki entry? (Choice) → state adı (text model) | `add entry`, `finish` | `add entry` → `status` | — |
| 20 | Değerin türü? (Choice) | `constant`, `design variable`, `state or parameter`, `runtime value`, `condition`, `match`, `operator`\*, `function`\* | `condition` | — |
| 21 | Status değerleri (text model) | — | `disabled`, `loading`, `pressed`, `hover`, `default` | — |
| 22 | 4 koşul ve 5 dal (Choice) | conditions: boolean parameters, runtime values, `operator`\* (`not`, `and`, `or`); branches: the 5 new symbols, `condition` | `not $enabled ? disabled : $loading ? loading : self.interaction.pointer.pressed ? pressed : self.interaction.pointer.hovered ? hover : default` | — |
| 23 | Sonraki entry? → state adı (text model); tür → konu (Choice ×2) | `add entry`, `finish`; kinds as #20; `$size`, `$variant`, `$content`, `$loading`, `$enabled`, `$status` | `add entry` → `metrics`; `match` → `$size` | — |
| 24 | `sm` kolunun değeri (Choice; engine `sm`, `md`, `lg` kollarını açar) | kinds as #20, `new record`\* | `new record`\* | — |
| 25 | Record alanları (text model) | — | `height`, `padding-x`, `icon`, `font-size`, `gap`, `radius` | — |
| 26 | Alan başına ölçek (Choice ×6) | the package's scales | control height, space, icon, font size, space, radius | — |
| 27 | Alan değerleri (Choice ×18; `md` ve `lg` alanları `sm`'den gelir) | steps of the chosen scale | sm `28 10 14 12 4 6`; md `36 14 16 14 6 8`; lg `44 18 20 16 8 10` | — |
| 28 | Sonraki entry? → state adı (text model); tür → 2 konu (Choice ×3) | `add entry`, `finish`; kinds as #20; subjects, `add subject`\*, `finish` | `add entry` → `background`; `match` → `$variant`, `$status` | — |
| 29 | 12 kol, her biri desen ve değer (Choice) | patterns: member pairs and `_`; values: 16 color variables, `none` | per variant `(v, hover)`, `(v, pressed)`, `(v, _)` with the colors of the variant table; `(ghost, _)` → `none` | — |
| 30 | Sonraki entry? → state adı (text model); tür → konu (Choice ×2); 4 kol (Choice ×4); Sonraki entry? → `finish` | kinds as #20; subjects; 16 color variables; `add entry`, `finish` | `foreground`; `match` → `$variant`; `var(color.on-primary)`, `var(color.text)`, `var(color.text)`, `var(color.on-danger)`; `finish` | `set(state.derived, { $status = …, $metrics = match $size { sm: {…}, md: {…}, lg: {…} }, $background = match ($variant, $status) {…}, $foreground = match $variant {…} })` (values from #22, #27, #29, #30) |
| 31 | Hangi alan? (Choice) | 23 domains | `geometry` | — |
| 32 | Hangi grup? (Choice) | `position`, `size`, `transform`, `space` | `size` | — |
| 33 | Hangi property? (Choice) | `width`, `height`, `min`, `max`, `intrinsic`, `fill`, `fit`, `aspect-ratio` | `width` | — |
| 34 | Değerin türü? (Choice) | same as #20 | `condition` | — |
| 35 | Koşulun türü → operatör (Choice ×2) | `state or parameter`, `runtime value`, `operator`\*; `==`, `!=`, `in`, `and`, `or`, `not`, … | `operator`\* → `==` | — |
| 36 | Sol operand (Choice) | `$enabled`, `$loading`, `$size`, `$variant`, `$content`, `$status`, `runtime value` | `$content` | — |
| 37 | Sağ operand (Choice) | `text`, `icon-text`, `text-icon`, `icon` | `icon` | — |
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
| 48 | Property (Choice ×3); `new record`\* → alan (Choice) → koşul (Choice) | same as #31–41; padding fields: `all`, `horizontal`, `vertical`, `top`, … | `layout` → `distribution` → `padding`; `horizontal`; `$content == icon`; `0` : `$metrics.padding-x` | `set(layout.distribution.padding, { horizontal: $content == icon ? 0 : $metrics.padding-x })` |
| 49 | Property (Choice ×3); değer (Choice ×2) | color states, 16 color variables | `appearance` → `fill` → `color`; `$background` | `set(appearance.fill.color, $background)` |
| 50 | Property (Choice ×3); koşul (Choice) | same as #31–41; border width `1` | `appearance` → `border` → `width`; `$variant == secondary`; `1` : `none` | `set(appearance.border.width, $variant == secondary ? 1 : none)` |
| 51 | Property (Choice ×3); değer (Choice ×2) | 16 color variables | `appearance` → `border` → `color`; `design variable` → `var(color.border)` | `set(appearance.border.color, var(color.border))` |
| 52 | Property (Choice ×3); değer (Choice ×2) | same as #31–41 | `appearance` → `border` → `radius`; `$metrics.radius` | `set(appearance.border.radius, $metrics.radius)` |
| 53 | Property (Choice ×3); koşul, liste ve 2 record (Choice) | runtime values; `new list`\*; `new record`\* with the `shadow` fields of `data.schema`; space steps; color variables | `appearance` → `effect` → `shadow`; `self.interaction.focus.focus-visible`; `[{ spread: 2, color: var(color.surface) }, { spread: 4, color: var(color.focus) }]` : `none` | `set(appearance.effect.shadow, self.interaction.focus.focus-visible ? [{…}, {…}] : none)` |
| 54 | Property (Choice ×2); koşul (Choice) | opacity `0`, `0.4`, `1` | `existence` → `opacity`; `$enabled ? 1 : 0.4` | `set(existence.opacity, $enabled ? 1 : 0.4)` |
| 55 | Property (Choice ×2); ifade (Choice) | `operator`\* (`and`, `or`, `not`), boolean parameters | `existence` → `enabled`; `operator`\* `and` → `$enabled`, `operator`\* `not` → `$loading` | `set(existence.enabled, $enabled and not $loading)` |
| 56 | Property (Choice ×3); değer (Choice ×2) | boolean parameters and states | `interaction` → `focus` → `focusable`; `$enabled` | `set(interaction.focus.focusable, $enabled)` |
| 57 | Property (Choice ×2); iç içe koşul (Choice) | cursor symbols of `data.schema` | `interaction` → `cursor`; `not $enabled` → `default`, `$loading` → `progress`, else `pointer` | `set(interaction.cursor, not $enabled ? default : $loading ? progress : pointer)` |
| 58 | Property (Choice ×2); record (Choice) | `transition` fields of `data.schema`; property paths, `add item`, `finish`; duration steps | `motion` → `transition`; `properties`: `appearance.fill.color`, `geometry.transform.scale`; `duration`: `100ms` | `set(motion.transition, { properties: [appearance.fill.color, geometry.transform.scale], duration: 100ms })` |
| 59 | Property (Choice ×2); değer (Choice) | roles of `data.schema` | `accessibility` → `role`; `button` | `set(accessibility.role, button)` |
| 60 | Property (Choice ×2); değer (Choice) | `$label`, `generate with text model`, existing texts | `accessibility` → `label`; `$label` | `set(accessibility.label, $label)` |
| 61 | Property (Choice ×2); record alanları ve değerleri (Choice) | fields of `accessibility.state`: `disabled`, `busy`, `selected`, `expanded`, …; boolean parameters, `operator`\* | `accessibility` → `state`; `disabled`: `not $enabled`; `busy`: `$loading` | `set(accessibility.state, { disabled: not $enabled, busy: $loading })` |
| 62 | Handler: event (Choice ×3); action (Choice) | action kinds: `set`, `toggle`, `invoke`, `if … then … else`, …; targets: action parameters, contract actions | `interaction` → `pointer` → `click`; `if` → `$enabled and not $loading` → `invoke` → `$action`; no else | `set(interaction.pointer.click, if $enabled and not $loading then invoke $action)` |
| 63 | Handler: event (Choice ×3), tuş (Choice); action (Choice) | keys from the engine: `Enter`, `Space`, `Escape`, … | `interaction` → `keyboard` → `key`; `Enter` (on press); `if self.interaction.focus.focused then invoke $action` | `set(interaction.keyboard.key("Enter"), if self.interaction.focus.focused then invoke $action)` |
| 64 | #63'ün aynısı, ayrıca faz (Choice) ⚠ | `press`, `release` | `Space`; `release` | `set(interaction.keyboard.key("Space", release), if self.interaction.focus.focused then invoke $action)` |
| | **Children** | | | |
| 65 | Hangi işlem? (Choice); nereye? (Choice); ad (text model) | `inside(button)`, `after(button)`, `page` | `add`; `inside(button)`; `"leading-icon"` | `add(inside(button))`, `set(identity.name, "leading-icon")` |
| 66 | 6 property (her biri property Choice ×2–3, değer Choice) | same as #31–41; vectors: `$icon`, vector assets | `existence.visible`: `$content == icon-text or $content == icon`; `existence.opacity`: `$loading ? 0 : 1`; `content.vector`: `$icon`; `content.vector.fill`: `$foreground`; `geometry.size.width`, `height`: `$metrics.icon` | `set(…)` ×6 |
| 67 | #65, `label` için; ad belgede var (parameter adı), Choice ile seçilir | `before(leading-icon)`, `after(leading-icon)`, `inside(leading-icon)`, …; existing texts: `"label"`, … | `add`; `after(leading-icon)`; `"label"` | `add(after(leading-icon))`, `set(identity.name, "label")` |
| 68 | 8 property | texts: `$label`, `generate with text model`, existing texts; wrapping and overflow symbols; font weight steps | `existence.visible`: `$content != icon`; `existence.opacity`: `$loading ? 0 : 1`; `content.text.value`: `$label`; `content.text.size`: `$metrics.font-size`; `content.text.weight`: `500`; `content.text.wrapping`: `none`; `content.text.overflow`: `ellipsis`; `content.text.fill`: `$foreground` | `set(…)` ×8 |
| 69 | #65–66, `trailing-icon` için | same as #65–66 | `add`; `after(label)`; `"trailing-icon"`; the 6 properties of #66, but `existence.visible`: `$content == text-icon` | `add(after(label))`, `set(…)` ×7 |
| 70 | #65, `spinner` için | same as #65 | `add`; `after(trailing-icon)`; `"spinner"` | `add(after(trailing-icon))`, `set(identity.name, "spinner")` |
| 71 | 8 property | vector assets; `animation` fields of `data.schema`; angle and duration steps; easing symbols | `existence.visible`: `$loading`; `geometry.position.absolute`: `true`; `geometry.position.alignment`: `center`; `geometry.size.width`, `height`: `$metrics.icon`; `content.vector`: asset `spinner`; `content.vector.fill`: `$foreground`; `motion.animation`: `{ property: geometry.transform.rotate, from: 0deg, to: 360deg, duration: 800ms, easing: linear, repeat: infinite }` | `set(…)` ×8 |
| | **Screen ve bitiş** | | | |
| 72 | Mode var mı? (Noul) | `The root thing of home sets state.mode.` | ≈ 0 | — |
| 73 | Hangi işlem? (Choice); hangi thing? (Choice) | `home`, `button` and its children | `select`; `home` | `select(home)` |
| 74 | Property (Choice ×2); değer: tür → runtime value (Choice ×4) | domains; leaves of `state`; runtime values | `state` → `mode`; `runtime value` → `responsive` → `preference` → `color-scheme` | `set(state.mode, self.responsive.preference.color-scheme)` |
| 75 | Bitti mi? (Noul ×14 ∥ Score) | see "Bitti kontrolü" | all above the threshold | — |
| 76 | Hangi işlem? (Choice) | same as #2 | `done` | — |

Sample'da instance yok. Bu template'i kullanan bir screen onu `set(structure.instance, button)` ve `set(label, …)`, `set(variant, …)`, `set(action, …)` gibi argument komutlarıyla kurar.

### Text model çağrıları

Text model burada sadece ad üretir. Adlar açık metindir; `data.schema`'da ya da belgede seçilecek bir listeleri yoktur. Sayılar, renkler, symbol'ler, path'ler ve ifadeler hep Choice'tan gelir.

| Değer | Adet | Neden |
|---|---|---|
| Template adı: `button` | 1 | Yeni ad (#8). |
| Parameter adları: `size`, `label`, `icon`, `variant`, `content`, `loading`, `enabled`, `action` | 8 | Yeni ad (#12, #17). |
| Union üyeleri: `size`, `variant`, `content` | 3 | Yeni symbol'ler; union başına bir çağrı (#14, #17). |
| State adları: `status`, `metrics`, `background`, `foreground` | 4 | Yeni ad (#19, #23, #28, #30). |
| `status` değerleri | 1 | Yeni symbol'ler (#21). |
| `metrics` alan adları | 1 | Yeni alan adları; `md` ve `lg` kolları bunları `sm`'den alır (#25). |
| Child adları: `leading-icon`, `trailing-icon`, `spinner` | 3 | Yeni ad (#65, #69, #70). `label` parameter adı olarak belgede var; Choice ile seçilir (#67). |
| **Toplam** | **21** | |

- Üyeler istekte geçse bile değer olarak text model'den gelir; örneğin "solda icon" `icon-text` olur.
- Görünen metin üretilmez. Button'ın tek metni `label` parameter'ıdır; `content.text.value` ve `accessibility.label` için `$label` Choice ile seçilir (satır 60, 68). Metni instance verir; o zaman text model orada çağrılır.

### Bitti kontrolü

Önce engine'in checker'ı temiz olmalıdır; bu bir Jev sorusu değildir. Sonra şu sorular tek istekte, aynı state'e karşı paralel sorulur:

```
Noul:
- "button is a template."
- "The size parameter has the members sm, md and lg."
- "The size parameter defaults to md."
- "The variant parameter has the members primary, secondary, ghost and danger."
- "The content parameter has the members text, icon-text, text-icon and icon."
- "status gives disabled, loading, pressed, hover and default in this priority."
- "Every color in button comes from a design variable or is none."
- "button shows a focus ring only when focus-visible is true."
- "While loading, label keeps its space and is not visible."
- "A click invokes the action parameter only when button is enabled and not loading."
- "Enter invokes the action parameter while button is focused."
- "Space invokes the action parameter while button is focused."
- "On a coarse pointer, button is at least 44 high."
- "The root thing of home takes its mode from the color scheme preference."

Score rubric:
- coverage: every size, variant, content kind and status in the request exists
- tokens: sizes, spacing, radius and colors come from package scales and design variables
- accessibility: role, label, state and focusable are set
- consistency: sm, md and lg grow together
```

Her Noul eşiğin (ör. 0.9) üstündeyse ve Score yüksekse agent `done` seçer (satır 76). Düşük çıkan ifade bir sonraki adımın bağlamına eklenir ve agent onu düzeltmeye döner.

### Zorlanılan yerler

1. **Type'lar ve package dosyaları.** 16 renk ve light/dark hex değerleri package'ta var sayıldı (satır 1). agent.md'nin komutları thing'ler içindir; `variables/`'ı ve `assets/`'i düzenleyen komut yok, hex değerleri de sonlu bir seçenek değildir. `structure.template: true` olunca engine'in thing'i `templates/button.dsn`'e yazdığı ve `spinner` vector'ünün `assets/`'te olduğu varsayıldı.
2. **Sıra.** `$metrics` gibi state'ler tanımlanmadan seçenek olmaz; parameter → derived state → property sırası gerekir. Jev her adımda sadece bir sonraki işlemi seçerken bu sıranın bulunması, agent.md'deki "Büyük isteklerin planlanması" açık noktasına bağlıdır.
3. **Eksik ifade türleri.** agent.md madde 3'teki türler bu sample'a yetmez. `==`, `!=`, `and` ve `not` `operator`\* ile (#22, #35–37, #55), list ve record değerleri `new list`\* ve `new record`\* ile kuruldu (#24, #48, #53). `background`'ın iki konulu `match`'i (`match ($variant, $status)`, #28–29) language.md'de yok; orada `match`'in tek konusu var.
4. **Type'ı olmayan değerler.** `state.derived` entry'lerinin type'ı yok. Engine'in `status` için "new symbol" seçeneği, `metrics` alanları için tüm ölçekleri sunduğu varsayıldı; ölçeği agent seçer (satır 26).
5. **`background`'da disabled ve loading.** Sample bu status'lere renk vermez. `(variant, _)` kolunun default rengi verdiği varsayıldı. Ghost'un `transparent`'ı `none` olarak seçildi.
6. **Space release'te.** Keyboard event'inin press/release fazı ontology'de ve language.md'de yok (⚠, satır 64). Engine'in faz seçeneği sunduğu varsayıldı.
7. **`content.text.wrapping: none`.** language.md'de `none` "atanmamış" demektir. `data.schema`'da "no wrap" için ayrı bir üye olduğu varsayıldı.
8. **Leaf olmayan değerler ve record alanları.** Eski gösterimin çevirisi: `appearance.border: cond ? {…} : none` koşullu `width` ve sabit `color` oldu; `responsive.pointer: coarse → …` `self.responsive.pointer == coarse ? 44 : none` oldu; `geometry.position: { absolute, … }` leaf'lere (`geometry.position.absolute: true`, `geometry.position.alignment: center`) bölündü; `[fill, scale]` property path'lerine, `rotate: 0 → 360` `motion.animation` record'una çevrildi. Record alan adları (`property`, `from`, `to`…) `data.schema`'dan varsayıldı. `fit` ontology'de Size'ın leaf'idir, burada `width`'in değeri olarak seçildi.
9. **Adlar.** language.md'de thing'in adı `thing <ad>` satırındadır; burada `identity.name` ile verildiği varsayıldı. Yeni adlar (template, parameter, state, union üyesi, record alanı, child) sonlu bir kümeden gelmez; text model'den geldiği varsayıldı. agent.md text model'i sadece text değerleri için anıyor.
10. **Seçenek sayısı.** Alan sorusunda 23, `background` kollarında 20'den fazla desen seçeneği var. Jev'in bu sayılarda ne kadar iyi seçtiği ölçülmeli (agent.md açık nokta).
