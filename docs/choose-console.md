# Seçenek konsolu: H0 mekanizma denemesi

`desen choose --package <klasör> --output <yeni-klasör>` core'un gerçek komut ve değer seçeneklerini numaralı gösterir. Sadece seçilmiş literal veya ad alanında metin kabul edilir. Tamamlanan değer açık Apply seçimiyle uygulanır; Cancel taslağı atar, Export yeni klasöre canonical tasarımı ve varlıkları yazar. Quit veya EOF çıktı yaratmaz.

Konsol ayrı bir seçenek modeli veya editör backend'i içermez. Desen arayüzü aynı seçeneklere dilin genel köprüsünden erişir. Bu konsol, tasarımcının seçerek kurma deneyini düşük maliyetle ölçmek için MVP2 H0 adımıdır.

Beş yürütülebilir test ekransız mekanizmayı doğrular: numaralarla kurulan action çalışır; iptal belgeyi korur; sayısal alanda kod reddedilir; iki canvas koordinatı ayrı açık seçilir; Quit kaydetmez. Aynı testler önceki CLI'da assertion ile kırılır. Rapor seçim/komut/ret sayısını, ad/literal girişini, seçenek büyüklüklerini ve sorgu süresini verir. İnsan denemesi henüz yapılmadı; bu testler H0 veya MVP2 insan kabulü değildir.
