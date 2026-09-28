# MVP: Playground

Son güncelleme: 2026-09-28

İlk MVP, tamamen Desen diliyle yazılmış bir playground'dur: bir infinite canvas, bir toolbar, Pages ve Layers panelleri ve bir Properties paneli. Amaç gerçek bir ürün tasarlamak değil, mimarinin uçtan uca çalıştığını görmek:
- thing'lerin sadece property'lerle her şeye dönüşebildiğini,
- engine'in bunu çalıştırdığını,
- editor'ün kendisinin de Desen'le yazıldığını.

Bu aşamada playground kendi package'ını açan salt okunur bir görüntüleyicidir: açılışta boş bir sayfa yerine kendi tasarımını gösterir. Gösterilen her şey gerçektir: engine onu package'ın kendi dosyalarından çizer; elle yapılmış bir kopya, ekran görüntüsü ya da özel durum yoktur. Editor komutlarıyla düzenleme ([language/08](language/08-document-editor.md) §8.3) sonraki aşamadır; başka projeleri açmak ve yeni proje kurmak ondan sonra gelir.

UX'e odaklanılmaz; önce çalıştığı görülür, UX sonra iyileştirilir.

## Ekran

```
┌──────────────────────┬──────────────────────────────────┬────────────────┐
│ Pages                │                                  │ Properties     │
│ templates/layer-row… │                                  │ path   [value] │
│ screens/playground…  │   canvas: açık page'in çizimi    │ path   [value] │
│ …                    │                                  │ …              │
├──────────────────────┤                                  │                │
│ Layers               │                                  │                │
│ playground           │          ┌────────┐              │                │
│   sidebar            │          │ Select │              │                │
│   …                  │          └────────┘              │                │
└──────────────────────┴──────────────────────────────────┴────────────────┘
```

## Kurallar

