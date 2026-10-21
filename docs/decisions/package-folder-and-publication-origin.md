---
type: decision
status: current
scope: core
---

# Paket klasörü ve yayın adresi

10 Ekim 2026'da kurucu evrensel `desen.package/` adını ve geliştirici repo kökünde kardeş `bindings.json` düzenini seçti. Tasarımcı projesi, geliştirici tüketicisi ve yayın servisi ayrı yaşam döngüleridir; [21 Ekim storage kararı](source-and-knowledge-architecture.md) bu düzeni App dahil bütün uygulamalara uygular.

- Kaynaklar `.dsn` dosyalarıyla `desen.package/` içindedir. Kayıtlı tasarımcı projesinin kalıcı `history/` klasörü kaynakla kardeştir. Genel store kaynak ve geçmişi birlikte açabilir. Güncel App'in Open project eylemi kaynakları yeni hesap projesine aktarır; eski folder history'sini taşımaz. Geçmişi koruyan operatör taşıması ayrı işlemdir.
- Yayın kimliği klasör adı değildir; `package.dsn` içindeki `owner/name` değeridir. Geliştirici çekişi `desen.package/` ve ayrı `bindings.json` yazar, designer history içermez. Çoklu tasarımda `--package` açık kaynak hedefini seçer; başka kimliğin dosyaları ezilmez.
- Engine verilen köke göre okur; klasör adına özel kontrol eklenmez. Önceden oluşturulmuş kaynak/depo düzenleri kullanıcı dosyaları kendiliğinden taşınmadan okunabilir.
- `desen.app` editörün, `desen.run` yayın hizmetinin adresidir. CLI varsayılan public registry'yi kullanır; özel veya yerel yayın makbuzu gerçek adresi `--registry` ile taşır. Yerel loopback başka bilgisayardan erişilebilir yayın adresi değildir.
- Çalışan runtime normal yayımlanmış kaynağı tüketir. Eski statik `/npm-trial/` kopyası normal geliştirici yolu değildir. App adresi, test kodu, geliştirici backend'i ve bağlantı dosyası tasarım paketine gömülmez.

Normatif dosya kuralları [02 Packages](../language/02-package.md)'dedir; CLI akışı [dağıtım rehberinde](../../tools/distribution/README.md), App'in içe aktarma/kayıt davranışı [hesaplar belgesindedir](../../apps/desen-app/docs/accounts.md).
