---
type: decision
status: current
scope: core
---

# Page ile Thing ayrımı

Tarih: 2026-10-03

Kurucunun bu turdaki isteği: yeni bir çalışma alanı, tasarımcı Thing ekleyene kadar boş kalmalı. Çalışan Playground aynı editörün sürüm 1’idir; sürüm 2 onun devamıdır.

Eski model `screens/<ad>.dsn` dosyasını tek bir `thing <ad>` ile eşitliyordu. Bu yüzden yeni çalışma alanı komutu otomatik katman yaratıyordu. Katmanı görünmez yapmak bu yanlış ilişkiyi korurdu.

Çalışma alanı `page` belgesidir; sıfır veya birden fazla bağımsız Thing taşır. `create(page)` yalnız Page oluşturur. `add(area)` tasarımcının istediği Thing’i ekler. Arayüzdeki `+ Screen` adı bu çalışma alanı için `+ Page` olur. Çalışan uygulamanın ekranı ise tasarımcının bir kök Thing’e açıkça verdiği `structure.screen` rolüdür; giriş ekranı ayrıca seçilir.

Template, `templates/` içinde bağımsız yeniden kullanılabilir Thing tanımı olarak kalır. Page adı ve kanvas konumu Thing’in görünümünü, davranışını veya çalışma kimliğini belirlemez. Yeni proje boş Page ile başlar; engine ekran, root veya tasarım değeri üretmez.

Kanvas konumu sayfanın verisidir. Canvas X/Y alanları bu konumu genel `place` komutuyla yazar; Thing’in geometry satırlarına karışmaz. Bu alanlar, editörün kendi Page yerleşimini arayüzünden yeniden kurabilmesini korur. İsimsiz örneklere yeni başlık ya da başlığa tıklama davranışı eklenmez.
