---
type: guide
status: current
scope: desen-app
---

# App operasyonu ve kalıcı storage

Bu rehber App'in yerel servislerini, kalıcı verinin sınırını ve güvenli geçiş yolunu anlatır. Tasarım kaydı gerçek App Save akışından gelir; servis taşıması geçmişi yeniden üretmez. Public dağıtım, npm yükleme ve Git push yerel düzenleme izninden ayrı adımlardır.

**21 Ekim sürüm kimliği dönüşümü.** Bu belgedeki tarihli Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](../.desen/sdk/docs/records/development-version-migration/README.md) eski kimlikleri korur.

## 4 Kasım — A8 normal teslimi

SDK0.9.1/wire7 ile normal opt3/LTO/codegen1/panic-abort App backend0.6.0, CLI0.9.1 ve registry0.9.1 aynı8000 composite profile’a teslim edildi. Proxy ve Docs/Run/content yeniden başlatılmadı. Son gate kaynağına bağlı normal program/Wasm ve bütün Web asset hash’leri, gerçek PID/start/UID/cwd/listener sahipliği ve veri kesimi [upstream makbuzundadır](../../../artifacts/claude-agent-token-handoff/codex-takeover/a8-closure-20261103/activation/receipt.json). Consumer72/binding29 ve kalıcı altı owner kökü korunur; Save/Publish veya history elle değiştirilmedi. Yeni bellek oturumları normal yeniden giriş gerektirir; oturum sürekliliği iddia edilmez. Yerel normal demo/browser smoke tamamlandı; bu public deployment veya fiziksel insan kabulü değildir.

## 3 Kasım — A7 normal teslimi

SDK0.8.0’a bağlı normal opt3/LTO/codegen1/panic-abort App backend0.6.0, CLI0.8.0 ve registry0.8.0 aynı8000 composite profile’a teslim edildi. Proxy ve Docs/Run/content süreçleri yeniden başlatılmadı. Kesin PID/start/UID/cwd/executable hash ve listener sahipliği, son kaynak/SDK/Wasm eşliği ve tam font notice HTTP MIME/hash kontrolü [upstream teslim makbuzunda](../../../artifacts/claude-agent-token-handoff/codex-takeover/a7-closure-20261103/activation/receipt.json) bağlıdır. Consumer72/binding29 ve kalıcı App/registry/distribution veri kökleri korunur; Save/Publish veya history elle yazılmadı. Normal başlatıcı tam `THIRD-PARTY-NOTICES.txt` dosyasını da kopyalar. Bu yerel teslim public deployment veya fiziksel insan kabulü değildir.

## 3 Kasım — A6 normal 0.7.0 çalışma programları

SDK/CLI/registry0.7.0 ve bağımsız App backend0.6.0, mevcut8000 proxy’si üzerinden etkinleştirildi. [Normal derlemeler](../../../artifacts/claude-agent-token-handoff/codex-takeover/a6-closure-20261102/normal-runtime-2/receipt.json) son App/SDK kaynağıyla eş; [bileşik geçiş](../../../artifacts/claude-agent-token-handoff/codex-takeover/a6-closure-20261102/activation/receipt.json) yalnız App frontend/backend ve registry’nin mevcut8080/8081/8083 rollerini değiştirdi. Eski proxy, Docs/Run/content süreçleri ve portlar korundu. Gerçek HTTP’de14 runtime dosyası ile önceki paket/binding baytları eş, oturumsuz projeler401 ve install200’dür. Bu geçiş tasarım Save/Publish veya fiziksel insan kabulü değildir.

Gelecek durdurma/yeniden başlatma, [yeni üç sürecin sahiplik kaydı](../../../artifacts/claude-agent-token-handoff/codex-takeover/a6-closure-20261102/activation/replacement-ownership.json) ile korunan proxy/diğer üç rolü birlikte ele almalıdır; eski supervisor’ın emekli child listesi yeni üç PID’yi sahiplenmez. Backend’in bellek oturumları normal yeni giriş ister; kalıcı hesap/proje/history/private kökleri güncel veriyle korundu. Geçiş öncesi altı veri sahibinin doğrulanmış kesimi mevcut SD üzerindedir; disk kaybına karşı ayrı cihaz koruması değildir. Son repo dışı kanıt kesimi [kapanış kaydından](../../../artifacts/claude-agent-token-handoff/codex-takeover/a6-closure-20261102/closure.json) izlenir.

