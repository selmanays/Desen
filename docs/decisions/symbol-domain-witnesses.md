# Generic symbol girişinin yazılmış sonuç alanıyla sınanması

## Sorun

Generic lambda’nın `any` gövdesindeki bir record alanı, dışarıda yazılan record türüyle sınırlanabiliyor. Alan `page | template` kabul ederken, özel symbol tanığı yalnız `symbol-1` deniyordu. Bu geçersiz tanık yüzünden gerçek `page` girişiyle tamamlanabilen symbol formu ve ad girişi sunulmuyordu.

## Karar

Symbol formu ve ad girişinin özel tamamlanabilirlik denetimi, gerçek Hole’un türünde ve mevcut sonuç ipuçlarında yazılmış symbol alanlarını dener. Named türler mevcut resolver ile açılır; list/map/record içinde yalnız yazılmış domain’ler aranır. Ziyaret edilen türler tekrar açılmaz. Özgün fresh ad tanığı korunur.

Bu adlar public ad listesine eklenmez. [08 §8.7](../language/08-document-editor.md#87-adlandırma) uyarınca engine’in ürettiği ad ve serbest ad girişi aynı kalır. Tasarımcı gerçek adı kendisi girer; literal parser ve bütün dış ifadenin checker’ı onu denetler. Başka bir alanın etiketi yanlış konumda geçerli sayılmaz. `none` veya `any` yeni bir domain oluşturmaz; özel tanık tasarıma yazılmaz. Kaynak türleri ve dil kuralı değişmedi.

## Kanıt sınırı

Yeni regresyon generic record sonucundaki yazılmış `page` etiketinin tamamlanabildiğini, yazılmamış bir etiketin üretilemediğini ve public ad listesine dış domain’in eklenmediğini sınar. Açık symbol’un özgün fresh tanığı ayrıca korunur. Aynı final test dosyası eski üründe derlenerek yeni regresyonu assertion ile kırar.

Gerçek ilk derived list, metin interpolation’ı, generic record ve son sıralama lambda’sı dahil, yalnız gerçek seçeneklerle 31,99 saniyede tamamlandı. Bu tek satırın kanıtıdır. Tam 908 adım, toplu kapı, release ölçümleri, canlı shell ve insan kabulü ayrıca bekler; sonuçlar build log’dadır.
