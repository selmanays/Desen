# data.schema: motion, responsiveness, accessibility, system, lifecycle and structure

Bu dosya ontology'nin 18 TIME & MOTION, 19 RESPONSIVENESS, 20 ACCESSIBILITY, 21 SYSTEM, 22 LIFECYCLE ve 23 STRUCTURE alanlarının bütün `data.schema` satırlarını, motion ile accessibility'nin alan kurallarını verir. Entry kaydı, class'lar, `none` kuralı, default'lar, shorthand ve coverage, activation, static leaf'ler, path map'ler ve value range'ler [00-model](00-model.md)'dedir. Template, instance, slot, `structure.each` ve `structure.spread` kuralları [03-things](../03-things.md)'te, handler ve action'lar [06-behavior](../06-behavior.md)'de, sıra ve zamanlama [07-runtime](../07-runtime.md)'dedir; burada tekrarlanmazlar.

## Okuma

- Her ontology kategorisi bir tablodur. Satırlar ontology sırasıyla yazılır; bu sıra satırların `order`'ı ve dolayısıyla canonical property sırasıdır ([00-model](00-model.md) §5). Bütün satırların `since` değeri `"1.0"`'dır.
- Notes etiketleri (`global`, `no-read`, `realized by: …` dahil) [00-model](00-model.md) §1'de, options notasyonu §15.2'de tanımlıdır.
- Ontology'de adı geçen ama kendi yazımı olmayan kavramlar (`motion.duration`, `accessibility.relations.popup`, `system.drag-and-drop` gibi) `construct` satırlarıdır. Kavramı gerçekleyen path'leri `realized by:` etiketiyle söylerler; bir property satırında D2104'türler ve fix-it o path'lere gider. Kendi yazımı olan construct'lar `syntax` etiketini taşır.
- Bu alanlarda bind leaf yoktur. Bu alanlardaki **her leaf `no-anim`'dir**: hiçbiri bir path map key'i ya da `motion.transition.properties` girdisi olamaz (D2106). Etiket tablolarda ayrıca yazılmaz.
- Static leaf'ler `structure.slot.placeholder` (shorthand'i `structure.slot` ile), `structure.slot.fill`, `structure.template`, `structure.example` ve `structure.instance`'tır.
- Tablolardaki büyük harfli type adları `desen::` namespace'indedir: `Easing`, `PathMap`, `Keyframe`, `Role`, `HasPopup`, `Permission`, `Environment`, `Package`, `Diagnostic`. Kaynakta `desen::Easing` diye yazılırlar. `Package` [08-document-editor](../08-document-editor.md)'da, `Diagnostic` [10-diagnostics](../10-diagnostics.md)'te, diğerleri [05-expressions-types-functions](../05-expressions-types-functions.md) §4'te tanımlıdır.
- Handler satırlarının değer type'ı `action | list<action>`'dır ([06-behavior](../06-behavior.md)). Declaration satırlarınınki `declarations`'dır. Bir request'in type'ı `(named parameters) → R`'dir: `invoke` onu çağırır ve bir `handle<R>` verir. Type'ı optional olan bir request parameter'ı yazılmayabilir, o zaman `none`'dır.
- **Evrensel convention'lar** ([06-behavior](../06-behavior.md) §9). Bu alanlarda handler satırlarının `builtins` etiketinde ve `system.drag-and-drop` satırında yazılıdır. Motion, responsive tercihleri, lifecycle ve structure kendi convention'larını getirmez; reduced motion ve diğer tercihler kendiliğinden uygulanmaz (R1).
- Bu alanlarda composite (record) token kabul eden group yoktur ([00-model](00-model.md) §14): `Easing` bir token type'ı değildir, ve bir group'a verilen record literal ya da record type'lı değer D2101'dir.
- Satırlar ölçek adı yazmaz; süre ve sayı seçenekleri `token T` ile package'ın type'ı uyan token'larıdır ([00-model](00-model.md) §15.2, §15.4). Options'taki `steps …` literal'leri geçici yer tutuculardır, normatif default değildir. Token'sız bir package'a sunulacak default değerler tek açık sorudur ve [00-model](00-model.md) §15.4'tedir.

---

## 18 TIME & MOTION

