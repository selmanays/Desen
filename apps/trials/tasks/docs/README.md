---
type: index
status: current
scope: trials
---

# Tasks bilgi haritası

Bu kasa Tasks denemesinin çalışma sınırlarını ve doğrulama yolunu gösterir. Deneme kendi kaynak, API, bağlantı ve test alanına sahiptir; genel Desen kuralını değiştirmez. API başarısı, henüz desteklenmeyen arayüz aşamalarının tamamlandığı anlamına gelmez.

| İhtiyaç | Yetkili kaynak |
| --- | --- |
| Kurulum, çalıştırma ve test komutları | [Repo rehberi](../README.md) |
| Agentın her mesajdaki Obsidian akışı | [Yerel AGENTS](../AGENTS.md) |
| Bugünkü genel runtime sınırı | [Sabitlenmiş kapsam](../.desen/sdk/docs/engine-scope.md) |
| Dilin kuralları | [Sabitlenmiş dil referansı](../.desen/sdk/docs/language/README.md) |
| Kaynak, bağlantı ve API | [Tasarım](../tasks.desen/), [bağlantılar](../bindings.json), [API](../api/) |

Agent her yeni oturum ve kullanıcı mesajında bu kasayı resmî CLI/MCP ile doğrular, ilgili belgeyi keşfedip okur. Anlamlı değişiklik belgesine aynı aşamada işlenir ve Obsidian'dan geri okunur. Obsidian kapalıysa gerekçeli dosya yedeği kullanılır; açık fakat erişilemeyen uygulama gizlenmez. Bağımsız komutlar yerel AGENTS'tedir; üst repo araçları gerekmez.

`sh scripts/check.sh` bu repo kökünden çalışır; Rust tüketici testleri ve API testleri ayrı iddiaları kanıtlar. İnsan kabulü ayrıca yapılır. API iş verisi bellektedir; desteklenmeyen editor/tasarım aşamaları [repo rehberinde](../README.md) açık kalır. Etkin ürün sürümleri kurucu ayrıca istemedikçe `0.x` kalır.

[Bilgi görünümü](knowledge.base) bu kasanın tür, durum ve sahiplik alanlarını listeler.

Yerel bilgi görünümünde kararlar, açık işler ve kabul bekleyenler de seçilebilir. İsteğe bağlı `work`/`acceptance` alanlarının değerleri ve bakım kuralı [yerel AGENTS](../AGENTS.md) içinde tanımlıdır; yalnız plan olan belge otomatik açık iş, agent testi insan kabulü sayılmaz.
