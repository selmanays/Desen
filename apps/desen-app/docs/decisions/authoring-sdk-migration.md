---
type: decision
status: current
scope: desen-app
---

# AI için kaynak SDK bağlantısı

Yeni genel authoring Session ve command serializer eski 0.1.0 SDK’da yoktur. App backend bunları kendi koduna kopyalamaz; upstream yeni 0.2.0 kaynak arşivini tüketir. App backend yeni AI yeteneği için 0.2.0 hazırlanır; tüketici tasarımı ancak gerçek Save → Publish → pull sonrası değişir.

## Hazırlanan yerel teslim

- SDK 0.2.0; arşiv 8.361.095 byte, yalnız birinci taraf Desen kaynakları.
- Kaynak SHA-256: 6c87ff8c742e5dcb052e2ab3a876871854ea1da16911a25cc94a01237ac7e73a.
- Kurulu içerik SHA-256: cef6208fbf46e7ae598ff73ddf331aed940849ebf51b119fbc417ab75cdb65f3.
- Arşiv SHA-256: 0b80822ad4af478c658720c6fb60870ffe35b0e6a2c03098412fbc3de4dfe09e.
- Hedef yalnız App içindeki .desen/dependencies/source-cef6208fbf46e7ae598ff73ddf331aed940849ebf51b119fbc417ab75cdb65f3; .desen/sdk yönetilen alias olur.
- Atomik pin aracı App manifest yollarını, desen-source.lock.json ve desen-source.json provenansını aynı işlemde yeniler. Arşiv bütün dosya hash/byte envanterini taşır; bootstrap --verify doğrular.

Kurucu 22 Ekim’de yerel SDK kurulumunu açıkça onayladı. Atomik pin güncellemesi tamamlandı; bootstrap --verify bütün envanteri doğruladı. App Cargo.lock önceden onaylanmış auth bağımlılıklarıyla offline üretildi; yeni bağımlılık çözümlemesi ve App kapısı ayrıca sınanıyor. Ağ indirmesi veya global kurulum yapılmadı. Daha önce onaylanan App-only OpenID Connect kütüphane sınırı [ayrı karardadır](ai-auth-dependencies.md). Kurulumun kendisi App kapısı veya canlı sağlayıcı başarısı değildir. [AI sözleşmesi](../ai-providers.md), [arayüz ve gerçek tasarım teslimi](../ai-design.md).