Motion çözülmüş değerleri zaman içinde hareket ettirir; neyin, ne zaman ve nasıl hareket ettiği M1–M10'dadır. Süre, gecikme, easing ve tekrar her hareketin kendi leaf'leridir; thing düzeyinde bir fallback yoktur.

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `motion` | group | — | — | — | Domain: çözülmüş değerlerin zaman içinde hareketi (M1). Shorthand'i yok. |
| `motion.duration` | construct | — | — | — | realized by: `motion.transition.duration`, `motion.transition.enter.duration`, `motion.transition.exit.duration`, `motion.animation.duration`. |
| `motion.delay` | construct | — | — | — | realized by: `motion.transition.delay`, `motion.transition.enter.delay`, `motion.transition.exit.delay`, `motion.animation.delay`. |
| `motion.easing` | construct | — | — | — | realized by: `motion.transition.easing`, `motion.transition.enter.easing`, `motion.transition.exit.easing`, `motion.animation.easing` ve her keyframe'in `easing`'i; hepsi `Easing` type'ında (M6). |
| `motion.transition` | group | — | — | — | Thing'in çözülmüş değerlerinin değişimlerini canlandırır (M3). Shorthand'i yok. Behavior group değildir: `duration`, `delay` ve `easing`'i `enter` ve `exit`'in de fallback'leridir. |
| `motion.transition.properties` | leaf | `list<path> \| all` | `all` | enum all; list of paths animatable | Geçiş yapan leaf'ler (M3). `all` frame leaf'lerini hiç kapsamaz. Girdiler path-map key kurallarına uyar (D2106). |
| `motion.transition.duration` | leaf | `duration` | `0ms` | token duration | `range ≥ 0ms`. Değişim geçişleri sadece bu 0'dan büyükken çalışır. |
| `motion.transition.delay` | leaf | `duration` | `0ms` | token duration | `range ≥ 0ms`. Her değişimin hareket etmeye başlamadan önceki beklemesi. |
| `motion.transition.easing` | leaf | `Easing` | `ease` | enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: aynı | Değişim geçişlerinin easing'i (M6). |
| `motion.transition.enter` | group | — | — | — | `activators: from`. Thing göründüğünde oynayan hareket (M4). Shorthand'i yok. |
| `motion.transition.enter.from` | leaf | `PathMap` | `{}` | path map | Başlangıç değerleri; her key buradan çözülmüş değerine gider. `{}`: enter hareketi yok. |
| `motion.transition.enter.duration` | leaf | `duration?` | `none` | token duration | `range ≥ 0ms`. `none`: `motion.transition.duration`. |
| `motion.transition.enter.delay` | leaf | `duration?` | `none` | token duration | `range ≥ 0ms`. `none`: `motion.transition.delay`. `$index * 30ms` bir `each`'in kopyalarını kademeli başlatır. |
| `motion.transition.enter.easing` | leaf | `Easing?` | `none` | enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: aynı | `none`: `motion.transition.easing`. |
| `motion.transition.exit` | group | — | — | — | `activators: to`. Thing kaybolduğunda oynayan hareket (M4). Shorthand'i yok. |
| `motion.transition.exit.to` | leaf | `PathMap \| reverse` | `{}` | enum reverse; path map | Son değerler, ya da `reverse`: enter'ın geriye oynatılması. `{}`: exit hareketi yok. |
| `motion.transition.exit.duration` | leaf | `duration?` | `none` | token duration | `range ≥ 0ms`. `none`: `reverse` ile enter'ın çözülmüş süresi; değilse `motion.transition.duration`. |
| `motion.transition.exit.delay` | leaf | `duration?` | `none` | token duration | `range ≥ 0ms`. `none`: `exit.duration`'daki gibi, gecikmelerle. |
| `motion.transition.exit.easing` | leaf | `Easing?` | `none` | enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: aynı | `none`: `reverse` ile enter'ın easing'i geriye oynatılır, e′(u) = 1 − e(1 − u); değilse `motion.transition.easing`. |
| `motion.animation` | group | — | — | — | `activators: from, to, motion.keyframes`. Thing'in tek animation'ı (M5); bağımsız döngüler iç içe thing'lerle yapılır. Shorthand'i yok. |
| `motion.animation.from` | leaf | `PathMap` | `{}` | path map | 0 konumundaki değerler. |
| `motion.animation.to` | leaf | `PathMap` | `{}` | path map | 1 konumundaki değerler. |
| `motion.animation.duration` | leaf | `duration` | `0ms` | token duration | `range ≥ 0ms`. Bir iterasyonun uzunluğu. `0ms`'de bir clock animation'ı hiç çalışmaz. |
| `motion.animation.delay` | leaf | `duration` | `0ms` | token duration | `range ≥ 0ms`. İlk iterasyondan önceki bekleme. |
| `motion.animation.easing` | leaf | `Easing` | `ease` | enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: aynı | İki stop arasındaki her segmentin easing'i; segmentin başlangıç keyframe'i kendininkini set etmedikçe. |
| `motion.animation.repeat` | leaf | `number \| infinite` | `1` | enum infinite; steps 1, 2, 3, 5, 10; token number | `range ≥ 0`. İterasyon sayısı. Kesirli bir değer son iterasyonun bir kısmında durur; 0 hiçbir şey oynatmaz. |
| `motion.animation.alternate` | leaf | `boolean` | `false` | bool | Her ikinci iterasyon geriye çalışır. |
| `motion.animation.play` | leaf | `boolean` | `true` | bool | Animation sadece bu true iken çalışır; her true'ya dönüş onu 0 konumundan yeniden başlatır (M5). |
| `motion.keyframes` | leaf | `list<Keyframe>` | `[]` | list of record at: steps 0, 0.25, 0.5, 0.75, 1; values: path map; easing: `motion.transition.easing`'deki gibi | `motion.animation.from` ile `motion.animation.to` arasındaki stop'lar (M5). `Keyframe`, `{ at: number, values: PathMap, easing: Easing? }`'dir; `at`'in `range`'i `0..1`'dir. Literal bir list azalmayan `at` sırasında olmalıdır (D2108); hesaplanan bir list `at`'e göre stabil sıralanır. |
| `motion.spring` | group | — | — | steps 0, 0.1, 0.2, 0.3, 0.5; token number | `shorthand number → bounce`. `spring` easing'inin fiziği (M7). |
| `motion.spring.bounce` | leaf | `number` | `0` | steps 0, 0.1, 0.2, 0.3, 0.5; token number | `range 0..0.95`. 0 hiç aşmaz; yüksek değerler daha çok aşar. |
| `motion.timeline` | mode-group | `clock \| progress` | `clock` | enum clock, progress | `alternatives: clock, progress`; sıradan çocukları yok. `motion.animation`'ı neyin sürdüğü; transition'lar, enter ve exit her zaman clock'ta çalışır. Seçilen symbol'ü okur. |
| `motion.timeline.clock` | alternative | — | — | — | Animation'ı zaman sürer; duration, delay, repeat, alternate ve play'iyle. Configuration'ı yok. |
| `motion.timeline.progress` | alternative | — | — | — | Animation'ı bir sayı sürer; duration, delay, repeat, alternate ve play yok sayılır (M5). |
| `motion.timeline.progress.value` | leaf | `number` | `0` | steps 0, 0.25, 0.5, 0.75, 1; token number | `range 0..1`. Animation'daki konum. Scroll'a bağlı hareket örneğin `@list.scroll.offset.y / @list.scroll.extent.y` okur. |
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

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `responsive` | group | — | — | — | Domain: shell'in enjekte ettiği ortam (`Environment`). Shorthand'i yok. Kural R1. |
| `responsive.viewport` | group | — | — | — | Pencerenin px cinsinden görünen alanı. Ekran klavyesini içermez; layout'lar ona kendiliğinden yer açar. |
| `responsive.viewport.width` | readout | `number` | `1280` | read | `global`. Viewport'un genişliği. |
| `responsive.viewport.height` | readout | `number` | `800` | read | `global`. Viewport'un yüksekliği. |
| `responsive.viewport.safe-area` | readout | `{ top: number, right: number, bottom: number, left: number }` | `{ top: 0, right: 0, bottom: 0, left: 0 }` | read | `global`. Sistem UI'ının kapladığı iç boşluklar: bir çentik, bir status bar, bir home indicator. Kenarlar fizikseldir. |
| `responsive.container` | group | — | — | — | Parent'ın sunduğu alan: parent'ın content box'ı, ya da bir screen veya layer root'u için viewport. Onu layout'u etkileyen bir satırda okumak layout feedback'ine yol açabilir ([07-runtime](../07-runtime.md) §7.5). |
| `responsive.container.width` | readout | `number` | `0` | read | `layout`. Container'ın genişliği. |
| `responsive.container.height` | readout | `number` | `0` | read | `layout`. Container'ın yüksekliği. |
| `responsive.orientation` | readout | `portrait \| landscape` | `landscape` | read | `global`. Viewport en az genişliği kadar uzunsa `portrait`. |
| `responsive.density` | readout | `number` | `1` | read | `global`. px başına cihaz pikseli; 1, 2 ya da 3 gibi. |
| `responsive.pointer` | readout | `coarse \| fine \| no-pointer` | `fine` | read | `global`. Birincil işaret cihazının doğruluğu, CSS `pointer` özelliği gibi: touchscreen için `coarse`; mouse, trackpad ya da pen için `fine`; hiç yoksa `no-pointer`. |
| `responsive.input` | group | — | — | — | Mevcut input cihazları, CSS `any-pointer` ve `any-hover` gibi, ve son kullanılan input'un türü. |
| `responsive.input.touch` | readout | `boolean` | `false` | read | `global`. Bir touchscreen var. |
| `responsive.input.hover` | readout | `boolean` | `true` | read | `global`. Hover edebilen bir pointer var. |
| `responsive.input.keyboard` | readout | `boolean` | `true` | read | `global`. Bir donanım klavyesi var. |
| `responsive.input.modality` | readout | `pointer \| touch \| keyboard` | `pointer` | read | `global`. Son kullanıcı input'unun türü (`pointer`: mouse ya da pen). Her input'un dispatch'inden önce set edilir ve `focus-visible`'ı belirler ([06-behavior](../06-behavior.md) §7.7). |
| `responsive.platform` | group | — | — | — | Engine'in çalıştığı yer. |
| `responsive.platform.os` | readout | `macos \| windows \| linux \| ios \| android \| other` | `linux` | read | `global`. İşletim sistemi, web shell altında da. `mod` modifier'ının anlamını belirler. |
| `responsive.platform.shell` | readout | `web \| native` | `web` | read | `global`. Shell'in bir tarayıcı mı native bir app mi olduğu. |
| `responsive.preference` | group | — | — | — | Kullanıcının OS'taki ayarları (R1). |
| `responsive.preference.color-scheme` | readout | `light \| dark` | `light` | read | `global`. Genellikle `state.mode: { scheme: self.responsive.preference.color-scheme }` ile uygulanır. |
| `responsive.preference.locale` | readout | `symbol` | `en` | read | `global`. Canonical BCP 47 tag'i, `tr-TR` gibi. Parse edilemeyen bir shell değeri `en` olur. |
| `responsive.preference.direction` | readout | `ltr \| rtl` | `ltr` | read | `global`. Locale'in yazı yönü ve effective `layout.direction`'ın root değeri ([01-geometry-layout](01-geometry-layout.md)). |
| `responsive.preference.time-zone` | readout | `text` | `"UTC"` | read | `global`. Bir IANA adı, `"Europe/Istanbul"` gibi. |
| `responsive.preference.reduced-motion` | readout | `boolean` | `false` | read | `global`. Kullanıcı daha az hareket istedi. Hiçbir zaman kendiliğinden uygulanmaz (R1, D5005). |
| `responsive.preference.reduced-transparency` | readout | `boolean` | `false` | read | `global`. Kullanıcı daha az saydamlık ve blur istedi. Hiçbir zaman kendiliğinden uygulanmaz. |
| `responsive.preference.contrast` | readout | `standard \| more` | `standard` | read | `global`. Kullanıcı daha çok kontrast istedi. Hiçbir zaman kendiliğinden uygulanmaz. |
| `responsive.preference.text-scale` | readout | `number` | `1` | read | `global`. Tercih edilen metin boyutu çarpanı; 1 default'tur. Hiçbir zaman kendiliğinden uygulanmaz; hiçbir kontrol onu okumaz. |
| `responsive.conditional` | construct | — | — | — | realized by: herhangi bir satırda, sonucu `none` olabilen koşullu bir değer (`? :`, `match`) (R2). |

