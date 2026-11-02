---
type: decision
status: current
scope: core
---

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

Dağıtım ve npm adapter kimlikleri dil/engine uyumluluğundan bağımsız ürün sürümleridir; kayıt ve karşılama engine uyumluluğunu kullanır. Kurucu ilgili ürün için açıkça istemedikçe etkin ürün kimlikleri `0.` ile başlar ([sürümleme standardı](../versioning.md)). Kaynağın hazırladığı dağıtım sürümü `tools/distribution/VERSION`, isteğe bağlı adapter sürümü `npm/desen/package.json` içindedir. Public kanalın etkin sürümü tarihli dağıtım makbuzundan doğrulanır; kaynak sürümünün değişmesi npm yüklemesi veya canlı teslim sayılmaz. Dağıtımın ön sürüm ekinden önceki temel sürümü native CLI ürün sürümüyle eşleşir; aynı arşivi paketleyen npm adapter sürümü dağıtım sürümüyle aynıdır. A6 kaynak adayı için hazırlama kimliği `0.7.0-dev.1`, native CLI kaynak sürümü `0.7.0`dır. Bu kayıt kurulu SDK veya canlı teslim makbuzu değildir; önceki arşivler ve ham makbuzlar yeniden etiketlenmez.

Kurucu aynı gün VPS ve `desen.run` kurulumunu onayladı; genel dağıtım bu sunucuda yürütülür. npm yüklemesi ayrı bir yayın adımıdır.
