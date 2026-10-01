# Container argument’larının bütün alternatiflerini koruma

30 Eylül 2026 · Teknik karar.

Bir overload kümesi birden fazla record veya list argument biçimi kabul edebilir. Bunlar kaynak dilde yazılan bir union değildir; 05 §3.2’nin aynı kind class’tan en çok bir union üyesi kuralı aynen korunur. Kurucu imza alternatiflerini bir kaynak union’ına zorlayıp `Never` yapamaz ve ilk container biçimini seçerek diğerlerini gizleyemez.

Argument hole’unun özel metadata’sı alternatifleri korur. Kaynak union’ı olarak birleştirilemeyen tiplerde özel hole `any` ile taşınır ve biçim ipuçları bütün gerçek imzaları içerir; son geçerliliği yine aynı checker/komut denetimi belirler. Bu `any` source’a yazılmaz. Record/list formunun altında bu yapılardan üretilen sonlu bir biçim seçimi sunulur. Seçilen biçimin alanları/item tipi korunur. Seçenek denetimi bütün bu alternatifleri ayrı ayrı sorar; imzalar, overload seçimi ve runtime değerleri değişmez.

08 §8.4–8.6’daki aynı seçenek modeli kullanılır; yeni bir editor backend’i veya işlev adı tablosu gerekmez. Geçerli alternatifler hız amacıyla kaldırılmaz. Testler gerçek overload parameter metadata’sını kullanır; yasak bir source union’ı oluşturmaz.