### Kurallar

**R1. Ortam.**
- Readout'ların kaynağı shell'in gönderdiği `Environment`'tır; `system.window.*` readout'ları da oradan gelir ([09-engine-publish-security](../09-engine-publish-security.md)). Her ortam değişimi tek bir task'tır, gesture chain değildir; değerler reaktif kaynaklardır ve kayıtlı message akışının parçasıdır ([07-runtime](../07-runtime.md) §14).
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

Bu alanın satırları core'un shell'e gönderdiği semantics tree'yi kurar (A1). Type'ı `T?` ve default'u `none` olan bir leaf'te `none` şu demektir: satır bir türetme yazıyorsa değer türetilir; yazmıyorsa property semantics tree'ye hiç yazılmaz. Bir değer yazmak türetmeyi ezer.

### Node, ad ve değer

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `accessibility` | group | — | — | — | Domain: semantics tree (A1). Shorthand'i yok. |
| `accessibility.role` | leaf | `Role?` | `none` | enum of `Role` | Thing'in assistive teknoloji için ne olduğu. `none`: türetilir (A2). `identity.role` onu hiç etkilemez. |
| `accessibility.label` | leaf | `text?` | `none` | text | Accessible name. `none`: türetilir (A4). |
| `accessibility.description` | leaf | `text?` | `none` | text | Addan sonra okunan ek bilgi. `none`: `relations.described-by`'ın metni, sonra `input.validation.error`. |
| `accessibility.value` | group | — | — | — | Bir aralık ya da text kontrolünün değeri. Shorthand'i yok. |
| `accessibility.value.now` | leaf | `number?` | `none` | steps 0, 1, 10, 100; token number | Bir slider, spinbutton, progressbar, meter ya da scrollbar'ın şu anki değeri. `none`: dışarıda bırakılır. |
| `accessibility.value.min` | leaf | `number?` | `none` | steps 0, 1, 10, 100; token number | Minimum. `none`: dışarıda bırakılır. |
| `accessibility.value.max` | leaf | `number?` | `none` | steps 0, 1, 10, 100; token number | Maksimum. `none`: dışarıda bırakılır. |
| `accessibility.value.text` | leaf | `text?` | `none` | text | Sesli okunan değer, `"Medium"` gibi. `none`: bir text input `input.value`'sunu okur. |

### State

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `accessibility.state` | group | — | — | — | Dinamik durumlar. Shorthand'i yok. |
| `accessibility.state.selected` | leaf | `boolean?` | `none` | bool | `none`: `manipulation.selectable`'ı true olan bir thing için `manipulation.selected`. |
| `accessibility.state.checked` | leaf | `(boolean \| mixed)?` | `none` | bool; enum mixed | Bir checkbox, radio, switch ya da işaretlenebilir menü item'ının durumu. `none`: dışarıda bırakılır. |
| `accessibility.state.pressed` | leaf | `(boolean \| mixed)?` | `none` | bool; enum mixed | Bir `button`'ı toggle button yapar. `none`: dışarıda bırakılır. |
| `accessibility.state.expanded` | leaf | `boolean?` | `none` | bool | Thing'in kontrol ettiği popup'ın ya da bölümün açık olup olmadığı. `none`: dışarıda bırakılır, yani thing genişletilebilir değildir. |
| `accessibility.state.disabled` | leaf | `boolean?` | `none` | bool | `none`: effective `existence.enabled` false iken true. |
| `accessibility.state.busy` | leaf | `boolean` | `false` | bool | Thing güncelleniyor; live-region duyuruları onu bekler (A5). |
| `accessibility.state.readonly` | leaf | `boolean?` | `none` | bool | `none`: `input.readonly` olan ya da `manipulation.editable` ile kilitlenen bir text input için true. |
| `accessibility.state.required` | leaf | `boolean?` | `none` | bool | `none`: `input.required`. |
| `accessibility.state.invalid` | leaf | `boolean?` | `none` | bool | `none`: touched olan ve geçerli olmayan bir text input için true ([03-interaction-input](03-interaction-input.md)). |
| `accessibility.state.current` | leaf | `boolean` | `false` | bool | Thing bir kümenin şu anki item'ıdır, bir navigation'daki şu anki sayfa gibi. |
| `accessibility.state.has-popup` | leaf | `HasPopup?` | `none` | enum menu, listbox, tree, grid, dialog | Thing'in açtığı popup'ın türü. Popup'ın kendisi, mounted iken, `relations.controls`'tur. `none`: dışarıda bırakılır. |

