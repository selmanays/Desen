---
type: plan
status: planned
scope: core
---

# Web'de içerik

Son güncelleme: 2026-10-13

[decisions.md](decisions.md) #20'nin nasıl gerçekleneceği: arama motorları, yapay zekâ tarayıcıları, sayfayı okuyan ajanlar, ekran okuyucular, sayfada arama ve otomatik doldurma. Kabul edilmiş bir tasarımdır; spec değişiklikleri engine'le birlikte girer. Eski taslak, araştırma ve incelemenin [teknik özeti ve kaynak hash'leri](archive/web-content-design-review.md) kasada korunur; temiz klon yerel `.work/` dosyalarına ihtiyaç duymaz. Bu tarihsel öneriler bugünkü spec veya tamamlanmış uygulama sayılmaz.

13 Ekim bakımında indirme/derleme sırası, değişmez runtime önbelleği ve worker'da doğrudan piksel sunumu iyileştirildi ([performance.md](performance.md)). Aşağıdaki sunucu HTML'i, devralma ve font teslimi adımları henüz uygulanmış değildir; önbellek bunların yerine geçmez.

## Sorun nereden geliyor

- **Asıl sorun canvas.** Bugün Desen web'de her şeyi `<canvas>`'a çiziyor ve sunucunun gönderdiği HTML'de hiç içerik yok.
- **JavaScript çalıştırmayanlar sadece sunucu HTML'ini görür.** GPTBot, ClaudeBot, PerplexityBot, link önizlemeleri ve metin çeken ajanlar bu gruptadır.
- **Googlebot JavaScript çalıştırır, ama kaydırmaz ve tıklamaz.** Listenin ilk sayfasından sonrasını ancak her sayfanın kendi URL'i varsa görür. Her dosyanın sadece ilk 2 MB'ını okur.
- **Tembel maddeleşme ([performance.md](performance.md)) iki yerde etkilidir:**
  - Sayfada arama, metnin DOM'da önceden olmasını ister.
  - DOM ya da erişilebilirlik ağacını okuyan ajanlar sadece ekrandakini görür.
- Ekran görüntüsüyle çalışan ajanlar etkilenmez.

## Kararlar

1. **Sunucuda ilk hal zorunludur.** Yönlendirilen her ekranın ilk hali, aynı core ile, sunucuda görünür ve gerçek HTML olarak üretilir. Sayfalar arasında gerçek `<a href>` linkleri bulunur. Arama motorları kullanıcının gördüğünü görür; sadece crawler'a özel içerik üretilmez.
2. **Devralırken içerik azalmaz.** Tarayıcı sayfayı sunucu HTML'inden devralırken DOM'daki metin ve linkler hiçbir zaman azalmaz. Ekran dışına düşen sunucu içeriği yerinde gizli metin olarak kalır. Devralma bitene kadar sunucu HTML'indeki bir butona tıklanırsa tıklama kaybolmaz; devralınca uygulanır.
3. **Her sonuç sayfasının URL'i vardır.** `?page=n` adresinde uygulama 1…n sayfalarını yükler ve n. sayfanın ilk öğesine kaydırır. Sunucu HTML'i n. sayfadan başlar. Öğelerin sırası ve konumu (`set-size`, `position`) değişmez. Tasarımcı hiçbir şey yapmaz: sayfa URL'leri sayfalanan kaynaktan çıkar.
4. **Linkler davranıştan çıkar.** Bir öğenin `navigate` handler'ı statik olarak güvenliyse, core onun hedef adresini hesaplar ve DOM'da gerçek bir link olur. Güvenli olmak için: `uid()` ya da `now()` okumaz, aynı handler'da önceki bir yazıma bağlı değildir. Bir template'in `emit` ettiği payload ile yapılan `navigate` de sayılır.
5. **Tarayıcıda üç katman vardır:**
   - **Görünen katman.** Görünen her node DOM'da gerçek yerinde durur. Ekran okuyucular, ajanlar, focus ve otomatik doldurma bu katmanda çalışır; her input gerçek bir input elementidir.
   - **İçerik katmanı.** Ekran dışındaki yüklenmiş öğelerin anlamı (rol, ad, metin, link, fiyat metni, görsel açıklaması) boşta kalan zamanda `hidden="until-found"` olarak doldurulur. Sayfada arama onları bulur, core da bulunan öğeye kaydırır. Kare maliyeti değişen kadardır.
   - **Gizli sekmeler ve kapalı bölümler.** Ürün açıklaması, özellikler ve yorumlar gibi içerik de aynı yolla bulunabilir olur. Bir sekmenin kontrol ettiği içerik tarayıcı onu bulunca açılır.
