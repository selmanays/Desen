# Tasks denemesinin açık tasarımı

Cevap anahtarı `trials/tasks/tasks.desen/` içindedir. Engine eksik tasarım
değerlerini tamamlamaz. Ölçü ve konum, flow dağılımı, yazı stili, border
stili/hizalaması, input'un düzenlenebilirliği ve görünümü, liste flow'u ve
kaydırma ekseni bu package'ta açıkça yazılır.

`tasks_presentation` testi, mevcut 21 davranış satırını yalnız test kopyasında
çıkarır ve dinamik içerik yerlerine açık test metinleri verir. Gerçek Engine
ve CPU renderer ile dokuz metin alanının ölçülüp boyandığını, eksik ilişki
diagnostic'i ve atlanan renderer işlemi olmadığını doğrular. Bu sunum
kontrolüdür; uygulamanın backend ve action akışlarının A6 kabulü değildir.

`editor_tasks` karşılaştırması aynı 21 davranış satırını B1b'ye bırakır;
sabit satır hedefi 51'den 173'e çıkmıştır. Her sabit değer hâlâ editörün
sunduğu seçeneklerden alınmalı; replay'deki bir seçenek eksikliği,
cevap anahtarından bir değeri çıkararak gizlenmez.

`tasks_acceptance` ekransız A6 testi, hiçbir davranışı çıkarılmamış package'ı
iki farklı bindings dosyası ve belirlenimli sahte backend cevaplarıyla
çalıştırır. Loading, network error, retry, empty, boş/yalnız boşluk içeren
başlık, trim ile create, kayıt sırasında readonly/disabled kilidi, 500
hatasından tekrar deneme, duplicate ve otomatik liste
yenilemesi gerçek input/request/response yolundan doğrulanır. İlk backend
listeyi `{data: …}` içinde ve duplicate'i 409 ile, alternatif backend düz
liste ve 400 ile verir. Bütün tick çıktıları ve CPU piksel tamponları aynı
olmalıdır. Tasarım ikinci backend için değiştirilmez.

Canlı deneme ayrı bir doğrulamadır; bu aşama port açmaz. Henüz kodsuz insan
kurulumunu veya canlı web/macOS backend bağlantısını kanıtlamaz.
