# Hesaplanmış receiver üzerinden alan okuma

1 Ekim 2026 · Çalışma dalı.

Kaynak dilin izin verdiği `$rows["a"].title` ve `first($cards).title` ifadeleri seçimlerle kurulamıyordu. `read-expression`, receiver’ı mevcut ifade kurucusuyla kurar; tamamlanınca aynı checker member navigasyonunu açar. Map/any alan adı mevcut NAME girişidir; ifade kodu girişi eklenmez. Keyword olan member adları normal NAME gramerini izler.

Bind seçenekleri normal checker’ın `$` kökü ve bildirilen hücre tipi kuralını kullanır. Okuma alias’larının mevcut izinleri değişmez. Özel sonuç probu bilinmeyen sonucu korur; tamamlanmış değer normal checker’dan geçer.

Açık record, özel tamamlanabilirlik aramasında bir sonraki alanı da tanık olarak taşıyabilir. Bu alan public taslağa yazılmaz. Her seçilmiş özel aday yalnız kendi alanlarıyla kapanır; başka bir gelecek alan onu sonradan kurtaramaz. Özgün aday ve genişleyen adaylar ayrı kalır. Arama sınırı, ürün adı testi, engine varsayılanı veya performans ayarı yoktur.

08 §8.6.1 madde 3’te form listesi ve receiver/ad açıklaması birlikte güncellendi. Hedefli test, taban kırılması ve bağımsız inceleme build log’da kaydedilir. Bu aşama bütün MVP2 veya tasarımcı kabulü değildir.
