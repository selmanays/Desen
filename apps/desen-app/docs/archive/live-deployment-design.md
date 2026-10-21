---
type: record
status: historical
scope: desen-app
---

# Canlı App ve geliştirici sitesi

Bu, 10–11 Ekim canlı düzen tasarımının tarihsel kaydıdır. Bugünkü operasyonun yetkili kaynağı [dağıtım rehberi](../deployment.md), güncel kaynak sahipliği [21 Ekim kararıdır](../../.desen/sdk/docs/decisions/source-and-knowledge-architecture.md).

Kurucu 10 Ekim 2026'da planı, hesaba bağlı özel sunucu projelerini ve yalnız App backend'inde auth kütüphanesi kullanımını açıkça onayladı.

- `apps/desen-app/`: kullanıcılar, oturum, proje yetkisi ve sunucudaki kayıtlar. Kaynak/geçmiş için ortak `desen-store` kullanılır; geçmiş elle üretilmez. Engine, runtime ve CLI dış bağımlılık almaz.
- `app/project/`: gerçek App'te düzenlenip kaydedilen giriş, projeler ve editör tasarımı. Backend'e genel contract ve geliştirici `bindings.json` dosyasıyla bağlanır.
- `apps/desen-run/`: İngilizce landing tasarımı. `apps/desen-docs/`: ayrı docs tasarımı ve Markdown içerikleri. Her bağımsız ekran gerçek Page'dir; template ortak parçalar içindir. Markdown ve biçimli metin engine'in genel özellikleridir; docs'a özel HTML renderer yazılmaz.
- `services/registry/` ve `tools/distribution/`: yayın, normal geliştirici çekişi ve platforma uygun CLI/runtime dağıtımı.
- Dağıtım araçları iki alan adının HTTPS/servis kurulumunu ve sürüm makbuzlarını yönetir. Canlı kaynak normal `pull` ile alınır; App kaynak klasörü doğrudan runtime'a kopyalanmaz.

Giriş ve proje yetkisi sunucuda doğrulanır. Operatör token'ı ve özel anahtarlar indirilen tasarıma, binding dosyasına veya Git'e girmez. Yayınlama kullanıcı/proje yetkisi üzerinden yürür. Oturum cookie'si sunucunun gerçek oturumuna aittir.

Üretimde çevrimdışı sahiplik ve rol komutları servisin `desen` kullanıcısıyla (`runuser -u desen -- …`) çalıştırılır. Özel kayıtların `0600` izni korunur; root ile oluşturulmuş bir kayıtta içerik değiştirilmeden yalnız dosya sahibi düzeltilir.

Aşamalar: sunucu/Linux erişimi → hesap/proje backend'i → App'in giriş/projeler tasarımı → genel Markdown/metin desteği ve run sitesi → yayın/çekiş ile HTTPS dağıtım → iki kullanıcıyla erişim ayrımı ve gerçek canlı akış doğrulaması. Her aşama kendi testleri ve bağımsız incelemeyle kapanır; çalışan eski sürüm dağıtım geri dönüşü için tutulur.

## Canlı düzen

`178.18.241.33` sunucusunda nginx HTTPS'i sonlandırır. App arayüzü, hesap servisi, Run ve Docs arayüzleri ve registry yalnız loopback üzerinde çalışır. App API'sine gerçek Host/Origin/cookie ve HTTP/1.1 iletilir. Genel `desen run --origin` seçeneği, HTTPS proxy arkasındaki public adresi tanımlar; kaynak veya engine içinde alan adı kontrolü yazılmaz.

`/srv/desen/releases/<release>/` çalıştırılabilir dosyaları, normal CLI ile çekilen `app/`, `run/` ve `docs/` paketlerini, ayrı bindings dosyalarını ve dağıtım arşivlerini taşır. `/srv/desen/current` etkin sürümü seçer. Hesaplar/projeler `/srv/desen/private/app/`, değişmez yayınlar `/srv/desen/registry/` altında sürümden bağımsız kalır. Anahtarlar ve ilk giriş bilgisi Git dışındaki `.private/deploy/` içindedir.

Yeni dağıtımda önce gerçek App yayını alınır, yeni release dizinine `pull` yapılır, binding bağlantılarıyla `check` ve `register` tamamlanır. Paket sürümü/hash ve binary checksum makbuza yazılır. Etkin bağlantı değişip servisler yeniden başlatılır; HTTPS üzerinden giriş, kayıt, docs ve kurulum sınanır. Geri dönüş önceki release bağlantısını ve servislerini açar; özel proje geçmişini geri sarmaz. Sertifikalar certbot timer ile yenilenir.

CLI, web runtime dosyalarını içerik hash'i taşıyan `/_desen/runtime/<hash>/` altında değişmez olarak sunar. HTML yeniden doğrulanır; bindings ve hesap cevapları özel kalır. CDN bu genel HTTP sözleşmesini kullanır; engine veya tasarım içine CDN kodu girmez.

Cloudflare `.wasm` uzantısını [varsayılan olarak önbelleklemez](https://developers.cloudflare.com/cache/concepts/default-cache-behavior/). İki alanda `Desen immutable Wasm runtime` kuralı yalnız bu namespace'teki `desen_shell_web.wasm` dosyasını kapsar; Run'da `/docs/` mount'u da dahildir. Kural origin'in Cache-Control başlığını kullanır, başlık yoksa önbelleğe almaz. HTML, API ve bindings yolları kapsam dışındadır. Geçiş kabulü, yalnız dashboard'daki Active durumuyla verilmez: public yanıtta MISS → HIT, doğru bayt hash'i ve özel cevaplarda no-store ayrıca doğrulanır.

## Sayfalar ve web adresi — 11 Ekim 2026

Kurucu App, Run ve Run Docs'u üç hesap projesi seçti. Giriş, proje listesi, editör ve docs içerikleri gerçek Page'lerdir. Paylaşılan başlık ve kontroller template olarak kalır.

Teknik karar: başlangıç ayarları CLI'nin HTML verisinde taşınır; URL tasarımın `navigation.route` değerini gösterir. `--base-path` aynı runtime'ı `/docs/` altında çalıştırır. HTTP yalnız gerçek route'un yol biçimini kabul eder; typed argument ve query kontrolü core'dadır. Dosyaların ETag'i içerik değişimini doğrular; bindings özel kalır ve önbelleğe alınmaz.

Sayfa stack’i, state, odak ve ölçülerin yaşamı ortak core’da yürür; URL ve tarayıcı geçmişi web shell’in uyarlamasıdır. Native geri girdisi aynı iptal edilebilir motor olayını kullanır. Platform desteği her shell’de ayrıca sınanır; web kontrolü Windows veya mobil kabulü yerine geçmez.

Tarayıcı Back hedef URL'yi aynı iptal edilebilir genel geri olayına taşır. Önceki mount varsa state'i korunur; yenilemeyle kaybolmuşsa URL'den tekrar kurulur. Başlangıç stack'i tek mevcut browser girişini günceller. Geçmişe state veya oturum sırrı yazılmaz. Geri işlemi sırasında gelen diğer yönlendirmeler makbuz ve sıra ile uygulanır.
