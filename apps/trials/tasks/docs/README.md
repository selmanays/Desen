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

## Scripts ve tools yerleşimi

Önce kaynak sahibi seçilir; bu uygulamanın işi kendi reposunda kalır. `scripts/` repo iş akışının kurulum, başlatma ve kontrol girişlerini, küçük yerel koruyucuları ve önkoşullarını taşır. Uzmanlaşmış yeniden kullanılabilir araç kodu `tools/` içindedir: mevcut `tools/<konu>/` ailesi kullanılır; birlikte çalışan araçlar test, destek modülü, veri ve belgeleriyle gruplanır. Uygun ailesi olmayan tek bağımsız araç doğrudan `tools/` altında kalabilir; sırf araç olduğu için alt klasör açılmaz. Yalnız o aracı derleyen veya sınayan yardımcı yanında kalır. Dil, uzantı ve uzunluk yer seçme ölçütü değildir; sırf düzen için boş klasör veya ince sarmalayıcı eklenmez. Yeni dosyadan önce mevcut sahip ve README incelenir; taşıma çağıranları, belgeleri ve ilgili kontrol kapısını birlikte günceller. [Yerel AGENTS](../AGENTS.md#scripts-and-tools-placement) ayrıntılı kuraldır; üst checkout veya kardeş uygulama aranmaz.

Yerel bilgi görünümünde kararlar, açık işler ve kabul bekleyenler de seçilebilir. İsteğe bağlı `work`/`acceptance` alanlarının değerleri ve bakım kuralı [yerel AGENTS](../AGENTS.md) içinde tanımlıdır; yalnız plan olan belge otomatik açık iş, agent testi insan kabulü sayılmaz.
