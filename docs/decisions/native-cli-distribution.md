# Bağımsız geliştirici komutu

Kurucu 10 Ekim 2026'da `pull`, `register` ve `run` işlemlerinin genel Rust CLI'a taşınmasını, Desen'in kendi sunucusundan Node/npm gerektirmeden kurulmasını ve npm'in isteğe bağlı kalmasını istedi.

npm kullanmak tek başına bağımsızlık ilkesini ihlal etmez; dağıtım kanalı ile çalışma zamanı bağımlılığı ayrıdır. Web SDK npm’den kurulabilir. Bağımsız arşiv Node/npm kullanmayan geliştiriciye aynı Rust komutunu sağlar.

## Yapı

- `crates/desen-cli/`: dil denetimi, çekiş, build kaydı ve yerel çalıştırma. App paketini içermez.
- `tools/distribution/`: bağımsız sürüm numarası, arşiv hazırlama ve kurulum betiği. Arşiv `bin/desen`, kardeşi `web/` ve bütünlük bilgilerini taşır.
- `services/registry/`: açıkça seçilen CLI arşivlerini `/install.sh` ve `/releases/<version>/…` altında sunar; tasarım yayınları ayrı API'dedir.
- `npm/desen/`: isteğe bağlı web SDK ve aynı native komuta yönlendiren ince katman. İkinci bir çekiş veya çalıştırma uygulaması bulunmaz.

Kurulum açık sürüm seçer, checksum ve hedef bilgilerini doğrular; kullanıcı dizinine kurar, shell ayarlarını değiştirmez. CLI `run` için kendi kurulumunun web engine'ini kullanır. Geliştiricinin kaynak ve binding klasörünü genel bir statik sunucuya dönüştürmez.

## Platform ve sürüm

Engine, runtime ve CLI'a dış Rust bağımlılığı eklenmez. HTTPS macOS ve Linux'un sistem libcurl'ü üzerinden sertifika ve hostname doğrulamasıyla yürür; bulunamazsa işlem açık hata verir. Apple Silicon macOS ve x86_64 Linux arşivleri kendi platformlarında derlenip sınanır. Diğer hedefler doğrulanmadan manifest'e eklenmez.

Bağımsız `1.0.0-beta.11` arşivi engine `1.0.0` taşır. Ön sürüm eki dağıtım sürümünü gösterir; kayıt ve uyumluluk gerçek engine sürümünü kullanır. npm'deki son yüklenmiş sürüm `beta.7`'dir; yeni native adapter kaynakta hazırdır ve ayrıca npm yayını gerektirir.

Kurucu aynı gün VPS ve `desen.run` kurulumunu onayladı; genel dağıtım bu sunucuda yürütülür. npm yüklemesi ayrı bir yayın adımıdır.
