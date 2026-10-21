---
type: decision
status: current
scope: core
---

# Native shell ve platform yayını

Kurucu isteği: 18 Ekim 2026. Geliştirme Claude Code'da, yönetim ve bağımsız denetim Codex'te yürütülür. Bu belge hedefi tanımlar; tamamlanma kanıtı değildir.

**21 Ekim sürüm kimliği dönüşümü.** Bu kayıttaki Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](../../artifacts/20261021-development-versioning/history-document-originals/catalog.json) eski kimlikleri korur.

## Ortak çalışma ve güncelleme

- Aynı Desen kaynağı web, macOS ve iOS'ta ortak Core, Frame ve shell sözleşmesiyle çalışır. Native iOS shell'i genel uygulama çalıştırıcısıdır; App'e özgü kod, isim/rol testi ve ikinci belge modeli içermez.
- macOS ve iOS shell'leri ayrı adları ve AppKit/UIKit sorumluluklarıyla kalır. `desen-shell-apple` yalnız ortak Apple framework köprülerini, `desen-shell-native` ortak native çalışma politikasını paylaşır. Kurucu bu ayrımla devam edilmesini ve uyum/öz tasarlanabilirlik testlerinin korunmasını onayladı.
- Kurulu build'in gerçek binding dosyası ve engine sürümü yeni tasarımı karşılıyorsa uyumlu yayın Desen'den alınır. Binding yapılandırması veya native engine/shell değişikliği gereken build platformun dağıtım kanalından verilir; iOS App Store dağıtımında yeni mağaza sürümü gerekir.
- Eski kurulum Desen bağlantısını korur; uyumsuz paketi çalıştırmadan son uyumlu kaynağı kullanır. Yeni build'i kurunca onun binding ve engine'i için uygun yayını alır. Ayrı bir eski sürüm düzeltme hattı bu işin şartı değildir.
- Açılıştaki sorgulama, indirme, doğrulama ve kalıcı son-iyi akışı ortak katmanda (`desen_shell::update`) tek kez yazıldı; web, macOS ve iOS shell'leri aynı kararları kendi ağ ve depolarıyla yürütür. Sorgu platformu taşır; registry yalnız o platforma ulaşan yayını verir.
- Teknik binding uyumu, platformun yayın kurallarına uygunluğun tek başına kanıtı değildir.

## Desen App Publish alanı

- Yayın hedefleri web, macOS ve iOS olarak seçilir. Desen App'in kendi projesinde bu hedeflerin tümü seçili olur.
- macOS iki çıktı sunar: çalıştırıcısı içinde bağımsız `.app` ve kurulu uyumlu Desen çalıştırıcısıyla açılan tasarım paketi. Tasarımcı ihtiyacına göre çıktılarını seçer.
- iOS için native uygulama çıktısı hazırlanır; macOS'taki iki çıktı seçimi iOS'a eklenmez. Geliştirici binding ve imza yapılandırmasını sağlar.
- Seçimler kaydedilebilir yayın yapılandırmasıdır; yalnız modalda kalan geçici işaretler veya işlevsiz düğmeler olmaz. Kaynak/dil değişikliği gerekirse önce normatif sözleşme tanımlanır. Hesap, yayın, arşiv ve build işleri Core'a taşınmaz.
- Modalın kendisi App'in sıradan Desen tasarımıdır; başka tasarımlar aynı genel yeteneklerle bunu kurabilmelidir. Kayıt gerçek Save akışını kullanır; history elle yazılmaz.
- Bu aşamada responsive ekran tasarlanmaz. Aynı authored tasarım kullanılır; tasarım ölçüleri yerine cihazdan uydurma sabit ölçü konmaz.

## Kabul

1. Generic iOS fixture ve aynı App paketi simülatörde açılır; gerçek çizim, touch, klavye/IME, seçim, kaydırma, yaşam döngüsü, kalıcılık ve ağ köprüleri doğrulanır.
2. Aynı kaynağın web/macOS/iOS davranışı ortak mesaj ve Frame sözleşmesine uyar; App'e özel shell davranışı bulunmaz.
3. Uyumlu yayın mağazasız gelir; yeni binding isteyen yayın eski build'i bozmaz; yeni build kurulduğunda uygun yayın alınır. Çevrimdışı ve bozuk/eksik indirme son çalışan kaynağı korur. Gerçek hizmetlerle yapılan kanıt, yalnız sahte cevaplı testten ayrılır.
4. Publish hedefleri kaydetme/yeniden açma, gerçek çıktı indirme ve genel editör kontrolleriyle düzenleme üzerinden sınanır. App'in kendi projesini açıp yayın modalını düzenleyebilme yeteneği korunur.
5. Her yeni regresyon tabanda başarısız olmalı. `scripts/check.sh` sonunda `check: ok`, App web/authoring kontrolleri ve native smoke gerekli. Testler kaldırılmaz veya gevşetilmez; eski kaldırılmış hız/baştan-kurma hattı sessizce geri getirilmez.
6. Bağlı iPhone'a geliştirme kurulumu veya TestFlight ile gerçek cihazda açılış kanıtı gerekir; simülatör sonucu fiziksel cihaz kabulü sayılmaz. Hazır imza, hesap, bağlantı veya cihaz izni yetmiyorsa eksik somut olarak kaydedilir.
7. Mevcut GPU renderer ticari mobil yayın önkoşulu korunur. CPU ile geliştirme/simülatör/cihaz kanıtı ticari hazır diye sunulmaz.

