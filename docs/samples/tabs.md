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

## Agent ile kurulum

Agent bu sample'ı [agent.md](../agent.md)'deki döngüyle kurar: her adımda Jev'e typed sorular sorar, seçilen seçeneği bir editor komutuna çevirir. Desen kodu yazmaz; yukarıdaki tree sadece varılacak sonucu gösterir.

### İstek

> Settings sayfasına tab ekle: General, Profile, Notifications, Billing. Billing şimdilik tıklanamasın. Seçili tab'ın altında mavi bir çizgi olsun, tab değişince kayarak geçsin. Her tab'ın altında kendi paneli açılsın.

### Bağlam

- **Başlangıç belgesi:** `settings` page'i açık, içinde sadece bir `header` var (sample'ın parçası değil).
- **Jev'in state'i, her istekte:**
  - kullanıcının isteği, aynen;
  - o anki belge: page'ler, template'ler, thing'ler ve property'leri, `data.schema` ile birlikte agent'ın anlayacağı yapıda;
  - adımın bağlamı: seçili thing, son komut ve yarım kalan seçim (seçilmiş alan ya da kurulmakta olan ifadenin o ana kadarki parçaları).
- **Seçenekler engine'den gelir.** Engine her sorunun seçeneklerini `data.schema`'dan ve o anki belgeden üretir: yerleştirmeler, ontology ağacının o kademesi, type'a uyan değerler (union üyeleri, design variable'lar, ölçek adımları, kapsamdaki state ve parameter'lar, mevcut thing'ler ve metinler, `generate with text model`). Agent liste dışında bir şey seçemez.
- **Cevaplar:** Choice seçimi, olasılıkları ve confidence'ı; Noul 0..1 arası bir değeri; Score puanı, olasılıkları ve confidence'ı döndürür.
- **Paralellik:** Birbirine bağlı olmayan sorular tek istekte, aynı state'e karşı sorulur. Cevabı bir öncekine bağlı olanlar (alan → grup → property) sırayla sorulur.
- **Package varsayımı:** Sample ham sayı ve renk yazar. Package'ın her sayı için bir ölçek adımı ve şu color variable'ları tanımladığı varsayılır: `color.border-subtle` (#E5E5E5), `color.hover` (#F5F5F5), `color.accent` (#0D99FF), `color.text` (#111111), `color.text-secondary` (#666666), `color.text-disabled` (#B3B3B3), `color.transparent` (#00000000).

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

Bu tabloya özel: **Yol** = Hangi işlem → alan → [grup →] property. Noul değerleri örnektir.

| # | Soru (tür) | Seçenekler | Seçilen | Komut |
|---|---|---|---|---|
| | **Template `tab` (tam ayrıntı)** | | | |
| 1 | Hangi işlem? (Choice) | `add`, `select`, `set`, `remove`, `done` | `add` | — |
| 2 | Nereye? (Choice) | `page`, `inside(header)`, `before(header)`, `after(header)` | `page` | `add(page)` |
| 3 | Hangi işlem? (Choice) | same as 1 | `set` | — |
| 4 | Hangi alan? (Choice) | `identity`, `existence`, `geometry`, `layout`, `appearance`, `content`, `interaction`, `manipulation`, `scroll`, `input`, `state`, `logic`, `events`, `actions`, `data`, `network`, `navigation`, `motion`, `responsive`, `accessibility`, `system`, `lifecycle`, `structure` | `structure` | — |
| 5 | Hangi property? (Choice); `structure`'da grup yok | `children`, `slot`, `template`, `parameters`, `instance`, `each`, `spread`, `recursion`, `package` | `template` | — |
| 6 | Hangi değer? (Choice); `data.schema` burada sadece sabit kabul eder, tür sorulmaz | `true`, `false` | `true` | `set(structure.template, true)` |
| 7 | Yol (Choice ×3) → değer (Choice) | `id`, `name`, `role`, `tags`, `metadata`; `generate with text model`, package texts | `set` → `identity` → `name`; `generate with text model` | — |
| 8 | text model | — | `"tab"` | `set(identity.name, "tab")` |
| 9 | Yol (Choice ×3) → Sonraki entry? (Choice) | `children`, `slot`, `template`, `parameters`, …; `add entry`, `finish` | `set` → `structure` → `parameters`; `add entry` | — |
| 10 | 1. entry adı: değer (Choice) → text model | `generate with text model`, package texts | `generate with text model` → `"id"` | — |
| 11 | Type (Choice) → Sonraki entry? (Choice) | `text`, `number`, `boolean`, `color`, …; `add entry`, `finish` | `text` → `add entry` | — |
| 12 | 2. entry adı: değer (Choice) → text model | `generate with text model`, package texts | `generate with text model` → `"label"` | — |
| 13 | Type (Choice) → Sonraki entry? (Choice) | as in 11 | `text` → `finish` | `set(structure.parameters, { $id: text, $label: text })` |
| 14 | Yol (Choice ×3) → tür → hangisi (Choice ×2) | `constant`, `state or parameter`, `runtime value`, `condition`, `match`, …; `$id`, `$label` | `set` → `identity` → `id`; `state or parameter` → `$id` | `set(identity.id, $id)` |
| 15 | Yol (Choice ×3) → tür → değer (Choice ×2) | `constant`, `runtime value`, `condition`, …; `true`, `false` | `set` → `manipulation` → `selectable`; `constant` → `true` | `set(manipulation.selectable, true)` |
| 16 | Yol (Choice ×4) → tür → değer (Choice ×2) | `focusable`, `autofocus`, `focus-order`, `focus-scope`; `true`, `false` | `set` → `interaction` → `focus` → `focusable`; `constant` → `true` | `set(interaction.focus.focusable, true)` |
| 17 | Yol (Choice ×3) → tür (Choice) → koşul (Choice ×4) | `pointer`, `gesture`, `keyboard`, `focus`, `cursor`; `constant`, `runtime value`, `condition`, `match`; boolean values only | `set` → `interaction` → `cursor`; `condition`; `runtime value` → `self` → `existence` → `enabled` | — |
| 18 | true dalı ∥ false dalı: tür → değer (Choice ×2 ∥ Choice ×2) | `constant`, …; `default`, `pointer`, … | `constant` → `pointer` ∥ `constant` → `default` | `set(interaction.cursor, self.existence.enabled ? pointer : default)` |
| 19 | Yol (Choice ×4) → tür (Choice) | `gap`, `padding`, `alignment`, `justification`, `distribution`; `constant`, `new record`\*, … | `set` → `layout` → `distribution` → `padding`; `new record`\* | — |
| 20 | alanlar (`add field` / `finish`) → `horizontal` ∥ `vertical` (Choice ∥ Choice) | padding fields: `all`, `horizontal`, `vertical`, `top`, `right`, `bottom`, `left`; spacing scale: `0`, `4`, `8`, `12`, `16`, `24`, … | `horizontal`, `vertical`; `12` ∥ `8` | `set(layout.distribution.padding, { horizontal: 12, vertical: 8 })` |
| 21 | Yol (Choice ×4) → tür → değer (Choice ×2) | `width`, `color`, `style`, `radius`; radius scale: `0`, `4`, `6`, `8`, `12`, … | `set` → `appearance` → `border` → `radius`; `constant` → `6` | `set(appearance.border.radius, 6)` |
| 22 | Hangi işlem? (Choice) | same as 1 | `set` | — |
| 23 | Hangi alan? (Choice) | 23 domains, as in 4 | `appearance` | — |
| 24 | Hangi grup? (Choice) | `fill`, `border`, `effect`, `clipping`, `overflow` | `fill` | — |
| 25 | Hangi property? (Choice) | `color`, `gradient`, `image`, `material` | `color` | — |
| 26 | Değerin türü? (Choice) | `design variable`, `state or parameter`, `runtime value`, `condition`, `match`, `operator`\*, `function`\* | `condition` | — |
| 27 | Koşulun türü → operatör (Choice ×2) | `runtime value`, `state or parameter`, `operator`\*; `and`, `or`, `not`, `==`, `!=`, … | `operator`\* → `and` | — |
| 28 | 1. operand: tür → thing (Choice ×2) | `runtime value`, `state or parameter`, `operator`\*; `self` | `runtime value` → `self` | — |
| 29 | 1. operand: alan → grup → property (Choice ×3) | boolean values only: `existence`, `interaction`, `manipulation`; `pointer`, `focus`; `hovered`, `pressed` | `interaction` → `pointer` → `hovered` | — |
| 30 | Sonraki operand? (Choice) | `add operand`, `finish` | `add operand` | — |
| 31 | 2. operand (Choice ×4) | as in 28–29 | `runtime value` → `self` → `existence` → `enabled` | — |
| 32 | Sonraki operand? (Choice) | as in 30 | `add operand` | — |
| 33 | 3. operand: tür → operatör (Choice ×2) | `runtime value`, `state or parameter`, `operator`\*; `not`, … | `operator`\* → `not` | — |
| 34 | `not`'un operand'ı (Choice ×4) | as in 28–29 | `runtime value` → `self` → `manipulation` → `selected` | — |
| 35 | Sonraki operand? (Choice) | as in 30 | `finish` | — |
| 36 | true dalı ∥ false dalı: tür → değer (Choice ×2 ∥ Choice ×2) | `design variable`, …; color variables: `color.hover`, `color.accent`, `color.border-subtle`, `color.transparent`, … | `design variable` → `color.hover` ∥ `design variable` → `color.transparent` | `set(appearance.fill.color, self.interaction.pointer.hovered and self.existence.enabled and not self.manipulation.selected ? var(color.hover) : var(color.transparent))` |
| 37 | Yol (Choice ×4) → tür (Choice) → koşul (Choice ×5) | `shadow`, `blur`, `backdrop-blur`, …; `constant`, `condition`, …; boolean values only | `set` → `appearance` → `effect` → `shadow`; `condition`; `runtime value` → `self` → `interaction` → `focus` → `focus-visible` | — |
| 38 | true dalı ∥ false dalı: tür (Choice ∥ Choice) | `new record`\*, `constant` (`none`), … | `new record`\* ∥ `constant` → `none` | — |
| 39 | alanlar (`add field` / `finish`) → `spread` ∥ `color` (Choice ∥ Choice) | shadow fields: `x`, `y`, `blur`, `spread`, `color`; spread scale: `0`, `1`, `2`, `4`, … ∥ color variables | `spread`, `color`; `2` ∥ `color.accent` | `set(appearance.effect.shadow, self.interaction.focus.focus-visible ? { spread: 2, color: var(color.accent) } : none)` |
| 40 | Yol (Choice ×4) → tür → hangisi (Choice ×2) | `value`, `font`, `weight`, `size`, `fill`, …; `constant`, `state or parameter`, …; `$id`, `$label` | `set` → `content` → `text` → `value`; `state or parameter` → `$label` | `set(content.text.value, $label)` |
| 41 | Yol (Choice ×4) → tür → değer (Choice ×2) | font size scale: `12`, `14`, `16`, `20`, … | `set` → `content` → `text` → `size`; `constant` → `14` | `set(content.text.size, 14)` |
| 42 | Yol (Choice ×4) → tür (Choice) → koşul (Choice ×4) | `constant`, `condition`, …; boolean values only | `set` → `content` → `text` → `weight`; `condition`; `runtime value` → `self` → `manipulation` → `selected` | — |
| 43 | true dalı ∥ false dalı (Choice ∥ Choice) | weight scale: `400`, `500`, `600`, `700` | `600` ∥ `400` | `set(content.text.weight, self.manipulation.selected ? 600 : 400)` |
| 44 | Yol (Choice ×4) → tür → konu (Choice ×2) | `design variable`, `condition`, `match`, …; `no subject`\*, `state or parameter`, `runtime value` | `set` → `content` → `text` → `fill`; `match` → `no subject`\* | — |
| 45 | 1. kol: koşul (Choice ×6) | boolean values only, `operator`\* | `operator`\* → `not` → `runtime value` → `self` → `existence` → `enabled` | — |
| 46 | 1. kol: değer (Choice) → Sonraki kol? (Choice) | color variables; `add arm`, `finish` | `color.text-disabled` → `add arm` | — |
| 47 | 2. kol: koşul (Choice ×4) → değer (Choice) → Sonraki kol? (Choice) | as in 45–46 | `runtime value` → `self` → `manipulation` → `selected`; `color.text`; `finish` | — |
| 48 | `_` kolu: değer (Choice) | color variables | `color.text-secondary` | `set(content.text.fill, match { not self.existence.enabled: var(color.text-disabled), self.manipulation.selected: var(color.text), _: var(color.text-secondary) })` |
| 49 | Yol (Choice ×3) → tür → değer (Choice ×2) | `role`, `label`, `state`, `relations`, …; `button`, `tab`, `tablist`, `tabpanel`, … | `set` → `accessibility` → `role`; `constant` → `tab` | `set(accessibility.role, tab)` |
| 50 | Yol (Choice ×3) → alanlar (`add field` / `finish`) → `selected` ∥ `disabled` (kademeli Choice ∥ kademeli Choice) | state fields: `selected`, `disabled`, `expanded`, `busy`, …; boolean values only, `operator`\* | `set` → `accessibility` → `state`; `runtime value` → `self` → `manipulation` → `selected` ∥ `operator`\* → `not` → `runtime value` → `self` → `existence` → `enabled` | `set(accessibility.state, { selected: self.manipulation.selected, disabled: not self.existence.enabled })` |
| 51 | Yol (Choice ×4) → tür → id türü (Choice ×2) → 1. parça ∥ 2. parça (Choice ∥ Choice) | `controls`, `labelled-by`, `described-by`, `owns`, `popup`; `constant`, `computed thing`\*; `text template`\*, `state or parameter`; `$id`, `$label`, `constant` | `set` → `accessibility` → `relations` → `controls`; `computed thing`\* → `text template`\*; `$id` ∥ `constant` | — |
| 52 | 2. parça: değer (Choice) → text model | `generate with text model`, package texts | `generate with text model` → `"-panel"` | `set(accessibility.relations.controls, @{"{$id}-panel"})` |
| | **Template `panel`** | | | |
| 53 | 1–8'in aynısı; ad text model'den | `page`, `inside(header)`, `inside(tab)`, …; `true`, `false`; `generate with text model` | `add` → `page`; `true`; `"panel"` | `add(page)`, `set(structure.template, true)`, `set(identity.name, "panel")` |
| 54 | 9–13'ün aynısı; ad text model'den değil, package'taki metinden | `add entry`, `finish`; `generate with text model`, `"tab"`, `"id"`, `"label"`, `"-panel"`, `"panel"`; `text`, … | `add entry` → `"id"` → `text` → `finish` | `set(structure.parameters, { $id: text })` |
| 55 | Yol (Choice ×3) → tür → 1. parça ∥ 2. parça → değer | `text template`\*, `state or parameter`; `$id`; package texts | `set` → `identity` → `id`; `text template`\*; `$id` ∥ `"-panel"` | `set(identity.id, "{$id}-panel")` |
| 56 | 19, 16 ve 49'un aynısı | `constant`, `new record`\*, …; spacing scale; `true`, `false`; roles | `constant` → `16`; `true`; `tabpanel` | `set(layout.distribution.padding, 16)`, `set(interaction.focus.focusable, true)`, `set(accessibility.role, tabpanel)` |
| 57 | Yol (Choice ×4) → tür → id (Choice ×2) | `constant`, `computed thing`\*; `state or parameter` → `$id` | `set` → `accessibility` → `relations` → `labelled-by`; `computed thing`\* → `$id` | `set(accessibility.relations.labelled-by, @{$id})` |
| 58 | `content`: Hangi işlem → Nereye; ad (text model); Yol → değer | `inside(panel)`, `inside(tab)`, `page`, …; `slot`; `true`, `false` | `add` → `inside(panel)`; `"content"`; `structure` → `slot` → `true` | `add(inside(panel))`, `set(identity.name, "content")`, `set(structure.slot, true)` |
| | **Tree** | | | |
| 59 | `tabs`: Hangi işlem → Nereye; ad (text model); Yol → tür → değer | `page`, `inside(header)`, `before(header)`, `after(header)`; `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free` | `add` → `after(header)`; `"tabs"`; `layout` → `flow`; `constant` → `vertical` | `add(after(header))`, `set(identity.name, "tabs")`, `set(layout.flow, vertical)` |
| 60 | `tab-list`: 59'un aynısı, üstüne gap | `inside(tabs)`, `after(tabs)`, …; flow values; spacing scale | `add` → `inside(tabs)`; `"tab-list"`; `horizontal`; `distribution` → `gap` → `4` | `add(inside(tabs))`, `set(identity.name, "tab-list")`, `set(layout.flow, horizontal)`, `set(layout.distribution.gap, 4)` |
| 61 | Yol (Choice ×4) → tür → alan → değer; sonra Yol → tür → değer | `constant`, `new record`\*; border width fields: `all`, `top`, `right`, `bottom`, `left`; border width scale: `0`, `1`, `2`, …; color variables | `appearance` → `border` → `width`; `new record`\* → `bottom` → `1`; `border` → `color` → `design variable` → `color.border-subtle` | `set(appearance.border.width, { bottom: 1 })`, `set(appearance.border.color, var(color.border-subtle))` |
| 62 | Yol (Choice ×4) → alanlar (`add field` / `finish`) → `navigation` ∥ `wrap` (Choice ∥ Choice) | fields: `trap`, `navigation`, `wrap`, `typeahead`, `restore`; `horizontal-arrows`, … ∥ `true`, `false` | `interaction` → `focus` → `focus-scope`; `horizontal-arrows` ∥ `true` | `set(interaction.focus.focus-scope, { navigation: horizontal-arrows, wrap: true })` |
| 63 | Yol (Choice ×3) → tür → değer (Choice ×2) | roles, as in 49 | `accessibility` → `role`; `constant` → `tablist` | `set(accessibility.role, tablist)` |
| 64 | Her tab için ×4: Hangi işlem → Nereye; Yol → değer | `inside(tab-list)`, `after(general)`, …; templates: `tab`, `panel` | `add`; `structure` → `instance` → `tab` | `add(inside(tab-list))`, then `add(after(general))`, …; `set(structure.instance, tab)` |
| 65 | ×4: Hangi işlem → alan → argument → değer (Choice ×4) → text model; önce `id`, sonra `label` | `arguments` + 23 domains; `id`, `label`; `generate with text model`, package texts | `arguments` → `id` → `"general"`; `arguments` → `label` → `"General"` (then profile, notifications, billing) | `set(id, "general")`, `set(label, "General")`, … |
| 66 | `billing`: Yol (Choice ×3) → tür → değer (Choice ×2) | `visible`, `enabled`, `mounted`, `opacity`, `conditional`; `true`, `false` | `existence` → `enabled`; `constant` → `false` | `set(existence.enabled, false)` |
| 67 | Hangi işlem → hangi thing (Choice ×2) | `select`; `header`, `tabs`, `tab-list`, `general`, … | `select` → `tabs` | `select(tabs)` |
| 68 | Yol (Choice ×3) → Sonraki entry? → ad: değer (Choice) → text model → type → başlangıç: tür → değer (Choice ×2) → Sonraki entry? | `local`, `derived`, `external`, …; `add entry`, `finish`; `generate with text model`; `text`, …; package texts: `"general"`, `"profile"`, `"notifications"`, `"billing"`, … | `state` → `local`; `add entry`; `"active"`; `text`; `constant` → `"general"`; `finish` | `set(state.local, { $active: text = "general" })` |
| 69 | Hangi işlem → thing (Choice ×2); Yol (Choice ×3) → alanlar → `mode` ∥ `value` ∥ `required` | `single`, `multiple` ∥ `state or parameter` → `$active` ∥ `true`, `false` | `select` → `tab-list`; `manipulation` → `selection`; `single` ∥ `$active` ∥ `true` | `select(tab-list)`, `set(manipulation.selection, { mode: single, value: $active, required: true })` |
| 70 | `indicator`: Hangi işlem → Nereye; ad (text model) | `inside(tab-list)`, `after(billing)`, … | `add` → `after(billing)`; `"indicator"` | `add(after(billing))`, `set(identity.name, "indicator")` |
| 71 | Yol (Choice ×4) → değer; Yol (Choice ×4) → alanlar → `to` ∥ `placement` ∥ `match-width` | position leaves: `x`, `y`, `z`, `relative`, `absolute`, `fixed`, `sticky`, `anchor`, `alignment`; `true`, `false`; `constant`, `computed thing`\* ∥ `bottom`, `top`, … ∥ `true`, `false` | `geometry` → `position` → `absolute` → `true`; `geometry` → `position` → `anchor`; `computed thing`\* → `$active` ∥ `bottom` ∥ `true` | `set(geometry.position.absolute, true)`, `set(geometry.position.anchor, { to: @{$active}, placement: bottom, match-width: true })` |
| 72 | İki kez Yol (Choice ×4) → tür → değer | length scale: `1`, `2`, `4`, …; color variables | `geometry` → `size` → `height` → `2`; `appearance` → `fill` → `color` → `design variable` → `color.accent` | `set(geometry.size.height, 2)`, `set(appearance.fill.color, var(color.accent))` |
| 73 | Yol (Choice ×3) → alanlar → `properties` (item → Sonraki item? döngüsü) → `duration` ∥ `easing` | `x`, `y`, `width`, `height`, `opacity`, …; `add item`, `finish`; duration scale: `100ms`, `200ms`, `300ms`, … ∥ `linear`, `ease-in`, `ease-out`, `ease-in-out` | `motion` → `transition`; `x`, `add item`, `width`, `finish`; `200ms` ∥ `ease-out` | `set(motion.transition, { properties: [x, width], duration: 200ms, easing: ease-out })` |
| 74 | `panels`: 59'un aynısı | `after(tab-list)`, …; flow values | `add` → `after(tab-list)`; `"panels"`; `overlay` | `add(after(tab-list))`, `set(identity.name, "panels")`, `set(layout.flow, overlay)` |
| 75 | Her panel için ×4: 64–65'in aynısı; `id`: değer (Choice), text model yok | templates: `tab`, `panel`; package texts: `"general"`, `"profile"`, `"notifications"`, `"billing"`, … | `panel`; `"general"` (then the others) | `add(inside(panels))`, then `add(after(general-panel))`, …; `set(structure.instance, panel)`, `set(id, "general")`, … |
| 76 | ×4: Yol (Choice ×3) → tür → operatör → sol ∥ sağ | `operator`\*, …; `==`, `!=`, `in`, …; `$active` ∥ package texts | `existence` → `visible`; `operator`\* → `==`; `$active` ∥ `"general"` (then the others) | `set(existence.visible, $active == "general")`, … |
| 77 | Bitti mi? (Noul ×8 ∥ Score) → Hangi işlem? (Choice) | see Bitti kontrolü; same as 1 | all high; `done` | — |

Handler yok: sample'da elle yazılmış logic olmadığı için agent hiçbir event property'si set etmez. Tıklama, ok tuşları ve seçim davranışı 62 ve 69'daki `focus-scope` ile `selection`'dan gelir.

### Text model çağrıları

Toplam 19 çağrı. Her çağrıya istek, belge ve değerin yeri (thing ve property) verilir; dönen tek metin değer olur.

| Değer | Adet | Neden |
|---|---|---|
| Thing adları: `tab`, `panel`, `content`, `tabs`, `tab-list`, `indicator`, `panels` | 7 | Ad bir text; package'ta hazır değil. |
| Parameter ve state adları: `id`, `label`, `active` | 3 | Aynı sebep. |
| Tab label'ları: `"General"`, `"Profile"`, `"Notifications"`, `"Billing"` | 4 | Görünen metin; text model istekten alır. |
| Tab id'leri: `"general"`, `"profile"`, `"notifications"`, `"billing"` | 4 | Label'dan türeyen kimlik, bir text. |
| `"-panel"` metin parçası | 1 | İlk kullanımı (51–52). |

Şu metinlerde text model çağrılmaz: panel template'inin `id` parameter'ı, panel instance'larının `id`'leri, `$active`'in başlangıç değeri, `existence.visible` karşılaştırmaları ve `"-panel"`'in ikinci kullanımı. Bunlar mevcut bir metinle birebir aynı olmak zorunda. Agent onları package'taki metinler arasından Choice ile seçer; böylece yazım farkı oluşmaz.

### Bitti kontrolü

Agent `done` seçmeden önce (77) şu soruları tek istekte, paralel sorar.

**Noul** (her cümle 0..1):

1. "`tab-list`'te dört tab var."
2. "Tab label'ları sırasıyla General, Profile, Notifications ve Billing."
3. "Billing tab'ı disabled."
4. "General, Profile ve Notifications tab'ları enabled."
5. "Her tab için aynı id'yi alan bir panel var."
6. "Bir panel sadece kendi tab'ı seçiliyken görünür."
7. "Seçili tab'ın altında mavi bir çizgi var."
8. "Seçim değişince çizgi yeni tab'a kayarak geçer."

**Score** rubric'i:

| Kriter | Tam puan için |
|---|---|
| Durumlar | Hover, selected, disabled ve focus-visible birbirinden ayırt ediliyor. |
| Klavye | Ok tuşları enabled tab'lar arasında geziyor, disabled tab atlanıyor. |
| Accessibility | `tablist`, `tab`, `tabpanel` rolleri ile `controls` ve `labelled-by` ilişkileri tam. |
| Tutarlılık | Tekrar eden yapılar template'ten; sayılar ve renkler package'ın ölçeklerinden. |

**Karar:** Noul'ların hepsi yüksekse (örneğin ≥ 0.9) ve Score yeterliyse agent `done` seçer. Biri düşük kalırsa o cümle adımın bağlamına eklenir ve agent `select`, `set` ya da `remove` ile döngüye döner.

### Zorlanılan yerler

1. **Eksik ifade türleri.** agent.md madde 3'teki türler bu sample'a yetmez. `and`, `not` ve `==` `operator`\* ile kuruldu; tab'ın fill color'ı, text fill'i, `accessibility.state`'i ve panel'lerin `existence.visible`'ı bunlara dayanır. Hesaplanan thing referansı (`@{$active}`, `@{$id}`, `@{"{$id}-panel"}`) `computed thing`\* ile, `"{$id}-panel"` `text template`\* ile kuruldu. `@{…}` README'de var, language.md'de yok. Sample'daki `id + "-panel"` language.md'ye göre geçersiz, çünkü `+` text için kullanılmaz. Ayrıca tab template'i kurulurken `controls`'un gösterdiği panel henüz yok; checker'ın bu referansı runtime'a bıraktığı varsayıldı.
2. **Konusuz `match`.** `content.text.fill`'in kolları koşuldur, konusu yoktur. agent.md "konusu ve kolları" der; language.md'de sadece konulu `match` var. Varsayım: konu seçeneklerinden biri `no subject`\*.
3. **Değişken uzunluk.** Parameter'lar, `and` operand'ları, `match` kolları, state'ler ve `motion.transition`'ın `properties` listesi değişken uzunlukta; agent.md bunların nasıl kurulacağını tanımlamıyor. Her öğeden önce `add …` / `finish` Choice'u varsayıldı.
4. **Leaf olmayan değerler ve record alanları.** `appearance.border`'ın `bottom`'u ontology'de yok (Border: width, color, style, radius); `appearance.border.width`'ün kenar alanı sayıldı. `geometry.position` ontology'de bir grup ama sample onu tek record olarak yazar; agent onu leaf'lere böldü (`absolute`, `anchor`). `padding`, `focus-scope`, `selection`, `anchor`, `shadow`, `accessibility.state` ve `motion.transition`'ın alanlarının `data.schema`'da tanımlı olduğu varsayıldı.
5. **Ham değerler.** Sample sayıları ve renkleri ham yazıyor. Her sayının package'ta bir ölçek adımı, her rengin bir color variable'ı olduğu varsayıldı (Bağlam). Bu, agent.md'deki "Token'ı olmayan değerler" açık noktasına bağlıdır. Bu yüzden agent'ın ürettiği belgede renkler ham değer değil `var(…)` olur; sample'dan farkı budur.
6. **Adlar.** language.md'de thing'in adı `thing <ad>` satırındadır; burada `identity.name` ile verildiği varsayıldı. Yeni adlar (thing, parameter, state) sonlu bir kümeden gelmez; text model'den geldiği varsayıldı. agent.md text model'i sadece text değerleri için anıyor.
7. **Sıra.** Template'ler instance'lardan, `$active` tab id'lerinden, indicator da `$active`'ten sonra kurulmalı; engine henüz olmayan şeyi seçenek olarak sunmaz. Jev her adımda sadece bir sonraki işlemi seçerken bu sıranın bulunması, agent.md'deki "Büyük isteklerin planlanması" açık noktasına bağlıdır.