## 2 Kasım — Mevcut yerel profilin yeniden başlatılması

A3 kontrolünde8000 ve aynı profilin bütün iç portları kapalıydı. Yeni derleme veya SDK olmadan, önceki etkinleştirmenin SHA'sına eş mevcut `portfolio-sd-normal053-2.json` profili ve üç doğrulanmış normal program yeniden başlatıldı. `/demo`200, oturumsuz `/app/v1/projects`401 ve `/install.sh`200 döndü; [başlatma kaydı](../artifacts/ai-design-migration/a3-closure-20261102/normal-restart.json) yeni süreç sahipliğini taşır. Kullanıcı tasarımı/history elle yazılmadı. Bu HTTP erişim kontrolü yeni fiziksel tarayıcı veya A3 hesabında canlı kullanıcı mutasyonu değildir; backend bellek oturumu normal giriş ister.

## 1 Kasım — SD üzerindeki son yerel programlar

Kaynak çalışma alanı `/Volumes/Untitled/Projects/Desen/workspace`, canlı veri sahipleri aynı Desen alanındaki `primary` altındadır. SDK/CLI/registry0.5.3 ve App backend0.6.0 normal profilleri mevcut8000 zincirinde etkinleştirildi; Docs/Run/content üreticileri değiştirilmedi.14 web asset'i,72 tüketici dosyası ve29 binding gerçek HTTP yanıtlarıyla eşleştirildi. [Etkinleştirme ve veri kesiti](../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/normal053-activation2/receipt.json). Program değişimi yeni Save/Publish veya history düzenlemesi değildir. Sunucu belleğindeki hesap oturumlarının yaşam döngüsü aşağıdakiyle aynıdır.

### 1 Kasım — Kart yeniden bağlandıktan sonra süreç yenileme

Kartın ayrılmasıyla eski App frontend/backend ve registry süreçlerinin çalışma dizini ile log tanıtıcıları geçersiz kaldı; gerçek HTTP istekleri zaman aşımına uğradı. Yalnız bu üç süreç aynı doğrulanmış 0.5.3/0.6.0 programlarla, aynı port/veri köklerinde yeniden açıldı; port8000 proxy ve Docs/Run/content süreçleri korunur. Taze `/demo`200, oturumsuz `/app/v1/projects`401 ve `/install.sh`HEAD200 doğrulandı ([makbuz](../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/completion-audit-20261101/live-sd-registry-rebind1/http-verification.json)). Backend yenilenmesi bellek oturumunu kapattı; kalıcı hesap/proje/history operatör tarafından düzenlenmedi.

Dış portföyün `target/development/portfolio-sd-normal053-replacements.json` kaydı üç yeni PID ile başlangıç zamanını taşır. Sonraki kontrollü servis geçişi bu kaydı da kimlik kontrolüyle ele almalıdır; eski proxy'nin child listesi yeni süreçlerin sahibi değildir. Bu bir yeni SDK veya tasarım yayını değildir.

## Yerel çalışma

App kökünden `sh scripts/web.sh` arayüzü ve kendi geliştirme hesap/registry API'lerini 8000 adresinde sunar. Başlatıcı yalnız kilitli kendi SDK kurulumunu ve kendi `target/` alanını kullanır; üst checkout veya komşu uygulama aramaz. Agent ve kurucu aynı etkin sunucuyu kullanır; yeni UI portu açılmaz. Native macOS/iOS başlatıcıları hesap işlemleri için bu servisleri kullanır.

Bu rehberdeki `storage/`, `.private/`, `.local/`, `target/` ve `artifacts/` yolları App reposunun köküne göredir. App başka bir dizine taşındığında bu yollar da onunla birlikte kalır; aşağıdaki adlardan iç içe bir `apps/desen-app/` dizini oluşturulmaz.

