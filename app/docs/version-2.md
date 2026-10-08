# Desen App sürüm 2

## Property girişleri: ilk uygulanan aşama

Sağ panelin [property giriş kataloğu](property-controls.md) şemadan üretilir; hiçbir property kaldırılmaz. Boolean ve sabit seçenekler `.dsn` içindeki `property-row` seçicisiyle yazılır. Sayı/birim ve renk girişi kolaylaştırılır; metin, ifade ve bileşik değerler mevcut input'ta kalır. Bu aşama aşağıdaki tam davranış kurucusunu veya backend işlerini tamamlanmış saymaz.

Son güncelleme: 2026-10-04 · Durum: S0, A1 (web), A2, A3 ve B1a tamam; macOS'un HTTP gönderimi ayrı bir adım. Sürüm 1'in kalan kabul kontrolleri tamamlanana kadar sürüm 2'nin sonraki aşamaları bekler ([sürüm 1](version-1.md), Başarı ölçütü).

Desen App sürüm 2, ürünleşen Desen editörünün devamıdır; aynı `app/app.desen/` tasarımı geliştirilir. İlk sürümün kendini kurma ölçütü [sürüm 1](version-1.md)'dedir. Bu sürüm vizyonun henüz kanıtlanmamış iki iddiasını ölçer ([founder-questions.md](../../docs/founder-questions.md)):

- **(A)** Uygulama backend'e sadece `bindings.json` ile bağlanır.
- **(B)** Davranış kod yazmadan kurulur.

Ayrıntılı İngilizce plan ve inceleme yerel `.work/trial-*.md` dosyalarındadır.

## Deneme uygulaması: Tasks

Desen App'te kurulacak bir görev listesi ve ona ekleme yapan bir form. Tasks, bu sürümün yeteneklerini ölçen küçük bir kanıt tasarımıdır; her parçası bir iddiayı kanıtlar.

Tasks denemesi `sh scripts/trial.sh tasks` ile, yerel API `sh scripts/trial.sh api` ile çalıştırılır. Bunlar Desen App’in başlatıcısı değildir; App için `sh app/scripts/web.sh` kullanılır. İki arayüz aynı anda başlatılmaz: arayüz portu 8000’dir.
- **Liste:** yükleniyor, boş, hata (tekrar dene düğmesiyle) ve hazır durumlarının hepsini gösterir.
- **Form:** boş başlık bir mesaj gösterir ve hiçbir şey göndermez. Kayıt sürerken form kilitlidir ve düğmede "Adding…" yazar.
- **Hata eşleme:** aynı başlık 409 döner, `duplicate` hatasına eşlenir ve bir mesaj gösterir.
- **Yenileme:** eklemeden sonra liste `bindings.json`'daki `refreshes` ile kendiliğinden yenilenir; tasarımda bunun için hiçbir şey yoktur.
- **API biçimi:** API listeyi `{data: …}` içinde döner; bu da `bindings.json`'da çözülür.

Contract Desen App sürüm 2'de hazır verilir; editörün contract'a üye ekleme adımı ([flows.md](../../docs/flows.md)) bu denemenin dışındadır.

## Kanıt ölçütleri

| İddia | Düzey | Kanıt |
|---|---|---|
| A | ekransız | Senaryolu sahte bir backend'e karşı belirlenimli test |
| A | canlı | Tarayıcıda yerel API'ye karşı |
| A | backend değişimi | Farklı biçimde ikinci bir API; sadece `bindings.json` değişir, kareler birebir aynı kalır |
| B | bugün | Tasarımcı panele Desen satırı yazar. **Kodsuz değildir.** |
| B | model | Ekranın her satırı [language/08](../../docs/language/08-document-editor.md) §8.3 komutlarıyla, parametreleri §8.5–§8.6 seçenek setlerinden seçilerek kurulabilir. Kanıtı bir replay ajanıdır. Serbest giriş sadece metin, sayı, renk ve adlar içindir. |
| B | insan | Bir tasarımcı aynı seçenekleri gösteren bir editörde ekranı yardımsız kurar. **Asıl iddia budur.** |

Desen App'in kendi belge modeli üstüne dar bir seçici yazılmaz. Bu, insan arayüzüyle ajanın aynı seçenekleri kullanması kuralına aykırı ikinci bir seçenek modeli olurdu ve mimari hakkında hiçbir şey kanıtlamazdı.