**Genel**
- Her şey Desen diliyle yazılır. Toolbar, paneller ve input'lar dahil tüm arayüz thing'lerden oluşur.
- Uygulamanın tanımladığı hiçbir keyboard shortcut yoktur; her işlem pointer ile yapılır. Engine'in evrensel davranışları shortcut sayılmaz: metin seçmek, Tab ile focus değiştirmek, input içinde kopyalamak ve tümünü seçmek, platformun scroll ve zoom gesture'ları ([decisions.md](decisions.md) #15).
- Modal, dialog, ayrı pencere, toggle ve dropdown yoktur.
- Tasarımcının Desen dilini görmemesi ilkesi geçerlidir. MVP'de değerlerin Desen yazımıyla gösterilmesi geçicidir; tasarımcı dostu arayüz sonra gelecek.
- Backend yoktur, contract boştur. Görüntüleyici hiçbir şey saklamaz.

**Açılış**
- Proje açmak çalışan editor'ün yaptığı bir iştir, tasarımın bir özelliği değildir. Bugün çalışan playground açılışta kendi package'ını açar: `lifecycle.mount`'ta `$document`'a `parse-package(self.data.package.files).document`'ı yazar ([language/05](language/05-expressions-types-functions.md) §15.9). O ana kadar `$document` boş bir package'tır. Başka projeler ileride bir Open Project özelliğiyle açılacak.
- Kurucu açılışta şunu görür: solda package'ın altı page'i ve açık page'in katmanları; ortada canvas'ta editor'ün kendi tasarımı, yani aynı sidebar, aynı paneller ve aynı toolbar; sağda henüz hiçbir şey, çünkü seçim yoktur.
- Açılışta manifest'in `entry` screen'i açıktır; entry yoksa ada göre ilk page, page yoksa hiçbiri ([language/08](language/08-document-editor.md) §8.2 madde 2).
- Canvas'ta hiçbir şey çalışmaz ([language/08](language/08-document-editor.md) §9.1 madde 3), bu yüzden canvas'ta çizilen editor proje açmaz: Pages ve Layers panelleri de canvas'ı da boştur. İçinde proje açabilecek tek şey canlı çalışan bir önizlemedir ([language/08](language/08-document-editor.md) §10); o bu aşamada yoktur.

**Pages panel (sol üst)**
- Package'ın her screen'i ve her template'i bir page'dir ve dosyasıyla adlandırılır: `screens/playground.dsn`, `templates/node-view.dsn`. Page'ler ada göre sıralanır ([language/08](language/08-document-editor.md) §8.2 madde 1, §8.5 `open.page`).
- Açık page'in satırı vurgulanır.
- Bir satıra tıklamak o page'i açar ve seçimi kaldırır (`open`, §8.3).
- Page projenin bir birimidir, bir thing değildir: seçilmez ve canvas'ta bir thing olarak görünmez.
- Page eklemek, silmek ve yeniden adlandırmak sonraki aşamadadır.

**Canvas**
- Sonsuzdur ve açık page'i çizer: `expand(document, page, scope)` sayfanın ağacını hesaplar, 08 §9.3'teki `node-view` template'i onu çizer ([language/08](language/08-document-editor.md) §9).
- Page'in root'u canvas'a doğrudan, canvas'ın başından 40 px içeride çizilir; etrafında editor'e ait bir kutu yoktur. Root da bir thing'dir: tıklanarak ya da Layers'tan seçilir ve Properties'te satırlarını gösterir.
- Root'un `fill` boyutu penceresini doldurur; canvas'ta pencere önizleme ortamının viewport'udur: 1280×800, default environment'ınki ([language/07](language/07-runtime.md) §17). Editor aynı değeri `expand`'e de verir, böylece çizilen screen çizildiği boyutu okur. Root'un kendi boyutu `fill` değilse olduğu gibi kalır; bir template'in root'u kendi boyutundadır ([language/08](language/08-document-editor.md) §9.3 madde 6).
- Canvas düzenleme modunda çizer: thing'ler property'lerine göre görünür, ifadeleri değerlendirilir ama hiçbir davranışları çalışmaz. Tasarımın property'leri editor'ün kendi arayüzünü etkilemez.
- Scope açık page'in kendi değerleridir: state'lerin default'ları, sample'lar, default environment ([language/07](language/07-runtime.md) §17), editor'ün açıldığı an ve seed 0. Başka bir değer uydurulmaz.
- Bir template page'i template'i tek başına, `structure.example` ile çizer.
- Trackpad'de pan iki parmakla, zoom pinch ile yapılır. Mouse'ta wheel dikey, shift+wheel yatay pan yapar; ctrl+wheel zoom yapar.
- Canvas editor'ün kendi yüzeyidir, tasarımın bir parçası değildir. Ama açılan package editor'ün kendisi olduğunda, tasarımdaki canvas (`stage`, `workspace`, `board`) sıradan thing'lerdir: Layers'ta listelenir, seçilir ve Properties'te gerçek satırlarını gösterir.

**Seçim** ([language/08](language/08-document-editor.md) §8.2 madde 3–5, §9.4)
- En çok bir şey seçilir: açık page'in bir canvas node'u ya da canvas node'u olmayan bir belge thing'i.
- Canvas'ta tıklanan nokta, üstten başlayarak kutusu noktayı içeren ilk görünür node'u bulur. Tasarımın kendi `interaction.pointer.passthrough`'u true olan node'lar atlanır, çünkü çalışan uygulamada da girdiyi altlarına geçirirler; child'ları yine seçilir. Bu yüzden çizilen editor'ün overlay'i altındaki canvas'ı örtmez. Kutu yaklaşıktır: z sırası, kırpma ve dönüş hesaba girmez.
- Bir instance'a tıklamak onun root'unu seçer; seçili instance'a tekrar tıklamak içine bir kat girer. Girilen kapsamın dışına tıklamak en üst seviyeye döner. Fill thing'ler page dosyasında yazıldıkları için doğrudan seçilir.
- Seçili bir canvas node'unun düzenlenen node'u onu tanımlayan belge thing'idir (`source`). Template içindeki bir node'un satırları template dosyasınındır.
- Page'in root thing'i de seçilebilir bir thing'dir. Hiçbir node'a denk gelmeyen bir tıklama seçimi kaldırır; canvas'ın kendisi hiçbir zaman seçilmez.

**Seçim işareti**
- Seçili canvas node'unun etrafında editor bir çerçeve çizer. Çerçeve editor'ün overlay'indeki başka bir thing'dir. Boyutu olmayan bir node'da bulunduğu noktada küçük bir kare çizilir.
- Belge thing'inin çizimi olmadığı için çerçevesi yoktur.

**Layers panel (sol, Pages'in altında)**
- Açık page dosyasının belge ağacını olduğu gibi gösterir: önce page'in root thing'i (örneğin `screens/playground.dsn`'deki `thing playground`), sonra child'ları bir kademe içeride. Satırda thing'in adı görünür ([language/08](language/08-document-editor.md) §9.4 madde 4).
- Page'in root thing'i tasarlanmış gerçek bir thing'dir: kendi layout'u, state'i ve mantığı vardır. Eski playground'daki gibi canvas'ın kendisi değildir ([lessons.md](lessons.md)).
- Bir satıra tıklamak o thing'in açık page'deki ilk canvas node'unu, yoksa belge thing'ini seçer (§8.2 madde 5). Örneğin kapalı bir panelin içindekiler canvas'ta çizilmez; onlar buradan belge thing'i olarak seçilir.
- Seçimin kaynağı olan satır vurgulanır.

**Properties panel (sağ)**
- Sadece bir şey seçiliyken görünür.
- `data.schema`'da değer atanabilen her property'yi ontology sırasıyla listeler. Her satır property'nin tam path'ini ve düzenlenen node'da yazılmış satırın değerini canonical Desen metni olarak gösterir (`format-value`); ifadeler de metinleriyle görünür, örneğin `$pages as $item key $item.name`. Yazılmamış bir property'nin kutusu boştur.
- Bu aşamada her satır salt okunurdur. Değer girmek editor komutlarıyla gelecek.
- Satırlar sadece path'le durabilen key'lerdir ([language/schema/00](language/schema/00-model.md) §17 madde 2, 5). Key'li satırlar (`events.on.press`, `logic.when(…)`) ve instance argument'ları panelde görünmez.

**Toolbar**
- Canvas'ın orta altında durur ve tek bir tool içerir: **Select**. Düzenleme tool'ları editor komutlarıyla birlikte gelir.

## Neyi kanıtlar

- Dil, checker, headless runtime, layout, text input, CPU renderer ve bir shell'in birlikte çalıştığını.
- Bir thing'in sadece property'lerle her şeye dönüşebildiğini.
- Editor'ün Desen'le yazılabileceğini: playground kendi package'ını açar ve kendi tasarımını gerçek kaynağından çizer. Playground, Desen Editor'ün ilk ve en küçük halidir.
- Panelin `data.schema`'dan kendini kurduğunu, yani ontology büyüdükçe editor'ün kendiliğinden büyüdüğünü.

## MVP dışı

- Bu aşamada: düzenleme (editor komutları, [language/08](language/08-document-editor.md) §8.3), page eklemek ve silmek, başka projeleri açmak.
- UX iyileştirmeleri: toggle, dropdown, renk seçici.
- Sürükleyerek taşıma ve boyutlandırma, marquee, çoklu seçim.
- Undo ve redo.
- Publish ve backend.
- Canvas'ta editor'ün kullanmadığı görsel satırların çizimi: bu satırlar okunur ama görsel etkisi yoktur ([mvp-subset.md](mvp-subset.md)).
- Tasarımı canlı çalıştırma (preview). Canvas ifadeleri değerlendirir ama hiçbir davranış çalıştırmaz.

## Ortam

İlk shell web'dir. Web'de çalıştığı onaylanınca macOS shell'ine geçilir; ondan sonra testler tüm ortamlarda paralel çalışır.

## Engine önkoşulları

- `data.schema` eksiksiz olmalı; panel ondan üretiliyor.
- Desen'in function library'si şunları içermeli: bir değerin metnini parse etmek, bir değeri canonical metne çevirmek ve bir değeri bir property'nin type'ına göre kontrol etmek.
- `uid()` her açılışta farklı bir başlangıç değeri almalı; yoksa yeni thing'ler kayıtlı thing'lerle aynı kimliği alabilir.
- Sağ panelde yüzlerce satır var. Seçim değişince satırlar mount'lu kalır; seçim değişikliğinin süresi `playground_switch_times` ile ölçülür.
- Tasarımın kendi belgesini okuması (`data.package.files`, `parse-package`) ve bir page'i hiç davranış çalıştırmadan açması (`expand`).
- Sıfır dependency ile text input (caret, selection, IME) yazmak MVP'nin en büyük mühendislik parçası.

## Desen diliyle yazılmış hali

Playground, [playground.desen/](../playground.desen/) klasöründe language 1 ile yazılmış gerçek bir package'tır ve engine'in ilk kabul testidir. Contract, `bindings.json`, variables ve asset yoktur. İlk engine'in bu package için gerçeklemesi gereken language 1 alt kümesi [mvp-subset.md](mvp-subset.md)'dedir.

- [package.dsn](../playground.desen/package.dsn): manifest; app'in `entry`'si `playground` screen'idir.
- [types.dsn](../playground.desen/types.dsn): bir page (`Page`) ve seçim (`Selection`).
- [screens/playground.dsn](../playground.desen/screens/playground.dsn): açılışta açtığı kendi belgesi, page'ler, canvas'ın ağacı, seçim ve isabet; Pages ve Layers panelleri, canvas, overlay, toolbar ve Properties panel'i.
- [templates/node-view.dsn](../playground.desen/templates/node-view.dsn): bir canvas node'unu 08 §9.3'teki gibi düzenleme modunda çizer (`structure.spread` ve recursion); page'i için bir example'ı vardır.
- [templates/tool-button.dsn](../playground.desen/templates/tool-button.dsn): toolbar'daki Select.
- [templates/page-item.dsn](../playground.desen/templates/page-item.dsn): Pages listesinin bir satırı.
- [templates/layer-row.dsn](../playground.desen/templates/layer-row.dsn): Layers ağacının bir satırı.
- [templates/property-row.dsn](../playground.desen/templates/property-row.dsn): Properties panel'inin bir satırı: path, tek satırlık input ve hata metni. Bu aşamada input salt okunurdur.

## Nasıl çalıştırılır

Gereken tek şey Rust toolchain'idir; sürümü `rust-toolchain.toml` sabitler ve `wasm32-unknown-unknown` hedefini de kurar. Başka hiçbir dependency yoktur.

```
scripts/playground.sh
```

Script web shell'i WebAssembly olarak build eder, `crates/desen-shell-web/web/`'e kopyalar ve `desen serve` ile [http://127.0.0.1:8000/](http://127.0.0.1:8000/) adresinde sunar. Tarayıcı package'ı `/app.dsnpkg`'den alır; bu archive `playground.desen/` klasöründen her istekte yeniden kurulur. Bir `.dsn` dosyası değişince sayfayı yenilemek yeter; canvas da değişen dosyayı çizer.

Diğer komutlar:
- `cargo run -p desen-cli -- check playground.desen` package'ı kontrol eder.
- `cargo run -p desen-cli -- fmt playground.desen` dosyaları canonical metne yazar.
- `scripts/check.sh` yerel kapıdır: generator kontrolleri, fmt, clippy, bütün testler ve wasm build'i.
- Playground'un ekransız senaryosu `cargo test -p desen-shell-web --test playground` ile çalışır. Açılış, page'ler, canvas'ın çizimi, seçim ve Properties burada test edilir.
- macOS'ta: `cargo run --release -p desen-shell-macos -- --package playground.desen`. `--release` olmadan derlenen sürüm çok daha yavaş çalışır. Uygulamanın verisi `~/Library/Application Support/desen-dev/` altındadır; `--data` başka bir klasör seçer. Pencere testi `DESEN_WINDOW=1 cargo test -p desen-shell-macos --test smoke` pencereyi kendisi açıp kapatır ve uygulamayı öne getirmez. Bu test yazma, IME, pano ve kayıt denediği için kendi package'ını kullanır: playground'un görüntüleyiciden önceki düzenleyen hali (`crates/desen-shell-macos/tests/smoke.desen/`).
