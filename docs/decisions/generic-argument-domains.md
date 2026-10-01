# Sonraki generic argument'ın kabul alanı

1 Ekim 2026 · Çalışma dalı; bütün MVP2 kabulü değildir.

## Bulunan hata

Kaynak checker `concat([{ title: "row" }], [1])` ve `min(5, 10deg)` ifadelerini kabul ederken, değer kurucunun sonraki argument metadata'sı önceki record veya number binding'ini kesin sınır sayıyordu. Bu iki geçerli devam reddediliyordu. İlk örnek gerçek playground aramasında da gereksiz dalları çoğaltıyordu.

## Karar

Checker'ın next metadata'sında T/U/K join binding'i kabul alanını daraltmaz; önceki shape yalnız özel tanığı yönlendirir. N/M'nin olası numeric türleri mevcut `bind` fonksiyonuyla sınanır. Number'ın length/angle genişlemesi korunur; bağlı M başka bir türe geçmez. Tree N/R davranışı değişmez. Sabit parameter type'ları korunur.

Bu alanlar kabul kararı değildir. Her tamamlanmış gerçek argument bütün prefix ile aynı imza solver'ından, tamamlanan satır mevcut whole checker'dan geçer. Public taslağa hiçbir tanık veya değer yazılmaz. Kaynak dilin §14.3 kuralı değişmedi; 05 §5.1, §14.3 örneği ve 08 §8.6 madde 10 aynı sınırı açıklaştırdı.

## Kanıt

81 özel test güncel kaynakta geçti. Birebir test dosyası tam `746c4cf` arşivinde derlendi: 79 geçti, generic join ve N genişlemesi assertion'ları kırıldı. M duration alanını koruma testi iki sürümde de geçti. 10 public çağrı testi, gerçek normatif örnekler ve clippy geçti. Sekiz hata türünde bağımsız kaynak incelemesi PASS. Tam playground kurulumunun, release bütçelerinin ve insan denemesinin kabulü değildir.
