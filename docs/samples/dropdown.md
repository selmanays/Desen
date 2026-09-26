# Sample: Dropdown

Bir trigger ve altında açılan option listesi. Option'lar data'dan gelir, biri disabled. Klavyeyle tamamen kullanılabilir; dışarı tıklanınca ya da Escape ile kapanır. Gösterim: [README](README.md).

## Tree

```
template dropdown
│  structure.parameters: { options: collection, value: binding, placeholder: text }
│  state.local: $open = false
│  state.binding: $value ↔ value
│  # example options: English, Turkish, German, French (disabled)
│
├─ trigger
│  │  layout.flow: horizontal
│  │  layout.distribution: { gap: 8, padding: { horizontal: 12 }, alignment: center }
│  │  geometry.size: { width: 240, height: 36 }
│  │  appearance.fill.color: #FFFFFF
│  │  appearance.border: { width: 1, color: $open ? #0D99FF : #D9D9D9, radius: 6 }
│  │  interaction.focus.focusable: true
│  │  interaction.cursor: pointer
│  │  accessibility.role: combobox
│  │  accessibility.state: { expanded: $open }
│  │  accessibility.relations.controls: @list
│  │  accessibility.relations.popup: listbox
│  │
│  ├─ label
│  │     content.text: { value: find(options, item.value == $value).label ?? placeholder,
│  │                     overflow: ellipsis }
│  │     content.text.fill: $value ? #111111 : #999999
│  │     layout.child.grow: 1
│  │
│  └─ chevron
│        content.vector: chevron-down
│        geometry.transform.rotate: $open ? 180 : 0
│        motion.transition: { duration: 150ms }
│
├─ backdrop                                         # catches presses outside while open
│     existence.mounted: $open
│     geometry.position: { fixed, fill }
│     appearance.fill.color: transparent
│
└─ list                                             # floating layer
   │  existence.mounted: $open
   │  geometry.position: { fixed, anchor: { to: @trigger, placement: bottom-start,
   │                       offset: 4, flip: true, match-width: true } }
   │  geometry.size.max.height: 280
   │  layout.flow: vertical
   │  layout.distribution.padding: 4
   │  appearance.fill.color: #FFFFFF
   │  appearance.border: { width: 1, color: #E5E5E5, radius: 8 }
   │  appearance.effect.shadow: { y: 8, blur: 24, color: #00000026 }
   │  scroll.scrollable: { axis: vertical }
   │  interaction.focus.focus-scope: { trap: true, navigation: vertical-arrows,
   │                                   typeahead: true, restore: @trigger }
   │  manipulation.selection: { mode: single, value: $value }
   │  accessibility.role: listbox
   │  motion.transition: { enter: opacity 0 → 1 and y -4 → 0 in 120ms, exit: reverse }
   │
   └─ option
      │  structure.each: options                    # key: item.value
      │  identity.id: item.value
      │  geometry.size.height: 32
      │  layout.flow: horizontal
      │  layout.distribution: { padding: { horizontal: 8 }, alignment: center }
      │  existence.enabled: item.enabled
      │  manipulation.selectable: true
      │  interaction.focus.focusable: true
      │  appearance.border.radius: 4
      │  appearance.fill.color: self.interaction.focus.focused ? #F0F7FF : transparent
      │  accessibility.role: option
      │  accessibility.state: { selected: self.manipulation.selected }
      │
      ├─ label
      │     content.text.value: item.label
      │     content.text.fill: item.enabled ? #111111 : #B3B3B3
      │     layout.child.grow: 1
      │
      └─ check
            content.vector: check
            existence.visible: item.value == $value
```

## Logic

```
when trigger: interaction.pointer.press | Enter | Space | ArrowDown
  → $open = true
    focus moves to the selected option, or to the first enabled one
    actions.scroll brings the selected option into view

when option: interaction.pointer.press | Enter
  → $value = item.value                             # through manipulation.selection
    $open = false

when Escape | Tab | backdrop: interaction.pointer.press
  → $open = false                                   # focus returns to the trigger
```

## Core ilkeleri

1. **Overlay:** `fixed` position'lı bir thing ancestor'larının clipping'inden çıkar. Ana tree'nin üstünde, açılış sırasına göre çizilir.
2. **Anchor placement:** Tercih edilen yere sığmıyorsa karşı tarafa flip edilir, yine sığmıyorsa viewport'un içine shift edilir. `match-width` trigger'ın width'ini alır. Viewport boyutu ya da scroll değişince yeniden hesaplanır.
3. **Focus trap ve restore:** Açılınca focus list'e girer ve Tab ile dışarı çıkamaz. Kapanınca focus `restore` hedefine döner.
4. **Focus ile selection ayrı:** Ok tuşları focus'u taşır; selection ancak Enter ya da click ile değişir.
5. **Typeahead:** Kısa aralıkla yazılan harfler birleştirilir ve eşleşen ilk enabled option'a focus olunur. Yazma durunca arama `logic.debounce` ile sıfırlanır.
6. **Exit animation:** `existence.mounted: false` olunca thing, exit transition'ı bitene kadar çizilmeye devam eder ama event almaz.
7. **Hit-test paint'ten bağımsız:** Tamamen transparent `backdrop` da click'i yakalar.

## Renderer ilkeleri

1. **Ayrı layer:** Overlay, ana tree'den sonra ayrı bir layer olarak çizilir; shadow'u alttaki içeriğin üstüne düşer.
2. **Rounded clipping:** Scroll edilen içerik, köşeleri yuvarlatılmış bir clipping layer'ının içinde çizilir.
3. **Layer opacity:** Enter ve exit'te opacity list'in tamamına tek seferde uygulanır; sadece list'in alanı yeniden çizilir.

## Ontology'ye katkısı

`structure` (template, parameters, each), `manipulation.selection`, `manipulation.selected`, `interaction.focus.focused`, `content.text.fill`, `accessibility.relations`, `logic.debounce`, `logic.functions`.
