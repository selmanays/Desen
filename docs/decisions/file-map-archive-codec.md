# Dosya map’i ve package archive’ı arasında genel dönüşüm

30 Eylül 2026 · Teknik karar.

Desen ile yazılmış editor, `format-package` sonucunu `map<text | file>` olarak
alır; shell ve embedded package sınırı `DSNPKG1` byte’ları taşır. Yalnız metin
birleştirmek asset ve vendor dosyalarını kaybeder. Editor’e özel bir arka uç
kurmak da sıradan Desen tasarımı ilkesini bozar. Genel ihtiyaç bu yüzden iki
library function’ıyla karşılanır:

- `archive-files(files: map<text | file>, name: text) → file`
- `unarchive-files(archive: file) → map<text | file>?`

İkisi de mevcut Archive codec’ini kullanır. Path/sıra/uzunluk kontrolleri ikinci
kez tanımlanmaz. `.dsn` metni UTF-8, diğer içerik kendi byte’larıyla taşınır;
package parse, format, check veya çalıştırma ayrı açık işlemlerdir. Decode
`data.package.files` ile aynı NFC text/file dönüşümünü kullanır. Yeni file
referansının boyutu gerçek içeriktir; encode adı zorunlu argument’tır ve MIME
bilinmiyorsa normdaki boş metin kullanılır. Bir kimlik, dosya adı veya byte
uydurulmaz. Shell’in byte’ı henüz vermediği file referansı boş dosya sayılmaz.

Encode geçersiz path/okunamayan içerikte R7005; yanlış argument türünde R7006
verir. Decode dışarıdan gelen bozuk veya okunamayan dosyada `none` döndürür;
kısmi başarı veya sessiz entry kaybı yoktur. Başarı yeni file referansları
oluşturabilir; archive byte eşitliği, file referans kimliği eşitliği değildir.
İşlenen gerçek archive boyutu olağan evaluation bütçesine katılır.

Bu dilim dosya seçici, kaydetme yetkisi, Run veya H0/H4 insan kabulü eklemez.
`system.file.save` için file içeriği ayrı genel action aşamasıdır. Yeni işlevler
schema metadata’sından aynı checker’a ve typed call seçeneklerine ulaşır;
editor, örnek adı veya şey rolü için özel koşul gerekmez.

Saflık cümlesi (05 §14.5 madde 1) içerik determinizmi ile file referans
kimliğini ayıracak şekilde netleştirilir. §7.2 kimlik eşitliği korunur;
§15.9 yeni file referansını açıklar. Aynı byte'ı bir kez üretip sonucunu
saklamak referansı korur; iki ayrı tahsis aynı referans sayılmaz.
