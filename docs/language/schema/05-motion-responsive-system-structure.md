---
type: specification
status: current
scope: core
---

# data.schema: motion, responsiveness, accessibility, system, lifecycle and structure

Bu belge property’lerin yetkili dil tanımıdır; arayüz kontrolü ve engine şeması buradan beslenir. Tablodaki bir yeteneğin tanımlı olması, bugünkü runtime’da tamamlandığını göstermez.

Bu dosya ontology'nin 18 TIME & MOTION, 19 RESPONSIVENESS, 20 ACCESSIBILITY, 21 SYSTEM, 22 LIFECYCLE ve 23 STRUCTURE alanlarının bütün `data.schema` satırlarını, motion ile accessibility'nin alan kurallarını verir. Entry kaydı, class'lar, `none` kuralı, default'lar, shorthand ve coverage, activation, static leaf'ler, path map'ler ve value range'ler [00-model](00-model.md)'dedir. Template, instance, slot, `structure.each` ve `structure.spread` kuralları [03-things](../03-things.md)'te, handler ve action'lar [06-behavior](../06-behavior.md)'de, sıra ve zamanlama [07-runtime](../07-runtime.md)'dedir; burada tekrarlanmazlar.

## Okuma

- Her ontology kategorisi bir tablodur. Satırlar ontology sırasıyla yazılır; bu sıra satırların `order`'ı ve dolayısıyla canonical property sırasıdır ([00-model](00-model.md) §5). Bütün satırların `since` değeri `"1.0"`'dır.
- Notes etiketleri (`global`, `no-read`, `realized by: …` dahil) [00-model](00-model.md) §1'de, options notasyonu §15.2'de tanımlıdır.
- Ontology'de adı geçen ama kendi yazımı olmayan kavramlar (`motion.duration`, `accessibility.relations.popup`, `system.drag-and-drop` gibi) `construct` satırlarıdır. Kavramı gerçekleyen path'leri `realized by:` etiketiyle söylerler; bir property satırında D2104'türler ve fix-it o path'lere gider. Kendi yazımı olan construct'lar `syntax` etiketini taşır.
- Bu alanlarda bind leaf yoktur. Bu alanlardaki **her leaf `no-anim`'dir**: hiçbiri bir path map key'i ya da `motion.transition.properties` girdisi olamaz (D2106). Etiket tablolarda ayrıca yazılmaz.
- Static leaf'ler `structure.slot.placeholder` (shorthand'i `structure.slot` ile), `structure.slot.fill`, `structure.screen`, `structure.template`, `structure.example` ve `structure.instance`'tır.
- Tablolardaki büyük harfli type adları `desen::` namespace'indedir: `Easing`, `PathMap`, `Keyframe`, `Role`, `HasPopup`, `Permission`, `Environment`, `Package`, `Diagnostic`. Kaynakta `desen::Easing` diye yazılırlar. `Package` [08-document-editor](../08-document-editor.md)'da, `Diagnostic` [10-diagnostics](../10-diagnostics.md)'te, diğerleri [05-expressions-types-functions](../05-expressions-types-functions.md) §4'te tanımlıdır.
- Handler satırlarının değer type'ı `action | list<action>`'dır ([06-behavior](../06-behavior.md)). Declaration satırlarınınki `declarations`'dır. Bir request'in type'ı `(named parameters) → R`'dir: `invoke` onu çağırır ve bir `handle<R>` verir. Type'ı optional olan bir request parameter'ı yazılmayabilir, o zaman `none`'dır.
- **Evrensel convention'lar** ([06-behavior](../06-behavior.md) §9). Bu alanlarda handler satırlarının `builtins` etiketinde ve `system.drag-and-drop` satırında yazılıdır. Motion, responsive tercihleri, lifecycle ve structure kendi convention'larını getirmez; reduced motion ve diğer tercihler kendiliğinden uygulanmaz (R1).
- Bu alanlarda composite (record) token alan tek group `motion.transition`'dır (`duration`, `delay`, `easing`; [00-model](00-model.md) §7.3, M3); composite type'ı `desen::Transition`'dır. `Easing` satırları `desen::Easing` type'lı token alır ([00-model](00-model.md) §14 madde 4). Başka bir group'a verilen değer, ve bir composite group'a record literal, D2101'dir.
- Satırlar ölçek adı yazmaz; süre ve sayı seçenekleri `token T` ile package'ın type'ı uyan token'larıdır ([00-model](00-model.md) §15.2, §15.4). Options'taki `steps …` literal'leri geçici yer tutuculardır, normatif default değildir. Token'sız bir package'a sunulacak default değerler tek açık sorudur ve [00-model](00-model.md) §15.4'tedir.

---

## 18 TIME & MOTION

Motion çözülmüş değerleri zaman içinde hareket ettirir; neyin, ne zaman ve nasıl hareket ettiği M1–M10'dadır. Süre, gecikme, easing ve tekrar her hareketin kendi leaf'leridir; thing düzeyinde bir fallback yoktur.

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `motion` | group | — | — | — | Domain: the motion of resolved values over time (M1). No shorthand. |
| `motion.duration` | construct | — | — | — | realized by: `motion.transition.duration`, `motion.transition.enter.duration`, `motion.transition.exit.duration`, `motion.animation.duration`. |
| `motion.delay` | construct | — | — | — | realized by: `motion.transition.delay`, `motion.transition.enter.delay`, `motion.transition.exit.delay`, `motion.animation.delay`. |
| `motion.easing` | construct | — | — | — | realized by: `motion.transition.easing`, `motion.transition.enter.easing`, `motion.transition.exit.easing`, `motion.animation.easing` and each keyframe's `easing`; all of type `Easing` (M6). |
| `motion.transition` | group | — | — | token | composite: `duration`, `delay`, `easing` (M3). Animates changes of the thing's resolved values (M3). No shorthand. Not a behavior group: its `duration`, `delay` and `easing` are also the fallbacks of `enter` and `exit`. |
| `motion.transition.properties` | leaf | `list<path> \| all` | `all` | enum all; list of paths animatable | The leaves that transition (M3). `all` never covers frame leaves. Entries follow the path-map key rules (D2106). |
| `motion.transition.duration` | leaf | `duration` | `0ms` | token duration | `range ≥ 0ms`. Change transitions run only while this is greater than 0. |
| `motion.transition.delay` | leaf | `duration` | `0ms` | token duration | `range ≥ 0ms`. The wait of each change before it starts moving. |
| `motion.transition.easing` | leaf | `Easing` | `ease` | enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; token; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: the same | The easing of change transitions (M6). |
| `motion.transition.enter` | group | — | — | — | `activators: from`. The motion played when the thing appears (M4). No shorthand. |
| `motion.transition.enter.from` | leaf | `PathMap` | `{}` | path map | Starting values; each key goes from here to its resolved value. `{}`: no enter motion. |
| `motion.transition.enter.duration` | leaf | `duration?` | `none` | token duration | `range ≥ 0ms`. `none`: `motion.transition.duration`. |
| `motion.transition.enter.delay` | leaf | `duration?` | `none` | token duration | `range ≥ 0ms`. `none`: `motion.transition.delay`. `$index * 30ms` staggers the copies of an `each`. |
| `motion.transition.enter.easing` | leaf | `Easing?` | `none` | enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; token; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: the same | `none`: `motion.transition.easing`. |
| `motion.transition.exit` | group | — | — | — | `activators: to`. The motion played when the thing disappears (M4). No shorthand. |
| `motion.transition.exit.to` | leaf | `PathMap \| reverse` | `{}` | enum reverse; path map | Final values, or `reverse`: the enter played backward. `{}`: no exit motion. |
| `motion.transition.exit.duration` | leaf | `duration?` | `none` | token duration | `range ≥ 0ms`. `none`: with `reverse`, the enter's resolved duration; otherwise `motion.transition.duration`. |
| `motion.transition.exit.delay` | leaf | `duration?` | `none` | token duration | `range ≥ 0ms`. `none`: as for `exit.duration`, with delays. |
| `motion.transition.exit.easing` | leaf | `Easing?` | `none` | enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; token; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: the same | `none`: with `reverse`, the enter's easing played backward, e′(u) = 1 − e(1 − u); otherwise `motion.transition.easing`. |
| `motion.animation` | group | — | — | — | `activators: from, to, motion.keyframes`. The thing's single animation (M5); independent loops are made with nested things. No shorthand. |
| `motion.animation.from` | leaf | `PathMap` | `{}` | path map | The values at position 0. |
| `motion.animation.to` | leaf | `PathMap` | `{}` | path map | The values at position 1. |
| `motion.animation.duration` | leaf | `duration` | `0ms` | token duration | `range ≥ 0ms`. The length of one iteration. At `0ms` a clock animation never runs. |
| `motion.animation.delay` | leaf | `duration` | `0ms` | token duration | `range ≥ 0ms`. The wait before the first iteration. |
| `motion.animation.easing` | leaf | `Easing` | `ease` | enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; token; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: the same | The easing of every segment between two stops, unless the segment's starting keyframe sets its own. |
| `motion.animation.repeat` | leaf | `number \| infinite` | `1` | enum infinite; steps 1, 2, 3, 5, 10; token number | `range ≥ 0`. The number of iterations. A fractional value stops partway through the last iteration; 0 plays nothing. |
| `motion.animation.alternate` | leaf | `boolean` | `false` | bool | Every second iteration runs backward. |
| `motion.animation.play` | leaf | `boolean` | `true` | bool | The animation runs only while this is true; every return to true restarts it from position 0 (M5). |
| `motion.keyframes` | leaf | `list<Keyframe>` | `[]` | list of record at: steps 0, 0.25, 0.5, 0.75, 1; values: path map; easing: as in `motion.transition.easing` | The stops between `motion.animation.from` and `motion.animation.to` (M5). `Keyframe` is `{ at: number, values: PathMap, easing: Easing? }`; the `range` of `at` is `0..1`. A literal list must be in non-decreasing `at` order (D2108); a computed list is stably sorted by `at`. |
| `motion.spring` | group | — | — | steps 0, 0.1, 0.2, 0.3, 0.5; token number | `shorthand number → bounce`. The physics of the `spring` easing (M7). |
| `motion.spring.bounce` | leaf | `number` | `0` | steps 0, 0.1, 0.2, 0.3, 0.5; token number | `range 0..0.95`. 0 never overshoots; higher values overshoot more. |
| `motion.timeline` | mode-group | `clock \| progress` | `clock` | enum clock, progress | `alternatives: clock, progress`; no ordinary children. What drives `motion.animation`; transitions, enter and exit always run on the clock. Reads the chosen symbol. |
| `motion.timeline.clock` | alternative | — | — | — | Time drives the animation, with its duration, delay, repeat, alternate and play. No configuration. |
| `motion.timeline.progress` | alternative | — | — | — | A number drives the animation; duration, delay, repeat, alternate and play are ignored (M5). |
| `motion.timeline.progress.value` | leaf | `number` | `0` | steps 0, 0.25, 0.5, 0.75, 1; token number | `range 0..1`. The position in the animation. Scroll-linked motion reads, for example, `@list.scroll.offset.y / @list.scroll.extent.y`. |
| `motion.repeat` | construct | — | — | — | realized by: `motion.animation.repeat`. |

