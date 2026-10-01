# Bind argument'ının bildirilmiş hücre tipi

1 Ekim 2026 · Çalışma dalı; tam MVP2 kabulü değildir.

Mevcut normatif kural `bind T` için son hücrenin bildirilmiş tipini ister. Checker ise optional bağlantıdan geçen argument'ın okuma tipini karşılaştırıyordu. `map<{ title: text }>` içindeki `$rows["a"].title` okunurken `text?` olur; hücresi `text` olduğu için `bind text` ile eşdeğerdir. `bind text?` ile eşdeğer değildir.

Bind denetimi normal expression denetimini ve `$` kökü şartını korur; hücre tipini mevcut lvalue type yordamından, narrowing olgularını temizleyerek alır. Receiver'ın alias ve optional katmanları ortak `non_optional_in` ile çözülür; normal alan okuması optional sonucunu korur. Yazılabilirlik ve runtime'da bulunamayan hedefin R7002/R7012 davranışı değişmez. Yeni editör kontrolü, varsayılan değer veya role özel kural eklenmedi.

03 §4.3 madde 4 ve 05 §9 madde 4 aynı ayrımı açıklar. Altı public checker testi optional bağlantıyı, optional hücreyi, şeffaf alias'ları, farklı bind tipinin reddini, literal hedefin reddini ve normal optional okumanın required değer olarak reddini sınar. Taban karşılaştırması ve bağımsız inceleme build log'da kaydedilir.