| App içindeki göreli alan | İçerik / bağımsız yapılandırma |
| --- | --- |
| `storage/` | Hesaplar, projeler ve designer history; `DESEN_APP_STORAGE_ROOT` |
| `.local/registry/storage/` | Varsayılan geliştirme registry'sinin değişmez yayın, sahiplik ve build kayıtları; `DESEN_REGISTRY_STORAGE_ROOT` |
| `.local/registry/.private/registry-token` | Varsayılan geliştirme registry'sinin özel token'ı; `DESEN_REGISTRY_TOKEN_FILE` |
| `.local/distribution/storage/` | Varsayılan geliştirme CLI teslimleri; `DESEN_DISTRIBUTION_STORAGE_ROOT` |
| `.private/authoring-cookie.jar` | Yerel authoring aracının özel cookie jar'ı |
| `artifacts/` | App'e ait korunacak kaynak/kanıt manifestleri ve sabitlenmiş programlar |
| `target/` | App'in yeniden üretilebilir build ve hazırlık cache'i |

Tek `DESEN_STORAGE_ROOT` kullanılmaz; App, registry ve teslim kökleri bağımsız seçilir. Dış portföy ayrı servisleri açıkça bağlayabilir: `DESEN_REGISTRY_STORAGE_ROOT=<registry-repo>/storage/`, `DESEN_REGISTRY_TOKEN_FILE=<registry-repo>/.private/registry-token` ve `DESEN_DISTRIBUTION_STORAGE_ROOT=<distribution-repo>/storage/`. Buradaki `<registry-repo>` ve `<distribution-repo>` operatörün seçtiği mutlak repo yollarıdır; App bunları keşfetmez. `DESEN_APP_STORAGE_ROOT` verilirse o da seçilen App veri dizinini doğrudan gösterir. Sabitlenmiş SDK kaynakları runtime verisi tutmaz ve bu amaçla değiştirilmez. Kod bağımsızlığı için kullanıcı verisi yeniden taşınmaz.

Hesap oturumları ve indirme grant'ları sunucu belleğindedir; kalıcı session dosyası yoktur. Çıkış oturumu iptal eder; sunucu yeniden başlayınca yeniden giriş gerekir. Kalıcı hesap kaydı oturumla aynı şey değildir.

## Hesap projesinin göreli düzeni

Varsayılan App veri kökü, bu repo içindeki `storage/` dizinidir. `DESEN_APP_STORAGE_ROOT` seçilirse aynı alt düzen doğrudan seçilen dizinde bulunur.

```text
storage/
  auth/accounts/<email-sha256>.json
  accounts/<account-id>/
    projects/<project-id>/
      desen.package/
      history/
    metadata/<project-id>.json
    adoptions/<project-id>.json
```

Metadata name ve varsa publish targets taşır. Adoption makbuzu kaynağın ve metadata'nın hash'ini, aktarılan revision'ı saklar. Bunlar tasarım paketine veya geliştirici pull'una girmez. Hesap/proje kimlikleri fiziksel kökten bağımsızdır; backend genel `desen-store` kullanır. Dizin/dosya özel izinleri korunur.

Uzak veya soğuk depolama sağlayıcısı bugün uygulanmış değildir. Mevcut sınır, kimliği yola bağlamamak ve fiziksel kökü yapılandırılabilir tutmaktır. History saklama/budama politikası bu geçişle değişmez.

## Taşıma ve geri dönüş

1. Yazmaları yapan servisleri kontrollü durdur ve hesap/registry/sahiplik verisinin tutarlı özel kopyasını koru. Kaynak/HEAD/fark kimliği ve dosya hash manifesti kaydet; sırları loglama.
2. Store açılışının kurtarma yazması yapabileceğini hesaba kat; ilk denetimi aktif veride değil kopyada yap.
3. Mevcut servis verisini sahibinin yeni köküne dosya/hash, özel izinler, hesap/proje kimlikleri ve metadata korunarak taşı; bu işlem hesap projelerini yeniden oluşturmaz. Tam revision zinciri ve object/source byte'larını da doğrula. Ayrı bir kayıtlı projeyi ilk kez hesaba almak gerekiyorsa [adopt-project](accounts.md#geçmişi-koruyan-operatör-aktarımı) kullanılır; mevcut hesap kökünü fiziksel taşımak onunla karıştırılmaz.
4. Tamamlanmış hedefi doğrulamadan etkin yapılandırmayı değiştirme. UI kaynak importunu history migration yerine kullanma. Çatışan hedef üstüne yazılmaz; makbuz aynı veriyle tekrar doğrulanabilir olmalıdır.
5. Yeni kökten açma/history/Save ve yayın-pull uyumunu dene. Kaynak store ve kurtarma yedeği kabul kapanana kadar korunur. Pinned SDK'nın ve ilgisiz kaynakların değişmediğini ayrıca doğrula.