### Live region, focus ve action'lar

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `accessibility.live-region` | group | — | — | enum off, polite, assertive | `shorthand off \| polite \| assertive → politeness`. Değişimleri duyurmak (A5). |
| `accessibility.live-region.politeness` | leaf | `(off \| polite \| assertive)?` | `none` | enum off, polite, assertive | `polite` assistive teknoloji boşta olana kadar bekler; `assertive` araya girer. `none`: role'den türetilir: `alert` `assertive`, `status` ve `log` `polite`, diğer her role `off` verir. |
| `accessibility.live-region.atomic` | leaf | `boolean` | `false` | bool | Sadece değişen kısımlar yerine bütün bölgenin metnini duyurur. |
| `accessibility.focus` | readout | `boolean` | `false` | read | Assistive teknolojinin cursor'ı, örneğin VoiceOver cursor'ı, shell'in bildirdiğine göre thing'in üstündeyken true. Klavye focus'undan ayrıdır. |
| `accessibility.actions` | group | — | — | — | Assistive teknolojinin thing'e yapabildikleri. Shorthand'i yok. `assist` input'u bu event'leri node'un sahibi olan thing'e dispatch eder ([06-behavior](../06-behavior.md) §8). |
| `accessibility.actions.custom` | leaf | `list<{ name: text, label: text }>` | `[]` | list of record name: text; label: text | Assistive teknolojinin sunduğu ek adlandırılmış action'lar, bir list item'ında "Sil" gibi. `label` sesli okunur; birini seçmek `accessibility.actions.invoke` dispatch eder. |
| `accessibility.actions.activate` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation yes. builtins: thing focusable ise klavye focus'u ona, focus ring'i olmadan, taşınır; sonra `type: assistive` ile primary bir `interaction.pointer.press`, `release` ve `click`, merkezinde hit-test yapılmadan, tek task'ta dispatch edilir. Bir text input'ta sadece focus hareketi olur ve shell klavyeyi gösterir. |
| `accessibility.actions.focus` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation no. builtins: thing focusable ise klavye focus'u ona taşınır. |
| `accessibility.actions.increment` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation yes. builtins: thing focusable ise klavye focus'u ona taşınır; sonra thing'e `repeat: false` ile bir `ArrowRight` press ve release'i dispatch edilir, effective `semantics.orientation` yatay değilse `ArrowUp`. Hiçbir zaman aynalanmaz. |
| `accessibility.actions.decrement` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation yes. builtins: `increment`'teki gibi, `ArrowLeft` ya da `ArrowDown` ile. |
| `accessibility.actions.dismiss` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation no. builtins: odaktaki thing'e, hiçbir şey odakta değilse top layer'ın root'una bir `Escape` press ve release'i dispatch edilir. |
| `accessibility.actions.scroll-forward` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation no. builtins: bir scroller, birincil ekseninde `SCROLL_PAGE` kadar ileri kayar; animasyonsuz ve event'siz. |
| `accessibility.actions.scroll-backward` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation no. builtins: `scroll-forward`'daki gibi, geriye. |
| `accessibility.actions.scroll-into-view` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; activation no. builtins: thing bir focus hareketinin gösterdiği gibi gösterilir; klavye focus'u taşınmaz. |
| `accessibility.actions.invoke` | handler | `action \| list<action>` | — | actions | payload `{ name: text }`, seçilen `custom` action'ın `name`'i; bubbles no; builtins —; activation yes. |

### Okuma sırası ve semantics

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `accessibility.reading-order` | leaf | `number` | `0` | steps -1, 0, 1, 2, 3; token number | Assistive teknolojinin kardeşleri okuma sırası: artan, eşitlikte child sırası. Hiçbir zaman global değildir ([06-behavior](../06-behavior.md)). |
| `accessibility.semantics` | group | — | — | — | Semantics tree'nin yapısı. Shorthand'i yok. |
| `accessibility.semantics.hidden` | leaf | `boolean` | `false` | bool | `eff`: thing ve ancestor'ları üzerinden OR. Thing'i ve subtree'sini ağacın dışında bırakır. |
| `accessibility.semantics.merge` | leaf | `boolean` | `false` | bool | Thing'i ve subtree'sini tek bir node olarak sunar: adı children'ın adlarını birleştirir ve children'ın action'ları düşer. |
| `accessibility.semantics.modal` | leaf | `boolean` | `false` | bool | `eff`: bir overlay layer'ın root'unda her zaman true. Thing mounted ve görünürken dışındaki her şey assistive teknolojiden gizlenir; en son mount edilen modal kazanır. Focus'u tuzağa almak ayrıdır (`interaction.focus.focus-scope.trap`). |
| `accessibility.semantics.level` | leaf | `number?` | `none` | steps 1, 2, 3, 4, 5, 6; token number | `range integer ≥ 1`. Bir heading'in ya da tree item'ının düzeyi. `none`: bir heading düzey 2'dir; bir tree item'ının düzeyi tree item'ları arasındaki derinliğidir. |
| `accessibility.semantics.position` | leaf | `number?` | `none` | steps 1, 2, 3, 5, 10; token number | `range integer ≥ 1`. Item'ın kümesindeki konumu. `none`: set-item role'lü bir thing için (`article listitem menuitem menuitemcheckbox menuitemradio option radio row tab treeitem`), en yakın ancestor-or-self `each` kopyasının indeksi + 1. |
| `accessibility.semantics.set-size` | leaf | `number?` | `none` | steps 1, 2, 3, 5, 10; token number | `range integer ≥ 0`. Item'ın kümesinin boyu. `none`: o `each`'in eleman sayısı. Virtualized list'ler onu set eder. |
| `accessibility.semantics.orientation` | leaf | `(horizontal \| vertical)?` | `none` | enum horizontal, vertical | `none`: `slider` ve `separator` yatay, `scrollbar` dikeydir; diğer her role `layout.flow`'u izler: `horizontal` ve `wrap` için yatay, `vertical` için dikey, diğerlerinde dışarıda bırakılır. |
| `accessibility.semantics.shortcut` | leaf | `text?` | `none` | chord | `interaction.keyboard.shortcut` sözdiziminde, thing'le birlikte duyurulan bir chord. Tuşu işlemez. Bozuk bir literal D2108'dir. `none`: dışarıda bırakılır. |
| `accessibility.semantics.language` | leaf | `symbol?` | `none` | locales | `eff`: en yakın ancestor-or-self değeri, yoksa `responsive.preference.locale`. Subtree metninin, telaffuz için BCP 47 dili. |

