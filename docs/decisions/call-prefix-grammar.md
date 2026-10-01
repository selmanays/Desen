# Tamamlanamayacak metin prefix’ini erken eleme

## Sorun

Özel tanık araması, interpolation içindeki bir çağrıya tırnaklı bir metin argument’ı koyabiliyordu. Dil bu quote’u yasaklar ([01 §5.3](../language/01-syntax.md#53-textler)); canonical printer son komutta D6204 verir. Daha sonra eklenecek argument, record alanı veya dış çağrı anahtarı mevcut quote’u onaramaz. Buna rağmen bütün bu devamlar aranıyordu.

## Karar

Printer’ın mevcut normalleştirme ve record adı kurallarıyla ortak, dar bir metin prefix denetimi kullanılır. Gerçek çağrı argument’ı veya sequence prefix’i değişince, interpolation’ın ifade altındaki sabit text literal’i ve tırnak isteyen sabit record adı erken elenir. Text’in doğrudan literal segmentleri serbesttir. Bu denetim yalnız özel tamamlanabilirlik aramasını etkiler; kaynak checker ve son kabul aynıdır.

2026-10-01 koşul devamı: aynı kontrol, koşulun test ve olumlu kol tanıkları gerçek prefix'e yerleştirildikten sonra sonraki kol aranmadan da çalışır. Olumlu kolun interpolation içinde quote üretmesi, olumsuz kolun hiçbir seçimiyle onarılamaz. Yalnız tür denetimi bu kaynak grameri çelişkisini yakalayamaz. Interpolation dışındaki literal metin kolları korunur.

Başlangıçta bütün eksik prefix’i `format_value` ile denetledim. Gerçek iz, henüz boş tuple subject ve match kollarının da elendiğini gösterdi. Bu yaklaşım geri alındı; bağımsız incelemenin ilk PASS’i geçersizdir. Son denetim boş/eksik yapı, arity veya field shape hakkında karar vermez. İç içe eksik text formu da tek başına elenmez: normalleştirmeyle bir literal segmente dönüşebilir. Hole, gelecek tuple subject’leri ve match kolları için olumlu kontroller vardır.

Tasarımcı taslağına değer veya alan yazılmaz; function adı, thing adı, editor yolu ya da kaynak sınırı testi yoktur. Normatif dil kuralı değişmedi. Tanıkların aradığı değerlerle tasarımcının yazdığı kaynak ayrı kalır.

## Kanıt sınırı

Yeni regresyon, onarılamayan quote bulunan bir prefix’in sonraki argument’lara geçmediğini sınar. Gerçek `$label` okuması, yedi ayrı `parse` formatı ve boş tuple match’in gelecek subject/kolları korunur; final test dosyası tam eski ürün kaynaklarında derlenir. Printer kontrolü tırnaklı/dotted record adı ve literal segmente normalleşebilen iç text’i ayrıca sınar.

İlk derived list’in gerçek seçenek replay’i bekleme yerine 28,68 saniyede `kind` alanındaki eksik symbol formunu bildirdi. Bu ayrı sorun düzeltmenin veya bütün MVP2’nin kabulü değildir. Test sonuçları, eski sürümün assertion kırılması ve bağımsız inceleme build log’da kaydedilir; tam kapı, release, canlı shell ve insan kabulü bekler.