### Kurallar

**M1. Çözülmüş ve canlandırılmış değer.** Motion bir leaf'in çözülmüş değerini hiçbir zaman değiştirmez. Her frame'de kapsadığı her leaf için bir canlandırılmış değer üretir; frame leaf'leri (M2) dışında bu değer o frame'in layout'una ve paint'ine çözülmüş değerin yerine girer. `self.<leaf>` her zaman çözülmüş değeri okur. Geometry readout'ları yerleşmiş geometriyi, hit-testing ve input payload'larındaki konumlar boyanmış geometriyi kullanır ([01-geometry-layout](01-geometry-layout.md)).

**M2. Frame leaf'leri.** `geometry.position.x`, `geometry.position.y`, `geometry.size.width` ve `geometry.size.height` frame leaf'leridir. Onlardaki motion thing'in boyanmış çerçevesini canlandırır, layout'unu hiçbir zaman:
- Layout her zaman çözülmüş değerlerle çalışır ve yerleşik çerçeveyi üretir. Motion boyanmış çerçeveyi bir başlangıç değeri (önceki boyanmış çerçeve ya da leaf gibi çözülen bir path map değeri) ile yerleşik çerçeve arasında ara değerler.
- Kutu (fill, border, shadow, radius, clipping) boyanmış çerçevede boyanır ve orada hit-test edilir. İçerik ve child'lar yerleşik çerçevede yerleşir ve boyanmış çerçevenin başlangıç noktasıyla birlikte kayar; yeniden boyutlanmaz.
- Parent, sibling'ler, anchor'lar ve readout'lar sadece yerleşik çerçeveleri kullanır.
- Bu yüzden frame leaf'lerini listeleyen bir transition, geometriyi onu neyin değiştirdiğinden bağımsız olarak canlandırır: kendi satırları, parent'ın flow'u, bir anchor ya da bir sibling. Kayması gereken sibling'ler kendi frame leaf'lerini listeler.

**M3. Transition'lar.**
- Çözülmüş `motion.transition.duration` 0'dan büyükken etkindir.
- **Kapsanan leaf'ler.** `all` ile: bu thing'de herhangi bir layer'da (template root ya da instance; bir property satırı ya da bir spread girişi) kaynağı olan, frame leaf'leri dışındaki her animatable leaf; o kaynak şu an kazanmasa da. Bir liste ile: tam olarak listelenenler; group ve alias girdileri kapsadıkları leaf'lere açılır. Frame leaf'lerini kapsamanın tek yolu onları listelemektir.
- **Tetik.** Thing'in ilk layout'undan sonra, kapsanan bir leaf'in bir commit'teki değeri önceki commit'tekinden farklıysa o leaf geçiş yapar; frame leaf'leri için ölçü, frame'in layout'undan sonraki yerleşik çerçevedir. Thing'in ilk değerleri hiçbir zaman geçiş yapmaz.
- **Ortam değişimi.** Girdileri viewport boyutu, density ya da direction değişimi içeren bir frame'de frame leaf değişimleri canlandırılmaz; boyanmış çerçeve yerleşik çerçeveye atlar.
- **Hareket.** Değer delay boyunca o anki canlandırılmış değerinde bekler, sonra duration boyunca easing ile yeni hedefe gider. Geçiş sürerken gelen yeni bir değişim o anki canlandırılmış değerden (spring'de o anki hızla, M7) yeniden başlar ve delay'i yeniden başlatır.
- Ara değerlenmeyen değerler (M8) hareketin başlayacağı anda değişir.
- Transition'lar çözülmüş değerin her değişiminde çalışır: `var()` değerlerinin, mode'ların ve koşullu değerlerin değişimleri dahil.
- **Composite.** `motion.transition: var(motion.quick)` gibi bir composite token `duration`, `delay` ve `easing` leaf'lerini birlikte atar ([00-model](00-model.md) §7.3); aynı thing'deki bir leaf satırı (coverage 1) composite satırı (coverage 3) geçer. `enter` ve `exit`'in fallback'leri bu leaf'lerdir.

**M4. Enter, exit ve ghost.**
- **Görünme.** Thing mount olduğunda (kendi başına, parent'ıyla, yeni bir `structure.each` elemanı olarak ya da `open` ile açılan bir layer'la) ya da effective görünürlüğü true olduğunda görünür. Navigation ile girilen bir screen'in root'u ve açılıştaki entry screen enter oynatmaz; onları `navigation.transition` canlandırır ([04-state-logic-data](04-state-logic-data.md)).
- **Enter.** Enter etkinse `enter.from`'un her key'i kendi `from` değerinden çözülmüş değerine (frame leaf'lerinde yerleşik çerçeveye) enter zamanlamasıyla gider. Başka leaf hareket etmez.
- **Kaybolma.** Thing'in `existence.mounted`'ı false olduğunda, `structure.each` elemanı gittiğinde, effective görünürlüğü false olduğunda ya da `close`'un kapattığı bir layer'ın root'u olduğunda kaybolur. Sadece kaybolan subtree'nin root'u (o commit'te kaybolan en dıştaki thing) exit oynatır; descendant'ları onunla gider. İstisna: etkin bir exit'i olan her `fixed` descendant aynı anda, kendi ghost'unun root'u olarak kendi exit'ini oynatır; diğer `fixed` descendant'lar hemen kaybolur.
- **Exit.** Exit etkinse `exit.to`'nun her key'i o anki değerinden `to` değerine exit zamanlamasıyla gider. `reverse`, exit'in kendi zamanlama leaf'leri set edilmemişse `enter.from`'un her key'ini, geriye oynatılan enter zamanlamasıyla `from` değerine götürür. Exit etkin değilse thing hemen kaybolur.
- **Unmount ve ghost.** Subtree commit'te her zamanki gibi unmount olur: state'i atılır, timer'ları durur, ekrandaysa `lifecycle.disappear`, sonra `lifecycle.destroy` çalışır ([07-runtime](../07-runtime.md)). Yerinde donmuş bir **ghost** kalır. Ghost:
  - son frame'in boyanmış hâlini korur; sadece exit key'leri hareket eder;
  - layout yerini korur: flow içindeki bir ghost parent'ının flow'una son yerleşik boyutuyla katılır;
  - inert'tir: hit-testing, event, focus, semantics, `@name` ve `@{}` araması, readout ve `structure.children` girdisi yoktur;
  - exit bitince kaldırılır; parent'ın layout'u sonra onsuz çalışır.
- **Geri gelme.** Bir thing, exit oynayan bir ghost'la aynı identity ile (`each` key'i dahil) mount olursa ghost hemen kaldırılır. Yeni thing'in `enter.from`'undaki, ghost'un canlandırdığı her key için enter `from` değerinden değil ghost'un o anki değerinden başlar.
- **Gizleme.** Effective görünürlük false olduğunda exit etkinse thing mounted kalır, hemen inert olur, layout yerini korur ve exit oynarken boyanır; exit bitince yer kaplamaz. Exit sürerken yeniden görünür olursa exit durur ve hareket ettirdiği her key o anki değerinden çözülmüş değerine enter zamanlamasıyla döner; enter etkin değilse exit zamanlamasıyla. `lifecycle.disappear` exit'in başladığı task'ta çalışır.

**M5. Animation.**
- **Çalışma.** Bir clock animation'ı şunların hepsi tutarken çalışır: etkindir, duration 0'dan büyüktür, `play` true'dur, `repeat` 0'dan büyüktür, thing mounted'dır, exit oynamıyordur ve effectively görünürdür. Çalışmazken değer ve frame üretmez.
- **Başlama.** Çalışmaya her başladığında 0 konumundan başlar: mount'ta, `play` true olunca, thing effectively görünür olunca ya da animation etkin olunca.
- **Zaman.** Başlama anı s iken t = now − s − delay. t < 0 iken değer üretmez. İterasyon k = floor(t ÷ duration), yerel konum u = (t mod duration) ÷ duration; `alternate` true ise tek sıralı iterasyonlarda 1 − u. `repeat × duration`'dan sonra son iterasyonun sonundaki konum (kesirli bir repeat'te ulaşılan konum) animation çalışmaya devam ederken sabit kalır.
- **Stop'lar.** `from` 0'da, `motion.keyframes` sırasıyla, `to` 1'de. Her path için sadece onu listeleyen stop'lar sayılır. Değer, u'da ya da öncesinde path'i listeleyen en yakın stop ile u'dan sonra onu listeleyen en yakın stop arasında, segmentin başlangıç stop'unun easing'iyle (keyframe'in `easing`'i, yoksa `motion.animation.easing`) ara değerlenir. u'da ya da öncesinde path'i listeleyen stop yoksa path'in çözülmüş değeri 0 konumunda durur; u'dan sonra yoksa 1 konumunda. Aynı konumdaki birden çok stop bir path'i listelerse bu sırada sonuncusu kazanır.
- **Ezme.** Animation değer ürettiği sürece kapsadığı leaf'lerin çözülmüş değerlerinin yerine geçer; frame leaf'lerinde boyanmış çerçevenin yerine. Transition'lar alttaki çözülmüş değeri izlemeye devam eder. Animation değer üretmeyi bırakınca leaf'ler çözülmüş değerlerine döner; onları kapsayan bir transition varsa onunla.
- **Çalışırken değişim.** Stop, duration, easing, repeat ya da alternate değişimi animation'ı yeniden başlatmadan bir sonraki frame'de geçerli olur; t devam eder.
- **Progress timeline.** `motion.timeline: progress` iken u, clamp edilmiş `progress.value`'dur. Duration, delay, repeat, alternate ve play yok sayılır. Animation etkin olduğu ve thing mounted, exit oynamıyor ve effectively görünür olduğu sürece değer üretir.

**M6. Easing eğrileri.**
- `linear`: e(u) = u.
- `ease`, `ease-in`, `ease-out`, `ease-in-out`: sırasıyla (0.25, 0.1, 0.25, 1), (0.42, 0, 1, 1), (0, 0, 0.58, 1) ve (0.42, 0, 0.58, 1) cubic Bézier'leri.
- Record biçimi `{ x1, y1, x2, y2 }`: `x1` ve `x2` 0..1'e clamp edilir (literal bir değer dışarıdaysa D2108); `y1` ve `y2` aşabilir.
- Bir cubic Bézier determinism için tek bir yolla hesaplanır: t, x(t) üzerinde [0, 1] aralığında tam 30 bisection adımıyla bulunur, sonra e(u) = y(t).
- `step-start`: u = 0'da 0, u > 0'da 1. `step-end`: u < 1'de 0, u = 1'de 1.
- `spring`: M7.

