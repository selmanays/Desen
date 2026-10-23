---
type: index
status: current
scope: core
---

# Kararlar dizini

Karar, neyi ve neden seçtiğimizi söyler. Uygulanma ve test durumu için [kaynak haritasına](../source-map.md) git; tarihte alınmış kararın varlığını bugünkü teslim kanıtı sayma.

| Konu | Yetkili karar |
| --- | --- |
| Ürün ve temel mimari | [Desen ilkeleri](../decisions.md) |
| Kaynak sahipliği, uygulama repoları, storage ve kasalar | [21 Ekim düzeni](source-and-knowledge-architecture.md) |
| App'in sıradan tasarım olması ve genel ürün sınırı | [App kaynak sınırı](app-source-boundary.md) |
| Boş/multi-root Page ve bağımsız template | [Page ile Thing](page-workspaces.md) |
| Kaynak klasörü, tüketici paket ve yayın origin'i | [Paket ve yayın adresi](package-folder-and-publication-origin.md) |
| Genel hareket ve App'in onu kullanması | [Thing taşıma](thing-movement.md), [boyutlandırma](thing-resizing.md) |
| Node/npm gerektirmeyen geliştirici komutu | [Native CLI](native-cli-distribution.md) |
| Native platformlar ve build başına uyumlu yayın | [Shell ve platform yayını](native-shell-publication.md) |
| Canlı servis sınırları | [Canlı dağıtım kararı](live-app-deployment.md); App işlemleri [kendi kasasında](../../apps/desen-app/docs/deployment.md) |
| Ortak agent/yazarlık hattı: IDE ve App aynı hattı kullanacak | [Ortak hat](shared-agent-pipeline.md) |
| Design token'ları ve DTCG değişim biçimi | [Token kararı](design-tokens.md) |

Yeni karar mevcut kararı değiştiriyorsa yerini aldığı kaynağı açıkça bağlar. Ürün belirsizliği teknik tercih gibi çözülmez; [kurucu sorularında](../founder-questions.md) kaydedilir.
