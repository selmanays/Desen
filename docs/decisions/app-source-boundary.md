# Desen App kaynak sınırı

Tarih: 2026-10-04

Kurucunun kararı: Playground/editörün ürün adı **Desen App**, kısaca **app**. Mimariyi doğrulayan uygulama ile tasarımcılara verilecek ürün aynıdır; sürüm 1 ve 2 bu ürünün devam eden sürümleridir.

App’in kayıtlı projesi `app/project/` altındadır: kaynakları `desen.package/`, kalıcı geçmişi kardeş `history/` klasöründedir. Hesap backend'i de projeleri bu ortak depo düzeniyle kaydeder. Ürün belgeleri `app/docs/`, başlatma scriptleri `app/scripts/`, kabul testleri `app/tests/` altında bulunur. Güncel App giriş → hesaba bağlı projeler → editör akışıyla başlar. New project hesap projesi oluşturur; listeden açma mevcut projenin sunucu geçmişini yükler. Open project, `app/project/` dahil seçilen klasörün kaynaklarını yeni bir hesap projesine aktarır; klasör geçmişini hesaba taşımaz. Paket kimliği korunur. Güncel hesap sınırı [canlı dağıtım kararındadır](live-app-deployment.md).

`crates/` dil, engine, renderer, shell ve CLI’ın genel kaynak alanıdır. Buradaki ürün kodu App paketini veya kabul testlerini içe almaz. App, genel engine API’lerini kullanır; arayüz, template’ler ve çalışma akışı `.dsn` tasarımındadır. Core’un `editor` modülü bütün tasarımlar için belge düzenleme modelidir; App’in arayüzü değildir.

App kabul testleri genel sistemi test eden geliştirme tüketicileridir. Native macOS smoke koşusunun arayüz beklentileri ve tasarım kopyası App test alanındadır; shell sürücüsü bunları yalnız açık `app-tests` test bağlamında kullanır. Normal ürün derlemesi bu kodu içermez.

Genel spec ve sistem belgeleri `docs/`, geliştirme ve deneme kaynakları `tools/`, `scripts/`, `trials/` altında kalır. Böylece App’in görünüm veya akış değişikliği genel motorun ürün bilgisine dönüşmez. Genel bir dil yeteneği gerektiğinde spec ve motor birlikte geliştirilir.

Bu aşama aynı kökte tek Git deposu içinde kaynak sahipliğini ayırır. Ayrı Git deposu, alt depo veya ticari lisans kararı alınmamıştır. Kapalı servislerin kodu App tasarımının parçası değildir; hesaplar ve özel projeler `services/app/` backend'ine aittir. Yalnız bu backend, kurucunun onayladığı auth kütüphanelerini kullanabilir; engine, runtime ve CLI dış bağımlılık almaz.

App hâlâ Desen’le tasarlanır ve kendi tasarımını düzenler. Tasarımcı aynı araçlarla daha gelişmiş bir ürün de oluşturabilmelidir. Port 8000 ve genel kontrol kapısı korunur. Kayıt ve yayınlama arayüzleri App tasarımındadır; hesap işlemleri contract/binding üzerinden `services/app/` backend'ine gider. Genel sürümlü dosya erişimi `crates/desen-store/`, ayrı registry `services/registry/`, bağımsız CLI dağıtımı `tools/distribution/`, isteğe bağlı npm katmanı `npm/desen/` altındadır. Registry App paketini içe almaz; yalnız gönderilen Desen paketini doğrular ve dağıtır.
