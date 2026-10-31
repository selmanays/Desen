---
type: implementation
status: current
scope: desen-app
---

# Yayın ve geliştiriciye aktarım

Publish kayıtlı bir tasarım revision'ını değişmez sürüm olarak yayımlar. Geliştirici bu kaynağı normal CLI ile kendi reposuna çeker ve backend'ini `bindings.json` ile bağlar. Designer history yayına veya geliştirici çekişine girmez.

## 31 Ekim — 72 dosyalı yerel teslim

Yeni kontroller 897 sıradan authoring komutundan üretildi; son aday 212 arayüz kontrolünün test ettiği72 dosyayla byte/mod eşti. Gerçek hesap GET/r2322 → guarded Save/r2323 → normal Publish201 → register → ilk pull → check tamamlandı. Registry’nin verdiği gerçek sürüm0.5.4, yayın SHA-256 `0a21480b00916f16af6454f919cfb12582b40a75e54bb1fb78615ae46df3ec1d`dir. Publish’in tek kaynak farkı `package.dsn` sürümüdür; bu canonical metadata gerçek guarded Save/r2324 ile tasarımcı kaydına da işlendi. Yayın tekrarlanmadı. [Save ve Publish sınırı](../artifacts/ai-design-migration/architecture-contract-sdk052-final897-checked-20261031/publish-existing-r2323-actual1/outcome-classification.json), [gerçek CLI çekişi](../artifacts/ai-design-migration/architecture-contract-sdk052-final897-checked-20261031/canonical-and-normal-pull-actual1/receipt.json).

Normal pull’un72 dosyası yayına birebir eşliği ve CLI check sonrası tüketiciyle atomik değiş tokuş edildi; önceki66 dosya recovery konumunda tutuldu. 29 action binding’inin gerçek byte’ları korundu. SDK0.5.2 backend/registry ve frontend mevcut8000’de çalışır; son frontend geçişi backend PID’sini ve taze hesap oturumunu korudu. Docs/Run servislerinin kaynak/asset kimlikleri değişmedi. [Tüketici değişimi](../artifacts/ai-design-migration/architecture-contract-sdk052-final897-checked-20261031/canonical-and-normal-pull-actual1/consumer-exchange.json), [gerçek8000 makbuzu](../artifacts/ai-design-migration/architecture-contract-sdk052-final897-checked-20261031/runtime-activation1/final-active-receipt.json). Public deploy, son tam kapı veya insan kabulü değildir.

## 26 Ekim yerel aktarım

Ortak agent arayüzü 57 dosyayla normal Publish → register → pull yolundan 0.5.0 oldu. Yayın metadata’sının gerçek Save/r2316 kaydı ve taze kaynak okuması yapıldı; 29 action binding’i korunarak native CLI check geçti. [Makbuz](../../../artifacts/claude-agent-token-handoff/codex-takeover/s9-delivery/publish-20261026/consumer-pull-receipt.json) yayımlanan ve çekilen kaynağı bağlar. Bu yerel yayın public deploy veya insan kabulü değildir. Aynı yayımlanmış kaynakla ayrı [son App kapısı](../artifacts/ai-design-migration/shared-agent-s9/published-app-gate-9/receipt.json) da `check: ok` verdi.

## App işlemi

Önce gerçek Save başarı makbuzu alınır. Publish seçilen revision'ı ve projenin hedeflerini kullanır. Hedef seçimi hesap metadata'sında saklanır; kaynak tasarımın içine platforma özel dal eklenmez. Başka revision veya hedef seçimi eski yayını değiştirmez.

Dört görünür seçim Web, macOS app, kurulu çalıştırıcı için macOS paketi ve iOS app'tir. Registry yayını yalnız seçilmiş platformların build'lerine sunar. Makbuz kimlik/sürüm ve geliştirici Copy command'ını taşır; özel veya yerel registry varsa gerçek `--registry` adresi komutta kalır. Kopyalama genel `copy` action'ıdır.

Native çıktının kaynak arşivi ikinci kullanıcı tıklamasıyla indirilir. Geliştirici kendi bindings ve imzasıyla genel `desen-bundle` aracında bağımsız `.app`, `.desen` veya iOS uygulaması hazırlar. Geliştirme imzalı iOS çıktısı App Store/TestFlight kabulü değildir. [Genel platform kararı](../.desen/sdk/docs/decisions/native-shell-publication.md) geliştirme ve insan kanıtının sınırını taşır.

## Tüketici repo

```text
uygulama/
  desen.package/       # yayımlanmış kaynak
  bindings.json        # geliştiricinin backend eşlemesi
  src/                 # varsa geliştiricinin sunucu kodu
```

İlk pull kaynak ile boş bağlantı iskeletini alır; backend veya kayıtlı build zorunlu değildir. Geliştirici bağlantıları doldurup check eder, gerçek bindings byte'ları ve engine için build kaydı yapar. Sonraki pull uyumlu en yeni yayını seçer, binding byte'larını korur ve yerel kaynak değişikliğini ezmez. Public workflow (`apps/desen-docs/content/workflow.md`, ayrı uygulama reposu) komutların tek kullanma rehberidir.

Kurulu shell registry tanımlamışsa aynı build bilgisiyle açılışta uyumlu kaynak sorgular; eski build yeni binding isteyen yayına geçmez. Bu destek otomatik GitHub PR'ı veya bütün ürünü kendiliğinden deploy etme anlamına gelmez. Repo çekişi ile kurulu uygulamanın runtime güncellemesi farklı işlemlerdir.

App'in kendi arayüzü de aynı Save/Publish/pull yolunu kullanır; tüketici package'ı elle ikinci tasarım olarak geliştirilmez. [İnsan kabulü](human-run.md) ve [testler](tests.md) gerçek sonuçları ayrı tutar.

## Canlı checkpoint istemci bağlantısı

Yeni App contract’ının `ai-start.preference` alanı developer binding’de `params: {"preference": "header:Prefer"}` olarak HTTP başlığına taşınır; tasarım `desen-checkpoints` değerini gönderir. Static action header biçimi kullanılmaz. `ai-applied` gerçek `/app/v1/ai/designs/{job}/applied` POST’una bağlanır. [Yerel üretici](../scripts/bindings.py) bu eşlemeleri ve mevcut auth/error yollarını birlikte üretir; normal CLI check contract uyumunu doğrular. Bu developer binding değişikliği tasarımı consumer içinde elle yazma izni değildir.
