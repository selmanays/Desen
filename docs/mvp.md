# MVP: Playground

Son güncelleme: 2026-09-27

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
- Uygulamanın tanımladığı hiçbir keyboard shortcut yoktur; her işlem pointer ile yapılır. Engine'in evrensel davranışları shortcut sayılmaz: metin yazmak, IME, Enter ile onaylamak, Tab ile focus değiştirmek, input içinde kopyala, yapıştır ve tümünü seç, platformun scroll ve zoom gesture'ları ([decisions.md](decisions.md) #15).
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
- Doğum noktasını editor tutar. Thing ilk property'sini aldığında doğum noktası tam piksele yuvarlanıp `geometry.position.x` ve `.y` olarak yazılır. Böylece görünür olduğunda doğduğu yerde durur.
- Page'ler, kendilerine `layout.flow` verilmedikçe serbest yerleşimli birer tahtadır, yani page'in child'ları tıklanan yerde durur. Bir thing'in içine eklenen child ise o thing'in layout'una uyar; `geometry.position` sadece parent'ın layout'u serbestse yazılır. Serbest olmayan bir layout'ta `x` ve `y` sadece görsel bir kaydırma olurdu ([language/schema/01](language/schema/01-geometry-layout.md) G3).

**Seçim işareti**
- Seçili thing'in etrafında editor bir seçim çerçevesi çizer. Bu çerçeve thing'in kendisi değil, editor'ün overlay'indeki başka bir thing'dir.
- Seçili thing'in henüz boyutu yoksa (örneğin yeni doğmuş, property'siz bir thing), bulunduğu noktada küçük bir kare çizilir.
- Açık page'in root'u canvas'ın kendisidir: seçilince küçük kare çizilmez, kendi boyutu verilmişse (örneğin bir telefon ekranı) çerçevesi çizilir.

**Yaşam kuralı**
- Yeni doğmuş thing seçili kaldığı sürece yaşar.
- Seçim ondan ayrıldığında hiç property'si ve child'ı yoksa yok olur. Böylece canvas'ta görünmeyen boş thing'ler birikmez.
- Kural her thing için geçerlidir. Bir thing'in bütün property'leri silinip seçim bırakılırsa o thing de yok olur; MVP'de silmenin tek yolu budur.
- Bir input'u boşaltmak ya da içine `none` yazmak o property'yi siler.
- Page'ler bu kurala uymaz. Page canvas'taki bir thing değil, projenin bir birimidir ([language/08](language/08-document-editor.md) §8.2); boş bir page de kalır ve sadece Pages panelinden silinir.
- İlk açılışta "Page 1" adlı boş bir page vardır. Uygulama, yeni doğmuş bir thing seçiliyken kapanırsa bir sonraki açılışta o boş thing temizlenir.

**Select**
- Bir thing'e tıklamak onu seçer, boş alana tıklamak seçimi kaldırır. MVP'de tek seçim vardır.
- Sürükleyerek taşıma, boyutlandırma ve marquee yoktur. Konum ve boyut properties panel'inden girilir.

**Properties panel (sağ)**
- Sadece bir thing seçiliyken görünür.
- `data.schema`'da değer atanabilen her property'yi ontology sırasıyla listeler. Her satır property'nin tam path'ini ve bir text input'u gösterir. Liste uzundur ve kaydırılır.
- Input, property'nin mevcut değerini canonical Desen metni olarak gösterir. Property atanmamışsa input boştur.
- Görünüm, davranış ve state aynı satır biçimini kullanır, çünkü dilde bir thing'in her şeyi bir property satırıdır:

  ```
  manipulation.draggable           [move]
  appearance.fill.color            [#0D99FF]
  content.text.value               ["Hello"]
  interaction.pointer.click        [toggle $open]
  state.local                      [{ $count: number = 0 }]
  ```
- Metin değerleri tırnak içinde yazılır (`"Hello"`). Tırnaksız `hello` bir symbol olarak okunur; büyük harfle başlayan tırnaksız `Hello` bir hatadır.
- Değer, Enter'a basınca ya da input'tan çıkınca atanır. Bu, tek satırlık input'un engine'deki evrensel davranışıdır; playground bir kısayol eklemez. Bir tıklama input'tan çıkmaya da sebep oluyorsa önce değer atanır, sonra tıklama işlenir. Böylece değer kaybolmaz ve doğru thing'e gider.
- Atanan metin Desen diliyle parse edilir ve property'nin type'ına göre kontrol edilir:
  - geçerliyse property atanır; değer sadece literal'lerden oluşuyorsa canvas hemen güncellenir (ifadeler için MVP dışı),
  - boşsa ya da `none` ise property silinir,
  - geçersizse satırın altında hata metni görünür, değer atanmaz.