6. **Font'lar wasm'dan çıkar.** 13 Ekim'de incelenen 16,2 MB Wasm'ın yaklaşık 9,9 MB'ı gömülü font'lardır. Font'lar ayrı dosyalar olarak bir kez yüklenir; aynı baytlar hem engine'e hem DOM katmanına verilir. Font'ların core'a teslimi diğer kaynaklar gibi sıralı mesaj akışında olur; kapsam, yüz seçimi ve ilk yerleşimin doğruluğu korunur.
7. **Sayfada arama sonraya bırakılmaz.** Performans tasarımının bunu erteleyen D12 kararı geri çekildi. Semantics diff'inin yeni biçimi içerik alanlarını ve kaymayan bir kardeş referansını baştan taşır ([performance.md](performance.md) 6. adım).

## Diğer platformlar

Bu doküman web shell'in işidir; core bütün platformlarda aynıdır ([decisions.md](decisions.md) #5, #7). Ayrım şöyledir:

| Parça | Nerede | Diğer platformlarda karşılığı |
|---|---|---|
| Semantics tree, görünen node'lar ve ekran dışı içerik | core | Her shell kendi erişilebilirlik API'sine bağlar: macOS ve iOS'ta NSAccessibility ve UIAccessibility, Android'de AccessibilityNodeInfo, Windows'ta UI Automation, Linux'ta AT-SPI. Ekran okuyucular ve bu API'leri okuyan ajanlar aynı bilgiyi alır. |
| Davranıştan çıkan linkler ve sayfa adresleri | core | Aynı adresler native'de deep link olur: iOS universal link'leri ve Android app link'leri ([language/09](language/09-engine-publish-security.md) `deep-link` input'u). Uygulama içi arama indeksleri (Spotlight gibi) de aynı içerikten beslenir. |
| Tembel maddeleşme, görsellerin çözülmesi | core | Aynı; en çok telefonda fark eder. |
| GPU renderer | renderer | Her platformun GPU API'si; aynı draw part'lar. |
| Sunucuda ilk HTML, `hidden="until-found"`, DOM katmanı, Worker, font'ların ayrı yüklenmesi | sadece web shell | Native uygulamanın arama motoru sorunu ve indirme boyutu derdi yoktur; font'lar uygulamanın içindedir. |

Spec'te web'e özel bir kavram yoktur: sayfa numarası bir **adrestir**, URL onun web'deki biçimidir.

## Sıra

| Öncelik | İş |
|---|---|
| 1 | Sunucuda ilk hal ve devralma kuralı |
| 2 | Sayfa URL'leri ve davranıştan çıkan linkler |
| 3 | Font'ların wasm'dan çıkması |
| 4 | Görünen katman: ekran okuyucular, ajanlar, otomatik doldurma |
| 5 | Gizli sekmelerdeki içerik |
| 6 | İçerik katmanı ve sayfada arama |

## Açık

- **Yerelleştirmeye bağlı URL biçimi.** Googlebot `Accept-Language` göndermez; her dil için ayrı bir URL gerekir. Yerelleştirme bilerek açık bırakılan bir konudur ve bu kararı onunla birlikte verilecek.
- **İçerik katmanının biçimi.** Gizli metin, `content-visibility` ya da başka bir yol. Ajanlarla (Playwright, Claude in Chrome, Atlas) yapılan ölçüme göre seçilir; bu bir shell tercihidir.
- **Sunucudaki fiyatlar.** Önbellekteki HTML'in ömrü, verinin en kısa ömrüne bağlanır; bayat fiyat alışveriş listelerinde uyuşmazlık yaratır.
- **Başlık ve açıklama.** `system.window.title` ve `accessibility.description` boşsa, yayında bir uyarı verilir.
- **Ajanlara özel yapılandırılmış içerik** (Markdown, JSON-LD, WebMCP). Görünen ve sunucu katmanı çalıştıktan sonra ele alınır.