Yeni kayıt geldikten sonra rollback eski veri yedeğini etkinleştirmez. Son storage korunur; yalnız kod/yapılandırma geri alınır. `target/` toptan silinmez; eski klasörün taşındığı ve hiçbir servis/derleyicinin kullanmadığı doğrulanmadan temizlik yapılmaz. `.private/recovery/` korunur.

## 31 Ekim SD çalışma alanı

Kurucunun isteğiyle aktif kaynak `/Volumes/Untitled/Projects/Desen/workspace`, canlı veri ve ortak Git deposu aynı alanın `primary/` klasöründedir. Kartın ExFAT bölümü silinmeden APFS disk görüntüsü kullanıldı; özel izinler, kaynak, history ve sembolik bağlantılar korunur. Eski yollar küçük uyumluluk bağlantılarıdır; PRIMARY kaynak kodunun ikinci yazıcısı değildir.

31 Ekim 19:35 İstanbul’da aynı 8000 servisi yeni kanonik yollarla açıldı. Altı gerçek programın yolu/hash’i, arayüz paketi, 29 binding ve 14 web varlığı önceki byte’larla eşleşti; [makbuz](../artifacts/ai-design-migration/sd-relocation-20261031/runtime.json). Kurulu SDK tekrar kurulmadan yeni App kökünde doğrulandı. Yeni Save/Publish veya elle history yazımı yapılmadı. Bellek oturumları yeniden giriş ister; hesap/proje verisi bununla silinmez. Aktif kaynak, PRIMARY veri/Git deposu, yedekler ve diğer beş çalışma ağacı içerik/hash/boyut/izin/link ve ek dosya metadatasıyla doğrulandı. 31 Ekim 20:22 İstanbul’da SSD’deki doğrulanmış kopyaların yükü kaldırıldı; gerçek boş alan 10,2 GB’den 48,8 GB’ye çıktı. Boş ve salt okunur beş klasör yalnız açık yardımcı süreçlerin eski çalışma dizinini korur; kaynak/cache/veri kopyası değildir. Küçük kritik hesap/proje kurtarma kesiti iç SSD’de ayrıca korunur. Yedeklerin geri kalanı aynı SD karttadır; kart kaybına bağımsız koruma sayılmaz.

Kart yeniden bağlandığında `Projects/Mount Desen.command` çalışma alanını açar. Gizli `.DesenWorkspace.sparsebundle` asıl APFS alanıdır; geçici arşiv değildir. CLI kasa kaydının görünür adı yerine bu App’in gerçek `docs/` klasörüne ait tek kimliği seçilir; dönen mutlak yol aynı fiziksel klasörle karşılaştırılır. [Yerel AGENTS](../AGENTS.md) akışı monorepo aracına veya SDK snapshot’ına bağımlı değildir. Bu taşıma önceki tam testleri yeniden çalışmış sayılmaz; son kapılar ayrıca kapanacaktır.

## 25 Ekim geliştirme geçişi

Normal App backend 0.5.0, CLI/registry/web SDK 0.4.0 aynı 8000 profilinde etkinleştirildi. Üç release build opt3/LTO/codegen1/panic-abort ile geçti; 207 App girdisi build önce/sonra aynı kaldı ([normal runtime](../artifacts/ai-design-migration/shared-agent-s9/normal-runtime-1/manifest.json)). Backend pini `a604239d…ac22`, CLI `b8e00d63…90b1`’dir. Bu test-unwind çalıştırıcısı değildir.

[Kontrollü aktivasyon](../artifacts/ai-design-migration/shared-agent-s9/activation-1/activation.json) supervisor 80630→6486’yı, altı gerçek argv’yi ve yedi mevcut listener’ı doğruladı. Yalnız backend, registry ve App CLI/web kaynakları değişti; Docs/Run komutları, provider/private CLI yolları ve üç veri kökü korundu. App’in 6157 ve registry’nin 212 alt envanter girdisi başlangıçtan sonra yedekle byte/path/mode eşit kaldı. Ayrı App/registry snapshot’ları native clone ve bağımsız verify ile alındı; aynı SSD korumasıdır.

