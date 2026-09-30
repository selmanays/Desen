# Seçenek konsolu: H0 mekanizma denemesi

`desen choose --package <klasör> --output <yeni-klasör>` core'un gerçek komut ve değer seçeneklerini numaralı gösterir. Sadece seçilmiş literal veya ad alanında metin kabul edilir. Tamamlanan değer açık Apply seçimiyle uygulanır; Cancel taslağı atar. Konum düzenlerken X veya Y seçilir; çekirdeğin o eksene ait komutu Apply ile uygulanır, diğer koordinat korunur. Export yeni klasöre canonical tasarımı ve varlıkları yazar; içe alınmış eski `screens/` dosyaları yalnız canonical page olarak çıkar. Quit veya EOF çıktı yaratmaz.

Konsol ayrı bir seçenek modeli veya editör backend'i içermez. Desen arayüzü aynı seçeneklere dilin genel köprüsünden erişir. Bu konsol, tasarımcının seçerek kurma deneyini düşük maliyetle ölçmek için MVP2 H0 adımıdır.

Yedi yürütülebilir test ekransız mekanizmayı doğrular: numaralarla kurulan action çalışır; iptal belgeyi korur; sayısal alanda kod reddedilir; iki canvas koordinatı ayrı komutlarla seçilir; Quit kaydetmez; eski screen dosyası export'ta yinelenmez; mevcut konumun tek ekseni değiştirilebilir. İlk beş test konsoldan önceki CLI'da, son iki regresyon düzeltmeden önceki konsolda assertion ile kırılır. Rapor seçim/komut/ret sayısını, ad/literal girişini, seçenek büyüklüklerini ve sorgu süresini verir. İnsan denemesi henüz yapılmadı; bu testler H0 veya MVP2 insan kabulü değildir.
