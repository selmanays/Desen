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

Canlı deneme 30 Eylül 04:38–04:46’da `5a4add9` runtime’ı ile ayrıca geçti.
Web boş başlığı reddetti; gönderimde `Adding…`, 201 sonrasında otomatik liste
yenilemesi gösterildi. macOS aynı backend’i okuyup yeni görev ekledi ve 409
hatasını duplicate mesajına eşledi. Alternatif backend’de yalnız bindings
seçimi değişti; native ekleme, web okuması ve 400 duplicate mesajı geçti.
Web’de GET 500 sonrası gerçek Retry, GET 200/empty durumuna döndü. Canlı
piksel eşitliği iddia edilmez; bütün tick ve CPU piksel eşitliği yukarıdaki
belirlenimli testin kanıtıdır.

Dönüşte playground yeniden açıldı; tarayıcı kayıt baytları ve last-good
arşivinin SHA256’sı yedekle aynıydı. Native last-good yedeği geri kondu.
Kaynak playground ve insan kontrol işaretleri değiştirilmedi. Yerel kanıt
`.work/review-evidence/mvp2-live/` altındadır. Bu, kodsuz insan kurulumunun
kabulü değildir.

## Canlı hazırlık

`scripts/trial.sh prepare` statik dosyaları `target/trial-web/` altında
hazırlar ve listener açmaz. Mevcut :8000 projesinin yedeği korunduktan
sonra `scripts/trial.sh app --delay-ms 800` web ve API'yi aynı 8000 origin'inde
sunar. `--alt` hem alternatif backend biçimini hem bindings seçimini
birlikte değiştirir; package değişmez. `--fail-list`, yükleme hata ekranını
kontrol etmek içindir. Dönüşte playground kendi package'ıyla açılır.
[İzolasyonun sınırı](decisions/single-origin-trial.md) ortak last-good
archive cache'ini ayrıca açıklar.
