---
type: plan
status: current
scope: core
---

# Desen mimarisi ve API geliştirme planı

Kurucunun iki [vizyon değerlendirmesinden](archive/vision-assessment-2026-10-15.md) çıkan ve 19 Ekim’de onayladığı dört aşama korunur. 22 Ekim kaynak düzeni bu hedefi değiştirmez: insan ve farklı modeller aynı çalıştırılabilir ürünü geliştirecek, insanın aradaki değişiklikleri korunacaktır. Tarihli değerlendirmeler bugünkü kabul değildir. Bu belge gelecek işi; [API sözleşmesi](authoring-api.md) uygulanan yüzeyi, [taşıma kaydı](authoring-ai-migration.md) yeni dalın durumunu tanımlar.

## Dört onaylı aşama

| Aşama | Taşınan dilim | Açık kabul/hedef |
| --- | --- | --- |
| 1. Keşfedilebilir API | Genel Session, JSON stdin/stdout CLI ve MCP; yetenek, inspect, check, format, seçenek, preview/apply | Gerçek Cursor benzeri istemcide kabul. Schema’da bulunmak, engine desteği veya global geçerli seçenek olmakla karıştırılmaz. Node zorunlu olmaz. |
| 2. Ortak tam değer kurucu | Checker kullanan kısmi typed draft: skaler/scope, koşul, list, state/action ve unary contract | Record, match, lambda/function, bind/declaration ve diğer eksikler; App Properties’nin aynı genel kurucuyu kullanması. İnsan ve ajan ayrı kural uygulamaz. |
| 3. İnsan değişikliğini koruma | Revision reddi, tam aday preview/apply, atomik transaction ve tek Undo altyapısı | Identity temelli üç yönlü merge ve görünür çakışmalar. Güncel olmayan öneriyi reddetmek otomatik merge değildir. |
| 4. Gerçek pilot | Aynı API ve binding kullanan akışın altyapısı | İki canlı model + gerçek veri: form → karşılaştırma → onay; arada insan düzenlemesi; üçüncü/dördüncü değişiklik ve desteklenen iki ortam. Betik veya test transport’u model üretim kanıtı değildir. |

Kurucu App içinde kendi ChatGPT/Claude hesabı ve gerçek model seçimini ayrıca onayladı. Hesap girişi, sağlayıcı taşıması, lease, kota, HTTP, sıradan Desen arayüzü ve insan kabulü [App kasasına](../apps/desen-app/docs/ai-design.md) aittir. Ajan döngüsü (rehber, araç tanımı, MCP yaşam döngüsü, doğrulanmış değişiklik kümesi, çalışma bağlamı ve yazma kapsamı) IDE ile ortak genel framework işidir ([ortak agent hattı](decisions/shared-agent-pipeline.md)); App bu hattın istemcisi olacak. Genel Desen planı App backlog’unu çoğaltmaz. Sağlayıcı erişimi veya abonelik izni kodla verilmiş sayılmaz.

## Korunan mimari

Tek belge modeli ve genel editor komutları kullanılır. API ikinci parser/checker/tasarım ağacı kurmaz. Değer taslağı kabul edilmiş belgeden ayrıdır; literal/ad/metin dışında kaynak yazarak kurucuyu atlamak tam typed üretim sayılmaz. Global seçenek garantisi aynı checker ile doğrulanır; sıradan komutun yerel geçerlilik kuralı korunur.

Öneri canlı belge sahibinin sürümüyle karşılaştırılır; ayrı CLI’ın eski kayıt klasörünü değiştirmesi insan düzenlemesini korumaz. Note, asset, override ve ilgisiz kaynaklar korunur. Save/history hesap veya genel store sahibinin gerçek akışıdır. Framework App’i/hesabı tanımaz; App bağımsız workspace ve immutable SDK kullanır. Kaynak/test/veri sınırları [güncel sahiplik kararındadır](decisions/source-and-knowledge-architecture.md).

## Pilot sonrası genel sıra

1. Data binding/source yaşam döngüsü; sonra pagination, stream ve credential sözleşmeleri. İptal, stale yanıt, hata ve retry gerçek veriyle sınanır; sırlar belgeye girmez.
2. Token/değişken/mode; kurucu 23 Ekim'de token sistemini öne aldı ([token kararı](decisions/design-tokens.md)). Sonra sürümlü dependency/library ve override.
3. Genel asset/image çözümü ve genişleyen görsel kapsam; paket bütünlüğü ve gerçek renderer çıktısı.
4. Platform semantics/assistive köprüleri ve kalan klavye/touch/ortam davranışları.

Her biri ayrı normatif inceleme ve teslimdir; ilk dört aşamaya tamamlanmış özellik diye eklenmez. GPU renderer hedefi ve ticari mobil yayın önkoşulu korunur; CPU pilotu yerine geçmez. Browser authoring SDK ve dış sohbet adapter’ları ortak API üstüne gelir; kayıpsız protokol dönüşümü varsayılmaz.

Kabul, farklı authored tasarımlar ve yeni testlerin tabanda başarısızlığıyla gösterilir. İş/bellek sayıları ve süre dağılımları genel mimariyi ölçer; App hız bütçesi veya kaldırılan yeniden-kurma hattı geri getirilmez. Framework, App ve bakım kapıları ayrı çalışır. [Test rehberi](authoring-api-tests.md) gerçek koşuları bildirir; canlı model, native/insan kabulü, Git push ve public yayın ayrıca kalır.
