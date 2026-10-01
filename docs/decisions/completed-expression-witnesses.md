# Tamamlanmış ifadeyi yeniden aramadan kullanmak

1 Ekim 2026 · Çalışma dalı; tam MVP2 kabulü değildir.

Özel tamamlanabilirlik araması, başka bir alan açıkken tamamlanmış alt çağrıları ve operandları yeniden dolaşıyordu. Tamamlanmış Call/Text/Index/Unary/Binary için gerçek `part.value()` aynı checker context ve scope ile doğrulanır, sonra mevcut devam callback'ine verilir. Tanık tasarıma yazılmaz; public seçenek ve normal kaynak checker'ı değişmez. Record/Control/Repeat ve açık parçalar eski aramayı korur.

78 özel kontrol geçti. Birebir test dosyası tam `9ffb806` arşivinde derlendi: 77 kontrol geçti; tamamlanmış nested call için ziyaret sayısı assertion'ı üç yerine bir beklendiğinden kırıldı. Güncel checker'ın uyumsuz tamamlanmış çağrıyı reddetmesi ve açık çağrının argüman aramasını sürdürmesi iki sürümde de geçen korumalardır. 10 public çağrı kontrolü ve normatif örnekler geçti; bağımsız sekiz-ilke kaynak incelemesi PASS. Bu dar işlem sayısı kanıtı tam kurulum süresinin veya insan arayüzünün kabulü değildir. Dil kuralı değişmedi.
