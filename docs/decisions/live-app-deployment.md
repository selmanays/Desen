# Canlı App ve geliştirici sitesi

Kurucu 10 Ekim 2026'da planı, hesaba bağlı özel sunucu projelerini ve yalnız App backend'inde auth kütüphanesi kullanımını açıkça onayladı.

- `services/app/`: kullanıcılar, oturum, proje yetkisi ve sunucudaki kayıtlar. Kaynak/geçmiş için ortak `desen-store` kullanılır; geçmiş elle üretilmez. Engine, runtime ve CLI dış bağımlılık almaz.
- `app/project/`: gerçek App'te düzenlenip kaydedilen giriş, projeler ve editör tasarımı. Backend'e genel contract ve geliştirici `bindings.json` dosyasıyla bağlanır.
- `sites/run/`: İngilizce landing/docs tasarımı ve Markdown içerikleri. Markdown ve biçimli metin engine'in genel özellikleridir; docs'a özel HTML renderer yazılmaz.
- `services/registry/` ve `tools/distribution/`: yayın, normal geliştirici çekişi ve platforma uygun CLI/runtime dağıtımı.
- Dağıtım araçları iki alan adının HTTPS/servis kurulumunu ve sürüm makbuzlarını yönetir. Canlı kaynak normal `pull` ile alınır; App kaynak klasörü doğrudan runtime'a kopyalanmaz.

Giriş ve proje yetkisi sunucuda doğrulanır. Operatör token'ı ve özel anahtarlar indirilen tasarıma, binding dosyasına veya Git'e girmez. Yayınlama kullanıcı/proje yetkisi üzerinden yürür. Oturum cookie'si sunucunun gerçek oturumuna aittir.

Aşamalar: sunucu/Linux erişimi → hesap/proje backend'i → App'in giriş/projeler tasarımı → genel Markdown/metin desteği ve run sitesi → yayın/çekiş ile HTTPS dağıtım → iki kullanıcıyla erişim ayrımı ve gerçek canlı akış doğrulaması. Her aşama kendi testleri ve bağımsız incelemeyle kapanır; çalışan eski sürüm dağıtım geri dönüşü için tutulur.

## Canlı düzen

`178.18.241.33` sunucusunda nginx HTTPS'i sonlandırır. App arayüzü, hesap servisi, run arayüzü ve registry yalnız loopback üzerinde çalışır. App API'sine gerçek Host/Origin/cookie ve HTTP/1.1 iletilir. Genel `desen run --origin` seçeneği, HTTPS proxy arkasındaki public adresi tanımlar; kaynak veya engine içinde alan adı kontrolü yazılmaz.

`/srv/desen/releases/<release>/` çalıştırılabilir dosyaları, normal CLI ile çekilen `app/` ve `run/` paketlerini, ayrı bindings dosyalarını ve dağıtım arşivlerini taşır. `/srv/desen/current` etkin sürümü seçer. Hesaplar/projeler `/srv/desen/private/app/`, değişmez yayınlar `/srv/desen/registry/` altında sürümden bağımsız kalır. Anahtarlar ve ilk giriş bilgisi Git dışındaki `.private/deploy/` içindedir.

Yeni dağıtımda önce gerçek App yayını alınır, yeni release dizinine `pull` yapılır, binding bağlantılarıyla `check` ve `register` tamamlanır. Paket sürümü/hash ve binary checksum makbuza yazılır. Etkin bağlantı değişip servisler yeniden başlatılır; HTTPS üzerinden giriş, kayıt, docs ve kurulum sınanır. Geri dönüş önceki release bağlantısını ve servislerini açar; özel proje geçmişini geri sarmaz. Sertifikalar certbot timer ile yenilenir.
