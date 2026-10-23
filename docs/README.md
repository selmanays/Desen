---
type: index
status: current
scope: core
---

# Desen bilgi haritası

Bu kasa Desen altyapısının kurallarını, bugünkü sınırlarını ve karar gerekçelerini toplar. Desen App, Run ve Docs kendi belgelerini kendi uygulama alanlarında tutar. Önce ihtiyacına uyan bağlantıyı aç; tarihçeyi yalnız gerekçe veya kanıt gerektiğinde oku.

## Nereden başlamalı?

| İhtiyaç | İlk kaynak |
| --- | --- |
| Desen neyi hedefliyor? | [Ürün ilkeleri](decisions.md) |
| Dilin temel modeli nedir? | [Dil özeti](language.md), ardından [ayrıntılı spec](language/README.md) |
| Bugün ne çalışıyor, ne eksik? | [Uygulanan kapsam](engine-scope.md) |
| Bir iş için hangi kod ve testi okumalıyım? | [Kaynak haritası](source-map.md) |
| Onaylı mimari/API geliştirme hedefleri ve kalan iş nedir? | [Dört aşamalı plan](architecture-api-plan.md) |
| Dış araç genel belge/editor işlemlerine nasıl bağlanır? | [Yazarlık API sözleşmesi](authoring-api.md), [test durumu](authoring-api-tests.md) |
| Eski authoring/AI çalışması yeni kaynak mimarisine nasıl taşınıyor? | [Taşıma durumu ve sınırları](authoring-ai-migration.md) |
| Nasıl geliştirme ve doğrulama yapıyoruz? | [Mühendislik](engineering.md), [testler](tests.md) |
| Ürün sürümünü ne zaman ve nasıl değiştiriyoruz? | [Geliştirme sürümleme standardı](versioning.md) |
| Bir karar neden alındı? | [Kararlar dizini](decisions/README.md) |
| Kurucunun açık veya ertelenmiş konusu var mı? | [Kurucu soruları](founder-questions.md) |
| Önceki hatayı tekrarlamamak için neye bakmalı? | [Dersler](lessons.md) |
| Daha önce hangi aşama teslim edildi? | [Build-log](build-log.md) |

## Uygulama kasaları

| Uygulama | Sorumluluk |
| --- | --- |
| [Desen App](../apps/desen-app/docs/README.md) | Hesaplar, projeler, editör arayüzü, App kabulü ve operasyon |
| [Desen Docs](../apps/desen-docs/docs/README.md) | Geliştirici sitesinin tasarımı ve İngilizce yayın içeriği |
| [Desen Run](../apps/desen-run/docs/README.md) | Yayın sitesinin tasarımı ve uygulama yapılandırması |
| [Denemeler](../apps/trials/README.md) | Belirli iddiaları sınayan bağımsız tüketici projeleri |

## Hedef ile bugünkü durum

Spec bir davranışın kuralını tanımlar; bir özelliğin uygulanmış olduğunu tek başına söylemez. [Kapsam](engine-scope.md) bugünkü desteği, test makbuzu çalıştırılmış doğrulamayı, App'in [insan koşusu](../apps/desen-app/docs/human-run.md) gerçek insan kabulünü gösterir. Tarihli kayıtlar kendi kaynak sürümlerini anlatır.

[Performans](performance.md), [web içeriği](web.md), [agent](agent.md), [token](tokens.md) ve [örnekler](samples/README.md) ileri tasarım ve kapsam ayrımını açıkça taşır. Agent ve token yönünü [ortak agent hattı](decisions/shared-agent-pipeline.md) ile [token ve DTCG](decisions/design-tokens.md) kararları belirler. Yeni iş seçerken bu belgeleri tamamlanma kanıtı sayma.

İlk taşıma planının tamamlanma iddiaları [on aşamalı denetim matrisinde](records/source-architecture-plan-audit.md) madde bazında, gerçek kanıt ve çevre sınırlarıyla izlenir.

Bu düzenin nasıl korunacağı [belge standardında](documentation.md), klasör ve storage sahipliği [21 Ekim kararında](decisions/source-and-knowledge-architecture.md) tanımlıdır. Obsidian görünümleri `.obsidian/` içindedir; Markdown ve standart bağlantılar Obsidian kapalıyken de okunur.

Agentların Obsidian kullanması [her yeni oturum ve kullanıcı mesajında zorunludur](documentation.md#zorunlu-agent-iş-akışı). CLI/MCP ile doğru kasada keşif/okuma yapılır; ilgili değişiklik notlara işlenir ve Obsidian'dan geri okunur. Denemelerin kendi [Tasks](../apps/trials/tasks/docs/README.md) ve [Release card](../apps/trials/release-card/docs/README.md) kasaları da vardır.

Obsidian'da [bilgi görünümü](knowledge.base) belge türü, durum ve sahipliğe göre listeler. Grafik başlangıçta yalnız kasada bulunan notları gösterir, arşivi dışarıda tutar; kod ve diğer kasalar için kaynak haritasını kullan. Agent erişimi ve CLI örnekleri [belge standardındadır](documentation.md#agent-erişimi).
