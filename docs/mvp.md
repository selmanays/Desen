# MVP: Playground

Son güncelleme: 2026-09-26

İlk MVP, tamamen Desen diliyle yazılmış bir playground'dur: bir infinite canvas, iki tool, bir properties panel'i ve bir pages panel'i. Amaç gerçek bir ürün tasarlamak değil, mimarinin uçtan uca çalıştığını görmek:
- thing'lerin sadece property'lerle her şeye dönüşebildiğini,
- engine'in bunu çalıştırdığını,
- arayüzün kendisinin de thing'lerden oluştuğunu.

UX'e odaklanılmaz; önce çalıştığı görülür, UX sonra iyileştirilir.

## Ekran

```
┌──────────┬──────────────────────────────────┬────────────────┐
│ Pages    │                                  │ Properties     │
│ Page 1   │                                  │ path   [value] │
│ Page 2   │         infinite canvas          │ path   [value] │
│ + Page   │                                  │ path   [value] │
├──────────┤                                  │ …              │
│ Layers   │                                  │                │
│ thing-1  │        ┌──────────────┐          │                │
│  thing-2 │        │ Add   Select │          │                │
│          │        └──────────────┘          │                │
└──────────┴──────────────────────────────────┴────────────────┘
```

## Kurallar

**Genel**
- Her şey Desen diliyle yazılır. Toolbar, paneller ve input'lar dahil tüm arayüz thing'lerden oluşur.
- Uygulamanın tanımladığı hiçbir keyboard shortcut yoktur; her işlem pointer ile yapılır. Input'lardaki yerleşik davranışlar shortcut sayılmaz: metin yazmak, IME, Tab ile focus değiştirmek ve platformun scroll ve zoom gesture'ları.
- Modal, dialog, ayrı pencere, toggle ve dropdown yoktur. Değerler sadece text input'la girilir.
- Tasarımcının Desen dilini görmemesi ilkesi geçerlidir. MVP'de değerlerin Desen yazımıyla girilmesi geçicidir; tasarımcı dostu arayüz sonra gelecek.
- Backend yoktur, contract boştur. Tasarım cihazda saklanır (`state.persistence`).

**Canvas**
- Sonsuzdur ve aktif page'in thing'lerini çizer.
- Trackpad'de pan iki parmakla, zoom pinch ile yapılır.
- Mouse'ta wheel dikey, shift+wheel yatay pan yapar; ctrl+wheel zoom yapar. Bunlar platformun standart gesture'larıdır. Web'de trackpad pinch'i de tarayıcıdan ctrl+wheel olarak gelir.
- Canvas düzenleme modunda çizer: thing'ler property'lerine göre görünür ama canlı çalışmaz. Örneğin `input.*` property'leri verilmiş bir thing input gibi görünür, ama tıklamak onu seçer, içine yazmaz.
- Tasarımın property'leri editor'ün kendi arayüzünü etkileyemez. Örneğin canvas'taki bir thing'e `geometry.position: fixed`, `interaction.focus.autofocus` ya da `system.window` verilirse editor'ün paneli kapanmaz, focus çalınmaz, pencere başlığı değişmez.

**Toolbar**
- Canvas'ın orta altında durur ve sadece iki tool içerir: **Add** ve **Select**. Tool'a tıklayarak geçilir.

**Add**
- Canvas'ta bir yere tıklanınca oraya yeni doğmuş bir thing bırakır. Bu thing'in hiçbir property'si yoktur, sadece thing'dir.
- Boş alana tıklanırsa yeni thing page'in child'ı olur. Bir thing'in üstüne tıklanırsa onun child'ı olur. Things (children'ı olan thing'ler) böyle oluşur.
- Yeni thing hemen seçilir ve tool Select'e döner.
- Doğum noktasını editor tutar. Thing ilk property'sini aldığında doğum noktası `geometry.position.x` ve `.y` olarak yazılır. Böylece görünür olduğunda doğduğu yerde durur.
- Page'ler serbest yerleşimli birer tahtadır, yani page'in child'ları tıklanan yerde durur. Bir thing'in içine eklenen child ise o thing'in layout'una uyar; `geometry.position` sadece parent'ın layout'u serbestse yazılır.

