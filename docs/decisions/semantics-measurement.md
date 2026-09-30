# Erişilebilirlikte ölçü yokluğu

30 Eylül 2026. Otomatik ayıklama, ilk kez pencere dışında kurulan item'ın altını henüz yerleştirmeyebilir. Geometry doğru olarak `none` döndürürken erişilebilirlik çıktısı sıfır dikdörtgen gönderiyordu; böylece tüketici ölçülmemiş alanı pencerenin başlangıcında sanıyordu.

**Karar:** `SemanticsNode.bounds` optional olur. Ölçülmemiş node `none` taşır; rolü, adı, state'leri, action'ları ve ağaç sırası korunur. Gerçek yerleşimden sonra aynı node güncellenir. Item'ın yerleştirilmiş kutusu ve daha önce ölçülen descendant'ın son gerçek kutusu mevcut S7 kurallarını izler.

Desen genel arayüzleri ve erişilebilirliği desteklemelidir; node'u silmek yetenek kaybı, bütün görünmeyen alt ağaçları erişilebilirlik için dizmek otomatik performanstan taviz olurdu. Yokluğu protokolde açıkça taşımak iki ilkeyi de korur. Tüketici işlem için gerçek ölçü gerekiyorsa normal scroll/reveal yolunu kullanır. Editöre özel ölçü, görünürlük veya yerleşim kuralı eklenmez.
