# Sample: Tabs

Dört tab: üçü çalışır, biri disabled. Bir tab'a tıklanınca altındaki alanda o tab'ın panel'i görünür. Gösterim: [README](README.md).

## Tree

```
tabs
│  layout.flow: vertical
│  state.local: $active = "general"
│
├─ tab-list
│  │  layout.flow: horizontal
│  │  layout.distribution.gap: 4
│  │  appearance.border: { bottom: 1, color: #E5E5E5 }
│  │  interaction.focus.focus-scope: { navigation: horizontal-arrows, wrap: true }
│  │  manipulation.selection: { mode: single, value: $active, required: true }
│  │  accessibility.role: tablist
│  │
│  ├─ tab { id: general,       label: "General" }
│  ├─ tab { id: profile,       label: "Profile" }
│  ├─ tab { id: notifications, label: "Notifications" }
│  ├─ tab { id: billing,       label: "Billing" }
│  │     existence.enabled: false
│  │
│  └─ indicator                                     # the line under the selected tab
│        geometry.position: { absolute, anchor: { to: @{$active}, placement: bottom,
│                             match-width: true } }
│        geometry.size.height: 2
│        appearance.fill.color: #0D99FF
│        motion.transition: { properties: [x, width], duration: 200ms, easing: ease-out }
│
└─ panels
   │  layout.flow: overlay
   │
   ├─ panel { id: general }
   │     existence.visible: $active == "general"
   ├─ panel { id: profile }
   │     existence.visible: $active == "profile"
   ├─ panel { id: notifications }
   │     existence.visible: $active == "notifications"
   └─ panel { id: billing }
         existence.visible: $active == "billing"
```

Template'ler:

```
template tab
│  structure.parameters: { id: text, label: text }
│  identity.id: id
│  manipulation.selectable: true
│  interaction.focus.focusable: true
│  interaction.cursor: self.existence.enabled ? pointer : default
│  layout.distribution.padding: { horizontal: 12, vertical: 8 }
│  appearance.border.radius: 6
│  appearance.fill.color: self.interaction.pointer.hovered
│                         and self.existence.enabled
│                         and not self.manipulation.selected ? #F5F5F5 : transparent
│  appearance.effect.shadow: self.interaction.focus.focus-visible
│                            ? { spread: 2, color: #0D99FF } : none
│  content.text: { value: label, size: 14, weight: self.manipulation.selected ? 600 : 400 }
│  content.text.fill: match {
│      not self.existence.enabled: #B3B3B3,
│      self.manipulation.selected: #111111,
│      _: #666666 }
│  accessibility.role: tab
│  accessibility.state: { selected: self.manipulation.selected,
│                         disabled: not self.existence.enabled }
│  accessibility.relations.controls: @{id + "-panel"}

template panel
│  structure.parameters: { id: text }
│  identity.id: id + "-panel"
│  layout.distribution.padding: 16
│  interaction.focus.focusable: true
│  accessibility.role: tabpanel
│  accessibility.relations.labelled-by: @{id}
│
└─ content                                          # filled by each instance
      structure.slot
```

## Logic

Elle yazılmış logic yok. Davranışın tamamı `manipulation.selection` ve `interaction.focus.focus-scope`'tan gelir:

- Tab'a tıklamak ya da focus'tayken Enter veya Space'e basmak onu seçer; `$active` değişir.
- Sol ve sağ ok tuşları focus'u enabled tab'lar arasında taşır ve seçer; Home ve End ilk ve son enabled tab'a gider.
- Disabled tab tıklanamaz, focus alamaz ve ok tuşlarıyla atlanır.

## Core ilkeleri

1. **Selection scope:** Single mode'da bir item seçilince önceki bırakılır. `required: true` ise selection boş kalamaz. `existence.enabled: false` olan item seçilemez.
2. **Focus scope:** Ok tuşları scope'un içinde gezinir, disabled item'ları atlar, sona gelince başa döner. Scope'tan Tab ile çıkılır; geri girince seçili item'a focus olunur.
3. **Visibility:**
   - `existence.visible: false`: çizilmez, event almaz, layout'ta yer kaplamaz, state'i korunur.
   - `existence.opacity: 0`: çizilmez ama yer kaplar ve event alır.
   - `existence.mounted: false`: tree'den çıkar, state'i kaybolur.

   Panel'ler `visible` ile gizlenir; tab değişince içlerindeki state kaybolmaz.
4. **Dynamic anchor:** Indicator'ın bağlandığı thing değişince position'ı ve width'i yeni hedefe göre hesaplanır; `motion.transition` geçişi canlandırır.
5. **Interaction state'leri core'da:** `hovered`, `pressed`, `focus-visible` ve `selected` state'lerini core tutar. Bir state değişince sadece o thing'in property'leri yeniden hesaplanır.
6. **Accessibility kendiliğinden:** Selection scope `selected`, `existence.enabled` de `disabled` state'ini semantics tree'ye kendisi yazar.

## Renderer ilkeleri

1. **Focus ring:** Blur'suz, spread'li shadow olarak çizilir; layout'u etkilemez.
2. **Indicator kayarken:** Sadece tab list'in alt şeridi yeniden çizilir.
3. **Sadece çizim:** Weight 400'den 600'e çıkınca tab genişler; bu layout'u core hesaplar, renderer sadece sonucu çizer.

## Ontology'ye katkısı

`structure` (template, parameters, slot), `manipulation.selection`, `manipulation.selected`, `interaction.pointer.hovered`, `interaction.focus.focus-visible`, `content.text.fill`, `accessibility.relations`.
