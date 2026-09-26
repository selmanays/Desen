# Sample: Context Menu

Bir alana sağ tıklanınca pointer'ın olduğu yerde açılan menu. Row'larda icon, shortcut ve separator var; bazı row'lar submenu açar ve submenu'ler iç içe gidebilir. Gösterim: [README](README.md).

## Tree

```
target-area                                         # the area that is right-clicked, e.g. the canvas
│  state.local: $menu = none                        # when open: { x, y } where it opened
│  state.local: $openPath = []                      # the open submenu at each level
│  state.local: $menuItems = [ … see menu data … ]
│
├─ backdrop
│     existence.mounted: $menu != none
│     geometry.position: { fixed, fill }
│     appearance.fill.color: transparent
│
└─ menu { items: $menuItems, level: 0 }
      existence.mounted: $menu != none
      geometry.position: { fixed, anchor: { to: point($menu.x, $menu.y),
                           placement: right-bottom, flip: true, shift: true } }
```

`menu` template'i kendini submenu'ler için kullanır:

```
template menu
│  structure.parameters: { items: collection, level: number }
│  layout.flow: vertical
│  layout.distribution.padding: 4
│  geometry.size.min.width: 200
│  appearance.fill.color: #FFFFFF
│  appearance.border: { width: 1, color: #E5E5E5, radius: 8 }
│  appearance.effect.shadow: { y: 8, blur: 24, color: #00000026 }
│  interaction.focus.focus-scope: { trap: true, navigation: vertical-arrows, typeahead: true }
│  accessibility.role: menu
│  motion.transition: { enter: opacity 0 → 1 in 100ms }
│
└─ entry
   │  structure.each: items                         # key: item.id
   │
   ├─ separator
   │  │  existence.mounted: item.type == "separator"
   │  │  geometry.size.height: 9
   │  │  layout.distribution.alignment: center
   │  │
   │  └─ line
   │        geometry.size: { width: fill, height: 1 }
   │        appearance.fill.color: #E5E5E5
   │
   └─ row
      │  existence.mounted: item.type != "separator"
      │  identity.id: item.id
      │  layout.flow: horizontal
      │  layout.distribution: { gap: 8, padding: { horizontal: 8 }, alignment: center }
      │  geometry.size.height: 28
      │  appearance.border.radius: 4
      │  existence.enabled: item.enabled ?? true
      │  interaction.focus.focusable: true
      │  appearance.fill.color: self.interaction.focus.focused or $openPath[level] == item.id
      │                         ? #0D99FF : transparent
      │  accessibility.role: menuitem
      │  accessibility.state: { expanded: item.children ? $openPath[level] == item.id : none }
      │  accessibility.relations.popup: item.children ? menu : none
      │
      ├─ icon
      │     content.vector: item.icon
      │     geometry.size: { width: 16, height: 16 }
      │
      ├─ label
      │     content.text.value: item.label
      │     content.text.fill: not @row.existence.enabled ? #B3B3B3
      │                        : @row.interaction.focus.focused ? #FFFFFF : #111111
      │     layout.child.grow: 1
      │
      ├─ shortcut
      │     content.text.value: item.shortcut
      │     content.text.fill: @row.interaction.focus.focused ? #FFFFFF : #999999
      │
      ├─ arrow
      │     content.vector: chevron-right
      │     existence.visible: item.children != none
      │
      └─ menu { items: item.children, level: level + 1 }       # structure.recursion
            existence.mounted: $openPath[level] == item.id
            geometry.position: { fixed, anchor: { to: @row, placement: right-top,
                                 offset: -4, flip: true } }
```

Menu data'sı, üç seviye:

```
Cut                ⌘X
Copy               ⌘C
Paste              ⌘V     enabled: the clipboard is not empty
─────────
Arrange            ▸
   Bring to front     ⌘]
   Send to back       ⌘[
   Align           ▸
      Left
      Center
      Right
─────────
Delete             ⌫
```

## Logic

```
when target-area: interaction.pointer.context
  → $menu = interaction.pointer.position(viewport)
    $openPath = []
    focus moves to the first enabled row of the root menu

when row: interaction.pointer.hover
  → logic.after 150ms: $openPath = slice($openPath, 0, level) + (item.children ? [item.id] : [])

when row: ArrowRight if item.children
  → open its submenu; focus moves to the submenu's first row

when row: ArrowLeft if level > 0
  → close this level; focus returns to the parent row

when row: interaction.pointer.press | Enter if item.action
  → actions.invoke(item.action)
    $menu = none

when Escape
  → close the topmost open level; closing the root sets $menu = none

when backdrop: interaction.pointer.press | the window loses focus
  → $menu = none
```

## Core ilkeleri

1. **Tek context event'i:** Sağ tık, touchscreen'de long-press, klavyede menu tuşu ve shift+F10 aynı `interaction.pointer.context` event'ini üretir. Klavyeden gelince position, focus'taki thing'in köşesidir.
2. **Point anchor:** Anchor bir thing'e ya da bir noktaya bağlanabilir. Menu sığmıyorsa sola ya da yukarı flip edilir, yine sığmıyorsa viewport'un içine shift edilir.
3. **Layer stack:** Her submenu yeni bir overlay'dir ve son açılan en üstte çizilir. Escape sadece en üstteki layer'ı kapatır.
4. **Hover intent:** Submenu `logic.after` ile gecikmeli açılır ve kapanır. Pointer açık submenu'ye doğru giderken üst menu'deki başka row'ların üzerinden geçse bile submenu kapanmaz (safe triangle).
5. **Level başına tek submenu:** Aynı level'da yeni bir submenu açılınca önceki ve onun altındakiler kapanır.
6. **Recursion:** `menu` template'i kendini submenu'ler için kullanır; derinliği data belirler. Sonsuz döngüye karşı core bir derinlik sınırı uygular.
7. **Dismiss:** Bir action seçilince, dışarı tıklanınca ya da window focus'u kaybedince tüm menu tree'si kapanır.

## Renderer ilkeleri

1. **Her level ayrı layer:** Shadow'lar üst üste binebilir; sırayı core verir.
2. **Hizalamayı core yapar:** Shortcut'ların sağa hizalanması layout'ta hesaplanır; renderer sadece çizer.
3. **Az yeniden çizim:** Hover hızla gezerken sadece vurgusu değişen row'lar yeniden çizilir.

## Ontology'ye katkısı

`structure` (template, parameters, each, recursion), `logic.after`, `interaction.focus.focused`, `content.text.fill`, `accessibility.relations.popup`, `logic.functions`.