- `structure.template`, `structure.instance`, `structure.each` ve `structure.spread` satırları salt okunurdur. Template dosyaları ve package kuralları gerektirirler; playground'daki bir page'de anlam taşımazlar.
- Satırlar sadece path'le durabilen key'lerdir ([language/schema/00](language/schema/00-model.md) §17 madde 2). Key'i ya da zorunlu bir filter argument'ı olan handler'ların (`events.on.*`, `logic.when(…)`, `interaction.keyboard.shortcut` gibi) satırı yoktur; MVP'de yazılamazlar.
- Panel `data.schema`'dan üretildiği için ontology'ye eklenen her yeni capability panelde kendiliğinden görünür.

**Pages panel (sol)**
- Sol üstte "Pages" başlığı altında page'ler listelenir, altında bir "+ Page" satırı vardır. Açık page'in satırı vurgulanır.
- "+ Page" editor'ün `create` komutudur ([language/08](language/08-document-editor.md) §8.3): yeni page'i adıyla doğurur (page sayısından başlayarak ilk boş "Page N") ve açar; hiçbir şey seçilmez. Bu yüzden yeni page canvas'a bir thing eklenmiş gibi görünmez: Properties paneli açılmaz, işaret çizilmez.
- Bir page'e tıklamak onu açar ve seçimi kaldırır (`open`).
- Açık page'in satırında bir "×" vardır (`delete`). İlk basış "Delete" diye sorar, ikincisi page'i siler ve listede bir önceki page'i, silinen ilk page ise bir sonrakini açar. MVP'de undo olmadığı için silme iki basış ister; başka bir page açılınca soru geri alınır. Son kalan page'in silme düğmesi yoktur.
- Listede page'in adı, yani `identity.metadata`'nın `label` key'i görünür (`identity.metadata: { label: "Home" }`); etiketi olmayan eski bir page'de listedeki sırası ("Page 2") görünür. Page'in kendi property'leri, adı dahil, Layers'taki root satırından düzenlenir. Ad (`identity.name`) bir property satırı değildir ve panelde yoktur ([language/schema/01](language/schema/01-geometry-layout.md) I2); etiketin davranışı [language/08](language/08-document-editor.md) §8.7 madde 3'tedir.

