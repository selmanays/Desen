# Eksik yapının özel prefix tanığı

## Sorun

Bir generic lambda'nın record sonucu dışarıda yazılmış bir türle denetlenirken, özel arama önce `field-1` adını veya gerekli alanları eksik bir record'u deniyordu. Yazılmış alan türü de mevcut isimsiz/generic Hole için kullanılmıyordu. Yanlış ilk değerin ardından diğer alanların bütün devamlarını denemek gereksiz aramaya yol açtı.

## Karar

- Özel ad tanığı önce mevcut bağlamın alan adlarını ve yazılmış dış sonuç biçiminin alanlarını dener. Serbest ad girişi aynı tanıkları kullanır. Public alan adı listesi [08 §8.6 madde 11](../language/08-document-editor.md#86-değer-kurma)'deki mevcut bağlam adları, `field-<n>` ve serbest giriş kuralını korur.
- Tam required biçim tanıkları, gerekli alanları eksik adaylardan önce denenir. Önceki partial, closed ve mevcut alan adayları korunur.
- Yazılmış bir alanın türü, özel adayın sonuç bağlamına rehberlik eder. Çağrı, okuma ve operatör operandlarının dildeki türleri, yazılmış değerler ve ifadenin AST'si korunur. Conditional'ın yalnız sonuç dalları bu ipucunu alır. Rehbersiz özgün aday ayrıca denenir. Her tamamlanan değer özgün `open.item` türüyle ve bütün dış ifadenin gerçek checker'ıyla denetlenir.
- Açık record içindeki geçerli alan sonucu, diğer required alanlar henüz yazılmadı diye elenmez. Her yazılmış sonuç biçimi ayrı özel prefix olarak, eksik alanları gerçek Hole kalacak şekilde denetlenir. Aynı kural hem local unary/binary hem bütün property probunda kullanılır. Bitirilmiş veya adlandırılmayı bekleyen record genişletilmez; eklenen Hole'lar aktif alandan sonra gelir.
- Tipli record'da henüz yazılmamış required alanlar ve açık match'in gelecekteki wildcard kolu da özel prefix'te gerçek Hole olarak korunur. Genişleme yalnız mevcut aktif alt parça varken yapılır; yeni Hole aktif hedefi değiştirmez. Kapalı yapı, optional alanlar ve zaten yazılmış wildcard korunur. Kaynak checker'ın eksik alan veya exhaustive match denetimi gevşetilmez.
- Bir record alanı tamamlandıktan sonra, diğer alanlara geçmeden önce gerçek prefix denetlenir. İlgisiz alanları aramak, ilk alanın kesin tür hatasını düzeltemez. Sabit bağlamlar bu erken elemeye sokulmaz.

İlk denemede dış sonuç adlarını public listeye de ekledim. Bağımsız inceleme bunun spec'in seçenek listesiyle çeliştiğini buldu. Gerekli özel tanık düzeltmesi mevcut public kuralla yapılabildiği için bu genişleme geri alındı; normatif kural değişmedi.

Bu tanıklar tasarımcının taslağına veya belgeye yazılmaz. Ürün adı/rolü, özel editor yolu, performans ayarı veya arama sınırı eklenmez. Testler literal record ve ifade record biçimlerini, geçerli instance argument'ını, yanlış alan türünü, kapalı record'u, taslağın değişmemesini ve operatör içinde eksik required alanı birlikte sınar. Tam replay, toplu kapı, release ve insan kabulü ayrıca bekler.

## Kanıt sınırı

59 özel kontrol geçti. İlk negatif fixture yanlış seçilmişti: `appearance.border` composite grup olduğu için doğrudan record zaten D2101 ile reddediliyordu. Geçerli, tipli template argument'ı ve Length olumlu kontrolüyle değiştirildi. Operatör kontrolünün gerçek continuation'ında instance'ın kendi local state'ini okumak da D3004 ile reddedildi; state host parent'a taşındı. Bu iki fixture hatası ürün düzeltmesi veya regresyon kanıtı sayılmaz.

Bağımsız kaynak incelemesi, local unary/binary probunun da açık prefix'leri ayrı denemesi gerektiğini buldu. Bu eksik yol kapatıldı. Daha geniş API testi, açık match içinde `!=` seçiminin eksik olduğunu assertion ile buldu: gelecekteki wildcard taslakta henüz yokken tamamlanmış kaynak gibi denetleniyordu. Bu test düzeltmeden sonra 1,51 saniyede geçti; özel tanık, public taslağı değiştirmedi. Sekiz hata türü için son kaynak sonucu PASS. Eski commit ve API test sonuçları build log'da ayrıca kaydedilir. Gerçek ilk derived replay alan adını geçti; metin interpolation'ındaki çağrı araması ayrı bir engel olarak sürüyor.