### Relations

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `accessibility.relations` | group | — | — | — | Thing'ler arası bağlantılar (A6). Shorthand'i yok. Değerleri thing ya da `none` veren ifadeler olabilir: `$open ? @list : none`. |
| `accessibility.relations.controls` | leaf | `thing?` | `none` | things | Bu thing'in içeriğini ya da görünürlüğünü kontrol ettiği thing; bir tab'ın panelini kontrol etmesi gibi. |
| `accessibility.relations.labelled-by` | leaf | `thing?` | `none` | things | Accessible name'i bu thing'i adlandıran thing. |
| `accessibility.relations.described-by` | leaf | `thing?` | `none` | things | Metni bu thing'i açıklayan thing. |
| `accessibility.relations.owns` | leaf | `list<thing>` | `[]` | list of things | Kendi parent'larının altında değil, bu thing'in children'ı olarak ağaçta sunulan thing'ler. |
| `accessibility.relations.popup` | construct | — | — | — | realized by: `accessibility.state.has-popup` (popup'ın türü) ve `accessibility.relations.controls` (popup thing'i). |

### Kurallar

**A1. Semantics tree.**
- **Node'lar.** Bir thing, role'ü (yazılmış ya da türetilmiş) varsa, focusable ise ya da bir `accessibility.label`'ı varsa bir node'dur. Role'ü olmayan ve boş olmayan kendi `content.text.value`'su olan thing, o metinle adlandırılan bir static-text node'udur. Link run'ları node'dur ([02-appearance-content](02-appearance-content.md)). Diğer thing'ler child'larını parent'larına geçirir. `identity.role` hiçbir zaman bir etki yapmaz.
- **Dışarıda kalanlar:** effectively görünmeyen, unmount olmuş ya da exit oynayan thing'ler; `semantics.hidden` altındakiler; en son mount edilen `semantics.modal`'ın dışındakiler.
- **Sıra ve bounds.** Sibling'ler `reading-order`'a, eşitlikte child sırasına göre sıralanır ([06-behavior](../06-behavior.md)). Bounds viewport bounds'tur; cull edilmiş virtual item'lar için tahmindir.
- **Etkinleştirme.** Role'ü interactive olan (A7), focusable olan ya da bir `interaction.pointer.click` handler'ı olan node etkinleştirilebilir.
- **Presentational child'lar.** Role'ü `button checkbox radio switch tab option menuitem menuitemcheckbox menuitemradio img progressbar meter slider separator scrollbar` olan bir node, focusable descendant'ları dışında hiçbir descendant node içermez; descendant'larının metni onun adını besler.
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
| `system` | group | — | — | — | Domain: platformun sistem yetenekleri. Shorthand'i yok. Request'ler sadece `invoke` hedefidir (S1). |
| `system.clipboard` | group | — | — | — | Sistem clipboard'u. Yazmak `copy` action'ıdır; bir thing'e yapıştırmak `manipulation.clipboard.paste`'tir ([03-interaction-input](03-interaction-input.md)). |
| `system.clipboard.formats` | readout | `list<plain-text \| files \| payload>?` | `none` | read | `global`. Clipboard'un tuttuğu formatlar; içerik açığa çıkarmaz. `none`: platform izin istemi olmadan söyleyemez. Örnek: `existence.enabled: (self.system.clipboard.formats ?? [plain-text]) != []`. |
| `system.clipboard.read` | request | `() → { text: text?, files: list<file> }` | — | params — | `gesture`. Clipboard'un metnini ve dosyalarını okur. Package'ın özel payload'ını hiçbir zaman döndürmez. |
| `system.file` | group | — | — | — | Kullanıcının seçtiği, bıraktığı ya da yapıştırdığı dosyalar (S4). |
| `system.file.open` | request | `(multiple: boolean = false, accept: list<text> = []) → list<file>` | — | params multiple: bool; accept: list of text | `gesture`. Dosya seçiciyi açar. `accept` MIME type'ları (`"image/*"`) ya da uzantılar (`".pdf"`) tutar; `[]` her dosyayı kabul eder. Kapatılması `cancelled`'dır. |
| `system.file.save` | request | `(name: text, content: text?, url: text?) → none` | — | params name: text; content: text; url: text | `gesture`. Bir dosyayı kullanıcının seçtiği yere kaydeder. `content` (tasarımın ürettiği metin) ve `url`'den (shell'in indirdiği bir `https` URL'si) tam olarak birini alır; başka her durum başarısız olur (R7005). Handle'ın `progress`'i bir indirmeyi izler. Kapatılması `cancelled`'dır. |
| `system.camera` | group | — | — | — | Cihaz kamerası. |
| `system.camera.capture` | request | `(kind: photo \| video = photo) → file` | — | params kind: enum photo, video | `gesture`; `permission camera`. Platformun kamera ekranını açar ve çekilen fotoğrafı ya da videoyu döndürür. |
| `system.microphone` | group | — | — | — | Mikrofon. |
| `system.microphone.record` | request | `(max: duration = 300s) → file` | — | params max: token duration | `gesture`; `permission microphone`. Ses kaydeder. Kayıt sürerken handle `streaming`'dir ve `progress`'i geçen süre ÷ `max`'tır. Kayıt `max`'ta ya da `system.microphone.stop`'ta biter ve handle o zaman dosyayla başarılı olur; `cancel` onu atar. |
| `system.microphone.stop` | request | `(recording: handle<file>) → none` | — | params recording: kapsamdaki `handle<file>` değerleri | Bir kaydı bitirir, böylece handle'ı dosyayla başarılı olur. Kayıt yapmayan bir handle olduğu gibi bırakılır. |
| `system.notifications` | group | — | — | — | Yerel bildirimler. Uzak push bildirimleri language 1'in parçası değildir. |
| `system.notifications.show` | request | `(title: text, body: text?, at: time?) → none` | — | params title: text; body: text | `permission notifications`. Şimdi ya da `at`'te bir bildirim gösterir. İzin `prompt` iken istem sadece bir gesture chain içinde gösterilir; dışında handle `denied` ile başarısız olur. Handle, kullanıcı bildirimi aktive edene kadar `pending` kalır; aktivasyon app'i öne getirir ve başarılı olur; `cancel` bildirimi kaldırır. |
| `system.haptics` | group | — | — | — | Dokunsal geri bildirim. |
| `system.haptics.play` | request | `(pattern: selection \| light \| medium \| heavy \| success \| warning \| error = light) → none` | — | params pattern: enum selection, light, medium, heavy, success, warning, error | Bir haptic deseni oynatır. Haptic'i olmayan bir platformda etkisiz olarak başarılı olur. |
| `system.share` | group | — | — | — | Platformun paylaşım sayfası. |
| `system.share.open` | request | `(text: text?, url: text?, files: list<file> = [], title: text?) → none` | — | params text: text; url: text; title: text | `gesture`. Paylaşım sayfasını `text`, `url` ve `files`'tan en az biriyle açar; hiçbiri yoksa başarısız olur (R7005). Handle bir şey paylaşıldığında başarılı olur, sayfa kapatılınca `cancelled` olur. |
| `system.drag-and-drop` | construct | — | — | — | realized by: `manipulation.draggable`, `manipulation.droppable` ve `manipulation.payload` ([03-interaction-input](03-interaction-input.md)). Evrensel ([06-behavior](../06-behavior.md) §9): başka bir app'ten bırakma `manipulation.droppable.drop` payload'ında `files` ve `text` verir, ve payload'ı text ya da dosya olan draggable bir thing başka app'lere bırakılabilir. |
| `system.window` | group | — | — | — | App'in penceresi. |
| `system.window.title` | leaf | `text?` | `none` | text | Bu screen en üstteki destination iken pencerenin ya da tarayıcı sekmesinin başlığı. Sadece bir screen root'unda (D3401). `none`: shell'in default'u, app'in adı. |
| `system.window.focused` | readout | `boolean` | `true` | read | `global`. Pencere system focus'undayken true. Kaybı capture'ları, basılı tuşları ve modifier'ları sıfırlar ([06-behavior](../06-behavior.md) §5.11). |
| `system.window.fullscreen` | readout | `boolean` | `false` | read | `global`. Pencere tam ekranken true. |
| `system.window.set-fullscreen` | request | `(value: boolean) → none` | — | params value: bool | `gesture`. Tam ekrana girer ya da çıkar. Pencere tam ekranı olmayan bir platformda etkisiz olarak başarılı olur. |
| `system.permissions` | group | — | — | — | Her iznin durumu, bir `Permission`: `granted`, `denied`, `prompt` (henüz sorulmadı) ya da `unsupported`. |
| `system.permissions.camera` | readout | `Permission` | `prompt` | read | `global`. Kamera izni. |
| `system.permissions.microphone` | readout | `Permission` | `prompt` | read | `global`. Mikrofon izni. |
| `system.permissions.notifications` | readout | `Permission` | `prompt` | read | `global`. Bildirim izni. |
| `system.permissions.request` | request | `(kind: camera \| microphone \| notifications) → Permission` | — | params kind: enum camera, microphone, notifications | `gesture`. Durum `prompt` iken platformun istemini gösterir; değilse hemen şu anki durumla başarılı olur. |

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

