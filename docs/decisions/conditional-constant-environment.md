# Sabit çağrıda koşullu ortam gereksinimi

30 Eylül 2026 · Genel checker kararı; mevcut 05 §5.9 ve §15.6 kuralını uygular.

Şemanın `env` bayrağı function'ın ortam okuyabildiğini söyler. `make-time`
ve `time-parts`, açık `utc` ile ortam okumadığı için bu bayrak tek başına
bütün çağrılarını sabit konumdan çıkaramaz.

Boolean metadata korunur; argument koşulları için ikinci bir tablo
kurulmaz. Sabit grammar'ına uyan ve `env` işaretli çağrı, gerçek checker
type ve imza bilgisiyle
ortamsız `ConstEnv` içinde değerlendirilir. Değer veya ortamdan bağımsız
kesin hata sabitlik kanıtıdır. Ortam, çözülemeyen kaynak, desteklenmeyen
özellik ya da adım bütçesi nedeniyle bilinmeyen sonuç sabitlik kanıtı değildir.

Bu seçim ayrıntılı koşulları metadata'da sunmak yerine gerçek evaluator'a
bırakır. Engine ortam uydurmaz; tasarıma değer, zaman dilimi veya function
argument'ı yazmaz. `now`, `uid`, lambda ve çağrı içindeki `var()` sınırları,
local-zone için mevcut R7403 ve sabit değerlendirme bütçesi korunur.
