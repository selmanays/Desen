# Founder questions

Kurucunun sorgulamasıyla ortaya çıkan önemli konular. Her soru neyi açığa çıkardığı, neye karar verildiği ve nerede kaldığıyla kaydedilir. En yeni soru en üsttedir.

Durumlar: **açık** (karar bekliyor), **karara bağlandı** (uygulanmadı), **uygulanıyor**, **kapandı**.

## 2026-09-27 — Tembellik SEO'yu ve siteyi ziyaret eden ajanları olumsuz etkiler mi?

**Soru.** Görünmeyen kısım maddeleşmezse DOM tam oluşmaz; web'de arama motorları ve siteyi ziyaret eden yapay zekâ ajanları eksik bir sayfa görmez mi?

**Açığa çıkardığı.**
- Asıl sorun tembellik değil, canvas: bugün web'de Desen her şeyi `<canvas>`'a çiziyor ve DOM'da hiç içerik yok.
- Tembel tasarımda içerik kaybolmuyor: ekran dışındaki öğe mount edilmiş durumda ve core sayfanın tamamını biliyor.
- Yine de tasarım, shell'e sadece ekranda yerleşen öğelerin anlamını gönderiyordu. Ekran dışındaki metinde sayfada arama ve arama motorları konusunu sonraya bırakmıştı ([performance.md](performance.md), Açık sorular). Bu soru o ertelemenin yapılamayacağını gösterdi.

**Yön.** Sunum ile içerik ayrılır:
- mount edilmiş her thing'in anlamlı içeriği DOM'da hafif metin olarak bulunur;
- her ekranın ve her sonuç sayfasının ilk hali, kendi URL'iyle sunucuda aynı core ile üretilir;
- ajanlara yapılandırılmış içerik tasarımcı hiçbir şey yapmadan sunulur.

**Durum.** Açık. Arama motorlarının ve ajanların gerçek davranışı araştırılıyor; sonuç [decisions.md](decisions.md) #20'ye ve [performance.md](performance.md)'ye işlenecek.

## 2026-09-27 — Lazy sanallaştırma bir liste özelliği değil, mimarinin garantisi olmalı

**Soru.** Lazy sanallaştırmayı ürün listesi gibi bir kullanıma bağlamak yerine mimarimizin sunduğu genel bir performans arttırıcı olarak düşünmek gerekmez mi?

**Açığa çıkardığı.** Spec'teki `scroll.virtualization`, tasarımcının açıp kapattığı bir performans ayarıydı ve sadece yerleşimi ve çizimi atlıyordu.

**Karar.** Performans mimarinin garantisidir; tasarımcı hiçbir performans ayarı yapmaz ([decisions.md](decisions.md) #18). Tembel maddeleşme tasarımı kabul edildi ([performance.md](performance.md)): mount'un anlamı korunuyor, engine'in kurduğu her şey gözlenemeyen bir önbellek oluyor ve her scroller otomatik olarak ayıklıyor.

**Durum.** Uygulanıyor. Yol haritasının 1. adımı sürüyor.

## 2026-09-27 — Bir thing seçmek neden 1.200 thing'i sıfırdan kuruyor?

**Soru.** Bir thing seçilmesiyle 1.200 thing'in yeniden kurulması ne alaka?

**Açığa çıkardığı.**
- Playground'un panel satırları seçili thing'e göre anahtarlanıyordu, bu yüzden her seçimde yaklaşık 390 satır yıkılıp yeniden kuruluyordu.
- Daha önemlisi: tasarımcının doğal biçimde yazdığı bir anahtar 12 kat yavaşlık getirebiliyordu. Mimari bu tuzağı kapatmalı; tasarımcı bir tasarımı hız için farklı yazmak zorunda kalmamalı ([decisions.md](decisions.md) #18).

**Karar.** Satırlar sadece path'e göre anahtarlanır ve satır state'i seçim değişince açıkça sıfırlanır. Tuzağın kendisini tembel maddeleşme ve ucuz mount kapatır.

**Durum.** Uygulanıyor.

## 2026-09-27 — 57 ms'lik kare mimaride çözülmesi gereken bir sorun mu?

**Soru.** Seçim karesinin 57 ms sürmesi, Trendyol ve Amazon gibi müşterileri hedeflememize engel mi?

**Açığa çıkardığı.**
- Ölçüm, profil ve 100–10.000 öğelik liste testleri yapıldı ([build-log.md](build-log.md), 27 Eylül 10:40).
- Temel sağlam: reaktif çekirdek, anahtarlı kimlik, frame modeli ve core ile renderer arasındaki ayrım.
- Bugünkü engine büyük listelerde ölçeklenmiyor. 10.000 öğede kaydırma karesi 371 ms, bellek 1,2 GB. Üç sebebi var:
  - sanallaştırma öğeleri kurmayı atlamıyor;
  - engine her karede bütün thing'leri yokluyor;
  - anahtar eşleştirmede karesel kod var.
- Telefonda asıl sınır işlemcide piksel boyamak. Görsel çözme ile web'de arama motorları ve otomatik doldurma da stratejik konular.

**Karar.** [decisions.md](decisions.md):
- #18: performans mimarinin garantisidir.
- #13: GPU renderer ticari mobil yayından önce şarttır; web'de core bir Worker'da çalışır.
- #19: görselleri core arayüzü bekletmeden çözer.
- #20: web'de semantics tree DOM'a yansıtılır.

Tasarım [performance.md](performance.md)'dedir.

**Durum.** Uygulanıyor.
