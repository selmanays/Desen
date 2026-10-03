# Playground sürüm 2

## Property girişleri: ilk uygulanan aşama

Sağ panelin [property giriş kataloğu](property-controls.md) şemadan üretilir; hiçbir property kaldırılmaz. Boolean ve sabit seçenekler `.dsn` içindeki `property-row` seçicisiyle yazılır. Sayı/birim ve renk girişi kolaylaştırılır; metin, ifade ve bileşik değerler mevcut input'ta kalır. Bu aşama aşağıdaki tam davranış kurucusunu veya backend işlerini tamamlanmış saymaz.

Son güncelleme: 2026-10-03 · Durum: S0, A1 (web), A2, A3 ve B1a tamam; macOS'un HTTP gönderimi ayrı bir adım. Sürüm 1'in kalan kabul kontrolleri tamamlanana kadar sürüm 2'nin sonraki aşamaları bekler ([playground-v1.md](playground-v1.md), Başarı ölçütü).

Playground sürüm 2, çalışan desen editörünün devamıdır; aynı `playground.desen/` tasarımı geliştirilir. İlk sürümün kendini kurma ölçütü [playground-v1.md](playground-v1.md)'dedir. Bu sürüm vizyonun henüz kanıtlanmamış iki iddiasını ölçer ([founder-questions.md](founder-questions.md)):

- **(A)** Uygulama backend'e sadece `bindings.json` ile bağlanır.
- **(B)** Davranış kod yazmadan kurulur.

Ayrıntılı İngilizce plan ve inceleme yerel `.work/trial-*.md` dosyalarındadır.

## Deneme uygulaması: Tasks

Playground'da kurulacak bir görev listesi ve ona ekleme yapan bir form. Tasks, bu sürümün yeteneklerini ölçen küçük bir kanıt tasarımıdır; her parçası bir iddiayı kanıtlar.
- **Liste:** yükleniyor, boş, hata (tekrar dene düğmesiyle) ve hazır durumlarının hepsini gösterir.
- **Form:** boş başlık bir mesaj gösterir ve hiçbir şey göndermez. Kayıt sürerken form kilitlidir ve düğmede "Adding…" yazar.
- **Hata eşleme:** aynı başlık 409 döner, `duplicate` hatasına eşlenir ve bir mesaj gösterir.
- **Yenileme:** eklemeden sonra liste `bindings.json`'daki `refreshes` ile kendiliğinden yenilenir; tasarımda bunun için hiçbir şey yoktur.
- **API biçimi:** API listeyi `{data: …}` içinde döner; bu da `bindings.json`'da çözülür.

Contract Playground sürüm 2'de hazır verilir; editörün contract'a üye ekleme adımı ([flows.md](flows.md)) bu denemenin dışındadır.

## Kanıt ölçütleri

| İddia | Düzey | Kanıt |
|---|---|---|
| A | ekransız | Senaryolu sahte bir backend'e karşı belirlenimli test |
| A | canlı | Tarayıcıda yerel API'ye karşı |
| A | backend değişimi | Farklı biçimde ikinci bir API; sadece `bindings.json` değişir, kareler birebir aynı kalır |
| B | bugün | Tasarımcı panele Desen satırı yazar. **Kodsuz değildir.** |
| B | model | Ekranın her satırı [language/08](language/08-document-editor.md) §8.3 komutlarıyla, parametreleri §8.5–§8.6 seçenek setlerinden seçilerek kurulabilir. Kanıtı bir replay ajanıdır. Serbest giriş sadece metin, sayı, renk ve adlar içindir. |
| B | insan | Bir tasarımcı aynı seçenekleri gösteren bir editörde ekranı yardımsız kurar. **Asıl iddia budur.** |

Playground'un kendi belge modeli üstüne dar bir seçici yazılmaz. Bu, insan arayüzüyle ajanın aynı seçenekleri kullanması kuralına aykırı ikinci bir seçenek modeli olurdu ve mimari hakkında hiçbir şey kanıtlamazdı.

## Denemelerin yalıtımı