26 Ekim normal insan girişi doğrulandı. Eski SDK 0.2 Publish422 reddi tarihsel kaldı: yeni normal runtime gerçek Publish201 ile 0.5.0 üretti; yayın metadata’sı Save/r2316 ve fresh GET ile korundu. Normal register/pull sonrasında consumer 57 yayın dosyasına eşit ve 29 binding üreticiyle aynıdır ([teslim](../../../artifacts/claude-agent-token-handoff/codex-takeover/s9-delivery/publish-20261026/consumer-pull-receipt.json)). Sunucu yeniden başlatılmadı. Gerçek metadata API’si ChatGPT için 7, Claude için 3 model döndürdü; inference başarısı veya insan kabulü sayılmaz. Son App kapısı 26 Ekim 12:20:40Z / 15:20:40 İstanbul’da `check: ok`: 437 geçti/0 hata/12 mevcut ignore, `app_web` 177 geçti ([makbuz](../artifacts/ai-design-migration/shared-agent-s9/published-app-gate-9/receipt.json)). Giriş sonrası toolbar/model/Ayarla/sohbet/token kontrolleri gerçek tarayıcıda geçti; yeni inference veya insan kabulü iddiası yoktur.

Native authoring mutasyonları belgelenmiş `Origin` veya `X-Desen-Client: native` başlığı ister. Başlıksız ilk Save erken preflight kapanışı nedeniyle proxy 502 verdi; taze GET’in r2314/53 dosya kaldığı doğrulandıktan sonra doğru Origin ile ayrı r2315 Save yapıldı. Bilinmeyen cevapta yazılmadığı varsayılmaz ve kör retry yapılmaz. Eski başarısız makbuzlar korunur.

Etkin profil `target/desen-app/bindings.json` dosyasını sunar. Yeni normal pull’dan sonra yalnız tüketici bindings’ini kontrol etmek yetmez: aynı mevcut bindings üreticisiyle bu runtime dosyası da güncellendi ve gerçek HTTP `/bindings.json` hash’i 29 action’la eş doğrulandı. Sunucu yeniden başlatılmadı ([servis eşliği](../../../artifacts/claude-agent-token-handoff/codex-takeover/s9-delivery/publish-20261026/live-serving-receipt.json)).

### 26 Ekim kesinti ve kurtarma

Son tamamlanmış bakım kontrolü 01:33:59 İstanbul’da `maintenance: ok` verdi. Aday App kapısı kesildi; son sonuç/`check: ok` yoktur ve PASS veya davranış RED’i sayılmaz. Özgün partial log korunur. Yeniden açılışta derleyici kalmadığı doğrulandı; aynı profil/pin ve mevcut yedi portla supervisor 3444 altında servisler açıldı ([kurtarma](../../../artifacts/claude-agent-token-handoff/codex-takeover/recovery-20261026/server-restored.json)). App hesap kaynağının 57 dosyası API adayıyla byte/hash eşit kaldı; history’ye elle yazılmadı. Kurtarma anında normal giriş, gerçek Publish/pull ve son App/canlı kontrol bekliyordu; bunların 26 Ekim teslim sonucu yukarıdadır. İnsan kabulü ayrı kalır. Yeni uzun koşu düşük öncelik/tek derleyici/tek test thread’iyle bütün assertion’ları korur.

## 23 Ekim hesap kotası — 0.4.0

App/backend 0.4.0 aynı 8000’de etkin. Güncel normal backend da71ee04’tür: [release manifesti](../artifacts/ai-design-migration/provider-failures/account-quotas-disconnect-runtime-1/runtime/manifest.json) opt3/LTO/codegen1/panic-abort, 94 girdi ve SDK before/after eşitliğini taşır; tek [aktivasyon](../artifacts/ai-design-migration/provider-failures/account-quotas-disconnect-activation-1/activation.json) supervisor 34199→47824 ile altı süreci yeniledi, yalnız backend executable değişti, Claude yolu ve veri kökleri aynı kaldı. Önceki a50c6037 [manifesti](../artifacts/ai-design-migration/provider-failures/account-quotas-final-runtime-2/runtime/manifest.json) ve [aktivasyonu](../artifacts/ai-design-migration/provider-failures/account-quotas-activation-1/activation.json) tarihli öncüldür; orada backend executable ve --claude-code değeri değişmişti. Portföy portları, diğer programlar ve üç storage kökü aynı kaldı.

