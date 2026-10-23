---
type: decision
status: current
scope: core
---

# Uygulama repoları, tasarım storage'ı ve bilgi sahipliği

Kurucu 21 Ekim 2026'da Desen altyapısı ile onunla yapılmış ürünlerin ayrılmasını onayladı. Desen App de geliştiricilere sunduğumuz paket/bindings düzenini kullanacak. Düzenlenebilir tasarım projesi backend storage'ında, onun yayımlanmış tüketici sürümü uygulama reposunda bulunacak. Bu belge kabul edilmiş sahiplik kararını tanımlar; doğrulama sonuçları ayrıca kaydedilir.

**21 Ekim sürüm kimliği dönüşümü.** Bu kayıttaki Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](../records/development-version-migration/README.md) eski kimlikleri korur.

## Kaynak alanları

| Alan | Sahibi |
| --- | --- |
| `crates/` | Genel dil, motor, renderer, shell, CLI ve store |
| `apps/desen-app/` | App'in tüketici paketi, bindings, hesap/proje sunucusu, testleri, belgeleri ve başlatıcıları |
| `apps/desen-docs/` | Docs tüketici paketi, bindings, içerik ve kendi hazırlık/dağıtım tarifleri |
| `apps/desen-run/` | Run tüketici paketi, bindings ve kendi tarifleri |
| `apps/trials/` | İddiası, paketi, bağlantıları, gerekiyorsa API'si ve doğrulaması birlikte duran denemeler |
| `services/registry/` | Ortak yayın ve geliştirici dağıtımı; Run sitesinin backend'i sayılmaz |
| `tools/`, `scripts/`, `npm/desen/` | Ortak geliştirme/dağıtım araçları, kapı ve isteğe bağlı SDK/adapter |

