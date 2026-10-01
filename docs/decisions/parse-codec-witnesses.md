# Desteklenen text codec’lerinin özel tamamlanabilirlik tanıkları

## Sorun

`parse` farklı literal formatlarla farklı sonuç türleri verir. Özel aramada kullanılan genel metinler JSON sayısı veya hex renk gibi geçerli codec girdilerini temsil etmiyordu. Ayrıca uygulanmamış bir formatın optional sonucu, sabit hesaplanmış ve mevcut bir değer gibi sınanabiliyordu. `numeric`, `markdown` ve `url` bu MVP’de R7403 bildirir; yeni bir locale veya eksik uygulama değeri üretilmez.

## Karar

Genel `param: text format F` metadata’sı aynı parametrede birden çok codec tanığı taşıyabilir. JSON örnekleri gerçek serializer’dan; diğer biçimler mevcut codec’in kabul ettiği girdilerden gelir. Bu özel örnekler yalnız bir devamın varlığını sınar. Belgeye veya public seçim listesine yazılmaz; tasarımcının girdiği gerçek metin aynı checker’dan geçer.

Mevcut sabit ifade grameri, özel tamamlanabilirlik prefix’ine de uygulanır: gelecekteki Hole veya özel sabit sonuç tanığı açık kalır; sabit olmayan gerçek state okuması sonraki argument yüzünden sabit olamaz. Koşullu ifade de mevcut kurala göre sabit değildir. Özel arama, sabit sonuç gereken çağrının gerçek argument prefix’ini dalları denemeden önce mevcut sabit gramerle sınar. Sonuç türü yerine `any` koymaz. Hole içeren metin, negatif sayı ve karma uzunluk normalleşmeleri belirsiz bırakılır; gelecekteki literal grameri değişebilir. Optional sonuç isteyen bağlamda aynı form korunur. Bu ayrım yeni bir sabit ifade kuralı değildir.

Tam literal argument listesi artık değişemeyecek bir uygulanmamış format seçmişse sabit hesaplama yolu kapanır. Declared sonuç türü korunur: optional sonuca izin veren bir alan uygulanmamış format seçimini korur ve mevcut R7403 kanalını kullanır. Henüz yazılmamış optional `utc` gibi bir argument gelecekte desteklenen çağrıyı oluşturabilir; bu ihtimal erken kapatılmaz.

Önceki public test, optional konum alanında `numeric` kullanıyordu. Bu alanın `none` kabul etmesi formatın uygulanmış olduğu anlamına gelmez. Test sabit sonucu gerçekten desteklenen `json` ile sınar, optional bağlamdaki `numeric` seçeneğinin korunmasını ayrıca denetler. Required sayı bağlamı özel regresyonda açıkça belirtilir.

## Belge kapsamı ve kanıt

Schema 00 §15.2’nin format kümesi ve tekrarlanan facet kuralı, schema 04’ün `parse` metadata’sı ve ilk input-format kararı birlikte güncellenir. Function imzası ve runtime codec kapsamı değişmez. Üretilen schema tablosu ve property kataloğu aynı kaynakla senkron tutulur.

Hedefli test, tam taban assertion’ı ve bağımsız inceleme sonuçları build log’a yazılır. Bu aşama tam playground replay’i, toplu kapı, release ölçümleri veya insan kabulü değildir.
