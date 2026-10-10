# Desen App kaynak sınırı

Tarih: 2026-10-04

Kurucunun kararı: Playground/editörün ürün adı **Desen App**, kısaca **app**. Mimariyi doğrulayan uygulama ile tasarımcılara verilecek ürün aynıdır; sürüm 1 ve 2 bu ürünün devam eden sürümleridir.

App’in kayıtlı projesi `app/project/` altındadır: kaynakları `desen.package/`, kalıcı geçmişi kardeş `history/` klasöründedir. Bu düzen `trials/release-card/project/` ve App’te kaydedilen bütün projelerle aynıdır. Ürün belgeleri `app/docs/`, başlatma scriptleri `app/scripts/`, kabul testleri `app/tests/` altında bulunur. App boş çalışma alanıyla başlar; tasarımındaki New project veya Open project eylemi belge oturumunu başlatır. Kendi kayıtlı projesi de Open project ile `app/project/` seçilerek aynı akışla açılır; kaynak ve geçmiş birlikte yüklenir. Paket içindeki mevcut kimlikler korunur; klasör taşıma yeni bir tasarım üretmez.

`crates/` dil, engine, renderer, shell ve CLI’ın genel kaynak alanıdır. Buradaki ürün kodu App paketini veya kabul testlerini içe almaz. App, genel engine API’lerini kullanır; arayüz, template’ler ve çalışma akışı `.dsn` tasarımındadır. Core’un `editor` modülü bütün tasarımlar için belge düzenleme modelidir; App’in arayüzü değildir.

App kabul testleri genel sistemi test eden geliştirme tüketicileridir. Native macOS smoke koşusunun arayüz beklentileri ve tasarım kopyası App test alanındadır; shell sürücüsü bunları yalnız açık `app-tests` test bağlamında kullanır. Normal ürün derlemesi bu kodu içermez.

Genel spec ve sistem belgeleri `docs/`, geliştirme ve deneme kaynakları `tools/`, `scripts/`, `trials/` altında kalır. Böylece App’in görünüm veya akış değişikliği genel motorun ürün bilgisine dönüşmez. Genel bir dil yeteneği gerektiğinde spec ve motor birlikte geliştirilir.

Bu aşama aynı kökte tek Git deposu içinde kaynak sahipliğini ayırır. Ayrı Git deposu, alt depo veya ticari lisans kararı alınmamıştır. Kapalı ticari servislerin kodu App tasarımının parçası olmayacaktır; uygulama ve dağıtım sınırları o servisler geliştirilirken ayrıca belirlenir.

App hâlâ Desen’le tasarlanır ve kendi tasarımını düzenler. Tasarımcı aynı araçlarla daha gelişmiş bir ürün de oluşturabilmelidir. Port 8000 ve genel kontrol kapısı korunur. Kayıt ve yayınlama arayüzleri App tasarımındadır; genel sürümlü dosya erişimi `crates/desen-store/`, ayrı registry `services/registry/`, geliştirici npm paketi `npm/desen/` altındadır. Registry App paketini içe almaz; yalnız gönderilen Desen paketini doğrular ve dağıtır.
