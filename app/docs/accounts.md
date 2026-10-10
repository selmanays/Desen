# Hesaplar ve projeler

App önce giriş tasarımını, girişten sonra hesaba bağlı projeleri açar. Giriş ve projeler de `.dsn` şablonlarıdır; backend bağlantıları geliştiricinin `bindings.json` dosyasındadır. Engine'de App veya kullanıcı hesabına özel bir dal yoktur.

- Yeni proje, hesabın sunucudaki çalışma alanını oluşturur. Open project bir klasörü içe aktarır; projeler listesindeki seçim mevcut hesap projesini açar.
- Kaydetme ve otomatik kaydetme sunucudaki son revizyonu esas alır. Otomatik kayıt, son düzenlemeden 500 ms sonra genel `now(16ms)` saatiyle başlar; yeni düzenleme süreyi yeniden başlatır. Çakışmada taslak korunur; başarısız kayıt başarı sayılmaz.
- Geçmişten geri dönmek eski kaydı silmez; yeni bir düzenleme ve ardından yeni revizyon oluşturur. Oturum içi geri alma bellekte kalır.
- Export önce özel ZIP'i hazırlar; Download ZIP tasarımcının ikinci tıklamasıyla genel `system.file.save` işlemini çalıştırır.
- Publish seçilen kayıt noktasını yayınlar. Geliştiriciye normal `desen pull` komutu verilir; oturum cookie'si veya operatör anahtarı tasarıma girmez.
- Çıkış, özel belgeyi ve devam eden istekleri kapatır. Bir hesaba ait proje, geçmiş ve dışa aktarma başka hesapta açılmaz.

`app/project/` ve `sites/run/project/`, App'in gerçek kaydetme akışından geçmiş kaynak tasarımlardır. Canlı runtime bu kaynakları doğrudan kopyalamaz; yayınlanan sürümü normal CLI ile çeker.
