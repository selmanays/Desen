---
type: decision
status: current
scope: core
---

# Canlı App ve geliştirici sitesi sınırı

Kurucu 10 Ekim 2026'da hesaplı özel projeleri, App ve geliştirici sitelerinin HTTPS dağıtımını ve yalnız App backend'inde onaylı auth kütüphanesini kabul etti. 21 Ekim [kaynak/storage kararı](source-and-knowledge-architecture.md) fiziksel sahipliği günceller; genel servis sınırı korunur.

App hesap ve özel proje yetkisini kendi backend'inde doğrular. Registry ortak yayın/dağıtım hizmetidir; Run sitesinin özel backend'i değildir. App, Run ve Docs arayüzleri normal yayımlanmış paketleri tüketir; düzenlenebilir storage projesi doğrudan runtime'a kopyalanmaz.

Operatör token'ı, oturum anahtarı ve özel kayıtlar tasarıma veya public bindings'e girmez. HTTPS proxy gerçek Host/Origin/cookie sözleşmesini korur. Generic runtime'ın içerik hash'li değişmez dosyaları önbelleklenebilir; özel hesap/API/bindings cevapları ayrı kalır. Bir CDN veya alan adı engine'in ürün kuralına dönüşmez.

Dağıtım önce yeni kaynak/binary ve uyumunu doğrular, ardından etkin release'i değiştirir. Geri dönüş uygulama kaynağını geri alabilir; bu sırada oluşan kullanıcı revizyonlarını eski yedeğe sarmaz. Ortak CLI ve registry kararları genel kasadadır; App'e ait komut, storage düzeni ve tarihli makbuzlar [App operasyon rehberindedir](../../apps/desen-app/docs/deployment.md).

Önceki fiziksel yol ve canlı tasarımın tam kaydı [App arşivinde](../../apps/desen-app/docs/archive/live-deployment-design.md) korunur. Bu karar public dağıtım veya npm yükleme için sürekli izin değildir; ilgili onay sınırı devam eder.
