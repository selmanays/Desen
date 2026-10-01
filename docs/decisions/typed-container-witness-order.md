# Somut container tanığını önce denemek

1 Ekim 2026 · Çalışma dalı.

Tam playground kurulumunda seçenek araması büyük kayıt tanımlarında dakikalar sürdü. Örnekleme, özel tamamlanabilirlik aramasının kurulabilecek bir kayıt tanığından önce capability alanlarını dolaştığını gösterdi.

Somut record/map/list tipinde mevcut literal ve doğrudan okumalar denendikten sonra sonlu container tanığı denenir; derin member gezinmesi onu izler. Tanık aynı checker callback'inden geçer. Mevcut tür döngüsü işareti ve çağrı sınırı korunur; başarısız denemeden sonra read/lambda/call devamları kalır. `any` hint'leri ve public seçenek sırası değişmez. Yeni tasarım değeri, ürün adı testi veya bileşen ayarı eklenmez. Dil kuralı değişmedi.

Regresyon gerçek checker'ın yanında kayıt AST'si isteyen bir continuation kullanır. Dört gramer ziyareti yeterlidir; eski sıra aynı testte beş ziyaret yapar. Bu sayaç member sorgularını saymaz; bütün kurulumun hızını kanıtlamaz. Tam replay ve insan arayüzü kabulü ayrı kalır. Test, birebir taban karşılaştırması ve bağımsız sekiz-ilke incelemesi build log'da kayıtlıdır.
