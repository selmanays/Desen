# Kaydetme sonucu gerçek platform cevabıdır

**Gerekçe.** Desen'in [22. ilkesi](../decisions.md) gerçek olmayan sonuç üretmeyi yasaklar. Dosya kaydetme sözleşmesi kullanıcının seçtiği dosyayı yazar; iptal `cancelled`, tamamlanan yazma `success` olur ([09 §5.3](../language/09-engine-publish-security.md), [system.file.save](../language/schema/05-motion-responsive-system-structure.md)). Bir indirme linkine tıklamak bu sonuçları açıklamaz.

**Karar.** Web shell `showSaveFilePicker` ve gerçek writable callback'lerini kullanır. Bu API yoksa `unsupported` sonucu verir; linke tıklamayı başarı saymaz. macOS gerçek `NSSavePanel`, `NSOpenPanel` ve dosya yazma sonucunu kullanır. URL indirmesi credential, cookie ve Referer göndermez; bu ilk taşıma redirect izlemez. Alınan byte'larla aynı gösterimin toplam uzunluğu ölçülebiliyorsa ilerleme gerçek byte'lardan gelir; yoksa `progress` atanmamış kalır.

**Sınır.** Bu, tarayıcı desteği konusunda geçici bir kapsam sınırıdır. Callback sunmayan bir platformda kaydetmeyi tamamlandı varsaymak yerine eksik yetenek açık bildirilir. Yeni bir platform güvenilir seçme/yazma/iptal cevabı sunduğunda aynı genel shell protokolüne eklenir. Bir editör arayüzü, package archive codec'i veya insan kabulü bu aşamada tamamlanmış sayılmaz.

**İptal.** Handle iptalinden sonra geç bir dosya seçimi okuma, yazma veya indirme başlatamaz. Platform programatik iptal sunuyorsa bekleyen seçim penceresi de kapanır; sunmuyorsa sonraki cevabı atılır. 09 §5.3 tablosundaki eski `file-open: yok` ve yalnız indirme iptalini belirten `file-save` cümleleri bu kuralla birlikte güncellenir.

**Sıkıştırma ve CORS.** Fetch ve native taşıma açılmış byte'ları verebilir. Encoded `Content-Length` bunları ölçmez. Web'de CORS `Content-Length`'i açıklarken `Content-Encoding`'i gizleyebilir; bu durumda da identity varsayılmaz. Kural [Fetch standardının içerik kodlama ve CORS tanımlarına](https://fetch.spec.whatwg.org/) dayanır. 09 §5.3 cevap tablosu ve schema/05 `system.file.save` ilerleme cümlesi birlikte güncellenir.