Kurucunun açık onayıyla resmî Claude Code 2.1.169 yalnız App .local/tools/claude/2.1.169/ içine, yayıncı hash’leriyle kuruldu. Global CLI değişmedi. get_usage metadata kontrol isteği inference başlatmaz; sürüm/protokol sınırı ve ChatGPT SIWC eksikliği [AI kullanımındadır](ai-usage.md). Normal çalıştırıcı bu App-private yolu açıkça seçer; kurulumun varlığı tek başına launcher ayarı değildir.

Gerçek kaynak Save/r2313→Publish0.4.0→Save/r2314 ve normal pull ile 53 dosyada byte eşittir; mevcut 28 binding/SDK korunur ([teslim](../artifacts/ai-design-migration/ai-account-quotas-modal-resume-1/delivery.json)). Backend yeniden başlatılınca bellek oturumu sona erdi; mevcut tarayıcıda giriş tamamlandı ve [canlı kota modalı](../artifacts/ai-design-migration/provider-failures/account-quotas-live-ui-1/live-ui.json) doğrulandı. da71 etkinleşmesinden sonra [güncel modal](../artifacts/ai-design-migration/provider-failures/account-quotas-disconnect-live-ui-1/live-ui.json) %17/%6 gösterdi. Yeni public dağıtım veya insan kabulü yapılmadı.

## 23 Ekim kullanım ve Claude hazırlığı

App backend ve tüketici tasarımı 0.3.0 aynı 8000’de etkin; SDK 0.2.0 değişmedi. Normal panic=abort 99cb0965 [derlemesi](../artifacts/ai-design-migration/provider-failures/usage-readiness-combined-1/runtime/manifest.json) ve [altı argv/üç HTML/ayrı storage aktivasyonu](../artifacts/ai-design-migration/provider-failures/usage-readiness-activation-1/activation.json) ayrı kayıttır. Gerçek Sonnet iki koşuda, GPT-6.1-Sol bir koşuda App Apply→Saved→fresh reopen geçti; bunlar insan kabulü değildir.

Kullanım modalı gerçek App Save/r2124→Publish0.3→Save/r2125 ile yayımlandı. Normal check/register/pull 53 dosyayı byte eşit aldı; eski 27 binding korunup ai-usage ile 28 oldu ([teslim](../artifacts/ai-design-migration/ai-usage-modal-install-1/installation.json)). Çalışan run komutu package ve target bindings’i istek anında okuduğundan yalnız browser reload yeterliydi; backend/supervisor yeniden başlamadı, mevcut Desen ve sağlayıcı oturumları korundu. Yeni modal gerçek ölçümlerle açıldı ([canlı makbuz](../artifacts/ai-design-migration/ai-usage-modal-install-1/live-ui.json)). Backend restart’ında bellek oturumunun kapanması mevcut davranış olarak kalır.

## 22 Ekim yazarlık/AI runtime’ı

SDK ve App 0.2.0 normal release derlemeleri panic=abort ile tamamlandı; [16 pin’in manifesti](../artifacts/authoring-ai-runtime/manifest.json) beş başarılı build/verify komutunu ve değişmeyen 155 girdiyi kaydeder. Test kapısı ayrı olarak 347 Rust testiyle check: ok verdi.

Dış portföy aynı 8000’de yeni normal programlara geçti. [App HTTP kontrolü](../artifacts/ai-design-migration/normal-runtime-http.json) gerçek 0.2.0 yayınının 51 dosyasını, 27 binding’i ve web pinlerini doğrular. App/Docs/Run için 46 public GET ve 36 runtime varlığı geçti; Docs/Run paketleri, binding’leri ve seçili Docs içeriği önceki baytları korudu. Bu HTTP kanıtı tarayıcı veya insan kabulü değildir.

Geçişten önce yazan altı servis durduruldu; App ve registry ayrı repo dışı snapshot’lara alınıp bağımsız verify edildi. Yeni açılıştan sonra App’in 5020, registry’nin 198 envanter girdisi yedekle tamamen eşit kaldı. Mevcut üç veri kökü, kimlikler ve history yerinde kaldı; bu byte/izin/yol eşliği bütün eski revision’ların yeni anlamsal denetimi değildir. Yedek aynı SSD’dedir. Sunucu belleğindeki oturum sıfırlandığı için normal Desen girişi yeniden gerekir.