Sunulan her seçenekten geçerli bir değere ilerleyebilmek ürün hedefidir. Seçenekler type kurallarından gelir; bitirilen değer checker ve mevcut `complete`/`run-command` yolu ile kontrol edilir. Kanıt, tam tasarımın aynı editörde adım adım kurulmasıdır. Bütün olası devamların önceden hesaplandığı varsayılmaz.

## Denemelerin yalıtımı

Sürüm 2, aynı Desen App'i ve testlerini geliştirir. Kurucu ve ajanlar arayüzü her zaman `app/scripts/web.sh` ile 8000'de kontrol eder. Deneme kaynakları ayrı package'larda tutulur.

| Alan | Kural |
|---|---|
| Sürüm geçişi | Sürüm 1'in kalan kabul kontrollerinden sonra sürüm 2 dalları main'den açılır; kapının tabanı o main'dir. Desen App tasarımı ve genel `data.schema` özellikleri bu sürümün kapsamında geliştirilir. |
| Tasarımın kaynağı | Editörde kaydetme henüz yoktur; düzenlenen belge bellektedir. Kaynak `.dsn` dosyaları ve Git geçmişi korunur. Son başarılı arşiv önbelleği tasarımcının değişikliklerini kaydetmez. Kaydetme, dosya açma ile birlikte H aşamalarında geliştirilir. |
| Klasörler | Deneme `trials/` altında durur: cevap anahtarı olan package, `bindings.json`'lar, yerel API. Tasarımcının çıktıları `.work/` ya da `target/` altına yazılır. Editörün tasarımı `app/app.desen/` içinde geliştirilir. Deneme build çıktıları `target/trial-web/`'e yazılır; web shell'in kodu (`crates/desen-shell-web/web/*.js`) genel ve geriye uyumlu eklemelerle değişir. |
| Package'lar | Tasks cevap anahtarı `desen/tasks-trial`, editör denemesi `desen/editor-trial` package'ıdır. Desen App'in kendisi `app/app.desen/` içinde geliştirilir. |
| Çalıştırma | Arayüz ve ajan kontrolleri aynı 8000 sunucusunu kullanır. Geliştirme sayfaları `?fallback=0` ile açılır; böylece yükleme hatasında önbellekteki eski arşiv bir "geçti" sonucu oluşturmaz. Canlı backend denemesinin yerel HTTP API'si ayrı bir servistir; arayüz için yeni port açılmaz. |
| `bindings.json` | Sayfa adresindeki bir parametreyle verilir (`?bindings=`), mevcut `?package=` gibi. Verilmezse app'in yükleme yolu birebir aynı kalır. Sayfanın adını verdiği dosya okunamazsa shell başlamaz ve nedeni panelde görünür; son başarılı arşiv aynı bindings'le yüklenir. Adres parametreleri (`?bindings=`, `?package=`, `?wasm=`) sadece sayfanın kendi origin'ini gösterebilir: bir link'le başka bir backend, tasarım ya da engine verilemez. |
| Dallar | Her aşama kısa ömürlü bir dalda yapılır ve kapılar geçince birleşir. Aynı dosyalarda çalışan performans işiyle paralel yürümez. |
| Engine | Engine denemeyi bilmez; hiçbir özel durum, bayrak ya da yol yoktur. Yeni yapılar spec'in kendi özellikleridir ve bir yapı alt küme için tamamlanana kadar R7403 ile reddedilmeye devam eder. |

**Her birleşmede kapılar:**
- `scripts/check.sh` yeşildir.
- Deneme kapısı (`scripts/trial-guard.sh DAL`) main'in checkout'undan çalıştırılır ve deneme dalını yargılar; dalın kendi kopyası yargıç olamaz, çünkü aday dal onu zayıflatabilir. Mevcut kapı altyapı denemesi için yazılmıştır; Desen App ve schema değişiklikleri başladığında beklentileri sürüm planına göre güncellenmelidir. Dalın kapıya ve `check.sh`'a yaptığı değişiklikler gözden geçirilmek üzere gösterilir. Sürümün kontrolleri şunları korur:
  - app'in mevcut yetenekleri ve onları sınayan testler;
  - shell'in `state.persistence` için sunduğu saklama protokolü ve kodlaması uyumludur (`crates/desen-shell-web/web/tests/storage.test.mjs`); `crates/desen-shell-web/web/` altındaki her fark gözden geçirilmek üzere listelenir;
  - app senaryosunun kareleri, request'leri, saklama request baytları, diagnostic'leri ve semantics çıktıları sürümün beklenen davranışıyla uyuşur;
  - paneli kuran atanabilen `data.schema` entry'lerinin uyumluluğu korunur.