**S4. Dosyalar.** Bir `file` değerinin alanları `name`, `type` (MIME type), `size` (byte) ve `image`'dir ([05-expressions-types-functions](../05-expressions-types-functions.md)). `file` değerleri salt okunurdur ve package çalıştığı sürece geçerlidir. Package kullanıcının seçmediği, bırakmadığı ya da yapıştırmadığı hiçbir dosyayı okuyamaz.

**S5. Global readout'lar.** `system.window.*`, `system.permissions.*` ve `system.clipboard.formats` shell'in ortam mesajlarıyla değişir. Olayları yoktur; değişimleri `logic.when` ile izlenir: `logic.when(not self.system.window.focused): set $menu = none`.

**S6. Gömülü package'lar.** `structure.package` ile çalışan bir package'ın request'leri `structure.package.system`'a göre çalışır (T2).

---

## 22 LIFECYCLE

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `lifecycle` | group | — | — | — | Domain: thing'in varoluş event'leri. Shorthand'i yok. Kural L1. |
| `lifecycle.create` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. Thing yaratıldığında bir kez: parameter'ları, state'leri, data source'ları ve property'leri vardır, children'ı henüz yaratılmamıştır. Parent'lar children'dan önce çalışır. |
| `lifecycle.mount` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. Thing ve bütün subtree'si yaratıldıktan sonra bir kez. Children parent'lardan önce çalışır. |
| `lifecycle.appear` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. Thing'in ekrana geldiği bir layout'tan sonra: mounted'dır, effectively görünürdür, örtülmüş bir destination'da değildir ve clip edilmiş bounds'u pencereyle pozitif bir alanda kesişir; opacity önemli değildir. |
| `lifecycle.disappear` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. Görünmüş bir thing ekranda olmayı bıraktığında: ekrandayken unmount olursa `destroy`'dan hemen önce, gizlenirse exit'inin başladığı task'ta (M4). |
| `lifecycle.update` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. Thing'in border-box boyutunu ya da parent'ının space'indeki konumunu değiştiren bir layout'tan sonra; ilk layout'tan sonra hiç, frame başına en çok bir kez. Yeni geometri `self.geometry.space.bounds(…)` ile okunur. |
| `lifecycle.suspend` | handler | `action \| list<action>` | — | key `end`; actions | arguments `(phase: start \| end = start)`; payload none; bubbles no; builtins —; activation inherit. App arka plana geçtiğinde ya da penceresi gizlendiğinde `start`, geri geldiğinde `end`; key'i eşleşen her mounted thing'e tree pre-order'ıyla yayınlanır. Suspend sürerken timer'lar programlarını korur ve kaçırılan tick'ler tekrar oynatılmaz. |
| `lifecycle.destroy` | handler | `action \| list<action>` | — | actions | payload none; bubbles no; builtins —; activation inherit. Thing ağaçtan ayrıldığında: `existence.mounted`'ı false olur, `each` elemanı gider, parent'ı destroy edilir ya da layer'ı kapanır. Children parent'lardan önce çalışır; thing'in timer'ları durduktan, data source'ları iptal edildikten ve handle subscription'ları ayrıldıktan sonra. Aynı pass'te destroy edilen thing'lerin state'lerine yazmalar atılır; diğer yazmalar ve etkiler uygulanır ve `emit` mounted kalan ancestor'lara ulaşır. Sonra bir ghost üzerinde bir exit oynar (M4). |

### Kurallar

**L1. Lifecycle event'leri.**
- Bubble etmezler ve capture phase'leri yoktur: `events.capture.lifecycle.*` D3703'tür. `events.listen.x.lifecycle.*` listener'ları x'in event'ini x'in kendi key'lerinden hemen sonra alır.
- Değerlerinde `stop` D3701, `prevent` D3702'dir; `event` okumak D2309'dur.
- Çalıştıkları task'ın gesture chain'ine aittirler. Bir input'un mount ya da unmount ettiği thing'in `create`, `mount`, unmount sırasındaki `disappear` ve `destroy` handler'ları o input'un chain'indedir. Layout task'larında çalışan `appear`, `update` ve `disappear` ile ortam task'ında çalışan `suspend` bir chain'de değildir.
- `lifecycle.suspend(start)` yazmak D3706 uyarısıdır; editor `lifecycle.suspend` yazar.
- Bir instance root'unda template layer'ının key'i önce, instance layer'ınınki sonra çalışır ([03-things](../03-things.md) §5).
- Mount ve unmount adımları, sıraları ve zamanlamaları [07-runtime](../07-runtime.md)'dedir.

---

## 23 STRUCTURE