**M7. Spring.** `spring` easing'i thing'in `motion.spring.bounce`'unu kullanır; `navigation.transition.easing` için hedef destination'ın root'undakini.
- ω = 2π ÷ duration (saniye), ζ = 1 − bounce; bounce 0..0.95'e clamp edilir.
- Normalize ilerleme p (başta 0, hedefte 1) ile x = 1 − p, x(0) = 1, başlangıç hızı v0 ve v0′ = −v0 iken: ζ = 1 için x(t) = (1 + (v0′ + ω) t) e^(−ωt); ζ < 1 için ωd = ω √(1 − ζ²) ile x(t) = e^(−ζωt) (cos ωd t + ((v0′ + ζω) ÷ ωd) sin ωd t).
- Transition, enter ve exit'te hareket, |x| ≤ 0.001 ve |dx/dt| ≤ 0.001 ω olan ilk frame'de biter ve değer hedefe oturur. Duration'dan sonra bitebilir.
- Yeniden hedefleme hızı korur: yeni hareketin v0'ı, eski hareketin o andaki dp/dt'si × |Δeski| ÷ |Δyeni|'dir. |Δ| en büyük mutlak bileşen değişimidir; renk kanalları 0..1 ölçeğindedir. |Δyeni| 0 ise v0 = 0.
- Bir animation segmentinde t = u × segment süresi, v0 = 0'dır ve değer u = 1'de segmentin sonuna oturur.
- Üstel ve trigonometrik function'lar engine'in kendi libm'idir ([07-runtime](../07-runtime.md)).

**M8. Ara değerleme.**