## Yönetim sınırı

Çalışma başlamadan mevcut kirli ağacın diff ve durumu `target/codex-ios-shell-supervision-20261018/` altında korundu. Mevcut işler silinmez, toptan commit edilmez. Push, genel yayın ve npm yüklemesi önceki onay sınırlarını korur. Kurulum/indirme, sudo, yeni güvenlik yetkisi ve hesap sözleşmeleri için ilgili kullanıcı onayı gerekir. Rutin kod, test ve geri alınabilir yerel işlemler işi yönetme yetkisi içindedir.

Durum (21 Ekim 2026, 16:55 İstanbul): iOS geliştirme kabulü ve main/uzak Git/VPS teslimi tamamlandı. Kaynak ve ham kanıtlar `target/codex-ios-shell-supervision-20261018/` altında korunur.

- Genel iOS fixture/App ve on adımlı gerçek UIKit simülatör kontrolü geçti. Son normal imzalı uygulama iPhone 12 Pro'ya kuruldu; kurucu seçim içi dokunma/uzun basma, Tümünü seç sonrası Kopyala, Kopyala→sil→Yapıştır ve yazınca menünün kapanmasını kabul etti. Try demo/Entry'de gerçek Japonca Romaji adayı seçip İngilizce yazmaya devam etti; sorun görmedi. Bu, bütün dillerin ve IME uç durumlarının kabulü değildir.
- Ortak Core/Frame, genel Apple köprüsü ve tek güncelleme politikası korunur. Son kaynakta `check: ok`, ayrı App web 143/143, authoring 7 geçti; mevcut 8 manuel giriş çalıştırılmadı. Gerçek macOS pencere smoke'u 41 adımı geçti. Uzun App script senaryoları 14/14; yeni regresyonların taban başarısızlıkları ayrıca kayıtlıdır. Son ürün farkı SHA256 `61fbe70f2bc1f6c2929e655bd338fbd134118e3195c1e06282ed7623d0063d82`.
- Üç platformda gerçek bindings+engine uyumlu seçim matrisi geçti: yeni bindings 0.0.9, eski bindings 0.0.7 seçiyor. Önceki iPhone'da gömülü eski kaynaktan public 0.0.9 indirme/kayıt ve sonraki ayrı süreçte güncel kaynağı açma gözlendi. İnsan uçak modu/Wi-Fi kapalıyken kayıtlı Current ile açılışı doğruladı. Bu, bozuk Current üzerinden fiziksel Source::LastGood dalının ölçüldüğü veya çevrimdışı hesap erişimi sağlandığı iddiası değildir; ortak bozuk/eksik indirme korumasının ayrı kanıtları korunur.
- App'in gerçek Save/Export/yeniden açma akışında dört hedefin kalıcılığı ve kaynak eşitliği geçti. Kurucu web-only 0.0.8 ve dört hedefli 0.0.9 yayınını yaptı; gerçek public metadata ve indirilen 37 dosyalı kaynak arşivi doğrulandı. İki yayının ham `outputs` yanıtı yakalanamadı; kurucu bu açık kanıt sınırıyla devamı onayladı. Yeni yayın tekrarıyla kanıt üretilmez; history elle yazılmadı.
- macOS bağımsız `.app`, `.desen` ham paket ve mevcut geliştirme imzalı iOS `.app` çıktıları üretildi; içerik/Mach-O/imza/kaynak kontrolleri kaydedildi. Normal macOS uygulaması açıldı. Bunlar App Store, TestFlight veya son kullanıcı dağıtımının kabulü değildir.
- Ortak engine'in mevcut fontlarında Japonca glifler ve normun istediği renkli emoji ailesi eksik. Doğru CJK/emoji çizimi tamamlandı sayılmaz; platform fontuyla geçici yama eklenmedi. Ticari mobil yayın için GPU renderer önkoşulu sürer; CPU geliştirme kanıtı ticari hazır diye sunulmaz.
- Test edilmiş ürün kaynağı `1dd67a17d6e1195a1450633cd62eeaaab42c6d09` main ile birleştirildi ve origin/main'e gönderildi. Kapsam dışı kirli işler korundu. Aynı commit VPS'te çevrimdışı/yetkisiz derlendi; beş paketin 174 testi ve üç normal ELF kontrolü geçti. Canlı `current`, `live-selection-menu-1dd67a17-20261021` adayına geçti; beş çalışan süreç gerçek ELF hashleriyle, App/Run/Docs ise 36 runtime dosyasıyla doğrulandı. Dış DNS/HTTPS kontrolünde üç sayfa ve yeni wire/WASM baytları eşleşti; anonim hesap yanıtları beklenen 200 null/401 oldu. Mevcut App 0.0.9 kaynağı/bindings, dağıtım arşivleri ve hesap depoları korundu. Yeni Publish/register/npm yapılmadı. Son kapanış belge commit'i ürün kaynağını değiştirmez.
