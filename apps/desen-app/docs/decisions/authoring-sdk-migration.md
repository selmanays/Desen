---
type: decision
status: current
scope: desen-app
---

# AI için kaynak SDK bağlantısı

App backend genel authoring ve agent yeteneklerini kendi koduna kopyalamaz; sürüm ve hash ile sabitlenmiş kaynak SDK’yı tüketir. Güncel pin 0.4.0’dır. Ortak agent hattının App entegrasyonu ve son App doğrulaması ayrıca tamamlanır; tüketici tasarımı yalnız gerçek Save → Publish → pull ile değişir.

## Önceki yerel teslim — 22 Ekim 2026

- SDK 0.2.0; arşiv 8.361.095 byte, yalnız birinci taraf Desen kaynakları.
- Kaynak SHA-256: 6c87ff8c742e5dcb052e2ab3a876871854ea1da16911a25cc94a01237ac7e73a.
- Kurulu içerik SHA-256: cef6208fbf46e7ae598ff73ddf331aed940849ebf51b119fbc417ab75cdb65f3.
- Arşiv SHA-256: 0b80822ad4af478c658720c6fb60870ffe35b0e6a2c03098412fbc3de4dfe09e.
- Hedef yalnız App içindeki .desen/dependencies/source-cef6208fbf46e7ae598ff73ddf331aed940849ebf51b119fbc417ab75cdb65f3; .desen/sdk yönetilen alias olur.
- Atomik pin aracı App manifest yollarını, desen-source.lock.json ve desen-source.json provenansını aynı işlemde yeniler. Arşiv bütün dosya hash/byte envanterini taşır; bootstrap --verify doğrular.

Kurucu 22 Ekim’de yerel SDK kurulumunu açıkça onayladı. Atomik pin güncellemesi tamamlandı; bootstrap --verify bütün envanteri doğruladı. App Cargo.lock önceden onaylanmış auth bağımlılıklarıyla offline üretildi; yeni bağımlılık çözümlemesi ve App kapısı ayrıca sınanıyor. Ağ indirmesi veya global kurulum yapılmadı. Daha önce onaylanan App-only OpenID Connect kütüphane sınırı [ayrı karardadır](ai-auth-dependencies.md). Kurulumun kendisi App kapısı veya canlı sağlayıcı başarısı değildir. [AI sözleşmesi](../ai-providers.md), [arayüz ve gerçek tasarım teslimi](../ai-design.md).


## Güncel yerel pin — 25 Ekim 2026

Kurucu mevcut SDK 0.3.0 arşivinin kurulmasını ana Codex sohbetinde açıkça onayladı. Codex kurulumu tamamladı; yerel `bootstrap-sdk.py --verify` tüm dosya envanterini ve yönetilen alias’ı doğruladı.

- Arşiv: `desen-source-sdk-a05c7ab020d87c832629dd0e749366ab136e88cdcc83e14a0241a665d7114869.tar.gz`; 8.661.794 bayt.
- Arşiv SHA-256: `b6eb41d43f2acf1fdb187226bd2d3ac51a864d2ad9fe1a894838a23227d25406`.
- Kaynak SHA-256: `735d043ae26c63ba0f2d00cfab39e946c90dfaace8f8a17fe54ed7b7c80068a2`.
- Kurulu içerik SHA-256: `a05c7ab020d87c832629dd0e749366ab136e88cdcc83e14a0241a665d7114869`.
- App’in `.desen/dependencies/source-a05c7ab020d87c832629dd0e749366ab136e88cdcc83e14a0241a665d7114869` kaynağı değişmez; `.desen/sdk` bu kuruluma işaret eder.

Cargo kilidi offline güncellendi; yalnız 10 Desen bağımlılığının sürümü 0.2.0’dan 0.3.0’a geçti. 243 üçüncü taraf paket kaydı birebir korundu. Ağ indirmesi, global kurulum veya kullanıcı verisi taşıması yapılmadı. Bu pin tek başına S8/S9 entegrasyonu, tam App kapısı veya canlı kabul değildir; bunlar hâlâ açıktır. Önceki 0.2.0 teslimi ve ham kanıtları korunur.

## 0.4.0 yetenek teslimi — 25 Ekim 2026

Kurucu somut ilk 0.4.0 arşivini ayrıca onayladı. Bu arşiv App’e kuruldu; bootstrap verify 668 dosyayı ve alias’ı doğruladı. Arşiv `desen-source-sdk-f7ec117c50beacc7669002f5ad12482e59f7afae796cfbc287126836df2c2acd.tar.gz`, SHA-256 `16f7840d6bc6504e67d2e717f79b7189c226586b6553e7831eef01c302da8c2e`, 8.702.391 bayttır. Native token alt-değer referansı, genişletilmiş DTCG ve history yeteneklerini taşır. Kurulu içerik kimliği dosya adındaki `f7ec…`dir; kaynak ve önceki SDK’lar yerinde düzenlenmez.

Offline Cargo güncellemesi yalnız 11 yerel Desen paketini 0.3.0’dan 0.4.0’a taşıdı; 243 üçüncü taraf kaydı birebir eşittir. Bu kurulum tam App kapısı veya canlı UI kabulü değildir. Tanı tablosu mesajı da yenilenmiş ayrı `8ee67625…` arşivi henüz kurulmadı; ona ilişkin somut soru bekler. Framework son kapısı o yeni kaynak için geçti, bu ilk kurulu arşive otomatik tam kaynak eşliği iddia edilmez.