Sürüm 2, Playground'u ve testlerini geliştirir. Denemeler ayrı package'larda ve portlarda çalışır; kurucunun :8000'deki oturumu korunur.

| Alan | Kural |
|---|---|
| Sürüm geçişi | Sürüm 1'in kalan kabul kontrollerinden sonra sürüm 2 dalları main'den açılır; kapının tabanı o main'dir. Playground tasarımı ve genel `data.schema` özellikleri bu sürümün kapsamında geliştirilir. |
| Kayıtlı tasarım | İlk iş, :8000'deki kayıtlı tasarımın yedeği `.work/backup/`'a alınır (zorunlu). Web denemeleri :8000'de değil, yedekten yüklenen ayrı bir portta yapılır. :8000 ancak ekransız uyumluluk testi geçtikten sonra açılır. |
| Klasörler | Deneme `trials/` altında durur: cevap anahtarı olan package, `bindings.json`'lar, yerel API. Tasarımcının çıktıları `.work/` ya da `target/` altına yazılır. Editörün tasarımı `playground.desen/` içinde geliştirilir. Deneme build çıktıları `target/trial-web/`'e yazılır; web shell'in kodu (`crates/desen-shell-web/web/*.js`) genel ve geriye uyumlu eklemelerle değişir. |
| Package'lar | Kimlikler `desen/tasks-trial` ve `desen/editor-trial`; saklama adresleri playground'unkiyle çakışamaz. `desen/playground` kimliğini kullanan bir deneme package'ı kapıda reddedilir. |
| Portlar | Mevcut deneme scriptinde uygulama 8001, Playground'un deneme sürümü 8002, tasarımcının uygulaması 8003, API 8787. Ajanların elle denemeleri 8004 ve üstünde yapılır. Her port ayrı bir origin olduğu için tarayıcı depolaması, kota ve son başarılı arşiv önbelleği ayrışır. Script 8000'i reddeder. Geliştirme sayfaları, önbellekteki eski arşive sessizce düşmeyi kapatan bir seçenekle açılır; böylece yanlış bir "geçti" oluşamaz. API sadece `127.0.0.1:8787` Host'unu ve 8001 ile 8003 origin'lerini kabul eder; başka bir origin 403, başka bir Host 421, JSON olmayan bir POST 415 alır. |
| `bindings.json` | Sayfa adresindeki bir parametreyle verilir (`?bindings=`), mevcut `?package=` gibi. Verilmezse playground'un yükleme yolu birebir aynı kalır. Sayfanın adını verdiği dosya okunamazsa shell başlamaz ve nedeni panelde görünür; son başarılı arşiv aynı bindings'le yüklenir. Adres parametreleri (`?bindings=`, `?package=`, `?wasm=`) sadece sayfanın kendi origin'ini gösterebilir: bir link'le başka bir backend, tasarım ya da engine verilemez. |
| Dallar | Her aşama kısa ömürlü bir dalda yapılır ve kapılar geçince birleşir. Aynı dosyalarda çalışan performans işiyle paralel yürümez. |
| Engine | Engine denemeyi bilmez; hiçbir özel durum, bayrak ya da yol yoktur. Yeni yapılar spec'in kendi özellikleridir ve bir yapı alt küme için tamamlanana kadar R7403 ile reddedilmeye devam eder. |

**Her birleşmede kapılar:**
- `scripts/check.sh` yeşildir.
- Deneme kapısı (`scripts/trial-guard.sh DAL`) main'in checkout'undan çalıştırılır ve deneme dalını yargılar; dalın kendi kopyası yargıç olamaz, çünkü aday dal onu zayıflatabilir. Mevcut kapı altyapı denemesi için yazılmıştır; Playground ve schema değişiklikleri başladığında beklentileri sürüm planına göre güncellenmelidir. Dalın kapıya ve `check.sh`'a yaptığı değişiklikler gözden geçirilmek üzere gösterilir. Sürümün kontrolleri şunları korur:
  - playground'un mevcut yetenekleri ve onları sınayan testler;
  - kayıtlı tasarımın `localStorage` anahtarı (`desen:<hex adres>`) ve kodlaması değişmemiştir (`crates/desen-shell-web/web/tests/storage.test.mjs`); `crates/desen-shell-web/web/` altındaki her fark gözden geçirilmek üzere listelenir;
  - playground senaryosunun kareleri, request'leri, kayıt baytları, diagnostic'leri ve semantics çıktıları sürümün beklenen davranışıyla uyuşur;
  - paneli kuran atanabilen `data.schema` entry'lerinin uyumluluğu korunur.
