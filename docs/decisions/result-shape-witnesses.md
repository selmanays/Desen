# İç içe çağrıda gerçek sonuç biçimini korumak

## Sorun

Bir çağrının argument’ı `any` olabilir; dışarıda istenen sonuç yine tasarımcının tanımladığı bir record veya koleksiyon türüdür. İç çağrıya geçerken bu bilgi kaybolunca geçerli bir lambda gövdesi yerine ilgisiz çağrılar aranıyordu. Boş sonuç verebilen, required lambda alan çağrılar da sabit hesaplanabilecek bir sonuç gibi deneniyordu.

## Karar

- Dış sonuç türleri özel aramaya ipucu olarak taşınır. Gerçek argument türü, overload, scope, kaynak grameri ve tasarımcının seçimi değişmez.
- `any` sonuç için gereken record alanları, gerçek alan adı ve değer girişleriyle kurulabilecek özel bir devam olarak denenir. Named ve koleksiyon türleri mevcut type çözümünden gelir; tekrar ziyaret edilen türler aramayı durdurur. Açık record’un mevcut alanları korunur; bitirilmiş record’a alan eklenmez.
- Map’in seçilmiş eleman türü korunur. Bir ipucu daha geniş görünse bile her üretilen alan değeri özgün eleman Hole’u üzerinden gerçek expression checker’dan geçer. `list<any>` ipucu, `list<text>` alanına sayı yazma izni vermez.
- Özel Hole araması yalnız kök değişkenleri değil, mevcut genel okuma navigasyonunu da dener. `$document.pages` gibi member yolları conditional içinde de erişilebilir olur; mevcut type/path döngü denetimi ve çağrı derinliği korunur.
- Aynı `any` türünün dış argument’ta görülmesi, farklı bir lambda gövdesinin yazılmış somut sonuç biçimini denemesini engellemez. Somut türlerin döngü denetimi korunur.
- Lambda argument’ı yalnız callable kabul ediyorsa düz değer türü `never` olabilir. Lambda devamı kendi imzasıyla sınanır; başka bir düz değer Hole’unun `never` döngü kaydı bu devamı kapatmaz.
- Conditional’ın kurulmuş ilk dalı, unresolved ikinci dal `any` olsa bile bütün ifadeyle uyuşamıyorsa ikinci dal aranmaz. Geçerli genel okumalar ve normal checker’ın tür birleştirmesi korunur.
- Optional sonucu dolu bir sonuca daraltma yolu, yalnız gerçek sabit gramerle kurulabilen ve bu build’de hesaplanabilen çağrılarda aranır. Required lambda sabit gramerde yoktur. Optional hedef, `any` ve presence test kullanımları mevcut checker kurallarıyla kalır.

Tanıklar belgeye veya taslak adımlarına yazılmaz. Sunulan devamın tamamı normal checker ve komut geçerliliğinden geçer. Bu karar bir ürün veya dil kuralını değiştirmez; [08 §8.6](../language/08-document-editor.md#86-değer-kurma)’daki gerçek, tamamlanabilir seçenek şartını uygular. Editöre özel arama, keyfi derinlik sınırı veya test süresi artışı eklenmez.

## Kanıt sınırı

Hedefli kontroller, taban regresyonları ve bağımsız inceleme aşama kaydında belirtilir. Tam playground replay’i, entegrasyon kapıları ve insan kabulü ayrı kanıtlardır.