- Belge uyumluluğu: her tür değeri içeren package dosyaları hatasız okunur ve canonical metne aynı yazılır. Editörün kaydetme özelliği geldiğinde kayıt uyumluluğu ayrıca sınanır.
- Desen App'in seçim karesi ölçüm kapısı geçer: release build'de 20 seçim değişiminin medyanı en çok 16 ms'dir ([güncel ölçümler](../../docs/performance.md)).

## Aşamalar

| Aşama | İş | Sonuç | Gün |
|---|---|---|---|
| S0 | İskelet ve kapılar: cevap anahtarı package'ı, yerel API, deneme scripti, uyumluluk testi, deneme kapısı. **Tamam.** | Temel | 1–2 |
| A1 | HTTP taşıma: `http` request'i ve web shell'de gönderim. macOS gönderimi A4'ten önce ayrı bir adımdır. **Web tamam.** | A: altyapı | 2–3 |
| A2 | Binding adapter: `bindings.json` okuma, request kurma, tipli JSON, hata eşleme. **Tamam;** runtime'a A4'te bağlanır. | A: eşleme | 3–4 |
| A3 | Contract kontrolleri (D40xx). **Tamam.** | A ve B için gerekli | 1–2 |
| A4a | Source'lar: response task'ı ve bir yükleme, ekransız | A: liste | 2–3 |
| A4b | Argüman değişimi, bayat cevaplar, unmount, `reload` | A: liste tam | 2–3 |
| A5 | Contract `invoke`, stream handle'ları, `refreshes`; sistem dosya/klasör seçimi sürüm 1'de | A: form | 2–3 |
| A6 | Kabul testi, backend değişimi, canlı deneme | **A kanıtlandı** | 1–2 |
| B1a | Komutlar ve yapısal seçenekler. **Tamam:** Tasks ekranının yapısı seçerek kuruluyor; kalan 23 ifade/bildirim satırı B1b'nin; çalışan ekranın iki viewport boyut okuması da bunların içindedir. | B: mekanizma | 3–4 |
| B1b | Değer kurucu: ifadeler ve action'lar; sunulan her seçenekten adım adım geçerli değere ilerlemek, bitişte checker kontrolü | B: mekanizma | 5–7 |
| B2 | Replay ajanı ekranı sadece seçerek kurar; ikinci bir ekranla da denenir. Desen App sürüm 1'in kendini kurma betiği ([sürüm 1](version-1.md)) aynı adımları seçeneklerle tekrar kullanır. | **B modelde kanıtlandı** | 2–3 |
| H0 | Ucuz insan denemesi: numaralı seçimlerle çalışan bir konsol | Seçerek kurmanın bir insan için işleyip işlemediği | 1–2 |
| — | **Kontrol noktası:** H aşamalarına B2 ve H0'ın ölçümleriyle karar verilir. | | |
| H1–H4 | Desen App arayüzünün geliştirilmesi (seçiciler, dosya açma ve kaydetme, çalıştırma), tasarımcı oturumu | **B insanda kanıtlandı** | 15–21 |

A ve B yolları birbirinden bağımsızdır ve paralel yürüyebilir. A yolu, performans dalgasının `runtime/mount.rs` ve `reactive/` üzerindeki işi birleştikten sonra A4'e girer.

## Riskler

- **Kalan mekanizmalar.** Engine'in contract runtime'ı ve B1b'nin değer kurucusu henüz tamamlanmadı; sürenin çoğu bunlara gider.
- **Seçerek kurmanın bir tasarımcıya zor gelme ihtimali.** Bu yüzden H0, H aşamalarından önce gelir.
- **Performans işiyle aynı dosyalar.** Sıra buna göre kurulur.
- **Seçerek kurmayı tamamlayabilmek.** Type kuralları ve checker ile sunulan adımlar aynı editörün arayüzünde denenir. Tam tasarıma ulaşamayan bir seçenek veya eksik adım başarısızlık olarak kaydedilir.