**Seçim işareti**
- Seçili thing'in etrafında editor bir seçim çerçevesi çizer. Bu çerçeve thing'in kendisi değil, editor'ün overlay'indeki başka bir thing'dir.
- Seçili thing'in henüz boyutu yoksa (örneğin yeni doğmuş, property'siz bir thing), bulunduğu noktada küçük bir kare çizilir.

**Yaşam kuralı**
- Yeni doğmuş thing seçili kaldığı sürece yaşar.
- Seçim ondan ayrıldığında hiç property'si ve child'ı yoksa yok olur. Böylece canvas'ta görünmeyen boş thing'ler birikmez.
- Kural her thing için geçerlidir. Bir thing'in bütün property'leri silinip seçim bırakılırsa o thing de yok olur; MVP'de silmenin tek yolu budur.
- Bir input'u boşaltmak ya da içine `none` yazmak o property'yi siler.
- Page'ler de thing'dir ve aynı kurala uyar: boş bir page seçimden çıkınca yok olur. Son kalan page silinmez. Açık olan page yok olursa listede bir önceki page açılır.
- İlk açılışta bir boş page vardır. Uygulama, yeni doğmuş bir thing seçiliyken kapanırsa bir sonraki açılışta o boş thing temizlenir.

**Select**
- Bir thing'e tıklamak onu seçer, boş alana tıklamak seçimi kaldırır. MVP'de tek seçim vardır.
- Sürükleyerek taşıma, boyutlandırma ve marquee yoktur. Konum ve boyut properties panel'inden girilir.

**Properties panel (sağ)**
- Sadece bir thing seçiliyken görünür.
- `data.schema`'da değer atanabilen her property'yi ontology sırasıyla listeler. Her satır property'nin tam path'ini ve bir text input'u gösterir. Liste uzundur ve kaydırılır.
- Input, property'nin mevcut değerini canonical Desen metni olarak gösterir. Property atanmamışsa input boştur.
- Görünüm, davranış ve state aynı satır biçimini kullanır, çünkü dilde bir thing'in her şeyi bir property satırıdır:

  ```
  manipulation.draggable           [true]
  appearance.fill.color            [#0D99FF]
  content.text.value               ["Hello"]
  interaction.pointer.click        [toggle $open]
  state.local                      [{ $count: number = 0 }]
  ```
- Metin değerleri tırnak içinde yazılır (`"Hello"`). Tırnaksız `Hello` bir symbol olarak okunur.
- Girilen metin Desen diliyle parse edilir ve property'nin type'ına göre kontrol edilir:
  - geçerliyse property atanır ve canvas hemen güncellenir,
  - boşsa ya da `none` ise property silinir,
  - geçersizse satırın altında hata metni görünür, değer atanmaz.
- `structure.template`, `structure.instance`, `structure.each` ve `structure.spread` satırları salt okunurdur. Template dosyaları ve package kuralları gerektirirler; playground'daki bir page'de anlam taşımazlar.
- Panel `data.schema`'dan üretildiği için ontology'ye eklenen her yeni capability panelde kendiliğinden görünür.

**Pages panel (sol)**
- Sol üstte "Pages" başlığı altında page'ler listelenir, altında bir "+ Page" satırı vardır.
- "+ Page" yeni ve boş bir page doğurur ve onu açar.
- Bir page'e tıklamak onu canvas'ta açar ve seçer. Seçili page'in property'leri sağ panelde düzenlenir. Listede page'in `identity.name`'i görünür; atanmamışsa "Page 1", "Page 2" gibi sırası görünür.