`scripts/` repo iş akışlarını, `tools/` uzman geliştirme araçlarını taşır. Yer seçimi ve taşıma kontrolü [mühendislik standardında](../engineering.md#scripts-ve-tools-yerleşimi) bağlayıcıdır; önce kaynak sahibi ve mevcut konu alanı seçilir.

Backend'i olmayan uygulamaya boş sunucu veya `deploy/` klasörü konmaz. `deploy/` gerekiyorsa dağıtım yapılandırması taşır; yayımlanmış ikinci repo kopyası taşımaz. Şimdilik tek Git deposu vardır. Ayrı repo olabilirlik, ayrı kaynak kopyasında belgelenmiş bağımlılıklarla doğrulanır; lisans ve repo çıkarma ayrıca karardır.

## Gerçek bağımsız çalışma sınırı

Uygulama, kaynak klasöründen özel bir export dönüşümü yapılmadan kendi reposu gibi çalışmalıdır. Kendi workspace'i, lock dosyası, test kapısı ve `target/` alanı bulunur; üst Desen checkout'u veya kardeş uygulama varsayılan bağımlılık olamaz. Rust SDK gereken yerde sürüm/hash ile sabitlenmiş dağıtım kurulur; pinli SDK kaynakları değişmez. Docs/Run, kurulu CLI'ı kullanır; çalışmak için Desen kaynak ağacını derlemez.

Kök Desen kapısı uygulama kaynaklarını/testlerini yüklemez. Tüketici CLI testleri ve App kabulü kendi sahiplerinde; genel shell testleri kendi genel fixture'larıyla bulunur. Aynı host'ta birden çok uygulamayı açmak, açık uygulama kökleri/profilleri alan isteğe bağlı dış geliştirme aracının işidir; App komşularını veya portföy listesini bilmez. Paylaşılan altyapıya bağlanma açık yapılandırmadır. Doğrulanmış mevcut kullanıcı verisi bu kod ayrımı için yeniden taşınmaz.

**Uygulama durumu: yerelde doğrulandı — 21 Ekim 2026.** Uygulamalar kendi kaynak kökleri, kilitleri ve komutlarıyla doğrulandı. Önceki dönüştürülmüş export denemeleri kendi snapshot'larının kanıtı olarak kalır; aşağıdaki sonuç onların yerine yeni doğrudan bağımsızlık koşularını kaydeder.

## İki farklı yaşam döngüsü

```text
Hesap projesi (storage): desen.package/ + history/
  → çalışan Desen App'te düzenleme ve gerçek Save now
  → kayıt revision'ından Publish
  → değişmez registry sürümü
  → normal desen pull
  → uygulama reposu: desen.package/ + bindings.json + sunucu kodu
```

Tasarımın düzenlenebilir esas kaynağı storage projesidir. Repo kopyası belirli bir yayımlanmış sürümün tüketicisidir; ayrı tasarım olarak geliştirilmez. IDE'de başlayan bir pakette ise klasör, Open project'e kadar kaynaktır ([ortak agent hattı](shared-agent-pipeline.md)). Designer history tüketiciye veya yayına girmez. Açık projeyi düzenlemek çalışan editörü değiştirmez. İlk açılış için repodaki sürümlü paket yeterlidir; App'in kendini açabilmesi önce yeni bir Publish gerektirmez.

App, Run ve Docs projeleri diğer hesap projeleriyle aynı açma/kaydetme/yayın yolunu izler. Paket kimlikleri klasör adı nedeniyle değiştirilmez. İnsan ve agent, tasarım kaynağını gerçek Save akışı dışında değiştirip history üretmez. Open project kaynak içe aktarma eylemidir; kalıcı geçmiş taşımanın operatör aracı yerine kullanılmaz.

## Kalıcı veri sınırı

Kalıcı veri kendi kaynak sahibinin yanında bulunur. Kabul edilen monorepo düzeni:

| Alan | İçerik |
| --- | --- |
| `apps/desen-app/storage/` | App hesapları, düzenlenebilir projeler ve designer history |
| `services/registry/storage/` | Ortak registry yayınları, sahiplik ve build kayıtları |
| `services/registry/.private/registry-token` | Registry'nin yerel özel token'ı |
| `tools/distribution/storage/` | Korunacak CLI teslimleri |
| `apps/desen-app/.private/authoring-cookie.jar` | App'in yerel authoring oturumu için özel cookie jar |

Üç veri kökü ayrı yapılandırılır: `DESEN_APP_STORAGE_ROOT`, `DESEN_REGISTRY_STORAGE_ROOT`, `DESEN_DISTRIBUTION_STORAGE_ROOT`. Tek bir `DESEN_STORAGE_ROOT` veya repo kökündeki ortak `storage/` bu sahipliği karşılamaz. İlk uygulama yanlışlıkla kök `storage/` düzenini kurdu; bu, kurucunun uygulama/repo sınırını ihlal etti. Fiziksel veri ve sırlar sonradan doğru beş sahip konumuna taşındı; kaynak/yedek/hedef byte eşliği ve yeni kökten proje işlemleri doğrulandı. Eski kök boşaltılıp kaldırıldı. [App operasyon kaydı](../../apps/desen-app/docs/deployment.md#sahiplik-düzeltmesinin-tamamlanması) bu düzeltmenin ayrı makbuzlarını bağlar; eski makbuzlar kendi tarihsel konumunu korur. Genel kapının tamamlanması bu veri doğrulamasından ayrı izlenir.

Bağımsız App reposunda kendi verisi `storage/`, sırları `.private/` içindedir. Yerel geliştirme için ayrı registry instance'ı App'in `.local/registry/storage/` ve `.local/registry/.private/registry-token` alanında, CLI teslimi `.local/distribution/storage/` altında tutulur. Sabitlenmiş SDK kaynakları içine runtime verisi veya sır yazılmaz.

Veri ve sırlar Git dışındadır; gerçek kullanıcı verisi kaynak deposuna eklenmez. `target/` bu verileri barındıran bir çöp kutusu veya genel temizlik hedefi olamaz. Korunacak deney kanıtı `artifacts/` altında derleme cache'inden ayrılır.

Hesap ve proje kimliği fiziksel konumdan bağımsızdır. Backend genel store sözleşmesini kullanır; engine'e hesap veya sağlayıcı bilgisi girmez. Depo kökü yapılandırılabilir. Bugün dosya sistemi kullanılır; uzak nesne deposu veya soğuk depolama sağlayıcısı, otomatik arşivleme ve geçmiş budama bu kararın uygulanmış özellikleri değildir.

Taşıma revision kimliklerini, parent zincirini, source/object baytlarını, etiketleri ve sahipliği korur. Yazmalar durdurulup tutarlı kopya alınır; doğrulama kopya üzerinde yapılır. Hedef bütünüyle doğrulanmadan etkin kök değiştirilmez. Yeni kayıt sonrası geri dönüş veriyi eski yedeğe sarmaz. `.private/recovery/` korunur.

## Bilgi sınırı

Kök `docs/` genel Desen kasasıdır; uygulamaların `docs/` klasörleri kendi kasalarıdır. [Belge standardı](../documentation.md) ve [kaynak haritası](../source-map.md) ortak girişlerdir. Spec, uygulanan kapsam, gelecek planı ve tarihsel makbuz ayrı otorite taşır. README/AGENTS güncel girişleri bağlar; aynı kuralı çoğaltmaz.

Bu karar [4 Ekim kaynak sınırının](app-source-boundary.md) App'in sıradan tasarım olması ilkesini korur; eski `app/`, `sites/`, `trials/` ve `services/app/` fiziksel dağılımının yerini alır. [Paket klasörü kararı](package-folder-and-publication-origin.md) içindeki tüketici düzeni bütün uygulamalara uygulanır. İleri teknik ayrıntılar ürün hedefini daraltma gerekçesi olmaz.

## 21 Ekim 2026 yerel doğrulama

Saat 23:18 İstanbul itibarıyla yerel mimari ve bilgi düzeni uygulaması doğrulandı; ardından son kaynak kopyaları ve belge kontrolleri tamamlandı. Kaynak/SDK sahipliği, kullanıcı verisi ve geçmişin korunması [son ayrı denetimde](../../artifacts/20261021-source-architecture/direct-independence/final-ownership-audit.json) kayıtlıdır. Derlenen kaynak ve sonradan yazılan bu durum özeti ayrı kimlik taşır; son belgeyi önceki derlemede çalışmış gibi göstermeyiz.

| Kontrol | Gerçek sonuç ve kanıt |
| --- | --- |
| Ayrı altyapı ve App kapıları | İkisi de çıkış `0`, `check: ok`: [core](../../artifacts/20261021-source-architecture/direct-independence/core-gate-result.json), [App](../../artifacts/20261021-source-architecture/direct-independence/app-gate-result.json). App release kabulünde 14 script, 6 source ve 143 web testi geçti. |
| Diğer uygulamalar ve native pencere | [Docs/Run/Release card ve gerçek macOS pencere koşusu](../../artifacts/20261021-source-architecture/direct-independence/consumer-and-native-results.json) başarılı; [Tasks](../../artifacts/20261021-source-architecture/direct-independence/tasks-gate-result.json) 16 Rust ve 16 API testini geçti. Bu, Tasks arayüzünün bütününün kabulü değildir. |
| Bağımsız son kaynak kopyaları | [Beş uygulamanın 247 kaynak dosyası](../../artifacts/source-and-knowledge-architecture/final-independent-source-closure/results.json) üst repo bulunmayan dış köklere dönüşümsüz ve byte eşit kopyalandı. Dört SDK pini, yerel bağımlılık sınırları, App Python yardımcıları ve dört tüketici CLI kontrolü geçti; özel veri dışa aktarılmadı. [Arşiv ve makbuz bütünlüğü](../../artifacts/source-and-knowledge-architecture/final-independent-source-closure/integrity.json) ayrı kaydedildi. |
| Ayrı bakım kapısı | [Son bakım logu](../../artifacts/20261021-source-architecture/direct-independence/closure-maintenance.log): 3 portfolio, 43 workspace, 7 storage ve 7 knowledge testi; 77 kasa belgesi/102 Markdown, sıfır metadata/link/harita hatası. |
| Normal ürün runtime'ı | [Normal release build](../../artifacts/20261021-source-architecture/direct-independence/production-build.json) `panic=abort` ile geçti. App/Docs/Run'ın sunduğu sürümlü JS/WASM dosyaları [aynı çıktılarla byte eşit](../../artifacts/20261021-source-architecture/direct-independence/normal-runtime-http.json); [gerçek tarayıcıda](../../artifacts/20261021-source-architecture/direct-independence/normal-runtime-browser.json) login→demo, Thing ekleme/adlandırma, Docs workflow ve Run görünümü doğrulandı. |
| Gerçek hesap projeleri ve tüketiciler | Normal runtime'da dört proje açıldı ve history okundu; [cookie'siz ZIP'lerin bütün committed dosyaları](../../artifacts/20261021-source-architecture/direct-independence/production-project-flow.json) storage ile byte eşit. Çıkış `204`, ardından yetkisiz istek `401`. [Dört yeni normal pull](../../artifacts/20261021-source-architecture/direct-independence/production-pulls.json) tüketici kaynağıyla eşit, history'siz ve ayrı sahip bindings'iyle check başarılı; üretilen boş binding şablonları ayrıca korundu. |
| Obsidian | Dört kasaya [son README metinleriyle eşleşen resmî CLI okuması](../../artifacts/20261021-source-architecture/direct-independence/final-obsidian-read.json), [native Bases/grafik görünümü](../../artifacts/20261021-source-architecture/direct-independence/obsidian-ui.json) ve taşınabilir grafik varsayılanları ayrı kaydedildi. |

Bu tarihli doğrulamada App `0.1.0`/`r0000000000001395` idi; makbuz bu kaynağı anlatır. App tüketicisi kayıtlı kaynakla aynıydı; diğer üç yayında yalnız yayın sürümü satırı farklı olabiliyordu. Eski yarım veya başarısız koşular korunmuştur; bu sonuçlara dönüştürülmez. Tarayıcı denemesi yalnız bellekteki demoyu değiştirdi; kayıtlı projeler ve kullanıcının mevcut sekmesi korundu. Bu yerel kapanış yeni merge/push, public deployment, npm yayını veya kurucu insan kabulü değildir. Sonraki etkin ürün kimlikleri [geliştirme sürümleme standardını](../versioning.md) izler; eski kanıtlar yeniden numaralanmaz.