| Değer | Ara değerleme |
|---|---|
| `number`, `duration`, `angle` | doğrusal |
| `length` | px kısmı ve `%` kısmı ayrı ayrı, doğrusal |
| `color` | premultiplied sRGB'de kanal kanal, sonra un-premultiplied |
| `none` ↔ bir renk | `none`, alpha'sı 0 olan öteki renk sayılır |
| `Paint`: renk ↔ renk | `color` gibi |
| `Paint`: gradient ↔ gradient | ikisinin `kind`'ı ve stop sayısı aynıysa alan alan (`angle`, `center`, `radius`, `offset`, her stop'un `at`'i ve `color`'ı); değilse bir switch |
| `Paint`: renk ↔ gradient | renk, her stop'unun rengi o renk olan öteki gradient sayılır; sonra alan alan |
| `Point`, `Size`, `Rect`, `TextRange` ve bütün alanları ara değerlenen diğer record'lar | alan alan |
| `list<Shadow>` | eleman eleman, alan alan. Uzunluklar farklıysa kısa list, uzun list'in fazla shadow'larının renk alpha'sı 0 olan kopyalarıyla uzatılır; böylece `[]` ↔ bir ring, ring'i soldurur |
| elemanları ara değerlenen, uzunluğu eşit diğer list'ler | eleman eleman |
| diğer her şey (`boolean`, symbol'ler, `text`, asset'ler, uzunluğu farklı list'ler, `none` ↔ renk olmayan bir değer) | bir switch: bir animation segmentinin ortasında, ya da bir transition hareket etmeye başladığında |

**M9. Clock ve frame'ler.** Motion enjekte edilen clock'u okur ([07-runtime](../07-runtime.md)). Bir task'ta başlayan hareket, değişimini boyayan ilk frame'in zaman damgasında başlar. Frame sadece bir motion değeri değişirken üretilir; sabit duran bir animation ve dinlenen bir spring frame üretmez.

**M10. Diğer bağlamlar.**
- Reduced motion hiçbir zaman kendiliğinden uygulanmaz (R1). Tasarım `self.responsive.preference.reduced-motion`'ı bir ifadede okur. Hareket eden bir motion'ı olup bunu hiç okumayan package D5005 uyarısını alır (A7).
- `expand` motion çalıştırmaz; canvas tasarımları durağan gösterir. `structure.package` ile çalışan bir package motion çalıştırır ([08-document-editor](../08-document-editor.md)).

```
thing toast
  existence.visible: $shown
  state.local: { $shown = false }
  motion.transition.duration: 200ms
  motion.transition.easing: ease-out
  motion.transition.enter.from: self.responsive.preference.reduced-motion ? { existence.opacity: 0 } : { existence.opacity: 0, geometry.transform.translate.y: 8 }
  motion.transition.exit.to: reverse
```

`$shown` true olunca toast opacity'yi ve, reduced motion istenmemişse, dikey kaymayı 200ms'de açar; false olunca aynı hareketi geriye oynatır.

---

## 19 RESPONSIVENESS

Bu alan shell'in verdiği ortamın readout'larıdır ve herhangi bir thing üzerinden okunur: `self.responsive.viewport.width`. `responsive.container` dışındaki her readout `global`'dir. Readout default'ları varsayılan ortamdır (`DEFAULT_ENVIRONMENT`, [07-runtime](../07-runtime.md)).

Tasarım çalışma alanında çizilen örnek ayrı bir değerlendirmedir: viewport'u kendi root Thing'inin yerleşmiş yerel ölçüsüdür; çalışan editörün penceresi veya görünür sonsuz tuval değildir ([08](../08-document-editor.md) §9.3). Çalışan uygulama gerçek shell ortamını okumaya devam eder.

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `responsive` | group | — | — | — | Domain: the environment the shell injects (`Environment`). No shorthand. Rule R1. |
| `responsive.viewport` | group | — | — | — | The visible area of the window in px. It does not include the on-screen keyboard; layouts make room for it by themselves. |
| `responsive.viewport.width` | readout | `number` | `1280` | read | `global`. The viewport's width. |
| `responsive.viewport.height` | readout | `number` | `800` | read | `global`. The viewport's height. |
| `responsive.viewport.safe-area` | readout | `{ top: number, right: number, bottom: number, left: number }` | `{ top: 0, right: 0, bottom: 0, left: 0 }` | read | `global`. The insets covered by system UI: a notch, a status bar, a home indicator. The edges are physical. |
| `responsive.container` | group | — | — | — | The space the parent offers: the parent's content box, or the viewport for a screen or layer root. Reading it in a line that affects layout can cause layout feedback ([07-runtime](../07-runtime.md) §7.5). |
| `responsive.container.width` | readout | `number` | `0` | read | `layout`. The container's width. |
| `responsive.container.height` | readout | `number` | `0` | read | `layout`. The container's height. |
| `responsive.orientation` | readout | `portrait \| landscape` | `landscape` | read | `global`. `portrait` if the viewport is at least as tall as it is wide. |
| `responsive.density` | readout | `number` | `1` | read | `global`. Device pixels per px; like 1, 2 or 3. |
| `responsive.pointer` | readout | `coarse \| fine \| no-pointer` | `fine` | read | `global`. The accuracy of the primary pointing device, like the CSS `pointer` feature: `coarse` for a touchscreen; `fine` for a mouse, trackpad or pen; `no-pointer` if there is none. |
| `responsive.input` | group | — | — | — | The available input devices, like CSS `any-pointer` and `any-hover`, and the kind of the last input used. |
| `responsive.input.touch` | readout | `boolean` | `false` | read | `global`. There is a touchscreen. |
| `responsive.input.hover` | readout | `boolean` | `true` | read | `global`. There is a pointer that can hover. |
| `responsive.input.keyboard` | readout | `boolean` | `true` | read | `global`. There is a hardware keyboard. |
| `responsive.input.modality` | readout | `pointer \| touch \| keyboard` | `pointer` | read | `global`. The kind of the last user input (`pointer`: mouse or pen). Set before the dispatch of every input, and determines `focus-visible` ([06-behavior](../06-behavior.md) §7.7). |
| `responsive.platform` | group | — | — | — | Where the engine runs. |
| `responsive.platform.os` | readout | `macos \| windows \| linux \| ios \| android \| other` | `linux` | read | `global`. The operating system, also under the web shell. Determines the meaning of the `mod` modifier. |
| `responsive.platform.shell` | readout | `web \| native` | `web` | read | `global`. Whether the shell is a browser or a native app. |
| `responsive.preference` | group | — | — | — | The user's settings in the OS (R1). |
| `responsive.preference.color-scheme` | readout | `light \| dark` | `light` | read | `global`. Usually applied with `state.mode: { scheme: self.responsive.preference.color-scheme }`. |
| `responsive.preference.locale` | readout | `symbol` | `en` | read | `global`. The canonical BCP 47 tag, like `tr-TR`. A shell value that cannot be parsed becomes `en`. |
| `responsive.preference.direction` | readout | `ltr \| rtl` | `ltr` | read | `global`. The locale's writing direction and the root value of the effective `layout.direction` ([01-geometry-layout](01-geometry-layout.md)). |
| `responsive.preference.time-zone` | readout | `text` | `"UTC"` | read | `global`. An IANA name, like `"Europe/Istanbul"`. |
| `responsive.preference.reduced-motion` | readout | `boolean` | `false` | read | `global`. The user asked for less motion. Never applied automatically (R1, D5005). |
| `responsive.preference.reduced-transparency` | readout | `boolean` | `false` | read | `global`. The user asked for less transparency and blur. Never applied automatically. |
| `responsive.preference.contrast` | readout | `standard \| more` | `standard` | read | `global`. The user asked for more contrast. Never applied automatically. |
| `responsive.preference.text-scale` | readout | `number` | `1` | read | `global`. The preferred text size multiplier; 1 is the default. Never applied automatically; no control reads it. |
| `responsive.conditional` | construct | — | — | — | realized by: on any line, a conditional value whose result can be `none` (`? :`, `match`) (R2). |

### Kurallar

**R1. Ortam.**
- Readout'ların kaynağı shell'in gönderdiği `Environment`'tır; canvas'ta `expand`'in scope'udur ([08-document-editor](../08-document-editor.md) §9.1 madde 3). `system.window.*` readout'ları da oradan gelir ([09-engine-publish-security](../09-engine-publish-security.md)). Her ortam değişimi tek bir task'tır, gesture chain değildir; değerler reaktif kaynaklardır ve kayıtlı message akışının parçasıdır ([07-runtime](../07-runtime.md) §14).
- `responsive.pointer` ile `responsive.input.touch`, `.hover` ve `.keyboard` sadece shell bir ortam değişimi bildirince değişir; input başına değişmez.
- Ortam mesajı `Environment`'ın dışında işletim sisteminin kullanıcı ayarlarını da taşır (çift tıklama aralığı, tuş tekrarı, caret yanıp sönmesi, scroll satır boyu gibi; [09-engine-publish-security](../09-engine-publish-security.md) §4.5). Engine onları convention'larda kullanır ve engine sabitleri sadece fallback'tir ([03-interaction-input](03-interaction-input.md) Platform hissi, [07-runtime](../07-runtime.md) §17). Bu ayarların readout'u yoktur.
- Engine tercihlerden sadece şunları kendiliğinden uygular: `locale`'i ve `time-zone`'u formatlama function'larında ([05-expressions-types-functions](../05-expressions-types-functions.md)), `direction`'ı effective `layout.direction` üzerinden `start`/`end` aynalamasında ([01-geometry-layout](01-geometry-layout.md)). Formatlama locale'i her zaman ortamdandır; `state.mode` onu seçmez ([04-state-data-contract](../04-state-data-contract.md) §7).
- `reduced-motion`, `reduced-transparency`, `contrast` ve `text-scale` hiçbir zaman kendiliğinden uygulanmaz; bunlar tasarımın kararıdır. Platform zoom'u, örneğin tarayıcı zoom'u, tasarıma sadece `density` ve `viewport` değişimi olarak ulaşır.

**R2. Koşullu property'ler.** `responsive.conditional` kendi sözdizimi olmayan bir construct'tır: bir koşul altında geçerli olan değer, o property'nin kendi satırında bir ifadedir ve geçerli olmadığı durumda `none` verir. `none` "atanmamış" demektir; leaf bir sonraki kaynağına düşer ([00-model](00-model.md), [03-things](../03-things.md) §11).

```
thing sidebar
  existence.visible: self.responsive.viewport.width >= 768 or $open
  geometry.size.min.height: self.responsive.pointer == coarse ? 44 : none
  layout.flow: self.responsive.viewport.width < 768 ? vertical : horizontal
```

**R3. Gömülü package'ın ortamı.** `structure.package` ile çalışan bir package host'un ortamını görür; viewport'u host thing'in content box'ıdır. `structure.package.environment` alanları tek tek ezer (Kural T2).

---

## 20 ACCESSIBILITY

Bu alanın satırları core'un shell'e gönderdiği semantics tree'yi kurar (A1). Type'ı `T?` ve default'u `none` olan bir leaf'te `none` şu demektir: satır bir türetme yazıyorsa değer türetilir; yazmıyorsa property semantics tree'ye hiç yazılmaz. Bir değer yazmak türetmeyi ezer. Türetilen bir `false` da semantics tree'ye yazılır. Type'ı `T?` olmayan state satırları (`state.busy`, `state.current`) tree'ye her zaman yazılır.

### Node, ad ve değer

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `accessibility` | group | — | — | — | Domain: the semantics tree (A1). No shorthand. |
| `accessibility.role` | leaf | `Role?` | `none` | enum of `Role` | What the thing is for assistive technology. `none`: derived (A2). `identity.role` never affects it. |
| `accessibility.label` | leaf | `text?` | `none` | text | The accessible name. `none`: derived (A4). |
| `accessibility.description` | leaf | `text?` | `none` | text | Extra information read after the name. `none`: the text of `relations.described-by`, then `input.validation.error`. |
| `accessibility.value` | group | — | — | — | The value of a range or text control. No shorthand. |
| `accessibility.value.now` | leaf | `number?` | `none` | steps 0, 1, 10, 100; token number | The current value of a slider, spinbutton, progressbar, meter or scrollbar. `none`: omitted. |
| `accessibility.value.min` | leaf | `number?` | `none` | steps 0, 1, 10, 100; token number | Minimum. `none`: omitted. |
| `accessibility.value.max` | leaf | `number?` | `none` | steps 0, 1, 10, 100; token number | Maximum. `none`: omitted. |
| `accessibility.value.text` | leaf | `text?` | `none` | text | The value read aloud, like `"Medium"`. `none`: a text input reads its `input.value`. |

### State

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `accessibility.state` | group | — | — | — | Dynamic states. No shorthand. |
| `accessibility.state.selected` | leaf | `boolean?` | `none` | bool | `none`: `manipulation.selected` for a thing whose `manipulation.selectable` is true. |
| `accessibility.state.checked` | leaf | `(boolean \| mixed)?` | `none` | bool; enum mixed | The state of a checkbox, radio, switch or checkable menu item. `none`: omitted. |
| `accessibility.state.pressed` | leaf | `(boolean \| mixed)?` | `none` | bool; enum mixed | Makes a `button` a toggle button. `none`: omitted. |
| `accessibility.state.expanded` | leaf | `boolean?` | `none` | bool | Whether the popup or section the thing controls is open. `none`: omitted, so the thing is not expandable. |
| `accessibility.state.disabled` | leaf | `boolean?` | `none` | bool | `none`: true while the effective `existence.enabled` is false. |
| `accessibility.state.busy` | leaf | `boolean` | `false` | bool | The thing is updating; live-region announcements wait for it (A5). |
| `accessibility.state.readonly` | leaf | `boolean?` | `none` | bool | `none`: true for a text input that is `input.readonly` or locked by `manipulation.editable`. |
| `accessibility.state.required` | leaf | `boolean?` | `none` | bool | `none`: `input.required`. |
| `accessibility.state.invalid` | leaf | `boolean?` | `none` | bool | `none`: true for a text input that is touched and not valid ([03-interaction-input](03-interaction-input.md)). |
| `accessibility.state.current` | leaf | `boolean` | `false` | bool | The thing is the current item of a set, like the current page in a navigation. |
| `accessibility.state.has-popup` | leaf | `HasPopup?` | `none` | enum menu, listbox, tree, grid, dialog | The kind of popup the thing opens. The popup itself, while mounted, is `relations.controls`. `none`: omitted. |

### Live region, focus ve action'lar

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `accessibility.live-region` | group | — | — | enum off, polite, assertive | `shorthand off \| polite \| assertive → politeness`. Announcing changes (A5). |
| `accessibility.live-region.politeness` | leaf | `(off \| polite \| assertive)?` | `none` | enum off, polite, assertive | `polite` waits until assistive technology is idle; `assertive` interrupts. `none`: derived from the role: `alert` gives `assertive`, `status` and `log` `polite`, every other role `off`. |
| `accessibility.live-region.atomic` | leaf | `boolean` | `false` | bool | Announces the text of the whole region instead of only the changed parts. |
| `accessibility.focus` | readout | `boolean` | `false` | read | True while the assistive technology's cursor, for example the VoiceOver cursor, is on the thing, as the shell reports. Separate from keyboard focus. |
| `accessibility.actions` | group | — | — | — | What assistive technology can do to the thing. No shorthand. `assist` input dispatches these events to the thing that owns the node ([06-behavior](../06-behavior.md) §8). |
| `accessibility.actions.custom` | leaf | `list<{ name: text, label: text }>` | `[]` | list of record name: text; label: text | Extra named actions the assistive technology offers, like "Delete" on a list item. `label` is read aloud; choosing one dispatches `accessibility.actions.invoke`. |
| `accessibility.actions.activate` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation yes. builtins: if the thing is focusable, keyboard focus is moved to it, without a focus ring; then a primary `interaction.pointer.press`, `release` and `click` with `type: assistive` are dispatched at its center, without hit-testing, in one task. On a text input only the focus move happens and the shell shows the keyboard. |
| `accessibility.actions.focus` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation no. builtins: if the thing is focusable, keyboard focus is moved to it. |
| `accessibility.actions.increment` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation yes. builtins: if the thing is focusable, keyboard focus is moved to it; then an `ArrowRight` press and release with `repeat: false` are dispatched to the thing, `ArrowUp` if the effective `semantics.orientation` is not horizontal. Never mirrored. |
| `accessibility.actions.decrement` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation yes. builtins: as in `increment`, with `ArrowLeft` or `ArrowDown`. |
| `accessibility.actions.dismiss` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation no. builtins: an `Escape` press and release are dispatched to the focused thing, or to the top layer's root if nothing is focused. |
| `accessibility.actions.scroll-forward` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation no. builtins: a scroller scrolls forward by `SCROLL_PAGE` on its primary axis; without animation and without events. |
| `accessibility.actions.scroll-backward` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation no. builtins: as in `scroll-forward`, backward. |
| `accessibility.actions.scroll-into-view` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation no. builtins: the thing is shown as a focus move shows it; keyboard focus is not moved. |
| `accessibility.actions.invoke` | handler | `action \| list<action>` | — | actions | payload `{ name: text }`, the `name` of the chosen `custom` action; bubbles no; builtins —; activation yes. |

### Okuma sırası ve semantics

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `accessibility.reading-order` | leaf | `number` | `0` | steps -1, 0, 1, 2, 3; token number | The order in which assistive technology reads siblings: ascending, ties in child order. Never global ([06-behavior](../06-behavior.md)). |
| `accessibility.semantics` | group | — | — | — | The structure of the semantics tree. No shorthand. |
| `accessibility.semantics.hidden` | leaf | `boolean` | `false` | bool | `eff`: OR over the thing and its ancestors. Leaves the thing and its subtree out of the tree. |
| `accessibility.semantics.merge` | leaf | `boolean` | `false` | bool | Presents the thing and its subtree as a single node: its name joins the children's names and the children's actions are dropped. |
| `accessibility.semantics.modal` | leaf | `boolean` | `false` | bool | `eff`: always true on the root of an overlay layer. While the thing is mounted and visible, everything outside it is hidden from assistive technology; the most recently mounted modal wins. Trapping focus is separate (`interaction.focus.focus-scope.trap`). |
| `accessibility.semantics.level` | leaf | `number?` | `none` | steps 1, 2, 3, 4, 5, 6; token number | `range integer ≥ 1`. The level of a heading or tree item. `none`: a heading is level 2; a tree item's level is its depth among tree items. |
| `accessibility.semantics.position` | leaf | `number?` | `none` | steps 1, 2, 3, 5, 10; token number | `range integer ≥ 1`. The item's position in its set. `none`: for a thing with a set-item role (`article listitem menuitem menuitemcheckbox menuitemradio option radio row tab treeitem`), the index of the nearest ancestor-or-self `each` copy + 1. |
| `accessibility.semantics.set-size` | leaf | `number?` | `none` | steps 1, 2, 3, 5, 10; token number | `range integer ≥ 0`. The size of the item's set. `none`: the element count of that `each`. Virtualized lists set it. |
| `accessibility.semantics.orientation` | leaf | `(horizontal \| vertical)?` | `none` | enum horizontal, vertical | `none`: `slider` and `separator` are horizontal, `scrollbar` vertical; every other role follows `layout.flow`: horizontal for `horizontal` and `wrap`, vertical for `vertical`, omitted for the others. |
| `accessibility.semantics.shortcut` | leaf | `text?` | `none` | chord | A chord in the `interaction.keyboard.shortcut` syntax, announced with the thing. Does not handle the key. A malformed literal is D2108. `none`: omitted. |
| `accessibility.semantics.language` | leaf | `symbol?` | `none` | locales | `eff`: the nearest ancestor-or-self value, otherwise `responsive.preference.locale`. The BCP 47 language of the subtree's text, for pronunciation. |

### Relations

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `accessibility.relations` | group | — | — | — | Links between things (A6). No shorthand. Values can be expressions that yield a thing or `none`: `$open ? @list : none`. |
| `accessibility.relations.controls` | leaf | `thing?` | `none` | things | The thing whose content or visibility this thing controls; like a tab controlling its panel. |
| `accessibility.relations.labelled-by` | leaf | `thing?` | `none` | things | The thing whose accessible name names this thing. |
| `accessibility.relations.described-by` | leaf | `thing?` | `none` | things | The thing whose text describes this thing. |
| `accessibility.relations.owns` | leaf | `list<thing>` | `[]` | list of things | Things presented in the tree as children of this thing, not under their own parents. |
| `accessibility.relations.popup` | construct | — | — | — | realized by: `accessibility.state.has-popup` (the popup's kind) and `accessibility.relations.controls` (the popup thing). |

### Kurallar

**A1. Semantics tree.**
- **Node'lar.** Bir thing, role'ü (yazılmış ya da türetilmiş) varsa, focusable ise ([06-behavior](../06-behavior.md) §7.1) ya da bir `accessibility.label`'ı varsa bir node'dur. Role'ü olmayan ve boş olmayan kendi `content.text.value`'su olan thing, o metinle adlandırılan bir static-text node'udur. Link run'ları node'dur ([02-appearance-content](02-appearance-content.md)). Diğer thing'ler child'larını parent'larına geçirir. `identity.role` hiçbir zaman bir etki yapmaz.
- **Dışarıda kalanlar:** effectively görünmeyen, unmount olmuş ya da exit oynayan thing'ler; `semantics.hidden` altındakiler; en son mount edilen `semantics.modal`'ın dışındakiler.
- **Sıra ve bounds.** Sibling'ler `reading-order`'a, eşitlikte child sırasına göre sıralanır ([06-behavior](../06-behavior.md)). Bounds viewport bounds'tur; cull edilmiş virtual item'lar için tahmindir.
- **Etkinleştirme.** Role'ü interactive olan (A7), focusable olan ya da bir `interaction.pointer.click` handler'ı olan node etkinleştirilebilir.
- **Presentational child'lar.** Role'ü `button checkbox radio switch tab option menuitem menuitemcheckbox menuitemradio img progressbar meter slider separator scrollbar` olan bir node, focusable descendant'ları dışında hiçbir descendant node içermez. Role'ü içerikle adlandırılıyorsa (A4 madde 3) descendant'larının metni onun adını besler.
- Gömülü bir package'ın node'ları host thing'in node'unun child'larıdır. Core semantics diff'ini frame başına bir kez gönderir ([09-engine-publish-security](../09-engine-publish-security.md)); node id'leri runtime identity'leridir ([08-document-editor](../08-document-editor.md) §6.2).

**A2. Role türetme.** `accessibility.role` `none` iken:
- bir text input `textbox`'tır; `input.keyboard-type` `search` ise `searchbox`'tır;
- sadece gösteren bir input ve metni olan bir thing static text'tir ([03-interaction-input](03-interaction-input.md));
- başka bir thing node değildir; focusable ya da label'lı ise `group`'tur.

**A3. Kontrollerin durumu.** Bir input'un, seçimin ve disabled'lığın durumu satırların türetmeleriyle kendiliğinden gider; bir menu satırı gibi durumu data'dan gelen bir thing onları ifadeyle yazar ve `none` ile dışarıda bırakır:

```
thing row
  accessibility.role: menuitem
  accessibility.state.expanded: $item.children ? $openPath[$level] == $item.id : none
  accessibility.state.has-popup: $item.children ? menu : none
```

**A4. Accessible name.** Ad veren ilk kaynak kazanır:
1. `accessibility.label`;
2. `relations.labelled-by`'ın accessible name'i;
3. içerikle adlandırılan role'ler (`button link checkbox radio switch tab option menuitem menuitemcheckbox menuitemradio treeitem cell gridcell columnheader rowheader heading tooltip`) için subtree'nin metni, okuma sırasıyla, boşlukla birleştirilmiş;
4. role'ü olmayan bir thing için kendi `content.text.value`'su;
5. bir text input için `input.placeholder`.

Bir kaynak, metni sadece boşluk değilse ad verir; D5002 de label'ı böyle değerlendirir. Madde 3'ün metni, effectively görünür ve `semantics.hidden` altında olmayan descendant-or-self'lerin sadece boşluk olmayan `content.text.value`'larıdır.

Typeahead aynı adı kullanır ([06-behavior](../06-behavior.md)).

**A5. Live region'lar.**
- Her task'ın commit'inden sonra, subtree'si değişen her live region en çok bir duyuru üretir. Değişim, static-text node'larında ya da node adlarında yeni ya da değişmiş metindir.
- `atomic` iken duyuru bölgenin bütün metnidir, okuma sırasıyla, boşlukla birleştirilmiş. Değilse değişen ya da yeni gelen node'ların metinleridir, okuma sırasıyla.
- Bölgenin kendisi mount olurken bir şey duyurulmaz; kaldırmalar hiçbir zaman duyurulmaz.
- Bölgenin `state.busy`'si true iken değişimler birikir ve `busy` false olunca duyurulur.

**A6. Relation'lar.** Bir relation'ın değeri bir thing ya da `none` veren bir ifadedir: bir `@name`, bir `@{…}`, ya da bunlar arasında seçen bir koşul veya `match`, örneğin `accessibility.relations.controls: $open ? @list : none`. `owns`'un elemanları thing veren ifadelerdir. Hedefler relation'ı yazan thing'den çözülür ([01-geometry-layout](01-geometry-layout.md) I1). `none` relation'ı atanmamış bırakır ([00-model](00-model.md) §6.1): leaf bir sonraki kaynağına, o da yoksa `none` default'una düşer ve relation tree'ye yazılmaz. Runtime'da bulunamayan bir hedef zaten `none` verir: `@name`, `@name[k…]` ve `@{}` mount'lu olmayan bir thing için `none`'dır ([05-expressions-types-functions](../05-expressions-types-functions.md) §6.3 madde 6, §6.5 madde 5, §6.10 madde 2). Relation o an atanmamıştır ve hiçbir şey bildirilmez; aynı mesafedeki iki aday R7001'dir.
- **D5001.** Bir `@{e}`'nin `e`'si A7'deki değerlendirmede sabit bir text'e iniyorsa checker onu thing'lerin `identity.id`'leriyle karşılaştırır: package'ın screen'lerindeki ve kontrol edilen template'teki thing'ler, instance'lar açılmış ve argument'ları constant-fold edilmiş olarak. Hiçbir thing o id'yi taşıyamıyorsa D5001 uyarısı verilir. `identity.id`'si sabit olmayan bir thing varsa sonuç bilinmezdir ve raporlanmaz.
- D5001 bir uyarı olduğu için editor'ün seçeneklerini engellemez ([08-document-editor](../08-document-editor.md) §8.4 madde 4). Böylece iki yönlü bir relation (tab'ın `controls`'u, panel'in `labelled-by`'ı) karşı tarafı henüz yokken ya da bir argument zero value'sundayken (`id: ""`) adım adım kurulur; bitmiş tasarımda uyarı kalmaz.
- Çözülmeyen bir `@name` her yerdeki gibi D1007'dir ([05-expressions-types-functions](../05-expressions-types-functions.md) §6.3).

**A7. Kontroller.** D5001–D5006 warning'dir.
- **Interactive role'ler:** `button link checkbox radio switch slider spinbutton textbox searchbox combobox listbox option menuitem menuitemcheckbox menuitemradio tab treeitem gridcell`.
- **D5002:** focusable ya da interactive role'lü bir thing'in `accessibility.label`'ı `none` ya da sadece boşluktur, `relations.labelled-by`'ı yoktur ve, içerikle adlandırılan bir role'de, effectively görünür hiçbir descendant-or-self'in boş olmayan bir `content.text.value`'su yoktur. Tipik durum sadece ikonlu bir button'dır.
- **D5003:** `tab` role'lü bir thing'in `relations.controls`'u yoktur.
- **D5004:** focusable bir thing `semantics.hidden` altındadır.
- **D5005:** package'ın kendi dosyalarında hareket eden bir motion vardır (`geometry.transform.translate`, `geometry.transform.scale`, `geometry.position` ya da `geometry.size` altında bir leaf'i canlandıran bir transition, enter, exit ya da animation), ve bu dosyalarda hiçbir ifade `responsive.preference.reduced-motion`'ı okumaz. Package başına bir kez, canonical sıradaki ilk böyle motion'da raporlanır. Sadece rotate ve opacity onu hiç tetiklemez.
- **D5006:** metin, vector ya da image gösteren bir thing'in `interaction.pointer.click`, `press` ya da `double-click` handler'ı vardır; ama thing focusable değildir, interactive role'ü yoktur ve hiçbir ancestor-or-self'i focusable değildir.
- **Değerlendirme.** Kurallar her screen thing'i ve argument'ları constant-fold edilmiş her instance için çalışır. Bir değer bir literal, bir symbol ya da sabitlerden bir ifadeyse sabittir; `var()` her mode için sabittir, bu yüzden kural her mode için bir kez çalışır. Symbol union ya da `boolean` bir parameter'ın sabit olmayan argument'ı, instance'ın en çok 64 kombinasyonu varsa değerleri üzerinden sayılır. Başka her sabit olmayan değer bilinmezdir; sonucu bilinmeze bağlı bir kural raporlanmaz. Her template ayrıca parameter default'larıyla tek başına bir kez kontrol edilir.

---

## 21 SYSTEM

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `system` | group | — | — | — | Domain: the platform's system capabilities. No shorthand. Requests are only `invoke` targets (S1). |
| `system.clipboard` | group | — | — | — | The system clipboard. Writing is the `copy` action; pasting into a thing is `manipulation.clipboard.paste` ([03-interaction-input](03-interaction-input.md)). |
| `system.clipboard.formats` | readout | `list<plain-text \| files \| payload>?` | `none` | read | `global`. The formats the clipboard holds; reveals no content. `none`: the platform cannot tell without a permission prompt. Example: `existence.enabled: (self.system.clipboard.formats ?? [plain-text]) != []`. |
| `system.clipboard.read` | request | `() → { text: text?, files: list<file> }` | — | params — | `gesture`. Reads the clipboard's text and files. Never returns the package's private payload. |
| `system.file` | group | — | — | — | Files the user picked, dropped or pasted (S4). |
| `system.file.open` | request | `(multiple: boolean = false, accept: list<text> = []) → list<file>` | — | params multiple: bool; accept: list of text | `gesture`. Opens the file picker. `accept` holds MIME types (`"image/*"`) or extensions (`".pdf"`); `[]` accepts every file. Dismissing it is `cancelled`. |
| `system.file.save` | request | `(name: text, content: (text \| file)?, url: text?) → none` | — | params name: text; content: text or file; url: text | `gesture`. Dosyayı kullanıcının seçtiği yere kaydeder. `content` ve `url`'den tam olarak birini alır; aksi R7005'tir. `content` bir metin ise UTF-8 byte'larını, bir `file` ise dosyanın byte'larını değiştirmeden kaydeder. `url`, shell'in indirdiği bir `https` URL'sidir; yerel geliştirmede yalnız `localhost`, `127.0.0.1` veya `[::1]` host'lu `http` de kabul edilir. Kullanıcı bilgisi taşımaz ve tam origin'i media izin listesine uyar; cookie, kimlik bilgisi, referrer ve redirect yoktur ([09] §12.3). Handle'ın `progress` alanı indirmeyi izler. Kullanıcının kaydetme isteminden vazgeçmesi `cancelled` verir. |
| `system.directory` | group | — | — | — | Files in a directory the user picked. |
| `system.directory.open` | request | `() → map<file>` | — | params — | `gesture`. Opens the directory picker and reads the files the platform grants in the chosen directory and its descendants, ordered by their NFC `/`-separated relative paths, excluding the chosen directory's name. Empty directories produce no entries. The native shell never follows symbolic links; the web shell reads the browser's granted file list. Unreadable entries, paths that repeat after normalization or a total of file content bytes and relative path UTF-8 bytes above RESPONSE_SIZE ([L07] §16) fail with `network`; no partial map succeeds. Dismissing it is `cancelled`. |
| `system.store` | group | — | — | — | Kullanıcının izin verdiği, sürümlü dosya depoları. S7. |
| `system.store.create` | request | `(prefix: text, files: map<text \| file>) → any` | — | params prefix: text; files: map of text or file | `gesture`. Yeni deponun yerini seçer; ilk dosya snapshot'ını kalıcı yazdıktan sonra kayıt makbuzu verir (S7). |
| `system.store.open` | request | `() → any` | — | params — | `gesture`. Kullanıcının seçtiği dosya klasörünü açar; kalıcı geçmiş varsa son revision ve capability ile, yoksa yalnız dosyalarla okuma sonucu verir (S7). |
| `system.store.read` | request | `(store: text, revision: text?) → any` | — | params store: text; revision: text | Verilen capability'nin son revision'ını veya açıkça seçilen revision'ını okur; dosyalar salt okunur `file` değerleridir (S7). |
| `system.store.write` | request | `(store: text, revision: text, files: map<text \| file>, label: text?) → any` | — | params store: text; revision: text; files: map of text or file; label: text | Beklenen son revision değişmemişse yeni snapshot'ı ve isteğe bağlı adını kalıcı yazar; başarı yalnız dayanıklı yazma tamamlanınca gelir (S7). |
| `system.store.history` | request | `(store: text) → any` | — | params store: text | Capability'nin kalıcı revision listesini verir; `state.history` oturum geçmişinden ayrıdır (S7). |
| `system.store.export` | request | `(store: text) → any` | — | params store: text | `gesture`. Kullanıcının seçtiği yere deponun dosyaları ve kalıcı geçmişini birlikte dışa aktarır (S7). |
| `system.camera` | group | — | — | — | The device camera. |
| `system.camera.capture` | request | `(kind: photo \| video = photo) → file` | — | params kind: enum photo, video | `gesture`; `permission camera`. Opens the platform's camera screen and returns the captured photo or video. |
| `system.microphone` | group | — | — | — | The microphone. |
| `system.microphone.record` | request | `(max: duration = 300s) → file` | — | params max: token duration | `gesture`; `permission microphone`. Records audio. While recording, the handle is `streaming` and its `progress` is the elapsed time ÷ `max`. The recording ends at `max` or at `system.microphone.stop`, and the handle then succeeds with the file; `cancel` discards it. |
| `system.microphone.stop` | request | `(recording: handle<file>) → none` | — | params recording: the `handle<file>` values in scope | Ends a recording, so that its handle succeeds with the file. A handle that is not recording is left as it is. |
| `system.notifications` | group | — | — | — | Local notifications. Remote push notifications are not part of language 1. |
| `system.notifications.show` | request | `(title: text, body: text?, at: time?) → none` | — | params title: text; body: text | `permission notifications`. Shows a notification now or at `at`. While the permission is `prompt`, the prompt is shown only within a gesture chain; outside one the handle fails with `denied`. The handle stays `pending` until the user activates the notification; activation brings the app to the front and succeeds; `cancel` removes the notification. |
| `system.haptics` | group | — | — | — | Haptic feedback. |
| `system.haptics.play` | request | `(pattern: selection \| light \| medium \| heavy \| success \| warning \| error = light) → none` | — | params pattern: enum selection, light, medium, heavy, success, warning, error | Plays a haptic pattern. On a platform without haptics it succeeds with no effect. |
| `system.share` | group | — | — | — | The platform's share sheet. |
| `system.share.open` | request | `(text: text?, url: text?, files: list<file> = [], title: text?) → none` | — | params text: text; url: text; title: text | `gesture`. Opens the share sheet with at least one of `text`, `url` and `files`; fails if there is none (R7005). The handle succeeds when something is shared and becomes `cancelled` when the sheet is closed. |
| `system.drag-and-drop` | construct | — | — | — | realized by: `manipulation.draggable`, `manipulation.droppable` and `manipulation.payload` ([03-interaction-input](03-interaction-input.md)). Universal ([06-behavior](../06-behavior.md) §9): a drop from another app gives `files` and `text` in the `manipulation.droppable.drop` payload, and a draggable thing whose payload is text or files can be dropped into other apps. |
| `system.window` | group | — | — | — | The app's window. |
| `system.window.title` | leaf | `text?` | `none` | text | The title of the window or browser tab while this screen is the top destination. Only on a screen root (D3401). `none`: the shell's default, the app's name. |
| `system.window.focused` | readout | `boolean` | `true` | read | `global`. True while the window has system focus. Losing it resets captures, held keys and modifiers ([06-behavior](../06-behavior.md) §5.11). |
| `system.window.fullscreen` | readout | `boolean` | `false` | read | `global`. True while the window is fullscreen. |
| `system.window.set-fullscreen` | request | `(value: boolean) → none` | — | params value: bool | `gesture`. Enters or leaves fullscreen. On a platform without window fullscreen it succeeds with no effect. |
| `system.permissions` | group | — | — | — | The state of each permission, a `Permission`: `granted`, `denied`, `prompt` (not asked yet) or `unsupported`. |
| `system.permissions.camera` | readout | `Permission` | `prompt` | read | `global`. The camera permission. |
| `system.permissions.microphone` | readout | `Permission` | `prompt` | read | `global`. The microphone permission. |
| `system.permissions.notifications` | readout | `Permission` | `prompt` | read | `global`. The notification permission. |
| `system.permissions.request` | request | `(kind: camera \| microphone \| notifications) → Permission` | — | params kind: enum camera, microphone, notifications | `gesture`. Shows the platform's prompt while the state is `prompt`; otherwise succeeds at once with the current state. |

### Kurallar

**S1. Request'ler.** Bir request `invoke system.<group>.<name>(…)` ile, named argument'larla çağrılır ve bir handle verir; sonuç handle üzerinden gelir. Handle, status'ler ve teslim [06-behavior](../06-behavior.md)'dedir. Bilinmeyen bir request path'i D2102'dir. Aynı anda en çok OPEN_HANDLES kadar bitmemiş contract-action ve system-request handle'ı olabilir; fazlası `network` hatasıyla biter (R7208, [07-runtime](../07-runtime.md) §16).

```
thing attach
  interaction.pointer.click: set $picking = invoke system.file.open(multiple: true)
  state.local: { $picking: handle<list<file>>? }
  events.custom: [add-file: { file: file }]
  network.response($picking): [
    if event.status == success then each event.result as $file do emit add-file { file: $file },
    set $picking = none,
  ]
```

**S2. Gesture chain.** `gesture` işaretli bir request sadece bir gesture chain içinde gönderilir. Dışarıda gönderilmez; handle `denied` hata türüyle bir follow-up task'ta biter (R7102). Hiçbir zaman bir gesture chain'de çalışmayan bir handler'daki böyle bir request D3603 uyarısıdır. Gesture chain'in tanımı [06-behavior](../06-behavior.md)'de, gerekçesi [09-engine-publish-security](../09-engine-publish-security.md)'dedir.

**S3. Sonuçlar.** İzin reddi `denied`, platformda yeteneğin olmaması `unsupported` hata türüdür. Kullanıcı bir picker'ı, sheet'i ya da ekranı kapatırsa status `cancelled` olur. `permission` işaretli bir request, izin `prompt` iken önce platformun istemini gösterir.

**S4. Dosyalar.** Bir `file` değerinin alanları `name`, `type` (MIME type), `size` (byte) ve `image`'dir ([05-expressions-types-functions](../05-expressions-types-functions.md)). `file` değerleri salt okunurdur ve package çalıştığı sürece geçerlidir. Package kullanıcının seçmediği, bırakmadığı ya da yapıştırmadığı ve S7 kapsamında erişim izni vermediği hiçbir dosyayı okuyamaz.

**S7. Sürümlü dosya deposu.** `create` ve geçmişi olan klasörde `open`, shell'in çalışan package için tuttuğu bir capability verir. Geçmişsiz klasörde `open` yalnız `{ files: map<file> }` döndürür; klasörü değiştirmez, capability veya geçmiş üretmez. Sonuçtaki `store` metni opaktır: dosya yolu değildir ve başka bir package'a yetki vermez. Shell her sonraki istekte capability'yi doğrular; bilinmeyen, başka package'a ait veya izni kalkmış bir capability `denied` hatasıdır. `location` yalnız kullanıcıya gösterilecek yer bilgisidir; tasarım bunu dosya erişim yetkisi olarak kullanamaz. Platform yazılabilir klasör erişimi sunmuyorsa shell cihazın tarayıcı deposunu kullanabilir ve bu gerçek yeri bildirir; tarayıcı verisi temizlenirse bu kayıtlar da silinebilir.

- `prefix`, tek bir görünür klasör adıdır. `files` anahtarları bu klasöre göre NFC, `/` ayrımlı göreli yollardır; boş, gizli, `.`/`..`, mutlak, ters eğik çizgi, iki nokta veya kontrol karakteri içeren bileşenler kabul edilmez (R7005). Anahtar ve dosya byte'ları toplamı RESPONSE_SIZE'ı aşamaz (R7303). Text UTF-8 yazılır; `file` byte'ları aynen korunur.
- Klasör taramasında her derinlikte gizli girişler dışarıda kalır; içerikleri okunmaz, alt ağaçları gezilmez ve kayıt sırasında silinmez ([02 §2.1](../02-package.md)). İlk kayıt yerinin boşluğu gizli olmayan girişlerle belirlenir; açık dosya anahtarı olarak gizli yol yine reddedilir.
- `create`/`write` makbuzu `{ store: text, location: text, prefix: text, revision: text, time: number, label: text? }` biçimindedir. Geçmişli `open` ve `read` ayrıca `files: map<file>` verir; geçmişsiz `open` makbuz alanları taşımaz. `history`, yeniden eskiye `{ revision: text, time: number, label: text? }` kayıtlarının listesidir. `time`, Unix epoch'undan itibaren milisaniyedir. `export` aynı kayıt makbuzunu verir; başarı, arşivin platformun dışa aktarım akışına teslim edildiğini bildirir. Tarayıcı indirmesinin son dosya yolu tahmin edilmez.
- `write.revision`, yazmanın dayandığı son revision'dır. Son revision farklıysa shell `conflict` hatası verir; başka bir yazmayı sessizce ezmez. Revision'lar değişmezdir. Eski bir revision'ı geri getirmek onun dosyalarını yeni revision olarak yazmaktır; sonraki kayıtları silmez. Bir ad aynı dosya snapshot'ına yeni kayıt noktası olarak bağlanabilir; dosya byte'ları çoğaltılmaz.
- Deponun çalışma dosyaları `prefix/` altındadır. Kalıcı geçmiş kardeş `history/index.json`, `history/revisions/` ve içerik hash'iyle `history/objects/` altında tutulur; `desen.package/` kaynak formatına yeni bir klasör eklemez. App yeni kayıtlarında `prefix: "desen.package"` yazar; genel store herhangi bir geçerli prefix'i ve eski kayıtların index'teki prefix'ini kullanmaya devam eder. `open` yalnız kullanıcının seçtiği klasörün içini okur; kardeş veya üst klasöre çıkmaz. Seçilen klasörde geçmiş bulunup okunamıyor ya da bozuksa hata verir, geçmişsiz açmaya dönmez. Shell dayanıklı revision kaydı tamamlanmadan başarı bildirmez; hata veya yarım yazma son başarılı revision'ı kaybettirmez. `read`, index'in gösterdiği son dayanıklı revision'ı esas alır.
- Salt okunur klasör seçimiyle taşınan geçmiş, doğrulandıktan sonra tarayıcı deposuna aktarılabilir; makbuz bu gerçek konumu bildirir ve kaynak cihaz klasörü değişmez. Platform yalnız dosya listesini veriyorsa boş alt klasörlerin varlığı okunamaz.
- `read`, `write` ve `history` daha önce verilmiş yetkiyle arka planda çalışabilir; her kayıtta yeniden picker açılmaz. `create`, `open` ve `export` gesture ister. `cancel` sonraki teslimleri bırakır; önceden dayanıklı yazılmış revision'ı geri almaz. Dosya işlemleri render/input thread'ini bekletmez.

**S5. Global readout'lar.** `system.window.*`, `system.permissions.*` ve `system.clipboard.formats` shell'in ortam mesajlarıyla değişir. Olayları yoktur; değişimleri `logic.when` ile izlenir: `logic.when(not self.system.window.focused): set $menu = none`.

**S6. Gömülü package'lar.** `structure.package` ile çalışan bir package'ın request'leri `structure.package.system`'a göre çalışır (T2).

---

## 22 LIFECYCLE

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `lifecycle` | group | — | — | — | Domain: the existence events of the thing. No shorthand. Rule L1. |
| `lifecycle.create` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. Once when the thing is created: it has its parameters, states, data sources and properties; its children are not created yet. Parents run before children. |
| `lifecycle.mount` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. Once after the thing and its whole subtree are created. Children run before parents. |
| `lifecycle.appear` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. After a layout in which the thing comes on screen: it is mounted, effectively visible, not in a covered destination, and its clipped bounds intersect the window in a positive area; opacity does not matter. |
| `lifecycle.disappear` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. When a thing that has appeared stops being on screen: right before `destroy` if it unmounts while on screen, in the task where its exit starts if it is hidden (M4). |
| `lifecycle.update` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. After a layout that changes the thing's border-box size or its position in its parent's space; never after the first layout, at most once per frame. The new geometry is read with `self.geometry.space.bounds(…)`. |
| `lifecycle.layout` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. Layout işi denetlendiğinde pass'ler, sync ve layout feedback yakınsadıktan sonra, ilk layout dahil ve geometri değişmese de frame başına bir kez çalışır. Handler'ın layout yazmaları kalan pass bütçesini kullanır. O handler'ın mount ettiği yeni thing ilk bildirimini geometri yerleştikten sonra en erken sonraki frame'de alır; core tick ister. Yakınsamadan taşan iş sonraki frame'de tamamlanır; boş tick bildirim vermez. |
| `lifecycle.suspend` | handler | `action \| list<action>` | — | key `end`; actions | arguments `(phase: start \| end = start)`; payload none; bubbles no; builtins —; activation inherit. `start` when the app goes to the background or its window is hidden, `end` when it comes back; broadcast in tree pre-order to every mounted thing whose key matches. While suspended, timers keep their schedules and missed ticks are not replayed. |
| `lifecycle.destroy` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. When the thing leaves the tree: its `existence.mounted` becomes false, its `each` element goes away, its parent is destroyed or its layer closes. Children run before parents; after the thing's timers have stopped, its data sources have been cancelled and its handle subscriptions have been detached. Writes to the states of things destroyed in the same pass are discarded; other writes and effects apply, and `emit` reaches the ancestors that stay mounted. Then an exit plays on a ghost (M4). |

### Kurallar

**L1. Lifecycle event'leri.**
- Bubble etmezler ve capture phase'leri yoktur: `events.capture.lifecycle.*` D3703'tür. `events.listen.x.lifecycle.*` listener'ları x'in event'ini x'in kendi key'lerinden hemen sonra alır.
- Değerlerinde `stop` D3701, `prevent` D3702'dir; `event` okumak D2309'dur.
- Çalıştıkları task'ın gesture chain'ine aittirler. Bir input'un mount ya da unmount ettiği thing'in `create`, `mount`, unmount sırasındaki `disappear` ve `destroy` handler'ları o input'un chain'indedir. Layout task'larında çalışan `appear`, `update`, `layout` ve `disappear` ile ortam task'ında çalışan `suspend` bir chain'de değildir.
- `lifecycle.suspend(start)` yazmak D3706 uyarısıdır; editor `lifecycle.suspend` yazar.
- Bir instance root'unda template layer'ının key'i önce, instance layer'ınınki sonra çalışır ([03-things](../03-things.md) §5).
- Mount ve unmount adımları, sıraları ve zamanlamaları [07-runtime](../07-runtime.md)'dedir.

---

## 23 STRUCTURE

Bu satırların kuralları [03-things](../03-things.md)'tedir: template ve instance (§2, §3), parameter ve argument (§4), handler birleşimi (§5), `structure.example` (§6), slot'lar (§7), `structure.each` (§8), `structure.spread` (§9), recursion (§10) ve property önceliği (§11). STRUCTURE 23. alan olduğu için bu satırlar diğer bütün property satırlarından sonra, bu tablonun sırasıyla yazılır.

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `structure` | group | — | — | — | Domain: reuse, repetition and embedding. No shorthand. |
| `structure.children` | construct | — | — | — | syntax: the body's `thing` lines, in source order, fill things included; `read: list<thing>`: the mounted children in order, with `each` copies expanded. A placeholder's list contains its fill things. `.$x` is never read through these values. |
| `structure.slot` | group | — | — | enum default; symbols `structure.slot.placeholder` | `shorthand symbol? → placeholder`; `static`. D2103 with `structure.slot.placeholder` on the same thing. |
| `structure.slot.placeholder` | leaf | `symbol?` | `none` | enum default; symbols `structure.slot.placeholder` | `static`. Marks a placeholder in a template subtree; its own children are the fallback. Outside a template subtree, or a name twice in a template: D3301. On an instance root: D3307. Above or below a `structure.each` inside the template: D3308. |
| `structure.slot.fill` | leaf | `symbol?` | `none` | slots | `static`. The slot a fill thing fills; `none` fills `default`. Writing `default`: D3309. On a thing not written directly in an instance body, a name that is not a placeholder of the template, or an unmarked fill while the template has no `default` placeholder: D3003. |
| `structure.screen` | leaf | `boolean` | `false` | bool | `static`. `true`: this top-level thing of a page is a screen. Mutually exclusive with `structure.template: true`; on a child or together with that property: D3013. It writes no geometry, canvas placement or manifest entry. |
| `structure.template` | leaf | `boolean` | `false` | bool (offered only on a templates/ root) | `static`. `true`: the root definition in `templates/<name>.dsn`; required there. A template is independent of pages and is never mounted where declared. On a page thing, on a child, absent from a template root, or together with `structure.screen: true`: D3013. It writes no geometry or canvas placement. |
| `structure.parameters` | declaration | `declarations` | — | entries | `syntax: $n: T [range "R"] [= c]`. The inputs of a template or screen root. A `var(c)` type limits a parameter to the tokens of `c` (D2406); a `range` holds its default and constant arguments (D3016, D3017) and clamps a computed argument at the argument boundary. D3008 on an instance; D3015 on any other thing. A missing type, a default that is not constant, or a default on an optional parameter: D3010. `bind` only at the start of a type (D0118), never in a screen (D3011). |
| `structure.example` | leaf | `map<any> \| list<desen::Example>` | `{}` | record: a field for each parameter of the root, each from its type's constant options and constant calls ([00-model](00-model.md) §15.5); list of record: examples, each a `desen::Example` record whose `name` is the engine's name, `arguments` as the record, `states` keyed by the definition subtree's `state.local` entries and `forced` keyed by `*` and the definition subtree's things with readout paths, every value from its type's constant options | `static`; `no-read`. The root's examples: the named states the editor draws side by side in its editing workspace ([03-things](../03-things.md) §6). A record is one unnamed example of parameter values; a list holds named examples, the first being the main one. The checker types the record, and each example's `arguments`, as the per-parameter record of [03-things](../03-things.md) §6 item 3; the union is only the stored form. Every value is constant ([05-expressions-types-functions](../05-expressions-types-functions.md) §5.9): a value without a literal is written as a pure call with constant arguments, like `time("2026-01-01T00:00:00Z")`. An example's `states` and `forced` are those of `desen::Scope`, keyed relative to the definition root ([08-document-editor](../08-document-editor.md) §9.1–§9.2). Slots show their fallbacks. It has no runtime effect and cannot be read with `self.` (D2104). If not on a template or screen root: D3801. A field that names no parameter: D2401; a value that does not fit or an example without a name: D2406; a forced path that is no readout: D2104, an unknown one: D2102; two examples with one name: D3805; a key the definition cannot apply: D3806. |
| `structure.instance` | leaf | `symbol?` | `none` | templates | `static`. The template placed here: `NAME`, or `alias::NAME` stored as a `qualified` value; resolved at check time. It must name a thing with `structure.template: true` and never stands on a marked screen or template (D3014). Only the thing that carries it takes argument lines (D3009). `set(structure.instance, T)` also writes argument lines for T's required parameters, taking their values from the arguments of T's main example (`structure.example`) or from the zero value; `bind` arguments and those of parameters with neither a field nor a zero value are set up with value building. A template with required parameters is also an option when these arguments can be completed and the result carries no new error ([03-things](../03-things.md) §4.2 item 9, [00-model](00-model.md) §15.1, [08-document-editor](../08-document-editor.md) §8.3 item 8). |
| `structure.each` | construct | `repeat` | — | repeat | syntax: `structure.each: source [as $x[, $i]] [key e]`, the only construct written as a property line; stored as a `repeat` value. One copy per element. Without `as` the aliases are `$item` and `$index`; `as $item[, $index]` is equivalent to that, and any other `as` defines only the names it writes. The aliases are visible in every property value of the thing, `existence.mounted` included, and in its descendants ([03-things](../03-things.md) §8.2). For a list literal of symbols, the source's type is the list of the union of its members: in `structure.each: [sm, md, lg]`, `$item` is `sm \| md \| lg` and an exhaustive `match` on it needs no `_` ([05-expressions-types-functions](../05-expressions-types-functions.md) §5.1). Without `key` while the elements have no default key, or on a marked screen or template: D3302. An explicit key equal to the default key: D3304. |
| `structure.spread` | leaf | `map<any>` | `{}` | map key: paths spread | Values keyed by full path, applied below the explicit lines of the same layer. In a literal map a static leaf key is D2110; an unknown key, a key of another class, `existence.mounted`, any other `structure.*` key or a value that does not fit is D2106; two keys of equal coverage for one leaf are D2103. A map built at runtime skips such entries (R7015), and of two keys of equal coverage the later wins (R7016). A literal map whose values are all constants is a D2113 warning, and a literal key whose every leaf lines of the same layer always set is a D2114 warning. |
| `structure.recursion` | construct | — | — | — | realized by: a template that places itself in its own body with `structure.instance`. Every cycle passes through an instance that is, or stands under, a `structure.each`, or that has a non-literal `existence.mounted` (D3303). Beyond the engine's recursion depth no instance is mounted (R7204). |
| `structure.package` | group | — | — | text | `shorthand (Package \| text)? → source`; `activators: source`. Its options are those of `structure.package.source`. Runs another package in the thing's box as an isolated sub-engine (T2). Not on a thing that has children, `content.*`, `structure.instance` or a slot placeholder (D3406). The embedding depth cannot exceed EMBED_DEPTH (R7213, [07-runtime](../07-runtime.md) §16); a package that cannot be loaded shows nothing (R7402). |
| `structure.package.source` | leaf | `(Package \| text)?` | `none` | text | The package to run: a document value (as the editor's preview gives) or a literal `"owner/name@x.y.z"` (D3404); at publish it is vendored into `embedded/` ([02-package](../02-package.md)) and never reached with `::`. A document source runs even with check errors. Among the `text` options, the `"owner/name@x.y.z"` texts already embedded in the package come first. |
| `structure.package.entry` | leaf | `text?` | `none` | text | The screen or template to start; the screen and template names of a literal source are written as text. `none`: the source's manifest `entry`; valid only for an app. A library source requires a template entry. An entry not valid for its source: D3405. A template entry gets the arguments of its main example, and `parameters` overrides them. |
| `structure.package.parameters` | leaf | `map<any>` | `{}` | record: the entry's parameters, each from its type's options | Arguments for the entry's `structure.parameters`. |
| `structure.package.environment` | leaf | `Environment` | `{}` | record: the `Environment` fields, each from its type's options | A partial environment: a set field overrides the host's value inside the package, every other field follows the host, and the viewport is the thing's content box. Without a pointing device it is `pointer: no-pointer`. |
| `structure.package.modes` | leaf | `map<symbol>` | `{}` | modes (the source's axes) | Modes applied at the embedded root. The host's modes never pass into the package. |
| `structure.package.data` | leaf | `map<any>` | `{}` | map key: refs contract-data | Values for contract data members, by member name. They override the samples. |
| `structure.package.statuses` | leaf | `map<symbol>` | `{}` | map key: refs contract-data (LoadStatus) or refs contract-actions (HandleStatus) | Forced statuses by member name, like `{ messages: loading, sendMessage: error }`. A forced `error` uses the sample's `error`. |
| `structure.package.system` | leaf | `allow \| deny` | `deny` | enum allow, deny | How the package's system requests, `copy`, `open url` and clipboard reads work: `deny` makes them fail with the `denied` error kind or do nothing (R7102); `allow` sends them to the host's shell within the host's gesture chain. |
| `structure.package.diagnostics` | readout | `list<Diagnostic>` | `[]` | read | The package's check and runtime diagnostics. |
| `structure.package.invoked` | handler | `action \| list<action>` | — | actions | payload `{ member: text, arguments: map<any> }`; bubbles yes; builtins —; activation no. Fires when the package invokes a contract action, after the sample answers. |
| `structure.package.requested` | handler | `action \| list<action>` | — | actions | payload `{ request: path, arguments: map<any> }`; bubbles yes; builtins —; activation inherit. Fires when the package makes a system request, a `copy`, an `open url` or a clipboard read, whatever `system` says, and when it runs `navigate back` at the bottom of its stack (`request: navigation.back`). |

### Kurallar

**T1. Sıra.** Canonical sıradaki yerleri bu tablonun sırasıdır: `structure.slot` (ya da `.placeholder`), `.fill`, `template`, `parameters`, `example`, `instance`, `each`, `spread`, `package` ve alt satırları. Argument satırları gövdenin başında, child thing'ler bütün property satırlarından sonra kalır ([08-document-editor](../08-document-editor.md)).

**T2. `structure.package`.** Gömülü package'ın contract'ına sadece sample'lar, `data` ve `statuses` cevap verir; persistence host thing'in bellek içi deposunu, clock host'unkini kullanır ve `uid` tohumu host'tan türetilir. Host onu sadece `diagnostics` ve iki event'i ile okur. Input ve focus sınırı geçer: pencerenin tek bir focus'u vardır, focus içerideyken host thing `focus-within` okur ve bubble eden input stop edilmezse host'ta devam eder. Kaynak değişince package yeniden compile edilir. Bu kuralların hepsi [08-document-editor](../08-document-editor.md)'dedir.

---

## Kontroller

Kodların tanımı [10-diagnostics](../10-diagnostics.md)'tedir. Bu alanlarda şu durumlarda raporlanırlar. Template, instance, parameter, slot, `structure.each`, recursion ve `structure.example` kodları (D0118, D3001, D3003, D3008–D3015, D3301–D3309, D3801, D3804, D3805, D3806 ve `structure.example`'ın D2401, D2406 durumları) [03-things](../03-things.md)'tedir.

| Kod | 18–23 alanlarında |
|---|---|
| D2101 | Shorthand'i ve composite'i olmayan bir group'a herhangi bir değer (`motion`, `motion.transition`'ın `enter` ve `exit`'i, `motion.animation`, her `responsive`, `system` ve `lifecycle` group'u, `live-region` dışındaki her `accessibility` group'u, `structure`); `motion.spring`, `accessibility.live-region`, `structure.slot` ya da `structure.package`'a bir record literal'i ya da record type'lı bir değer; composite group `motion.transition`'a bir record literal, örneğin `motion.transition: { duration: 200ms }`; fix-it onu leaf satırlarına böler. |
| D2102 | Bilinmeyen bir path, `motion.transition.enter.from.opacity` gibi, ya da bilinmeyen bir request path'i. |
| D2103 | Bir thing'de `structure.slot` ve `structure.slot.placeholder`; literal bir `structure.spread`'de bir leaf için eşit kapsamlı iki key. |
| D2104 | Bir readout'a, bir alternative'e, bir request'e ya da bir construct'a (`motion.duration`, `motion.delay`, `motion.easing`, `motion.repeat`, `responsive.conditional`, `accessibility.relations.popup`, `system.drag-and-drop`, `structure.children`, `structure.recursion`) satır; satır gerçekleyen path'leri adlandırıyorsa onlara fix-it ile; bir group'un ya da `structure.example`'ın `self.` ile okunması. |
| D2105 | `motion.transition.enter`, `motion.transition.exit`, `motion.animation` ya da `structure.package`'ın, kanıtlanabilir biçimde aktif değilken configuration'ı; literal bir `motion.timeline: progress` altında `motion.animation.duration`, `.delay`, `.repeat`, `.alternate` ya da `.play`; literal bir `clock` altında `motion.timeline.progress.value`. Değeri default'una eşit bir sabit olan satır hiçbir zaman D2105 değildir ([00-model](00-model.md) §6.2 madde 6). |
| D2106 | Path-map key'i ya da `motion.transition.properties` girdisi olarak 18–23 alanlarının herhangi bir leaf'i; uygulanmayan literal bir `structure.spread` girdisi. |
| D2108 | Bir satırın aralığı dışında bir literal (negatif bir süre, 0'ın altında bir `motion.animation.repeat`, 0..0.95 dışında bir `motion.spring.bounce`, 0..1 dışında bir `motion.timeline.progress.value` ya da keyframe `at`'i, 0..1 dışında bir easing `x1` ya da `x2`'si, 1'in altında bir `semantics.level` ya da `semantics.position`); `at` sırasında olmayan literal keyframe'ler; `accessibility.semantics.shortcut`'ta bozuk bir chord. |
| D2110 | Sabit olmayan bir değerle ya da `structure.spread`'den gelen bir static leaf (`structure.slot`, `.placeholder`, `.fill`, `structure.screen`, `structure.template`, `structure.example`, `structure.instance`). |
| D2113 | Bütün değerleri sabit olan, en az bir girişli literal bir `structure.spread` map'i (uyarı). |
| D2114 | Kapsadığı her leaf'i aynı layer'ın, değeri hiçbir zaman `none` olmayan satırlarının atadığı literal bir `structure.spread` key'i (uyarı). |
| D2309 | Bir lifecycle handler'ında ya da `invoke` dışında bir assistive action handler'ında `event` okumak. |
| D3401 | Screen root'u olmayan bir thing'de `system.window.title`. |
| D3404 | Literal olmayan bir text `structure.package.source`. |
| D3405 | Source'u için geçerli olmayan bir `structure.package.entry`. |
| D3406 | Children'ı, `content.*`'ı, `structure.instance`'ı ya da slot placeholder'ı olan bir thing'de `structure.package`. |
| D3603 | Hiçbir zaman bir gesture chain'de çalışmayan bir handler'da `gesture` işaretli bir request (uyarı). |
| D3701 | Bir lifecycle ya da assistive action key'inin değerinde `stop`. |
| D3702 | Bir lifecycle key'inin, `accessibility.actions.invoke`'un, `structure.package.invoked`'un ya da `structure.package.requested`'ın değerinde `prevent`. |
| D3703 | Bir lifecycle ya da assistive action event'iyle `events.capture.`. |
| D3706 | `lifecycle.suspend(start)` (uyarı). |
| D5001 | Sabit bir relation `@{}`'sinin id'sini package'ta hiçbir thing taşımıyor (A6, uyarı). |
| D5002 | Accessible name'i olmayan focusable ya da interactive bir thing (A7). |
| D5003 | `accessibility.relations.controls`'u olmayan bir `tab`. |
| D5004 | `accessibility.semantics.hidden` içinde focusable bir thing. |
| D5005 | Package'ta `reduced-motion` okunmadan hareket eden bir motion (A7). |
| D5006 | Hiçbir klavyenin ulaşamadığı, `click`, `press` ya da `double-click` handler'lı bir thing (A7). |
| R7001 | Bir relation `@{}`'si aynı mesafede iki aday buldu. |
| R7005 | `content` ve `url`'den tam olarak biri olmadan `system.file.save`; `text`, `url` ya da `files` olmadan `system.share.open`. |
| R7015 | Runtime'daki bir `structure.spread` girdisi atlandı. |
| R7016 | Eşit kapsamlı iki runtime `structure.spread` key'i bir leaf'i set etti; sonraki kazandı. |
| R7102 | `gesture` işaretli bir request gesture chain dışında çalıştı, ya da gömülü bir package'ın request'i reddedildi. |
| R7204 | Template recursion derinliği aşıldı; instance mount edilmedi. |
| R7208 | Uçuşta çok fazla request var; handle başarısız oldu. |
| R7213 | Gömme derinliği aşıldı; gömülü package hiçbir şey göstermez. |
| R7214 | Thing ağacının derinlik sınırı aşıldı; thing mount edilmedi. |
| R7402 | Gömülü bir package yüklenemedi. |