**Layers panel (sol, Pages'in altında)**
- Açık page'in thing'lerini katmanlı bir ağaç olarak gösterir: her thing bir satırdır, child'ları bir kademe içeride durur.
- Bir satıra tıklamak o thing'i seçer. Canvas'ta görünmeyen thing'ler de (boyutu olmayan, gizlenmiş, canvas'ın dışında kalan ya da başka bir thing'in altında kalan) buradan seçilebilir. Böylece hiçbir thing ulaşılamaz hale gelmez; property'leri silinip yok edilebilir.
- Satırda thing'in `identity.name`'i görünür; atanmamışsa "thing-1", "thing-2" gibi sırası görünür.

## Desen diliyle yapısı

```
playground.desen/
  package.dsn
  types.dsn                     Document, Node
  screens/playground.dsn        canvas, toolbar, left panel, right panel
  templates/node-view.dsn       draws one thing of the design from data (spread + recursion)
  templates/tool-button.dsn     Add and Select in the toolbar
  templates/page-item.dsn       one row of the Pages list
  templates/property-row.dsn    one row of the right panel: path + text input
```

- Kullanıcının tasarımı `$document` state'inde bir data ağacı olarak durur: page'ler ve onların thing'leri. Property'lerin anahtarları tam ontology path'leridir, yani package biçimiyle aynıdır.
- Canvas bu ağacı `node-view` template'iyle çizer ([canvas sample](samples/canvas.md)'daki gibi).
- Sağ panel `data.schema`'yı `structure.each` ile gezip her property için bir `property-row` üretir.
- Contract ve `bindings.json` yoktur.

## Neyi kanıtlar

- Dil, checker, headless runtime, layout, text input, CPU renderer ve bir shell'in birlikte çalıştığını.
- Bir thing'in sadece property'lerle her şeye dönüşebildiğini.
- Editor'ün Desen'le yazılabileceğini. Playground, Desen Editor'ün ilk ve en küçük halidir.
- Panelin `data.schema`'dan kendini kurduğunu, yani ontology büyüdükçe editor'ün kendiliğinden büyüdüğünü.

## MVP dışı

- UX iyileştirmeleri: toggle, dropdown, renk seçici.
- Sürükleyerek taşıma ve boyutlandırma, marquee, çoklu seçim.
- Undo ve redo.
- Template, instance, publish ve backend.
- Tasarımı canlı çalıştırma (preview). Bir sonraki MVP'nin konusu; bu MVP'nin önceliği statik tasarımı kanıtlamak. Davranış satırları yazılıp saklanır ama çalışmaz; duruma bağlı değerler (`self.interaction.pointer.hovered ? … : …` gibi) canvas'ta hesaplanmaz.

## Ortam

İlk shell web'dir. Web'de çalıştığı onaylanınca macOS shell'ine geçilir; ondan sonra testler tüm ortamlarda paralel çalışır.

## Karar bekleyenler

1. **Değer ne zaman atanır.** Input'tan çıkınca atanırsa iki sorun çıkar:
   - Enter tek satırlık input'ta hiçbir şey yapmaz, çünkü shortcut yok. Yazılan değer ancak başka bir yere tıklayınca atanır.
   - Seçim değişirken yaşam kuralıyla sıralama sorunu çıkar; yazılan değer kaybolabilir ya da yanlış thing'e gidebilir.

   Öneri: değer yazıldıkça atansın. Her değişiklikte metin parse edilir. Geçerliyse hemen uygulanır ve canvas yazarken güncellenir. Geçersizse hata görünür ve son geçerli değer kalır.

## Engine önkoşulları

- `data.schema` eksiksiz olmalı; panel ondan üretiliyor.
- Desen'in function library'si şunları içermeli: bir değerin metnini parse etmek, bir değeri canonical metne çevirmek ve bir değeri bir property'nin type'ına göre kontrol etmek.
- `uid()` her açılışta farklı bir başlangıç değeri almalı; yoksa yeni thing'ler kayıtlı thing'lerle aynı kimliği alabilir.
- Cihazda saklama 1 MB'ı aşarsa kayıt sessizce başarısız olmamalı.
- Sağ panelde yüzlerce satır var. Seçim her değiştiğinde bunların hepsinin yeniden kurulması performans açısından ölçülmeli.
- Sıfır dependency ile text input (caret, selection, IME) yazmak MVP'nin en büyük mühendislik parçası.
