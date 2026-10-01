# Değişmeyecek metin sonucunu erken denetlemek

2026-10-01 · Çalışma dalı; bütün MVP2 kabulü değildir.

## Sorun

Özel tamamlanabilirlik araması, sayı veya record sonucu gereken lambda içinde metin şablonunun bütün devamlarını deneyebiliyordu. Şablonun içeriği değişse de kendi sonucu metindir. Bu denemeler tasarımcıya yeni bir geçerli seçenek kazandırmıyordu.

## Karar

Yalnız etkin metin formunun gerçek AST prefix'i, mevcut checker'da dış ifadenin sonucuyla erken sınanır. Sonuç kesin uyumsuzsa interpolation içeriği aranmaz. Bilinmeyen tür, metin sonucunun yerine geçirilmez; prob gerçek metin düğümünü korur.

Dış çağrının gelecekteki argument'ları sonucu değiştirebiliyorsa erken eleme yapılmaz. İmza değişkenleri, variadic argument, lambda giriş/sonuç bağımlılığı ve tree bağımlılığı birlikte izlenir. Açık `any` listesi veya record da bu elemenin dışındadır. Sabit çağrının literal devamı metin AST'sini normalleştirip dolu bir tarih sonucu verebilir; bu olasılık korunur. Normal kaynak checker'ı ve public seçenek grameri değişmez.

`fixed_results` tek başına bu kararı veremez: şu anda bağlanmış bir generic değişken, ilerideki record alanındaki `any` ile genişleyebilir. İlk inceleme, literal tarih normalleşmesinin de korunması gerektiğini gösterdi; bu düzeltildi.

## Kanıt sınırı

73 özel kontrol güncel sürümde geçti. Birebir test dosyası tam `cb9588b` kaynaklarında derlendi: 72 kontrol geçti, yeni erken-eleme assertion'ı kırıldı. Generic genişleme ve literal tarih kontrolleri iki sürümde de geçen koruma testleridir. Bu hedefli kanıt, tam 908 adımlı kurulumun veya insan arayüzünün kabulü değildir.

Sekiz geçmiş hata türü için bağımsız son kaynak incelemesi `callable_port_review`: PASS. Geçici trace ve teşhis fixture'ları ürün aşamasına dahil değildir. Dil kuralı değişmediği için eski spec cümlelerinin değişimi yoktur.
