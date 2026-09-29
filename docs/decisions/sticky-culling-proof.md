# Sticky altında ayıklama kanıtı

## Gerekçe

[Vizyon #18](../decisions.md) yalnız görünen ve değişen için otomatik iş yapılmasını ister. [S7.4](../language/schema/03-interaction-input.md) ise görünür içeriğin kaybolmaması için bütün alt ağacın pencere dışında kaldığının kanıtlanmasını gerektirir. Sticky kaydırması yerleşimden sonra kesinleştiği için torunun ilk akış konumu bu kanıtı sağlamaz.

## Karar

Sticky ancestor’ın kaydırması kesinleşene kadar dünya dönüşümü bilinmeyen olarak tutulur. Bu kapsamdaki sanal öğeler gerçek ölçüm ve yerleşimlerini sürdürür; görünen torunlar korunur. İç scroller kendi dünya uzayında yeniden kanıt kurabilir. Tasarımcı bir performans ayarı yapmaz.

## Maliyet ve devamı

Sticky altında pencere dışındaki bazı öğeler de yerleşir. Bu maliyet görünür içeriğin doğruluğunu korur; otomatik performans hedefinin bu alandaki kalan işidir. Sonraki iyileştirme, kesinleşmiş sticky dönüşümünden bütün alt ağacın gerçek boya ve etkileşim sınırını çıkarmalı; tam yerleşim, CPU piksel ve hit-test referanslarıyla aynı sonucu vermelidir.
