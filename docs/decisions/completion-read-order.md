# Tamamlanabilirlik aramasında okuma sırası ve ifade prefix’i

## Sorun

Özel tanık araması, kısa ve uygun bir sibling okumasından önce derin bir uyumsuz alt ağacı geziyordu. Bir binary ifadenin sol operand’ı tamamlandığında da dış sonuçla çelişkisini ancak sağ operand’ın seçeneklerini taradıktan sonra denetliyordu.

## Karar

- Genel okuma navigasyonu seviye seviye gezilir. Aynı seviyenin bütün terminal okumaları, callable üyelerin argument aramasından ve daha derin member yollarından önce denenir. Her yol kendi tür geçmişini taşır; aynı türdeki sibling yollar birbirini kapatmaz. Terminal okuma, yeni bir type döngüsüne girmeden önce sınanır.
- Boş bir değerin özel tanığı, yazılmış ve görünür gerçek member okumalarını container veya çağrı kurmadan önce dener. Kamuya sunulan seçeneklerin sırası ve kapsamı değişmez.
- Binary prefix’in gerçek sol operand’ı tamamlanınca bütün dış ifade mevcut checker’dan geçirilir. Sağ operand gerçek unresolved hole olarak kalır: özel bir `any` değişkeniyle değiştirmek `duration + time` gibi gerçek sonuç alternatiflerini kaybederdi. Kesin uyumsuzlukta sağ operand aranmaz.

Tanıklar tasarıma veya kullanıcı taslağına yazılmaz. Kaynak `any` kuralları, overload’lar, çağrı derinliği ve son komut denetimi korunur. Keyfi arama sınırı, kaldırılmış bir özellik veya editöre özgü bir yol eklenmez. Bu bir dil kuralı değişikliği değildir; [08 §8.6](../language/08-document-editor.md#86-değer-kurma) uygulanır.

## Kanıt sınırı

İki yeni regresyon aynı test dosyasıyla `229637b` ürününde derlenip assertion ile kırılır. Üç yeni koruma ve önceki 36 kontrol iki sürümde de geçer. Bu aşama tam playground replay’inin veya MVP2 kabulünün tamamlandığını göstermez; dıştaki eksik çağrının ilgisiz hata üzerindeki etkisi ayrı incelenir.
