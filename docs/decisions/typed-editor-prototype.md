# İnsan kontrol noktası öncesi tipli editör prototipi

30 Eylül 2026 · Hazırlık kararı; H0/H4 insan kabulü değildir.

Kurucu son düzeltmeleri ve MVP2 çalışmasını sürdürme yetkisi verdi. H0'ın
insan ölçümü henüz yokken sıradan bir Desen arayüzünü hazırlamak, modelin
çalışan arayüze taşınmasını sınar. H0 kararını verilmiş saymaz; seçicilerin
kullanışlılığı ve yardımsız tasarımcı oturumu açık kalır.

`trials/editor.desen` mevcut seçenek/taslak köprüsünü tüketir. Bütün sunulan
seçimler erişilebilir kalır; yeni bir seçenek modeli veya editör backend'i
kurulmaz. Pointer ve metin girdisi, ret/iptal, tek son komut ve canonical
dosya map'i doğrulanır. Asset/vendor byte'larını taşıyan tam arşiv açma,
kaydetme ve çalıştırma ayrıca genel dosya API'si gerektirir.

**Kanıt ayrımı.** Yeni arayüz bir `.dsn` ürünüdür; tabanda dosyasının olmaması
regresyon kanıtı değildir. Aynı yeni arayüz ve test, değiştirilmemiş taban
engine'inde de çalışırsa bu mevcut genel API'nin yeterliliğini kanıtlar.
Farklı package'larla base/fixed karşılaştırması yapılmaz. Gerçek bir engine
kusuru bulunursa ayrı aşamada aynı test ve aynı girdi tabanda assertion ile
kırılmalıdır. Bu ayrım AGENTS'ın eski tabanda kırılan regresyon ilkesini
yeni artifact'in runtime kanıtıyla karıştırmadan korur; insan kabulü veya
bütün MVP2 tamamlanması iddiası üretmez.

**Bu dilimin kapsamı.** Komut ve property soruları bütün seçenekleri aynı
kaydırılabilir listede gösterir. Sunulan literal/ad girişi ortak metin alanına
gider; bu alan ifade veya action kaynak kodu kabul etmez. Key taslağı tamamlanınca
değer taslağı açılır; belgeye tek son `run-command` uygulanır. Ret ve iptal
belgeyi korur. Sayfa, template, canvas koordinatı ve runtime geometri ayrıdır.

İki otomatik pointer senaryosu boş projeden sayaç kurmayı ve yapısal komutları
sınar. Sayaç kaynağı canonical map'ten yeniden okunur; gerçek engine'de tıklama
state'i ve CPU görüntüsünü değiştirir. Testin map'i arşive paketleyip yeniden
yüklemesi test düzeneğidir; prototipte aç/kaydet/Run tamamlandı kanıtı değildir.
İlk denemede bulunan tekrar eden tür etiketleri genel core düzeltmesi ve
ayrı taban regresyonlarıyla ele alındı. Bu arayüz aşaması engine davranışı
katmaz; aynı mevcut engine'e yeni `.dsn` tasarımını verir.

## Dosya eylemlerinin arayüze taşınması

Genel `system.file.open/save` ve `archive-files/unarchive-files` aşamalarından
sonra açık ve kayıtlı arşiv aynı sıradan `.dsn` arayüzünde taşınır. Handle'ın
pending/success/error/cancelled durumu gerçek shell tesliminden gelir; başarılı
kayıt paneli açmakla varsayılmaz. Dosya adı tasarımcının girdiği metindir.

08 §8.11.2 uyarınca parse edilen belge check hataları olsa da açılır. Parse
edilmeyen dosya belgeye katkı yapmaz (05 §15.9); arayüz bu dosyanın gerçek
byte'larını ayrı map'te tutar ve kayıtta değiştirmeden taşır. Parse diagnostic'i
sonraki typed düzenlemelerle silinmez. Böylece bir dosyadaki syntax hatası öteki
dosyaların düzenlenmesini engellemez ve kayıtta bozuk dosya kaybolmaz. Oturumda aynı package için gerçekten parse edilmiş veya başarıyla kaydedilmiş
dosya snapshot’ı varsa, bozuk dosyanın salt okunur katkısı ondan gelir. Başka
package’ın veya başarısız kaydın dosyaları son iyi sürüm sayılmaz. Unparsed
path’e dokunan create/rename/düzenleme komutu belgeyi değiştirmeden reddedilir;
kayıt anındaki merge yeni tasarımı sessizce ezemez.

Sekiz gerçek pointer/metin senaryosu boş proje, yapısal komutlar, check hatasını
düzeltme, parse hatalı dosyaları koruma, binary asset ile aç/kaydet/yeniden açma
ve terminal dosya sonuçlarını sınar. Yeni iki senaryo path çakışmasını ve
son başarılı kaydın salt okunur katkısını denetler. Yeniden açma file referans kimliklerini
korumaz; aynı metadata ve gerçek byte'lar korunur. Arayüz hâlâ trial artifact'idir;
H0 ve H4 tasarımcı oturumu, tam entegrasyon kapısı ve canlı native/web dosya
panelleri ayrı kabul bekler.
