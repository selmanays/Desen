---
type: index
status: current
scope: desen-app
---

# Desen App bilgi haritası

Agentlar her yeni oturum ve kullanıcı mesajında Obsidian üzerinden bu kasada belge keşfi ve okuma yapar; ilgili değişikliği belgesine işler ve geri okur. Bu zorunlu akışın bağımsız komutları [yerel AGENTS'tedir](../AGENTS.md). Araç erişiminin kurulmuş olması, kullanıldığı anlamına gelmez.

Bu kasa tasarımcı ürününü anlatır: editör arayüzü, hesap projeleri, kayıt/yayın, operasyon ve kabul. Dil ve genel motor kuralları [Desen kasasındadır](../.desen/sdk/docs/README.md). App aynı genel altyapının sıradan tüketicisidir.

**21 Ekim sürüm kimliği dönüşümü.** Bu belgedeki tarihli Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](../.desen/sdk/docs/records/development-version-migration/README.md) eski kimlikleri korur.

Etkin ürün sürümleri kurucu ilgili ürün için açıkça istemedikçe `0.` ile başlar. [Yerel agent kuralı](../AGENTS.md) üst checkout gerektirmez; aşağıdaki “sürüm 1/2” adları tasarım aşamasıdır, resmî ürün dağıtımı değildir.

| İhtiyaç | Yetkili belge |
| --- | --- |
| Başlatma ve repo yapısı | [Uygulama README](../README.md) |
| Bugünkü düzenleme arayüzü | [UI kapsamı](version-1.md) |
| Hesap, proje, Save/history ve import | [Hesaplar](accounts.md) |
| AI hesapları ve backend sözleşmesi | [AI sağlayıcıları](ai-providers.md) |
| AI tasarım arayüzü ve Save/Publish/pull | [AI tasarımı](ai-design.md) |
| Token ölçümleri ve sağlayıcı limitleri | [AI kullanımı](ai-usage.md) |
| Publish hedefleri ve geliştiriciye aktarım | [Yayınlama](publishing.md) |
| Kalan kodsuz davranış hedefi | [Sürüm 2 planı](version-2.md) |
| Hangi test neyi kanıtlar? | [App testleri](tests.md) |
| Kurucunun manuel denemesi | [İnsan koşusu](human-run.md) |
| Yerel ve canlı servis işlemleri | [Dağıtım/storage](deployment.md) |
| Property kontrol biçimleri | [Üretilen katalog](property-controls.md) |
| Eski aşamalar | [Sürüm 2 aşama arşivi](archive/version-2-stages.md), [0.1.0-dev.9](releases/beta9.md), [0.1.0-dev.11](releases/beta11.md) |

Düzenlenebilir proje backend storage'ındadır. Repo kökündeki [desen.package/](../desen.package/) normal Publish → pull ile alınmış yayımlanmış tüketici kaynağıdır; designer history içermez. Esas tasarım gerçek App Save akışıyla değiştirilir. [Sahiplik kararı](../.desen/sdk/docs/decisions/source-and-knowledge-architecture.md) bu ilişkiyi tanımlar.

[Bilgi görünümü](knowledge.base) tür ve duruma göre listeler. [Belge standardı](../.desen/sdk/docs/documentation.md) ile metadata, bağlantı ve kanıt kuralları ortaktır. Obsidian açıkken [yerel AGENTS'in](../AGENTS.md) CLI/MCP akışı uygulanır; Markdown dosya yedeği yalnız oradaki gerçek erişim koşullarıyla kullanılır; monorepo Obsidian sarmalayıcısı bağımsız App'in zorunlu bağımlılığı değildir.

## Scripts ve tools yerleşimi

Önce kaynak sahibi seçilir; bu uygulamanın işi kendi reposunda kalır. `scripts/` repo iş akışının kurulum, başlatma ve kontrol girişlerini, küçük yerel koruyucuları ve önkoşullarını taşır. Uzmanlaşmış yeniden kullanılabilir araç kodu `tools/` içindedir: mevcut `tools/<konu>/` ailesi kullanılır; birlikte çalışan araçlar test, destek modülü, veri ve belgeleriyle gruplanır. Uygun ailesi olmayan tek bağımsız araç doğrudan `tools/` altında kalabilir; sırf araç olduğu için alt klasör açılmaz. Yalnız o aracı derleyen veya sınayan yardımcı yanında kalır. Dil, uzantı ve uzunluk yer seçme ölçütü değildir; sırf düzen için boş klasör veya ince sarmalayıcı eklenmez. Yeni dosyadan önce mevcut sahip ve README incelenir; taşıma çağıranları, belgeleri ve ilgili kontrol kapısını birlikte günceller. [Yerel AGENTS](../AGENTS.md#scripts-and-tools-placement) ayrıntılı kuraldır; üst checkout veya kardeş uygulama aranmaz.

Yerel bilgi görünümünde kararlar, açık işler ve kabul bekleyenler de seçilebilir. İsteğe bağlı `work`/`acceptance` alanlarının değerleri ve bakım kuralı [yerel AGENTS](../AGENTS.md) içinde tanımlıdır; yalnız plan olan belge otomatik açık iş, agent testi insan kabulü sayılmaz.
