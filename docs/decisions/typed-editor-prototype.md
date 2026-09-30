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
