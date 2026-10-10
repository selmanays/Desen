# Paket klasörü ve yayın adresi

10 Ekim 2026. Kurucu, değişken `.desen` klasör adları yerine evrensel `desen.package` adını istedi.

- Kaynak klasörü `desen.package`; dil dosyaları `.dsn` olarak kalır. App kaynakları `app/desen.package/`, yeni kayıt `<proje>/desen.package/` içindedir. Kalıcı `history/` bunun kardeşidir.
- Yayın kimliği klasör adı değildir: tasarımcı New project'te `owner/name` verir, `package.dsn` bunu saklar. Kurucu, iç içe `desen` klasörleri yerine repo kökünde `desen.package/` ve kardeşi `bindings.json` düzenini seçti. Çoklu tasarım için `--package` ile ayrı kaynak hedefi verilir; başka kimliğin dosyaları ezilmez. Önceki `desen/<owner>/<name>/desen.package/` çekişleri yerinde kullanılabilir.
- Engine kaynak yollarını paket köküne göre okur; klasör adına yeni bir kontrol eklenmez. Genel store verilen prefix'i kullanır. Eski kayıtların index prefix'i ve eski geliştirici klasörleri açılabilir; otomatik taşıma kullanıcı dosyalarına dokunmaz.
- `desen.app` editörün, `desen.run` yayın servisinin adresidir. npm yayın servisini varsayılan olarak kullanır; App'in nerede açıldığını bilmesi gerekmez. Public makbuz kısa `desen pull owner/name` komutu verir. Yerel servis için gerçek adres `--registry` ile taşınır; public sunucu kurulmadan yerel yayın uzaktaki makineden çekilemez.
- Eski `/npm-trial/` statik kopyası yeni çalıştırma yolu değildir. Demo, App'te boş projeden oluşturulup kaydedilip yayımlanarak; geliştirici tarafı gerçek npm `pull` ve `run` ile doğrulanır. Test kodu ve geliştirici binding'leri tasarım paketinin dışında kalır.