Bu satırların kuralları [03-things](../03-things.md)'tedir: template ve instance (§2, §3), parameter ve argument (§4), handler birleşimi (§5), `structure.example` (§6), slot'lar (§7), `structure.each` (§8), `structure.spread` (§9), recursion (§10) ve property önceliği (§11). STRUCTURE 23. alan olduğu için bu satırlar diğer bütün property satırlarından sonra, bu tablonun sırasıyla yazılır.

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `structure` | group | — | — | — | Domain: yeniden kullanım, tekrar ve gömme. Shorthand'i yok. |
| `structure.children` | construct | — | — | — | syntax: gövdenin `thing` satırları, kaynak sırasıyla, fill thing'ler dahil; `read: list<thing>`: mounted children sırasıyla, `each` kopyaları açılmış. Bir placeholder'ın list'i fill thing'lerini içerir. `.$x` bu değerler üzerinden hiç okunmaz. |
| `structure.slot` | group | — | — | enum default; symbols `structure.slot.placeholder` | `shorthand symbol? → placeholder`; `static`. Aynı thing'de `structure.slot.placeholder` ile D2103. |
| `structure.slot.placeholder` | leaf | `symbol?` | `none` | enum default; symbols `structure.slot.placeholder` | `static`. Bir template dosyasında bir placeholder'ı işaretler; kendi children'ı fallback'tir. Template dosyası dışında, ya da bir template'te bir ad iki kez: D3301. Bir instance root'unda: D3307. Template içindeki bir `structure.each`'in üstünde ya da altında: D3308. |
| `structure.slot.fill` | leaf | `symbol?` | `none` | slots | `static`. Bir fill thing'in doldurduğu slot; `none` `default`'u doldurur. `default` yazmak: D3309. Doğrudan bir instance gövdesinde yazılmamış bir thing'de, template'in placeholder'ı olmayan bir ad, ya da template'in `default` placeholder'ı yokken işaretsiz bir fill: D3003. |
| `structure.template` | leaf | `boolean` | `false` | bool (sadece bir `templates/` root'unda sunulur) | `static`. `true`: thing bir template'tir, bildirildiği yerde hiç mount edilmez. Her `templates/` root'unda vardır, başka hiçbir thing'de yoktur (D3013). |
| `structure.parameters` | declaration | `declarations` | — | entries | `syntax: $n: T [= c]`. Bir template ya da screen root'unun input'ları. Bir instance'ta D3008; başka herhangi bir thing'de D3015. Eksik bir type, sabit olmayan bir default, ya da optional bir parameter'da default: D3010. `bind` sadece bir type'ın başında (D0118), hiçbir zaman bir screen'de değil (D3011). |
| `structure.example` | leaf | `map<any>` | `{}` | record: root'un her parameter'ı için bir alan, her biri type'ının sabit seçeneklerinden ve sabit çağrılardan ([00-model](00-model.md) §15.5) | `static`; `no-read`. Checker onu [03-things](../03-things.md) §6 madde 3'ün parameter başına record'u olarak tipler; `map<any>` sadece saklanan biçimdir. Alanlar sabittir ([05-expressions-types-functions](../05-expressions-types-functions.md) §5.9): literal'i olmayan bir değer sabit argument'lı saf bir çağrıyla yazılır, `time("2026-01-01T00:00:00Z")` gibi. Bir template ya da screen root'unun editor'deki tek başına çizimi için sabit argument'lar; slot'lar fallback'lerini gösterir. Runtime etkisi yoktur ve `self.` ile okunamaz (D2104). Template ya da screen root'unda değilse: D3801. Parameter adlandırmayan bir alan: D2401; uymayan bir değer: D2406. |
| `structure.instance` | leaf | `symbol?` | `none` | templates | `static`. Buraya yerleştirilen template: `NAME`, ya da `qualified` bir değer olarak saklanan `alias::NAME`; check zamanında çözülür. `structure.template: true` olan bir thing'i adlandırmalıdır ve hiçbir zaman bir dosya root'unda durmaz (D3014). Sadece onu taşıyan thing argument satırları alır (D3009). `set(structure.instance, T)` T'nin required parameter'ları için argument satırlarını da yazar, değerlerini T'nin `structure.example`'ından ya da zero value'dan alarak; `bind` argument'ları ve ne alanı ne zero value'su olan parameter'larınkiler değer kurmayla kurulur. Required parameter'lı bir template de, bu argument'lar tamamlanabildiğinde ve sonuç yeni bir hata taşımıyorsa, seçenektir ([03-things](../03-things.md) §4.2 madde 9, [00-model](00-model.md) §15.1, [08-document-editor](../08-document-editor.md) §8.3 madde 8). |
| `structure.each` | construct | `repeat` | — | repeat | syntax: `structure.each: source [as $x[, $i]] [key e]`, property satırı olarak yazılan tek construct; bir `repeat` değeri olarak saklanır. Eleman başına bir kopya. `as` yazılmazsa alias'lar `$item` ve `$index`'tir; `as $item[, $index]` buna eşdeğerdir, başka bir `as` sadece yazdığı adları tanımlar. Alias'lar thing'in her property değerinde, `existence.mounted` dahil, ve descendant'larında görünür ([03-things](../03-things.md) §8.2). Symbol'lerden oluşan bir list literal'i source'unun type'ı member'larının union'ının list'idir: `structure.each: [sm, md, lg]`'de `$item` `sm \| md \| lg`'dir ve onun üzerindeki kapsayıcı bir `match` `_` istemez ([05-expressions-types-functions](../05-expressions-types-functions.md) §5.1). Elemanların default key'i yokken `key` yoksa, ya da bir dosya root'unda: D3302. Default key'e eşit açık bir key: D3304. |
| `structure.spread` | leaf | `map<any>` | `{}` | map; key'ler: leaf, mode-group, alias ve shorthand-group path'leri | Tam path'e göre key'lenmiş değerler, aynı layer'ın açık satırlarının altında uygulanır. Literal bir map'te static bir leaf key'i D2110'dur; bilinmeyen bir key, başka bir class'ın key'i, `existence.mounted`, başka herhangi bir `structure.*` key'i ya da uymayan bir değer D2106'dır; bir leaf için eşit kapsamlı iki key D2103'tür. Runtime'da kurulan bir map böyle girişleri atlar (R7015) ve eşit kapsamlı iki key'den sonraki kazanır (R7016). |
| `structure.recursion` | construct | — | — | — | realized by: kendi gövdesine `structure.instance` ile kendini yerleştiren bir template. Her döngü, bir `structure.each` olan ya da onun altında duran, veya literal olmayan bir `existence.mounted`'ı olan bir instance'tan geçer (D3303). Engine'in recursion derinliğinin ötesinde instance mount edilmez (R7204). |
| `structure.package` | group | — | — | text | `shorthand (Package \| text)? → source`; `activators: source`. Seçenekleri `structure.package.source`'unkilerdir. Thing'in kutusunda başka bir package'ı yalıtılmış bir sub-engine olarak çalıştırır (T2). Children'ı, `content.*`'ı, `structure.instance`'ı ya da slot placeholder'ı olan bir thing'de değil (D3406). Gömme derinliği EMBED_DEPTH'i aşamaz (R7213, [07-runtime](../07-runtime.md) §16); yüklenemeyen bir package hiçbir şey göstermez (R7402). |
| `structure.package.source` | leaf | `(Package \| text)?` | `none` | text | Çalıştırılacak package: bir belge değeri (editor'ün önizlemesinin verdiği gibi) ya da literal bir `"owner/name@x.y.z"` (D3404); publish'te `embedded/`'a vendor edilir ([02-package](../02-package.md)) ve `::` ile hiç ulaşılmaz. Bir belge source'u check hataları olsa da çalışır. `text` seçeneklerinde package'ta zaten gömülü `"owner/name@x.y.z"` text'leri önce gelir. |
| `structure.package.entry` | leaf | `text?` | `none` | text | Başlatılacak screen ya da template; literal bir source'un screen ve template adları text olarak yazılır. `none`: source'un manifest `entry`'si; sadece bir app için geçerli. Bir library source'u bir template entry'si ister. Source'u için geçerli olmayan bir entry: D3405. Bir template entry'si kendi `structure.example`'ını alır, `parameters` onu ezer. |
| `structure.package.parameters` | leaf | `map<any>` | `{}` | record: entry'nin parameter'ları, her biri type'ının seçeneklerinden | Entry'nin `structure.parameters`'ı için argument'lar. |
| `structure.package.environment` | leaf | `Environment` | `{}` | record: `Environment` alanları, her biri type'ının seçeneklerinden | Kısmi bir ortam: set edilen bir alan package içinde host'un değerini ezer, diğer her alan host'u izler ve viewport thing'in content box'ıdır. İşaret cihazı yoksa `pointer: no-pointer`'dır. |
| `structure.package.modes` | leaf | `map<symbol>` | `{}` | modes (source'un axis'leri) | Gömülü root'ta uygulanan mode'lar. Host'un mode'ları package'a hiç geçmez. |
| `structure.package.data` | leaf | `map<any>` | `{}` | map; key'ler: source'un data üyeleri | Contract data üyeleri için, üye adına göre değerler. Sample'ları ezerler. |
| `structure.package.statuses` | leaf | `map<symbol>` | `{}` | map; key'ler: source'un contract üyeleri; değerler: üyenin kind'ının status'leri | Üye adına göre zorlanmış status'ler, `{ messages: loading, sendMessage: error }` gibi. Zorlanmış bir `error` sample'ın `error`'unu kullanır. |
| `structure.package.system` | leaf | `allow \| deny` | `deny` | enum allow, deny | Package'ın sistem request'lerinin, `copy`'nin, `open url`'in ve clipboard okumalarının nasıl çalıştığı: `deny` onları `denied` hata türüyle başarısız kılar ya da hiçbir şey yapmaz (R7102); `allow` onları host'un gesture chain'i içinde host'un shell'ine gönderir. |
| `structure.package.diagnostics` | readout | `list<Diagnostic>` | `[]` | read | Package'ın check ve runtime diagnostic'leri. |
| `structure.package.invoked` | handler | `action \| list<action>` | — | actions | payload `{ member: text, arguments: map<any> }`; bubbles yes; builtins —; activation no. Package bir contract action'ı invoke ettiğinde, sample cevapladıktan sonra tetiklenir. |
| `structure.package.requested` | handler | `action \| list<action>` | — | actions | payload `{ request: path, arguments: map<any> }`; bubbles yes; builtins —; activation inherit. Package bir sistem request'i, `copy`, `open url` ya da bir clipboard okuması yaptığında, `system` ne derse desin, ve stack'inin dibinde `navigate back` çalıştırdığında (`request: navigation.back`) tetiklenir. |

### Kurallar

**T1. Sıra.** Canonical sıradaki yerleri bu tablonun sırasıdır: `structure.slot` (ya da `.placeholder`), `.fill`, `template`, `parameters`, `example`, `instance`, `each`, `spread`, `package` ve alt satırları. Argument satırları gövdenin başında, child thing'ler bütün property satırlarından sonra kalır ([08-document-editor](../08-document-editor.md)).

**T2. `structure.package`.** Gömülü package'ın contract'ına sadece sample'lar, `data` ve `statuses` cevap verir; persistence host thing'in bellek içi deposunu, clock host'unkini kullanır ve `uid` tohumu host'tan türetilir. Host onu sadece `diagnostics` ve iki event'i ile okur. Input ve focus sınırı geçer: pencerenin tek bir focus'u vardır, focus içerideyken host thing `focus-within` okur ve bubble eden input stop edilmezse host'ta devam eder. Kaynak değişince package yeniden compile edilir. Bu kuralların hepsi [08-document-editor](../08-document-editor.md)'dedir.

---

## Kontroller

Kodların tanımı [10-diagnostics](../10-diagnostics.md)'tedir. Bu alanlarda şu durumlarda raporlanırlar. Template, instance, parameter, slot, `structure.each`, recursion ve `structure.example` kodları (D0118, D3001, D3003, D3008–D3015, D3301–D3309, D3801, D3804 ve `structure.example`'ın D2401, D2406 durumları) [03-things](../03-things.md)'tedir.

| Kod | 18–23 alanlarında |
|---|---|
| D2101 | Shorthand'i olmayan bir group'a herhangi bir değer (`motion`, `motion.transition` ve onun `enter` ve `exit`'i, `motion.animation`, her `responsive`, `system` ve `lifecycle` group'u, `live-region` dışındaki her `accessibility` group'u, `structure`); `motion.spring`, `accessibility.live-region`, `structure.slot` ya da `structure.package`'a bir record literal'i ya da record type'lı bir değer. |
| D2102 | Bilinmeyen bir path, `motion.transition.enter.from.opacity` gibi, ya da bilinmeyen bir request path'i. |
| D2103 | Bir thing'de `structure.slot` ve `structure.slot.placeholder`; literal bir `structure.spread`'de bir leaf için eşit kapsamlı iki key. |
| D2104 | Bir readout'a, bir alternative'e, bir request'e ya da bir construct'a (`motion.duration`, `motion.delay`, `motion.easing`, `motion.repeat`, `responsive.conditional`, `accessibility.relations.popup`, `system.drag-and-drop`, `structure.children`, `structure.recursion`) satır; satır gerçekleyen path'leri adlandırıyorsa onlara fix-it ile; bir group'un ya da `structure.example`'ın `self.` ile okunması. |
| D2105 | `motion.transition.enter`, `motion.transition.exit`, `motion.animation` ya da `structure.package`'ın, kanıtlanabilir biçimde aktif değilken configuration'ı; literal bir `motion.timeline: progress` altında `motion.animation.duration`, `.delay`, `.repeat`, `.alternate` ya da `.play`; literal bir `clock` altında `motion.timeline.progress.value`. Değeri default'una eşit bir sabit olan satır hiçbir zaman D2105 değildir ([00-model](00-model.md) §6.2 madde 6). |
| D2106 | Path-map key'i ya da `motion.transition.properties` girdisi olarak 18–23 alanlarının herhangi bir leaf'i; uygulanmayan literal bir `structure.spread` girdisi. |
| D2108 | Bir satırın aralığı dışında bir literal (negatif bir süre, 0'ın altında bir `motion.animation.repeat`, 0..0.95 dışında bir `motion.spring.bounce`, 0..1 dışında bir `motion.timeline.progress.value` ya da keyframe `at`'i, 0..1 dışında bir easing `x1` ya da `x2`'si, 1'in altında bir `semantics.level` ya da `semantics.position`); `at` sırasında olmayan literal keyframe'ler; `accessibility.semantics.shortcut`'ta bozuk bir chord. |
| D2110 | Sabit olmayan bir değerle ya da `structure.spread`'den gelen bir static leaf (`structure.slot`, `.placeholder`, `.fill`, `structure.template`, `structure.example`, `structure.instance`). |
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
| R7402 | Gömülü bir package yüklenemedi. |