**Layers panel (sol, Pages'in altında)**
- Açık page'in ağacını gösterir ([language/08](language/08-document-editor.md) §9.4 madde 4). En üstte page'in root satırı durur; onu seçmek page'in kendi property'lerini sağ panelde açar.
- Page'in thing'leri root'un bir kademe içindedir: her thing bir satırdır, child'ları bir kademe daha içeride durur.
- Bir satıra tıklamak o thing'i seçer. Canvas'ta görünmeyen thing'ler de (boyutu olmayan, gizlenmiş, canvas'ın dışında kalan ya da başka bir thing'in altında kalan) buradan seçilebilir. Böylece hiçbir thing ulaşılamaz hale gelmez; property'leri silinip yok edilebilir.
- Satırda thing'in etiketi (`identity.metadata`'nın `label` key'i) görünür; etiket yoksa "thing-1", "thing-2" gibi açık page'in ağacındaki sırası (pre-order) görünür.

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
- Canvas'ta editor'ün kullanmadığı görsel satırların çizimi: bu satırlar saklanır ama görsel etkisi yoktur ([mvp-subset.md](mvp-subset.md)).
- Tasarımı canlı çalıştırma (preview). Bir sonraki MVP'nin konusu; bu MVP'nin önceliği statik tasarımı kanıtlamak. Davranış satırları yazılıp saklanır ama çalışmaz. Canvas hiçbir ifade değerini hesaplamaz: duruma bağlı olanlar (`self.interaction.pointer.hovered ? … : …` gibi) da sabit olanlar (`rgb(255, 0, 0)`, `8 * 2` gibi) da saklanır ama çizilmez; sadece literal'lerden oluşan plain değerler çizilir ([language/08](language/08-document-editor.md) §2).

## Ortam

İlk shell web'dir. Web'de çalıştığı onaylanınca macOS shell'ine geçilir; ondan sonra testler tüm ortamlarda paralel çalışır.

## Engine önkoşulları

- `data.schema` eksiksiz olmalı; panel ondan üretiliyor.
- Desen'in function library'si şunları içermeli: bir değerin metnini parse etmek, bir değeri canonical metne çevirmek ve bir değeri bir property'nin type'ına göre kontrol etmek.
- `uid()` her açılışta farklı bir başlangıç değeri almalı; yoksa yeni thing'ler kayıtlı thing'lerle aynı kimliği alabilir.
- Cihazda saklama 1 MB'ı aşarsa kayıt sessizce başarısız olmamalı.
- Sağ panelde yüzlerce satır var. Seçim değişince satırlar mount'lu kalır; seçim değişikliğinin süresi `playground_switch_times` ile ölçülür.
- Sıfır dependency ile text input (caret, selection, IME) yazmak MVP'nin en büyük mühendislik parçası.

## Desen diliyle yazılmış hali

Playground, [playground.desen/](../playground.desen/) klasöründe language 1 ile yazılmış gerçek bir package'tır ve engine'in ilk kabul testidir. Contract, `bindings.json`, variables ve asset yoktur; değerler literal'dir. İlk engine'in bu package için gerçeklemesi gereken language 1 alt kümesi [mvp-subset.md](mvp-subset.md)'dedir.

- [package.dsn](../playground.desen/package.dsn): manifest; app'in `entry`'si `playground` screen'idir.
- [types.dsn](../playground.desen/types.dsn): tasarımın data ağacı `Document` ve `Node`, yeni doğmuş thing'in doğum noktası `Birth`.
- [screens/playground.dsn](../playground.desen/screens/playground.dsn): editor'ün state'i, yaşam kuralı ve açılış temizliği; Pages ve Layers panelleri, canvas, overlay, toolbar ve Properties panel'i.
- [templates/node-view.dsn](../playground.desen/templates/node-view.dsn): tasarımın bir thing'ini data'dan, düzenleme modunda ve canvas yalıtımıyla çizer (`structure.spread` ve recursion).
- [templates/tool-button.dsn](../playground.desen/templates/tool-button.dsn): toolbar'daki Add ve Select.
- [templates/page-item.dsn](../playground.desen/templates/page-item.dsn): Pages listesinin bir satırı ve "+ Page".
- [templates/layer-row.dsn](../playground.desen/templates/layer-row.dsn): Layers ağacının bir satırı.
- [templates/property-row.dsn](../playground.desen/templates/property-row.dsn): Properties panel'inin bir satırı: path, tek satırlık input ve hata metni.

## Nasıl çalıştırılır

Gereken tek şey Rust toolchain'idir; sürümü `rust-toolchain.toml` sabitler ve `wasm32-unknown-unknown` hedefini de kurar. Başka hiçbir dependency yoktur.

```
scripts/playground.sh
```

Script web shell'i WebAssembly olarak build eder, `crates/desen-shell-web/web/`'e kopyalar ve `desen serve` ile [http://127.0.0.1:8000/](http://127.0.0.1:8000/) adresinde sunar. Tarayıcı package'ı `/app.dsnpkg`'den alır; bu archive `playground.desen/` klasöründen her istekte yeniden kurulur. Bir `.dsn` dosyası değişince sayfayı yenilemek yeter. Tasarım tarayıcının `localStorage`'ında saklanır.

Diğer komutlar:
- `cargo run -p desen-cli -- check playground.desen` package'ı kontrol eder.
- `cargo run -p desen-cli -- fmt playground.desen` dosyaları canonical metne yazar.
- `scripts/check.sh` yerel kapıdır: generator kontrolleri, fmt, clippy, bütün testler ve wasm build'i.
- Playground'un ekransız senaryosu `cargo test -p desen-shell-web --test playground` ile çalışır. Açılış, Add, property yazma, commit ve yeniden açılış burada test edilir.
- macOS'ta: `cargo run --release -p desen-shell-macos -- --package playground.desen`. `--release` olmadan derlenen sürüm çok daha yavaş çalışır. Tasarım `~/Library/Application Support/desen-dev/` altında saklanır; `--data` başka bir klasör seçer. Pencere testi `DESEN_WINDOW=1 cargo test -p desen-shell-macos --test smoke` pencereyi kendisi açıp kapatır ve uygulamayı öne getirmez.