- Uyumluluk testi: her tür değeri içeren bir playground belgesi kayıttan hatasız yüklenir ve baytı baytına aynı geri yazılır.
- Playground'un seçim karesi ölçüm kapısı geçer: release build'de 20 seçim değişiminin medyanı en çok 16 ms'dir (bugün yaklaşık 2,5 ms).

## Aşamalar

| Aşama | İş | Sonuç | Gün |
|---|---|---|---|
| S0 | İskelet ve kapılar: yedek, cevap anahtarı package'ı, yerel API, deneme scripti, uyumluluk testi, deneme kapısı. **Tamam.** | Temel | 1–2 |
| A1 | HTTP taşıma: `http` request'i ve web shell'de gönderim. macOS gönderimi A4'ten önce ayrı bir adımdır. **Web tamam.** | A: altyapı | 2–3 |
| A2 | Binding adapter: `bindings.json` okuma, request kurma, tipli JSON, hata eşleme. **Tamam;** runtime'a A4'te bağlanır. | A: eşleme | 3–4 |
| A3 | Contract kontrolleri (D40xx). **Tamam.** | A ve B için gerekli | 1–2 |
| A4a | Source'lar: response task'ı ve bir yükleme, ekransız | A: liste | 2–3 |
| A4b | Argüman değişimi, bayat cevaplar, unmount, `reload` | A: liste tam | 2–3 |
| A5 | `invoke`, handle'lar, `refreshes` | A: form | 2–3 |
| A6 | Kabul testi, backend değişimi, canlı deneme | **A kanıtlandı** | 1–2 |
| B1a | Komutlar ve yapısal seçenekler. **Tamam:** Tasks ekranının yapısı seçerek kuruluyor; kalan 21 satır B1b'nin. | B: mekanizma | 3–4 |
| B1b | Değer kurucu: ifadeler ve action'lar; sunulan her seçenek hatasız tamamlanabilir | B: mekanizma | 5–7 |
| B2 | Replay ajanı ekranı sadece seçerek kurar; ikinci bir ekranla da denenir. Playground sürüm 1'in kendini kurma betiği ([playground-v1.md](playground-v1.md)) aynı adımları seçeneklerle tekrar kullanır. | **B modelde kanıtlandı** | 2–3 |
| H0 | Ucuz insan denemesi: numaralı seçimlerle çalışan bir konsol | Seçerek kurmanın bir insan için işleyip işlemediği | 1–2 |
| — | **Kontrol noktası:** H aşamalarına B2 ve H0'ın ölçümleriyle karar verilir. | | |
| H1–H4 | Playground arayüzünün geliştirilmesi (seçiciler, dosya açma ve kaydetme, çalıştırma), tasarımcı oturumu | **B insanda kanıtlandı** | 15–21 |

A ve B yolları birbirinden bağımsızdır ve paralel yürüyebilir. A yolu, performans dalgasının `runtime/mount.rs` ve `reactive/` üzerindeki işi birleştikten sonra A4'e girer.

## Riskler

- **Asıl zorluk uygulama değil.** Engine'de contract runtime'ı yok ve henüz bir seçenek modeli yok; sürenin çoğu bunlara gider.
- **Seçerek kurmanın bir tasarımcıya zor gelme ihtimali.** Bu yüzden H0, H aşamalarından önce gelir.
- **Performans işiyle aynı dosyalar.** Sıra buna göre kurulur.
- **Gerçek zamanlı kontrol olmadan sunulan seçenekler çıkmaza düşebilir.** B1b her seçeneğin tamamlanabilir olmasını ister; olmayanlar sayılır ve raporlanır.
