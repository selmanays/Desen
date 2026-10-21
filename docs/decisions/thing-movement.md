---
type: decision
status: current
scope: core
---

# Thing'leri sürükleyerek taşıma

Thing taşıma genel dil yeteneğidir; App onu kendi tasarımıyla kullanır. Bu karar hareket ve scroll sınırının gerekçesini korur; sonraki resize, rotate ve geri alma desteğinin güncel durumu [kapsamda](../engine-scope.md) bulunur.

## Amaç

Kurucu, App'in sonsuz tuvalindeki Thing'in önceden seçilmeden sürüklenmesini istedi: basınca seçilir, sürükleme boyunca ve bırakıldıktan sonra seçili kalır. Bu yetenek App'e özel backend ile değil, her Desen tasarımının kullanabileceği property'lerle kurulmalıdır.

## Sınır

- Genel engine, `manipulation.movable` ile hareketin başlangıcını, mesafesini ve sonunu bildirir. Thing'in geometry'sini kendisi değiştirmez ([M1](../language/schema/03-interaction-input.md)). Tasarım olayları state'e veya genel belge komutlarına bağlar.
- App'in tuval yüzeyi bu property'leri kendi `.dsn` tasarımında kullanır. Düzenlenen Thing'in davranışlarını çalıştırmaz; çizim düzenleme modunda kalır.
- Page kökü `place` ile, iç Thing konum satırlarıyla taşınır. Template kökünün tuvaldeki sunum konumu App state'idir; template belgesine gizli geometry veya placement yazılmaz.
- Sürükleme sırasında genel komutların ürettiği geçici belge çizilir. Bırakınca sonuç belge olur; iptalde geçici sonuç kaldırılır. Başlangıçtaki ifade ve satırlar korunur.

## Taşıma ve scroll anchoring

Mevcut S13, ilk görünür içerik taşındığında kamerayı da aynı miktarda kaydırıyordu. Tek köklü bir tuvalde doğru konum verisi yazılsa bile Thing ekranda eski yerinde kalıyordu. Bu, kurucunun istediği doğrudan taşıma davranışını engelledi; bir önbellek hatası değildi.

Genel engine kararı: manipulation jesti boyunca ve son hareketi/iptali gösteren layout'ta, jest sahibinin kendisi ve alt ağacındaki scroller'lar, en yakın ancestor scroll yüzeyinin tüm alt ağacı ve ancestor scroller'lar anchoring düzeltmesini atlar. Alt ağaç dahil edilir çünkü sıradan bir hareket yüzeyinin handler'ı içindeki bir Thing'i taşıyabilir; iç scroller bu hareketi de geri almamalıdır. Bu alan dışındaki scroller'lar ve jest sonrasındaki olağan içerik güncellemeleri aynı kurala devam eder. [S13](../language/schema/03-interaction-input.md) bu sınırı tanımlar. Bu teknik karar, App'in kamerayı sabit tutmak için etkisiz bir scroll komutu yazmasına veya bileşen ayarı eklemesine ihtiyaç bırakmaz; kurucunun ayrıca böyle bir komut istediği anlamına gelmez.

Engine ve shell'ler App'in kimliğini, tuvalini veya belge komutlarını tanımaz. App yeni bir taşınabilir nesne davranışı icat etmez; dilde tanımlı genel hareket desteğini kullanır. Resize desteği sonraki [boyutlandırma aşamasında](thing-resizing.md) tamamlanır; rotate, drag-and-drop ve history bu işin tamamlanmış parçaları sayılmaz.

## Kaydetmede belge önbelleği

Profil, aynı değişmez belgeyle yapılan `examples` ve `expand` çağrılarının önbelleğe bakmak için belgeyi yeniden dönüştürüp yazdırdığını gösterdi. Genel sekiz belgeli önbellek artık aynı record referansını doğrudan tanır; yeni referans eski içerik doğrulamasından geçer. Değerler değişmezdir ve önbellek referansı tuttuğu için yerinde değiştirilemez. Yeni belge, diagnostic ve kaynak eşitliği kuralları korunur; App'e özel yol yoktur.
