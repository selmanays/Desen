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
