# Sabit değer kurarken sonuç türünün denetlenmesi

Tamamlanabilirlik araması gerçek checker ve sunulan seçimlerden bir devam arar. Özel sonuç tanığı yalnız bir türü temsil eder; tasarımın sabit değeri değildir. Tanıktan hareketle sabit çağrının değerini veya ortamını biliniyor saymak geçerli iç içe çağrıları gizler.

**Karar.** Sonuç türü probunda sabit grammar ve ortam denetimi gerçek devamın denetimine bırakılır. Optional parameter için başlangıç değeri yasağı ve diğer yapısal kurallar bu probda da korunur. Tanıktan etkilenen bir optional çağrı, yalnız gerçek sabit gramerle kurulup hesaplanabiliyorsa nonoptional beklenen tür sınanırken mevcut sonuç olasılığını taşır. Required lambda bu yolu açmaz; ayrıntı [sonuç biçimi kararındadır](result-shape-witnesses.md). Tamamlanan gerçek değer normal checker, evaluator ve komut geçerliliğinden geçmeden seçenek sunulmaz. Prob bayrağı yalnız özel sonuç API’lerinde açılır; kaynak denetiminde kapalıdır.

Ağaç fonksiyonunun henüz bağlanmamış R/N sonucu için yalnız record/map kind bilgisi bilinir. Somut alan listesi uydurulmaz; özel alanlar ve optional children içeren gerçek türler korunur. Optional hedef, none olasılığı nedeniyle bu kind filtresiyle elenmez.

Çağrı derinliği özel aramada sığdan derine artırılır; ertelenmiş dal yoksa arama biter. Tasarımcının değeri, belgede olmayan bir ortam, engine default’u veya arama için keyfi derinlik sınırı eklenmez. Bu özel tanıklar belgeye veya taslak kaydına yazılmaz.

**İnceleme sonucu.** İlk çözüm D3010’u topluca dışlayınca optional default yasağını da kaçırdı; somut children record’u da özel ağaç türlerini daralttı. Bağımsız incelemenin bu itirazları düzeltildi; gerçek nested constant ve optional default kontrolleri ayrı test edildi. Bunlar ürün kuralı değişiklikleri değildir.

## Tamamlanabilirlikte sonuç bilgisi

`merge` başarılı olduğunda record, list veya `expr` kökünü korur; skaler bir kökün altında birleştirilecek record bulunmaz. Library’nin bu sonuç alanı özel seçenek aramasına aktarılır. Somut alan listesi, argument tipi ya da tasarım değeri üretilmez. Optional/`any` hedefler ve presence test’leri genel checker’a bırakılır.

Bu build’in bütün argument’larda uygulamadığı bir function’ın tanığı bilinen bir sonuç değeri taşımaz. Sonuç type’ı korunur; başka bir hole o değeri hesaplanabilir hâle getiremez. Owner/platform okuyan `format-shortcut` sabit değer kuramaz. Gerçek pencere veya locale uydurulmaz; `make-time(..., utc)` gibi argument’larıyla ortam gereksinimini kaldıran çağrılar korunur.

JSON ve canonical Desen kaynak metni doğrudan ISO tarih değildir. Sabit değer aramasındaki özel typed local bu çıktı biçimini taşıyabilir; `time` probu bu durumda bilinen yokluğu korur. Araya metni değiştiren bir function girerse çıktı biçimi çıkarımı devam etmez. Bu bilgi yalnız özel probda bulunur: sıradan source checker, runtime, kaynak type’ları ve serialization hata yolu değişmez. `none`, mevcut bir değer veya `never` tanığı gibi yükseltilmez.

Tamamlanan prefix’in gerçek ifadeleri sonraki boş argument’ın özel tanığı olarak tekrar kullanılabilir. Gerçek kapsam/type/sabitlik denetimi her kullanımda çalışır. Sonuç denetimi çağrının kendi konumuna bağlanır; argument kurarken değişen active hole sonuç konumu sayılmaz. Tanıklar belgeye veya kullanıcı taslağının adımlarına yazılmaz.

Eksik argument’ın D6203 tanısı yalnız bu özel probun çağrı hata sayımında engelleyici sayılmaz; aksi durumda iç çağrıdaki hole, dış çağrının olası mevcut sonucunu yanlışlıkla kapatır. Diğer hatalar engelleyicidir; gerçek kaynak denetimi D6203’ü aynı şekilde bildirir. Doğrudan prob ve gerçek seçenekle dönüşüm kurma testleri ayrı doğrular.
