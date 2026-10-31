---
type: guide
status: current
scope: core
---

# Engineering

Son güncelleme: 2026-10-28

Desen'in genel kodu bu kurallarla geliştirilir. Belge, nasıl kod yazıp doğrulayacağımızı anlatır; ürün desteğinin güncel sınırı [kapsamda](engine-scope.md), kaynak sahipliği [kaynak haritasında](source-map.md) bulunur.

Ürün sürümleri kurucu açıkça resmî sürüm istemedikçe `0.MINOR.PATCH` biçimindedir. Her agent [sürümleme standardını](versioning.md) uygular; agent çalışması veya optimize `--release` derlemesi kendiliğinden sürüm artırmaz.

## Toolchain

- Rust 2024 edition; sürüm, component ve hedefler `rust-toolchain.toml` ile sabitlenir ve bilinçli olarak yükseltilir. Tam kapı Python 3.11+, Node.js 22+ ve kilitteki WebAssembly/iOS hedeflerini ister. Kurulu Rust komutları PATH'te olmalıdır; varsayılan Rustup kurulumunda `. "$HOME/.cargo/env"` yalnız açık oturumu hazırlar.
- `python3 -B scripts/preflight.py` kurulum veya derleme yapmadan önkoşulları denetler. Tam kapı eksikte erken durur ve `RUSTUP_AUTO_INSTALL=0` ile kendiliğinden indirme yapmaz. Hazırlık ve platform sınırları [test rehberindedir](tests.md#kurulum-sözleşmesi).
- `rustfmt` varsayılan ayarlarla çalışır.
- `clippy` uyarıları hata sayılır.
- Türkçe sadece `docs/` klasörlerinde kullanılır; `apps/desen-app/docs/` buna dahildir. Kod, identifier'lar, yorum satırları, test adları, hata mesajları, commit mesajları ve bu klasörlerin dışındaki her dosya İngilizcedir. Yorumlar az olur ve "neden"i anlatır.

## Derleme ve disk rezervi

Bu depolama kısıtlı geliştirme makinesinde agent, yeni Cargo koşusundan önce hedef diskin gerçek boş alanını ölçer; 10 GB altında yeni derleme başlatmaz. Beklenen çıktı bundan büyükse daha fazla rezerv gerekir. Süren derleyici sırf süre veya sessiz log nedeniyle kesilmez; önce PID/cwd ve gerçek disk değişimi incelenir. Tanı koşularında tek Cargo, `CARGO_INCREMENTAL=0` ve aynı sahip/profil/target kullanılır; cache kopyalanmaz. Harici çalışma diskinde hem gerçek hedef dosya sistemi, varsa disk görüntüsünü taşıyan fiziksel bölüm, hem de macOS swap/geçici işleri için iç disk ayrı ölçülür; her birinde aynı 10 GB tabanı ve beklenen çıktı rezervi korunur. Geçici derleme dosyaları sahibinin çalışma diskine yönlendirilir. Mevcut süreç ve veriler yalnız doğrulanmış taşıma makbuzuyla yeni köke geçirilir; eski kopya ancak içerik ve metadata eşliği, kaynak kararlılığı ve açık dosya denetiminden sonra kaldırılır.

Bir deney kapanınca gerekli kaynak, patch, log, hash ve kanıt programı korunur; kullanılmayan yeniden üretilebilir cache, açık dosya/derleyici kontrolünden sonra yalnız kesin adaylardan temizlenir. Her küçük adımda bütün eski kanıt ağacı yeniden kopyalanmaz: yeni doğrulanmış snapshot yalnız değişen kanıtları ve önceki snapshot bağlarını taşır. APFS clone tahsisi gerçek kazanım değildir; sonuç `df`/volume free ile ölçülür. Kaynak, kalıcı veri, history, sırlar, kurulu SDK ve tekil kanıt silinmez. [Kanıt sözleşmesi](documentation.md#kanıt-ve-derleme-alanı) korunur.

## Dependency kuralı

- Engine, runtime ve CLI ürün crate'leri sıfır dış dependency'dir: sadece `core`, `alloc` ve `std` kullanılır. Kurucunun açık onayıyla yalnız `apps/desen-app/` backend'inde güvenilir auth kütüphaneleri kullanılabilir; bu izin diğer backend bağımlılıklarını kapsamaz.
- Test ve geliştirme tarafında da önce kendimiz yazarız. Bir araç gerçekten gerekirse onay alınarak eklenir; hiçbiri ürün crate'lerine girmez.
- Platformla konuşmak için gereken bağlantıları kendimiz yazarız: web için WebAssembly import'ları ve küçük bir JavaScript katmanı, macOS için Objective-C runtime çağrıları.

## Workspace

Desen App’in tüketici paketi, backend'i, belgeleri, başlatıcıları ve kabul testleri `apps/desen-app/` alanındadır. Düzenlenebilir tasarım ve history backend storage'ında kalır. `tests/acceptance/` içindeki `desen-app-tests` yalnız geliştirme crate’idir; ürün crate’leri ona veya App paketine bağlı değildir. Genel belge düzenleme modeli core’un `editor` modülüdür. Kaynak sahipliği [karar belgesinde](decisions/app-source-boundary.md) tanımlanır.

```
crates/
  desen-frame        boundary types: draw parts, Frame, input messages, requests
  desen-core         lexer, parser, formatter, checker, data.schema, compiler, runtime, layout, text
  desen-render-geometry shared Frame-only curve, stroke, Gaussian and boolean boundary math
  desen-render-cpu   turns a Frame into pixels
  desen-render-gpu   prepares the same Frame geometry for the GPU
  desen-shell        the shells' shared part: drives the core, rasterizes Frames, turns damage into pixel rects
  desen-shell-web    web shell: WebAssembly + a small JavaScript glue
  desen-shell-native the native shells' shared platform-free part: load policy, session, environment, storage, ticks
  desen-shell-apple  the Apple shells' shared framework bridges: Objective-C runtime, IOSurface/Quartz, NSURLSession, text input
  desen-shell-macos  macOS shell: the AppKit bridge over desen-shell-apple
  desen-shell-ios    iOS shell: the UIKit bridge over desen-shell-apple
  desen-store        versioned file store and safe native file access
  desen-agent        the shared agent pipeline: guidance, the authoring tool, the MCP lifecycle, the work context
  desen-cli          desen check, desen fmt and the other commands of the CLI
```

Bağımlılık yönü:

```
desen-shell-macos ─┐
desen-shell-ios ───┴▶ desen-shell-apple ──▶ desen-shell-native ──▶ desen-shell
                                                   └─────────▶ desen-store ──▶ desen-core
desen-shell-web ─────────────────────────▶ desen-shell
desen-shell ──▶ desen-core ──▶ desen-frame
desen-core ──▶ desen-render-geometry ──▶ desen-frame
desen-shell ──▶ desen-render-cpu ──▶ desen-render-geometry
desen-shell-apple ──▶ desen-render-gpu ──▶ desen-render-geometry
desen-cli ──▶ desen-agent ──▶ desen-core
desen-cli ──▶ desen-core
```

- Native shell'ler (`desen-shell-macos`, `desen-shell-ios`) platformdan bağımsız yarıyı `desen-shell-native`'den, ortak Apple çerçeve köprülerini `desen-shell-apple`'dan alır; kendi crate'lerinde yalnız AppKit/UIKit köprüsü kalır. `desen-shell-native` ve `desen-shell-apple` App paketini bilmez ve web shell'e girmez. Sürüm denetiminin kararları `desen-shell`'dedir (`update`); web shell onları WebAssembly üzerinden kullanır.

- CPU ve GPU renderer'ları yalnız `desen-frame` ile ortak `desen-render-geometry` matematiğini kullanır; `desen-core`'u görmez. Core, native boolean sonucunu aynı Frame path sınırına dönüştürmek için bu Frame-only geometriyi kullanır. Geometri crate'i Core, App veya renderer'a bağlı değildir; yeni ürün dışı dependency yoktur. "Renderer dili bilmez" kuralı korunur.
- `desen-frame` hiçbir crate'e bağlı değildir. İçinde sadece veri tipleri vardır.
- App kabul testleri engine ve shell’leri kullanır; bağımlılık yönü App testlerinden genel sisteme doğrudur. Genel motor, herhangi bir tasarımı çalıştırdığı gibi App’i de çalıştırır.
- macOS’un canlı smoke koşusu `native-tests` geliştirme feature’ını ve shell'in kendi `crates/desen-shell-macos/tests/fixtures/` tasarımını kullanır. `app-tests` eski çağrılar için uyumluluk alias'ıdır. App arayüzü kabulü ayrı App workspace'indedir; normal shell ürünü bu kabul kaynaklarını içermez.

## Scripts ve tools yerleşimi

Yeni dosyanın yeri kişisel tercihle seçilmez. Önce kaynağın sahibi, sonra görevi belirlenir; dosyanın dili, uzantısı veya satır sayısı yerleşim ölçütü değildir. Eklemeden önce sahibinin README/AGENTS girişini, mevcut klasörleri ve [kaynak haritasını](source-map.md) incele.

| Alan | Ne bulunur? | Örnek |
| --- | --- | --- |
| Sahibinin `scripts/` alanı | Repo üzerinde geliştirme, hazırlık, başlatma ve kontrol iş akışları; bu akışların küçük yerel önkoşul/sürüm koruyucuları | `scripts/check.sh`, `scripts/preflight.py`, `scripts/check-versions.py` |
| Sahibinin `tools/` alanı | Belirli bir uzmanlık işi yapan üretici, analiz, paketleme veya veri operatörü | Şema üreticisi, SDK hazırlama, içerik paketleme, kanıt yedekleme |
| Mevcut `tools/<konu>/` ailesi | İlgili araç komutları, destek modülleri, araca ait test/veri ve açıklamalar | `tools/knowledge/`, `tools/storage/`, `tools/performance/` |

1. **Önce sahip:** yalnız App/Docs/Run veya bir denemeye ait iş kendi reposunda kalır. Genel altyapı aracı kökte olabilir. Uygulama üst checkout'u ya da kardeş dizinleri keşfetmez; kurulu SDK içi düzenlenmez.
2. **Repo iş akışı:** bir repo için kontrolleri veya geliştirme adımlarını birleştiren komut `scripts/` içindedir. Framework kapısı `scripts/check.sh`, farklı araç alanlarını birleştiren monorepo bakım kapısı `scripts/check-maintenance.sh` olarak ayrıdır. Bakım komutunu ürün kapısına bağlama. Küçük yerel guard kendi kontrol mantığını burada içerebilir; sırf ince wrapper olsun diye başka dosya üretme.
3. **Uzman araç:** mevcut konu ailesini kullan. Böyle bir aile yoksa tek dosyalık bağımsız araç doğrudan `tools/` altında durabilir; `tools/gen_schema.py` mevcut SDK arayüzünde de bu konumdadır. İlişkili modül/komut veya araca ait test/veri bir aile oluşturduğunda `tools/<konu>/` altında topla. Yalnız tek dosya var diye zorunlu klasör açma; mevcut aile varken aynı konuda köke yeni araç koyma.
4. **Aracın kendi akışı:** yalnız belirli bir araç ailesini build/test/release eden yardımcı o araçla kalır; örneğin `tools/distribution/build.sh`. Aracın test ve destek varlıkları sahibinde durur; uygulama entegrasyon testleri uygulamanın test takımında kalabilir.
5. **Yeni yer açma:** mevcut görevi ve sahibi yeniden kullan; boş klasör, aynı işi yapan ikinci uygulama veya yalnız klasör düzeni için yönlendirme dosyası ekleme. Tek seferlik deney operatörü kalıcı genel araç olmaz; kendi hash'li kanıt alanında korunur. Genel ve tekrar kullanılan bir yeteneğe dönüşürse ilgili araç ailesine alınır.

Taşımada çağıran script, import, varsayılan yol, profile/builder ayarı, README/AGENTS, güncel belge, üretici açıklaması ve kaynak haritasının JSON girdisi birlikte güncellenir. Üretilen belge kendi üreticisiyle yenilenir. Tarihli log, kanıt, değişmez SDK ve eski kilit envanteri özgün yolunu korur; gelecekteki SDK export tarifi yalnız gerçek arayüzü değiştiğinde güncellenir. Sonra sahibinin ilgili kontrolleri ve `sh scripts/check-maintenance.sh` çalıştırılır; yeni yolu yalnız mevcut checkout'ta değil, gereken bağımsız/temiz kaynak koşulunda da doğrula.

## `unsafe`

- `desen-frame`, `desen-core` ve `desen-render-cpu` crate'lerinde `#![forbid(unsafe_code)]` vardır. CLI'ın dosya işlemleri de unsafe kullanmaz.
- `unsafe` yalnız işletim sistemi veya WebAssembly bellek sınırını kuran `platform` modüllerinde bulunabilir: shell köprüleri, CLI'ın byte aktarımı ve `desen-store`'un dosya descriptor köprüsü. Geliştirme crate'i `tools/counting-allocator/` da testlerin bayt ölçümü için sistem ayırıcısını sarar; ürün derlemelerine girmez. Her `unsafe` bloğun üstünde güvenlik gerekçesini anlatan bir `// SAFETY:` yorumu olur. Dil, engine, renderer ve kayıt modeli güvenli Rust'ta kalır.

## Veri tasarımı

- Thing ağacı, belge ve reaktif grafik, düz dizilerde `u32` index'lerle tutulur. `Rc<RefCell<…>>` kullanılmaz.
- Global state yoktur. Her engine örneği kendi struct'ıdır; testlerde yan yana çalışabilir.
- Her frame'de çalışan yollarda gereksiz allocation yapılmaz.

## Determinizm

- Aynı girdi her platformda aynı state'i ve aynı pikselleri üretir.
- Sırası belirsiz yapıların sırasına güvenilmez: `HashMap` üzerinde iterate edilmez; sıralı yapı ya da `Vec` kullanılır.
- Sayı yazdırma ve matematik fonksiyonları kendimizindir.
- Saat ve `uid()` başlangıç değeri dışarıdan verilir; testlerde sabitlenir.
- Core tek thread'de çalışır.

## Hatalar

- Core, gelen hiçbir girdi yüzünden panic olmaz. Hatalar `Result` ya da diagnostic olarak döner.
- Bir panic her zaman bir bug'dır ve bir testle yakalanır.
- Test dışı kodda `unwrap` ve `expect` kullanılmaz (clippy ile zorunlu).

## Testler

- **Unit test:** her modülün kendi testleri.
- **Round-trip:** kapsamdaki `.dsn` dosyaları okunup geri yazıldığında birebir aynı çıkar. Genel sample'lar altyapıda, uygulama paketleri kendi sahiplerinin kontrollerinde sınanır.
- **Rastgele girdi:** kendi yazdığımız küçük bir üreteç rastgele belgeler oluşturur, round-trip ve parser'ın panic olmadığı kontrol edilir.
- **Headless senaryo:** ekran olmadan tıklama ve girdi verilir, sonuç kontrol edilir. Senaryo kaydedilmiş bir shell → core mesaj stream'idir; Rust testi onu yeniden oynatır ([09](language/09-engine-publish-security.md) §4.1). CLI'ın test komutu yoktur; package test dosyaları language 1'in dışındadır ([09](language/09-engine-publish-security.md) §11 madde 7).
- **Piksel:** renderer çıktısı referans görüntüyle karşılaştırılır.
- **Komut ve sahiplik:** Rust testleri sahiplerinin Cargo workspace'inde çalışır; JavaScript/Python ve platform kontrolleri ilgili kapılardadır. Altyapı, uygulama ve bakım kapıları ayrıdır; tek bir kök `cargo test` hepsini çalıştırmaz. Yetkili komutlar [test rehberindedir](tests.md).

## Performans

- Değişen ve görünen şey kadar iş yapılır: sadece etkilenen property'ler yeniden hesaplanır, sadece değişen bölge yeniden çizilir, ekranda olmayan içerik maddeleşmez. Mimarisi ve yol haritası [performance.md](performance.md)'dedir.
- Ölçümü kendi yazdığımız küçük bir benchmark aracı yapar. Performans kararları tahminle değil, ölçerek verilir.
- Mimari ölçümler farklı tasarım biçimleri ve ölçeklerde yapılır (`crates/desen-core/src/engine/tests/metrics.rs`, [testler rehberi](tests.md)): yükleme, denetim, derleme, mount, tek değişikliğin işi, kare ve tutulan/bırakılan bellek. Sayaçlar deterministiktir; süreler dağılım olarak verilir, eşik konmaz. 10.000 ve 100.000 öğelik listeler, native ve WebAssembly'de, bu ölçümlerin hedef ölçekleridir. Desen App'in hızı takip edilmez.
- Web hedefi: engine kodu brotli ile sıkıştırılmış halde en çok 1,5 MB olmalı; font'ların ayrı dosyalar olarak bir kez yüklenmesi [web planındadır](web.md). Mevcut build font'ları hâlâ içerir. Tarihli ölçüm hedefin gerçekleştiği anlamına gelmez; yeni sayı yalnız kaynak kimliği, ortam ve makbuzla raporlanır.

## Çalışma şekli

- Her adım aynı sırayla ilerler: önce spec'teki ilgili kural ve bugünkü kapsam, gerekli regresyon, kod, spec'e karşı kontrol ve ilgili belge, sonra doğrulama ve commit. Yeni test taban sürümde gerçek davranış nedeniyle başarısız olmalıdır. Düşük etkili geri alınabilir belge/klasör değişikliği için davranışı taklit eden test eklenmez.
- Her commit derlenir ve bütün testlerden geçer. Commit mesajları İngilizcedir.
- Adımlar şu sırayı izler:
  1. parser ve formatter
  2. data.schema ve checker
  3. headless runtime
  4. layout ve text
  5. CPU renderer
  6. web shell

  Her adımın sonunda neyin çalıştığı testleriyle gösterilir.