## 22 Ekim mimari denetim kapanışı

App'in kendi `sh scripts/check.sh` kapısı 250 Rust testiyle tamamlandı; ilk denemenin biçim hatası düzeltilip başarısız makbuz ayrıca korundu. SDK kaynağı `70d3f170…`, kurulan envanter `26e9957c…` ile sabittir. Üç normal release derlemesi geçtikten sonra CLI, registry, App sunucusu ve web runtime'ı bu App'in `target/architecture-reviewed-normal/` alanına sabitlendi; [manifest](../target/architecture-reviewed-normal/manifest.json) dosya hash'lerini ve gerçek profili taşır.

Bu makinenin dış portföy yöneticisi 8000'de yeni runtime'a geçti. App/Docs/Run sayfaları, 36 runtime varlığı, dört yayının değişmeyen `0.1.1` arşivleri ve Docs içerikleri doğrulandı. Portföy mevcut App/registry/teslim köklerini açıkça seçti; kalıcı veri veya history yeniden taşınmadı ve Save/Publish göçü tekrarlanmadı. Bağımsız App'in varsayılanları yukarıdaki kendi yerel servis kökleridir. Bu tarihli yerel sonuç public dağıtım veya yeni insan kabulü değildir.

## 21 Ekim yerel geçiş kaydı

Dört proje history korunarak hesap backend'ine alındı. App'in gerçek Save/Publish ile `0.0.10`, ardından `0.1.0`/`r0000000000001395` akışları; tüketici pull'ları ve geçmiş ZIP eşliği [tarihli kanıt kaydında](archive/source-architecture-2026-10-21.md) korunur. İlk stdout logunun yanlış replay ile değiştirilmiş olması aynı kayıtta açıkça belirtilir. Ardından kendi tam App kapısı ve normal release runtime doğrulaması [ayrı son aşamada](archive/source-architecture-2026-10-21.md#son-bağımsız-kapı-ve-normal-ürün-runtimeı) tamamlandı; eski koşular geriye dönük başarılı sayılmadı.

### Sahiplik düzeltmesinin tamamlanması

Beş veri/sır konumu kendi sahiplerine taşındı; kaynak/yedek/hedef byte eşliği ve yeni App kökünden dört projenin işlemleri doğrulandı. Eski root storage kaldırıldı, özel kurtarma kopyası korundu. Taşıma sırasında yeni Save veya kaynak değişikliği yapılmadı. Makbuzlar ve önceki native kontrolün kapsamı [ayrı kanıt bölümündedir](archive/source-architecture-2026-10-21.md#sahiplik-düzeltmesinin-tamamlanması).

## Public çalışma

Remote release `/srv/desen/releases/<release>/` altında çalıştırıcıları, normal CLI ile çekilen tüketici paketlerini, ayrı bindings ve teslim dosyalarını taşır. `current` etkin sürümü seçer. Özel hesap verisi ve registry release kökünden ayrıdır. HTTPS proxy'nin public origin sözleşmesi [genel kararda](../.desen/sdk/docs/decisions/live-app-deployment.md), uygulamaya ait dağıtım tarifleri ilgili uygulama alanındadır.

Download capability URL'leri erişim loglarına yazılmaz; reverse proxy `/app/v1/downloads/` yolunda access log'unu kapatır. Bağlantı yalnız tek proje/revision için beş dakika geçerlidir; oturum kapanınca veya hesap kimliği değişince geçersizleşir. İndirme isteği cookie, referrer veya redirect taşımaz.

Remote etkin sürümü bu rehberden varsayma; gerçek servis dosyası, çalışan program hash'i, metadata/response ve tarihli makbuzla doğrula. HTML/runtime hash'lerinin eşleşmesi kullanıcı Save veya insan kabulünün yerine geçmez. Bir arşivin yerelde hazırlanmış olması public upload değildir.

Tarihli sonuçlar: [0.1.0-dev.9](releases/beta9.md), [0.1.0-dev.11](releases/beta11.md), [18–21 Ekim platform kabulü](../.desen/sdk/docs/decisions/native-shell-publication.md). Eski canlı düzen tasarımı [arşivde](archive/live-deployment-design.md) korunur. Yeni taşımanın sonucu kendi kaynak ve kanıt manifestiyle ayrıca kaydedilir.
