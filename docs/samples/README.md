# Samples

Bu sample'lar, ontology'nin gerçek arayüzleri yeni bir tür icat etmeden kurup kuramadığını test eder. Ortaya çıkan eksikler ontology'ye evrensel capability'lerle eklendi: [thing-ontology.md](../thing-ontology.md).

1. [Canvas](canvas.md)
2. [Tabs](tabs.md)
3. [Dropdown](dropdown.md)
4. [Context menu](context-menu.md)
5. [Button](button.md)
6. [Chat](chat.md): Diğer sample'ların template'lerini birlikte kullanan büyük örnek.

## Gösterim

Terminoloji her yerde İngilizcedir. Tree'ler ve logic blokları tamamen İngilizce, açıklamalar Türkçedir.

- `├─ name` bir thing'dir; altındaki `│` satırları onun property'leridir.
- `├─ name: template { … }` ya da `├─ template { … }` bir template instance'ıdır (`structure.instance`).
- Property'ler ontology'deki tam path ile yazılır: `appearance.fill.color`. Path, başlıkların küçük harfli ilk kelimesidir: `layout.child.grow`, `scroll.zoom` (Scroll & Viewport), `motion.transition` (Time & Motion), `responsive.pointer` (Responsiveness).
- `$name` bir state, `var(name)` bir design variable, `@name` o adı taşıyan en yakın thing, `@{expr}` id'si hesaplanan thing, `self` thing'in kendisidir.
- `item` ve `index`, `structure.each` ile üretilen thing'in ve subtree'sinin içinde geçerlidir. `structure.each: list as name` item'a bir ad verir ve iç içe `each`'lerde karışmayı önler.
- Değerler: `cond ? a : b` ve `match(x) { a: 1, _: 2 }`.
- Logic: `when <event> [if <condition>] → <action>`.
- `#` ile başlayan kısım yorumdur.
- ⚠ ontology'de olmayan bir capability'yi gösterir.

## Tüm sample'lar için ilkeler

Core:
- Bir property'nin değeri sabit, state ya da expression olabilir. State değişince sadece ona bağlı property'ler yeniden hesaplanır.
- State, tanımlandığı thing'in subtree'sinde görünür. `existence.enabled: false` subtree'ye de geçer.
- Döngü hep aynıdır: event → logic → action → state → yeniden hesap. Side effect'ler (HTTP, clipboard, cursor) shell'e request olarak gider.
- Her sample headless bir senaryo testine dönüşebilir.

Renderer:
- Sadece beş draw part çizer: rect, text, image, path, layer.
- Sadece değişen bölgeyi yeniden çizer; değişiklik yoksa frame üretmez.
- Opacity, clipping ve blur layer düzeyinde uygulanır.
